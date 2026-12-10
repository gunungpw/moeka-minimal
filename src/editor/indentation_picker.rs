//! Status-bar indentation picker.
//!
//! Shared overlay plumbing lives here; the language mode was removed with
//! code-file editing support.

use gpui::{AnyElement, Bounds, Context, Pixels, Point, Window, point, prelude::*, px, size};

use super::status_bar::IndentKind;
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum IndentationPickerKind {
    Indentation(IndentSettings),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IndentationPickerItem {
    pub(crate) name: String,
    pub(crate) detail: String,
    pub(crate) kind: IndentationPickerKind,
}

fn all_indentation_picker_items(language: UiLanguage) -> Vec<IndentationPickerItem> {
    [
        IndentSettings::spaces(2),
        IndentSettings::spaces(4),
        IndentSettings::tabs(2),
        IndentSettings::tabs(4),
    ]
    .into_iter()
    .map(|settings| {
        let (name, detail) = crate::i18n::indentation_picker_item(
            language,
            matches!(settings.kind, IndentKind::Tabs),
            settings.size,
        );
        IndentationPickerItem {
            name,
            detail,
            kind: IndentationPickerKind::Indentation(settings),
        }
    })
    .collect()
}

fn picker_placeholder(language: UiLanguage) -> &'static str {
    crate::i18n::indentation_picker_placeholder(language)
}

fn indentation_item_matches(item: &IndentationPickerItem, query: &str) -> bool {
    let query = query.trim().to_ascii_lowercase();
    query.is_empty()
        || item.name.to_ascii_lowercase().contains(&query)
        || item.detail.to_ascii_lowercase().contains(&query)
}

impl EditorView {
    pub(crate) fn open_indentation_picker(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.active_tab_supports_text_buffer() {
            return;
        }

        self.indentation_picker_visible = true;
        self.indentation_picker_anchor = self.status_bar_indent_button_bounds.get().or_else(|| {
            Some(Bounds::new(
                point(
                    position.x,
                    px(self.last_window_height - self.status_bar_height()),
                ),
                size(px(0.0), px(self.status_bar_height())),
            ))
        });
        self.indentation_picker_query.clear();
        self.indentation_picker_selected_index = 0;
        self.update_indentation_picker_results(cx);

        if self.indentation_picker_editor.is_none() {
            let styles = self.search_menu_text_input_styles();
            let ui_language = self.ui_language;
            let editor = cx.new(move |cx| {
                crate::text_input::TextInput::new(styles, picker_placeholder(ui_language), cx)
            });
            cx.subscribe(
                &editor,
                |this, _editor, event: &crate::text_input::TextInputEvent, cx| match event {
                    crate::text_input::TextInputEvent::Changed => {
                        this.indentation_picker_query = this
                            .indentation_picker_editor
                            .as_ref()
                            .map(|editor| editor.read(cx).text().to_string())
                            .unwrap_or_default();
                        this.update_indentation_picker_results(cx);
                    }
                    crate::text_input::TextInputEvent::Submit
                    | crate::text_input::TextInputEvent::SubmitBackward => {
                        this.confirm_indentation_picker(cx);
                    }
                    crate::text_input::TextInputEvent::Escape => {}
                    crate::text_input::TextInputEvent::MoveUp => {
                        this.move_indentation_picker_selection(-1, cx);
                    }
                    crate::text_input::TextInputEvent::MoveDown => {
                        this.move_indentation_picker_selection(1, cx);
                    }
                },
            )
            .detach();
            self.indentation_picker_editor = Some(editor);
        }

        if let Some(editor) = &self.indentation_picker_editor {
            editor.update(cx, |input, cx| {
                input.styles = self.search_menu_text_input_styles();
                input.placeholder = SharedString::from(picker_placeholder(self.ui_language));
                input.set_text(&self.indentation_picker_query, cx);
                input.select_all(cx);
            });
            editor.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn close_indentation_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.indentation_picker_visible = false;
        self.indentation_picker_anchor = None;
        window.focus(&self.focus_handle(cx), cx);
        cx.notify();
    }

    fn update_indentation_picker_results(&mut self, cx: &mut Context<Self>) {
        self.indentation_picker_items = all_indentation_picker_items(self.ui_language)
            .into_iter()
            .filter(|item| indentation_item_matches(item, &self.indentation_picker_query))
            .collect();
        self.indentation_picker_selected_index = if self.indentation_picker_query.trim().is_empty()
        {
            self.indentation_picker_items
                .iter()
                .position(|item| match &item.kind {
                    IndentationPickerKind::Indentation(settings) => {
                        *settings == self.indent_settings
                    }
                })
                .unwrap_or(0)
        } else {
            0
        };
        self.indentation_picker_scroll_handle
            .scroll_to_item(self.indentation_picker_selected_index);
        cx.notify();
    }

    fn move_indentation_picker_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.indentation_picker_items.is_empty() {
            self.indentation_picker_selected_index = 0;
            cx.notify();
            return;
        }
        let len = self.indentation_picker_items.len() as isize;
        let current = self.indentation_picker_selected_index as isize;
        self.indentation_picker_selected_index = (current + delta).clamp(0, len - 1) as usize;
        self.indentation_picker_scroll_handle
            .scroll_to_item(self.indentation_picker_selected_index);
        cx.notify();
    }

    fn confirm_indentation_picker(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self
            .indentation_picker_items
            .get(self.indentation_picker_selected_index)
            .cloned()
        else {
            self.indentation_picker_visible = false;
            cx.notify();
            return;
        };
        self.apply_indentation_picker_item(item, cx);
    }

    fn apply_indentation_picker_item(
        &mut self,
        item: IndentationPickerItem,
        cx: &mut Context<Self>,
    ) {
        let IndentationPickerKind::Indentation(settings) = item.kind;
        self.indentation_picker_visible = false;
        self.indentation_picker_anchor = None;
        self.set_indent_settings(settings, cx);
    }

    pub(crate) fn render_indentation_picker_overlay(&self, cx: &mut Context<Self>) -> AnyElement {
        let anchor = self.indentation_picker_anchor.unwrap_or_else(|| {
            Bounds::new(
                point(
                    px(self.last_window_width - 8.0),
                    px(self.last_window_height),
                ),
                size(px(0.0), px(0.0)),
            )
        });
        let config = SearchMenuConfig {
            id: "indentation-picker-overlay",
            anchor,
            viewport_width: self.last_window_width,
            viewport_height: self.last_window_height,
            desired_width: self.scaled(240.0),
            match_anchor_width: false,
            row_count: self.indentation_picker_items.len(),
        };

        let rows = self
            .indentation_picker_items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let row = SearchMenuRow::new(item.name.clone())
                    .selected(index == self.indentation_picker_selected_index);
                self.render_search_menu_row(
                    SharedString::from(format!("indentation-picker-{index}")),
                    row,
                    move |this, _, cx| {
                        this.indentation_picker_selected_index = index;
                        this.confirm_indentation_picker(cx);
                    },
                    cx,
                )
            })
            .collect();

        self.render_search_menu_overlay(
            &config,
            self.indentation_picker_editor.clone(),
            Some(&self.indentation_picker_scroll_handle),
            None,
            rows,
            |this, window, cx| this.close_indentation_picker(window, cx),
            cx,
        )
    }
}
