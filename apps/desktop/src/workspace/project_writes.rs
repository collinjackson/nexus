//! New project as one operation of the project store (`project_create.rs` holds the rules): create, then each
//! repository, then each member, one call at a time, each with its own idempotency key. A step that fails after the
//! project exists leaves it made, with what is missing: Retry sends only those steps, with their first keys. Nothing is
//! queued offline. An answer for another account or organization changes nothing. The list is read again after.

use std::collections::HashMap;

use gpui_kit::*;
use serde_json::Value;

use super::Workspace;
use crate::gateway::Verb;
use crate::project_create::{
    Draft, Owner, Step, create_body, create_error, name_taken, new_key, step_call, step_error,
};
use crate::project_store::{ProjectSummary, parse_project};

/// Where one step is.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum StepState {
    Waiting,
    Running,
    Done,
    Failed(String),
}

/// One call of an operation, with the key it keeps across tries.
#[derive(Clone, Debug)]
pub(super) struct Write {
    pub step: Step,
    pub key: String,
    pub state: StepState,
}

impl Write {
    pub fn new(step: Step) -> Self {
        Self {
            step,
            key: new_key(),
            state: StepState::Waiting,
        }
    }
}

/// A New project being saved, for the account and organization it was started in.
pub(super) struct Creating {
    pub scope: String,
    pub draft: Draft,
    pub personal_org: bool,
    pub writes: Vec<Write>,
    /// The project, once the Gateway made it.
    pub project: Option<ProjectSummary>,
    /// Why it was not made: the first step failed. `name` is set when the name was the reason.
    pub refused: Option<(String, bool)>,
    task: Option<Task<()>>,
}

impl Creating {
    pub fn busy(&self) -> bool {
        self.writes.iter().any(|write| write.state == StepState::Running)
            || (self.refused.is_none() && self.writes.iter().any(|write| write.state == StepState::Waiting))
    }

    /// The steps that did not save after the project was made.
    pub fn missing(&self) -> Vec<&Write> {
        self.writes
            .iter()
            .filter(|write| matches!(write.state, StepState::Failed(_)) && write.step != Step::Create)
            .collect()
    }

    /// What is running now, for the footer: "Adding repositories, 2 of 2".
    pub fn progress(&self) -> Option<String> {
        let running = self.writes.iter().position(|write| write.state == StepState::Running)?;
        let kind = |step: &Step| std::mem::discriminant(step);
        let of_kind: Vec<usize> = (0..self.writes.len())
            .filter(|at| kind(&self.writes[*at].step) == kind(&self.writes[running].step))
            .collect();
        let place = of_kind.iter().position(|at| *at == running).unwrap_or(0) + 1;
        Some(match &self.writes[running].step {
            Step::Create => "Making the project".into(),
            Step::Repo(_) => format!("Adding repositories, {place} of {}", of_kind.len()),
            Step::Member(_) => format!("Adding people and teams, {place} of {}", of_kind.len()),
        })
    }
}

/// A made project's steps that did not save, kept until Retry finishes them (the group's line).
pub(super) struct Gap {
    pub writes: Vec<Write>,
    task: Option<Task<()>>,
}

impl Gap {
    pub fn running(&self) -> bool {
        self.task.is_some()
    }
}

/// The project store's writes: the create being saved, and each made project's missing steps.
#[derive(Default)]
pub(super) struct Writes {
    pub creating: Option<Creating>,
    pub gaps: HashMap<String, Gap>,
}

impl Workspace {
    /// The organization's name as the person reads it.
    pub(super) fn org_shown(&self) -> String {
        self.account
            .as_ref()
            .map(|account| {
                if account.org_name.is_empty() {
                    account.org.clone()
                } else {
                    account.org_name.clone()
                }
            })
            .unwrap_or_default()
    }

    /// Whether the account is a personal organization (its projects are only the person's).
    pub(super) fn personal_org(&self) -> bool {
        self.account.as_ref().is_some_and(|account| account.personal)
    }

