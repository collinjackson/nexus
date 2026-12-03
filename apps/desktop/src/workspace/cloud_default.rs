//! Cloud by default (M7). In Gateway mode, a new session in a Gateway project whose setup is checked (Cloud ready)
//! runs in the cloud with no choice made: Gateway starts it with every repository of the project and its setup
//! (`cloud/project_start.rs`). Anything else runs on this computer, as before. The machine chip names the project's
//! default (board N-READY-B) and opens Runs on, where the person can pick another place. A pick is kept for the project
//! on this computer only when it differs from the default; picking the cloud again clears it.
//!
//! The setup status is the projects model's (`ProjectsMode::setup_of`), read again when New session opens in the
//! project. While the person has not picked, the default follows the status as it arrives. Local mode has no
//! Gateway projects, so nothing here runs there: no project start, no `/v1/projects` call, no write.

use gpui_kit::*;

use super::overlay::OverlaySlot as _;
use super::{View, Workspace};
use crate::cloud::CloudRepo;
use crate::models::project_store::SetupStatus;

/// The Gateway project a new session is in.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct InProject {
    /// `prj_…`.
    pub id: String,
    pub name: String,
    /// Its first repository: the one a cloud start shows in the project chip.
    pub repo: Option<CloudRepo>,
    /// Every repository's key (`host/owner/name`, lowercase): a cloud pick of any of them starts from the project.
    pub keys: Vec<String>,
}

/// Where a new session in a Gateway project runs when the person has not picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RunDefault {
    Cloud,
    Here(Why),
}

/// Why it runs on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Why {
    /// The setup is not checked: needs setup, verifying, failed, or not read yet.
    NotReady,
    /// The Gateway could not be reached: nothing starts in the cloud, and nothing waits to.
    Offline,
    /// The person set this project's new sessions to run here.
    Kept,
}

/// The default, from what is known.
pub(super) fn default_for(offline: bool, status: Option<SetupStatus>, kept_here: bool) -> RunDefault {
    if kept_here {
        RunDefault::Here(Why::Kept)
    } else if offline {
        RunDefault::Here(Why::Offline)
    } else if status == Some(SetupStatus::Ok) {
        RunDefault::Cloud
    } else {
        RunDefault::Here(Why::NotReady)
    }
}

/// The one line under the project's row in Runs on while its default is this computer.
pub(super) fn why_line(why: Why) -> &'static str {
    match why {
        Why::NotReady => "Its setup isn't checked yet, so new sessions run here",
        Why::Offline => "Nexus can't be reached, so new sessions run here",
        Why::Kept => "You set new sessions here to run on this computer",
    }
}

/// The machine chip's word for the project's default (board N-READY-B).
pub(super) fn chip_label(project: &InProject) -> String {
    format!("{}'s default", project.name)
}

/// A Gateway repository key (`host/owner/name`) as the cloud's repository pick.
fn cloud_repo(key: &str) -> Option<CloudRepo> {
    let repo = crate::links::repo_ref(&format!("https://{key}"))?;
    Some(CloudRepo {
        name: repo.path.clone(),
        url: format!("https://{}/{}", repo.host, repo.path),
        private: false,
        pushed_at: None,
    })
}

impl Workspace {
    /// The Gateway project of this computer's project `local`, or Gateway project `gateway`. None in Local mode.
    pub(super) fn in_project(&self, local: Option<&str>, gateway: Option<&str>, cx: &App) -> Option<InProject> {
        let view = self.gateway_view(cx)?;
        let id = match gateway {
            Some(id) => id.to_string(),
            None => {
                let project = self
                    .projects
                    .iter()
                    .find(|project| Some(project.id.as_str()) == local)?;
                view.owner(project)?
            }
        };
        let summary = view.shown().into_iter().find(|project| project.id == id)?;
        Some(InProject {
            name: self.org_scope.projects_mode.read(cx).name_of(summary),
            repo: summary.repos.first().and_then(|repo| cloud_repo(&repo.key)),
            keys: summary.repos.iter().map(|repo| repo.key.to_lowercase()).collect(),
            id,
        })
    }

