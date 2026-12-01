//! Gateway projects as the sidebar's groups (Gateway mode only). Each Gateway project is one group; a folder on this
//! computer joins it through its link (one repository, one project: `project_store::owner_of`), and a cloud session
//! joins by its repository. Local projects that match no Gateway project, and plain projects, stay under "On this
//! computer" as they are. A group is drawn by the same code as a repository's (`render_projects`), with a stand-in
//! lead, `gw:<id>`, for the Gateway project.
//!
//! Pin, order and fold are this computer's. A Gateway project that was never pinned or moved here takes its folders'
//! pin and their sessions' order, so nothing jumps when the organization turns projects on; Local mode keeps its own.

use crate::code::{CodeProject, CodeSession};
use crate::project_store::{ProjectSummary, folder_owner, owner_of};

use super::Workspace;
use super::overlay::OverlaySlot as _;
use super::project_store::GATEWAY_KEY;
use super::repo_groups::RepoGroup;

/// The Gateway id a lead or an order key names, if it is a Gateway project's.
pub(super) fn gateway_id(key: &str) -> Option<&str> {
    key.strip_prefix(GATEWAY_KEY)
}

impl Workspace {
    /// The Gateway projects shown, in the Gateway's order: hidden ones are left out.
    pub(super) fn shown_gateway_projects(&self) -> Vec<&ProjectSummary> {
        self.gateway_projects()
            .map(|listed| {
                listed
                    .projects
                    .iter()
                    .filter(|project| !self.groups.groups.gateway_hidden(&project.id))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The Gateway projects hidden on this computer, for "Archived".
    pub(super) fn hidden_gateway_projects(&self) -> Vec<&ProjectSummary> {
        self.gateway_projects()
            .map(|listed| {
                listed
                    .projects
                    .iter()
                    .filter(|project| self.groups.groups.gateway_hidden(&project.id))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The Gateway project a Code project's sessions show in: its repository's, when exactly one shown project lists
    /// it. A hidden project's folders stay on this computer's list.
    pub(super) fn gateway_owner(&self, project: &CodeProject) -> Option<String> {
        let listed = self.gateway_projects()?;
        // A folder the person put in a project (Import) joins it; a copy on another machine goes by its repository.
        let groups = &self.groups.groups;
        let picks = |local: &str| {
            project
                .machine
                .is_none()
                .then(|| groups.gateway_link(local).map(str::to_string))
                .flatten()
        };
        folder_owner(&listed.projects, project, &picks)
            .map(|(owner, _)| owner)
            .filter(|owner| !self.groups.groups.gateway_hidden(&owner.id))
            .map(|owner| owner.id.clone())
    }

    /// For a session in a Gateway group: whether it runs on this computer. None outside a Gateway group, where the
    /// session row stays as in Local mode.
    pub(super) fn gateway_session_here(&self, session: &str) -> Option<bool> {
        let project = self
            .projects
            .iter()
            .find(|project| project.sessions.iter().any(|own| own.id == session))?;
        self.gateway_owner(project)?;
        Some(project.machine.is_none())
    }

    /// Whether a shown Gateway project, the only one to list it, has repository `key` (`host/owner/name`).
    pub(super) fn gateway_lists(&self, key: &str) -> bool {
        self.gateway_projects()
            .and_then(|listed| owner_of(&listed.projects, key))
            .is_some_and(|owner| !self.groups.groups.gateway_hidden(&owner.id))
    }

    /// One stand-in lead per shown Gateway project: its id is `gw:<id>`, its name the one shown (a rename being
    /// saved shows at once), its remotes its repositories, and its pin this computer's.
    pub(super) fn gateway_leads(&self) -> Vec<CodeProject> {
        self.shown_gateway_projects()
            .into_iter()
            .map(|project| CodeProject {
                id: format!("{GATEWAY_KEY}{}", project.id),
                name: self.project_store.name_of(project),
                branch: None,
                pinned: self.gateway_pinned(&project.id),
                remotes: project
                    .repos
                    .iter()
                    .map(|repo| format!("https://{}", repo.key))
                    .collect(),
                sessions: Vec::new(),
                machine: None,
                added_at: 0,
            })
            .collect()
    }

    /// Whether Gateway project `id` is pinned here: as the person set it, else as one of its folders here is.
    pub(super) fn gateway_pinned(&self, id: &str) -> bool {
        self.groups.groups.gateway_pin(id).unwrap_or_else(|| {
            self.projects.iter().any(|project| {
                project.machine.is_none() && project.pinned && self.gateway_owner(project).as_deref() == Some(id)
            })
        })
    }

    /// `listed` split in two: the Gateway projects' groups, one per lead in `leads`' order, and what is left for "On this
    /// computer". A group's sessions keep `code::place_order` across its folders and machines.
    pub(super) fn gateway_groups<'a>(
        &self,
        leads: &'a [CodeProject],
        listed: Vec<(&'a CodeProject, Vec<&'a CodeSession>)>,
    ) -> (
        Vec<RepoGroup<'a, &'a CodeSession>>,
        Vec<(&'a CodeProject, Vec<&'a CodeSession>)>,
    ) {
        let mut groups: Vec<RepoGroup<'a, &'a CodeSession>> = leads
            .iter()
            .map(|lead| RepoGroup {
                lead,
                members: Vec::new(),
                sessions: Vec::new(),
                gateway: true,
            })
            .collect();
        let mut rest = Vec::new();
        for (project, sessions) in listed {
            let at = self.gateway_owner(project).and_then(|owner| {
                groups
                    .iter()
                    .position(|group| gateway_id(&group.lead.id) == Some(owner.as_str()))
            });
            match at {
                Some(at) => {
                    let group = &mut groups[at];
                    // This computer's folders first: the "+" opens on the first copy that answers.
                    if project.machine.is_none() {
                        let local = group
                            .members
                            .iter()
                            .take_while(|member| member.machine.is_none())
                            .count();
                        group.members.insert(local, project);
                    } else {
                        group.members.push(project);
                    }
                    group.sessions.extend(sessions);
                }
                None => rest.push((project, sessions)),
            }
        }
        for group in &mut groups {
            group.sessions.sort_by(|a, b| crate::code::place_order(a, b));
        }
        (groups, rest)
    }

    /// The order of a Gateway group's sessions: the person's, else the one they gave the folder used last.
    pub(super) fn gateway_session_order(&self, group: &RepoGroup<'_, &CodeSession>) -> Vec<String> {
        let own = self.groups.groups.session_order(&group.lead.id);
        if !own.is_empty() {
            return own.to_vec();
        }
        group
            .members
            .iter()
            .filter(|member| !self.groups.groups.session_order(&member.id).is_empty())
            .max_by_key(|member| {
                group
                    .sessions
                    .iter()
                    .filter(|session| member.sessions.iter().any(|own| own.id == session.id))
                    .map(|session| session.acted_at)
                    .max()
                    .unwrap_or(0)
            })
            .map(|member| self.groups.groups.session_order(&member.id).to_vec())
            .unwrap_or_default()
    }

    /// The Gateway projects' order: the person's, else Local mode's order with each linked repository's place taken
    /// by its Gateway project.
    pub(super) fn gateway_project_order(&self) -> Vec<String> {
        let own = self.groups.groups.gateway_order();
        if !own.is_empty() {
            return own.to_vec();
        }
        let Some(listed) = self.gateway_projects() else {
            return Vec::new();
        };
        let mut order: Vec<String> = Vec::new();
        for key in self.groups.groups.project_order() {
            let Some(repo) = key.strip_prefix("repo:") else {
                continue;
            };
            if let Some(owner) = owner_of(&listed.projects, repo) {
                let key = format!("{GATEWAY_KEY}{}", owner.id);
                if !order.contains(&key) {
                    order.push(key);
                }
            }
        }
        order
    }

    /// The local folders linked into a Gateway group, with their folder for the group's first quiet rows.
    pub(super) fn linked_folders(&self, group: &RepoGroup<'_, &CodeSession>) -> Vec<(String, gpui_kit::SharedString)> {
        group
            .members
            .iter()
            .filter(|member| member.machine.is_none())
            .filter_map(|member| Some((member.id.clone(), self.project_store.folder(&member.id)?)))
            .collect()
    }

    /// Pin or unpin Gateway project `id` on this computer.
    pub(super) fn pin_gateway_project(&mut self, id: &str, pinned: bool, cx: &mut gpui_kit::Context<Self>) {
        self.overlay.close_project_menu();
        self.project_store.clear_errors();
        self.groups.groups.set_gateway_pin(id, pinned);
        self.save_groups();
        cx.notify();
    }

    /// Hide Gateway project `id` on this computer: it waits under "Archived", and its folders' sessions show under "On
    /// this computer" meanwhile. Show brings it back.
    pub(super) fn hide_gateway_project(&mut self, id: &str, hidden: bool, cx: &mut gpui_kit::Context<Self>) {
        self.overlay.close_project_menu();
        self.project_store.clear_errors();
        self.groups.groups.set_gateway_hidden(id, hidden);
        self.save_groups();
        cx.notify();
    }
}
