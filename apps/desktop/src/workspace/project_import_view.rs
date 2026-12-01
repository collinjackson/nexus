//! How Import local projects looks (design `pag_efI7bKnKBTc3`, M5): the "On this computer" head with its ⋯ menu, the
//! one-time offer card under it, the line after Not now, and the sheet (600 wide, New project's shell): a row per local
//! project with what will happen, then each row's progress, the summary, a failed row with why and Retry. Also a made
//! project's line under its group when a step did not save (`project_writes.rs`). Local mode (the "Local mode" page of
//! the same design) puts the ⋯ on the Projects head and the offer at the list's foot, and greys Import with the reason.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::Input;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::code_dock::menu_box;
use super::gateway_groups::gateway_id;
use super::new_project::Load;
use super::new_project_view::{checkbox, dialog_shell, line, title_row};
use super::overlay::{Overlay, OverlaySlot as _};
use super::project_dialog::view::project_button;
use super::project_import_run::Phase;
use super::project_writes::StepState;
use super::sidebar::{ROW_TEXT, menu_row, menu_row_still, small_button};
use super::{Workspace, glyph};
use crate::code::CodeProject;
use crate::i18n::tr;
use crate::palette::Palette;
use crate::project_create::Owner;
use crate::project_import::Outcome;

fn quiet(text: impl Into<SharedString>, palette: Palette) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(17.))
        .text_color(palette.faint)
        .child(text.into())
}

