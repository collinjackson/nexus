//! Import local projects (`project_import.rs` holds the rules): the sheet's state and its run. Rows run one at a time,
//! top down. A link only writes this computer's link (the person's pick, `project_groups.rs`, sent to the workbench as a
//! manual `project_links` row). A new project is a create, then its repository, each with its own idempotency key; its
//! folder is then linked the same way. A row that failed is tried again alone, with its keys; one refused for its name
//! is tried with the new name and a fresh key. Nothing local is deleted.
//!
//! The sheet is offered once per organization and account while something here can join: a card under "On this
//! computer". Not now remembers that; the head's ⋯ menu opens it any time.
//!
//! Local mode shows the same offer and sheet with Import off. Which project holds a repository needs the Gateway's
//! project list, so a repository the organization linked reads as a new project and links are not known. Its offer's
//! dismissal is kept apart from Gateway mode's, so the offer that can import shows once projects are on. Nothing runs.

use std::collections::{HashMap, HashSet};

use gpui_kit::component::input::InputState;
use gpui_kit::*;
use serde_json::Value;

use super::Workspace;
use super::new_project::Load;
use super::overlay::OverlaySlot as _;
use super::project_writes::StepState;
use crate::gateway::Verb;
use crate::project_create::{
    LinkedRepo, Owner, Step, create_body, create_error, name_taken, new_key, parse_linked, step_error,
};
use crate::project_import::{Outcome, Plan, plan};

/// Where the sheet is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Review,
    Running,
    Finished,
}

/// One row's run: its keys, the project made for it, and where it is.
#[derive(Clone, Debug)]
pub(super) struct RowRun {
    pub create_key: String,
    pub repo_key: String,
    pub project: Option<(String, String)>,
    pub state: StepState,
    /// The Gateway refused the name: a new one is asked for in the row.
    pub name_refused: bool,
}

impl RowRun {
    fn new() -> Self {
        Self {
            create_key: new_key(),
            repo_key: new_key(),
            project: None,
            state: StepState::Waiting,
            name_refused: false,
        }
    }
}

pub(super) struct ImportSheet {
    pub scope: String,
    pub linked: Load<Vec<LinkedRepo>>,
    pub plan: Plan,
    /// The rows to import, by local id.
    pub checked: HashSet<String>,
    /// A row's picked project, when its repository is in several.
    pub picks: HashMap<String, String>,
    /// A new project's owner, by local id; Company unless set.
    pub owners: HashMap<String, Owner>,
    pub runs: HashMap<String, RowRun>,
    /// A refused name's field, by local id.
    pub names: HashMap<String, Entity<InputState>>,
    pub phase: Phase,
    /// When the sheet opened: its fade-in counts from here (`dialog_reveal`).
    pub opened: std::time::Instant,
    restore: Option<FocusHandle>,
    task: Option<Task<()>>,
}

impl ImportSheet {
    pub fn owner(&self, local: &str) -> Owner {
        self.owners.get(local).copied().unwrap_or(Owner::Company)
    }

    /// A Link row's project: the pick, else its first choice.
    pub fn pick(&self, local: &str) -> Option<String> {
        self.picks.get(local).cloned().or_else(|| {
            self.plan
                .rows
                .iter()
                .find(|row| row.local == local)
                .and_then(|row| match &row.outcome {
                    Outcome::Link { choices } => choices.first().map(|(id, _)| id.clone()),
                    _ => None,
                })
        })
    }

    pub fn failed(&self) -> usize {
        self.runs
            .values()
            .filter(|run| matches!(run.state, StepState::Failed(_)))
            .count()
    }
}

impl Workspace {
    /// The sheet for this computer, now: each local project and what will happen to it, with its folder's path.
    pub(super) fn import_plan(&self, linked: &[LinkedRepo]) -> Plan {
        self.import_plan_with(linked, true)
    }

