//! New project and Import in Local mode, against a scripted Backend, drawn: the same dialog and sheet as Gateway mode,
//! with Create and Import off and the reason. Local mode reads lists only, never `/v1/projects`, and never writes.
#[path = "project_writes_harness.rs"]
mod harness;
#[path = "team_sessions/test_backend.rs"]
mod test_backend;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use harness::*;
use serde_json::json;

use super::Workspace;
use super::new_project::Picker;
use super::project_import_run::{LOCAL_OFFER, Phase};
use crate::gateway::Verb;
use crate::project_create::Owner;
use crate::project_import::Outcome;
use crate::projects_mode::{Mode, PROBE_PATH};

const REASON: &str = "Cloud projects aren't on for Acme yet.";

fn people() -> serde_json::Value {
    json!({"members": [
        {"userId": "p1", "email": "alice@acme.test", "name": "Alice Admin", "role": "owner"},
        {"userId": "u3", "email": "carol@acme.test", "name": "Carol Platt", "role": "member"}
    ]})
}

fn teams() -> serde_json::Value {
    json!({"teams": [{"id": "t1", "slug": "platform", "name": "platform", "members": 2}]})
}

fn computer() -> Vec<crate::code::CodeProject> {
    vec![
        folder("web", Some("https://github.com/acme/web")),
        folder("checkout", Some("https://github.com/acme/checkout")),
        folder("dotfiles", Some("https://github.com/alice/dotfiles")),
    ]
}

/// Local mode for `org`: the probe answers 404, as a Gateway with projects off does. This computer's folders are known
/// first, as on a real start. Answers the offer's read of the linked repositories when one is sent.
fn local(
    workspace: &Entity<Workspace>,
    backend: &BackendFixture,
    org: &str,
    folders: Vec<crate::code::CodeProject>,
    cx: &mut VisualTestContext,
) {
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.projects = folders;
        cx.notify();
    });
    read(workspace, account(org, "p1"), cx);
    answer(backend, PROBE_PATH, refused(404, "not_found"), cx);
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.projects_mode.mode(), Mode::Local)
    });
}

fn open_dialog(workspace: &Entity<Workspace>, backend: &BackendFixture, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| workspace.open_new_project(window, cx));
    cx.run_until_parked();
    answer(backend, "/v1/github/repositories", Ok(linked()), cx);
    answer(backend, "/v1/orgs/members", Ok(people()), cx);
    answer(backend, "/v1/teams", Ok(teams()), cx);
}

fn type_name(workspace: &Entity<Workspace>, name: &str, cx: &mut VisualTestContext) {
    let name = name.to_string();
    workspace.update_in(cx, |workspace, window, cx| {
        let input = workspace.new_project.as_ref().unwrap().name.clone();
        input.update(cx, |state, cx| state.set_value(name, window, cx));
    });
    cx.run_until_parked();
}

/// What was sent after `from`: no request to a projects path, and no write of any kind.
fn assert_no_project_calls(backend: &BackendFixture, from: usize) {
    let sent = backend.sent();
    for (verb, path) in &sent[from..] {
        assert!(!path.starts_with("/v1/projects"), "Local mode sent {verb:?} {path}");
        assert_eq!(*verb, Verb::Get, "Local mode sent a write: {verb:?} {path}");
    }
}