impl Workspace {
    /// The head of this computer's projects that match no Gateway project, with its ⋯ (Import), and the offer once.
    pub(super) fn render_local_head(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let open = self.overlay.local_head_menu();
        let head = h_flex()
            .id("projects-on-this-computer")
            .debug_selector(|| "projects-on-this-computer".into())
            .group("local-head")
            .relative()
            .h(px(28.))
            .mt(px(16.))
            .pl(px(8.))
            .pr(px(2.))
            .text_xs()
            .text_color(palette.faint)
            .child(div().flex_1().child(tr("On this computer")))
            .child(
                small_button("local-head-more", Lucide::Ellipsis, palette)
                    .debug_selector(|| "local-head-more".into())
                    .when(!open, |button| {
                        button.invisible().group_hover("local-head", |style| style.visible())
                    })
                    .when(open, |button| button.bg(palette.selected))
                    .tooltip(|window, cx| Tooltip::new(tr("More")).build(window, cx))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_overlay(Overlay::LocalHeadMenu);
                        cx.notify();
                    })),
            )
            .when(open, |head| head.child(self.render_local_head_menu(palette, cx)));
        v_flex()
            .child(head)
            .children(self.render_import_hint("Import them later from this ⋯ menu.", palette))
            .children(self.import_offer_shown().then(|| self.render_import_offer(palette, cx)))
            .into_any_element()
    }

    /// The line after Not now, for six seconds: where Import went.
    fn render_import_hint(&self, text: &'static str, palette: Palette) -> Option<Stateful<Div>> {
        self.import_hint_until
            .is_some_and(|until| std::time::Instant::now() < until)
            .then(|| {
                line("import-hint", Lucide::Info, palette.icon, text, palette)
                    .debug_selector(|| "import-hint".into())
                    .px(px(8.))
                    .pt(px(2.))
            })
    }

    /// Local mode (design `pag_efI7bKnKBTc3`, L-MENU): the Projects head's ⋯, left of its +, shown on hover. Its menu is
    /// Gateway mode's. None in Gateway mode, which has the "On this computer" head instead.
    pub(super) fn render_local_projects_more(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.projects_mode.mode().gateway() || self.account_gateway().is_none() {
            return None;
        }
        let open = self.overlay.local_head_menu();
        Some(
            div()
                .relative()
                .child(
                    small_button("projects-more", Lucide::Ellipsis, palette)
                        .debug_selector(|| "projects-more".into())
                        .size(px(28.))
                        .when(!open, |button| {
                            button.invisible().group_hover("projects-head", |style| style.visible())
                        })
                        .when(open, |button| button.bg(palette.selected))
                        .tooltip(|window, cx| Tooltip::new(tr("More")).build(window, cx))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_overlay(Overlay::LocalHeadMenu);
                            cx.notify();
                        })),
                )
                .when(open, |anchor| anchor.child(self.render_local_head_menu(palette, cx)))
                .into_any_element(),
        )
    }

    /// Local mode (L-OFFER): the offer and the line after Not now, at the foot of Projects, so no row moves.
    pub(super) fn render_local_offer_foot(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.projects_mode.mode().gateway() {
            return None;
        }
        let hint = self.render_import_hint("Import them later from the ⋯ by Projects.", palette);
        let offer = self.import_offer_shown().then(|| self.render_import_offer(palette, cx));
        if hint.is_none() && offer.is_none() {
            return None;
        }
        Some(v_flex().pt(px(4.)).children(hint).children(offer).into_any_element())
    }

    fn render_local_head_menu(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let label = format!("Import into {}…", self.org_shown());
        let item = if self.projects_offline() {
            menu_row_still("local-head-import", Lucide::Import, label, palette)
                .opacity(0.4)
                .cursor_default()
                .on_click(|_, _, cx| cx.stop_propagation())
                .into_any_element()
        } else {
            menu_row("local-head-import", Lucide::Import, label, palette)
                .on_click(cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.open_import_sheet(window, cx);
                }))
                .into_any_element()
        };
        div().absolute().right_0().top(px(28.)).child(
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(2.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(
                        menu_box("local-head-menu", 240., palette)
                            .debug_selector(|| "local-head-menu".into())
                            .text_size(px(ROW_TEXT))
                            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                                this.overlay.close_local_head_menu();
                                cx.notify();
                            }))
                            .child(item)
                            .children(self.projects_offline().then(|| {
                                line(
                                    "local-head-offline",
                                    Lucide::Info,
                                    palette.icon,
                                    super::gateway_rows::OFFLINE_REASON,
                                    palette,
                                )
                                .px(px(8.))
                                .pb(px(4.))
                            })),
                    ),
            )
            .with_priority(1),
        )
    }

    /// The one-time card: what can join, with Review and Not now.
    fn render_import_offer(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let count = self
            .project_store
            .linked_for_offer()
            .flatten()
            .map(|linked| self.import_movable(linked))
            .unwrap_or(0);
        let org = self.org_shown();
        let title = if count == 1 {
            format!("1 project here can join {org}")
        } else {
            format!("{count} projects here can join {org}")
        };
        v_flex()
            .id("import-offer")
            .debug_selector(|| "import-offer".into())
            .mx(px(0.))
            .my(px(4.))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(12.))
            .bg(palette.hover)
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(palette.muted)
            .child(
                div()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.foreground)
                    .child(title),
            )
            .child(format!(
                "Link them or make them projects in {org}. Nothing here is deleted."
            ))
            .child(
                h_flex()
                    .gap(px(6.))
                    .pt(px(8.))
                    .child(
                        project_button("import-offer-review", "Review", true, true, palette)
                            .h(px(26.))
                            .px(px(10.))
                            .text_size(px(12.))
                            .on_click(cx.listener(|this, _, window, cx| this.open_import_sheet(window, cx))),
                    )
                    .child(
                        project_button("import-offer-dismiss", "Not now", false, true, palette)
                            .h(px(26.))
                            .px(px(10.))
                            .text_size(px(12.))
                            .on_click(cx.listener(|this, _, _, cx| this.dismiss_import_offer(cx))),
                    ),
            )
            .into_any_element()
    }

    /// A made project's line under its group: what did not save, and Retry.
    pub(super) fn render_gap_line(
        &self,
        lead: &CodeProject,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = gateway_id(&lead.id)?.to_string();
        let (text, running) = self.gap_line(&id)?;
        let retry = id.clone();
        Some(
            h_flex()
                .id(SharedString::from(format!("project-gap-{id}")))
                .debug_selector(|| "project-gap".into())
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
                    div().flex_1().min_w(px(0.)).child(text).child(
                        div()
                            .id(SharedString::from(format!("project-gap-retry-{id}")))
                            .debug_selector(|| "project-gap-retry".into())
                            .text_color(if running || self.projects_offline() {
                                palette.faint
                            } else {
                                palette.foreground
                            })
                            .when(!running && !self.projects_offline(), |retry_link| {
                                retry_link.cursor_pointer()
                            })
                            .child(if running { "Retrying…" } else { "Retry" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.retry_gap(&retry, cx);
                            })),
                    ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn render_import_sheet(
        &self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let sheet = self.import_sheet.as_ref()?;
        let reveal = super::new_project_view::dialog_reveal(sheet.opened, cx.background_executor().now());
        let org = self.org_shown();
        let title: SharedString = match sheet.phase {
            Phase::Finished if sheet.failed() == 0 => format!("Imported into {org}").into(),
            _ => format!("Import into {org}").into(),
        };
        let running = sheet.phase == Phase::Running;
        let body = match (&sheet.linked, sheet.phase) {
            (Load::Loading, _) => quiet("Reading what can join…", palette).pt(px(8.)).into_any_element(),
            (Load::Failed(why), _) => line(
                "import-failed-read",
                Lucide::X,
                palette.status_failed,
                why.clone(),
                palette,
            )
            .into_any_element(),
            (Load::Ready(_), Phase::Finished) if sheet.failed() == 0 => self.render_import_summary(palette),
            (Load::Ready(_), Phase::Review) if sheet.plan.movable() == 0 => self.render_import_empty(palette),
            (Load::Ready(_), _) => self.render_import_rows(palette, cx),
        };
        let panel = v_flex()
            .id("import-sheet-panel")
            .child(title_row(
                "import-sheet-close",
                title,
                !running,
                palette,
                cx.listener(|this, _, window, cx| this.close_import_sheet(window, cx)),
            ))
            .child(
                div()
                    .id("import-sheet-scroll")
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h(px(0.))
                    .px(px(24.))
                    .pb(px(20.))
                    .child(body),
            )
            .child(self.render_import_footer(palette, cx));
        Some(dialog_shell(
            "import-sheet",
            600.,
            palette,
            reveal,
            window,
            cx.listener(|this, _, window, cx| this.close_import_sheet(window, cx)),
            panel,
        ))
    }

    fn render_import_rows(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(sheet) = &self.import_sheet else {
            return div().into_any_element();
        };
        let review = sheet.phase == Phase::Review;
        let mut rows = v_flex();
        if review && !sheet.plan.joined.is_empty() {
            let names = sheet.plan.joined.join(" and ");
            let verb = if sheet.plan.joined.len() == 1 {
                "already joined its project"
            } else {
                "already joined their projects"
            };
            rows = rows.child(
                line(
                    "import-joined",
                    Lucide::Link,
                    palette.icon,
                    format!("{names} {verb} by git remote."),
                    palette,
                )
                .debug_selector(|| "import-joined".into())
                .pb(px(8.)),
            );
        }
        for row in &sheet.plan.rows {
            let run = sheet.runs.get(&row.local);
            // Once it runs, the sheet shows only the rows that move.
            if !review && run.is_none() {
                continue;
            }
            let moves = row.outcome.moves();
            let checked = sheet.checked.contains(&row.local);
            let local = row.local.clone();
            let mark: AnyElement = match run.map(|run| &run.state) {
                None => checkbox(checked && moves, moves, palette).mt(px(1.)).into_any_element(),
                Some(StepState::Done) => glyph(Lucide::Check, palette.status_running)
                    .size(px(16.))
                    .into_any_element(),
                Some(StepState::Running) => glyph(Lucide::LoaderCircle, palette.muted)
                    .size(px(16.))
                    .into_any_element(),
                Some(StepState::Waiting) => div()
                    .size(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(px(6.)).rounded_full().bg(palette.border))
                    .into_any_element(),
                Some(StepState::Failed(_)) => glyph(Lucide::X, palette.status_failed).size(px(16.)).into_any_element(),
            };
            let outcome: SharedString = match (run, &row.outcome) {
                (Some(run), _) if matches!(run.state, StepState::Failed(_)) => match &run.state {
                    StepState::Failed(why) => format!("Not done. {why}").into(),
                    _ => unreachable!(),
                },
                (Some(run), Outcome::Link { .. }) if run.state == StepState::Done => format!(
                    "Linked to {}",
                    run.project.as_ref().map(|(_, name)| name.as_str()).unwrap_or_default()
                )
                .into(),
                (Some(run), Outcome::New { repo }) if run.state == StepState::Done => {
                    format!("Made, with {}", repo.full_name).into()
                }
                (Some(run), Outcome::New { repo }) if run.state == StepState::Running => {
                    if run.project.is_some() {
                        format!("Adding {}…", repo.full_name).into()
                    } else {
                        format!("Making the project, then adding {}…", repo.full_name).into()
                    }
                }
                (Some(run), _) if run.state == StepState::Waiting => "Waiting".into(),
                (_, Outcome::Link { .. }) => "Links to a project. Its repo is in several; pick one.".into(),
                (_, Outcome::New { repo }) => format!("Becomes a new project with {}", repo.full_name).into(),
                (_, Outcome::Stay(why)) => format!("Stays on this computer: {why}").into(),
            };
            let failed = run.is_some_and(|run| matches!(run.state, StepState::Failed(_)));
            let side: Option<AnyElement> = match (&row.outcome, review) {
                (Outcome::Link { choices }, true) if checked => {
                    let pick = sheet.pick(&row.local);
                    let name = choices
                        .iter()
                        .find(|(id, _)| Some(id) == pick.as_ref())
                        .map(|(_, name)| name.clone())
                        .unwrap_or_default();
                    let local = local.clone();
                    Some(
                        h_flex()
                            .id(SharedString::from(format!("import-pick-{}", row.local)))
                            .debug_selector(|| "import-pick".into())
                            .gap(px(4.))
                            .h(px(24.))
                            .px(px(8.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(palette.border)
                            .text_size(px(12.))
                            .text_color(palette.secondary)
                            .when(choices.len() > 1, |pick| {
                                pick.cursor_pointer().hover(|style| style.bg(palette.hover))
                            })
                            .child(name)
                            .when(choices.len() > 1, |pick| {
                                pick.child(glyph(Lucide::ChevronsUpDown, palette.icon).size(px(12.)))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.cycle_import_pick(&local, cx)
                            }))
                            .into_any_element(),
                    )
                }
                (Outcome::New { .. }, true) if checked && !self.personal_org() => {
                    let company = sheet.owner(&row.local) == Owner::Company;
                    let (a, b) = (local.clone(), local.clone());
                    Some(
                        h_flex()
                            .p(px(2.))
                            .gap(px(2.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(palette.border)
                            .text_size(px(12.))
                            .child(
                                small_segment(
                                    SharedString::from(format!("import-company-{}", row.local)),
                                    self.org_shown(),
                                    company,
                                    palette,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.set_import_owner(&a, Owner::Company, cx)
                                })),
                            )
                            .child(
                                small_segment(
                                    SharedString::from(format!("import-personal-{}", row.local)),
                                    "Only me".into(),
                                    !company,
                                    palette,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.set_import_owner(&b, Owner::Personal, cx)
                                })),
                            )
                            .into_any_element(),
                    )
                }
                _ => None,
            };
            let name_field = run
                .filter(|run| run.name_refused && failed)
                .and_then(|_| sheet.names.get(&row.local))
                .map(|input| {
                    h_flex()
                        .mt(px(6.))
                        .h(px(30.))
                        .w(px(240.))
                        .px(px(10.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(palette.muted)
                        .bg(palette.background)
                        .child(div().flex_1().min_w(px(0.)).child(Input::new(input).appearance(false)))
                });
            let toggle = local.clone();
            rows = rows.child(
                h_flex()
                    .id(SharedString::from(format!("import-row-{}", row.local)))
                    .debug_selector(move || format!("import-row-{}", toggle.clone()))
                    .items_start()
                    .gap(px(10.))
                    .p(px(8.))
                    .rounded(px(8.))
                    .when(failed, |row| row.bg(palette.hover))
                    .child(div().pt(px(1.)).child(mark))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(2.))
                            .child(
                                div()
                                    .truncate()
                                    .text_color(if moves { palette.foreground } else { palette.faint })
                                    .child(row.name.clone()),
                            )
                            .children(
                                (!row.detail.is_empty() && review)
                                    .then(|| quiet(row.detail.clone(), palette).truncate()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .line_height(px(17.))
                                    .text_color(if failed {
                                        palette.foreground
                                    } else if moves {
                                        palette.secondary
                                    } else {
                                        palette.faint
                                    })
                                    .child(outcome),
                            )
                            .children(name_field),
                    )
                    .children(side.map(|side| div().flex_none().pt(px(2.)).child(side)))
                    .when(review && moves, |row| {
                        let local = local.clone();
                        row.cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle_import_row(&local, cx)))
                    }),
            );
        }
        rows.into_any_element()
    }

    fn render_import_summary(&self, palette: Palette) -> AnyElement {
        let Some(sheet) = &self.import_sheet else {
            return div().into_any_element();
        };
        let mut summary = v_flex().debug_selector(|| "import-summary".into());
        for row in &sheet.plan.rows {
            let Some(run) = sheet.runs.get(&row.local) else {
                continue;
            };
            let text = match (&row.outcome, &run.project) {
                (Outcome::Link { .. }, Some((_, name))) => format!("Linked {} to {name}", row.name),
                (Outcome::New { repo }, Some((_, name))) => {
                    let only = if sheet.owner(&row.local) == Owner::Personal {
                        ", only yours,"
                    } else {
                        ","
                    };
                    format!("Made {name}{only} with {}", repo.full_name)
                }
                _ => continue,
            };
            summary = summary.child(
                h_flex()
                    .h(px(36.))
                    .px(px(8.))
                    .gap(px(10.))
                    .child(glyph(Lucide::Check, palette.status_running).size(px(16.)))
                    .child(div().truncate().child(text)),
            );
        }
        let stays: Vec<&str> = sheet
            .plan
            .rows
            .iter()
            .filter(|row| !sheet.runs.contains_key(&row.local))
            .map(|row| row.name.as_str())
            .collect();
        if !stays.is_empty() {
            let verb = if stays.len() == 1 { "stays" } else { "stay" };
            summary = summary.child(
                line(
                    "import-stays",
                    Lucide::Laptop,
                    palette.icon,
                    format!("{} {verb} on this computer.", stays.join(", ")),
                    palette,
                )
                .pt(px(8.)),
            );
        }
        summary.into_any_element()
    }

    fn render_import_empty(&self, palette: Palette) -> AnyElement {
        let Some(sheet) = &self.import_sheet else {
            return div().into_any_element();
        };
        // Local mode can't tell which folders are in projects: it says only why each stays.
        let mut detail = if self.projects_mode.mode().gateway() {
            String::from("Your folders are in their projects already.")
        } else {
            String::new()
        };
        for row in &sheet.plan.rows {
            if let Outcome::Stay(why) = &row.outcome {
                if !detail.is_empty() {
                    detail.push(' ');
                }
                detail.push_str(&format!("{} stays here: {why}.", row.name));
            }
        }
        v_flex()
            .id("import-empty")
            .debug_selector(|| "import-empty".into())
            .gap(px(2.))
            .mt(px(4.))
            .px(px(16.))
            .py(px(16.))
            .rounded(px(12.))
            .border_1()
            .border_color(palette.border)
            .text_size(px(13.))
            .line_height(px(19.))
            .text_color(palette.muted)
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.foreground)
                    .child("Nothing to import"),
            )
            .child(detail)
            .into_any_element()
    }

    fn render_import_footer(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(sheet) = &self.import_sheet else {
            return div().into_any_element();
        };
        let offline = self.projects_offline();
        let ready = matches!(sheet.linked, Load::Ready(_));
        let done = sheet.runs.values().filter(|run| run.state == StepState::Done).count();
        // Local mode: Import is off, with the unavailable line (`projects_mode.rs`).
        let local =
            (!self.projects_mode.mode().gateway()).then(|| crate::projects_mode::unavailable_line(&self.org_shown()));
        let note: Option<(Lucide, String)> = match (sheet.phase, &local) {
            (Phase::Review, Some(reason)) if ready && sheet.plan.movable() > 0 => Some((
                Lucide::Info,
                format!("{reason} Links to {}'s projects show once they are.", self.org_shown()),
            )),
            (_, Some(reason)) => Some((Lucide::Info, reason.clone())),
            (phase, None) => match phase {
                Phase::Running => Some((
                    Lucide::LoaderCircle,
                    format!("Importing {} of {}", (done + 1).min(sheet.runs.len()), sheet.runs.len()),
                )),
                _ if offline => Some((
                    Lucide::CloudOff,
                    "You're offline. Import waits until Nexus reconnects.".into(),
                )),
                Phase::Finished if sheet.failed() > 0 => {
                    Some((Lucide::Info, format!("{done} of {} imported.", sheet.runs.len())))
                }
                Phase::Review if ready && sheet.plan.movable() > 0 => Some((
                    Lucide::Info,
                    "Nothing here is deleted. Each folder becomes this computer's copy of its project.".into(),
                )),
                _ => None,
            },
        };
        let mut footer = h_flex()
            .px(px(24.))
            .py(px(16.))
            .gap(px(8.))
            .border_t_1()
            .border_color(palette.border)
            .child(
                h_flex()
                    .id("import-note")
                    .debug_selector(|| "import-note".into())
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(8.))
                    .items_start()
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .text_color(palette.faint)
                    .children(note.map(|(icon, text)| {
                        h_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(8.))
                            .items_start()
                            .child(div().pt(px(2.5)).child(glyph(icon, palette.icon).size(px(12.))))
                            .child(div().flex_1().min_w(px(0.)).child(text))
                    })),
            );
        let nothing = ready && sheet.plan.movable() == 0 && sheet.phase == Phase::Review;
        footer = match sheet.phase {
            Phase::Finished if sheet.failed() == 0 => footer.child(
                project_button("import-done", "Done", true, true, palette)
                    .on_click(cx.listener(|this, _, window, cx| this.close_import_sheet(window, cx))),
            ),
            Phase::Finished => {
                let enabled = !offline;
                let label: &'static str = match sheet.failed() {
                    1 => "Retry 1",
                    2 => "Retry 2",
                    3 => "Retry 3",
                    _ => "Retry",
                };
                footer
                    .child(
                        project_button("import-close", "Close", false, true, palette)
                            .on_click(cx.listener(|this, _, window, cx| this.close_import_sheet(window, cx))),
                    )
                    .child(
                        project_button("import-retry", label, true, enabled, palette).when(enabled, |button| {
                            button.on_click(cx.listener(|this, _, _, cx| this.run_import(cx)))
                        }),
                    )
            }
            _ if nothing || !ready => footer.child(
                project_button("import-close", "Close", true, true, palette)
                    .on_click(cx.listener(|this, _, window, cx| this.close_import_sheet(window, cx))),
            ),
            phase => {
                let running = phase == Phase::Running;
                let count = sheet.checked.len();
                let enabled = !running && !offline && count > 0;
                let label = SharedString::from(if running {
                    "Importing…".to_string()
                } else {
                    format!("Import {count}")
                });
                footer
                    .child(
                        project_button("import-not-now", "Not now", false, !running, palette).when(
                            !running,
                            |button| {
                                button.on_click(cx.listener(|this, _, window, cx| this.close_import_sheet(window, cx)))
                            },
                        ),
                    )
                    .child(if local.is_some() {
                        // Greyed as other unavailable parts are; it does nothing.
                        import_button(label, true, palette)
                            .opacity(super::projects_mode::UNAVAILABLE)
                            .cursor_default()
                    } else {
                        import_button(label, enabled, palette).when(enabled, |button| {
                            button.on_click(cx.listener(|this, _, _, cx| this.run_import(cx)))
                        })
                    })
            }
        };
        footer.into_any_element()
    }
}

/// The primary button with a label that counts (`project_button` takes a fixed one).
fn import_button(label: SharedString, enabled: bool, palette: Palette) -> Stateful<Div> {
    div()
        .id("import-run")
        .debug_selector(|| "import-run".into())
        .h(px(36.))
        .px(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .font_weight(FontWeight::MEDIUM)
        .text_color(if enabled {
            palette.primary_foreground
        } else {
            palette.faint
        })
        .bg(if enabled { palette.primary } else { palette.selected })
        .when(enabled, |button| button.cursor_pointer())
        .child(label)
}

fn small_segment(id: SharedString, text: String, on: bool, palette: Palette) -> Stateful<Div> {
    h_flex()
        .id(id)
        .h(px(22.))
        .px(px(8.))
        .rounded(px(6.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if on { palette.foreground } else { palette.muted })
        .when(on, |segment| segment.bg(palette.selected))
        .when(!on, |segment| segment.cursor_pointer())
        .child(text)
}
