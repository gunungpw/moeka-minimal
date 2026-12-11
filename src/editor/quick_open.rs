use std::path::Path;

use super::*;
use gpui::{AnyElement, Context, MouseButton, Window, div, prelude::*, px};

pub(crate) use moeka_search::quick_open::*;

impl EditorView {
    pub(crate) fn render_search_shortcut_footer(&self, primary_action: &str) -> AnyElement {
        let styles = &self.styles.quick_open;
        let key_bg = styles.quick_open_result_shortcut_bg;
        let key_border = crate::theme::with_alpha(styles.quick_open_panel_border_color, 0.35);
        let text_color = styles.quick_open_result_secondary_text_color;
        let font_size = self.scaled(styles.quick_open_result_path_font_size_px);
        let hint = |keys: &'static str, label: String| {
            div()
                .flex()
                .items_center()
                .gap(px(
                    self.scaled(self.styles.ui.space(crate::style::SpaceStep::One))
                ))
                .child(
                    div()
                        .h(px(self.scaled(16.0)))
                        .min_w(px(self.scaled(20.0)))
                        .px(px(
                            self.scaled(self.styles.ui.space(crate::style::SpaceStep::One))
                        ))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(
                            self.scaled(self.styles.ui.spec.appearance.corners.factor() * 4.0)
                        ))
                        .bg(key_bg)
                        .border(px(self.ui_border_width(self.scaled(1.0))))
                        .border_color(key_border)
                        .text_color(styles.quick_open_result_text_color)
                        .child(keys),
                )
                .child(label)
        };

        div()
            .w_full()
            .h(px(self.scaled(28.0)))
            .flex_none()
            .px(px(
                self.scaled(self.styles.ui.space(crate::style::SpaceStep::Two))
            ))
            .flex()
            .items_center()
            .gap(px(self.scaled(
                self.styles.ui.space(crate::style::SpaceStep::Three),
            )))
            .border_t(px(self.ui_border_width(1.0)))
            .border_color(styles.quick_open_panel_border_color)
            .text_size(px(font_size))
            .text_color(text_color)
            .child(hint(
                "↑ ↓",
                crate::i18n::search_menu_footer_label(self.ui_language, "select").to_string(),
            ))
            .child(hint("↵", primary_action.to_string()))
            .child(hint(
                "esc",
                crate::i18n::search_menu_footer_label(self.ui_language, "close").to_string(),
            ))
            .into_any_element()
    }

    pub(crate) fn on_open_file_dialog(
        &mut self,
        _: &OpenFileDialog,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(not(target_os = "macos"))]
        let title = self.t(crate::i18n::TextKey::OpenFile).to_string();
        cx.spawn(async move |this, cx| {
            #[cfg(target_os = "macos")]
            let maybe_path = match this.update(cx, |_, cx| {
                cx.prompt_for_paths(gpui::PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: None,
                })
            }) {
                Ok(receiver) => receiver
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .flatten()
                    .and_then(|mut paths| paths.pop()),
                Err(_) => None,
            };
            #[cfg(not(target_os = "macos"))]
            let maybe_path = cx
                .background_executor()
                .spawn(async move { helpers::pick_markdown_file_blocking(&title) })
                .await;
            if let Some(path) = maybe_path {
                let _ = this.update(cx, |editor, cx| {
                    editor.open_path_in_permanent_tab(path, true, cx);
                });
            }
        })
        .detach();
    }

    pub(crate) fn quick_open_text_input_styles(&self) -> crate::style::TextInputStyles {
        self.styles
            .input_styles(crate::style::InputRole::QuickOpen, self.ui_scale)
    }

    pub(crate) fn on_quick_open(
        &mut self,
        _: &QuickOpen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_quick_open(window, cx);
    }

    pub(crate) fn toggle_quick_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quick_open_visible = !self.quick_open_visible;
        if !self.quick_open_visible {
            self.close_quick_open(window, cx);
            return;
        }

        if self.quick_open_editor.is_none() {
            let styles = self.quick_open_text_input_styles();
            let placeholder = self
                .t(crate::i18n::TextKey::QuickOpenPlaceholder)
                .to_string();
            let editor =
                cx.new(move |cx| crate::text_input::TextInput::new(styles, &placeholder, cx));
            cx.subscribe(
                &editor,
                |this, _editor, event: &crate::text_input::TextInputEvent, cx| match event {
                    crate::text_input::TextInputEvent::Changed => {
                        let query = this
                            .quick_open_editor
                            .as_ref()
                            .map(|e| e.read(cx).text().to_string())
                            .unwrap_or_default();
                        this.quick_open_query = query;
                        this.run_quick_open_search(cx);
                    }
                    crate::text_input::TextInputEvent::Submit
                    | crate::text_input::TextInputEvent::SubmitBackward => {
                        this.confirm_quick_open(cx);
                    }
                    crate::text_input::TextInputEvent::Escape => {
                        this.quick_open_visible = false;
                        this.quick_open_task = None;
                        this.reset_quick_open_state(cx);
                        this.pending_editor_focus = true;
                        cx.notify();
                    }
                    crate::text_input::TextInputEvent::MoveUp => {
                        this.move_quick_open_selection(-1, cx);
                    }
                    crate::text_input::TextInputEvent::MoveDown => {
                        this.move_quick_open_selection(1, cx);
                    }
                },
            )
            .detach();
            self.quick_open_editor = Some(editor);
        }

        self.quick_open_selected_index = 0;
        self.quick_open_render_limit = super::list_viewport::SEARCH_LIST_POLICY.initial_count;
        self.run_quick_open_search(cx);

        if let Some(editor) = &self.quick_open_editor {
            editor.update(cx, |ti, cx| {
                ti.styles = self.quick_open_text_input_styles();
                ti.set_text(&self.quick_open_query, cx);
                ti.select_all(cx);
            });
            editor.focus_handle(cx).focus(window, cx);
        }

        cx.notify();
    }

    /// Clears query, results and selection so the next open starts fresh.
    pub(crate) fn reset_quick_open_state(&mut self, cx: &mut Context<Self>) {
        self.quick_open_query.clear();
        self.quick_open_results.clear();
        self.quick_open_selected_index = 0;
        self.quick_open_render_limit = super::list_viewport::SEARCH_LIST_POLICY.initial_count;
        self.quick_open_scroll_handle.scroll_to_item(0);
        if let Some(editor) = self.quick_open_editor.clone() {
            editor.update(cx, |ti, cx| ti.set_text("", cx));
        }
        self.quick_open_query.clear();
    }

    pub(crate) fn close_quick_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quick_open_visible = false;
        self.quick_open_task = None;
        self.reset_quick_open_state(cx);
        window.focus(&self.focus_handle(cx), cx);
        cx.notify();
    }

    pub(crate) fn move_quick_open_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let total = self.quick_open_results.len();
        if total == 0 {
            self.quick_open_selected_index = 0;
            cx.notify();
            return;
        }

        let len = total as isize;
        let current = self.quick_open_selected_index as isize;
        self.quick_open_selected_index = (current + delta).clamp(0, len - 1) as usize;
        if self.quick_open_selected_index + 1 > self.quick_open_render_limit {
            self.quick_open_render_limit = super::list_viewport::SEARCH_LIST_POLICY.ensure_index(
                self.quick_open_render_limit,
                total,
                self.quick_open_selected_index,
            );
        }
        self.quick_open_scroll_handle
            .scroll_to_item(self.quick_open_selected_index);
        cx.notify();
    }

    fn maybe_extend_quick_open_results(&mut self, cx: &mut Context<Self>) {
        let total = self.quick_open_results.len();
        if total <= self.quick_open_render_limit {
            return;
        }

        let bottom_item = self.quick_open_scroll_handle.bottom_item();
        let next = super::list_viewport::SEARCH_LIST_POLICY.extend_near_end(
            self.quick_open_render_limit,
            total,
            bottom_item,
        );
        if next != self.quick_open_render_limit {
            self.quick_open_render_limit = next;
            cx.notify();
        }
    }

    pub(crate) fn confirm_quick_open(&mut self, cx: &mut Context<Self>) {
        let result = self
            .quick_open_results
            .get(self.quick_open_selected_index)
            .cloned();
        self.quick_open_visible = false;
        self.quick_open_task = None;
        self.reset_quick_open_state(cx);
        cx.notify();
        if let Some(result) = result {
            self.open_sidebar_file(result.path, cx);
        }
    }

    pub(crate) fn run_quick_open_search(&mut self, cx: &mut Context<Self>) {
        let root = self.sidebar.root.clone();
        if root.as_os_str().is_empty() {
            self.quick_open_results.clear();
            self.quick_open_selected_index = 0;
            self.quick_open_task = None;
            self.quick_open_epoch = self.quick_open_epoch.wrapping_add(1);
            self.quick_open_render_limit = super::list_viewport::SEARCH_LIST_POLICY.initial_count;
            cx.notify();
            return;
        }
        // Keep the outstanding request alive until it reports a timeout/result;
        // replacing its task cannot cancel a blocked kernel read.
        if self.quick_open_task.is_some() || file_watch::operation_suppressed("Find files", &root) {
            return;
        }

        let query = self.quick_open_query.clone();
        self.quick_open_epoch = self.quick_open_epoch.wrapping_add(1);
        let epoch = self.quick_open_epoch;
        let cached_paths = (self.quick_open_index_root.as_deref() == Some(root.as_path()))
            .then(|| self.quick_open_file_index.clone());
        let task = cx.spawn(async move |this, cx| {
            let background_root = root.clone();
            let background_query = query.clone();
            let outcome = crate::platform::fs_task::run("Find files", root.clone(), move || {
                let paths = match cached_paths {
                    Some(paths) => paths,
                    None => {
                        let mut paths = Vec::new();
                        collect_openable_files(&background_root, &mut paths)?;
                        paths
                    }
                };
                let results = collect_quick_open_results_from_paths(
                    &background_root,
                    &background_query,
                    &paths,
                );
                crate::platform::fs_task::check_deadline()?;
                Ok((paths, results))
            })
            .await;

            this.update(cx, |this, cx| {
                if this.quick_open_epoch != epoch {
                    return;
                }
                this.quick_open_task = None;
                if !this.quick_open_visible {
                    return;
                }
                if this.sidebar.root != root {
                    this.run_quick_open_search(cx);
                    return;
                }
                let (paths, results) = match outcome {
                    Ok(results) => results,
                    Err(error) => {
                        this.notify_fs_error("Find files", &root, error, cx);
                        return;
                    }
                };
                this.quick_open_file_index = paths;
                this.quick_open_index_root = Some(root);
                if this.quick_open_query != query {
                    this.run_quick_open_search(cx);
                    return;
                }
                this.quick_open_results = results;
                this.quick_open_selected_index = 0;
                this.quick_open_render_limit =
                    super::list_viewport::SEARCH_LIST_POLICY.initial_count;
                this.quick_open_scroll_handle.scroll_to_item(0);
                cx.notify();
            })
            .ok();
        });
        self.quick_open_task = Some(task);
    }

    pub(crate) fn render_quick_open_overlay(&self, cx: &mut Context<Self>) -> AnyElement {
        let styles = &self.styles.quick_open;
        let border = styles.quick_open_panel_border_color;
        let text_primary = styles.quick_open_result_text_color;
        let text_secondary = styles.quick_open_result_secondary_text_color;
        let match_color = styles.quick_open_result_match_text_color;
        let backdrop = styles.quick_open_backdrop_bg;

        let panel_w = self.scaled(styles.quick_open_panel_width_px);
        let sidebar_w = self.sidebar_width();
        let right_panel_w = self.right_panel_width();
        let editor_w = (self.last_window_width - sidebar_w - right_panel_w).max(panel_w);
        let panel_left = sidebar_w + (editor_w - panel_w) / 2.0;
        let panel_top =
            (self.last_window_height / 5.0).max(self.scaled(styles.quick_open_panel_top_offset_px));
        let path_font = self.scaled(styles.quick_open_result_path_font_size_px);
        let name_font = self.scaled(styles.quick_open_result_name_font_size_px);
        let max_results_h = self.scaled(styles.quick_open_results_max_height_px);
        let workspace_name = self.sidebar_root_name();
        let workspace_name_char_len = workspace_name.chars().count();

        let mut result_children: Vec<AnyElement> = Vec::new();
        if self.quick_open_results.is_empty() {
            let message = if self.quick_open_query.is_empty() {
                self.t(crate::i18n::TextKey::QuickOpenEmpty)
            } else if self.quick_open_task.is_some() {
                self.t(crate::i18n::TextKey::Searching)
            } else {
                self.t(crate::i18n::TextKey::QuickOpenNoResults)
            };
            result_children.push(
                crate::ui::list::empty(self.styles.search_menu_empty(), self.ui_scale)
                    .child(message)
                    .into_any_element(),
            );
        } else {
            for (index, result) in self
                .quick_open_results
                .iter()
                .take(self.quick_open_render_limit)
                .enumerate()
            {
                let is_selected = index == self.quick_open_selected_index;
                let path = result.path.clone();
                let relative_path = path
                    .strip_prefix(&self.sidebar.root)
                    .unwrap_or(path.as_path())
                    .display()
                    .to_string();
                let relative_directory = Path::new(&relative_path)
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .map(|parent| parent.display().to_string());
                let file_name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| relative_path.clone());
                let (directory_path, path_match_indices) =
                    if let Some(relative_directory) = relative_directory {
                        let prefix_offset = workspace_name_char_len + 1;
                        let relative_directory_char_len = relative_directory.chars().count();
                        (
                            format!("{workspace_name}/{relative_directory}"),
                            result
                                .path_match_indices
                                .iter()
                                .copied()
                                .filter(|index| *index < relative_directory_char_len)
                                .map(|index| index + prefix_offset)
                                .collect::<Vec<_>>(),
                        )
                    } else {
                        (workspace_name.clone(), Vec::new())
                    };
                let file_name_el = render_highlighted_text(
                    &file_name,
                    &result.file_name_match_indices,
                    text_primary,
                    match_color,
                    name_font,
                );
                let path_el = render_highlighted_text(
                    &directory_path,
                    &path_match_indices,
                    text_secondary,
                    match_color,
                    path_font,
                );

                result_children.push(
                    crate::ui::list::list_item(
                        self.styles.command_item(),
                        crate::style::ControlState {
                            selected: is_selected,
                            ..Default::default()
                        },
                        self.ui_scale,
                    )
                    .id(SharedString::from(format!("quick-open-{}", index)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .items_center()
                            .gap(px(self.scaled(
                                self.styles.ui.space(crate::style::SpaceStep::OneAndHalf),
                            )))
                            .child(div().flex_none().child(file_name_el))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .child(path_el),
                            ),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Some(pos) = this
                                .quick_open_results
                                .iter()
                                .position(|candidate| candidate.path == path)
                            {
                                this.quick_open_selected_index = pos;
                            }
                            this.confirm_quick_open(cx);
                        }),
                    )
                    .into_any_element(),
                );
            }
        }

        div()
            .occlude()
            .absolute()
            .left(px(0.0))
            .top(px(0.0))
            .w_full()
            .h_full()
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(0.0))
                    .w_full()
                    .h_full()
                    .bg(backdrop)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.close_quick_open(window, cx);
                        }),
                    ),
            )
            .child(
                crate::ui::surface::surface(&self.styles.command_surface(), self.ui_scale)
                    .id("quick-open-overlay")
                    .absolute()
                    .top(px(panel_top))
                    .left(px(panel_left.max(0.0)))
                    .w(px(panel_w))
                    .overflow_hidden()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, window, cx| {
                            cx.stop_propagation();
                            window.prevent_default();
                        }),
                    )
                    .child(
                        div()
                            .w_full()
                            .px(px(self.scaled(styles.quick_open_input_padding_x_px)))
                            .py(px(self.scaled(styles.quick_open_input_padding_y_px)))
                            .border_b(px(self.ui_border_width(1.0)))
                            .border_color(border)
                            .when_some(self.quick_open_editor.clone(), |this, editor| {
                                this.child(editor)
                            }),
                    )
                    .child(
                        div()
                            .id("quick-open-results")
                            .w_full()
                            .flex_1()
                            .max_h(px(max_results_h))
                            .overflow_y_scroll()
                            .on_scroll(cx.listener(|this, _, _, cx| {
                                this.maybe_extend_quick_open_results(cx);
                            }))
                            .track_scroll(&self.quick_open_scroll_handle)
                            .children(result_children),
                    )
                    .child(self.render_search_shortcut_footer(
                        crate::i18n::search_menu_footer_label(self.ui_language, "open"),
                    )),
            )
            .into_any_element()
    }
}

