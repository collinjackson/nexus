//! The projects mode in a window (`crate::projects_mode`): the probe after each sign-in and organization switch, and
//! the project cloud parts it decides. In Local mode those parts are drawn greyed with one quiet line and do nothing.
//! In Gateway mode they are drawn enabled; they open nothing yet.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use serde_json::Value;

use super::Workspace;
use crate::gateway::Account;
use crate::palette::Palette;
use crate::projects_mode::{
    Mode, PROBE_DEADLINE, from_probe, load, remember, remembered, save, scope, unavailable_line,
};

/// The opacity of a part that is drawn but unavailable, as other unavailable controls in the app.
pub(super) const UNAVAILABLE: f32 = 0.4;
/// The setup line key of the unavailable note: nobody in the app can fix it, so nothing waits on it.
const NOTE_KEY: &str = "projects:off";
const CLOUD_DEFAULT: &str = "Cloud by default for this project";
const CLOUD_DEFAULT_HINT: &str = "New sessions here start in the cloud";

/// One window's mode: for which account it is, and the probe running for it.
#[derive(Default)]
pub(super) struct ProjectsMode {
    scope: Option<String>,
    mode: Mode,
    probe: Option<Task<()>>,
}

impl ProjectsMode {
    pub(super) fn mode(&self) -> Mode {
        self.mode
    }

    /// The Gateway, person and organization the mode is for (`projects_mode::scope`).
    pub(super) fn scope(&self) -> Option<&str> {
        self.scope.as_deref()
    }

    /// Signed out or on another Gateway: the next account read probes again.
    pub(super) fn forget(&mut self) {
        self.scope = None;
        self.probe = None;
    }
}

/// One of a project's cloud parts in its menu.
struct Part {
    id: &'static str,
    icon: Lucide,
    label: &'static str,
}

const MENU_PARTS: [Part; 3] = [
    Part {
        id: "project-members",
        icon: Lucide::Users,
        label: "Members",
    },
    Part {
        id: "project-setup",
        icon: Lucide::Wrench,
        label: "Setup",
    },
    Part {
        id: "project-secrets",
        icon: Lucide::KeyRound,
        label: "Secrets",
    },
];

impl Workspace {
    /// The account was read. Another account or organization draws its saved mode at once, then probes once.
    pub(super) fn projects_account_read(&mut self, account: &Account, cx: &mut Context<Self>) {
        let scope = scope(self.gateway.url(), account);
        // This sign-in's account, for an offline start whose account read fails (`projects_signed_in`).
        if let (Some(scope), Some(marker)) = (scope.as_deref(), self.gateway.marker())
            && let Err(error) = remember(self.gateway.url(), &marker, scope)
        {
            eprintln!("nexus-desktop-gpui: projects account: {error}");
        }
        if scope.is_some() && scope == self.projects_mode.scope {
            return;
        }
        self.projects_mode.scope = scope.clone();
        self.projects_mode.mode = scope.as_deref().and_then(load).unwrap_or_default();
        self.projects_mode.probe = None;
        // The list saved for this account draws at once; the probe reads it again (`project_store.rs`).
        self.projects_load_snapshot();
        self.projects_probe(cx);
    }

    /// Signed in, before the account is read: the account this sign-in was last in draws its saved mode and list at
    /// once, and the probe reads them again. Offline, its account read fails, and this is what shows. The account read
    /// takes over when it arrives (the same scope keeps all of it).
    pub(super) fn projects_signed_in(&mut self, cx: &mut Context<Self>) {
        if self.projects_mode.scope.is_some() {
            return;
        }
        let Some(scope) = self
            .gateway
            .marker()
            .and_then(|marker| remembered(self.gateway.url(), &marker))
        else {
            return;
        };
        self.projects_mode.mode = load(&scope).unwrap_or_default();
        self.projects_mode.scope = Some(scope);
        self.projects_load_snapshot();
        self.projects_probe(cx);
    }

    /// Read the list again, unless a read is on its way.
    pub(super) fn projects_refresh(&mut self, cx: &mut Context<Self>) {
        if self.projects_mode.probe.is_none() {
            self.projects_probe(cx);
        }
    }

    /// One read of `GET /v1/projects`: it decides the mode and, in Gateway mode, is the list.
    fn projects_probe(&mut self, cx: &mut Context<Self>) {
        let (Some(scope), Some(gateway)) = (self.projects_mode.scope.clone(), self.account_gateway()) else {
            return;
        };
        let request = gateway.projects_probe();
        let deadline = cx.background_executor().timer(PROBE_DEADLINE);
        self.projects_mode.probe = Some(cx.spawn(async move |this, cx| {
            let answer = match futures::future::select(request, Box::pin(deadline)).await {
                futures::future::Either::Left((answer, _)) => Some(answer),
                futures::future::Either::Right(_) => None,
            };
            let _ = this.update(cx, |this, cx| this.projects_probed(&scope, answer, cx));
        }));
    }

    /// The probe answered for `scope` (None: past its deadline). An answer for an account or organization left
    /// meanwhile is dropped.
    fn projects_probed(&mut self, scope: &str, answer: Option<nexus_client::Result<Value>>, cx: &mut Context<Self>) {
        if self.projects_mode.scope.as_deref() != Some(scope) {
            return;
        }
        self.projects_mode.probe = None;
        if let Some(mode) = answer.as_ref().and_then(from_probe) {
            if let Err(error) = save(scope, mode) {
                eprintln!("nexus-desktop-gpui: projects mode: {error}");
            }
            // The other mode's dialog and sheet do other things: they close with the switch.
            if self.projects_mode.mode != mode {
                self.drop_project_writes_ui();
            }
            self.projects_mode.mode = mode;
        }
        self.projects_listed(answer.as_ref(), cx);
        cx.notify();
    }

