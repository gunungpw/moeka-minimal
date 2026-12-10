use super::*;
use gpui::{AnyElement, Context, MouseButton, SharedString, div, prelude::*, px, svg};

#[derive(Clone, Copy, PartialEq, Eq)]
enum TreeEntryKind {
    Starred,
    Workspace,
    File,
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use super::*;
    use gpui::{Entity, Render, Subscription, Window};

    struct TreeHarness(Entity<EditorView>, Subscription);

    #[gpui::test]
    fn dragging_a_selected_file_over_a_directory_expands_it(cx: &mut gpui::TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source.md");
        let target = directory.path().join("target");
        moeka_fs::local::native::write(&source, "source").unwrap();
        moeka_fs::local::native::create_dir(&target).unwrap();
        let editor = cx.update(|cx| {
            cx.new(|cx| {
                let mut editor = EditorView::new_with_mode(cx, true, false, Some(""), false);
                editor.sidebar_root = directory.path().to_path_buf();
                editor.expanded_dirs.insert(editor.sidebar_root.clone());
                editor.selected_sidebar_paths.insert(source.clone());
                editor.sidebar_visible = true;
                editor.set_sidebar_width_immediately(320.0);
                editor.last_window_height = 600.0;
                editor.sidebar_items_cache = Rc::new(vec![
                    SidebarItem {
                        name: "source.md".into(),
                        path: source.clone(),
                        depth: 1,
                        is_dir: false,
                        is_expanded: false,
                    },
                    SidebarItem {
                        name: "target".into(),
                        path: target.clone(),
                        depth: 1,
                        is_dir: true,
                        is_expanded: false,
                    },
                ]);
                editor.sidebar_items_dirty = false;
                editor
            })
        });
        let (_, cx) = cx.add_window_view(|_, cx| {
            TreeHarness(editor.clone(), cx.observe(&editor, |_, _, cx| cx.notify()))
        });
        let source_id = Box::leak(format!("sidebar-{}", source.display()).into_boxed_str());
        let target_id = Box::leak(format!("sidebar-{}", target.display()).into_boxed_str());
        let start = cx.debug_bounds(source_id).unwrap().center();
        let end = cx.debug_bounds(target_id).unwrap().center();
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(
            start + gpui::point(px(8.0), px(0.0)),
            MouseButton::Left,
            Default::default(),
        );
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        for _ in 0..5 {
            cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        }
        cx.update(|_, cx| {
            assert_eq!(
                editor.read(cx).sidebar_drag_expand_hover_dir.as_ref(),
                Some(&target)
            );
        });
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(600));
        cx.run_until_parked();
        cx.update(|_, cx| {
            editor.update(cx, |editor, cx| {
                assert!(editor.expanded_dirs.contains(&target));
                editor.clear_sidebar_drag_state(cx);
                assert!(!editor.expanded_dirs.contains(&target));
            });
        });
    }

    #[gpui::test]
    fn local_star_row_renders_and_remove_action_updates_state(cx: &mut gpui::TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let local = directory.path().join("same.md");
        let editor = cx.update(|cx| {
            cx.new(|cx| {
                let mut editor = EditorView::new_with_mode(cx, true, false, Some(""), false);
                editor.sidebar_visible = true;
                editor.set_sidebar_width_immediately(320.0);
                editor.last_window_height = 600.0;
                editor.app_settings.starred_files = vec![local.clone()];
                editor.sidebar_starred_collapsed = false;
                editor.styles.ui.spec.animations_enabled = false;
                editor
            })
        });
        let (_, cx) = cx.add_window_view(|_, cx| {
            TreeHarness(editor.clone(), cx.observe(&editor, |_, _, cx| cx.notify()))
        });
        let local_id = format!("sidebar-starred-{}", local.display());
        for suffix in ["", "-icon", "-label", "-remove"] {
            assert!(
                cx.debug_bounds(Box::leak(format!("{local_id}{suffix}").into_boxed_str()))
                    .is_some(),
                "{suffix}"
            );
        }
        let remove = cx
            .debug_bounds(Box::leak(format!("{local_id}-remove").into_boxed_str()))
            .unwrap();
        cx.simulate_mouse_move(remove.center(), None, Default::default());
        cx.simulate_click(remove.center(), Default::default());
        cx.update(|_, cx| {
            let editor = editor.read(cx);
            assert!(!editor.app_settings.starred_files.contains(&local));
        });
    }
    #[gpui::test]
    fn sidebar_footer_opens_settings_help_and_direct_workspace_actions(
        cx: &mut gpui::TestAppContext,
    ) {
        let editor = cx.update(|cx| {
            cx.new(|cx| {
                let mut editor = EditorView::new_with_mode(cx, true, false, Some(""), false);
                editor.sidebar_visible = true;
                editor.set_sidebar_width_immediately(320.0);
                editor.last_window_height = 600.0;
                editor.app_settings.workspace_stars.clear();
                editor.ui_language = UiLanguage::English;
                editor.styles.ui.spec.animations_enabled = false;
                editor
            })
        });
        let (_, cx) = cx.add_window_view(|_, cx| {
            TreeHarness(editor.clone(), cx.observe(&editor, |_, _, cx| cx.notify()))
        });
        let settings = cx
            .debug_bounds("sidebar-settings")
            .expect("settings footer");
        assert!((f32::from(settings.bottom()) - 600.0).abs() < 2.0);
        cx.update(|_, cx| {
            let editor = editor.read(cx);
            let separator = editor.styles.workspace_roots_separator().thickness_px;
            assert!(
                (f32::from(settings.size.height) + separator - editor.status_bar_height()).abs()
                    < 1.0
            );
        });
        assert!(cx.debug_bounds("sidebar-help").is_none());
        assert!(cx.debug_bounds("sidebar-add-workspace").is_none());
        cx.simulate_click(settings.center(), Default::default());
        let first_menu_bounds = cx.debug_bounds("context-menu").unwrap();
        let margin = cx.update(|_, cx| editor.read(cx).scaled(8.0));
        assert!(
            (f32::from(first_menu_bounds.left()) - margin).abs() < 1.0,
            "menu={first_menu_bounds:?}, margin={margin}"
        );
        let gap = f32::from(settings.top() - first_menu_bounds.bottom());
        assert!(
            (gap - margin).abs() < 2.0,
            "menu={first_menu_bounds:?}, settings={settings:?}, margin={margin}"
        );
        cx.update(|_, cx| {
            assert!(matches!(
                editor.read(cx).context_menu.as_ref().map(|menu| &menu.kind),
                Some(ContextMenuKind::SidebarSettings)
            ));
        });
        let menu_settings = cx.debug_bounds("menu-item-Settings").unwrap();
        let help = cx.debug_bounds("menu-item-Help").unwrap();
        let add = cx.debug_bounds("menu-item-Add Folder...").unwrap();
        assert!(menu_settings.bottom() <= help.top());
        assert!(help.bottom() <= add.top());
        assert!(add.bottom() < settings.top());
        cx.simulate_click(menu_settings.center(), Default::default());
        cx.update(|_, cx| {
            editor.update(cx, |editor, _| {
                assert!(editor.active_tab_is_settings());
            })
        });
        cx.simulate_click(
            gpui::point(settings.right() - px(4.0), settings.top() + px(4.0)),
            Default::default(),
        );
        assert_eq!(cx.debug_bounds("context-menu").unwrap(), first_menu_bounds);
        let help = cx.debug_bounds("menu-item-Help").unwrap();
        cx.simulate_click(help.center(), Default::default());
        cx.update(|_, cx| {
            editor.update(cx, |editor, _| {
                assert_eq!(editor.active_tab_id.as_deref(), Some(WELCOME_TAB_ID));
                assert!(!editor.active_tab_is_settings());
            })
        });
        for language in UiLanguage::supported() {
            for key in [
                crate::i18n::TextKey::SettingsTitle,
                crate::i18n::TextKey::HelpManual,
                crate::i18n::TextKey::OpenFolder,
            ] {
                assert!(!crate::i18n::translate(*language, key).is_empty());
            }
        }
        assert_eq!(
            crate::i18n::translate(
                UiLanguage::ChineseSimplified,
                crate::i18n::TextKey::OpenFolder
            ),
            "添加目录..."
        );
        assert_eq!(
            crate::i18n::translate(UiLanguage::English, crate::i18n::TextKey::OpenFolder),
            "Add Folder..."
        );
    }

    #[gpui::test]
    fn pending_tree_scroll_is_applied_before_row_geometry(cx: &mut gpui::TestAppContext) {
        let root = PathBuf::from("workspace");
        let editor = cx.update(|cx| {
            cx.new(|cx| {
                let mut editor = EditorView::new_with_mode(cx, true, false, Some(""), false);
                editor.sidebar_root = root.clone();
                editor.expanded_dirs.insert(root.clone());
                editor.sidebar_visible = true;
                editor.sidebar_custom_width = Some(320.0);
                editor.set_sidebar_width_immediately(320.0);
                editor.last_window_height = 600.0;
                editor.app_settings.simple_mode = true;
                editor.app_settings.workspace_stars.clear();
                editor.sidebar_items_cache = Rc::new(
                    (0..100)
                        .map(|index| SidebarItem {
                            name: format!("folder-{index}"),
                            path: root.join(format!("folder-{index}")),
                            depth: 1,
                            is_dir: true,
                            is_expanded: false,
                        })
                        .collect(),
                );
                editor.sidebar_items_dirty = false;
                editor
            })
        });
        let (_, cx) = cx.add_window_view(|_, cx| {
            TreeHarness(editor.clone(), cx.observe(&editor, |_, _, cx| cx.notify()))
        });
        cx.update(|_, cx| {
            editor.update(cx, |editor, cx| {
                editor.pending_sidebar_scroll_top.set(Some(500.0));
                cx.notify();
            })
        });
        cx.run_until_parked();
        let selector =
            Box::leak(format!("sidebar-{}", root.join("folder-20").display()).into_boxed_str());
        let row = cx.debug_bounds(selector).expect("restored visible row");
        cx.update(|_, cx| {
            editor.update(cx, |editor, _| {
                let expected = editor.sidebar_scroll_handle.bounds().origin.y
                    + px(20.0 * editor.sidebar_item_height_px())
                    + editor.sidebar_scroll_handle.offset().y;
                assert_eq!(editor.sidebar_scroll_handle.offset().y, px(-500.0));
                // GPUI 0.3.0 snaps element sizes to whole pixels, so each
                // of the 20 rows accumulates up to 0.5px of rounding
                // against the fractional logical height; allow that
                // plus border-box bounds. The scroll regression this
                // guards against is off by the full 500px offset.
                let tolerance = 20.0 * 0.5 + 1.0;
                assert!(
                    (f32::from(row.origin.y - expected)).abs() < tolerance,
                    "row={row:?}, expected={expected:?}"
                );
            })
        });
    }

    impl Render for TreeHarness {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let _ = &self.1;
            self.0.update(cx, |editor, cx| {
                div()
                    .w(px(320.0))
                    .h(px(600.0))
                    .relative()
                    .child(editor.render_sidebar(false, cx))
                    .child(editor.render_context_menu(cx))
            })
        }
    }

    #[gpui::test]
    fn file_tree_blank_space_uses_workspace_root_context_menu(cx: &mut gpui::TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().to_path_buf();
        let resource = moeka_fs::path::ResourcePath::local(&root);
        let editor = cx.update(|cx| {
            cx.new(|cx| {
                let mut editor = EditorView::new_with_mode(cx, true, false, Some(""), false);
                editor.sidebar_root = root.clone();
                editor.sidebar_visible = true;
                editor.set_sidebar_width_immediately(320.0);
                editor.last_window_height = 600.0;
                editor.app_settings.workspace_stars.clear();
                editor
            })
        });
        let (_, cx) = cx.add_window_view(|_, cx| {
            TreeHarness(editor.clone(), cx.observe(&editor, |_, _, cx| cx.notify()))
        });
        let blank = cx.debug_bounds("sidebar-tree-region").unwrap().center();
        cx.simulate_mouse_down(blank, gpui::MouseButton::Right, Default::default());
        cx.update(|_, cx| {
            let editor = editor.read(cx);
            assert!(matches!(
                editor.context_menu.as_ref().map(|menu| &menu.kind),
                Some(super::super::ContextMenuKind::FileTreeResource {
                    resource: selected,
                    is_dir: true,
                    is_root: true,
                    ..
                }) if selected == &resource
            ));
            assert!(editor.file_tree_resource_selected(&resource));
        });
    }

    #[gpui::test]
    fn starred_rows_render_below_header_and_click_opens_without_switching(
        cx: &mut gpui::TestAppContext,
    ) {
        // Editor/fs work completes on real threads and wakes this
        // scheduler off-thread; upstream treats that as non-determinism
        // unless parking is allowed.
        cx.executor().allow_parking();
        let directory = tempfile::tempdir().unwrap();
        let roots = [directory.path().join("a"), directory.path().join("b")];
        for root in &roots {
            moeka_fs::local::native::create_dir(root).unwrap();
        }
        let stars = [roots[0].join("first.md"), roots[1].join("second.md")];
        for path in &stars {
            moeka_fs::local::native::write(path, "# Starred").unwrap();
        }
        let editor = cx.update(|cx| {
            cx.new(|cx| {
                let mut editor = EditorView::new_with_mode(cx, true, false, Some(""), false);
                editor.sidebar_root = roots[0].clone();
                editor.expanded_dirs.insert(roots[0].clone());
                editor.sidebar_visible = true;
                editor.set_sidebar_width_immediately(320.0);
                editor.last_window_height = 600.0;
                editor.app_settings.simple_mode = true;
                editor.app_settings.starred_files = stars.to_vec();
                editor.sidebar_starred_collapsed = false;
                editor
            })
        });
        let (_, cx) = cx.add_window_view(|_, cx| {
            TreeHarness(editor.clone(), cx.observe(&editor, |_, _, cx| cx.notify()))
        });
        let starred_bounds = cx.debug_bounds("sidebar-starred-section").unwrap();
        let active_root =
            &*Box::leak(format!("workspace-root-{}", roots[0].display()).into_boxed_str());
        assert!(
            cx.debug_bounds(active_root).unwrap().origin.y
                >= starred_bounds.origin.y + starred_bounds.size.height
        );
        assert!(
            cx.debug_bounds(Box::leak(
                format!("workspace-root-{}", roots[1].display()).into_boxed_str()
            ))
            .is_none()
        );
        let second = cx
            .debug_bounds(Box::leak(
                format!("sidebar-starred-{}", stars[1].display()).into_boxed_str(),
            ))
            .expect("outside-folder star");
        cx.simulate_click(second.center(), Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            editor.update(cx, |editor, _| {
                assert_eq!(editor.sidebar_root, roots[0]);
                assert_eq!(editor.visible_starred_sidebar_files(), stars);
                assert_eq!(
                    editor.focused_starred_path.as_deref(),
                    Some(stars[1].as_path())
                );
                assert_eq!(
                    editor.suppress_next_sidebar_sync_path.as_deref(),
                    Some(stars[1].as_path())
                );
            })
        });
        // Drain background fs work so no completion wakes this test's
        // scheduler after it has finished (upstream test scheduler
        // treats that as non-determinism).
        for _ in 0..20 {
            crate::platform::fs_task::wait_for_idle();
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(2));
            cx.run_until_parked();
        }
    }

    #[gpui::test]
    fn sidebar_shows_the_notes_folder_header_above_the_tree(cx: &mut gpui::TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("notes");
        moeka_fs::local::native::create_dir(&root).unwrap();
        let editor = cx.update(|cx| {
            cx.new(|cx| {
                let mut editor = EditorView::new_with_mode(cx, true, false, Some(""), false);
                editor.sidebar_root = root.clone();
                editor.expanded_dirs.insert(root.clone());
                editor.sidebar_visible = true;
                editor.set_sidebar_width_immediately(320.0);
                editor.last_window_height = 600.0;
                editor.app_settings.simple_mode = true;
                editor.app_settings.starred_files.clear();
                editor.sidebar_items_cache = Rc::new(
                    (0..100)
                        .map(|index| SidebarItem {
                            path: root.join(format!("file-{index}.md")),
                            name: format!("file-{index}.md"),
                            depth: 1,
                            is_dir: false,
                            is_expanded: false,
                        })
                        .collect(),
                );
                editor.sidebar_items_dirty = false;
                editor
            })
        });
        let (_, cx) = cx.add_window_view(|_, cx| {
            TreeHarness(editor.clone(), cx.observe(&editor, |_, _, cx| cx.notify()))
        });
        let active = cx
            .debug_bounds(Box::leak(
                format!("workspace-root-{}", root.display()).into_boxed_str(),
            ))
            .expect("notes folder header");
        let subtree = cx.debug_bounds("sidebar-tree-region").unwrap();
        assert!(active.bottom() <= subtree.top());
        for action in ["sidebar-header-sort", "sidebar-header-create"] {
            assert!(active.contains(&cx.debug_bounds(action).unwrap().center()));
        }
    }

    #[gpui::test]
    fn workspace_and_child_selection_highlights_are_mutually_exclusive(
        cx: &mut gpui::TestAppContext,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().to_path_buf();
        let child = root.join("folder");
        moeka_fs::local::native::create_dir(&child).unwrap();
        let root_resource = moeka_fs::path::ResourcePath::local(&root);
        let child_resource = moeka_fs::path::ResourcePath::local(&child);
        let editor = cx.update(|cx| {
            cx.new(|cx| {
                let mut editor = EditorView::new_with_mode(cx, true, false, Some(""), false);
                editor.sidebar_root = root.clone();
                editor.sidebar_visible = true;
                editor.set_sidebar_width_immediately(320.0);
                editor.last_window_height = 600.0;
                editor.app_settings.workspace_stars.clear();
                editor.sidebar_items_cache = Rc::new(vec![SidebarItem {
                    name: "folder".into(),
                    path: child.clone(),
                    depth: 1,
                    is_dir: true,
                    is_expanded: false,
                }]);
                editor.sidebar_items_dirty = false;
                editor.sidebar_select_item(&child, false, false);
                editor
            })
        });
        let (_, cx) = cx.add_window_view(|_, cx| {
            TreeHarness(editor.clone(), cx.observe(&editor, |_, _, cx| cx.notify()))
        });
        let root_selector =
            &*Box::leak(format!("workspace-root-{}", root.display()).into_boxed_str());
        let child_selector = &*Box::leak(format!("sidebar-{}", child.display()).into_boxed_str());
        cx.update(|_, cx| {
            let editor = editor.read(cx);
            assert!(!editor.file_tree_resource_selected(&root_resource));
            assert!(editor.file_tree_resource_selected(&child_resource));
        });
        let bounds = cx.debug_bounds(root_selector).unwrap();
        cx.simulate_click(bounds.center(), Default::default());
        cx.update(|_, cx| {
            editor.update(cx, |editor, cx| {
                assert!(editor.file_tree_resource_selected(&root_resource));
                assert!(!editor.file_tree_resource_selected(&child_resource));
                assert!(!editor.file_tree_resource_focused(&child_resource));
                assert!(editor.selected_sidebar_paths.contains(&child));
                editor.sidebar_nav_right(cx);
                assert!(!editor.file_tree_resource_selected(&root_resource));
                assert!(editor.file_tree_resource_selected(&child_resource));
                assert!(editor.file_tree_resource_focused(&child_resource));
                editor.focus_workspace_row(root.clone(), cx);
            })
        });
        let bounds = cx.debug_bounds(child_selector).unwrap();
        cx.simulate_click(bounds.center(), Default::default());
        cx.update(|_, cx| {
            editor.update(cx, |editor, _| {
                assert!(!editor.file_tree_resource_selected(&root_resource));
                assert!(editor.file_tree_resource_selected(&child_resource));
                assert!(editor.file_tree_resource_focused(&child_resource));
                assert_eq!(editor.sidebar_root, root);
            })
        });
    }

    #[gpui::test]
    fn notes_folder_row_click_resets_only_the_visible_file_list_to_its_root(
        cx: &mut gpui::TestAppContext,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("notes");
        moeka_fs::local::native::create_dir(&root).unwrap();
        let editor = cx.update(|cx| {
            cx.new(|cx| {
                let mut editor = EditorView::new_with_mode(cx, true, false, Some(""), false);
                editor.sidebar_root = root.clone();
                editor.expanded_dirs.insert(root.clone());
                editor.sidebar_visible = true;
                editor.set_sidebar_width_immediately(320.0);
                editor.last_window_height = 600.0;
                editor.app_settings.starred_files.clear();
                editor.file_list_visible = true;
                editor.file_list_dir = root.join("nested");
                editor.file_list_pending_reveal_path = Some(root.join("nested/file.md"));
                editor.sidebar_items_cache = Rc::new(vec![SidebarItem {
                    name: "folder".into(),
                    path: root.join("folder"),
                    depth: 1,
                    is_dir: true,
                    is_expanded: false,
                }]);
                editor.sidebar_items_dirty = false;
                editor
            })
        });
        let (_, cx) = cx.add_window_view(|_, cx| {
            TreeHarness(editor.clone(), cx.observe(&editor, |_, _, cx| cx.notify()))
        });
        let bounds = cx
            .debug_bounds(Box::leak(
                format!("workspace-root-{}", root.display()).into_boxed_str(),
            ))
            .unwrap();
        cx.simulate_click(bounds.center(), Default::default());
        cx.update(|_, cx| {
            editor.update(cx, |editor, _| {
                assert_eq!(editor.sidebar_root, root);
                assert_eq!(editor.file_list_dir, root);
                assert!(editor.file_list_pending_reveal_path.is_none());
                editor.file_list_dir = root.join("nested");
            })
        });
        cx.update(|_, cx| {
            editor.update(cx, |editor, cx| {
                editor.file_list_visible = false;
                editor.activate_workspace_row(root.clone(), cx);
                assert!(!editor.file_list_visible);
                assert_eq!(editor.file_list_dir, root.join("nested"));
                editor.focus_workspace_row(root.clone(), cx);
                editor.sidebar_nav_down(cx);
                assert_ne!(editor.focused_workspace_root.as_ref(), Some(&root));
            })
        });
    }
}
impl EditorView {
    pub(super) fn activate_workspace_row(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.set_notes_folder(root.clone(), cx);
        if self.file_list_visible {
            self.file_list_pending_reveal_path = None;
            self.set_file_list_dir_for_entry(&root, true, cx);
        }
        self.focus_workspace_row(root, cx);
    }