    /// One step's call, sent with its key. Create needs the draft; the others the project's id.
    pub(super) fn send_step(
        &self,
        step: &Step,
        key: &str,
        project: Option<&str>,
        create: Option<Value>,
    ) -> Option<crate::backend::DetailedRequest> {
        // Local mode never sends a project write: the Gateway has projects off.
        if !self.projects_mode.mode().gateway() {
            return None;
        }
        let gateway = self.account_gateway()?;
        let (verb, path, body) = match (step, project) {
            (Step::Create, _) => (Verb::Post, "/v1/projects".to_string(), create),
            (step, Some(id)) => step_call(step, id)?,
            _ => return None,
        };
        Some(gateway.write_keyed(verb, path, body, key.to_string()))
    }

    /// Save `draft` as a new Gateway project. Offline, or with a save already running, nothing is sent.
    pub(super) fn start_create(&mut self, draft: Draft, cx: &mut Context<Self>) {
        if !self.projects_mode.mode().gateway()
            || self.projects_offline()
            || self.project_store.ops.creating.as_ref().is_some_and(Creating::busy)
        {
            return;
        }
        let Some(scope) = self.projects_mode.scope().map(str::to_string) else {
            return;
        };
        let personal_org = self.personal_org();
        let writes = crate::project_create::steps(&draft, personal_org)
            .into_iter()
            .map(Write::new)
            .collect();
        self.project_store.ops.creating = Some(Creating {
            scope,
            draft,
            personal_org,
            writes,
            project: None,
            refused: None,
            task: None,
        });
        self.next_create_step(cx);
    }

    /// Send the next waiting step; with none left, the save is over.
    fn next_create_step(&mut self, cx: &mut Context<Self>) {
        let Some(creating) = &self.project_store.ops.creating else {
            return;
        };
        let Some(at) = creating
            .writes
            .iter()
            .position(|write| write.state == StepState::Waiting)
        else {
            self.create_finished(cx);
            return;
        };
        let write = creating.writes[at].clone();
        let project = creating.project.as_ref().map(|project| project.id.clone());
        let body = create_body(&creating.draft.name, creating.draft.owner, creating.personal_org);
        let scope = creating.scope.clone();
        let Some(request) = self.send_step(&write.step, &write.key, project.as_deref(), Some(body)) else {
            return;
        };
        let creating = self.project_store.ops.creating.as_mut().unwrap();
        creating.writes[at].state = StepState::Running;
        creating.task = Some(cx.spawn(async move |this, cx| {
            let answer = request.await;
            let _ = this.update(cx, |this, cx| this.create_step_answered(&scope, at, answer, cx));
        }));
        cx.notify();
    }

    fn create_step_answered(
        &mut self,
        scope: &str,
        at: usize,
        answer: nexus_client::Result<Value>,
        cx: &mut Context<Self>,
    ) {
        // An answer for an account or organization left meanwhile changes nothing here.
        if self.projects_mode.scope() != Some(scope) {
            return;
        }
        let org = self.org_shown();
        let Some(creating) = self
            .project_store
            .ops
            .creating
            .as_mut()
            .filter(|creating| creating.scope == scope)
        else {
            return;
        };
        let Some(write) = creating.writes.get_mut(at) else {
            return;
        };
        match (answer, &write.step) {
            (Ok(value), Step::Create) => {
                write.state = StepState::Done;
                creating.project = parse_project(&value).ok();
                if creating.project.is_none() {
                    // A made project the desktop can't read: stop, and let the list's next read show it.
                    creating.refused = Some(("The Gateway answered something else. Try again.".into(), false));
                }
            }
            (Ok(_), _) => write.state = StepState::Done,
            (Err(error), Step::Create) => {
                let name = name_taken(&error, &org).is_some();
                creating.refused = Some((create_error(&error, creating.draft.owner, &org), name));
                write.state = StepState::Waiting;
            }
            (Err(error), step) => {
                let why = step_error(&error, step, &org);
                write.state = StepState::Failed(why);
            }
        }
        creating.task = None;
        if creating.refused.is_some() {
            cx.notify();
            return;
        }
        self.next_create_step(cx);
    }

