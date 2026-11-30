//! What the person's message does while the session's turn is under way ([`Arrival`]), and "Send now" for a queued
//! message ([`Workbench::queue_force`]). Forced, the message goes first in the queue and the turn under way stops, so
//! the agent runs it as its next turn. A message sent into the turn (`Arrival::Join`) can't be taken back: the agent
//! has it at once. A queued one can, until it goes.

use crate::event::WbEvent;
use crate::{Result, Workbench};

/// What the person's message does while the session's turn is under way. While no turn runs, each starts one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Arrival {
    /// It joins the turn: the agent has it at once, and reads it at its next step.
    #[default]
    Join,
    /// It waits for the turn to end, and can be rewritten, sent now or taken back until then.
    Queue,
    /// It goes next, now: first in the queue, and the turn under way stops ([`Workbench::queue_force`]).
    Force,
}

impl Arrival {
    /// From a call's `queued` and `force` flags (`wb_send`). An older app sends only `queued`.
    pub fn of(queued: bool, force: bool) -> Self {
        match (queued, force) {
            (_, true) => Self::Force,
            (true, false) => Self::Queue,
            (false, false) => Self::Join,
        }
    }

    /// The message waits behind the turn under way rather than joining it.
    pub fn queued(self) -> bool {
        !matches!(self, Self::Join)
    }
}

impl Workbench {
    /// Sends the queued message numbered `seq` next, now: it goes first in the queue, and the turn under way stops, so
    /// the agent runs it as its next turn, ahead of the rest of the queue. A paused queue has no turn to stop: the
    /// message starts one ([`Workbench::queue_steer`]).
    pub fn queue_force(&self, thread_id: &str, seq: i64) -> Result<()> {
        if self.force_waiting(thread_id, seq)? {
            Ok(())
        } else {
            Err("That message is no longer waiting: the agent already has it.".into())
        }
    }

    /// [`Workbench::queue_force`] for the message just sent (`Arrival::Force`). One that found no turn under way
    /// started its own, and one the turn's end took meanwhile is already going: neither is an error.
    pub(crate) fn force_if_waiting(&self, thread_id: &str, seq: i64) -> Result<()> {
        self.force_waiting(thread_id, seq).map(drop)
    }

    /// [`Workbench::queue_force`]: false, with nothing done, when message `seq` no longer waits. The check and the move
    /// hold the lock together, so a turn that ends between them can't take the message twice.
    fn force_waiting(&self, thread_id: &str, seq: i64) -> Result<bool> {
        let Some(live) = self.live(thread_id) else {
            return Ok(false);
        };
        let before = {
            let mut state = live.state();
            if state.stop.is_some() {
                return Err("The agent is stopping, so that message can't go now.".into());
            }
            let Ok(at) = Self::waiting(&mut state, seq) else {
                return Ok(false);
            };
            if state.paused {
                drop(state);
                return self.queue_steer(thread_id, seq).map(|()| true);
            }
            // The queued message now first, as the session shows it: the next one with a `User` event.
            let before = state
                .turns
                .iter()
                .find(|turn| turn.held.is_some() && turn.seq.is_some())
                .and_then(|turn| turn.seq)
                .filter(|first| *first != seq);
            // Right behind the turn under way, ahead of a turn Nexus reserved for itself too.
            if let Some(turn) = state.turns.remove(at) {
                let next = state.turns.len().min(1);
                state.turns.insert(next, turn);
            }
            before
        };
        if let Some(before) = before {
            self.append(
                thread_id,
                WbEvent::QueueMove {
                    seq,
                    before: Some(before),
                },
            )?;
        }
        self.interrupt(thread_id).map(|()| true)
    }
}

#[cfg(test)]
mod tests {
    use super::Arrival;

    #[test]
    fn an_older_apps_flags_still_mean_what_they_did() {
        assert_eq!(Arrival::of(false, false), Arrival::Join);
        assert_eq!(Arrival::of(true, false), Arrival::Queue);
        assert_eq!(Arrival::of(true, true), Arrival::Force);
        assert_eq!(Arrival::of(false, true), Arrival::Force);
        assert!(!Arrival::Join.queued());
        assert!(Arrival::Queue.queued() && Arrival::Force.queued());
    }
}