    pub(super) fn focus_workspace_row(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.pending_editor_focus = false;
        self.focused_starred_path = None;
        // Root focus is separate from the workspace's retained item selection.
        self.focused_workspace_root = Some(root);
        cx.notify();
    }

    pub(super) fn navigate_workspace_tree(&mut self, delta: isize, cx: &mut Context<Self>) {
        let children = self.sidebar_items();
        let mut rows = Vec::new();
        if !self.sidebar_starred_collapsed {
            rows.extend(
                self.visible_starred_sidebar_files()
                    .into_iter()
                    .map(|path| (TreeEntryKind::Starred, path)),
            );
        }
        if !self.sidebar_root.as_os_str().is_empty() {
            rows.push((TreeEntryKind::Workspace, self.sidebar_root.clone()));
        }
        rows.extend(
            children
                .iter()
                .map(|item| (TreeEntryKind::File, item.path.clone())),
        );
        if rows.is_empty() {
            return;
        }
        let current = if let Some(root) = &self.focused_workspace_root {
            rows.iter()
                .position(|(kind, path)| *kind == TreeEntryKind::Workspace && path == root)
        } else {
            self.focused_sidebar_path.as_ref().and_then(|path| {
                let target_kind = if self.focused_starred_path.as_ref() == Some(path) {
                    TreeEntryKind::Starred
                } else {
                    TreeEntryKind::File
                };
                rows.iter()
                    .position(|(kind, item)| *kind == target_kind && path == item)
            })
        };
        let next = current.map_or(if delta < 0 { rows.len() - 1 } else { 0 }, |index| {
            index.saturating_add_signed(delta).min(rows.len() - 1)
        });
        let (kind, path) = rows[next].clone();
        if kind == TreeEntryKind::Workspace {
            self.focus_workspace_row(path, cx);
        } else if kind == TreeEntryKind::Starred {
            self.select_starred_sidebar_item(&path, false, false);
            self.ensure_starred_path_visible(&path);
            cx.notify();
        } else {
            self.focused_starred_path = None;
            self.focused_workspace_root = None;
            self.focused_sidebar_path = Some(path.clone());
            if let Some(index) = children.iter().position(|item| item.path == path) {
                self.ensure_sidebar_item_minimally_visible(index, children.len());
            }
            cx.notify();
        }
    }

