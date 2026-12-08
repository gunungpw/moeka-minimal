use gpui::{ClickEvent, Context, MouseDownEvent, Window};
use moeka_fs::path::ResourcePath;

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ResourceMenuAction {
    NewFile,
    NewDirectory,
    Export,
    Star,
    Rename,
    Delete,
    Cut,
    Copy,
    Paste,
    CopyPath,
    CopyRelativePath,
    Collapse,
    Expand,
    Search,
    Reveal,
    CloseWorkspace,
    Separator,
}

pub(super) fn resource_menu_actions(
    root: bool,
    directory: bool,
    markdown: bool,
    count: usize,
    paste: bool,
) -> Vec<ResourceMenuAction> {
    use ResourceMenuAction::*;
    let mut actions = vec![NewFile, NewDirectory, Separator];
    if root {
        if paste {
            actions.extend([Paste, Separator]);
        }
        actions.extend([
            Collapse,
            Expand,
            Separator,
            Search,
            CopyPath,
            CopyRelativePath,
        ]);
    } else {
        if !directory {
            if markdown {
                actions.extend([Export, Separator]);
            }
            actions.extend([Star, Separator]);
        }
        actions.push(Separator);
        if count == 1 {
            actions.push(Rename);
        }
        actions.extend([Delete, Separator, Cut, Copy]);
        if paste {
            actions.push(Paste);
        }
        actions.extend([
            Separator,
            CopyPath,
            CopyRelativePath,
            Separator,
            Collapse,
            Expand,
        ]);
    }
    actions.extend([Separator, Reveal]);
    if root {
        actions.extend([Separator, CloseWorkspace]);
    }
    actions
}

pub(super) fn resource_is_within(path: &ResourcePath, root: &ResourcePath) -> bool {
    let mut current = Some(path.clone());
    while let Some(path) = current {
        if &path == root {
            return true;
        }
        current = path.parent();
    }
    false
}

pub(super) fn filter_resource_roots(resources: Vec<ResourcePath>) -> Vec<ResourcePath> {
    resources
        .iter()
        .enumerate()
        .filter(|(index, resource)| {
            !resources.iter().enumerate().any(|(other_index, other)| {
                if *resource == other {
                    other_index < *index
                } else {
                    resource_is_within(resource, other)
                }
            })
        })
        .map(|(_, resource)| resource.clone())
        .collect()
}

#[cfg(test)]
mod resource_menu_tests {
    use super::*;

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn file_list_shift_selection_uses_list_rows_when_tree_hides_files(
        cx: &mut gpui::TestAppContext,
    ) {
        use gpui::AppContext as _;
        let editor = cx
            .update(|cx| cx.new(|cx| EditorView::new_with_mode(cx, true, false, Some(""), false)));
        editor.update(cx, |editor, _| {
            editor.file_list_visible = true;
            editor.sidebar_items_cache = Rc::new(Vec::new());
            editor.sidebar_items_dirty = false;
            editor.file_list_items = ["first.md", "second.md", "third.md"]
                .into_iter()
                .map(|name| FileListItem {
                    path: PathBuf::from(name),
                    name: name.into(),
                    modified: std::time::UNIX_EPOCH,
                    created: std::time::UNIX_EPOCH,
                    details: None,
                })
                .collect();
            editor.select_file_list_resource(
                &ResourcePath::local(Path::new("first.md")),
                false,
                false,
            );
            editor.select_file_list_resource(
                &ResourcePath::local(Path::new("third.md")),
                true,
                false,
            );
            assert_eq!(
                editor.selected_sidebar_paths,
                HashSet::from([
                    PathBuf::from("first.md"),
                    PathBuf::from("second.md"),
                    PathBuf::from("third.md"),
                ])
            );
        });
    }

