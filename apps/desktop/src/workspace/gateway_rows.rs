//! The rows Gateway mode adds to the sidebar (`gateway_groups.rs`): the offline line, skeleton rows while the list or a
//! group's cloud sessions load, a group's inline error and its linked folders, the "On this computer" head, a
//! session's "local" tag, the Gateway project's menu and rename, and the hidden projects under "Archived".

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::code_dock::menu_box;
use super::gateway_groups::gateway_id;
use super::overlay::OverlaySlot as _;
use super::sidebar::{ROW, ROW_TEXT, menu_row, menu_row_still, small_button};
use super::{Workspace, glyph};
use crate::code::CodeProject;
use crate::i18n::tr;
use crate::machines::CloudView;
use crate::palette::Palette;

/// Why a Gateway write is off while offline.
pub(super) const OFFLINE_REASON: &str = "You're offline. Changes are off until Nexus reconnects.";

/// The Gateway project whose name is edited in its row.
pub(super) struct ProjectRenaming {
    pub id: String,
    pub input: Entity<InputState>,
    _subscription: Subscription,
}

/// A grey bar of a skeleton row.
fn bar(width: f32, height: f32, palette: Palette) -> Div {
    div()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .rounded(px(4.))
        .bg(palette.selected)
}

/// The row a quiet line sits in: 12 px text with a 12 px icon.
fn quiet(id: impl Into<ElementId>, icon: Lucide, color: Hsla, palette: Palette) -> Stateful<Div> {
    h_flex()
        .id(id)
        .min_h(px(24.))
        .px(px(8.))
        .gap(px(8.))
        .items_center()
        .text_size(px(12.))
        .line_height(px(17.))
        .text_color(palette.muted)
        .child(glyph(icon, color).size(px(12.)))
}

/// A session on this computer, in a Gateway group: cloud is the default, so only local work is tagged (P-154).
pub(super) fn local_tag(palette: Palette) -> AnyElement {
    h_flex()
        .flex_none()
        .gap(px(4.))
        .items_center()
        .text_size(px(11.))
        .text_color(palette.faint)
        .child(glyph(Lucide::Laptop, palette.faint).size(px(12.)))
        .child(tr("local"))
        .into_any_element()
}

impl Workspace {
    /// "Offline · Last updated 10:42" under Projects, while the list is the saved one and the Gateway can't be reached.
    pub(super) fn render_offline_line(&self, palette: Palette) -> Option<AnyElement> {
        if !self.projects_offline() {
            return None;
        }
        let read_at = self.gateway_projects()?.read_at_ms;
        Some(
            quiet("projects-offline", Lucide::CloudOff, palette.icon, palette)
                .debug_selector(|| "projects-offline".into())
                .child(crate::project_store::offline_line(read_at))
                .into_any_element(),
        )
    }

    /// Gateway mode before any list: three skeleton project rows, replaced as the list arrives.
    pub(super) fn render_gateway_loading(&self, palette: Palette) -> AnyElement {
        v_flex()
            .debug_selector(|| "projects-loading".into())
            .children([104., 72., 88.].into_iter().map(|width| {
                h_flex()
                    .h(px(ROW))
                    .px(px(8.))
                    .gap(px(8.))
                    .child(bar(16., 12., palette))
                    .child(bar(width, 8., palette))
            }))
            .into_any_element()
    }

    /// The head of this computer's projects that match no Gateway project.
    pub(super) fn render_local_head(&self, palette: Palette) -> AnyElement {
        h_flex()
            .debug_selector(|| "projects-on-this-computer".into())
            .h(px(28.))
            .mt(px(16.))
            .pl(px(8.))
            .text_xs()
            .text_color(palette.faint)
            .child(tr("On this computer"))
            .into_any_element()
    }