#[gpui_kit::test]
fn the_dialog_opens_in_local_mode_with_create_off_and_the_reason(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    local(&workspace, &backend, "local-dialog", Vec::new(), cx);
    open_dialog(&workspace, &backend, cx);
    assert!(drawn(cx, "new-project"), "the same dialog as Gateway mode");
    workspace.read_with(cx, |workspace, _| {
        let dialog = workspace.new_project.as_ref().expect("the dialog");
        assert!(
            matches!(dialog.linked, super::new_project::Load::Ready(_)),
            "its lists read"
        );
        assert!(matches!(dialog.people, super::new_project::Load::Ready(_)));
        assert!(workspace.groups.adding.is_none(), "not today's name field");
        assert_eq!(workspace.new_project_local_reason().as_deref(), Some(REASON));
    });
    type_name(&workspace, "Checkout", cx);
    workspace.read_with(cx, |workspace, cx| {
        assert!(workspace.new_project_blocked(cx).is_some(), "Create is off");
        assert!(workspace.can_make_project_here(cx));
    });
    assert!(drawn(cx, "new-project-here"));
    assert!(drawn(cx, "new-project-note"));
    // Create does nothing, and nothing is sent.
    let from = backend.sent().len();
    workspace.update_in(cx, |workspace, window, cx| workspace.submit_new_project(window, cx));
    cx.run_until_parked();
    assert_no_project_calls(&backend, from);
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.new_project.is_some());
        assert!(workspace.project_store.ops.creating.is_none());
    });
    // The "+" menu has Gateway mode's row, with no offline line.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.close_new_project(window, cx);
        workspace.open_overlay(super::overlay::Overlay::AddGroupMenu);
        cx.notify();
    });
    draw(cx);
    assert!(!drawn(cx, "project-new-offline"));
}

#[test]
fn a_projects_folder_is_named_for_it_in_the_apps_projects_folder() {
    use super::new_project::{default_project_folder, folder_name};
    assert_eq!(folder_name("  Checkout "), "Checkout");
    assert_eq!(
        folder_name("web/app: v2"),
        "web-app- v2",
        "no separator splits the folder"
    );
    assert_eq!(folder_name(" .. "), "project");
    assert_eq!(folder_name(""), "project");
    let folder = default_project_folder("Checkout").expect("the app has a data folder");
    assert!(folder.ends_with("projects/Checkout"), "{folder:?}");
    assert!(
        folder.starts_with(crate::paths::data_dir().unwrap()),
        "inside the app's own data folder: {folder:?}"
    );
}

#[gpui_kit::test]
fn the_dialog_has_a_folder_that_follows_the_name_until_one_is_chosen(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    local(&workspace, &backend, "local-folder", Vec::new(), cx);
    open_dialog(&workspace, &backend, cx);
    workspace.read_with(cx, |workspace, cx| {
        assert!(!workspace.can_make_project_here(cx), "off until the name has text");
    });
    type_name(&workspace, "Checkout", cx);
    assert!(drawn(cx, "new-project-folder"), "Local mode shows the Folder field");
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(
            workspace.new_project_folder(cx),
            super::new_project::default_project_folder("Checkout")
        );
        assert!(workspace.can_make_project_here(cx));
    });
    // Choose… picks another folder; the name no longer moves it.
    let chosen = crate::paths::test_root().join("chosen-folder");
    workspace.update_in(cx, |workspace, _, cx| workspace.choose_new_project_folder(cx));
    assert!(cx.did_prompt_for_paths(), "Choose… shows the folder picker");
    let picked = chosen.clone();
    cx.simulate_path_prompt_response(move |options| {
        assert!(options.directories && !options.files && !options.multiple);
        Some(vec![picked])
    });
    cx.run_until_parked();
    type_name(&workspace, "Other name", cx);
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(workspace.new_project_folder(cx), Some(chosen));
    });
}

#[gpui_kit::test]
fn gateway_mode_has_no_folder_field(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "gw-no-folder", cx);
    open_dialog(&workspace, &backend, cx);
    type_name(&workspace, "Checkout", cx);
    assert!(drawn(cx, "new-project"));
    assert!(!drawn(cx, "new-project-folder"), "Gateway mode is unchanged");
}

