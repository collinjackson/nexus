//! The window's project store (`crate::project_store`): the Gateway list for the current organization and account,
//! drawn from the saved read at once (`Backend::saved`), then refreshed by the projects probe. The views read the
//! projects from here. Offline, the saved list stays with "Offline · Last updated …", and writes are off; nothing is
//! queued. A rename shows at once and comes back with an inline error when the Gateway refuses it.
//!
//! Local folders join a Gateway project's group through links made by git remote (`project_links` in the workbench
//! store). Local sessions keep their local project; the link only places them.

use std::collections::HashMap;
use std::time::Duration;

use gpui_kit::*;
use serde_json::{Value, json};

use super::Workspace;
use crate::gateway::Verb;
use crate::project_store::{AutoLink, ProjectSummary, auto_links, offline, parse_list, parse_project, rename_error};
use crate::projects_mode::PROBE_PATH;

/// The prefix of a Gateway project's group id and order key: `gw:<id>`, never a Code project's id.
pub(super) const GATEWAY_KEY: &str = "gw:";

/// After a good read, the list is read again this often.
pub(super) const REFRESH: Duration = Duration::from_secs(5 * 60);
/// After a read that could not reach the Gateway.
pub(super) const RETRY: Duration = Duration::from_secs(30);

/// When the list is read again: soon after a read that could not reach the Gateway, else every few minutes.
pub(super) fn refresh_after(offline: bool) -> Duration {
    if offline { RETRY } else { REFRESH }
}

/// The Gateway list and when it was read (ms since 1970).
pub(super) struct Listed {
    pub projects: Vec<ProjectSummary>,
    pub read_at_ms: i64,
}

#[derive(Default)]
pub(super) struct ProjectStore {
    /// The saved list, then each good read.
    list: Option<Listed>,
    /// The last read could not reach the Gateway: the list shows with the offline line, and writes are off.
    offline: bool,
    /// Names shown before the Gateway answers.
    renames: HashMap<String, String>,
    /// The one line under a project whose write the Gateway refused, until the next action on the sidebar.
    errors: HashMap<String, SharedString>,
    /// Each project's write still answering.
    writes: HashMap<String, Task<()>>,
    /// The links last written to the workbench store, with the scope they were written for.
    sent: Option<(String, Vec<AutoLink>)>,
    /// The next refresh.
    next: Option<Task<()>>,
    /// Each linked local project's folder, read once.
    folders: HashMap<String, Option<SharedString>>,
    /// New project and Import's writes (`project_writes.rs`).
    pub(super) ops: super::project_writes::Writes,
    /// The organization's linked repositories, read once per account for the import offer: None not asked, Some(None)
    /// reading.
    linked: Option<Option<Vec<crate::project_create::LinkedRepo>>>,
}

impl ProjectStore {
    /// Another account, organization or Gateway: nothing of this one shows there.
    pub(super) fn forget(&mut self) {
        *self = Self::default();
    }

    /// Take a good read of the list, made at `at`. One that does not parse changes nothing.
    fn take(&mut self, value: &Value, at: i64) -> bool {
        match parse_list(value) {
            Ok(projects) => {
                self.list = Some(Listed {
                    projects,
                    read_at_ms: at,
                });
                self.offline = false;
                true
            }
            Err(error) => {
                eprintln!("nexus-desktop-gpui: projects list: {error}");
                false
            }
        }
    }

    pub(super) fn listed(&self) -> Option<&Listed> {
        self.list.as_ref()
    }

    pub(super) fn offline(&self) -> bool {
        self.offline
    }

    /// The name a project shows: the one being saved, else the Gateway's.
    pub(super) fn name_of(&self, project: &ProjectSummary) -> String {
        self.renames
            .get(&project.id)
            .cloned()
            .unwrap_or_else(|| project.name.clone())
    }

    pub(super) fn error_of(&self, id: &str) -> Option<SharedString> {
        self.errors.get(id).cloned()
    }

    /// The next action on the sidebar clears the inline errors. True when one was shown.
    pub(super) fn clear_errors(&mut self) -> bool {
        let had = !self.errors.is_empty();
        self.errors.clear();
        had
    }

