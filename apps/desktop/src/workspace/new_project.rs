//! New project: one dialog with a name, Acme or Only me, the organization's linked repositories, and people and teams.
//! It opens from the "+" by Projects and from the palette, in both modes. Saving is the project store's
//! (`project_writes.rs`); the dialog shows its steps and what is missing. In Local mode the dialog reads the same lists
//! but Create is off, with the unavailable line, and a Folder field: "Make it on this computer" adds that folder as a
//! Code project (as Open a folder does) and opens a new session in it with the full home. Local mode never sends a
//! project write.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use serde_json::Value;

use super::Workspace;
use super::overlay::OverlaySlot as _;
use crate::gateway::Verb;
use crate::project_create::{
    Access, Candidate, Draft, LinkedRepo, MemberPick, MemberRole, Owner, access, parse_linked, parse_people,
    parse_teams,
};

/// A list the dialog reads when it opens.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Load<T> {
    Loading,
    Ready(T),
    Failed(SharedString),
}

/// Which picker is open under its field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Picker {
    Repos,
    People,
}

pub(super) struct NewProject {
    pub name: Entity<InputState>,
    /// The open picker's search.
    pub search: Entity<InputState>,
    pub owner: Owner,
    pub repos: Vec<LinkedRepo>,
    pub members: Vec<MemberPick>,
    pub picker: Option<Picker>,
    /// The member whose role menu is open, by id.
    pub role_menu: Option<String>,
    pub linked: Load<Vec<LinkedRepo>>,
    pub people: Load<Vec<Candidate>>,
    pub teams: Load<Vec<Candidate>>,
    /// When the dialog opened: its fade-in counts from here (`dialog_reveal`).
    pub opened: std::time::Instant,
    /// Local mode: the folder the person chose with Choose…. Until then the folder follows the name
    /// (`default_project_folder`).
    pub chosen_folder: Option<std::path::PathBuf>,
    /// Local mode: why the folder could not be made, under the Folder field.
    pub folder_error: Option<SharedString>,
    restore: Option<FocusHandle>,
    _tasks: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

/// A folder name from a project's name: path separators and the other characters a folder can't hold become "-", and
/// a name with nothing left is "project".
pub(super) fn folder_name(name: &str) -> String {
    let safe: String = name
        .trim()
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '\0') { '-' } else { c })
        .collect();
    let safe = safe.trim().to_string();
    if safe.is_empty() || safe.chars().all(|c| c == '.') {
        "project".into()
    } else {
        safe
    }
}

/// Where "Make it on this computer" puts a project by default: a folder named for it in the app's own projects folder
/// (`<data dir>/projects/<name>`). The folder's name is the project's name, as Open a folder names it.
pub(super) fn default_project_folder(name: &str) -> Option<std::path::PathBuf> {
    crate::paths::data_dir().map(|data| data.join("projects").join(folder_name(name)))
}

impl NewProject {
    pub fn picked_repo(&self, key: &str) -> bool {
        self.repos.iter().any(|repo| repo.key == key)
    }

    pub fn picked_member(&self, id: &str) -> bool {
        self.members.iter().any(|member| member.who.id == id)
    }
}