    /// Where a new session in `project` runs when the person has not picked.
    pub(super) fn cloud_default(&self, project: &InProject, cx: &App) -> RunDefault {
        let mode = self.org_scope.projects_mode.read(cx);
        let status = mode.setup_of(&project.id).and_then(|setup| setup.status).or_else(|| {
            mode.gateway_projects()
                .and_then(|listed| listed.projects.iter().find(|summary| summary.id == project.id))
                .and_then(|summary| summary.setup)
        });
        default_for(mode.offline(), status, self.groups.groups.runs_here(&project.id))
    }

    /// New session opened in Gateway project `project`: its setup status is read again, and the session runs where
    /// the project's default says until the person picks.
    pub(super) fn enter_project(&mut self, project: Option<InProject>, window: &mut Window, cx: &mut Context<Self>) {
        self.cloud_ui.run_picked = false;
        if let Some(project) = &project {
            let id = project.id.clone();
            self.org_scope
                .projects_mode
                .update(cx, |mode, cx| mode.read_status(&id, cx));
        }
        self.cloud_ui.project = project;
        self.follow_cloud_default(window, cx);
    }

    /// The project's default, while New session is open in it and the person has not picked where it runs. Called
    /// on entering the project and whenever the projects model changes (a status read, offline).
    pub(super) fn follow_cloud_default(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.view, View::NewCode) || self.cloud_ui.run_picked || self.code_form.starting.is_some() {
            return;
        }
        let Some(project) = self.cloud_ui.project.clone() else {
            return;
        };
        let cloud = self.cloud_default(&project, cx) == RunDefault::Cloud && project.repo.is_some();
        if cloud == self.cloud_ui.on {
            return;
        }
        // What the person typed meanwhile follows the session: drafts are kept per place.
        self.carry_draft(
            |this, window, cx| {
                if cloud {
                    // The folder's own repository when it is the project's, else the project's first.
                    let here = this
                        .code_form
                        .project
                        .as_deref()
                        .and_then(|id| this.projects.iter().find(|folder| folder.id == id))
                        .and_then(super::repo_groups::cloud_repo_of)
                        .filter(|repo| {
                            super::repo_groups::cloud_repo_key(repo).is_some_and(|key| project.keys.contains(&key))
                        });
                    this.cloud_ui.on = true;
                    this.cloud_ui.repo = here.or_else(|| project.repo.clone());
                    this.cloud_ui.missing = None;
                    this.cloud_ui.missing_on = None;
                    this.code_form.plain = false;
                    this.load_cloud_account(window, cx);
                } else {
                    this.leave_cloud(cx);
                }
            },
            window,
            cx,
        );
        cx.notify();
    }

    /// Whether the new session starts from the project (`POST /v1/sessions`): Cloud is picked, in a Gateway project
    /// whose default is the cloud, on one of its repositories. Another repository picked from the menu starts from
    /// that repository alone, as before.
    pub(super) fn project_start(&self, cx: &App) -> Option<InProject> {
        let project = self.cloud_ui.project.as_ref()?;
        let picked = self.cloud_ui.repo.as_ref().and_then(super::repo_groups::cloud_repo_key);
        let in_project = picked.is_some_and(|key| project.keys.contains(&key));
        (self.cloud_ui.on && in_project && self.cloud_default(project, cx) == RunDefault::Cloud)
            .then(|| project.clone())
    }

    /// The person picked where the new session runs in Runs on: in the cloud, or not. A pick away from a cloud default
    /// is kept for the project on this computer; the cloud clears it.
    pub(super) fn run_picked(&mut self, cloud: bool, cx: &mut Context<Self>) {
        self.cloud_ui.run_picked = true;
        let Some(project) = self.cloud_ui.project.clone() else {
            return;
        };
        let changed = if cloud {
            self.groups.groups.set_runs_here(&project.id, false)
        } else {
            self.cloud_default(&project, cx) == RunDefault::Cloud && self.groups.groups.set_runs_here(&project.id, true)
        };
        if changed {
            self.save_groups();
        }
    }

    /// "Cloud by default for this project" picked in Runs on: the kept pick goes, and the session follows the
    /// project's default again.
    pub(super) fn pick_project_default(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay.close_launch_menu();
        let Some(project) = self.cloud_ui.project.clone() else {
            return;
        };
        if self.groups.groups.set_runs_here(&project.id, false) {
            self.save_groups();
        }
        self.cloud_ui.run_picked = false;
        self.leave_plain();
        // Applied afresh, on the project's own repository.
        self.cloud_ui.on = false;
        self.follow_cloud_default(window, cx);
        cx.notify();
    }

    /// The project's row in Runs on, in a Gateway project.
    pub(super) fn default_row(&self, cx: &mut Context<Self>) -> Option<super::projects_mode::DefaultRow> {
        let project = self.cloud_ui.project.as_ref()?;
        let blocked = match self.cloud_default(project, cx) {
            RunDefault::Here(why @ (Why::NotReady | Why::Offline)) => Some(why_line(why)),
            _ => None,
        };
        let this = cx.entity().downgrade();
        Some(super::projects_mode::DefaultRow {
            checked: self.default_chip(cx).is_some(),
            blocked,
            pick: std::rc::Rc::new(move |window, cx| {
                if let Err(error) = this.update(cx, |this, cx| this.pick_project_default(window, cx)) {
                    eprintln!("nexus-desktop-gpui: cloud default: {error}");
                }
            }),
        })
    }

    /// Gateway refused a project start (`cloud/project_start.rs`): New session opens again with the message, on this
    /// computer (the folder here, else the offer to clone), and says why. Nothing is queued for later. The refusal is
    /// not kept as the person's pick.
    pub(super) fn project_start_refused(
        &mut self,
        draft: &str,
        start: Option<crate::cloud::CloudStart>,
        line: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = matches!(&self.view, View::Code(view) if view.id == draft);
        if open {
            self.edit_pending(window, cx);
        } else if let Some(start) = &start {
            self.keep_failed_start(start, window, cx);
        }
        if matches!(self.view, View::NewCode) {
            // The message follows the session here: drafts are kept per place.
            self.carry_draft(|this, _, _| this.run_here_after_refusal(), window, cx);
        }
        self.composer_note = Some(format!("{line} It runs here now.").into());
        cx.notify();
    }

    fn run_here_after_refusal(&mut self) {
        let repo = self.cloud_ui.repo.clone().filter(|_| self.cloud_ui.on);
        self.cloud_ui.on = false;
        self.cloud_ui.run_picked = true;
        let key = repo.as_ref().and_then(super::repo_groups::cloud_repo_key);
        let copy = self
            .projects
            .iter()
            .find(|project| {
                project.machine.is_none() && key.is_some() && super::repo_groups::repo_key(&project.remotes) == key
            })
            .map(|project| project.id.clone());
        match copy {
            Some(copy) => {
                self.code_form.project = Some(copy);
                self.code_form.plain = false;
                self.code_form.use_project();
            }
            None => {
                self.code_form.project = None;
                self.cloud_ui.missing = repo;
                self.cloud_ui.missing_on = None;
            }
        }
    }

    /// A project start made its session: its machine's sessions show in the project's group from now on.
    pub(super) fn place_project_start(&mut self, start: &crate::cloud::CloudStart) {
        let Some(run) = &start.project else {
            return;
        };
        if let Some(machine) = run.machine()
            && self.groups.groups.set_gateway_machine(&machine, &run.id)
        {
            self.save_groups();
        }
    }

    /// The project's row as drawn: whether it is checked, and why it is greyed.
    #[cfg(test)]
    pub(super) fn default_row_for_tests(&self, cx: &App) -> Option<(bool, Option<&'static str>)> {
        let project = self.cloud_ui.project.as_ref()?;
        let blocked = match self.cloud_default(project, cx) {
            RunDefault::Here(why @ (Why::NotReady | Why::Offline)) => Some(why_line(why)),
            _ => None,
        };
        Some((self.default_chip(cx).is_some(), blocked))
    }

    /// The machine chip while the session follows the project's cloud default (board N-READY-B).
    pub(super) fn default_chip(&self, cx: &App) -> Option<SharedString> {
        self.project_start(cx)
            .filter(|_| !self.cloud_ui.run_picked)
            .map(|project| chip_label(&project).into())
    }
}

#[cfg(test)]
#[path = "cloud_default_tests.rs"]
mod tests;
