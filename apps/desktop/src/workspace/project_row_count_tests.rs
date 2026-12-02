//! A project row's session count: drawn when the project has sessions, and no empty space for it when it has none.

use crate::code::CodeSession;
use crate::workspace::{CodeProject, Workspace};
use gpui_kit::{Entity, Task, TestAppContext, VisualTestContext};

fn session(id: &str, project: &str) -> CodeSession {
    let summary = serde_json::from_value(serde_json::json!({
        "id": id, "projectId": project, "title": id, "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0.0,
        "nexusSessions": [], "contextTokens": null, "contextWindow": null,
        "createdAt": 0, "updatedAt": 1, "archived": false
    }))
    .unwrap();
    CodeSession::of(summary)
}

fn project(id: &str, sessions: Vec<CodeSession>) -> CodeProject {
    CodeProject {
        id: id.into(),
        name: id.into(),
        branch: Some("main".into()),
        pinned: false,
        remotes: vec![],
        machine: None,
        added_at: 0,
        empty_workspace: false,
        sessions,
    }
}

fn fixture(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let (gateway, _gateway_events) = crate::gateway::Gateway::start();
    let (_send, events) = futures::channel::mpsc::unbounded();
    let (_arrive, arrivals) = futures::channel::mpsc::unbounded();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            std::sync::Arc::new(gateway),
            events,
            arrivals,
            false,
            crate::workspace::machine_source::MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = Task::ready(());
        workspace
    });
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.auth = crate::workspace::Auth::SignedIn;
        workspace.view = crate::workspace::View::Chat;
        workspace.projects = vec![
            project("busy", vec![session("one", "busy"), session("two", "busy")]),
            project("empty", vec![]),
        ];
        workspace.sidebar.edit(cx, |sidebar, _| {
            sidebar.folded_projects.insert("busy".into());
            sidebar.folded_projects.insert("empty".into());
        });
        cx.notify();
    });
    cx.run_until_parked();
    (workspace, cx)
}

#[gpui_kit::test]
fn an_empty_project_keeps_no_space_for_a_count(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (_workspace, cx) = fixture(cx);
    assert!(
        cx.debug_bounds("project-count-busy").is_some(),
        "a project with sessions shows its count"
    );
    assert!(
        cx.debug_bounds("project-count-empty").is_none(),
        "a project with no sessions has no count slot"
    );
}