impl Workspace {
    /// The "+" menu's and the palette's New project: the dialog, in both modes. Its lists are reads only; in Local mode
    /// nothing reads `/v1/projects`.
    pub(super) fn open_new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay.close_add_group_menu();
        let restore = window.focused(cx);
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name it, like Checkout"));
        let search = cx.new(|cx| InputState::new(window, cx));
        let mut subscriptions = vec![
            cx.subscribe_in(&name, window, |this, _, event: &InputEvent, window, cx| {
                match event {
                    // A new name drops the refusal of the last one: nothing was made.
                    InputEvent::Change => {
                        if this
                            .project_store
                            .ops
                            .creating
                            .as_ref()
                            .is_some_and(|creating| creating.refused.is_some() && creating.project.is_none())
                        {
                            this.project_store.ops.creating = None;
                        }
                        cx.notify();
                    }
                    // Local mode: Enter takes the one action that is on, as today's name field did.
                    InputEvent::PressEnter { .. } if !this.projects_mode.mode().gateway() => {
                        this.make_project_here(window, cx)
                    }
                    InputEvent::PressEnter { .. } => this.submit_new_project(window, cx),
                    _ => {}
                }
            }),
        ];
        subscriptions.push(cx.subscribe_in(&search, window, |_, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
        let mut tasks = Vec::new();
        if let Some(gateway) = self.account_gateway() {
            let scope = self.projects_mode.scope().map(str::to_string);
            for path in ["/v1/github/repositories", "/v1/orgs/members", "/v1/teams"] {
                let request = gateway.request_typed(Verb::Get, path.to_string(), None);
                let scope = scope.clone();
                tasks.push(cx.spawn(async move |this, cx| {
                    let answer = request.await;
                    let _ = this.update(cx, |this, cx| this.new_project_read(scope.as_deref(), path, answer, cx));
                }));
            }
        }
        // What the person's GitHub sign-in can read marks the repositories it can't (`project_create::access`).
        if self.cloud_ui.repos.is_none() {
            self.load_cloud_repos(window, cx);
        }
        self.new_project = Some(NewProject {
            name: name.clone(),
            search,
            owner: Owner::Company,
            repos: Vec::new(),
            members: Vec::new(),
            picker: None,
            role_menu: None,
            linked: Load::Loading,
            people: Load::Loading,
            teams: Load::Loading,
            opened: cx.background_executor().now(),
            chosen_folder: None,
            folder_error: None,
            restore,
            _tasks: tasks,
            _subscriptions: subscriptions,
        });
        // A finished or refused save from an earlier dialog is not this one's.
        if !self
            .project_store
            .ops
            .creating
            .as_ref()
            .is_some_and(|creating| creating.busy())
        {
            self.project_store.ops.creating = None;
        }
        name.update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    fn new_project_read(
        &mut self,
        scope: Option<&str>,
        path: &str,
        answer: nexus_client::Result<Value>,
        cx: &mut Context<Self>,
    ) {
        if self.projects_mode.scope() != scope {
            return;
        }
        let Some(dialog) = &mut self.new_project else {
            return;
        };
        fn failed<T>(error: nexus_client::Error) -> Load<T> {
            Load::Failed(if crate::project_store::offline(&error) {
                "Nexus couldn't reach the Gateway.".into()
            } else {
                "Couldn't read the list.".into()
            })
        }
        match path {
            "/v1/github/repositories" => {
                dialog.linked = answer
                    .map(|value| Load::Ready(parse_linked(&value)))
                    .unwrap_or_else(failed)
            }
            "/v1/orgs/members" => {
                dialog.people = answer
                    .map(|value| Load::Ready(parse_people(&value)))
                    .unwrap_or_else(failed)
            }
            _ => {
                dialog.teams = answer
                    .map(|value| Load::Ready(parse_teams(&value)))
                    .unwrap_or_else(failed)
            }
        }
        cx.notify();
    }

    /// Close the dialog. Not while it saves; a made project's missing steps stay on its group.
    pub(super) fn close_new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .project_store
            .ops
            .creating
            .as_ref()
            .is_some_and(|creating| creating.busy())
        {
            return;
        }
        self.project_store.ops.creating = None;
        if let Some(dialog) = self.new_project.take()
            && let Some(restore) = dialog.restore
        {
            restore.focus(window, cx);
        }
        cx.notify();
    }

    /// Another account or organization: its dialog and sheet go with it.
    pub(super) fn drop_project_writes_ui(&mut self) {
        self.new_project = None;
        self.import_sheet = None;
    }

    pub(super) fn set_new_project_owner(&mut self, owner: Owner, cx: &mut Context<Self>) {
        if self.new_project_locked() {
            return;
        }
        if let Some(dialog) = &mut self.new_project {
            dialog.owner = owner;
            if owner == Owner::Personal && dialog.picker == Some(Picker::People) {
                dialog.picker = None;
            }
        }
        // A limit is per owner: the other may still have room.
        if let Some(creating) = &self.project_store.ops.creating
            && creating.project.is_none()
        {
            self.project_store.ops.creating = None;
        }
        cx.notify();
    }

    /// Open or close a picker under its field, with an empty search.
    pub(super) fn toggle_new_project_picker(&mut self, picker: Picker, window: &mut Window, cx: &mut Context<Self>) {
        if self.new_project_locked() {
            return;
        }
        let Some(dialog) = &mut self.new_project else {
            return;
        };
        dialog.role_menu = None;
        if dialog.picker == Some(picker) {
            dialog.picker = None;
        } else {
            dialog.picker = Some(picker);
            let search = dialog.search.clone();
            search.update(cx, |state, cx| {
                state.set_value("", window, cx);
                state.focus(window, cx);
            });
        }
        cx.notify();
    }

    /// Pick or unpick a linked repository. One the person's GitHub can't read stays unpicked.
    pub(super) fn toggle_new_project_repo(&mut self, repo: LinkedRepo, cx: &mut Context<Self>) {
        if self.new_project_locked() || self.repo_access(&repo.full_name) == Access::Unreadable {
            return;
        }
        if let Some(dialog) = &mut self.new_project {
            if dialog.picked_repo(&repo.key) {
                dialog.repos.retain(|picked| picked.key != repo.key);
            } else {
                dialog.repos.push(repo);
            }
        }
        cx.notify();
    }

    /// Add a person or a team as a member, or take them off.
    pub(super) fn toggle_new_project_member(&mut self, who: Candidate, cx: &mut Context<Self>) {
        if self.new_project_locked() {
            return;
        }
        if let Some(dialog) = &mut self.new_project {
            if dialog.picked_member(&who.id) {
                dialog.members.retain(|member| member.who.id != who.id);
            } else {
                dialog.members.push(MemberPick {
                    who,
                    role: MemberRole::Member,
                });
                dialog.picker = None;
            }
        }
        cx.notify();
    }

    pub(super) fn set_new_project_role(&mut self, id: &str, role: MemberRole, cx: &mut Context<Self>) {
        if self.new_project_locked() {
            return;
        }
        if let Some(dialog) = &mut self.new_project {
            if let Some(member) = dialog.members.iter_mut().find(|member| member.who.id == id) {
                member.role = role;
            }
            dialog.role_menu = None;
        }
        cx.notify();
    }

    pub(super) fn toggle_new_project_role_menu(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(dialog) = &mut self.new_project {
            dialog.role_menu = (dialog.role_menu.as_deref() != Some(id)).then(|| id.to_string());
        }
        cx.notify();
    }

    /// The fields stay as they are while the save runs and once the project is made.
    pub(super) fn new_project_locked(&self) -> bool {
        self.project_store
            .ops
            .creating
            .as_ref()
            .is_some_and(|creating| creating.busy() || creating.project.is_some())
    }

    /// `full_name`'s access for the person (`project_create::access`).
    pub(super) fn repo_access(&self, full_name: &str) -> Access {
        let seen: Option<Vec<String>> = match &self.cloud_ui.repos {
            Some(Ok(repos)) => Some(repos.iter().map(|repo| repo.name.clone()).collect()),
            _ => None,
        };
        access(full_name, seen.as_deref())
    }

    /// No GitHub sign-in to tell which repositories the person can read.
    pub(super) fn github_unknown(&self) -> bool {
        matches!(&self.cloud_ui.repos, Some(Err(error)) if error.as_ref() == crate::cloud::GITHUB_NOT_CONNECTED)
    }

    /// Local mode: Create is off with the unavailable line (`projects_mode.rs`). None in Gateway mode.
    pub(super) fn new_project_local_reason(&self) -> Option<SharedString> {
        if self.projects_mode.mode().gateway() {
            return None;
        }
        Some(crate::projects_mode::unavailable_line(&self.org_shown()).into())
    }

    /// Why Create is off, if it is.
    pub(super) fn new_project_blocked(&self, cx: &App) -> Option<&'static str> {
        let dialog = self.new_project.as_ref()?;
        if !self.projects_mode.mode().gateway() {
            return Some("");
        }
        if self.projects_offline() {
            return Some("You're offline. Create waits until Nexus reconnects.");
        }
        if dialog.name.read(cx).value().trim().is_empty() {
            return Some("");
        }
        let creating = self.project_store.ops.creating.as_ref();
        if creating.is_some_and(|creating| creating.busy() || creating.refused.as_ref().is_some_and(|(_, name)| !name))
        {
            return Some("");
        }
        None
    }