    /// `import_plan` without reading each folder's path from the Code store: what the offer counts while it draws.
    pub(super) fn import_movable(&self, linked: &[LinkedRepo]) -> usize {
        self.import_plan_with(linked, false).movable()
    }

    fn import_plan_with(&self, linked: &[LinkedRepo], paths: bool) -> Plan {
        // Local mode has no Gateway list: no project holds a repository, and no folder is in a group.
        let gateway = self.projects_mode.mode().gateway();
        let listed: &[crate::project_store::ProjectSummary] = match self.gateway_projects() {
            Some(listed) => &listed.projects,
            None if gateway => return Plan::default(),
            None => &[],
        };
        let folders: Vec<(&crate::code::CodeProject, Option<String>)> = self
            .projects
            .iter()
            .filter(|project| project.machine.is_none())
            .map(|project| {
                let path = self.code.as_ref().filter(|_| paths).and_then(|code| {
                    code.project_folder(&project.id)
                        .ok()
                        .map(|path| crate::pages::desktop_app::tilde(&path.to_string_lossy()))
                });
                (project, path)
            })
            .collect();
        let placed = |folder: &crate::code::CodeProject| self.gateway_owner(folder).is_some();
        let hidden = |id: &str| self.groups.groups.gateway_hidden(id);
        plan(
            &folders,
            &self.groups.groups.projects,
            listed,
            linked,
            &placed,
            &hidden,
            &self.org_shown(),
        )
    }

    /// Where the offer's dismissal is kept: the account's scope, and apart from it in Local mode.
    pub(super) fn import_offer_scope(&self) -> Option<String> {
        let scope = self.projects_mode.scope()?;
        Some(if self.projects_mode.mode().gateway() {
            scope.to_string()
        } else {
            format!("{scope}{LOCAL_OFFER}")
        })
    }

    /// Whether the one-time offer shows: online, not dismissed for this account and mode, and something here can join
    /// (read with the organization's linked repositories, once per account).
    pub(super) fn import_offer_shown(&self) -> bool {
        let Some(scope) = self.import_offer_scope() else {
            return false;
        };
        if self.projects_offline() || self.import_sheet.is_some() || self.groups.groups.import_dismissed(&scope) {
            return false;
        }
        let Some(Some(linked)) = self.project_store.linked_for_offer() else {
            return false;
        };
        self.import_movable(linked) > 0
    }