    /// The one quiet line while the project cloud parts are unavailable; `None` in Gateway mode or with no account.
    pub(super) fn projects_unavailable(&self) -> Option<SharedString> {
        let account = self.account.as_ref()?;
        if self.projects_mode.mode().gateway() {
            return None;
        }
        let org = if account.org_name.is_empty() {
            &account.org
        } else {
            &account.org_name
        };
        Some(unavailable_line(org).into())
    }

    /// Whether the project cloud parts are drawn at all: only with an account, whose organization they belong to.
    fn projects_parts_shown(&self) -> bool {
        // Gateway mode before the account is read (offline): its saved projects' parts, greyed with the reason.
        self.account.is_some() || self.projects_mode.mode().gateway()
    }

    /// A project's menu: Members, Setup and Secrets, after a divider; greyed with the line in Local mode.
    pub(super) fn render_project_cloud_parts(&self, palette: Palette) -> Option<AnyElement> {
        if !self.projects_parts_shown() {
            return None;
        }
        // Off in Local mode; in Gateway mode, off while offline, with the reason (`project_store.rs`).
        let off = self.projects_unavailable().or_else(|| {
            self.projects_offline()
                .then(|| super::gateway_rows::OFFLINE_REASON.into())
        });
        let rows = MENU_PARTS.iter().map(|part| {
            let row = if off.is_some() {
                unavailable(super::sidebar::menu_row_still(part.id, part.icon, part.label, palette))
            } else {
                super::sidebar::menu_row(part.id, part.icon, part.label, palette)
            };
            // A click does nothing yet in either mode, and never reaches the row under the menu.
            row.on_click(|_, _, cx| cx.stop_propagation()).into_any_element()
        });
        Some(
            v_flex()
                .child(div().my(px(4.)).h(px(1.)).bg(palette.border))
                .children(rows)
                .when_some(off, |column, line| column.child(self.projects_note(line, palette)))
                .into_any_element(),
        )
    }

    /// The run-location menu's "Cloud by default for this project" row; greyed with the line in Local mode.
    pub(super) fn render_cloud_default_row(&self, palette: Palette) -> Option<AnyElement> {
        if !self.projects_parts_shown() {
            return None;
        }
        let off = self.projects_unavailable();
        let row = if off.is_some() {
            unavailable(super::code_dock::menu_row_still(
                "launch-machine-cloud-default",
                CLOUD_DEFAULT.into(),
                Some(CLOUD_DEFAULT_HINT.into()),
                false,
                palette,
            ))
        } else {
            super::code_dock::menu_row(
                "launch-machine-cloud-default",
                CLOUD_DEFAULT.into(),
                Some(CLOUD_DEFAULT_HINT.into()),
                false,
                palette,
            )
        }
        .on_click(|_, _, cx| cx.stop_propagation());
        Some(match off {
            Some(line) => v_flex()
                .child(row)
                .child(self.projects_note(line, palette))
                .into_any_element(),
            None => row.into_any_element(),
        })
    }

    /// A project row's status chip slot, the size of the chip it will hold. Greyed, with the line as its tooltip, in
    /// Local mode.
    pub(super) fn render_project_status_slot(&self, project: &str, palette: Palette) -> Option<AnyElement> {
        if !self.projects_parts_shown() {
            return None;
        }
        let off = self.projects_unavailable();
        let slot = h_flex()
            .id(SharedString::from(format!("project-status-{project}")))
            .debug_selector(|| "project-status-slot".into())
            .flex_none()
            .size(px(16.))
            .justify_center()
            .child(Icon::new(Lucide::Cloud).size(px(12.)).text_color(palette.icon));
        Some(match off {
            Some(line) => unavailable(slot)
                .tooltip(move |window, cx| Tooltip::new(line.clone()).build(window, cx))
                .into_any_element(),
            None => slot.into_any_element(),
        })
    }

    /// The quiet line under unavailable parts: an info icon and muted text, no button, as the team sessions' line. A
    /// menu is too narrow for the setup line's card, which puts its icon on a row of its own there.
    fn projects_note(&self, line: SharedString, palette: Palette) -> impl IntoElement {
        h_flex()
            .debug_selector(|| NOTE_KEY.into())
            .items_start()
            .gap(px(8.))
            .px(px(10.))
            .pt(px(4.))
            .pb(px(6.))
            .text_size(px(12.))
            .line_height(px(17.))
            .text_color(palette.muted)
            .child(
                div()
                    .flex_none()
                    .pt(px(1.5))
                    .child(Icon::new(Lucide::Info).size(px(14.)).text_color(palette.icon)),
            )
            .child(div().flex_1().min_w(px(0.)).child(line))
    }
}

/// Drawn, greyed and inert. Pass an element with no hover style: GPUI allows one per element.
fn unavailable(element: Stateful<Div>) -> Stateful<Div> {
    element.opacity(UNAVAILABLE).cursor_default()
}

#[cfg(test)]
#[path = "projects_mode_tests.rs"]
mod tests;
