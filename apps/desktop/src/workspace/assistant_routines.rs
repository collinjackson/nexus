//! The Assistant's routines, for its conversation list. Each routine posts to its own conversation, titled with the
//! routine's name, so the list (`assistant_conversations.rs`) shows one row per routine before the conversations: "↻",
//! its title, and its next run ("9:00 tomorrow"), "Paused", or "Last run failed" in the failed colour. A row opens the
//! Routines view on that routine, with its runs.
//!
//! The list is read when the account is known, when the conversation list opens, when an answer in the chat ends,
//! when the Routines view reads it, and a minute after the soonest next run, so a row shows each run's result. With
//! routines off at the agent API (404, or 503 `routines_off`), or with none kept, the list shows no routine rows. A
//! failed read keeps the rows it had.

use futures::StreamExt as _;
use gpui_kit::*;

use super::Workspace;
use super::overlay::OverlaySlot as _;
use crate::agent::Call;
use crate::pages::assistant_views::{Gather, RoutinesNoted};
use nexus_desktop_core::agent_routines::{self as words, Read, Routine};

impl Workspace {
    /// Read the routines again, for the conversation list's rows.
    pub(super) fn refresh_routines(&mut self, cx: &mut Context<Self>) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        if !self.assistant_available() {
            return;
        }
        let base = nexus_desktop_core::agent::base_url(
            crate::desktop_settings::load().agents_api_url.as_deref(),
            &crate::gateway::app_gateway_url(),
        );
        let crate::agent::Stream { mut chunks, _stop } = account_gateway.agent(base, Call::routines());
        let scope = self.assistant_scope();
        self.assistant._routines_read = Some(cx.spawn(async move |this, cx| {
            let _stop = _stop;
            let mut gather = Gather::default();
            let mut reply = None;
            while let Some(chunk) = chunks.next().await {
                if let Some(done) = gather.push(chunk) {
                    reply = Some(done);
                    break;
                }
            }
            let Some(reply) = reply else { return };
            this.update(cx, |workspace, cx| {
                // Another account since: its own read lists its routines.
                if workspace.assistant_scope() != scope {
                    return;
                }
                match words::list_read(reply.status, reply.body.as_ref()) {
                    Read::Ok((routines, _)) => workspace.set_routines(routines, cx),
                    Read::Off => workspace.set_routines(Vec::new(), cx),
                    Read::Failed { status, error } => {
                        eprintln!("nexus-desktop-gpui: the routines could not be read: {status} {error:?}");
                    }
                }
            })
            .ok();
        }));
    }

    /// The list is known: the conversation list's rows follow it, and the next read waits for the soonest run.
    pub(super) fn set_routines(&mut self, routines: Vec<Routine>, cx: &mut Context<Self>) {
        self.assistant._routines_next = words::refresh_after(&routines, chrono::Utc::now()).map(|after| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(after).await;
                this.update(cx, |workspace, cx| workspace.refresh_routines(cx)).ok();
            })
        });
        if self.assistant.routines != routines {
            self.assistant.routines = routines;
            cx.notify();
        }
    }

    /// What the Routines view read, or the routine it shows.
    pub(super) fn routines_noted(&mut self, noted: RoutinesNoted, cx: &mut Context<Self>) {
        match noted {
            RoutinesNoted::Listed(routines) => self.set_routines(routines, cx),
            RoutinesNoted::Opened(id) => {
                if self.assistant.open_routine != id {
                    self.assistant.open_routine = id;
                    cx.notify();
                }
            }
        }
    }

    /// A routine's row in the conversation list: the list closes and the Routines view opens on that routine.
    pub(super) fn open_listed_routine(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay.close_conversation_list();
        self.open_assistant(crate::pages::PageId::AgentRoutines, Some(id), window, cx);
        cx.notify();
    }
}