    /// Create: the name, the owner, the repositories and the members, as one operation.
    pub(super) fn submit_new_project(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.new_project_blocked(cx).is_some() || self.new_project_locked() {
            return;
        }
        let Some(dialog) = &mut self.new_project else {
            return;
        };
        dialog.picker = None;
        dialog.role_menu = None;
        let draft = Draft {
            name: dialog.name.read(cx).value().trim().to_string(),
            owner: dialog.owner,
            repos: dialog.repos.clone(),
            members: dialog.members.clone(),
        };
        self.start_create(draft, cx);
    }

    /// Whether "Make it on this computer" is on: Local mode, the name has text, and there is a folder for it.
    pub(super) fn can_make_project_here(&self, cx: &App) -> bool {
        !self.projects_mode.mode().gateway()
            && self
                .new_project
                .as_ref()
                .is_some_and(|dialog| !dialog.name.read(cx).value().trim().is_empty())
            && self.new_project_folder(cx).is_some()
    }

    /// Local mode: the new project's folder. The one chosen with Choose…, else one named for the project in the app's
    /// projects folder (`default_project_folder`).
    pub(super) fn new_project_folder(&self, cx: &App) -> Option<std::path::PathBuf> {
        let dialog = self.new_project.as_ref()?;
        dialog
            .chosen_folder
            .clone()
            .or_else(|| default_project_folder(dialog.name.read(cx).value().as_ref()))
    }