    /// Read the organization's linked repositories for the offer, once per account, when a folder here could join.
    pub(super) fn read_linked_for_offer(&mut self, cx: &mut Context<Self>) {
        let Some(scope) = self.projects_mode.scope().map(str::to_string) else {
            return;
        };
        let dismissed = self
            .import_offer_scope()
            .is_some_and(|offer| self.groups.groups.import_dismissed(&offer));
        if dismissed || self.project_store.linked_for_offer().is_some() {
            return;
        }
        let unplaced = self.projects.iter().any(|project| {
            project.machine.is_none() && !project.remotes.is_empty() && self.gateway_owner(project).is_none()
        });
        if !unplaced {
            return;
        }
        let Some(gateway) = self.account_gateway() else {
            return;
        };
        let request = gateway.request_typed(Verb::Get, "/v1/github/repositories".into(), None);
        self.project_store.set_linked_for_offer(None);
        cx.spawn(async move |this, cx| {
            let answer = request.await;
            let _ = this.update(cx, |this, cx| {
                if this.projects_mode.scope() != Some(scope.as_str()) {
                    return;
                }
                // A failed read offers nothing this time; the next list read asks again.
                match answer {
                    Ok(value) => this.project_store.set_linked_for_offer(Some(parse_linked(&value))),
                    Err(_) => this.project_store.forget_linked_for_offer(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Not now: the offer goes for this organization and account. The ⋯ by "On this computer" still opens the sheet.
    pub(super) fn dismiss_import_offer(&mut self, cx: &mut Context<Self>) {
        let Some(scope) = self.import_offer_scope() else {
            return;
        };
        self.groups.groups.dismiss_import(&scope);
        self.save_groups();
        self.import_hint_until = Some(std::time::Instant::now() + IMPORT_HINT);
        let timer = cx.background_executor().timer(IMPORT_HINT);
        cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |this, cx| {
                this.import_hint_until = None;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Open the sheet. It reads the organization's linked repositories first.
    pub(super) fn open_import_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay.close_local_head_menu();
        let Some(scope) = self.projects_mode.scope().map(str::to_string) else {
            return;
        };
        let linked = match self.project_store.linked_for_offer() {
            Some(Some(linked)) => Load::Ready(linked.clone()),
            _ => Load::Loading,
        };
        let task = matches!(linked, Load::Loading)
            .then(|| self.account_gateway())
            .flatten()
            .map(|gateway| {
                let request = gateway.request_typed(Verb::Get, "/v1/github/repositories".into(), None);
                let scope = scope.clone();
                cx.spawn_in(window, async move |this, cx| {
                    let answer = request.await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.import_linked_read(&scope, answer, window, cx)
                    });
                })
            });
        let plan = match &linked {
            Load::Ready(linked) => self.import_plan(linked),
            _ => Plan::default(),
        };
        let names = name_fields(&plan, window, cx);
        let checked = plan
            .rows
            .iter()
            .filter(|row| row.outcome.moves())
            .map(|row| row.local.clone())
            .collect();
        self.import_sheet = Some(ImportSheet {
            scope,
            linked,
            plan,
            checked,
            picks: HashMap::new(),
            owners: HashMap::new(),
            runs: HashMap::new(),
            names,
            phase: Phase::Review,
            opened: cx.background_executor().now(),
            restore: window.focused(cx),
            task,
        });
        cx.notify();
    }

    fn import_linked_read(
        &mut self,
        scope: &str,
        answer: nexus_client::Result<Value>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.projects_mode.scope() != Some(scope) {
            return;
        }
        let linked = match answer {
            Ok(value) => {
                let linked = parse_linked(&value);
                self.project_store.set_linked_for_offer(Some(linked.clone()));
                Load::Ready(linked)
            }
            Err(error) => Load::Failed(if crate::project_store::offline(&error) {
                "Nexus couldn't reach the Gateway.".into()
            } else {
                "Couldn't read the organization's repositories.".into()
            }),
        };
        let plan = match &linked {
            Load::Ready(linked) => Some(self.import_plan(linked)),
            _ => None,
        };
        let names = plan.as_ref().map(|plan| name_fields(plan, window, cx));
        let Some(sheet) = self.import_sheet.as_mut().filter(|sheet| sheet.scope == scope) else {
            return;
        };
        sheet.task = None;
        sheet.linked = linked;
        if let Some(names) = names {
            sheet.names = names;
        }
        if let Some(plan) = plan {
            sheet.checked = plan
                .rows
                .iter()
                .filter(|row| row.outcome.moves())
                .map(|row| row.local.clone())
                .collect();
            sheet.plan = plan;
        }
        cx.notify();
    }

    pub(super) fn close_import_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .import_sheet
            .as_ref()
            .is_some_and(|sheet| sheet.phase == Phase::Running)
        {
            return;
        }
        if let Some(sheet) = self.import_sheet.take()
            && let Some(restore) = sheet.restore
        {
            restore.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn toggle_import_row(&mut self, local: &str, cx: &mut Context<Self>) {
        if let Some(sheet) = self.import_sheet.as_mut().filter(|sheet| sheet.phase == Phase::Review) {
            let movable = sheet
                .plan
                .rows
                .iter()
                .any(|row| row.local == local && row.outcome.moves());
            if movable && !sheet.checked.remove(local) {
                sheet.checked.insert(local.to_string());
            }
        }
        cx.notify();
    }

    pub(super) fn set_import_owner(&mut self, local: &str, owner: Owner, cx: &mut Context<Self>) {
        if let Some(sheet) = self.import_sheet.as_mut().filter(|sheet| sheet.phase == Phase::Review) {
            sheet.owners.insert(local.to_string(), owner);
        }
        cx.notify();
    }

    /// A Link row's project: the next of its choices.
    pub(super) fn cycle_import_pick(&mut self, local: &str, cx: &mut Context<Self>) {
        let Some(sheet) = self.import_sheet.as_mut().filter(|sheet| sheet.phase == Phase::Review) else {
            return;
        };
        let Some(Outcome::Link { choices }) = sheet
            .plan
            .rows
            .iter()
            .find(|row| row.local == local)
            .map(|row| row.outcome.clone())
        else {
            return;
        };
        let now = sheet.pick(local);
        let at = choices.iter().position(|(id, _)| Some(id) == now.as_ref()).unwrap_or(0);
        if let Some((next, _)) = choices.get((at + 1) % choices.len().max(1)) {
            sheet.picks.insert(local.to_string(), next.clone());
        }
        cx.notify();
    }

    /// Import: each checked row, one at a time. Offline, or in Local mode, nothing is sent.
    pub(super) fn run_import(&mut self, cx: &mut Context<Self>) {
        if !self.projects_mode.mode().gateway() || self.projects_offline() {
            return;
        }
        let Some(sheet) = self.import_sheet.as_mut() else {
            return;
        };
        if sheet.phase == Phase::Running || sheet.checked.is_empty() {
            return;
        }
        if sheet.phase == Phase::Review {
            for local in &sheet.checked {
                sheet.runs.insert(local.clone(), RowRun::new());
            }
        }
        // Retry: only the failed rows, each with its keys; a refused name with the new one and a fresh create key.
        for (local, run) in sheet.runs.iter_mut() {
            if matches!(run.state, StepState::Failed(_)) {
                run.state = StepState::Waiting;
                if run.name_refused {
                    run.create_key = new_key();
                    run.name_refused = false;
                    let _ = local;
                }
            }
        }
        sheet.phase = Phase::Running;
        // The offer has done its job for this account.
        let scope = sheet.scope.clone();
        self.groups.groups.dismiss_import(&scope);
        self.save_groups();
        self.next_import_row(cx);
    }

    fn next_import_row(&mut self, cx: &mut Context<Self>) {
        let Some(sheet) = self.import_sheet.as_mut() else {
            return;
        };
        let next = sheet
            .plan
            .rows
            .iter()
            .find(|row| {
                sheet
                    .runs
                    .get(&row.local)
                    .is_some_and(|run| run.state == StepState::Waiting)
            })
            .cloned();
        let Some(row) = next else {
            sheet.phase = Phase::Finished;
            self.sync_project_links();
            self.projects_refresh(cx);
            cx.notify();
            return;
        };
        match &row.outcome {
            Outcome::Link { .. } => {
                let pick = sheet.pick(&row.local);
                let name = match &row.outcome {
                    Outcome::Link { choices } => choices
                        .iter()
                        .find(|(id, _)| Some(id) == pick.as_ref())
                        .map(|(_, name)| name.clone())
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                let run = sheet.runs.get_mut(&row.local).unwrap();
                if let Some(pick) = &pick {
                    run.project = Some((pick.clone(), name));
                    run.state = StepState::Done;
                } else {
                    run.state = StepState::Failed("Its projects are gone. Close and open Import again.".into());
                }
                if let Some(pick) = pick {
                    self.groups.groups.set_gateway_link(&row.local, &pick);
                    self.save_groups();
                }
                self.next_import_row(cx);
            }
            Outcome::New { repo } => {
                let repo = repo.clone();
                let run = sheet.runs.get(&row.local).cloned().unwrap();
                let owner = sheet.owner(&row.local);
                let name = sheet
                    .names
                    .get(&row.local)
                    .map(|input| input.read(cx).value().trim().to_string())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| row.name.clone());
                let scope = sheet.scope.clone();
                let personal_org = self.personal_org();
                let (step, key, project) = match &run.project {
                    None => (Step::Create, run.create_key.clone(), None),
                    Some((id, _)) => (Step::Repo(repo.clone()), run.repo_key.clone(), Some(id.clone())),
                };
                let body = create_body(&name, owner, personal_org);
                let Some(request) = self.send_step(&step, &key, project.as_deref(), Some(body)) else {
                    return;
                };
                let local = row.local.clone();
                let sheet = self.import_sheet.as_mut().unwrap();
                sheet.runs.get_mut(&local).unwrap().state = StepState::Running;
                sheet.task = Some(cx.spawn(async move |this, cx| {
                    let answer = request.await;
                    let _ = this.update(cx, |this, cx| {
                        this.import_step_answered(&scope, &local, &step, owner, answer, cx)
                    });
                }));
                cx.notify();
            }
            Outcome::Stay(_) => {
                sheet.runs.remove(&row.local);
                self.next_import_row(cx);
            }
        }
    }

    fn import_step_answered(
        &mut self,
        scope: &str,
        local: &str,
        step: &Step,
        owner: Owner,
        answer: nexus_client::Result<Value>,
        cx: &mut Context<Self>,
    ) {
        // An answer for an account or organization left meanwhile changes nothing here.
        if self.projects_mode.scope() != Some(scope) {
            return;
        }
        let org = self.org_shown();
        let Some(sheet) = self.import_sheet.as_mut().filter(|sheet| sheet.scope == scope) else {
            return;
        };
        sheet.task = None;
        let Some(run) = sheet.runs.get_mut(local) else {
            return;
        };
        let mut made = None;
        let mut link = None;
        match (answer, step) {
            (Ok(value), Step::Create) => match crate::project_store::parse_project(&value) {
                Ok(project) => {
                    run.project = Some((project.id.clone(), project.name.clone()));
                    run.state = StepState::Waiting;
                    made = Some(project);
                }
                Err(_) => run.state = StepState::Failed("The Gateway answered something else. Try again.".into()),
            },
            (Ok(_), _) => {
                run.state = StepState::Done;
                link = run.project.clone().map(|(id, _)| id);
            }
            (Err(error), Step::Create) => {
                run.name_refused = name_taken(&error, &org).is_some();
                run.state = StepState::Failed(create_error(&error, owner, &org));
            }
            (Err(error), step) => run.state = StepState::Failed(step_error(&error, step, &org)),
        }
        if let Some(project) = made {
            self.project_store.add_made(project);
        }
        // The folder joins its new project: this computer's link.
        if let Some(id) = link {
            self.groups.groups.set_gateway_link(local, &id);
            self.save_groups();
        }
        self.next_import_row(cx);
    }
}

/// Each new project's name field, holding its folder's name: it shows when the Gateway refuses that name.
fn name_fields(plan: &Plan, window: &mut Window, cx: &mut Context<Workspace>) -> HashMap<String, Entity<InputState>> {
    plan.rows
        .iter()
        .filter(|row| matches!(row.outcome, Outcome::New { .. }))
        .map(|row| {
            let name = row.name.clone();
            let input = cx.new(|cx| {
                let mut state = InputState::new(window, cx);
                state.set_value(name, window, cx);
                state
            });
            (row.local.clone(), input)
        })
        .collect()
}

impl Workspace {
    pub(super) fn import_sheet_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.import_sheet.is_none() {
            return false;
        }
        if key.key == "escape" {
            self.close_import_sheet(window, cx);
            cx.stop_propagation();
            return true;
        }
        false
    }
}

/// What sets Local mode's offer dismissal apart from Gateway mode's, after the account's scope.
pub(super) const LOCAL_OFFER: &str = "|local";

/// How long the line saying where Import went stays after Not now.
pub(super) const IMPORT_HINT: std::time::Duration = std::time::Duration::from_secs(6);
