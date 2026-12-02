//! New project against a scripted Backend, drawn: each state of the dialog, its writes and their keys.
#[path = "project_writes_harness.rs"]
mod harness;
#[path = "team_sessions/test_backend.rs"]
mod test_backend;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use harness::*;
use serde_json::json;

use super::Workspace;
use super::new_project::{Load, NewProjectDialog, Picker};
use crate::gateway::Verb;
use crate::models::project_create::Owner;
use crate::projects_mode::Mode;

fn people() -> serde_json::Value {
    json!({"members": [
        {"userId": "p1", "email": "alice@acme.test", "name": "Alice Admin", "role": "owner"},
        {"userId": "u2", "email": "bob@acme.test", "name": "Bob Ortiz", "role": "admin"},
        {"userId": "u3", "email": "carol@acme.test", "name": "Carol Platt", "role": "member"}
    ]})
}

fn teams() -> serde_json::Value {
    json!({"teams": [{"id": "t1", "slug": "platform", "name": "platform", "members": 2}]})
}

/// The open dialog.
fn dialog(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<NewProjectDialog> {
    workspace.read_with(cx, |workspace, _| {
        workspace.groups.new_project.as_ref().expect("the dialog").0.clone()
    })
}

fn is_open(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    workspace.read_with(cx, |workspace, _| workspace.groups.new_project.is_some())
}

/// Why Create is off, if it is.
fn blocked(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<&'static str> {
    let dialog = dialog(workspace, cx);
    dialog.read_with(cx, |dialog, cx| dialog.blocked(cx))
}

/// Open the dialog and answer its three reads.
fn open(workspace: &Entity<Workspace>, backend: &BackendFixture, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| workspace.open_new_project(window, cx));
    cx.run_until_parked();
    answer(backend, LINKED_REPOS, Ok(linked()), cx);
    answer(backend, ORG_MEMBERS, Ok(people()), cx);
    answer(backend, TEAMS, Ok(teams()), cx);
}

fn type_name(workspace: &Entity<Workspace>, name: &str, cx: &mut VisualTestContext) {
    let name = name.to_string();
    let dialog = dialog(workspace, cx);
    dialog.update_in(cx, |dialog, window, cx| {
        dialog.name.update(cx, |state, cx| state.set_value(name, window, cx));
    });
    cx.run_until_parked();
}

/// Pick `full_name` and add `person` (by id), as the person would.
fn fill(workspace: &Entity<Workspace>, full_name: &str, person: &str, cx: &mut VisualTestContext) {
    let (full_name, person) = (full_name.to_string(), person.to_string());
    let dialog = dialog(workspace, cx);
    dialog.update_in(cx, |dialog, window, cx| {
        dialog.toggle_picker(Picker::Repos, window, cx);
        let Load::Ready(linked) = &dialog.linked else {
            panic!("linked")
        };
        let repo = linked.iter().find(|repo| repo.full_name == full_name).unwrap().clone();
        dialog.toggle_repo(repo, cx);
        dialog.toggle_picker(Picker::People, window, cx);
        let Load::Ready(people) = &dialog.people else {
            panic!("people")
        };
        let who = people.iter().find(|who| who.id == person).unwrap().clone();
        dialog.toggle_member(who, cx);
    });
}

fn submit(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    let dialog = dialog(workspace, cx);
    dialog.update_in(cx, |dialog, window, cx| dialog.submit(window, cx));
    cx.run_until_parked();
}

fn set_owner(workspace: &Entity<Workspace>, owner: Owner, cx: &mut VisualTestContext) {
    let dialog = dialog(workspace, cx);
    dialog.update_in(cx, |dialog, _, cx| dialog.set_owner(owner, cx));
}

fn toggle_picker(workspace: &Entity<Workspace>, picker: Picker, cx: &mut VisualTestContext) {
    let dialog = dialog(workspace, cx);
    dialog.update_in(cx, |dialog, window, cx| dialog.toggle_picker(picker, window, cx));
}