#[gpui_kit::test]
fn make_it_on_this_computer_adds_its_folder_as_a_code_project(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    local(&workspace, &backend, "local-here", Vec::new(), cx);
    open_dialog(&workspace, &backend, cx);
    type_name(&workspace, "  Checkout ", cx);
    // Without this build's runner nothing can be added: the dialog stays and says why, and no plain project is made.
    workspace.update_in(cx, |workspace, window, cx| workspace.make_project_here(window, cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        let dialog = workspace.new_project.as_ref().expect("the dialog stays");
        assert!(dialog.folder_error.is_some(), "it says why");
        assert!(workspace.groups.groups.projects.is_empty(), "no plain project");
    });
    // With the runner, the folder is made and added as a project; nothing goes to the Gateway.
    let data = crate::paths::test_root().join(format!("runner-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&data).unwrap();
    let scope = workspace.read_with(cx, |workspace, _| workspace.code_scope.clone().unwrap_or_default());
    let (runner, mut events) = crate::code_run::test_runner(data, &scope);
    workspace.update(cx, |workspace, _| workspace.runner = Some(std::rc::Rc::new(runner)));
    let folder = workspace
        .read_with(cx, |workspace, cx| workspace.new_project_folder(cx))
        .expect("a folder");
    let from = backend.sent().len();
    workspace.update_in(cx, |workspace, window, cx| workspace.make_project_here(window, cx));
    cx.run_until_parked();
    assert_no_project_calls(&backend, from);
    assert!(folder.is_dir(), "the folder was made: {folder:?}");
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.new_project.is_none(), "the dialog closed");
        assert!(workspace.groups.groups.projects.is_empty(), "not a plain project");
    });
    // The runner answers on its own thread: wait for it without the test scheduler.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let event = loop {
        match events.try_next() {
            Ok(Some(event @ crate::code_run::CodeEvent::ProjectAdded { .. })) => break event,
            Ok(Some(crate::code_run::CodeEvent::ProjectAddFailed { error, .. })) => panic!("refused: {error}"),
            Ok(Some(_)) => continue,
            _ if std::time::Instant::now() > deadline => panic!("no project was added"),
            _ => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    };
    let crate::code_run::CodeEvent::ProjectAdded { origin, .. } = &event else {
        unreachable!()
    };
    assert_eq!(*origin, Some(workspace.entity_id()), "added for this window");
}

#[gpui_kit::test]
fn the_sheet_opens_in_local_mode_with_import_off(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    local(&workspace, &backend, "local-sheet", computer(), cx);
    answer(&backend, "/v1/github/repositories", Ok(linked()), cx);
    workspace.update_in(cx, |workspace, window, cx| workspace.open_import_sheet(window, cx));
    cx.run_until_parked();
    assert!(drawn(cx, "import-sheet"));
    assert!(drawn(cx, "import-run"));
    assert!(!drawn(cx, "import-joined"), "Local mode can't tell what joined");
    workspace.read_with(cx, |workspace, _| {
        let sheet = workspace.import_sheet.as_ref().expect("the sheet");
        let outcome = |local: &str| {
            sheet
                .plan
                .rows
                .iter()
                .find(|row| row.local == local)
                .map(|row| row.outcome.clone())
                .unwrap()
        };
        // web is in a Gateway project when projects are on; here only its link to Acme is known.
        assert!(matches!(outcome("web"), Outcome::New { .. }));
        assert!(matches!(outcome("checkout"), Outcome::New { .. }));
        assert!(matches!(outcome("dotfiles"), Outcome::Stay(_)));
        assert_eq!(sheet.checked.len(), 2);
    });
    // The rows still answer the person; Import sends nothing and the sheet stays as it was.
    let from = backend.sent().len();
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.set_import_owner("checkout", Owner::Personal, cx);
        workspace.toggle_import_row("web", cx);
        workspace.run_import(cx);
    });
    cx.run_until_parked();
    assert_no_project_calls(&backend, from);
    workspace.read_with(cx, |workspace, _| {
        let sheet = workspace.import_sheet.as_ref().unwrap();
        assert_eq!(sheet.phase, Phase::Review);
        assert!(sheet.runs.is_empty());
        assert_eq!(sheet.owner("checkout"), Owner::Personal);
    });
    // Not now closes it.
    workspace.update_in(cx, |workspace, window, cx| workspace.close_import_sheet(window, cx));
    assert!(!drawn(cx, "import-sheet"));
}

