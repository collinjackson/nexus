//! The Assistant's routines in the sidebar. Under the Assistant row, after its errands, one row per routine, indented
//! 16 px: "↻", its title, and its next run ("9:00 tomorrow"), "Paused", or "Last run failed" in the failed colour. A
//! row opens the Routines view on that routine, with its runs.
//!
//! The list is read when the account is known, when an answer in the chat ends, when the Routines view reads it, and a
//! minute after the soonest next run, so a row shows each run's result. With routines off at the agent API (404, or
//! 503 `routines_off`), or with none kept, the rows are not drawn. A failed read keeps the rows it had.

use futures::StreamExt as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{View, Workspace};
use crate::agent::Call;
use crate::pages::PageId;
use crate::pages::assistant_views::{Gather, RoutinesNoted};
use crate::palette::Palette;
use nexus_desktop_core::agent_routines::{self as words, Read, Routine};

impl Workspace {
    /// Read the routines again, for the sidebar's rows.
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

    /// The list is known: the sidebar's rows follow it, and the next read waits for the soonest run.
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

    /// The routines under the sidebar's Assistant row: indented 16 px, 28 px high, "↻", the title, and what ends the
    /// row. None while there is none.
    pub(super) fn render_routine_rows(&self, palette: Palette, cx: &mut Context<Self>) -> Option<Div> {
        if self.assistant.routines.is_empty() {
            return None;
        }
        let here = matches!(self.view, View::Page(PageId::AgentRoutines));
        let current = here.then_some(self.assistant.open_routine.as_deref()).flatten();
        let rows = words::rows(&self.assistant.routines);
        Some(
            v_flex()
                .gap(px(1.))
                .children(
                    self.assistant
                        .routines
                        .iter()
                        .zip(rows)
                        .enumerate()
                        .map(|(at, (routine, row))| {
                            let selected = current == Some(routine.id.as_str());
                            let id = routine.id.clone();
                            h_flex()
                                .id(("assistant-routine", at))
                                .debug_selector(move || format!("assistant-routine-{at}"))
                                .h(px(28.))
                                .pl(px(26.))
                                .pr(px(10.))
                                .gap(px(8.))
                                .rounded(px(8.))
                                .text_size(px(13.))
                                .cursor_pointer()
                                .when(selected, |row| row.bg(palette.selected).text_color(palette.foreground))
                                .when(!selected, |row| {
                                    row.text_color(palette.muted).hover(|style| style.bg(palette.hover))
                                })
                                .child(
                                    div()
                                        .flex_none()
                                        .w(px(14.))
                                        .text_size(px(13.))
                                        .text_color(if row.failed {
                                            palette.status_failed
                                        } else {
                                            palette.icon
                                        })
                                        .child("↻"),
                                )
                                .child(div().flex_1().min_w(px(0.)).truncate().child(row.title))
                                .children(row.trail.map(|trail| {
                                    div()
                                        .flex_none()
                                        .text_size(px(11.5))
                                        .text_color(if row.failed { palette.destructive } else { palette.faint })
                                        .child(trail)
                                }))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_assistant(PageId::AgentRoutines, Some(id.clone()), window, cx)
                                }))
                        }),
                ),
        )
    }
}