fn made(id: &str, name: &str) -> nexus_client::Result<serde_json::Value> {
    Ok(json!({"id": id, "name": name, "role": "admin", "ownerKind": "org", "repos": []}))
}

#[gpui_kit::test]
fn a_new_project_is_made_with_its_repo_and_member_then_opens(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-ok", cx);
    open(&workspace, &backend, cx);
    assert!(drawn(cx, "new-project"));
    type_name(&workspace, "Checkout", cx);
    fill(&workspace, "acme/checkout", "u3", cx);
    toggle_picker(&workspace, Picker::Repos, cx);
    // The person's GitHub can't be asked here: no marks, and the line that says why only with no sign-in.
    assert!(drawn(cx, "new-project-repo-picker"));
    submit(&workspace, cx);
    let create = write(&backend, PROBE_PATH, made("chk", "Checkout"), cx);
    assert_eq!(create.verb, Verb::Post);
    assert_eq!(create.body, Some(json!({"name": "Checkout"})));
    assert!(create.key.is_some(), "each step carries its own key");
    let added = write(&backend, &repo("chk", "github:7"), Ok(json!({"id": "chk"})), cx);
    assert_eq!(added.verb, Verb::Put);
    let joined = write(&backend, &member("chk", "user", "u3"), Ok(json!({})), cx);
    assert_eq!(joined.body, Some(json!({"role": "member"})));
    assert_ne!(create.key, added.key);
    assert_ne!(added.key, joined.key);
    // The dialog closed, the project shows at once and opens, and the list is read again.
    assert!(!is_open(&workspace, cx));
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(workspace.org_scope.projects_mode.read(cx).made(), Some("gw:chk"));
    });
    assert_eq!(names(&workspace, cx)[0], "Checkout");
    assert!(drawn(cx, "project-gw:chk"));
    assert!(waits(&backend, PROBE_PATH));
}

#[gpui_kit::test]
fn a_taken_name_is_refused_in_place_and_typing_clears_it(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-taken", cx);
    open(&workspace, &backend, cx);
    type_name(&workspace, "Web App", cx);
    submit(&workspace, cx);
    write(&backend, PROBE_PATH, refused(409, "project_slug_taken"), cx);
    assert!(drawn(cx, "new-project-name-error"));
    assert!(
        project_writes(&backend).is_empty(),
        "nothing else is sent: nothing was made"
    );
    assert!(is_open(&workspace, cx));
    assert!(blocked(&workspace, cx).is_none(), "a new try is allowed");
    type_name(&workspace, "Web App 2", cx);
    assert!(!drawn(cx, "new-project-name-error"));
}

#[gpui_kit::test]
fn too_many_projects_is_said_and_the_other_owner_may_try(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-limit", cx);
    open(&workspace, &backend, cx);
    type_name(&workspace, "Checkout", cx);
    submit(&workspace, cx);
    write(&backend, PROBE_PATH, refused(409, "project_limit"), cx);
    assert!(drawn(cx, "new-project-refused"));
    assert!(blocked(&workspace, cx).is_some(), "Create is off for the same owner");
    set_owner(&workspace, Owner::Personal, cx);
    assert!(!drawn(cx, "new-project-refused"));
    assert!(blocked(&workspace, cx).is_none());
}

#[gpui_kit::test]
fn a_failed_repo_is_retried_alone_with_its_first_key(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-partial", cx);
    open(&workspace, &backend, cx);
    type_name(&workspace, "Checkout", cx);
    fill(&workspace, "acme/checkout", "u3", cx);
    submit(&workspace, cx);
    write(&backend, PROBE_PATH, made("chk", "Checkout"), cx);
    let first = write(
        &backend,
        &repo("chk", "github:7"),
        refused(409, "repository_not_linked"),
        cx,
    );
    // The member still goes; the project stays, with what is missing.
    write(&backend, &member("chk", "user", "u3"), Ok(json!({})), cx);
    assert!(drawn(cx, "new-project-partial"));
    assert_eq!(
        names(&workspace, cx)[0],
        "Checkout",
        "the project is kept, never deleted"
    );
    workspace.update_in(cx, |workspace, _, cx| {
        workspace
            .org_scope
            .projects_mode
            .update(cx, |mode, cx| mode.retry_create(cx))
    });
    cx.run_until_parked();
    assert_eq!(
        project_writes(&backend),
        [repo("chk", "github:7")],
        "only the missing step"
    );
    let again = write(&backend, &repo("chk", "github:7"), Ok(json!({})), cx);
    assert_eq!(
        again.key, first.key,
        "the step keeps its key, so the Gateway applies it once"
    );
    assert!(!is_open(&workspace, cx));
}

