//! The Projects bar: open projects at the top, then all groups and projects.

use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};

use super::*;
use crate::app::ui;
use crate::projects::model::{Group, GroupId, Project, ProjectId};
use crate::projects::session::Session;

impl RadWindow {
    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::config::colors(cx);
        let ws = self.session.read(cx);
        let store = ws.store(cx);
        let mut list = v_flex().gap_0p5().px_1();
        if store.projects.is_empty() {
            list = list.child(
                v_flex()
                    .p_2()
                    .gap_2()
                    .child(
                        Label::new("No projects yet. Add a folder to browse code, run a terminal, and review changes.")
                            .text_sm()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        Button::new("add-first-project")
                            .small()
                            .primary()
                            .label("Add Project Folder…")
                            .on_click(cx.listener(|this, _, _, cx| this.add_projects_to(None, cx))),
                    ),
            );
        }
        for project in ws.open_projects(cx) {
            list = list.child(self.render_open_row(project, ws, cx));
        }
        if !ws.open(cx).is_empty() {
            list = list.child(div().mx_1().my_1().h(px(1.)).bg(cx.theme().border));
        }
        let mut full = v_flex().id("project-full-list").flex_shrink_0().px_1();
        for group in store.sorted_groups() {
            full = full.child(self.render_group_row(group, ws, cx));
            if !group.folded {
                for project in store.projects_in(Some(group.id)) {
                    full = full.child(self.render_list_row(project, 1, ws, cx));
                }
            }
        }
        for project in store.projects_in(None) {
            full = full.child(self.render_list_row(project, 0, ws, cx));
        }
        // Dropping a project on the empty bar below the rows takes it out of its group. Only
        // there: a drop beside a row (in the padding) or between rows changes nothing.
        let drop_out = div()
            .id("project-drop-out")
            .flex_grow_1()
            .flex_shrink_0()
            .min_h(px(16.))
            .on_drop(cx.listener(|this, d: &DraggedProject, _, cx| {
                this.session
                    .update(cx, |s, cx| s.move_to_group(d.id, None, cx));
            }));
        v_flex()
            .size_full()
            .bg(colors.projects_background)
            // A press on a project must not clear the line picked in Review's diff: Review keeps it
            // with the project's open file.
            .keep_text_selection("projects-bar")
            .child(ui::panel_title("Projects", cx))
            .child(
                v_flex()
                    .id("project-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .child(list.flex_shrink_0())
                    .child(full)
                    .child(drop_out),
            )
            .child(
                ui::bottom_bar(cx)
                    .child(
                        ui::bar_button("projects-add-project")
                            .icon(Icon::new(gpui_kit::assets::IconName::FolderPlus))
                            .label("Project")
                            .tooltip("Add Project Folder…")
                            .on_click(cx.listener(|this, _, _, cx| this.add_projects_to(None, cx))),
                    )
                    .child(
                        ui::bar_button("projects-add-group")
                            .icon(Icon::new(gpui_kit::assets::IconName::LayersPlus))
                            .label("Group")
                            .tooltip("New Group…")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.new_group(&NewGroup, window, cx)
                            })),
                    ),
            )
    }

    /// A row of the open section: name, Git status, running terminals and a close button.
    fn render_open_row(
        &self,
        project: &Project,
        ws: &Session,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let rows = crate::config::projects_row_colors(&crate::config::colors(cx));
        let id = project.id;
        let status = match ws.runtime(id, cx) {
            Some(r) => status_line(r.exists, &r.discovery, &project.root, r.branch.as_deref()),
            None => status_line(true, &Discovery::Pending, &project.root, None),
        };
        let sessions = self.terminal.read(cx).running_for_project(id);
        let is_selected = ws.selected_project(cx) == Some(id);
        ui::two_line_row(
            SharedString::from(format!("open-{id}")),
            is_selected,
            rows,
            cx,
        )
        .pr_1()
        .on_click(cx.listener(move |this, _, window, cx| {
            this.session.update(cx, |s, cx| s.select_project(id, cx));
            // The click gave keyboard focus to the window; give it back to the view once it
            // shows the project, as the project chooser does.
            cx.defer_in(window, |this, window, cx| {
                this.focus_current_view(window, cx)
            });
        }))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    h_flex()
                        .gap_1()
                        .child(Icon::new(gpui_kit::assets::IconName::Folder).xsmall())
                        .child(
                            Label::new(project.name.clone())
                                .text_sm()
                                .font_medium()
                                .flex_1()
                                .truncate(),
                        )
                        .when(sessions > 0, |h| {
                            h.child(
                                h_flex()
                                    .gap_0p5()
                                    .child(
                                        Icon::new(gpui_kit::assets::IconName::SquareTerminal)
                                            .xsmall(),
                                    )
                                    .child(Label::new(sessions.to_string()).text_xs()),
                            )
                        }),
                )
                .children(status.map(|(text, error)| {
                    let color = if error {
                        cx.theme().danger
                    } else {
                        cx.theme().muted_foreground
                    };
                    Label::new(text).text_xs().text_color(color).truncate()
                })),
        )
        .child(
            ui::close_button(SharedString::from(format!("close-{id}")))
                .tooltip("Close Project")
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.request_close_projects(vec![id], window, cx);
                })),
        )
        .context_menu(self.project_menu(id, ws, cx))
    }

    /// A group row: the fold chevron, a folder icon and the name.
    fn render_group_row(
        &self,
        group: &Group,
        ws: &Session,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let rows = crate::config::projects_row_colors(&crate::config::colors(cx));
        let hover = rows.hover;
        let (id, folded) = (group.id, group.folded);
        ui::list_row(SharedString::from(format!("group-{id}")), false, rows, cx)
            .drag_over::<DraggedProject>(move |s, _, _, _| s.bg(hover))
            .on_drop(cx.listener(move |this, d: &DraggedProject, _, cx| {
                cx.stop_propagation();
                this.session
                    .update(cx, |s, cx| s.move_to_group(d.id, Some(id), cx));
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.session
                    .update(cx, |s, cx| s.set_folded(id, !folded, cx));
            }))
            .child(
                Icon::new(if folded {
                    gpui_kit::assets::IconName::ChevronRight
                } else {
                    gpui_kit::assets::IconName::ChevronDown
                })
                .xsmall()
                .text_color(cx.theme().muted_foreground),
            )
            .child(Icon::new(gpui_kit::assets::IconName::Layers).xsmall())
            .child(
                Label::new(group.name.clone())
                    .text_sm()
                    .font_medium()
                    .truncate(),
            )
            .context_menu(self.group_menu(id, ws, cx))
    }

    /// A project row of the full list: the name and a mark when the project is open.
    fn render_list_row(
        &self,
        project: &Project,
        depth: usize,
        ws: &Session,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let colors = crate::config::colors(cx);
        let rows = crate::config::projects_row_colors(&colors);
        let hover = rows.hover;
        let id = project.id;
        ui::list_row(SharedString::from(format!("list-{id}")), false, rows, cx)
            // In a group, the name starts where the group's name does: past its chevron and icon.
            .pl(px(8. + depth as f32 * 32.))
            .on_click(cx.listener(move |this, _, window, cx| this.open_project(id, window, cx)))
            // A drop on a row puts the project in that row's place (onto itself: no change).
            .drag_over::<DraggedProject>(move |s, _, _, _| s.bg(hover))
            .on_drop(cx.listener(move |this, d: &DraggedProject, _, cx| {
                cx.stop_propagation();
                this.session
                    .update(cx, |s, cx| s.move_to_place_of(d.id, id, cx));
            }))
            .on_drag(
                DraggedProject {
                    id,
                    name: project.name.clone().into(),
                },
                |d, _, _, cx| cx.new(|_| d.clone()),
            )
            .child(
                Label::new(project.name.clone())
                    .text_sm()
                    .flex_1()
                    .truncate(),
            )
            .map(|d| match ws.window_of(id, cx) {
                // Open in this window: a dot; open in another window: a ring.
                Some(key) if key == ws.key => d.child(
                    div()
                        .size(px(7.))
                        .rounded_full()
                        .bg(colors.projects_open_mark),
                ),
                Some(_) => d.child(
                    div()
                        .size(px(7.))
                        .rounded_full()
                        .border_1()
                        .border_color(colors.projects_open_mark),
                ),
                None => d,
            })
            .context_menu(self.project_menu(id, ws, cx))
    }

    /// Opens the project here; one that another window has open shows in that window.
    fn open_project(&mut self, id: ProjectId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(other) = self.session.update(cx, |s, cx| s.open_project(id, cx)) {
            windows::show(other, Some(id), cx);
            return;
        }
        let view = self.session.read(cx).ui(cx).active_view;
        self.apply_view(view, window, cx);
    }

    /// New Shell in a project's menu: opens and selects the project here, then starts a shell
    /// in the Terminal view.
    fn new_shell_in(&mut self, id: ProjectId, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .session
            .update(cx, |s, cx| s.open_project(id, cx))
            .is_some()
        {
            return;
        }
        self.apply_view(ViewKind::Terminal, window, cx);
        self.terminal
            .update(cx, |t, cx| t.start(id, None, window, cx));
    }

    fn open_group(&mut self, id: GroupId, window: &mut Window, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| s.open_group(id, cx));
        let view = self.session.read(cx).ui(cx).active_view;
        self.apply_view(view, window, cx);
    }

    fn close_group(&mut self, id: GroupId, window: &mut Window, cx: &mut Context<Self>) {
        let ws = self.session.read(cx);
        let ids: Vec<ProjectId> = ws
            .store(cx)
            .projects_in(Some(id))
            .iter()
            .filter(|p| ws.is_open(p.id, cx))
            .map(|p| p.id)
            .collect();
        self.request_close_projects(ids, window, cx);
    }

    fn rename_group(&mut self, id: GroupId, window: &mut Window, cx: &mut Context<Self>) {
        let name = self
            .session
            .read(cx)
            .store(cx)
            .group(id)
            .map(|g| g.name.clone())
            .unwrap_or_default();
        crate::app::name_dialog(
            "Rename Group",
            "Rename",
            name,
            move |name, this, _, cx| {
                this.session
                    .update(cx, |s, cx| s.rename_group(id, name, cx))
            },
            window,
            cx,
        );
    }

    /// Right-click menu of a group row.
    fn group_menu(
        &self,
        id: GroupId,
        ws: &Session,
        cx: &Context<Self>,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
        type Handler = fn(&mut RadWindow, GroupId, &mut Window, &mut Context<RadWindow>);
        let weak = cx.entity().downgrade();
        let members = ws.store(cx).projects_in(Some(id));
        let any_open = members.iter().any(|p| ws.is_open(p.id, cx));
        // The members that no window has open, in the group's order.
        let closed: Vec<ProjectId> = members
            .iter()
            .filter(|p| ws.window_of(p.id, cx).is_none())
            .map(|p| p.id)
            .collect();
        move |menu, _, _| {
            let item = |label: &'static str, f: Handler| {
                let weak = weak.clone();
                PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| f(this, id, window, cx));
                })
            };
            let closed = closed.clone();
            let in_new_window = PopupMenuItem::new("Open Group in New Window")
                .disabled(closed.is_empty())
                .on_click(move |_, _, cx| windows::open_new(closed.clone(), cx));
            menu.item(item("Open Group", |this, id, window, cx| {
                this.open_group(id, window, cx)
            }))
            .item(in_new_window)
            .item(
                item("Close Group", |this, id, window, cx| {
                    this.close_group(id, window, cx)
                })
                .disabled(!any_open),
            )
            .separator()
            .item(item("Add Project…", |this, id, _, cx| {
                this.add_projects_to(Some(id), cx)
            }))
            .item(item("Rename Group…", |this, id, window, cx| {
                this.rename_group(id, window, cx)
            }))
            .item(item("Delete Group", |this, id, _, cx| {
                this.session.update(cx, |s, cx| s.delete_group(id, cx))
            }))
        }
    }

    /// Right-click menu of a project row, in both sections.
    fn project_menu(
        &self,
        id: ProjectId,
        ws: &Session,
        cx: &Context<Self>,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
        let weak = cx.entity().downgrade();
        let here = ws.is_open(id, cx);
        let elsewhere = ws.window_of(id, cx).filter(|key| *key != ws.key);
        let current = ws.store(cx).project(id).and_then(|p| p.group);
        let server = ws.store(cx).project(id).is_none_or(|p| p.language_server);
        let root = ws.store(cx).project(id).map(|p| p.root.clone());
        let groups: Vec<(GroupId, SharedString)> = ws
            .store(cx)
            .sorted_groups()
            .iter()
            .map(|g| (g.id, g.name.clone().into()))
            .collect();
        move |menu, window, cx| {
            // Closed: Open, Open in New Window; open here: Close; open in another window: Show
            // Window.
            let first: Vec<PopupMenuItem> = match (here, elsewhere) {
                (true, _) => {
                    let weak = weak.clone();
                    vec![PopupMenuItem::new("Close").on_click(move |_, window, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.request_close_projects(vec![id], window, cx)
                        });
                    })]
                }
                (false, Some(other)) => vec![
                    PopupMenuItem::new("Show Window")
                        .on_click(move |_, _, cx| windows::show(other, Some(id), cx)),
                ],
                (false, None) => {
                    let weak = weak.clone();
                    vec![
                        PopupMenuItem::new("Open").on_click(move |_, window, cx| {
                            let _ = weak.update(cx, |this, cx| this.open_project(id, window, cx));
                        }),
                        PopupMenuItem::new("Open in New Window")
                            .on_click(move |_, _, cx| windows::open_new(vec![id], cx)),
                    ]
                }
            };
            let remove = {
                let weak = weak.clone();
                PopupMenuItem::new("Remove…").on_click(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| this.request_remove_project(id, window, cx));
                })
            };
            let language_server = {
                let weak = weak.clone();
                PopupMenuItem::new("Language Server")
                    .checked(server)
                    .on_click(move |_, window, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.set_language_server(id, !server, window, cx)
                        });
                    })
            };
            // Not for a project open in another window: Show Window brings that one forward.
            let new_shell = elsewhere.is_none().then(|| {
                let weak = weak.clone();
                PopupMenuItem::new("New Shell").on_click(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| this.new_shell_in(id, window, cx));
                })
            });
            let (sub_weak, sub_groups) = (weak.clone(), groups.clone());
            let menu = match &root {
                Some(root) => {
                    crate::app::path_items(menu, root, root.display().to_string()).separator()
                }
                None => menu,
            };
            first
                .into_iter()
                .chain(new_shell)
                .fold(menu, |menu, item| menu.item(item))
                .submenu("Move to Group", window, cx, move |sub, _, _| {
                    let move_to = |group: Option<GroupId>, label: SharedString| {
                        let weak = sub_weak.clone();
                        PopupMenuItem::new(label)
                            .checked(current == group)
                            .on_click(move |_, _, cx| {
                                let _ = weak.update(cx, |this, cx| {
                                    this.session
                                        .update(cx, |s, cx| s.move_to_group(id, group, cx))
                                });
                            })
                    };
                    let sub = sub_groups.iter().fold(sub, |sub, (g, name)| {
                        sub.item(move_to(Some(*g), name.clone()))
                    });
                    sub.item(move_to(None, "No Group".into()))
                })
                .item(language_server)
                .separator()
                .item(remove)
        }
    }

    /// The folder picker; the new projects go into `group`, open, and the last one is selected.
    pub(super) fn add_projects_to(&mut self, group: Option<GroupId>, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Add Project".into()),
        });
        // The picker does not block the window: it may close before the user chooses.
        let key = self.session.read(cx).key;
        cx.spawn(async move |_, cx: &mut AsyncApp| {
            if let Ok(Ok(Some(paths))) = rx.await {
                cx.update(|cx| windows::add_folders(key, paths, group, cx));
            }
        })
        .detach();
    }
}

