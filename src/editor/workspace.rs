//! The single notes folder: one remembered root (sidebar_root) owns the
//! tree, file list, search and starred files. Multi-workspace state parking
//! and switching were removed.

use super::*;

impl EditorView {
    pub(crate) fn visible_pane_ids(&self) -> Vec<PaneId> {
        self.pane_layout.leaf_ids()
    }

    pub(crate) fn reject_workspace_root_mutation(
        &mut self,
        paths: &[PathBuf],
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.sidebar_root.as_os_str().is_empty()
            && paths.iter().any(|path| self.sidebar_root.starts_with(path))
        {
            self.notify_error(
                crate::i18n::runtime::RuntimeText::WorkspaceRootProtected.to_string(),
                cx,
            );
            true
        } else {
            false
        }
    }
}