    pub(super) fn folder(&self, local: &str) -> Option<SharedString> {
        self.folders.get(local).cloned().flatten()
    }

    pub(super) fn linked_for_offer(&self) -> Option<Option<&Vec<crate::project_create::LinkedRepo>>> {
        self.linked.as_ref().map(Option::as_ref)
    }

    pub(super) fn set_linked_for_offer(&mut self, linked: Option<Vec<crate::project_create::LinkedRepo>>) {
        self.linked = Some(linked);
    }

    pub(super) fn forget_linked_for_offer(&mut self) {
        self.linked = None;
    }

    /// A project the Gateway just made: it shows at once, before the list is read again.
    pub(super) fn add_made(&mut self, project: ProjectSummary) {
        let Some(listed) = &mut self.list else {
            return;
        };
        match listed.projects.iter_mut().find(|known| known.id == project.id) {
            Some(known) => *known = project,
            None => listed.projects.insert(0, project),
        }
    }
}

impl Workspace {
    /// The Gateway projects, in Gateway mode, once a list is known (saved or read). None in Local mode.
    pub(super) fn gateway_projects(&self) -> Option<&Listed> {
        self.projects_mode
            .mode()
            .gateway()
            .then(|| self.project_store.listed())
            .flatten()
    }

    /// Gateway mode with no list yet: the sidebar draws skeleton rows.
    pub(super) fn gateway_projects_loading(&self) -> bool {
        self.projects_mode.mode().gateway() && self.project_store.listed().is_none()
    }

    /// Gateway mode, and the last read could not reach the Gateway: the offline line, and no writes.
    pub(super) fn projects_offline(&self) -> bool {
        self.projects_mode.mode().gateway() && self.project_store.offline()
    }

    /// The saved list for the account just read, drawn before the probe answers.
    pub(super) fn projects_load_snapshot(&mut self) {
        self.project_store.forget();
        self.drop_project_writes_ui();
        // The account's own snapshot (`project_store::save_snapshot`), else the saved read, which a write may have cleared.
        let snapshot = self
            .projects_mode
            .scope()
            .and_then(crate::project_store::load_snapshot)
            .or_else(|| self.account_gateway().and_then(|gateway| gateway.saved(PROBE_PATH)));
        if let Some((value, at)) = snapshot {
            self.project_store.take(&value, at);
        }
    }