/// The value and the preview of a dragged project row.
#[derive(Clone)]
struct DraggedProject {
    id: ProjectId,
    name: SharedString,
}

impl Render for DraggedProject {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::drag_preview(self.name.clone(), cx)
    }
}

/// The second line of an open project's row, and whether it is an error. A folder without Git has
/// none: its name then sits in the middle of the row.
fn status_line(
    exists: bool,
    discovery: &Discovery,
    project_root: &std::path::Path,
    branch: Option<&str>,
) -> Option<(String, bool)> {
    if !exists {
        return Some(("missing folder".to_string(), true));
    }
    match discovery {
        Discovery::Git(info) => Some((git_label(info, project_root, branch), false)),
        Discovery::NotGit => None,
        Discovery::Failed(e) => Some((e.clone(), true)),
        Discovery::Pending => Some(("…".to_string(), false)),
    }
}

/// The Git part of an open project's status line; the branch follows after a middle dot.
fn git_label(
    info: &crate::review::git::WorktreeInfo,
    project_root: &std::path::Path,
    branch: Option<&str>,
) -> String {
    let place = if info.is_linked() {
        format!("linked worktree · {}", info.name())
    } else if info.root != project_root {
        format!("in {}", info.name())
    } else {
        "git".to_string()
    };
    match branch {
        Some(branch) => format!("{place} · {branch}"),
        None => place,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{git_label, status_line};
    use crate::projects::session::Discovery;
    use crate::review::git::WorktreeInfo;

    fn info(root: &str, git_dir: &str, common_dir: &str) -> WorktreeInfo {
        WorktreeInfo {
            root: root.into(),
            git_dir: git_dir.into(),
            common_dir: common_dir.into(),
        }
    }

    #[test]
    fn the_branch_follows_the_git_status_after_a_middle_dot() {
        let main = info("/p/repo", "/p/repo/.git", "/p/repo/.git");
        let label = |root: &str, branch| git_label(&main, Path::new(root), branch);
        assert_eq!(label("/p/repo", Some("main")), "git · main");
        assert_eq!(label("/p/repo/src", Some("main")), "in repo · main");
        assert_eq!(label("/p/repo", None), "git");
        let linked = info("/p/linked", "/p/repo/.git/worktrees/linked", "/p/repo/.git");
        assert_eq!(
            git_label(&linked, Path::new("/p/linked"), Some("feature")),
            "linked worktree · linked · feature"
        );
    }

    #[test]
    fn a_folder_without_git_has_no_status_line() {
        let line = status_line(true, &Discovery::NotGit, Path::new("/p/plain"), None);
        assert_eq!(line, None);
    }

    #[test]
    fn a_missing_folder_is_an_error_also_without_git() {
        let line = status_line(false, &Discovery::NotGit, Path::new("/p/plain"), None);
        assert_eq!(line, Some(("missing folder".to_string(), true)));
    }

    #[test]
    fn the_other_states_keep_their_line() {
        let root = Path::new("/p/repo");
        let git = Discovery::Git(info("/p/repo", "/p/repo/.git", "/p/repo/.git"));
        assert_eq!(
            status_line(true, &git, root, Some("main")),
            Some(("git · main".to_string(), false))
        );
        assert_eq!(
            status_line(true, &Discovery::Pending, root, None),
            Some(("…".to_string(), false))
        );
        assert_eq!(
            status_line(
                true,
                &Discovery::Failed("no access".to_string()),
                root,
                None
            ),
            Some(("no access".to_string(), true))
        );
    }
}