#[gpui_kit::test]
fn a_gap_left_on_the_group_is_finished_from_its_line(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-gap", cx);
    open(&workspace, &backend, cx);
    type_name(&workspace, "Checkout", cx);
    fill(&workspace, "acme/checkout", "u3", cx);
    submit(&workspace, cx);
    write(&backend, PROBE_PATH, made("chk", "Checkout"), cx);
    let first = write(&backend, &repo("chk", "github:7"), offline(), cx);
    write(&backend, &member("chk", "user", "u3"), Ok(json!({})), cx);
    let open_dialog = dialog(&workspace, cx);
    open_dialog.update_in(cx, |dialog, window, cx| dialog.open_partial(window, cx));
    cx.run_until_parked();
    assert!(drawn(cx, "project-gap"));
    workspace.update_in(cx, |workspace, _, cx| workspace.retry_gap("chk", cx));
    cx.run_until_parked();
    let again = write(&backend, &repo("chk", "github:7"), Ok(json!({})), cx);
    assert_eq!(again.key, first.key);
    assert!(!drawn(cx, "project-gap"));
}

#[gpui_kit::test]
fn only_me_hides_people_and_sends_a_personal_project(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-personal", cx);
    open(&workspace, &backend, cx);
    type_name(&workspace, "Spikes", cx);
    fill(&workspace, "acme/web", "u3", cx);
    assert!(drawn(cx, "new-project-add-people"));
    set_owner(&workspace, Owner::Personal, cx);
    assert!(
        !drawn(cx, "new-project-add-people"),
        "a personal project has only its owner"
    );
    assert!(drawn(cx, "new-project-personal-line"));
    submit(&workspace, cx);
    let create = write(
        &backend,
        PROBE_PATH,
        Ok(json!({"id": "sp", "name": "Spikes", "ownerKind": "person", "repos": []})),
        cx,
    );
    assert_eq!(create.body, Some(json!({"name": "Spikes", "ownerKind": "person"})));
    write(&backend, &repo("sp", "github:1"), Ok(json!({})), cx);
    assert!(
        project_writes(&backend).iter().all(|path| !path.contains("/members/")),
        "no member is added"
    );
}

#[gpui_kit::test]
fn offline_create_is_off_with_the_reason_and_nothing_is_queued(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-offline", cx);
    workspace.update_in(cx, |workspace, _, cx| workspace.projects_refresh(cx));
    answer(&backend, PROBE_PATH, offline(), cx);
    // The "+" menu greys New project with why.
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.open_overlay(super::overlay::Overlay::AddGroupMenu);
        cx.notify();
    });
    assert!(drawn(cx, "project-new-offline"));
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.close_overlay();
        cx.notify();
    });
    workspace.update_in(cx, |workspace, window, cx| workspace.open_new_project(window, cx));
    cx.run_until_parked();
    type_name(&workspace, "Checkout", cx);
    submit(&workspace, cx);
    assert!(!writes(&backend, PROBE_PATH), "nothing is sent offline");
    assert_eq!(
        blocked(&workspace, cx),
        Some("You're offline. Create waits until Nexus reconnects.")
    );
    assert!(drawn(cx, "new-project"));
}