    #[test]
    fn resource_menu_order_covers_local_actions() {
        use ResourceMenuAction::*;
        for (root, directory, markdown, count, paste) in [
            (true, true, false, 1, true),
            (false, true, false, 2, true),
            (false, false, true, 1, false),
            (false, false, true, 3, true),
        ] {
            let actions = resource_menu_actions(root, directory, markdown, count, paste);
            assert_eq!(actions.contains(&Rename), !root && count == 1);
            assert_eq!(actions.contains(&Paste), paste);
            assert_eq!(actions.contains(&Export), !root && !directory && markdown);
            assert_eq!(actions.contains(&CloseWorkspace), root);
            assert!(actions.contains(&Collapse) && actions.contains(&Expand));
            assert!(actions.contains(&Reveal));
            assert!(!root || !actions.contains(&Delete));
        }
    }
    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn clipboard_and_batch_stars_share_resource_state(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext as _;
        let editor = cx
            .update(|cx| cx.new(|cx| EditorView::new_with_mode(cx, true, false, Some(""), false)));
        editor.update(cx, |editor, cx| {
            let local = ResourcePath::local(Path::new("local.md"));
            editor.set_local_file_tree_clipboard(FileClipboard {
                paths: vec![PathBuf::from("local.md")],
                is_cut: false,
            });
            assert_eq!(
                editor.resource_clipboard_contents().unwrap().resources,
                vec![local.clone()]
            );
            editor.set_resources_starred(&[local.clone()], true, cx);
            assert!(editor.resource_is_starred(&local));
            editor.set_resources_starred(&[local.clone()], false, cx);
            assert!(!editor.resource_is_starred(&local));
            editor.confirm_resource_trash(vec![local], cx);
            assert!(matches!(
                &editor.dialog.as_ref().unwrap().action,
                DialogAction::DeletePath { .. }
            ));
        });
    }
}

#[cfg(test)]
#[test]
fn additive_range_preserves_prior_selection_and_skips_hidden_items() {
    let mut selection = HashSet::from([0, 2]);
    let mut anchor = Some(2);
    select_tree_item(&mut selection, &mut anchor, &5, &[0, 2, 4, 5], true, true);
    assert_eq!(selection, HashSet::from([0, 2, 4, 5]));
    select_tree_item(&mut selection, &mut anchor, &4, &[0, 2, 4, 5], true, false);
    assert_eq!(selection, HashSet::from([2, 4]));
}

pub(super) fn select_tree_item<T: Clone + Eq + std::hash::Hash>(
    selected: &mut HashSet<T>,
    anchor: &mut Option<T>,
    item: &T,
    visible: &[T],
    shift: bool,
    additive: bool,
) {
    if !additive {
        selected.clear();
    }
    if shift {
        if let Some(start) = anchor
            .as_ref()
            .and_then(|key| visible.iter().position(|v| v == key))
            && let Some(end) = visible.iter().position(|v| v == item)
        {
            selected.extend(visible[start.min(end)..=start.max(end)].iter().cloned());
            return;
        }
        selected.insert(item.clone());
    } else if !additive || !selected.remove(item) {
        selected.insert(item.clone());
    }
    *anchor = Some(item.clone());
}

impl EditorView {
    pub(super) fn open_workspace_resource_context_menu(
        &mut self,
        resource: ResourcePath,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Ok(path) = resource.local_path() {
            self.focus_workspace_row(path, cx);
        }
        window.prevent_default();
        cx.stop_propagation();
        if !self.file_tree_resource_selected(&resource) {
            self.select_file_tree_resource(&resource, false, false);
        }
        self.open_context_menu(
            ContextMenu {
                position: event.position,
                kind: ContextMenuKind::FileTreeResource {
                    resource,
                    is_dir: true,
                    is_root: true,
                },
            },
            true,
            cx,
        );
        window.focus(&self.focus_handle);
    }

