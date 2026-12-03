//! Which device controls the open session: "Controlled from iPhone · 2 min ago" beside its title, while this computer
//! ran a command from another of the person's devices there in the last ten minutes (`Workbench::controlled_from`).
//! The workbench records each verified sender; this asks it when the session changes, and again while the line shows,
//! so its time moves and it goes once it is old.

use std::time::{Duration, Instant};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::session_sync::control::ControlledFrom;

use super::{View, Workspace, glyph};
use crate::palette::Palette;

/// How long an answer stands before the open session asks again, unless the session changed first.
const ASK_EVERY: Duration = Duration::from_secs(20);
/// A session that changes as its agent works asks at most this often.
const ASK_GAP: Duration = Duration::from_secs(1);

/// The open session's last answer.
#[derive(Default)]
pub(super) struct ControlledFromState {
    /// The session last asked about and its `updated_at` then, and when it was asked.
    asked: Option<(String, i64, Instant)>,
    answer: Option<ControlledFrom>,
    _ask: Option<Task<()>>,
    /// A draw due once a change within [`ASK_GAP`] may be asked about.
    later: Option<Task<()>>,
}

impl ControlledFromState {
    /// The line for session `id` at `now`, from the last answer about it.
    pub(super) fn line(&self, id: &str, now: i64) -> Option<String> {
        let (asked, _, _) = self.asked.as_ref()?;
        if asked != id {
            return None;
        }
        self.answer.as_ref()?.line(now)
    }

    /// How long until `id` at `updated` is asked about again: zero for now, None while the last answer stands.
    fn wait(&self, id: &str, updated: i64) -> Option<Duration> {
        let Some((asked, at, when)) = &self.asked else {
            return Some(Duration::ZERO);
        };
        let elapsed = when.elapsed();
        if asked != id || elapsed >= ASK_EVERY {
            Some(Duration::ZERO)
        } else if *at != updated {
            Some(ASK_GAP.saturating_sub(elapsed))
        } else {
            None
        }
    }
}

impl Workspace {
    /// Asks this computer's workbench who controlled the open session, when it changed or the last answer is old. A
    /// server's or the cloud's session answers its own phones: none is asked.
    pub(super) fn probe_controlled_from(&mut self, cx: &mut Context<Self>) {
        let View::Code(view) = &self.view else {
            return;
        };
        let Some(session) = self.session_by_id(&view.id).filter(|session| session.machine.is_none()) else {
            return;
        };
        let (id, updated) = (session.id.clone(), session.updated_at);
        match self.controlled_from.wait(&id, updated) {
            None => return,
            Some(wait) if !wait.is_zero() => {
                // Asked a moment ago: draw again once the gap passed, so this change is asked about too.
                if self.controlled_from.later.is_none() {
                    self.controlled_from.later = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(wait).await;
                        let _ = this.update(cx, |this, cx| {
                            this.controlled_from.later = None;
                            cx.notify();
                        });
                    }));
                }
                return;
            }
            Some(_) => {}
        }
        let Some(runs) = self.runs(&id) else {
            return;
        };
        if self
            .controlled_from
            .asked
            .as_ref()
            .is_some_and(|(asked, _, _)| *asked != id)
        {
            self.controlled_from.answer = None;
        }
        self.controlled_from.asked = Some((id.clone(), updated, Instant::now()));
        let answer = runs.call("wb_control_recent", serde_json::json!({ "threadId": id }));
        self.controlled_from._ask = Some(cx.spawn(async move |this, cx| {
            let answer: Option<ControlledFrom> = answer
                .await
                .ok()
                .and_then(Result::ok)
                .and_then(|value| serde_json::from_value(value).ok())
                .flatten();
            let shown = answer.is_some();
            let _ = this.update(cx, |this, cx| {
                let current = &mut this.controlled_from;
                if current.asked.as_ref().is_some_and(|(asked, _, _)| *asked == id) && current.answer != answer {
                    current.answer = answer;
                    cx.notify();
                }
            });
            // While it shows, draw again once the answer is old: that asks again, and the time moves.
            if shown {
                cx.background_executor().timer(ASK_EVERY).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            }
        }));
    }

    /// "Controlled from iPhone · 2 min ago" for session `id`, while that is recent.
    pub(super) fn controlled_from_line(&self, id: &str) -> Option<String> {
        self.controlled_from.line(id, crate::code::now_ms())
    }
}

/// The quiet tag beside the title: a phone's icon and the line.
pub(super) fn controlled_from_tag(line: String, palette: Palette) -> Div {
    h_flex()
        .flex_none()
        .gap(px(4.))
        .debug_selector(|| "title-controlled-from".into())
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(palette.faint)
        .child(glyph(Lucide::Smartphone, palette.faint).size(px(12.)))
        .child(div().max_w(px(260.)).truncate().child(line))
}

#[cfg(test)]
mod tests {
    use super::*;
    // `gpui_kit::*` brings GPUI's own `test` attribute: the standard one is meant here.
    use core::prelude::v1::test;

    fn answered(id: &str, at: i64) -> ControlledFromState {
        ControlledFromState {
            asked: Some((id.into(), 0, Instant::now())),
            answer: Some(ControlledFrom {
                device_id: "dev_phone".into(),
                name: Some("iPhone".into()),
                at,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn the_open_session_says_which_phone_controlled_it_lately() {
        let at = 1_000_000_000;
        let state = answered("session-a", at);
        assert_eq!(
            state.line("session-a", at + 2 * 60_000).as_deref(),
            Some("Controlled from iPhone · 2 min ago")
        );
        assert_eq!(state.line("session-b", at), None, "an answer about another session");
        assert_eq!(
            state.line("session-a", at + 10 * 60_000),
            None,
            "ten minutes on it goes"
        );
        assert_eq!(
            ControlledFromState::default().line("session-a", at),
            None,
            "not asked yet"
        );
    }

    #[test]
    fn asks_again_when_the_session_changes_or_the_answer_is_old() {
        let asked_at = |ago: Duration| ControlledFromState {
            asked: Some(("session-a".into(), 0, Instant::now() - ago)),
            ..Default::default()
        };
        let now = Some(Duration::ZERO);
        let fresh = answered("session-a", 0);
        assert_eq!(fresh.wait("session-a", 0), None, "the answer stands");
        assert!(
            fresh
                .wait("session-a", 1)
                .is_some_and(|wait| !wait.is_zero() && wait <= ASK_GAP),
            "the session changed a moment after it asked: once the gap passed"
        );
        assert_eq!(
            asked_at(ASK_GAP).wait("session-a", 1),
            now,
            "the session changed: a command may have run"
        );
        assert_eq!(fresh.wait("session-b", 0), now, "another session");
        assert_eq!(ControlledFromState::default().wait("session-a", 0), now);
        assert_eq!(asked_at(ASK_EVERY).wait("session-a", 0), now, "an old answer");
    }
}
