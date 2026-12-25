//! Document export orchestration: save or copy the Markdown source.
use super::*;
use gpui::Context;
use moeka_fs::local::native as fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExportTarget {
    File,
    Clipboard,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct CopiedExport {
    pane: PaneId,
    tab: Option<String>,
    path: Option<PathBuf>,
}

struct ExportPermit;
static EXPORT_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(super) fn export_in_progress() -> bool {
    EXPORT_RUNNING.load(std::sync::atomic::Ordering::Acquire)
}
impl ExportPermit {
    fn acquire() -> anyhow::Result<Self> {
        use std::sync::atomic::Ordering;
        EXPORT_RUNNING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| {
                anyhow::anyhow!(crate::i18n::runtime::RuntimeText::ExportBusy.to_string())
            })?;
        Ok(Self)
    }
}
impl Drop for ExportPermit {
    fn drop(&mut self) {
        EXPORT_RUNNING.store(false, std::sync::atomic::Ordering::Release);
    }
}

#[cfg(not(target_os = "macos"))]
fn export_dialog_path(default_name: &str, title: &str) -> Option<std::path::PathBuf> {
    let default_name = default_name.to_string();
    let title = title.to_string();
    crate::platform::dialog::run(move || {
        rfd::FileDialog::new()
            .set_title(title)
            .set_file_name(default_name)
            .save_file()
    })
}

impl EditorView {
    pub(super) fn export_tab(
        &mut self,
        tab_id: &str,
        target: ExportTarget,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.all_tabs().find(|tab| tab.id == tab_id) else {
            self.notify_error(self.t(crate::i18n::TextKey::Unavailable).to_string(), cx);
            return;
        };
        if tab.kind != TabKind::Editor
            || !tab
                .file_kind
                .as_ref()
                .is_some_and(FileKind::supports_text_buffer)
        {
            self.notify_error(
                crate::i18n::menu_command_label(self.ui_language, "requires_text"),
                cx,
            );
            return;
        }
        let resource = tab.path.as_deref().map(moeka_fs::path::ResourcePath::local);
        if let Some(resource) = resource {
            self.export_resource(resource, target, cx);
        } else {
            let text = if self.tab_state.active_tab_id.as_deref() == Some(tab_id) {
                self.buffer.text().to_string()
            } else {
                tab.snapshot.text.to_string()
            };
            self.export_document_source(None, text, target, Some(tab_id.to_string()), cx);
        }
    }

    fn export_default_name_for_path(&self, source_path: Option<&Path>) -> String {
        let title = source_path
            .and_then(Path::file_stem)
            .and_then(|stem| stem.to_str())
            .filter(|stem| !stem.is_empty())
            .unwrap_or(self.t(crate::i18n::TextKey::Untitled));
        format!("{}.md", title)
    }