    pub(super) fn select_file_list_resource(
        &mut self,
        resource: &ResourcePath,
        shift: bool,
        secondary: bool,
    ) {
        if let Ok(path) = resource.local_path() {
            let visible = self
                .file_list_items
                .iter()
                .map(|item| item.path.clone())
                .collect::<Vec<_>>();
            select_tree_item(
                &mut self.selected_sidebar_paths,
                &mut self.sidebar_selection_anchor,
                &path,
                &visible,
                shift,
                secondary,
            );
            self.focused_sidebar_path = Some(path);
            self.focused_workspace_root = None;
            self.focused_starred_path = None;
        }
    }

    pub(super) fn paste_resource_clipboard(
        &mut self,
        target: ResourcePath,
        cx: &mut Context<Self>,
    ) {
        let Some(clipboard) = self.resource_clipboard_contents() else {
            return;
        };
        self.paste_resources(clipboard, true, target, cx);
    }

    fn paste_resources(
        &mut self,
        clipboard: ResourceClipboard,
        from_clipboard: bool,
        target: ResourcePath,
        cx: &mut Context<Self>,
    ) {
        if clipboard.is_cut
            && clipboard.resources.iter().any(|resource| {
                self.workspaces
                    .iter()
                    .any(|root| resource_is_within(&ResourcePath::local(root), resource))
            })
        {
            self.notify_error(
                crate::i18n::runtime::RuntimeText::WorkspaceRootProtected.to_string(),
                cx,
            );
            return;
        }
        let paths = clipboard
            .resources
            .iter()
            .map(ResourcePath::local_path)
            .collect::<std::io::Result<Vec<_>>>();
        match (paths, target.local_path()) {
            (Ok(paths), Ok(target)) => {
                // A drop borrows the local clipboard slot and gives it back.
                let saved = (!from_clipboard)
                    .then(|| (self.resource_clipboard.take(), self.file_clipboard.take()));
                if from_clipboard {
                    self.resource_clipboard = None;
                }
                self.file_clipboard = Some(FileClipboard {
                    paths,
                    is_cut: clipboard.is_cut,
                });
                self.paste_into_dir(target, cx);
                if let Some((resources, files)) = saved {
                    self.resource_clipboard = resources;
                    self.file_clipboard = files;
                }
            }
            (Err(error), _) | (_, Err(error)) => self.notify_error(error.to_string(), cx),
        }
    }

    pub(super) fn confirm_resource_trash(
        &mut self,
        resources: Vec<ResourcePath>,
        cx: &mut Context<Self>,
    ) {
        let resources = filter_resource_roots(resources);
        match resources
            .iter()
            .map(ResourcePath::local_path)
            .collect::<std::io::Result<Vec<_>>>()
        {
            Ok(paths) => self.show_sidebar_delete_dialog(paths, cx),
            Err(error) => self.notify_error(error.to_string(), cx),
        }
    }

    pub(super) fn reveal_resource_in_tree(
        &mut self,
        resource: ResourcePath,
        cx: &mut Context<Self>,
    ) {
        if let Ok(path) = resource.local_path() {
            self.activate_resource_workspace(&resource, cx);
            self.locate_path_in_sidebar(path, cx);
        }
    }