pub(crate) fn render_highlighted_text(
    text: &str,
    highlight_indices: &[usize],
    normal_color: gpui::Hsla,
    highlight_color: gpui::Hsla,
    font_size: f32,
) -> AnyElement {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return div().into_any_element();
    }

    let mut sorted_indices = highlight_indices.to_vec();
    sorted_indices.sort_unstable();
    sorted_indices.dedup();

    let mut parts: Vec<(String, bool)> = Vec::new();
    let mut current = String::new();
    let mut highlight_cursor = 0usize;
    let mut current_highlight = sorted_indices.first().copied() == Some(0);
    for (index, ch) in chars.iter().enumerate() {
        while highlight_cursor < sorted_indices.len() && sorted_indices[highlight_cursor] < index {
            highlight_cursor += 1;
        }
        let is_highlight = sorted_indices.get(highlight_cursor).copied() == Some(index);
        if index > 0 && is_highlight != current_highlight {
            parts.push((current, current_highlight));
            current = String::new();
            current_highlight = is_highlight;
        }
        current.push(*ch);
    }
    if !current.is_empty() {
        parts.push((current, current_highlight));
    }

    let mut row = div().flex().items_center().gap(px(0.0));
    for (segment, is_highlight) in parts {
        row = row.child(
            div()
                .text_size(px(font_size))
                .text_color(if is_highlight {
                    highlight_color
                } else {
                    normal_color
                })
                .child(segment),
        );
    }
    row.into_any_element()
}
