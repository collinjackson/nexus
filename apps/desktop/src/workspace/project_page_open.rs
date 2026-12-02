//! Where the window opens and closes the project page (`project_page/`): from a project menu's Members, Setup and
//! Secrets, and from a row's status chip (`projects_mode.rs`). The page takes the main area until Esc, its X, or
//! another view: then the view under it shows again, as it was.

use std::hash::{Hash, Hasher};
use std::rc::Rc;

use gpui_kit::*;

use super::overlay::OverlaySlot;
use super::project_page::{PageEvent, ProjectPage, Tab, Target};
use super::projects_mode::{Cloud, CloudLink};
use super::{View, Workspace};

impl Workspace {
    /// Row `row`'s cloud parts: a Gateway project's group (Gateway mode), or a project on this computer (Local mode).
    /// None for a row with nothing to open.
    pub(super) fn project_link(&self, row: &str, cx: &Context<Self>) -> Option<CloudLink> {
        let cloud = self.project_cloud(cx)?;
        let mode = self.projects_mode.read(cx);
        let setup = match cloud {
            Cloud::Available => {
                let id = super::gateway_groups::gateway_id(row)?;
                mode.gateway_projects()?
                    .projects
                    .iter()
                    .find(|project| project.id == id)?;
                mode.setup_of(id).cloned()
            }
            Cloud::Unavailable(_) => None,
        };
        let workspace = cx.entity().downgrade();
        let target = row.to_string();
        Some(CloudLink {
            cloud,
            setup,
            row: row.to_string(),
            open: Rc::new(move |tab, window, cx| {
                let _ = workspace.update(cx, |this, cx| this.open_project_page(&target, tab, window, cx));
            }),
        })
    }

    /// Open row `row`'s project page on `tab`.
    pub(super) fn open_project_page(&mut self, row: &str, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay.close_project_menu();
        let Some(cloud) = self.project_cloud(cx) else {
            return;
        };
        let target = match cloud {
            Cloud::Available => Target::Gateway {
                id: super::gateway_groups::gateway_id(row).unwrap_or(row).to_string(),
            },
            Cloud::Unavailable(line) => {
                let project = self.projects.iter().find(|project| project.id == row);
                Target::Local {
                    name: project.map_or_else(|| row.to_string(), |project| project.name.clone()),
                    folder: self.code.as_ref().and_then(|code| {
                        code.project_folder(row)
                            .ok()
                            .map(|path| crate::pages::desktop_app::tilde(&path.to_string_lossy()).into())
                    }),
                    line,
                }
            }
        };
        let org = self.org_shown();
        // From the projects model, not the window's account field, which moves between shapes of `Workspace`.
        let person = self.projects_mode.read(cx).person();
        let mode = self.projects_mode.clone();
        let under = self.view_key();
        let row = row.to_string();
        let page = cx.new(|cx| ProjectPage::new(row, target, tab, org, person, mode, under, window, cx));
        let subscription = cx.subscribe_in(&page, window, |this, _, event: &PageEvent, window, cx| match event {
            PageEvent::Closed => this.close_project_page(cx),
            PageEvent::Session { row, prompt } => {
                this.close_project_page(cx);
                this.open_new_code_in(row.clone(), window, cx);
                let prompt = prompt.clone();
                this.composer
                    .update(cx, |state, cx| state.set_value(prompt, window, cx));
            }
        });
        self.project_page = Some((page, subscription));
        cx.notify();
    }

    pub(super) fn close_project_page(&mut self, cx: &mut Context<Self>) {
        if self.project_page.take().is_some() {
            cx.notify();
        }
    }

    /// The open project page, unless the main area moved to another view since it opened, or the mode changed under
    /// it (a Local page when projects come on, a Gateway page when they go off): either closes it.
    pub(super) fn render_project_page(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (page, _) = self.project_page.as_ref()?;
        let local_page = matches!(page.read(cx).target, Target::Local { .. });
        let mode_moved = match self.project_cloud(cx) {
            Some(Cloud::Available) => local_page,
            Some(Cloud::Unavailable(_)) => !local_page,
            None => true,
        };
        if mode_moved || page.read(cx).under != self.view_key() {
            self.project_page = None;
            return None;
        }
        Some(div().size_full().child(page.clone()).into_any_element())
    }

    /// What the main area shows, as a number: the view and, for a session, which one.
    fn view_key(&self) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        std::mem::discriminant(&self.view).hash(&mut hasher);
        match &self.view {
            View::Code(view) => view.id.hash(&mut hasher),
            View::Chat => self.current.hash(&mut hasher),
            View::Settings(section) => format!("{section:?}").hash(&mut hasher),
            View::Page(page) => format!("{page:?}").hash(&mut hasher),
            _ => {}
        }
        hasher.finish()
    }
}