    pub(super) fn perform_resource_menu_action(
        &mut self,
        action: ResourceMenuAction,
        resource: &ResourcePath,
        resources: &[ResourcePath],
        directory: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use ResourceMenuAction::*;
        let local = resource.local_path().ok();
        match action {
            CopyPath | CopyRelativePath => {
                let text = resources
                    .iter()
                    .map(|path| self.resource_path_text(path, action == CopyRelativePath))
                    .collect::<Vec<_>>()
                    .join("\n");
                self.copy_text_to_clipboard(text, cx);
            }
            Star => {
                let starred = !resources.iter().all(|path| self.resource_is_starred(path));
                self.set_resources_starred(resources, starred, cx);
            }
            Copy | Cut => self.set_resource_clipboard(resources.to_vec(), action == Cut),
            Delete => self.confirm_resource_trash(resources.to_vec(), cx),
            CloseWorkspace => {
                if let Some(path) = local {
                    self.close_workspace(&path, cx);
                }
            }
            Reveal => {
                if let Some(path) = local {
                    self.reveal_in_file_manager(&path, cx);
                }
            }
            NewFile | NewDirectory | Paste => {
                let parent = if directory {
                    Some(resource.clone())
                } else {
                    resource.parent()
                };
                let Some(parent) = parent else {
                    self.notify_error(
                        crate::i18n::runtime::RuntimeText::FileAction.to_string(),
                        cx,
                    );
                    return;
                };
                self.activate_resource_workspace(resource, cx);
                if action == Paste {
                    self.paste_resource_clipboard(parent, cx);
                } else if let Ok(path) = parent.local_path() {
                    if action == NewDirectory {
                        self.start_create_dir(path, window, cx);
                    } else {
                        self.start_create_file(path, window, cx);
                    }
                }
            }
            Rename => {
                self.activate_resource_workspace(resource, cx);
                if let Some(path) = local {
                    self.start_rename(path, window, cx);
                }
            }
            Collapse | Expand | Search => {
                self.activate_resource_workspace(resource, cx);
                match action {
                    Collapse => self.collapse_all_dirs(cx),
                    Expand => self.expand_all_dirs(cx),
                    _ => {
                        if !self.workspace_search_visible {
                            self.toggle_workspace_search(window, cx);
                        }
                    }
                }
            }
            Export | Separator => unreachable!("non-action menu entries"),
        }
        cx.notify();
    }

    pub(super) fn resource_menu_paths(
        &self,
        resource: &ResourcePath,
        root: bool,
    ) -> Vec<ResourcePath> {
        if root {
            return vec![resource.clone()];
        }
        let paths = match resource.local_path() {
            Ok(path) => self
                .sidebar_context_paths(&path)
                .iter()
                .map(|path| ResourcePath::local(path))
                .collect(),
            Err(_) => Vec::new(),
        };
        filter_resource_roots(paths)
    }

    pub(super) fn activate_resource_workspace(
        &mut self,
        resource: &ResourcePath,
        cx: &mut Context<Self>,
    ) {
        if let Ok(path) = resource.local_path()
            && let Some(root) = self.workspace_root_for_path(&path)
        {
            self.switch_workspace(root, cx);
        }
    }

    pub(super) fn resource_path_text(&self, resource: &ResourcePath, relative: bool) -> String {
        match resource.local_path() {
            Ok(path) => self
                .path_copy_text(&path, relative)
                .unwrap_or_else(|| path.display().to_string()),
            Err(_) => resource.path.to_string(),
        }
    }

    pub(super) fn resource_is_starred(&self, resource: &ResourcePath) -> bool {
        let workspace = self.active_starred_workspace_key();
        resource
            .local_path()
            .is_ok_and(|path| self.app_settings.is_starred_file(&workspace, &path))
    }

    pub(super) fn resource_is_known_file(&self, resource: &ResourcePath) -> bool {
        resource
            .local_path()
            .is_ok_and(|path| self.sidebar_cached_path_is_dir(&path) == Some(false))
    }

    pub(super) fn set_resources_starred(
        &mut self,
        resources: &[ResourcePath],
        starred: bool,
        cx: &mut Context<Self>,
    ) {
        let workspace = self.active_starred_workspace_key();
        for resource in resources {
            let Ok(path) = resource.local_path() else {
                continue;
            };
            if starred {
                self.app_settings
                    .add_starred_file(&workspace, Self::normalize_sidebar_path(&path));
            } else {
                self.app_settings
                    .remove_starred_file(&workspace, &Self::normalize_sidebar_path(&path));
            }
        }
        if starred {
            self.sidebar_starred_collapsed = false;
            self.app_settings.stars_for_mut(&workspace).collapsed = false;
        }
        self.save_settings_in_background(cx);
        cx.notify();
    }

