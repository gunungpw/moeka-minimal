//! Single-pane rendering: leaf chrome (tab bar + content) and the editor
//! pane body extracted from `render.rs`.

use crate::ui::self_drawn::ScrollbarControl;

use gpui::{
    AnyElement, CursorStyle, ExternalPaths, MouseButton, MouseDownEvent, MouseMoveEvent,
    ScrollEvent, SharedString, Window, canvas, deferred, div, prelude::*, px,
};

use super::tooltip::toolbar_anchor_bounds;
use super::*;

impl EditorView {
    fn ensure_editor_pane_views(
        &mut self,
        pane_id: PaneId,
        cx: &mut Context<Self>,
    ) -> (
        gpui::Entity<super::caret::EditorContentView>,
        gpui::Entity<super::caret::CaretOverlayView>,
    ) {
        if !self.pane_editor_content_views.contains_key(&pane_id) {
            let geometry = std::rc::Rc::new(std::cell::RefCell::new(
                super::caret::CaretGeometrySnapshot::default(),
            ));
            let editor = cx.entity().clone();
            let content_geometry = geometry.clone();
            let overlay_editor = editor.clone();
            let content = cx.new(move |cx| {
                super::caret::EditorContentView::new(editor, pane_id, content_geometry, cx)
            });
            let config = self.caret_animation_config();
            let overlay = cx.new(move |_| {
                super::caret::CaretOverlayView::new(overlay_editor, geometry, config)
            });
            self.pane_editor_content_views.insert(pane_id, content);
            self.pane_caret_overlay_views.insert(pane_id, overlay);
        }

        let content = self
            .pane_editor_content_views
            .get(&pane_id)
            .expect("editor content view inserted")
            .clone();
        let overlay = self
            .pane_caret_overlay_views
            .get(&pane_id)
            .expect("caret overlay view inserted")
            .clone();
        (content, overlay)
    }

    fn caret_animation_config(&self) -> super::caret::CaretAnimationConfig {
        super::caret::CaretAnimationConfig {
            fade: self.animations_enabled(),
            pause: self.styles.cursor.blink_pause_delay(),
            visible: self.styles.cursor.blink_visible_duration(),
            transparent: self.styles.cursor.blink_transparent_duration(),
            min_opacity: self.styles.cursor.cursor_opacity_min,
            max_opacity: self.styles.cursor.cursor_opacity_max,
        }
    }
}