#[gpui_kit::test]
fn an_answer_for_another_account_is_dropped(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-a", cx);
    open(&workspace, &backend, cx);
    type_name(&workspace, "Checkout", cx);
    submit(&workspace, cx);
    let left = backend.take_verb(Verb::Post, PROBE_PATH);
    // Another organization meanwhile.
    crate::projects_mode::save(&scope("create-b", "p1"), Mode::Gateway).unwrap();
    *backend.marker.lock().unwrap() = Some("account-b".into());
    read(&workspace, account("create-b", "p1"), cx);
    answer(&backend, PROBE_PATH, Ok(json!({"data": []})), cx);
    let _ = left.answer.send(made("chk", "Checkout"));
    cx.run_until_parked();
    assert!(names(&workspace, cx).is_empty(), "A's project never shows in B");
    assert!(!is_open(&workspace, cx), "the dialog went with its account");
    workspace.read_with(cx, |workspace, cx| {
        assert!(workspace.org_scope.projects_mode.read(cx).creating().is_none());
    });
    assert!(
        project_writes(&backend).iter().all(|path| !path.contains("/repos/")),
        "no later step is sent"
    );
}

#[gpui_kit::test]
fn local_mode_keeps_its_own_new_project(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    read(&workspace, account("create-local", "p1"), cx);
    answer(&backend, PROBE_PATH, refused(404, "not_found"), cx);
    workspace.update_in(cx, |workspace, window, cx| workspace.open_new_project(window, cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(workspace.org_scope.projects_mode.read(cx).mode(), Mode::Local);
        assert!(workspace.groups.new_project.is_none(), "no dialog in Local mode");
        assert!(workspace.groups.adding.is_some(), "today's name field");
    });
    assert!(!drawn(cx, "new-project"));
    // The "+" menu reads as today, with no offline line, and no read went to the Gateway's projects.
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.groups.adding = None;
        workspace.open_overlay(super::overlay::Overlay::AddGroupMenu);
        cx.notify();
    });
    assert!(!drawn(cx, "project-new-offline"));
    assert!(!waits(&backend, LINKED_REPOS));
}