    pub(super) fn resource_clipboard_contents(&self) -> Option<ResourceClipboard> {
        self.resource_clipboard.clone().or_else(|| {
            self.file_clipboard
                .as_ref()
                .map(|clipboard| ResourceClipboard {
                    resources: clipboard
                        .paths
                        .iter()
                        .map(|path| ResourcePath::local(path))
                        .collect(),
                    is_cut: clipboard.is_cut,
                })
        })
    }

    pub(super) fn set_resource_clipboard(&mut self, resources: Vec<ResourcePath>, cut: bool) {
        self.file_clipboard = None;
        self.resource_clipboard = Some(ResourceClipboard {
            resources: filter_resource_roots(resources),
            is_cut: cut,
        });
    }

    pub(super) fn set_local_file_tree_clipboard(&mut self, clipboard: FileClipboard) {
        self.resource_clipboard = None;
        self.file_clipboard = Some(clipboard);
    }

    pub(super) fn file_tree_resource_selected(&self, resource: &ResourcePath) -> bool {
        let Ok(path) = resource.local_path() else {
            return false;
        };
        if self.workspaces.contains(&path) {
            self.focused_workspace_root.as_ref() == Some(&path)
        } else {
            self.focused_workspace_root.is_none() && self.selected_sidebar_paths.contains(&path)
        }
    }

    pub(super) fn file_tree_resource_focused(&self, resource: &ResourcePath) -> bool {
        let Ok(path) = resource.local_path() else {
            return false;
        };
        self.focused_workspace_root.is_none()
            && self.focused_sidebar_path.as_ref() == Some(&path)
            && self.focused_starred_path.is_none()
    }

    pub(super) fn select_file_tree_resource(
        &mut self,
        resource: &ResourcePath,
        shift: bool,
        secondary: bool,
    ) {
        if let Ok(path) = resource.local_path() {
            self.sidebar_select_item(&path, shift, secondary);
        }
    }

    pub(super) fn activate_file_tree_resource(
        &mut self,
        resource: ResourcePath,
        is_dir: bool,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.modifiers();
        let secondary = modifiers.secondary();
        let modified = secondary || modifiers.shift;
        self.select_file_tree_resource(&resource, modifiers.shift, secondary);
        if !modified {
            let Ok(path) = resource.local_path() else {
                return;
            };
            self.set_file_list_dir_for_entry(&path, is_dir, cx);
            if is_dir {
                self.toggle_sidebar_directory(path, cx);
            } else {
                self.suppress_next_sidebar_sync_path = Some(path.clone());
                if event.click_count() >= 2 {
                    self.clear_sidebar_keyboard_focus();
                    self.open_path_in_permanent_tab(path, true, cx);
                    self.move_cursor_to_first_line_end();
                    self.request_editor_focus(cx);
                } else if !self.switch_to_existing_editor_tab_for_path(&path, false, cx) {
                    self.open_path_in_preview_tab(path, false, cx);
                }
            }
        }
        window.focus(&self.focus_handle);
        window.prevent_default();
        cx.notify();
    }

    pub(super) fn open_file_tree_resource_context_menu(
        &mut self,
        resource: ResourcePath,
        is_dir: bool,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.prevent_default();
        cx.stop_propagation();
        if !self.file_tree_resource_selected(&resource) {
            self.select_file_tree_resource(&resource, false, false);
        }
        let is_root = resource
            .local_path()
            .ok()
            .is_some_and(|path| path == self.sidebar_root);
        if let Ok(path) = resource.local_path() {
            self.focused_sidebar_path = Some(path);
        }
        self.open_context_menu(
            ContextMenu {
                position: event.position,
                kind: ContextMenuKind::FileTreeResource {
                    resource,
                    is_dir,
                    is_root,
                },
            },
            true,
            cx,
        );
        window.focus(&self.focus_handle);
    }
}
