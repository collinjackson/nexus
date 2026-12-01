//! Import local projects against a scripted Backend, drawn: the offer, the sheet's rows, a run with a link, a new
//! project, a row that stays and one that fails, and Retry.
#[path = "project_writes_harness.rs"]
mod harness;
#[path = "team_sessions/test_backend.rs"]
mod test_backend;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use harness::*;
use serde_json::json;

use super::Workspace;
use super::project_import_run::Phase;
use super::project_writes::StepState;
use crate::project_create::Owner;
use crate::projects_mode::{Mode, PROBE_PATH};

/// Gateway mode for `org` with this computer's folders known before the list arrives, as on a real start.
fn start(
    workspace: &Entity<Workspace>,
    backend: &BackendFixture,
    org: &str,
    folders: Vec<crate::code::CodeProject>,
    cx: &mut VisualTestContext,
) {
    crate::projects_mode::save(&scope(org, "p1"), Mode::Gateway).unwrap();
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.projects = folders;
        cx.notify();
    });
    read(workspace, account(org, "p1"), cx);
    answer(backend, PROBE_PATH, Ok(seeded()), cx);
}

fn computer() -> Vec<crate::code::CodeProject> {
    vec![
        folder("web", Some("https://github.com/acme/web")),
        folder("shared-ui", Some("git@github.com:acme/shared-ui.git")),
        folder("checkout", Some("https://github.com/acme/checkout")),
        folder("notes", Some("https://github.com/acme/notes")),
        folder("dotfiles", Some("https://github.com/alice/dotfiles")),
    ]
}

fn open_sheet(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| workspace.open_import_sheet(window, cx));
    cx.run_until_parked();
}

fn run(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, _, cx| workspace.run_import(cx));
    cx.run_until_parked();
}

fn state(workspace: &Entity<Workspace>, local: &str, cx: &mut VisualTestContext) -> Option<StepState> {
    workspace.read_with(cx, |workspace, _| {
        workspace
            .import_sheet
            .as_ref()
            .and_then(|sheet| sheet.runs.get(local))
            .map(|run| run.state.clone())
    })
}

#[gpui_kit::test]
fn import_links_makes_keeps_and_retries_only_the_failed_row(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    start(&workspace, &backend, "import-run", computer(), cx);
    // The offer's read of the linked repositories, once.
    answer(&backend, "/v1/github/repositories", Ok(linked()), cx);
    open_sheet(&workspace, cx);
    assert!(drawn(cx, "import-sheet"));
    assert!(drawn(cx, "import-joined"), "web joined Web App by its remote already");
    workspace.read_with(cx, |workspace, _| {
        let sheet = workspace.import_sheet.as_ref().unwrap();
        let rows: Vec<&str> = sheet.plan.rows.iter().map(|row| row.local.as_str()).collect();
        assert_eq!(rows, ["shared-ui", "checkout", "notes", "dotfiles"]);
        assert_eq!(sheet.checked.len(), 3, "what moves starts checked; dotfiles stays");
    });
    // shared-ui is in two projects: the person picks Payments API. notes is only theirs.
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.cycle_import_pick("shared-ui", cx);
        workspace.set_import_owner("notes", Owner::Personal, cx);
    });
    assert!(drawn(cx, "import-pick"));
    run(&workspace, cx);
    assert_eq!(
        state(&workspace, "shared-ui", cx),
        Some(StepState::Done),
        "a link sends nothing"
    );
    let create = write(
        &backend,
        "/v1/projects",
        Ok(json!({"id": "chk", "name": "checkout", "ownerKind": "org", "repos": []})),
        cx,
    );
    assert_eq!(create.body, Some(json!({"name": "checkout"})));
    let repo = write(&backend, "/v1/projects/chk/repos/github%3A7", Ok(json!({})), cx);
    assert!(repo.key.is_some() && repo.key != create.key);
    // notes' name is taken: its row fails alone, with why; nothing was made for it.
    let refused_create = write(&backend, "/v1/projects", refused(409, "project_slug_taken"), cx);
    assert_eq!(
        refused_create.body,
        Some(json!({"name": "notes", "ownerKind": "person"}))
    );
    assert!(matches!(state(&workspace, "notes", cx), Some(StepState::Failed(_))));
    workspace.read_with(cx, |workspace, _| {
        let sheet = workspace.import_sheet.as_ref().unwrap();
        assert_eq!(sheet.phase, Phase::Finished);
        assert_eq!(sheet.failed(), 1);
        assert!(sheet.runs.get("notes").unwrap().name_refused);
        // Each folder made or linked is this computer's link now.
        assert_eq!(workspace.groups.groups.gateway_link("shared-ui"), Some("pay"));
        assert_eq!(workspace.groups.groups.gateway_link("checkout"), Some("chk"));
        assert_eq!(workspace.groups.groups.gateway_link("notes"), None);
    });
    assert!(drawn(cx, "import-retry"));
    // A new name, then Retry: only notes goes, with a fresh create key (its body changed).
    workspace.update_in(cx, |workspace, window, cx| {
        let input = workspace
            .import_sheet
            .as_ref()
            .unwrap()
            .names
            .get("notes")
            .unwrap()
            .clone();
        input.update(cx, |state, cx| state.set_value("notes-2", window, cx));
    });
    run(&workspace, cx);
    assert_eq!(project_writes(&backend), ["/v1/projects"]);
    let again = write(
        &backend,
        "/v1/projects",
        Ok(json!({"id": "n2", "name": "notes-2", "ownerKind": "person", "repos": []})),
        cx,
    );
    assert_eq!(again.body, Some(json!({"name": "notes-2", "ownerKind": "person"})));
    assert_ne!(again.key, refused_create.key);
    write(&backend, "/v1/projects/n2/repos/github%3A8", Ok(json!({})), cx);
    assert!(drawn(cx, "import-summary"));
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.groups.groups.gateway_link("notes"), Some("n2"));
        // The imported folders now sit in their projects' groups; dotfiles stays on this computer.
        let placed = |id: &str| {
            let folder = workspace.projects.iter().find(|project| project.id == id).unwrap();
            workspace.gateway_owner(folder)
        };
        assert_eq!(placed("shared-ui").as_deref(), Some("pay"));
        assert_eq!(placed("checkout").as_deref(), Some("chk"));
        assert_eq!(placed("dotfiles"), None);
    });
    assert!(waits(&backend, PROBE_PATH), "the list is read again");
}

