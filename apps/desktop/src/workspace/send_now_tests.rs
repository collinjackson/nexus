//! Enter, Cmd+Enter and Send now's keys in a Code session's composer, as each message reaches the session's server.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use crate::code::CodeProject;
use crate::workspace::code_view::CodeView;
use crate::workspace::machine_source::MachineSource;
use crate::workspace::runs::Runs;
use crate::workspace::session_keys::tests::session;
use crate::workspace::{Auth, View, Workspace};

type Calls = Arc<Mutex<Vec<(&'static str, Value)>>>;

/// A signed-in workspace with one Code session open, whose commands go to `Calls`.
fn workspace(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext, Calls) {
    cx.update(gpui_kit::init);
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let calls: Calls = Arc::default();
    let sent = calls.clone();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            Arc::new(gateway),
            events,
            arrivals,
            false,
            MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = gpui_kit::Task::ready(());
        workspace.auth = Auth::SignedIn;
        workspace.projects = vec![CodeProject {
            id: "project".into(),
            name: "project".into(),
            branch: None,
            pinned: false,
            remotes: Vec::new(),
            sessions: vec![session("keys")],
            machine: None,
            added_at: 0,
        }];
        let runs = Runs::deferred(
            "test-machine",
            Arc::new(move |command, args| {
                sent.lock().unwrap().push((command, args));
                let (send, receive) = futures::channel::oneshot::channel();
                let _ = send.send(Ok(Value::Null));
                receive
            }),
        );
        workspace.run_fixtures.insert("keys".into(), runs);
        let mut view = CodeView::new("keys".into(), window, cx);
        view.loaded = true;
        workspace.view = View::Code(view);
        workspace
    });
    cx.run_until_parked();
    (workspace, cx, calls)
}

/// Types `text` in the composer, presses `keys`, and returns what the session's server was asked.
fn press(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, calls: &Calls, text: &str, keys: &str) -> Value {
    calls.lock().unwrap().clear();
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.composer.update(cx, |state, cx| {
            state.set_value(text, window, cx);
            state.focus(window, cx);
        });
        workspace.composer_empty = false;
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes(keys);
    // The send leaves on the runtime's own thread.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        cx.run_until_parked();
        if let Some((_, args)) = calls.lock().unwrap().iter().find(|(command, _)| *command == "wb_send") {
            return args.clone();
        }
        assert!(
            Instant::now() < deadline,
            "{keys} sent nothing: {:?}",
            calls.lock().unwrap()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[gpui_kit::test]
fn enter_queues_cmd_enter_joins_the_turn_and_send_now_forces_it(cx: &mut TestAppContext) {
    let (workspace, cx, calls) = workspace(cx);
    let (join, force) = if cfg!(target_os = "macos") {
        ("cmd-enter", "ctrl-enter")
    } else {
        ("ctrl-enter", "ctrl-shift-enter")
    };
    let sent = press(&workspace, cx, &calls, "after this turn", "enter");
    assert_eq!(
        sent,
        json!({ "threadId": "keys", "text": "after this turn", "images": [], "files": [], "queued": true })
    );
    let sent = press(&workspace, cx, &calls, "into this turn", join);
    assert_eq!(
        sent,
        json!({ "threadId": "keys", "text": "into this turn", "images": [], "files": [] })
    );
    let sent = press(&workspace, cx, &calls, "right now", force);
    assert_eq!(
        sent,
        json!({ "threadId": "keys", "text": "right now", "images": [], "files": [], "queued": true, "force": true })
    );
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(
            workspace.composer.read(cx).value().as_ref(),
            "",
            "Send now's keys type no new line"
        );
    });
}