fn picker(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<Picker> {
    let dialog = dialog(workspace, cx);
    dialog.read_with(cx, |dialog, _| dialog.picker)
}

/// Click the middle of what `selector` drew.
fn click(cx: &mut VisualTestContext, selector: &'static str) {
    draw(cx);
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    cx.run_until_parked();
}

/// Each picker closes on a press anywhere else in the dialog, and stays open for a press inside it.
#[gpui_kit::test]
fn a_press_outside_a_picker_closes_it(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-away", cx);
    open(&workspace, &backend, cx);
    for (which, trigger, inside) in [
        (Picker::People, "new-project-add-people", "new-project-people-picker"),
        (Picker::Repos, "new-project-add-repo", "new-project-repo-picker"),
    ] {
        click(cx, trigger);
        assert_eq!(picker(&workspace, cx), Some(which), "{trigger} opens its picker");
        // Its search field (a row picks, and picking a person closes it).
        draw(cx);
        let box_ = cx.debug_bounds(inside).expect(inside);
        let search = box_.origin + gpui_kit::point(gpui_kit::px(60.), gpui_kit::px(20.));
        cx.simulate_click(search, gpui_kit::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(picker(&workspace, cx), Some(which), "a press inside keeps it");
        // The dialog's title, away from both fields.
        draw(cx);
        let panel = cx.debug_bounds("new-project").expect("the dialog");
        let title = panel.origin + gpui_kit::point(gpui_kit::px(40.), gpui_kit::px(30.));
        cx.simulate_click(title, gpui_kit::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(
            picker(&workspace, cx),
            None,
            "a press elsewhere closes {trigger}'s picker"
        );
        assert!(is_open(&workspace, cx), "the dialog stays");
    }
}

/// The people picker stays open while the person picks, and says what is picked; Done closes it.
#[gpui_kit::test]
fn picking_keeps_the_people_picker_open_until_done(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-pick", cx);
    open(&workspace, &backend, cx);
    click(cx, "new-project-add-people");
    draw(cx);
    let before = (
        cx.debug_bounds("new-project"),
        cx.debug_bounds("new-project-candidate-u3"),
    );
    click(cx, "new-project-candidate-t1");
    draw(cx);
    assert_eq!(
        (
            cx.debug_bounds("new-project"),
            cx.debug_bounds("new-project-candidate-u3")
        ),
        before,
        "a pick changes neither the dialog nor the checklist under the pointer"
    );
    click(cx, "new-project-candidate-u3");
    assert_eq!(
        picker(&workspace, cx),
        Some(Picker::People),
        "a pick keeps the picker open"
    );
    let dialog = dialog(&workspace, cx);
    dialog.read_with(cx, |dialog, _| {
        assert_eq!(dialog.members.len(), 2);
        assert_eq!(dialog.picked_summary(), "platform and 1 person");
    });
    // A second press on a picked row takes it off.
    click(cx, "new-project-candidate-u3");
    dialog.read_with(cx, |dialog, _| assert_eq!(dialog.picked_summary(), "platform"));
    click(cx, "new-project-people-done");
    assert_eq!(picker(&workspace, cx), None);
    assert!(drawn(cx, "new-project-member-t1"));
}

/// Everyone adds each person of the organization once, with its one role; the creator and the organization's owners
/// and admins are not written (they are admins of every project already).
#[gpui_kit::test]
fn everyone_adds_each_person_once_with_its_role(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-everyone", cx);
    open(&workspace, &backend, cx);
    type_name(&workspace, "Checkout", cx);
    click(cx, "new-project-add-people");
    click(cx, "new-project-candidate-u3");
    click(cx, "new-project-candidate-everyone");
    click(cx, "new-project-people-done");
    assert!(drawn(cx, "new-project-member-everyone"));
    assert!(
        !drawn(cx, "new-project-member-u3"),
        "Everyone holds the person picked before"
    );
    let dialog = dialog(&workspace, cx);
    dialog.update_in(cx, |dialog, _, cx| {
        dialog.set_everyone_role(crate::models::project_create::MemberRole::Admin, cx)
    });
    submit(&workspace, cx);
    write(&backend, PROBE_PATH, made("chk", "Checkout"), cx);
    let joined = write(&backend, &member("chk", "user", "u3"), Ok(json!({})), cx);
    assert_eq!(joined.body, Some(json!({"role": "admin"})));
    let members: Vec<String> = project_writes(&backend)
        .into_iter()
        .filter(|path| path.contains("/members/"))
        .collect();
    assert!(
        members.is_empty(),
        "one write per person, none for p1 or u2: {members:?}"
    );
}

/// Clear drops every pick, Everyone and teams alike; the creator stays.
#[gpui_kit::test]
fn clear_drops_every_pick(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-clear", cx);
    open(&workspace, &backend, cx);
    assert!(!drawn(cx, "new-project-clear-people"), "nothing to clear yet");
    click(cx, "new-project-add-people");
    click(cx, "new-project-candidate-t1");
    click(cx, "new-project-candidate-everyone");
    click(cx, "new-project-people-done");
    click(cx, "new-project-clear-people");
    let dialog = dialog(&workspace, cx);
    dialog.read_with(cx, |dialog, _| {
        assert!(dialog.members.is_empty() && dialog.everyone.is_none());
    });
    assert!(!drawn(cx, "new-project-member-everyone"));
    assert!(drawn(cx, "new-project-you"));
}

/// Every part of the dialog, drawn: a part that sets a second hover style panics only when drawn.
#[gpui_kit::test]
fn every_state_of_the_dialog_draws(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-parts", cx);
    workspace.update_in(cx, |workspace, window, cx| workspace.open_new_project(window, cx));
    cx.run_until_parked();
    draw(cx);
    answer(&backend, LINKED_REPOS, Ok(json!({"repositories": []})), cx);
    answer(&backend, ORG_MEMBERS, Ok(people()), cx);
    answer(&backend, TEAMS, Ok(teams()), cx);
    assert!(drawn(cx, "new-project-no-repos"));
    toggle_picker(&workspace, Picker::People, cx);
    assert!(drawn(cx, "new-project-people-picker"));
    type_name(&workspace, "Checkout", cx);
    submit(&workspace, cx);
    assert!(drawn(cx, "new-project-note"), "the step being saved");
    write(&backend, PROBE_PATH, made("chk", "Checkout"), cx);
}