#[gpui_kit::test]
fn a_failed_repo_step_is_retried_with_its_first_key(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    start(
        &workspace,
        &backend,
        "import-repo",
        vec![folder("checkout", Some("https://github.com/acme/checkout"))],
        cx,
    );
    answer(&backend, "/v1/github/repositories", Ok(linked()), cx);
    open_sheet(&workspace, cx);
    run(&workspace, cx);
    write(
        &backend,
        "/v1/projects",
        Ok(json!({"id": "chk", "name": "checkout", "repos": []})),
        cx,
    );
    let first = write(&backend, "/v1/projects/chk/repos/github%3A7", offline(), cx);
    assert!(matches!(state(&workspace, "checkout", cx), Some(StepState::Failed(_))));
    run(&workspace, cx);
    assert_eq!(
        project_writes(&backend),
        ["/v1/projects/chk/repos/github%3A7"],
        "the project is not made twice"
    );
    let again = write(&backend, "/v1/projects/chk/repos/github%3A7", Ok(json!({})), cx);
    assert_eq!(again.key, first.key);
    assert_eq!(state(&workspace, "checkout", cx), Some(StepState::Done));
}

#[gpui_kit::test]
fn the_offer_shows_once_and_not_now_keeps_it_away(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    start(&workspace, &backend, "import-offer", computer(), cx);
    assert!(
        !drawn(cx, "import-offer"),
        "not before the linked repositories are read"
    );
    answer(&backend, "/v1/github/repositories", Ok(linked()), cx);
    assert!(drawn(cx, "import-offer"));
    workspace.update_in(cx, |workspace, _, cx| workspace.dismiss_import_offer(cx));
    assert!(!drawn(cx, "import-offer"));
    assert!(drawn(cx, "import-hint"), "it says where Import went");
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.groups.groups.import_dismissed(&scope("import-offer", "p1")));
    });
    // Read again: it stays away, and no read is spent on it.
    workspace.update_in(cx, |workspace, _, cx| workspace.projects_refresh(cx));
    answer(&backend, PROBE_PATH, Ok(seeded()), cx);
    assert!(!waits(&backend, "/v1/github/repositories"));
    assert!(!drawn(cx, "import-offer"));
    // The head's ⋯ still opens the sheet.
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.open_overlay(super::overlay::Overlay::LocalHeadMenu);
        cx.notify();
    });
    assert!(drawn(cx, "local-head-menu"));
    open_sheet(&workspace, cx);
    assert!(drawn(cx, "import-sheet"));
}

#[gpui_kit::test]
fn nothing_to_import_says_why(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    start(
        &workspace,
        &backend,
        "import-none",
        vec![folder("dotfiles", Some("https://github.com/alice/dotfiles"))],
        cx,
    );
    answer(&backend, "/v1/github/repositories", Ok(linked()), cx);
    assert!(!drawn(cx, "import-offer"), "nothing here can join");
    open_sheet(&workspace, cx);
    assert!(drawn(cx, "import-empty"));
}

#[gpui_kit::test]
fn an_import_answer_for_another_account_is_dropped(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    start(
        &workspace,
        &backend,
        "import-a",
        vec![folder("checkout", Some("https://github.com/acme/checkout"))],
        cx,
    );
    answer(&backend, "/v1/github/repositories", Ok(linked()), cx);
    open_sheet(&workspace, cx);
    run(&workspace, cx);
    let left = backend.take_verb(crate::gateway::Verb::Post, "/v1/projects");
    crate::projects_mode::save(&scope("import-b", "p1"), Mode::Gateway).unwrap();
    *backend.marker.lock().unwrap() = Some("account-b".into());
    read(&workspace, account("import-b", "p1"), cx);
    answer(&backend, PROBE_PATH, Ok(json!({"data": []})), cx);
    let _ = left
        .answer
        .send(Ok(json!({"id": "chk", "name": "checkout", "repos": []})));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.import_sheet.is_none());
        assert_eq!(workspace.groups.groups.gateway_link("checkout"), None);
    });
    assert!(names(&workspace, cx).is_empty());
    assert!(!writes(&backend, "/v1/projects/chk/repos/github%3A7"));
}

#[gpui_kit::test]
fn offline_import_is_off(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    start(&workspace, &backend, "import-off", computer(), cx);
    answer(&backend, "/v1/github/repositories", Ok(linked()), cx);
    open_sheet(&workspace, cx);
    workspace.update_in(cx, |workspace, _, cx| workspace.projects_refresh(cx));
    answer(&backend, PROBE_PATH, offline(), cx);
    run(&workspace, cx);
    assert!(!writes(&backend, "/v1/projects"));
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.import_sheet.as_ref().unwrap().phase, Phase::Review);
    });
    assert!(drawn(cx, "import-note"));
}