#[gpui_kit::test]
fn nothing_to_import_in_local_mode_says_why(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    local(
        &workspace,
        &backend,
        "local-none",
        vec![folder("dotfiles", Some("https://github.com/alice/dotfiles"))],
        cx,
    );
    answer(&backend, "/v1/github/repositories", Ok(linked()), cx);
    assert!(!drawn(cx, "import-offer"));
    workspace.update_in(cx, |workspace, window, cx| workspace.open_import_sheet(window, cx));
    cx.run_until_parked();
    assert!(drawn(cx, "import-empty"));
}

#[gpui_kit::test]
fn the_local_offer_shows_once_and_its_dismissal_is_kept(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    local(&workspace, &backend, "local-offer", computer(), cx);
    assert!(
        !drawn(cx, "import-offer"),
        "not before the linked repositories are read"
    );
    answer(&backend, "/v1/github/repositories", Ok(linked()), cx);
    assert!(drawn(cx, "import-offer"));
    assert!(
        !drawn(cx, "projects-on-this-computer"),
        "no new head: today's rows stay where they are"
    );
    workspace.update_in(cx, |workspace, _, cx| workspace.dismiss_import_offer(cx));
    assert!(!drawn(cx, "import-offer"));
    assert!(drawn(cx, "import-hint"), "it says where Import went");
    let gateway = scope("local-offer", "p1");
    workspace.read_with(cx, |workspace, _| {
        let groups = &workspace.groups.groups;
        assert!(groups.import_dismissed(&format!("{gateway}{LOCAL_OFFER}")));
        assert!(
            !groups.import_dismissed(&gateway),
            "Gateway mode's offer still shows once"
        );
    });
    // Probed again: it stays away, and no read is spent on it.
    workspace.update_in(cx, |workspace, _, cx| workspace.projects_refresh(cx));
    answer(&backend, PROBE_PATH, refused(404, "not_found"), cx);
    assert!(!waits(&backend, "/v1/github/repositories"));
    assert!(!drawn(cx, "import-offer"));
    // The ⋯ by Projects still opens the sheet.
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.open_overlay(super::overlay::Overlay::LocalHeadMenu);
        cx.notify();
    });
    assert!(drawn(cx, "projects-more"));
    assert!(drawn(cx, "local-head-menu"));
    workspace.update_in(cx, |workspace, window, cx| workspace.open_import_sheet(window, cx));
    cx.run_until_parked();
    assert!(drawn(cx, "import-sheet"));
}

#[gpui_kit::test]
fn the_palette_lists_new_project_in_both_modes(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    local(&workspace, &backend, "local-palette", Vec::new(), cx);
    let titles = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            workspace
                .new_project_rows()
                .into_iter()
                .map(|row| row.title.to_string())
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(titles(&workspace, cx), ["New project"]);
    gateway(&workspace, &backend, "local-palette-gw", cx);
    assert_eq!(titles(&workspace, cx), ["New project"]);
}

#[gpui_kit::test]
fn local_to_gateway_and_back_loses_nothing(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    local(&workspace, &backend, "local-switch", computer(), cx);
    answer(&backend, "/v1/github/repositories", Ok(linked()), cx);
    // A plain project made before (the old name field): it outlives both switches.
    workspace.update_in(cx, |workspace, _, _| {
        workspace.groups.groups.add("Notes", 1);
    });
    workspace.update_in(cx, |workspace, _, cx| workspace.dismiss_import_offer(cx));
    cx.run_until_parked();
    let kept = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            let plain: Vec<String> = workspace
                .groups
                .groups
                .projects
                .iter()
                .map(|project| project.name.clone())
                .collect();
            let folders: Vec<String> = workspace.projects.iter().map(|project| project.id.clone()).collect();
            (plain, folders)
        })
    };
    let before = kept(&workspace, cx);
    assert_eq!(before.0, ["Notes"]);
    // Projects come on: the same account probes 200.
    workspace.update_in(cx, |workspace, _, cx| workspace.projects_refresh(cx));
    answer(&backend, PROBE_PATH, Ok(seeded()), cx);
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.projects_mode.mode(), Mode::Gateway)
    });
    assert_eq!(kept(&workspace, cx), before, "nothing local is dropped");
    assert!(names(&workspace, cx).contains(&"Web App".to_string()));
    let gateway = scope("local-switch", "p1");
    workspace.read_with(cx, |workspace, _| {
        assert!(
            workspace.import_offer_scope().is_some_and(|offer| offer == gateway),
            "Gateway mode keeps its own dismissal"
        );
        assert!(!workspace.groups.groups.import_dismissed(&gateway));
    });
    // And off again.
    workspace.update_in(cx, |workspace, _, cx| workspace.projects_refresh(cx));
    answer(&backend, PROBE_PATH, refused(404, "not_found"), cx);
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.projects_mode.mode(), Mode::Local);
        assert!(
            workspace
                .groups
                .groups
                .import_dismissed(&format!("{gateway}{LOCAL_OFFER}"))
        );
    });
    assert_eq!(kept(&workspace, cx), before);
}