    /// The one line under a Gateway project whose write the Gateway refused, with Rename to try again.
    pub(super) fn render_gateway_error(
        &self,
        lead: &CodeProject,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = gateway_id(&lead.id)?.to_string();
        let error = self.project_store.error_of(&id)?;
        let (gw, name) = (lead.id.clone(), lead.name.clone());
        Some(
            h_flex()
                .id(SharedString::from(format!("project-error-{id}")))
                .debug_selector(|| "project-error".into())
                .items_start()
                .gap(px(8.))
                .pl(px(32.))
                .pr(px(8.))
                .pt(px(2.))
                .pb(px(6.))
                .text_size(px(12.))
                .line_height(px(17.))
                .text_color(palette.muted)
                .child(
                    div()
                        .pt(px(2.5))
                        .child(glyph(Lucide::X, palette.status_failed).size(px(12.))),
                )
                .child(
                    div().flex_1().min_w(px(0.)).child(error).child(
                        div()
                            .id(SharedString::from(format!("project-error-rename-{id}")))
                            .text_color(palette.foreground)
                            .cursor_pointer()
                            .child(tr("Rename"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.begin_project_rename(&gw, &name, window, cx)
                            })),
                    ),
                )
                .into_any_element(),
        )
    }

    /// A linked folder as its group's first quiet row: the laptop and its path.
    pub(super) fn render_linked_folder(&self, local: &str, path: SharedString, palette: Palette) -> AnyElement {
        h_flex()
            .id(SharedString::from(format!("linked-folder-{local}")))
            .debug_selector(|| "linked-folder".into())
            .h(px(ROW))
            .pl(px(48.))
            .pr(px(8.))
            .gap(px(8.))
            .text_size(px(12.))
            .text_color(palette.faint)
            .child(glyph(Lucide::Laptop, palette.faint).size(px(12.)))
            .child(div().flex_1().min_w(px(0.)).truncate().child(path))
            .into_any_element()
    }

    /// A Gateway group's cloud sessions not read yet: a skeleton row each while their machine connects; one line with
    /// Retry when a machine could not be read. Asleep and connected ones show their rows as in Local mode.
    pub(super) fn render_waiting_gateway(
        &self,
        group: &str,
        machines: Vec<&CloudView>,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        use nexus_remote::machine::Status;
        let mut rows = Vec::new();
        let mut failed: Vec<(String, bool)> = Vec::new();
        for machine in machines {
            let asleep = crate::cloud::words::is_asleep(&machine.info);
            match &machine.status {
                Status::Connecting { .. } if !asleep => rows.push(
                    h_flex()
                        .debug_selector(|| "cloud-skeleton".into())
                        .h(px(ROW))
                        .pl(px(48.))
                        .pr(px(8.))
                        .gap(px(8.))
                        .child(bar(112., 8., palette))
                        .child(div().flex_1())
                        .child(bar(20., 8., palette))
                        .into_any_element(),
                ),
                Status::Connected { .. } | Status::Connecting { .. } => {
                    rows.push(self.cloud_row(machine, 24., palette, cx).into_any_element())
                }
                _ if asleep => rows.push(self.cloud_row(machine, 24., palette, cx).into_any_element()),
                _ => failed.push((
                    machine.id.clone(),
                    machine.info.state == crate::cloud::CloudState::Failed,
                )),
            }
        }
        if !failed.is_empty() {
            rows.push(
                quiet(
                    SharedString::from(format!("cloud-failed-{group}")),
                    Lucide::X,
                    palette.status_failed,
                    palette,
                )
                .debug_selector(|| "cloud-failed".into())
                .h(px(ROW))
                .pl(px(40.))
                // One row: the sentence gives way, Retry always shows.
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .child(tr("Couldn't load cloud sessions.")),
                )
                .child(
                    div()
                        .flex_none()
                        .id(SharedString::from(format!("cloud-failed-retry-{group}")))
                        .text_color(palette.foreground)
                        .cursor_pointer()
                        .child(tr("Retry"))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            for (id, failed) in &failed {
                                let _ = match crate::cloud::get() {
                                    Some(cloud) if *failed => cloud.retry(id),
                                    _ => crate::machines::get().reconnect(id),
                                };
                            }
                            cx.notify();
                        })),
                )
                .into_any_element(),
            );
        }
        rows
    }

    /// A Gateway project's name in its row, or the field that edits it.
    pub(super) fn render_gateway_name(&self, lead: &CodeProject) -> AnyElement {
        match &self.project_renaming {
            // A click in the field edits it: it never reaches the row, which would fold the project.
            Some(renaming) if renaming.id == lead.id => div()
                .id("project-rename")
                .flex_1()
                .min_w(px(0.))
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(Input::new(&renaming.input).appearance(false))
                .into_any_element(),
            _ => div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .child(lead.name.clone())
                .into_any_element(),
        }
    }

    /// Edit Gateway project `lead`'s name in its row: Enter saves it, a click away or Escape keeps the old one.
    pub(super) fn begin_project_rename(&mut self, lead: &str, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay.close_project_menu();
        self.project_store.clear_errors();
        if self.projects_offline() {
            return;
        }
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_value(name.to_string(), window, cx);
            state
        });
        let subscription = cx.subscribe_in(&input, window, |this, state, event: &InputEvent, _, cx| match event {
            InputEvent::PressEnter { .. } => {
                let name = state.read(cx).value().to_string();
                if let Some(renaming) = this.project_renaming.take()
                    && let Some(id) = gateway_id(&renaming.id)
                {
                    this.rename_gateway_project(id, name, cx);
                }
                cx.notify();
            }
            InputEvent::Blur => {
                this.project_renaming = None;
                cx.notify();
            }
            _ => {}
        });
        input.update(cx, |state, cx| state.focus(window, cx));
        self.project_renaming = Some(ProjectRenaming {
            id: lead.to_string(),
            input,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// The "+" of a Gateway group: its tooltip says where the session runs, and a group with no copy that answers
    /// starts one in the cloud on its first repository.
    pub(super) fn open_new_in_gateway(
        &mut self,
        lead: &CodeProject,
        ready: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(project) = ready {
            self.open_new_code_in(project, window, cx);
            return;
        }
        let Some(repo) = lead.remotes.first().and_then(|remote| crate::links::repo_ref(remote)) else {
            return;
        };
        self.open_new_code(window, cx);
        self.cloud_ui.on = true;
        self.cloud_ui.repo = Some(crate::cloud::CloudRepo {
            name: repo.path.clone(),
            url: format!("https://{}/{}", repo.host, repo.path),
            private: false,
            pushed_at: None,
        });
        self.focus_composer(window, cx);
        cx.notify();
    }

    /// A Gateway project's menu: Pin, Hide on this computer and Rename, then its cloud parts. Pin and Hide are this
    /// computer's; Rename and the parts go to the Gateway, so they are off while offline, with the reason.
    pub(super) fn render_gateway_project_actions(
        &self,
        lead: &CodeProject,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let id = gateway_id(&lead.id).unwrap_or_default().to_string();
        let (pin_icon, pin_label) = if lead.pinned {
            (Lucide::PinOff, tr("Unpin project"))
        } else {
            (Lucide::Pin, tr("Pin project"))
        };
        let pin = {
            let (id, pinned) = (id.clone(), lead.pinned);
            menu_row("project-pin", pin_icon, pin_label, palette).on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.pin_gateway_project(&id, !pinned, cx);
            }))
        };
        let hide = {
            let id = id.clone();
            menu_row("project-hide", Lucide::EyeOff, tr("Hide on this computer"), palette).on_click(cx.listener(
                move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.hide_gateway_project(&id, true, cx);
                },
            ))
        };
        let rename = if self.projects_offline() {
            menu_row_still("project-rename", Lucide::Pencil, tr("Rename"), palette)
                .opacity(0.4)
                .cursor_default()
                .on_click(|_, _, cx| cx.stop_propagation())
        } else {
            let (lead, name) = (lead.id.clone(), lead.name.clone());
            menu_row("project-rename", Lucide::Pencil, tr("Rename"), palette).on_click(cx.listener(
                move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.begin_project_rename(&lead, &name, window, cx);
                },
            ))
        };
        div().absolute().right_0().top(px(ROW)).child(
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(2.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(
                        menu_box(SharedString::from(format!("project-menu-{}", lead.id)), 220., palette)
                            .text_size(px(ROW_TEXT))
                            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                                this.overlay.close_project_menu();
                                cx.notify();
                            }))
                            .child(pin)
                            .child(hide)
                            .child(rename)
                            .children(self.render_project_cloud_parts(palette)),
                    ),
            )
            .with_priority(1),
        )
    }

    /// The Gateway projects hidden on this computer, at the top of "Archived", each with Show.
    pub(super) fn render_hidden_gateway_rows(&self, palette: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.hidden_gateway_projects()
            .into_iter()
            .map(|project| {
                let id = project.id.clone();
                h_flex()
                    .id(SharedString::from(format!("hidden-project-{id}")))
                    .debug_selector(|| "hidden-project".into())
                    .h(px(ROW))
                    .pl(px(24.))
                    .pr(px(8.))
                    .gap(px(8.))
                    .text_size(px(ROW_TEXT))
                    .text_color(palette.secondary)
                    .child(glyph(Lucide::Folder, palette.icon))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .child(self.project_store.name_of(project)),
                    )
                    .child(
                        small_button(
                            SharedString::from(format!("hidden-project-show-{id}")),
                            Lucide::Eye,
                            palette,
                        )
                        .tooltip(|window, cx| Tooltip::new(tr("Show in the sidebar")).build(window, cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.hide_gateway_project(&id, false, cx);
                        })),
                    )
                    .into_any_element()
            })
            .collect()
    }
}