    /// What a probe answered (`None`: it passed its deadline). A good list replaces the one shown; a read that could not
    /// reach the Gateway keeps it, offline; any other failure keeps it as it is. In Gateway mode the list is read again
    /// later: soon after a failure, every few minutes after a good read.
    pub(super) fn projects_listed(&mut self, answer: Option<&nexus_client::Result<Value>>, cx: &mut Context<Self>) {
        match answer {
            Some(Ok(value)) => {
                let now = crate::code::now_ms();
                // Kept only in Gateway mode: Local mode has no list to keep.
                if self.project_store.take(value, now)
                    && self.projects_mode.mode().gateway()
                    && let Some(scope) = self.projects_mode.scope()
                {
                    crate::project_store::save_snapshot(scope, value, now);
                }
            }
            Some(Err(error)) if offline(error) => self.project_store.offline = true,
            None => self.project_store.offline = true,
            Some(Err(_)) => {}
        }
        if !self.projects_mode.mode().gateway() {
            self.project_store.next = None;
            // Local mode draws the same offer, greyed where it needs projects (`project_import_run.rs`).
            self.read_linked_for_offer(cx);
            return;
        }
        self.sync_project_links();
        self.read_linked_for_offer(cx);
        let timer = cx
            .background_executor()
            .timer(refresh_after(self.project_store.offline));
        self.project_store.next = Some(cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |this, cx| this.projects_refresh(cx));
        }));
    }

    /// Rename Gateway project `id` to `to`: it shows at once; a refusal brings the old name back with one line under
    /// the row. The client sends the write with an idempotency key and retries it with the same key.
    pub(super) fn rename_gateway_project(&mut self, id: &str, to: String, cx: &mut Context<Self>) {
        let to = to.trim().to_string();
        self.project_store.clear_errors();
        let Some(current) = self
            .project_store
            .listed()
            .and_then(|listed| listed.projects.iter().find(|project| project.id == id))
            .map(|project| self.project_store.name_of(project))
        else {
            return;
        };
        if to.is_empty() || to == current || self.projects_offline() {
            return;
        }
        let Some(gateway) = self.account_gateway() else {
            return;
        };
        let org = self
            .account
            .as_ref()
            .map(|account| {
                if account.org_name.is_empty() {
                    account.org.clone()
                } else {
                    account.org_name.clone()
                }
            })
            .unwrap_or_default();
        self.project_store.renames.insert(id.to_string(), to.clone());
        let request = gateway.request_typed(
            Verb::Patch,
            format!("/v1/projects/{}", nexus_client::url::enc(id)),
            Some(json!({ "name": to })),
        );
        let scope = self.projects_mode.scope().map(str::to_string);
        let project = id.to_string();
        let task = cx.spawn(async move |this, cx| {
            let answer = request.await;
            let _ = this.update(cx, |this, cx| {
                this.project_renamed(scope.as_deref(), &project, &to, &org, answer, cx)
            });
        });
        self.project_store.writes.insert(id.to_string(), task);
        cx.notify();
    }

    fn project_renamed(
        &mut self,
        scope: Option<&str>,
        id: &str,
        to: &str,
        org: &str,
        answer: nexus_client::Result<Value>,
        cx: &mut Context<Self>,
    ) {
        // An answer for an account or organization left meanwhile changes nothing here.
        if self.projects_mode.scope() != scope {
            return;
        }
        self.project_store.writes.remove(id);
        if self.project_store.renames.get(id).map(String::as_str) == Some(to) {
            self.project_store.renames.remove(id);
        }
        match answer {
            Ok(value) => {
                let name = parse_project(&value).map_or_else(|_| to.to_string(), |project| project.name);
                if let Some(listed) = &mut self.project_store.list
                    && let Some(project) = listed.projects.iter_mut().find(|project| project.id == id)
                {
                    project.name = name;
                }
            }
            Err(error) => {
                self.project_store
                    .errors
                    .insert(id.to_string(), rename_error(&error, to, org).into());
            }
        }
        cx.notify();
    }

    /// Write the links this computer's folders make with the Gateway list (`project_store::auto_links`) when they
    /// changed. The workbench keeps them; the sidebar places sessions by the same rule, so a store that cannot be
    /// written (the Nexus app holds it) changes nothing on screen.
    pub(super) fn sync_project_links(&mut self) {
        let (Some(scope), Some(listed)) = (self.projects_mode.scope(), self.gateway_projects()) else {
            return;
        };
        let groups = &self.groups.groups;
        let picks = |local: &str| groups.gateway_link(local).map(str::to_string);
        let links = auto_links(&listed.projects, &self.projects, &picks);
        for link in &links {
            if !self.project_store.folders.contains_key(&link.local_project_id) {
                let folder = self.code.as_ref().and_then(|code| {
                    code.project_folder(&link.local_project_id)
                        .ok()
                        .map(|path| crate::pages::desktop_app::tilde(&path.to_string_lossy()).into())
                });
                self.project_store.folders.insert(link.local_project_id.clone(), folder);
            }
        }
        if self
            .project_store
            .sent
            .as_ref()
            .is_some_and(|(sent, old)| sent == scope && *old == links)
        {
            return;
        }
        let scope = scope.to_string();
        if let Some(runner) = &self.runner {
            let now = crate::code::now_ms();
            let rows = links
                .iter()
                .map(|link| nexus_workbench::project_links::ProjectLink {
                    gateway_project_id: link.gateway_project_id.clone(),
                    repo_key: link.repo_key.clone(),
                    local_project_id: link.local_project_id.clone(),
                    manual: link.manual,
                    linked_at: now,
                })
                .collect();
            runner.set_project_links(scope.clone(), rows);
        }
        self.project_store.sent = Some((scope, links));
    }
}

#[cfg(test)]
#[path = "project_store_tests.rs"]
mod tests;