    fn open_export_text_for_path(&self, path: &Path) -> Option<std::io::Result<String>> {
        if self.current_file_path.as_deref() == Some(path) && self.active_tab_supports_text_buffer()
        {
            return Some(Ok(self.buffer.text().to_string()));
        }
        if let Some(tab) = self
            .all_tabs()
            .find(|tab| tab.path.as_deref() == Some(path))
        {
            if tab
                .file_kind
                .as_ref()
                .is_some_and(FileKind::supports_text_buffer)
            {
                return Some(Ok(tab.snapshot.text.to_string()));
            }
            return Some(Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                crate::i18n::menu_command_label(self.ui_language, "requires_text"),
            )));
        }
        None
    }

    pub(super) fn export_resource(
        &mut self,
        resource: moeka_fs::path::ResourcePath,
        target: ExportTarget,
        cx: &mut Context<Self>,
    ) {
        if let Ok(path) = resource.local_path() {
            self.export_path(path, target, cx);
        }
    }

    pub(crate) fn export_path(
        &mut self,
        path: PathBuf,
        target: ExportTarget,
        cx: &mut Context<Self>,
    ) {
        if let Some(result) = self.open_export_text_for_path(&path) {
            self.finish_loading_export_path(path, target, result, cx);
            return;
        }

        cx.spawn(async move |this, cx| {
            let read_path = path.clone();
            let result =
                crate::platform::fs_task::run("read export source", read_path.clone(), move || {
                    fs::read_to_string(read_path)
                })
                .await;
            this.update(cx, |editor, cx| {
                editor.finish_loading_export_path(path, target, result, cx);
            })
            .ok();
        })
        .detach();
    }

    fn finish_loading_export_path(
        &mut self,
        path: PathBuf,
        target: ExportTarget,
        result: std::io::Result<String>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(text) => self.export_document(Some(path), text, target, None, cx),
            Err(error) => self.notify_error(
                format!("{}: {error}", self.t(crate::i18n::TextKey::ExportFailed)),
                cx,
            ),
        }
    }

    pub(super) fn export_current(&mut self, target: ExportTarget, cx: &mut Context<Self>) {
        self.export_document(
            self.current_file_path.clone(),
            self.buffer.text().to_string(),
            target,
            self.tab_state.active_tab_id.clone(),
            cx,
        );
    }

    fn export_copy_identity(&self) -> CopiedExport {
        CopiedExport {
            pane: self.current_pane_id(),
            tab: self.tab_state.active_tab_id.clone(),
            path: self.current_file_path.clone(),
        }
    }

    pub(super) fn export_is_copied(&self) -> bool {
        self.copied_export.as_ref() == Some(&self.export_copy_identity())
    }

    fn export_document(
        &mut self,
        source_file_path: Option<PathBuf>,
        text: String,
        target: ExportTarget,
        tab_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.export_document_source(source_file_path, text, target, tab_id, cx);
    }

    fn export_document_source(
        &mut self,
        source_file_path: Option<PathBuf>,
        text: String,
        target: ExportTarget,
        tab_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let title = source_file_path
            .as_deref()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .map(str::to_string)
            .or_else(|| {
                tab_id.as_ref().and_then(|id| {
                    self.all_tabs()
                        .find(|tab| tab.id == *id)
                        .map(|tab| tab.title.clone())
                })
            })
            .unwrap_or_else(|| self.t(crate::i18n::TextKey::Untitled).to_string());
        let default_name = if tab_id.is_some() && source_file_path.is_none() {
            let stem = Path::new(&title)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy();
            format!("{stem}.md")
        } else {
            self.export_default_name_for_path(source_file_path.as_deref())
        };
        let source_is_active = tab_id.as_ref().map_or_else(
            || source_file_path.is_some() && self.current_file_path == source_file_path,
            |id| self.tab_state.active_tab_id.as_ref() == Some(id),
        );
        let feedback =
            (target == ExportTarget::Clipboard && source_is_active && self.buffer.text() == text)
                .then(|| self.export_copy_identity());
        #[cfg(not(target_os = "macos"))]
        let ui_language = self.ui_language;
        cx.spawn(async move |this, cx| {
            let _permit = match ExportPermit::acquire() {
                Ok(permit) => permit,
                Err(error) => {
                    this.update(cx, |editor, cx| editor.notify_diagnostic(error, cx))
                        .ok();
                    return;
                }
            };
            let path = if target == ExportTarget::File {
                #[cfg(target_os = "macos")]
                let maybe_path = match this.update(cx, |_, cx| {
                    cx.prompt_for_new_path(
                        &std::env::home_dir().unwrap_or_default(),
                        Some(&default_name),
                    )
                }) {
                    Ok(receiver) => receiver.await.ok().and_then(Result::ok).flatten(),
                    Err(_) => None,
                };
                #[cfg(not(target_os = "macos"))]
                let dialog_default_name = default_name.clone();
                #[cfg(not(target_os = "macos"))]
                let maybe_path = cx
                    .background_executor()
                    .spawn(async move {
                        let dialog_title =
                            crate::i18n::export_dialog_title(ui_language, "Markdown");
                        export_dialog_path(&dialog_default_name, &dialog_title)
                    })
                    .await;
                let Some(path) = maybe_path else {
                    return;
                };
                Some(path)
            } else {
                None
            };

            let bytes = text.into_bytes();
            let export_error = {
                if let Some(path) = path.as_ref() {
                    let write_path = path.clone();
                    crate::platform::fs_task::run_write(
                        "write export",
                        write_path.clone(),
                        move || file_ops::atomic_write(&write_path, &bytes),
                    )
                    .await
                    .err()
                    .map(|error| error.to_string())
                } else {
                    let prepared = crate::platform::fs_task::run_write(
                        "prepare clipboard export",
                        PathBuf::from(&default_name),
                        move || {
                            crate::platform::clipboard::ExportFile::prepare(&default_name, &bytes)
                        },
                    )
                    .await;
                    match prepared {
                        Err(error) => Some(error.to_string()),
                        Ok(file) => {
                            #[cfg(target_os = "macos")]
                            let result = file.publish();
                            #[cfg(not(target_os = "macos"))]
                            let result = crate::platform::fs_task::run_anyhow(
                                "publish clipboard export",
                                PathBuf::new(),
                                move || file.publish(),
                            )
                            .await;
                            result.err().map(|error| error.to_string())
                        }
                    }
                }
            };
            match export_error {
                Some(error) => {
                    this.update(cx, |editor, cx| {
                        let message =
                            format!("{}: {error}", editor.t(crate::i18n::TextKey::ExportFailed));
                        editor.notify_error(message, cx);
                    })
                    .ok();
                }
                None => {
                    this.update(cx, |editor, cx| {
                        let message = if let Some(path) = path {
                            format!(
                                "{}: {}",
                                editor.t(crate::i18n::TextKey::ExportCompleted),
                                path.display()
                            )
                        } else {
                            if let Some(feedback) = feedback {
                                editor.show_export_copy_feedback(feedback, cx);
                            }
                            editor
                                .t(crate::i18n::TextKey::CopiedToClipboard)
                                .to_string()
                        };
                        editor.notify_info(message, cx);
                    })
                    .ok();
                }
            }
        })
        .detach();
    }

    fn show_export_copy_feedback(&mut self, feedback: CopiedExport, cx: &mut Context<Self>) {
        self.export_copy_feedback_epoch = self.export_copy_feedback_epoch.wrapping_add(1);
        let epoch = self.export_copy_feedback_epoch;
        self.copied_export = Some(feedback.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            this.update(cx, |editor, cx| {
                if editor.export_copy_feedback_epoch == epoch
                    && editor.copied_export.as_ref() == Some(&feedback)
                {
                    editor.copied_export = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_export_error_uses_the_interface_language_and_releases_the_permit() {
        use crate::i18n::{UiLanguage, runtime};
        let _language_lock = crate::editor::RUNTIME_LANGUAGE_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let previous_language = runtime::language();
        runtime::set_language(UiLanguage::ChineseSimplified);
        {
            let _permit = ExportPermit::acquire().unwrap();
            let error = ExportPermit::acquire().err().unwrap();
            assert_eq!(error.to_string(), "另一个导出任务仍在进行中，请等待完成");
        }
        assert!(ExportPermit::acquire().is_ok());
        runtime::set_language(previous_language);
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn export_copy_feedback_is_scoped_and_repeated_copies_keep_their_full_timeout(
        cx: &mut gpui::TestAppContext,
    ) {
        use gpui::AppContext;
        let editor =
            cx.update(|cx| cx.new(|cx| EditorView::new_with_mode(cx, true, Some("draft"), false)));
        editor.update(cx, |editor, cx| {
            let style = editor.styles.utility_export_copy_button();
            assert!(style.selected.foreground.a > style.normal.foreground.a);
            assert_eq!(style.selected_hover.foreground, style.selected.foreground);
            let feedback = editor.export_copy_identity();
            editor.show_export_copy_feedback(feedback.clone(), cx);
            assert!(editor.export_is_copied());
            editor.copied_export.as_mut().unwrap().pane += 1;
            assert!(!editor.export_is_copied());
            editor.copied_export = Some(feedback);
            let tab = editor
                .tab_state
                .active_tab_id
                .replace("different-tab".into());
            assert!(!editor.export_is_copied());
            editor.tab_state.active_tab_id = tab;
            editor.current_file_path = Some("different.md".into());
            assert!(!editor.export_is_copied());
            editor.current_file_path = None;
            assert!(editor.export_is_copied());
        });
        cx.executor().run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(1));
        editor.update(cx, |editor, cx| {
            editor.show_export_copy_feedback(editor.export_copy_identity(), cx);
        });
        cx.executor().run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(1100));
        cx.executor().run_until_parked();
        editor.update(cx, |editor, _| assert!(editor.export_is_copied()));
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.executor().run_until_parked();
        editor.update(cx, |editor, _| assert!(!editor.export_is_copied()));
    }
}