    pub(super) fn render_workspace_root(
        &self,
        root: PathBuf,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = root == self.sidebar_root;
        let ss = &self.styles.sidebar;
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string())
            .to_uppercase();
        let selected =
            self.file_tree_resource_selected(&moeka_fs::path::ResourcePath::local(&root));
        let label_style = self.styles.workspace_root_label(active);
        let icon_color = if active {
            ss.sidebar_item_selected_icon_color
        } else {
            ss.sidebar_item_icon_color
        };
        let mut row = crate::ui::list::tree_row(
            self.styles.sidebar_tree_row(),
            crate::style::TreeRowState {
                selected,
                focused: false,
                drag_over: false,
                cut: false,
                resizing: self.sidebar_resizing,
            },
            self.ui_scale,
        )
        .opacity(if active { 1.0 } else { 0.5 })
        .id(SharedString::from(format!(
            "workspace-root-{}",
            root.display()
        )))
        .debug_selector(|| format!("workspace-root-{}", root.display()))
        .pl(px(self.scaled(ss.sidebar_root_padding_x_px)))
        .pr(px(self.scaled(ss.sidebar_item_padding_right_px)))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(self.scaled(ss.sidebar_item_gap_px)))
        .child(
            svg()
                .path(ROOT_SVG_PATH)
                .size(px(self.scaled(ss.sidebar_header_root_icon_size_px)))
                .flex_none()
                .text_color(icon_color),
        )
        .child(
            crate::ui::typography::label(label_style, self.ui_scale)
                .min_w(px(0.0))
                .flex_1()
                .truncate()
                .child(name.clone()),
        )
        .when(active, |this| this.child(self.render_workspace_actions(cx)))
        .on_mouse_down(MouseButton::Left, {
            let root = root.clone();
            cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                window.prevent_default();
                this.focus_workspace_row(root.clone(), cx);
                window.focus(&this.focus_handle, cx);
            })
        })
        .on_click({
            let root = root.clone();
            cx.listener(move |this, _, _, cx| {
                this.activate_workspace_row(root.clone(), cx);
                cx.stop_propagation();
            })
        });
        // The notes folder accepts drops, so files can move into it from anywhere.
        row = row.on_drop({
            let root = root.clone();
            cx.listener(move |this, dragged: &DraggedSidebarItems, _, cx| {
                this.clear_sidebar_drag_state(cx);
                this.move_sidebar_items(dragged.paths.clone(), root.clone(), cx);
            })
        });
        if active {
            row = row.on_drop({
                let root = root.clone();
                cx.listener(move |this, dragged: &gpui::ExternalPaths, _, cx| {
                    this.copy_external_paths_into_dir(dragged.paths(), root.clone(), cx);
                })
            });
        }
        row.into_any_element()
    }

    pub(super) fn render_workspace_roots(&self, cx: &mut Context<Self>) -> AnyElement {
        let available = (self.last_window_height
            - self.tab_bar_height()
            - self.scaled(self.styles.sidebar.sidebar_header_height_px)
            - self.sidebar_item_height_px()
            - self.styles.workspace_roots_separator().thickness_px
            - self.sidebar_starred_section_height(!self.sidebar_root.as_os_str().is_empty())
            - self.sidebar_item_height_px() * self.styles.sidebar.sidebar_min_tree_rows)
            .max(0.0);
        div()
            .id("workspace-roots")
            .debug_selector(|| "workspace-roots".into())
            .w_full()
            .min_h(px(0.0))
            .flex_none()
            .max_h(px(available
                * self
                    .styles
                    .sidebar
                    .sidebar_root_region_max_fraction
                    .clamp(0.0, 0.5)))
            .flex()
            .flex_col()
            .children(if self.sidebar_root.as_os_str().is_empty() {
                Vec::new()
            } else {
                vec![self.render_workspace_root(self.sidebar_root.clone(), cx)]
            })
            .into_any_element()
    }
}