/// Every Local flow, against the scripted Backend: the "+" menu, the palette's row, the dialog with its pickers, Create,
/// Make it on this computer, the offer, Not now, the ⋯ menu, the sheet with its rows, and Import. After the probe that
/// told the mode, nothing reads or writes `/v1/projects`, and nothing is written at all.
#[gpui_kit::test]
fn local_mode_never_reads_projects_or_writes(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    local(&workspace, &backend, "local-quiet", computer(), cx);
    let probes = backend
        .sent()
        .iter()
        .filter(|(_, path)| path.starts_with("/v1/projects"))
        .count();
    assert_eq!(probes, 1, "only the probe that told the mode");
    let from = backend.sent().len();
    answer(&backend, "/v1/github/repositories", Ok(linked()), cx);
    assert!(drawn(cx, "import-offer"));
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.open_overlay(super::overlay::Overlay::AddGroupMenu);
        cx.notify();
    });
    draw(cx);
    workspace.update_in(cx, |workspace, _, cx| {
        assert!(!workspace.new_project_rows().is_empty());
        workspace.close_overlay();
        cx.notify();
    });
    open_dialog(&workspace, &backend, cx);
    type_name(&workspace, "Checkout", cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.toggle_new_project_picker(Picker::Repos, window, cx);
        let super::new_project::Load::Ready(linked) = &workspace.new_project.as_ref().unwrap().linked else {
            panic!("linked")
        };
        let repo = linked
            .iter()
            .find(|repo| repo.full_name == "acme/checkout")
            .unwrap()
            .clone();
        workspace.toggle_new_project_repo(repo, cx);
        workspace.toggle_new_project_picker(Picker::People, window, cx);
        let super::new_project::Load::Ready(people) = &workspace.new_project.as_ref().unwrap().people else {
            panic!("people")
        };
        let who = people.iter().find(|who| who.id == "u3").unwrap().clone();
        workspace.toggle_new_project_member(who, cx);
        workspace.set_new_project_owner(Owner::Personal, cx);
        workspace.set_new_project_owner(Owner::Company, cx);
    });
    assert!(drawn(cx, "new-project"));
    workspace.update_in(cx, |workspace, window, cx| workspace.submit_new_project(window, cx));
    cx.run_until_parked();
    // Make it on this computer adds a folder on this computer only (no runner here, so it says why and stays).
    workspace.update_in(cx, |workspace, window, cx| workspace.make_project_here(window, cx));
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, window, cx| workspace.close_new_project(window, cx));
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.open_overlay(super::overlay::Overlay::LocalHeadMenu);
        cx.notify();
    });
    assert!(drawn(cx, "local-head-menu"));
    workspace.update_in(cx, |workspace, window, cx| workspace.open_import_sheet(window, cx));
    cx.run_until_parked();
    assert!(drawn(cx, "import-sheet"));
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.set_import_owner("web", Owner::Personal, cx);
        workspace.run_import(cx);
    });
    cx.run_until_parked();
    assert!(drawn(cx, "import-sheet"));
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.close_import_sheet(window, cx);
        workspace.dismiss_import_offer(cx);
    });
    cx.run_until_parked();
    draw(cx);
    assert_no_project_calls(&backend, from);
    assert!(project_writes(&backend).is_empty());
}
