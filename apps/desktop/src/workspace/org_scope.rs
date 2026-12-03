//! What a window holds for one organization's sign-in, and the one step that lets go of it.
//!
//! A window leaves its organization four ways: the switcher (`switch_org`), a new sign-in over its account
//! (`Event::SignedIn` after another window's switch), an account read that names another organization, and sign-out or a
//! Gateway switch (`clear_session`). Each runs `leave_org`, so a field added here is forgotten on every way out. The next
//! organization's lists come back with `SignedIn` and `Event::Account` (`org_entered`).
//!
//! Late answers of the old sign-in are dropped where they land: Gateway's reads go through `Event::ReadSnapshot`, and a
//! Code access read names its credential (`CodeEvent::Access`).

use super::overlay::OverlaySlot;
use super::projects_mode::Cloud;
use super::{View, Workspace, inbox_view, team_presence};
use crate::gateway::Account;
use crate::models::projects_mode::{self, ProjectsMode};
use gpui_kit::{App, Context, Entity};

/// What a window holds for the organization it shows: who is signed in there, who pays and what was spent, the team,
/// and whether its Gateway has projects on. `leave_org` forgets all of it except `had_account` and `projects_mode`,
/// which keys its own state by account and organization and reads again on the next account.
pub(super) struct OrgScope {
    /// Who is signed in and in which organization (`GET /v1/tenants/me`).
    pub(super) account: Option<Account>,
    /// This window has had an account before: a later sign-in (another Gateway or organization) may open the last
    /// place again, as a launch's first window does ([`last_place::landing`]).
    pub(super) had_account: bool,
    pub(super) team_presence: team_presence::TeamPresence,
    /// `GET /v1/spend` as last read, for the composer's pay notice (`pay_notice.rs`).
    pub(super) spend: Option<serde_json::Value>,
    /// `GET /v1/people/me/budget` as last read: an owner's or admin's own month, for the sidebar's budget card.
    pub(super) own_budget: Option<serde_json::Value>,
    /// Whether the organization's Gateway has projects on: its own model (`models/projects_mode.rs`).
    pub(super) projects_mode: Entity<ProjectsMode>,
}

impl OrgScope {
    /// No organization yet. The projects mode is the window's own model, made before the window subscribes to it.
    pub(super) fn new(projects_mode: Entity<ProjectsMode>) -> Self {
        Self {
            account: None,
            had_account: false,
            team_presence: Default::default(),
            spend: None,
            own_budget: None,
            projects_mode,
        }
    }
}

impl Workspace {
    /// Forget everything this window read for the organization it shows. Its chats' answers stop; what streamed stays on
    /// screen. Navigation and the open view stay: each way out decides where the window goes. A delete question at the
    /// foot of the window is its own view: this takes it away first.
    pub(super) fn leave_org(&mut self, cx: &mut Context<Self>) {
        self.dismiss_delete_notice(cx);
        self.cancel_live_chats();
        self.chat_share = None;
        self.forget_org_pays();
        // Auto's preview and its pending answer were the old sign-in's.
        self.auto_route = Default::default();
        self.free_start_max = None;
        self.org_scope.account = None;
        // No organization's picks until the next one is entered: a pick made meanwhile is not saved under this one.
        crate::pages::subscriptions::leave_org();
        self.settings.clear_account();
        self.onboarding.forget_plans();
        self.sessions.clear();
        self.chat_open.kept.clear();
        // The runner reads the next organization's when its scope changes (`CodeRunner::set_scope`).
        crate::live_fields::forget();
        self.sessions_loaded = false;
        self.sessions_error = None;
        self.projects.clear();
        self.archived_code.clear();
        self.archived_projects.clear();
        self.archived_chats = None;
        self.inbox = 0;
        self.inbox_state = inbox_view::InboxState::new();
        self.org_scope.team_presence = Default::default();
        self.chat_skills = Default::default();
        self.library.lists = None;
        // An artifact or a chat still opening answers for the old organization, and is dropped: nothing waits on it.
        self.library_opening = None;
        self.page_opening = None;
        self.page_opening_auto = false;
        self.models_page.providers = None;
        // A search still on its way answers for the old organization.
        if let Some(open) = self.overlay.palette() {
            open.entity.update(cx, |palette, cx| palette.org_changed(cx));
        }
    }

    /// The window's account is `org`'s now (its first account, or a switch): new sessions start on the agent accounts
    /// `org` chose, and an agent it chose none for is asked for on New session. A personal organization never takes
    /// over a work login.
    pub(super) fn enter_org_accounts(&mut self, org: &str, cx: &mut Context<Self>) {
        // Tests never write the settings file, and `off_thread` is an OS thread the test scheduler cannot follow.
        if cfg!(test) {
            return;
        }
        let entering = crate::pages::subscriptions::enter_org(org.to_string());
        cx.spawn(async move |this, cx| {
            let saved = entering.await;
            let _ = this.update(cx, |this, cx| {
                match saved {
                    Ok(settings) => {
                        this.settings_saved(&settings);
                        this.plan_usage = None;
                        this.probe_plans(cx);
                        this.recheck_readiness(cx);
                    }
                    Err(error) => eprintln!("nexus-desktop-gpui: could not apply the organization's accounts: {error}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The window shows another organization than before, after a switch or a failed one: read again what `leave_org`
    /// forgot and `SignedIn` does not read (the lists of the view on screen, and who may pay for a new session).
    pub(super) fn org_entered(&mut self, cx: &mut Context<Self>) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        if let Some(runner) = &self.runner {
            runner.load_access();
        }
        self.refresh_code(cx);
        if self.sidebar.state(cx).archived_open {
            self.load_archived(cx);
        }
        match self.view {
            View::Inbox => self.reload_inbox(),
            View::Models => account_gateway.list_providers(),
            // Library reads again on every account (its audience labels name the organization).
            _ => {}
        }
    }

    /// The account was read: projects on or off for its organization (`models/projects_mode.rs`). Another account or
    /// organization draws its saved mode at once, then probes once.
    pub(super) fn projects_account_read(&mut self, account: &Account, cx: &mut Context<Self>) {
        let scope = projects_mode::scope(self.gateway.url(), account);
        let gateway = self.account_gateway();
        self.org_scope.projects_mode.update(cx, |mode, cx| {
            mode.account_read(scope, || gateway.map(|gateway| gateway.projects_probe()), cx)
        });
    }

    /// How the project cloud parts are drawn (`projects_mode.rs`); `None` with no account.
    pub(super) fn project_cloud(&self, cx: &App) -> Option<Cloud> {
        Cloud::of(
            self.org_scope.account.as_ref(),
            self.org_scope.projects_mode.read(cx).mode(),
        )
    }
}