impl EditorView {
    pub(super) fn render_workspace_content_column(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id("workspace-content-column")
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .id("workspace-content-row")
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .flex_row()
                    .overflow_hidden()
                    .child(self.render_pane_leaf(self.focused_pane_id, window, cx)),
            )
            .into_any_element()
    }

    fn render_pane_leaf(
        &mut self,
        pane_id: PaneId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let toggle_actions = (pane_id == self.top_right_pane_id()
            && !self.should_render_utility_panel())
        .then(|| self.render_tab_bar_toggle_actions(cx));
        self.with_pane(pane_id, |this| {
            this.sync_table_source_view();
            let has_tabs = !this.tab_state.tabs.is_empty();
            let is_settings = has_tabs && this.active_tab_is_settings();
            let editor_entity = cx.entity().clone();
            div()
                .id(SharedString::from(format!("pane-{pane_id}")))
                .relative()
                .size_full()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .overflow_hidden()
                .flex()
                .flex_col()
                .bg(this.styles.editor.editor_bg)
                .child(
                    canvas(
                        move |bounds, _window, cx| {
                            editor_entity.update(cx, |this, _| {
                                this.pane_bounds.insert(pane_id, bounds);
                            });
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
                .when(has_tabs, |el| {
                    el.child(this.render_tab_bar(pane_id, toggle_actions, cx))
                })
                .when(is_settings, |el| {
                    el.child(this.render_settings_panel(window, cx))
                })
                .when(has_tabs && !is_settings, |el| {
                    el.child(this.render_editor_pane(pane_id, window, cx))
                })
                .when(!has_tabs, |el| el.child(div().flex_1()))
                .into_any_element()
        })
    }

    // ── Per-pane editor pane (extracted from render.rs) ─────────────────

    fn render_editor_pane(
        &mut self,
        pane_id: PaneId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let _ = &window;
        let is_focused_pane = pane_id == self.focused_pane_id;
        let renders_document = !self.active_tab_is_image() && !self.active_tab_is_binary();
        let editor_pane_views = renders_document.then(|| {
            let (content, overlay) = self.ensure_editor_pane_views(pane_id, cx);
            let active = is_focused_pane
                && window.is_window_active()
                && self.sidebar.focused_path.is_none()
                && self.focus_handle.is_focused(window)
                && self.active_tab_supports_text_buffer();
            let blink_epoch = self.blink_epoch;
            let config = self.caret_animation_config();
            overlay.update(cx, |overlay, cx| {
                overlay.sync(active, blink_epoch, config, cx)
            });
            (content, overlay)
        });
        let editor_pane_width = self
            .pane_bounds
            .get(&pane_id)
            .map(|bounds| f32::from(bounds.size.width))
            .unwrap_or_else(|| {
                (self.last_window_width - self.sidebar_width() - self.right_panel_width()).max(1.0)
            });
        let toolbar_base_visible = self.editor_toolbar_enabled();
        let show_editor_toolbar = self.should_show_editor_toolbar(toolbar_base_visible);
        let render_editor_toolbar = is_focused_pane
            && toolbar_base_visible
            && (show_editor_toolbar
                || self.toolbar_opacity_task.is_some()
                || self.toolbar_opacity > self.styles.toolbar.toolbar_hidden_opacity + 0.01);

        div()
            .id(SharedString::from(format!("editor-pane-{pane_id}")))
            .debug_selector(move || format!("editor-pane-{pane_id}"))
            .flex_1()
            .w_full()
            .min_h(px(0.0))
            .overflow_hidden()
            .flex()
            .flex_row()
            .child(
                div()
                    .id("editor-pane-content")
                    .debug_selector(move || format!("editor-content-{pane_id}"))
                    .relative()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .cursor(
                        if self.active_tab_is_image()
                            || self.active_tab_is_binary()
                            || self.hovering_checkbox
                            || self.hovering_fold_line.is_some()
                            || self.hovering_image_edit_line.is_some()
                        {
                            CursorStyle::Arrow
                        } else {
                            CursorStyle::IBeam
                        },
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event, window, cx| {
                            this.clear_sidebar_keyboard_focus();
                            this.on_mouse_down(event, window, cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                            this.on_editor_context_menu(event, window, cx);
                        }),
                    )
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
                    .on_hover(cx.listener(move |this, hovering: &bool, _window, cx| {
                        let hovering = *hovering;
                        this.with_pane(pane_id, |this| {
                            if !hovering {
                                let had_hover = this.hovered_editor_position.take().is_some();
                                let had_checkbox_hover = this.hovering_checkbox_bounds.take().is_some();
                                this.hovering_checkbox_line = None;
                                this.hovering_checkbox = false;
                                if this.editor_scrollbar_drag.is_none() {
                                    this.set_editor_scrollbar_hovered(false, cx);
                                }
                                this.clear_code_block_horizontal_scrollbar_hover(cx);
                                let toolbar_changed = if this.toolbar_corner_hovered {
                                    this.toolbar_corner_hovered = false;
                                    this.sync_toolbar_opacity(cx);
                                    true
                                } else {
                                    false
                                };
                                this.clear_gutter_fold_hover(cx);
                                this.clear_line_format_hover(cx);
                                if had_hover || had_checkbox_hover || toolbar_changed {
                                    cx.notify();
                                }
                            }

                        })
                    }))
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, window, cx| {
                        this.with_pane(pane_id, |this| this.on_mouse_move(event, window, cx))
                    }))
                    .on_scroll(cx.listener(
                        move |this, event: &ScrollEvent, window, cx| {
                            this.with_pane(pane_id, |this| this.on_scroll(event, window, cx))
                        },
                    ))
                    .drag_over::<DraggedSidebarItems>(move |style, _, _, _| style)
                    .drag_over::<ExternalPaths>({
                        let file_drop_bg = self.styles.self_drawn.colors.drop_overlay;
                        move |style, _, _, _| style.bg(file_drop_bg)
                    })
                    // NOTE: tab drops on the content area (split/merge) are
                    // handled by a capture-phase window MouseUp handler in
                    // render.rs using `tab_drag_split_target`, which is
                    // resolved in the dragged tab's own on_drag_move handler
                    // (tabs.rs). Element-level drag listeners here are
                    // unreliable: the drag source stops capture propagation on
                    // every move.
                    .on_drop(cx.listener(
                        move |this, dragged: &DraggedSidebarItems, _, cx| {
                            this.clear_sidebar_drag_state(cx);
                            this.clear_sidebar_keyboard_focus();
                            this.insert_sidebar_items_as_wiki_links(&dragged.paths, cx);
                        },
                    ))
                    .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
                        this.clear_sidebar_drag_state(cx);
                        this.import_external_paths_as_attachments(paths.paths(), cx);
                    }))
                    .child(if self.active_tab_is_image() {
                        image_view::ImageViewElement {
                            editor: cx.entity().clone(),
                            pane_id,
                        }
                        .into_any_element()
                    } else if self.active_tab_is_binary() {
                        self.render_binary_placeholder(cx)
                    } else {
                        let view = editor_pane_views
                            .as_ref()
                            .expect("document pane views initialized")
                            .0
                            .clone();
                        // Keep ordinary caret-only frames cached, but prepaint
                        // focused Markdown selection and line-format-trigger frames.
                        if pane_id == self.focused_pane_id
                            && self.active_tab_is_markdown()
                            && (self.cursor.has_selection()
                                || self.hovering_format_line.is_some()
                                || self.line_drag.is_some()
                                || self.line_drop_flash.is_some()
                                || self.line_format_toolbar_line.is_some())
                        {
                            view.into_any_element()
                        } else {
                            view.cached(gpui::StyleRefinement::default().size_full())
                                .into_any_element()
                        }
                    })
                    .when_some(editor_pane_views.map(|(_, overlay)| overlay), |this, overlay| {
                        this.child(overlay)
                    })
                    .when(renders_document, |this| {
                        // The line toolbar clips to the editor viewport because
                        // deferred draws lose ancestor masks.
                        this.child(
                            deferred(selection_toolbar::LineFormatToolbarElement {
                                editor: cx.entity().clone(),
                                pane_id,
                            })
                            .with_priority(1),
                        )
                    })
                    .when_some(
                        self.code_block_horizontal_scrollbar_overlay_geometry(),
                        |this, geometry| {
                            let control = ScrollbarControl::new(self.styles.self_drawn.scrollbar, self.scaled(1.0));
                            let color = control.color(false, geometry.opacity);
                            this.child(
                                div()
                                    .absolute()
                                    .left(px(geometry.track_left))
                                    .top(px(geometry.track_top))
                                    .w(px(geometry.track_width))
                                    .h(px(geometry.track_height))
                                    .child(
                                        control.thumb(geometry.thumb_width, geometry.thumb_height, color)
                                            .left(px(geometry.thumb_left))
                                            .top(px(
                                                geometry.track_height - geometry.thumb_height,
                                            ))

                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(
                                                    |this, event: &MouseDownEvent, _, cx| {
                                                        cx.stop_propagation();
                                                        this.start_code_block_horizontal_scrollbar_drag(
                                                            event.position,
                                                            cx,
                                                        );
                                                    },
                                                ),
                                            ),
                                    ),
                            )
                        },
                    )
                    .when_some(
                        self.editor_scrollbar_thumb_geometry(),
                        |this, (thumb_top, thumb_height)| {
                            let thumb_width = self.scaled(self.editor_scrollbar_width);
                            let hit_width = self.editor_scrollbar_hit_width();
                            let right_margin =
                                self.scaled(self.styles.self_drawn.scrollbar.right_margin_px);
                            let control = ScrollbarControl::new(self.styles.self_drawn.scrollbar, self.scaled(1.0));
                            let thumb_color = control.color(false, self.editor_scrollbar_opacity);
                            this.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .right(px(0.0))
                                    .h_full()
                                    .w(px(hit_width + right_margin))
                                    .child(
                                        control.thumb(thumb_width, thumb_height, thumb_color)
                                            .top(px(thumb_top))
                                            .right(px(right_margin))

                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(
                                                    |this, event: &MouseDownEvent, _, cx| {
                                                        cx.stop_propagation();
                                                        this.start_editor_scrollbar_drag(
                                                            event.position,
                                                            cx,
                                                        );
                                                    },
                                                ),
                                            ),
                                    ),
                            )
                        },
                    )
                    .when(render_editor_toolbar, |this| {
                        this.child({
                            let toolbar_min_top =
                                self.scaled(self.styles.toolbar.toolbar_offset_top_px);
                            let toolbar_min_left =
                                self.scaled(self.styles.toolbar.toolbar_offset_left_px);
                            let primary_btn_size =
                                self.scaled(self.styles.toolbar.toolbar_primary_btn_size_px);
                            let secondary_btn_size =
                                self.scaled(self.styles.toolbar.toolbar_secondary_btn_size_px);
                            let toolbar_gap = self.scaled(self.styles.toolbar.toolbar_gap_px);
                            let secondary_icon_size =
                                self.scaled(self.styles.toolbar.toolbar_secondary_icon_size_px);
                            let toolbar_left = toolbar_min_left.round();
                            let toolbar_top = toolbar_min_top.round();
                            let align_anchor = toolbar_anchor_bounds(
                                toolbar_left + primary_btn_size + toolbar_gap,
                                toolbar_top,
                                secondary_btn_size,
                            );
                            let align_tooltip = if self.editor_uses_code_gutter() {
                                self.t(crate::i18n::TextKey::ToolbarWrapTooltip)
                            } else {
                                self.t(crate::i18n::TextKey::ToolbarAlignTooltip)
                            };
                            let align_shortcut = self
                                .editor_uses_code_gutter()
                                .then_some(crate::editor::shortcut::hint("alt-z"))
                                .or(Some(crate::editor::shortcut::hint("secondary-alt-l")));
                            div()
                                .absolute()
                                .left(px(if self.embedded_editor {
                                    toolbar_left + primary_btn_size + toolbar_gap
                                } else {
                                    toolbar_left
                                }))
                                .top(px(toolbar_top))
                                .flex()
                                .items_center()
                                .gap(px(toolbar_gap))
                                .opacity(self.toolbar_opacity)
                                .when(!self.embedded_editor, |toolbar| {
                                    toolbar.child(self.render_global_sidebar_button(true, cx))
                                })
                                .when(self.active_tab_supports_text_buffer(), |this| {
                                    this.child(self.render_toolbar_button(
                                        "toolbar-align-toggle",
                                        secondary_btn_size,
                                        secondary_btn_size,
                                        secondary_icon_size,
                                        if if self.source_mode { !self.source_word_wrap } else { self.editor_left_aligned } { 1.0 } else { 0.55 },
                                        self.styles.toolbar.toolbar_secondary_hover_opacity,
                                        EDITOR_ALIGN_LEFT_SVG_PATH,
                                        align_anchor,
                                        align_tooltip,
                                        align_shortcut,
                                        cx,
                                        |this: &mut Self, cx| {
                                            this.toggle_editor_alignment(cx);
                                        },
                                    ))
                                })
                        })
                    })
                    .when(render_editor_toolbar, |this| {
                        this.child({
                            let toolbar_gap = self.scaled(self.styles.toolbar.toolbar_gap_px);
                            let toolbar_min_top =
                                self.scaled(self.styles.toolbar.toolbar_offset_top_px);
                            let toolbar_min_right =
                                self.scaled(self.styles.toolbar.toolbar_offset_left_px);
                            let secondary_btn_size =
                                self.scaled(self.styles.toolbar.toolbar_secondary_btn_size_px);
                            let secondary_icon_size =
                                self.scaled(self.styles.toolbar.toolbar_secondary_icon_size_px);
                            let secondary_btn_width = secondary_btn_size;
                            let toolbar_right = toolbar_min_right.round();
                            let toolbar_top = toolbar_min_top.round();
                            let outline_active =
                                self.right_panel.utility_panel == Some(RightUtilityPanel::Outline);
                            let outline_tooltip = crate::i18n::outline_action_label(
                                self.ui_language,
                                outline_active,
                            );
                            let outline_x = editor_pane_width
                                - toolbar_right
                                - secondary_btn_width * 2.0
                                - toolbar_gap;
                            let outline_anchor =
                                toolbar_anchor_bounds(outline_x, toolbar_top, secondary_btn_width);
                            let theme_x = editor_pane_width - toolbar_right - secondary_btn_width;
                            let theme_anchor =
                                toolbar_anchor_bounds(theme_x, toolbar_top, secondary_btn_width);
                            let theme_tooltip = crate::i18n::theme_action_label(
                                self.ui_language,
                                self.theme_kind.is_dark(),
                            );
                            div()
                                .absolute()
                                .right(px(toolbar_right))
                                .top(px(toolbar_top))
                                .flex()
                                .items_center()
                                .gap(px(toolbar_gap))
                                .opacity(self.toolbar_opacity)
                                .when(self.active_tab_uses_markdown_editor(), |this| {
                                    this.child(self.render_toolbar_button(
                                        "toolbar-outline-toggle",
                                        secondary_btn_width,
                                        secondary_btn_size,
                                        secondary_icon_size,
                                        if outline_active { 1.0 } else { 0.55 },
                                        self.styles.toolbar.toolbar_secondary_hover_opacity,
                                        OUTLINE_TOGGLE_SVG_PATH,
                                        outline_anchor,
                                        outline_tooltip,
                                        Some(crate::editor::shortcut::hint(crate::platform::keys::TOGGLE_OUTLINE)),
                                        cx,
                                        |this: &mut Self, cx| {
                                            this.toggle_outline_visibility(cx);
                                        },
                                    ))
                                })
                                .child(self.render_toolbar_button(
                                    "toolbar-theme-toggle",
                                    secondary_btn_width,
                                    secondary_btn_size,
                                    secondary_icon_size,
                                    1.0,
                                    self.styles.toolbar.toolbar_secondary_hover_opacity,
                                    if self.theme_kind.is_dark() {
                                        THEME_DARK_SVG_PATH
                                    } else {
                                        THEME_LIGHT_SVG_PATH
                                    },
                                    theme_anchor,
                                    theme_tooltip,
                                    None,
                                    cx,
                                    |this: &mut Self, cx| {
                                        this.toggle_theme(cx);
                                    },
                                ))
                        })
                    })
                    .when(is_focused_pane, |this| {
                        this.when_some(self.render_outline_rail(cx), |this, rail| this.child(rail))
                    })
                    .when(
                        self.search_visible
                            && self.active_tab_supports_text_search(),
                        |this: gpui::Stateful<gpui::Div>| this.child(self.render_search_bar(cx)),
                    ),
            )
            .into_any_element()
    }
}