    /// The save is over: the project shows in the list at once, with its missing steps kept on its group, and the
    /// list is read again. A save the Gateway refused at the first step stays for the dialog to say why.
    fn create_finished(&mut self, cx: &mut Context<Self>) {
        let Some(creating) = &self.project_store.ops.creating else {
            return;
        };
        let Some(project) = creating.project.clone() else {
            return;
        };
        let missing: Vec<Write> = creating.missing().into_iter().cloned().collect();
        if missing.is_empty() {
            self.project_store.ops.gaps.remove(&project.id);
        } else {
            self.project_store.ops.gaps.insert(
                project.id.clone(),
                Gap {
                    writes: missing,
                    task: None,
                },
            );
        }
        self.project_store.add_made(project);
        self.projects_refresh(cx);
        self.new_project_saved(cx);
        cx.notify();
    }

    /// Retry the dialog's missing steps: only those, each with its first key.
    pub(super) fn retry_create(&mut self, cx: &mut Context<Self>) {
        if self.projects_offline() {
            return;
        }
        let Some(creating) = self.project_store.ops.creating.as_mut() else {
            return;
        };
        if creating.project.is_none() || creating.busy() {
            return;
        }
        for write in &mut creating.writes {
            if matches!(write.state, StepState::Failed(_)) {
                write.state = StepState::Waiting;
            }
        }
        self.next_create_step(cx);
    }

    /// Retry a made project's missing steps from its group's line, one at a time, each with its first key.
    pub(super) fn retry_gap(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.projects_offline() {
            return;
        }
        let Some(scope) = self.projects_mode.scope().map(str::to_string) else {
            return;
        };
        let Some(gap) = self.project_store.ops.gaps.get_mut(id) else {
            return;
        };
        if gap.running() {
            return;
        }
        let Some(at) = gap
            .writes
            .iter()
            .position(|write| matches!(write.state, StepState::Failed(_) | StepState::Waiting))
        else {
            self.project_store.ops.gaps.remove(id);
            cx.notify();
            return;
        };
        let write = gap.writes[at].clone();
        let Some(request) = self.send_step(&write.step, &write.key, Some(id), None) else {
            return;
        };
        let gap = self.project_store.ops.gaps.get_mut(id).unwrap();
        gap.writes[at].state = StepState::Running;
        let project = id.to_string();
        gap.task = Some(cx.spawn(async move |this, cx| {
            let answer = request.await;
            let _ = this.update(cx, |this, cx| this.gap_step_answered(&scope, &project, at, answer, cx));
        }));
        cx.notify();
    }

    fn gap_step_answered(
        &mut self,
        scope: &str,
        id: &str,
        at: usize,
        answer: nexus_client::Result<Value>,
        cx: &mut Context<Self>,
    ) {
        if self.projects_mode.scope() != Some(scope) {
            return;
        }
        let org = self.org_shown();
        let Some(gap) = self.project_store.ops.gaps.get_mut(id) else {
            return;
        };
        gap.task = None;
        let Some(write) = gap.writes.get_mut(at) else {
            return;
        };
        match answer {
            Ok(_) => write.state = StepState::Done,
            Err(error) => {
                write.state = StepState::Failed(step_error(&error, &write.step, &org));
                // One failure ends this Retry: the line says what is still missing.
                gap.writes.retain(|write| write.state != StepState::Done);
                cx.notify();
                return;
            }
        }
        gap.writes.retain(|write| write.state != StepState::Done);
        if gap.writes.is_empty() {
            self.project_store.ops.gaps.remove(id);
            self.projects_refresh(cx);
            cx.notify();
            return;
        }
        for write in &mut gap.writes {
            if matches!(write.state, StepState::Failed(_)) {
                write.state = StepState::Waiting;
            }
        }
        self.retry_gap(id, cx);
    }

    /// The line under a made project's group: what did not save.
    pub(super) fn gap_line(&self, id: &str) -> Option<(String, bool)> {
        let gap = self.project_store.ops.gaps.get(id)?;
        let names: Vec<String> = gap
            .writes
            .iter()
            .map(|write| crate::project_create::step_label(&write.step))
            .collect();
        let text = match names.as_slice() {
            [] => return None,
            [one] => format!("{one} wasn't added."),
            more => format!("{} weren't added.", more.join(", ")),
        };
        Some((text, gap.running()))
    }

    /// Whether `owner` matches the dialog's current choice, for tests and the view.
    #[allow(dead_code)]
    pub(super) fn creating_owner(&self) -> Option<Owner> {
        self.project_store
            .ops
            .creating
            .as_ref()
            .map(|creating| creating.draft.owner)
    }
}