    /// Choose…: the system's folder picker. The folder picked is the project's, and the name no longer moves it.
    pub(super) fn choose_new_project_folder(&mut self, cx: &mut Context<Self>) {
        let picked = super::project_dialog::pick_project_folder(cx);
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            let _ = this.update(cx, |this, cx| {
                let Some(dialog) = this.new_project.as_mut() else {
                    return;
                };
                match picked {
                    Ok(Some(path)) => {
                        dialog.chosen_folder = Some(path);
                        dialog.folder_error = None;
                    }
                    Ok(None) => {}
                    Err(error) => dialog.folder_error = Some(error.into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// "Make it on this computer": a Code project in its folder, as Open a folder makes one. The folder is made if it
    /// is new; the project is added (`CodeRunner::add_project`), and its added event opens a new session in it with the
    /// full home. Repositories, the owner and people wait for cloud projects; nothing is sent to the Gateway. A folder
    /// that can't be made keeps the dialog open and says why.
    pub(super) fn make_project_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_make_project_here(cx) || self.account_gateway().is_none() {
            return;
        }
        let Some(folder) = self.new_project_folder(cx) else {
            return;
        };
        let refuse = |this: &mut Self, why: SharedString, cx: &mut Context<Self>| {
            if let Some(dialog) = this.new_project.as_mut() {
                dialog.folder_error = Some(why);
            }
            cx.notify();
        };
        if !self.project_scope_ready() {
            return refuse(self, "Wait for the workspace to open, then try again.".into(), cx);
        }
        let Some(runner) = self.runner.clone() else {
            let why = self.read_only_note();
            return refuse(self, why, cx);
        };
        if let Err(error) = std::fs::create_dir_all(&folder) {
            return refuse(self, format!("The folder could not be made: {error}").into(), cx);
        }
        runner.add_project(folder, Some(cx.entity_id()));
        if let Some(dialog) = self.new_project.take()
            && let Some(restore) = dialog.restore
        {
            restore.focus(window, cx);
        }
        cx.notify();
    }

    /// The save is over (`project_writes.rs`). With nothing missing, the dialog closes and the new group opens; with a
    /// step missing, the dialog stays and says what.
    pub(super) fn new_project_saved(&mut self, cx: &mut Context<Self>) {
        let Some(creating) = &self.project_store.ops.creating else {
            return;
        };
        let Some(project) = creating.project.clone() else {
            return;
        };
        if !creating.missing().is_empty() {
            return;
        }
        self.project_store.ops.creating = None;
        if self.new_project.take().is_some() {
            self.open_made_project(&project.id, cx);
        }
    }

    /// Show a made project: its group unfolds at the top of Projects and is the one picked.
    pub(super) fn open_made_project(&mut self, id: &str, cx: &mut Context<Self>) {
        let lead = format!("{}{id}", super::project_store::GATEWAY_KEY);
        self.made_project = Some(lead.clone());
        self.fold_project(&lead, false, cx);
        cx.notify();
    }

    /// The dialog's "Open project": the made project with its missing steps kept on its group.
    pub(super) fn open_partial_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self
            .project_store
            .ops
            .creating
            .as_ref()
            .and_then(|creating| creating.project.as_ref())
            .map(|project| project.id.clone())
        else {
            return;
        };
        self.close_new_project(window, cx);
        self.open_made_project(&id, cx);
    }

    /// Esc closes the open picker or role menu, then the dialog. The dialog takes the key before anything behind it.
    pub(super) fn new_project_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(dialog) = &mut self.new_project else {
            return false;
        };
        if key.key == "escape" {
            if dialog.role_menu.take().is_some() || dialog.picker.take().is_some() {
                cx.notify();
            } else {
                self.close_new_project(window, cx);
            }
            cx.stop_propagation();
            return true;
        }
        false
    }
}
