// Toolbar visibility and editor/code-block scrollbar behaviour, split
// out of mod.rs (Phase 2 file-size reduction; behaviour unchanged).
use super::*;

impl EditorView {
    pub(super) fn desired_toolbar_opacity(&self) -> f32 {
        if self.should_show_editor_toolbar(self.toolbar_base_visible()) {
            1.0
        } else {
            self.styles.toolbar.toolbar_hidden_opacity
        }
    }

    pub(crate) fn sync_toolbar_opacity(&mut self, cx: &mut Context<Self>) {
        let target = self.desired_toolbar_opacity();
        if !self.animations_enabled() {
            if self.toolbar_opacity != target {
                cx.notify();
            }
            self.toolbar_opacity_epoch = self.toolbar_opacity_epoch.wrapping_add(1);
            self.toolbar_opacity_task = None;
            self.toolbar_opacity = target;
            self.toolbar_opacity_target = target;
            return;
        }
        if (self.toolbar_opacity_target - target).abs() <= 0.001 {
            return;
        }

        self.toolbar_opacity_target = target;
        self.toolbar_opacity_epoch += 1;
        let epoch = self.toolbar_opacity_epoch;
        let duration_ms = self.styles.toolbar.toolbar_opacity_animation_ms.max(1);
        let step = (16.0 / duration_ms as f32).clamp(0.08, 1.0);

        self.toolbar_opacity_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let done = this
                    .update(cx, |this, cx| {
                        if this.toolbar_opacity_epoch != epoch {
                            return true;
                        }

                        let diff = this.toolbar_opacity_target - this.toolbar_opacity;
                        if diff.abs() <= 0.01 {
                            this.toolbar_opacity = this.toolbar_opacity_target;
                            this.toolbar_opacity_task = None;
                            cx.notify();
                            return true;
                        }

                        this.toolbar_opacity += diff * step;
                        cx.notify();
                        false
                    })
                    .unwrap_or(true);

                if done {
                    return;
                }

                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
            }
        }));
    }

    /// Updates toolbar visibility in response to a scroll change. Crossing away
    /// from the top immediately starts the opacity animation; returning to the
    /// top immediately starts the reveal animation.
    pub(crate) fn update_toolbar_visibility_for_scroll(&mut self, cx: &mut Context<Self>) {
        if self.scroll_offset <= 0.5 {
            self.toolbar_hide_task = None;
            if self.toolbar_hidden_by_scroll {
                self.toolbar_hidden_by_scroll = false;
                self.sync_toolbar_opacity(cx);
            }
            return;
        }

        self.toolbar_hide_task = None;
        let visibility_changed = !self.toolbar_hidden_by_scroll || self.toolbar_corner_hovered;
        self.toolbar_hidden_by_scroll = true;
        self.toolbar_corner_hovered = false;
        if visibility_changed {
            self.sync_toolbar_opacity(cx);
            cx.notify();
        }
    }

    pub(super) fn editor_scrollbar_can_show(&self) -> bool {
        !self.active_tab_is_image()
            && !self.active_tab_is_binary()
            && self.editor_scrollbar_max_scroll() > 1.0
    }

    pub(super) fn editor_scrollbar_track_top(&self) -> f32 {
        self.scaled(self.styles.self_drawn.scrollbar.top_margin_px)
    }

    pub(super) fn editor_scrollbar_track_bottom_margin(&self) -> f32 {
        self.scaled(self.styles.self_drawn.scrollbar.bottom_margin_px)
    }

    pub(super) fn editor_scrollbar_track_height(&self) -> f32 {
        (self.last_viewport_height.max(1.0)
            - self.editor_scrollbar_track_top()
            - self.editor_scrollbar_track_bottom_margin())
        .max(1.0)
    }

    pub(super) fn editor_scrollbar_hit_width(&self) -> f32 {
        crate::ui::self_drawn::ScrollbarControl::new(
            self.styles.self_drawn.scrollbar,
            self.scaled(1.0),
        )
        .hit_width()
    }

    pub(super) fn desired_editor_scrollbar_width(&self) -> f32 {
        crate::ui::self_drawn::ScrollbarControl::new(self.styles.self_drawn.scrollbar, 1.0)
            .width(self.editor_scrollbar_hovered || self.editor_scrollbar_drag.is_some())
    }

    pub(crate) fn editor_scrollbar_region_contains(&self, position: Point<Pixels>) -> bool {
        if !self.editor_scrollbar_can_show() {
            return false;
        }

        let left = f32::from(self.content_origin.x);
        let top = f32::from(self.content_origin.y);
        let right = left + self.last_viewport_width.max(1.0);
        let bottom =
            top + self.last_viewport_height.max(1.0) - self.editor_scrollbar_track_bottom_margin();
        let x = f32::from(position.x);
        let y = f32::from(position.y);
        let hit_width = self.editor_scrollbar_hit_width();
        let right_margin = self.scaled(self.styles.self_drawn.scrollbar.right_margin_px);
        let track_top = top + self.editor_scrollbar_track_top();
        x >= right - right_margin - hit_width && x <= right && y >= track_top && y <= bottom
    }

    pub(crate) fn editor_scrollbar_thumb_geometry(&self) -> Option<(f32, f32)> {
        if !self.editor_scrollbar_can_show() {
            return None;
        }

        let track_top = self.editor_scrollbar_track_top();
        let viewport_height = self.editor_scrollbar_track_height();
        let total_content_height = if self.embedded_editor {
            self.total_content_height()
                .max(self.embedded_content_height.get())
        } else {
            self.total_content_height()
        }
        .max(1.0);
        let max_scroll = self.editor_scrollbar_max_scroll();
        if max_scroll <= 0.0 {
            return None;
        }
        let (offset, thumb_height, _) = crate::ui::self_drawn::ScrollbarControl::new(
            self.styles.self_drawn.scrollbar,
            self.scaled(1.0),
        )
        .thumb_geometry(
            viewport_height,
            viewport_height,
            total_content_height,
            self.scroll_offset,
            max_scroll,
            false,
        );
        let thumb_top = track_top + offset;
        Some((thumb_top, thumb_height))
    }

    pub(super) fn editor_scrollbar_max_scroll(&self) -> f32 {
        // Single source of truth shared with `clamp_scroll`, so the thumb
        // range always matches the actual scrollable range.
        self.max_scroll_offset()
    }

    pub(super) fn desired_editor_scrollbar_opacity(&self) -> f32 {
        if !self.editor_scrollbar_can_show() {
            0.0
        } else if self.editor_scrollbar_hovered || self.editor_scrollbar_drag.is_some() {
            self.styles.self_drawn.scrollbar.hover_opacity
        } else if self.editor_scrollbar_revealed {
            self.styles.self_drawn.scrollbar.opacity
        } else {
            self.styles.self_drawn.scrollbar.idle_opacity
        }
    }

    pub(super) fn sync_editor_scrollbar_opacity(&mut self, cx: &mut Context<Self>) {
        let target = self.desired_editor_scrollbar_opacity();
        if !self.animations_enabled() {
            if self.editor_scrollbar_opacity != target {
                cx.notify();
            }
            self.editor_scrollbar_opacity_epoch =
                self.editor_scrollbar_opacity_epoch.wrapping_add(1);
            self.editor_scrollbar_opacity_task = None;
            self.editor_scrollbar_opacity = target;
            self.editor_scrollbar_opacity_target = target;
            return;
        }

        if (self.editor_scrollbar_opacity_target - target).abs() > 0.001 {
            self.editor_scrollbar_opacity_target = target;
        } else if self.editor_scrollbar_opacity_task.is_some()
            || (self.editor_scrollbar_opacity - target).abs() <= 0.01
        {
            return;
        }

        self.editor_scrollbar_opacity_epoch += 1;
        let epoch = self.editor_scrollbar_opacity_epoch;
        let duration_ms = self.styles.self_drawn.scrollbar.fade_animation_ms.max(1);
        let frame_ms = self.styles.self_drawn.scrollbar.animation_frame_ms.max(1);
        let step = (frame_ms as f32 / duration_ms as f32).clamp(0.08, 1.0);

        let pane_id = self.current_pane_id();
        self.editor_scrollbar_opacity_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let done = this
                    .update(cx, |this, cx| {
                        this.with_pane_if_alive(pane_id, |this| {
                            if this.editor_scrollbar_opacity_epoch != epoch {
                                return true;
                            }

                            let diff = this.editor_scrollbar_opacity_target
                                - this.editor_scrollbar_opacity;
                            if diff.abs() <= 0.01 {
                                this.editor_scrollbar_opacity =
                                    this.editor_scrollbar_opacity_target;
                                this.editor_scrollbar_opacity_task = None;
                                cx.notify();
                                return true;
                            }

                            this.editor_scrollbar_opacity += diff * step;
                            cx.notify();
                            false
                        })
                        .unwrap_or(true)
                    })
                    .unwrap_or(true);

                if done {
                    return;
                }

                cx.background_executor()
                    .timer(Duration::from_millis(frame_ms))
                    .await;
            }
        }));
    }

    pub(super) fn sync_editor_scrollbar_width(&mut self, cx: &mut Context<Self>) {
        let target = self.desired_editor_scrollbar_width();
        if !self.animations_enabled() {
            if self.editor_scrollbar_width != target {
                cx.notify();
            }
            self.editor_scrollbar_width_epoch = self.editor_scrollbar_width_epoch.wrapping_add(1);
            self.editor_scrollbar_width_task = None;
            self.editor_scrollbar_width = target;
            self.editor_scrollbar_width_target = target;
            return;
        }

        if (self.editor_scrollbar_width_target - target).abs() > 0.001 {
            self.editor_scrollbar_width_target = target;
        } else if self.editor_scrollbar_width_task.is_some()
            || (self.editor_scrollbar_width - target).abs() <= 0.01
        {
            return;
        }

        self.editor_scrollbar_width_epoch += 1;
        let epoch = self.editor_scrollbar_width_epoch;
        let duration_ms = self.styles.self_drawn.scrollbar.width_animation_ms.max(1);
        let frame_ms = self.styles.self_drawn.scrollbar.animation_frame_ms.max(1);
        let step = (frame_ms as f32 / duration_ms as f32).clamp(0.08, 1.0);

        let pane_id = self.current_pane_id();
        self.editor_scrollbar_width_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let done = this
                    .update(cx, |this, cx| {
                        this.with_pane_if_alive(pane_id, |this| {
                            if this.editor_scrollbar_width_epoch != epoch {
                                return true;
                            }

                            let diff =
                                this.editor_scrollbar_width_target - this.editor_scrollbar_width;
                            if diff.abs() <= 0.01 {
                                this.editor_scrollbar_width = this.editor_scrollbar_width_target;
                                this.editor_scrollbar_width_task = None;
                                cx.notify();
                                return true;
                            }

                            this.editor_scrollbar_width += diff * step;
                            cx.notify();
                            false
                        })
                        .unwrap_or(true)
                    })
                    .unwrap_or(true);

                if done {
                    return;
                }

                cx.background_executor()
                    .timer(Duration::from_millis(frame_ms))
                    .await;
            }
        }));
    }

    pub(super) fn cancel_editor_scrollbar_idle_fade(&mut self) {
        self.editor_scrollbar_idle_epoch += 1;
        self.editor_scrollbar_idle_task = None;
    }

    pub(super) fn schedule_editor_scrollbar_idle_fade(&mut self, cx: &mut Context<Self>) {
        if !self.editor_scrollbar_can_show() {
            self.editor_scrollbar_revealed = false;
            self.cancel_editor_scrollbar_idle_fade();
            self.sync_editor_scrollbar_opacity(cx);
            return;
        }

        self.editor_scrollbar_idle_epoch += 1;
        let epoch = self.editor_scrollbar_idle_epoch;
        let delay_ms = self.styles.self_drawn.scrollbar.idle_delay_ms;
        let pane_id = self.current_pane_id();
        self.editor_scrollbar_idle_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(delay_ms))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.with_pane_if_alive(pane_id, |this| {
                    if this.editor_scrollbar_idle_epoch != epoch {
                        return;
                    }

                    this.editor_scrollbar_idle_task = None;
                    if !scrollbar::editor_scrollbar_idle_fade_allowed(
                        this.editor_scrollbar_hovered,
                        this.editor_scrollbar_drag.is_some(),
                    ) {
                        return;
                    }

                    this.editor_scrollbar_revealed = false;
                    this.sync_editor_scrollbar_opacity(cx);
                });
            });
        }));
    }

    pub(crate) fn reveal_editor_scrollbar(&mut self, cx: &mut Context<Self>) {
        if !self.editor_scrollbar_can_show() {
            return;
        }

        self.editor_scrollbar_revealed = true;
        self.cancel_editor_scrollbar_idle_fade();
        let target = self.desired_editor_scrollbar_opacity();
        self.editor_scrollbar_opacity_epoch = self.editor_scrollbar_opacity_epoch.wrapping_add(1);
        self.editor_scrollbar_opacity_task = None;
        self.editor_scrollbar_opacity = target;
        self.editor_scrollbar_opacity_target = target;
        if !self.editor_scrollbar_hovered && self.editor_scrollbar_drag.is_none() {
            self.schedule_editor_scrollbar_idle_fade(cx);
        }
        cx.notify();
    }

    pub(crate) fn set_editor_scrollbar_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.editor_scrollbar_hovered == hovered {
            return;
        }

        self.editor_scrollbar_hovered = hovered;
        if hovered {
            self.cancel_editor_scrollbar_idle_fade();
        } else if self.editor_scrollbar_revealed && self.editor_scrollbar_drag.is_none() {
            self.schedule_editor_scrollbar_idle_fade(cx);
        }
        self.sync_editor_scrollbar_opacity(cx);
        self.sync_editor_scrollbar_width(cx);
    }

    pub(crate) fn start_editor_scrollbar_drag(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some((thumb_top, _)) = self.editor_scrollbar_thumb_geometry() else {
            return;
        };
        let track_top = self.editor_scrollbar_track_top();
        let max_scroll = self.editor_scrollbar_max_scroll();
        if max_scroll <= 0.0 {
            return;
        }

        self.cancel_pending_scroll_navigation();
        self.editor_scrollbar_revealed = true;
        self.cancel_editor_scrollbar_idle_fade();
        self.editor_scrollbar_drag = Some(EditorScrollbarDragState {
            start_position_y: f32::from(position.y),
            start_thumb_top: (thumb_top - track_top).max(0.0),
            position_y: f32::from(position.y),
        });
        self.editor_scrollbar_hovered = true;
        self.sync_editor_scrollbar_opacity(cx);
        self.sync_editor_scrollbar_width(cx);
        cx.notify();
    }

    pub(crate) fn update_editor_scrollbar_drag(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.editor_scrollbar_drag.is_none() {
            return false;
        }

        self.pending_editor_scrollbar_drag_position = Some(position);
        if self.editor_scrollbar_drag_task.is_none() {
            if let Some(position) = self.pending_editor_scrollbar_drag_position.take() {
                self.apply_editor_scrollbar_drag_position(position, cx);
            }
            let pane_id = self.current_pane_id();
            self.editor_scrollbar_drag_task = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(16))
                        .await;
                    let keep_running = this
                        .update(cx, |this, cx| {
                            this.with_pane_if_alive(pane_id, |this| {
                                if this.editor_scrollbar_drag.is_none() {
                                    this.pending_editor_scrollbar_drag_position = None;
                                    this.editor_scrollbar_drag_task = None;
                                    return false;
                                }
                                if let Some(position) =
                                    this.pending_editor_scrollbar_drag_position.take()
                                {
                                    this.apply_editor_scrollbar_drag_position(position, cx);
                                }
                                true
                            })
                            .unwrap_or(false)
                        })
                        .unwrap_or(false);
                    if !keep_running {
                        return;
                    }
                }
            }));
        }
        true
    }

    pub(super) fn apply_editor_scrollbar_drag_position(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.editor_scrollbar_drag.as_mut() else {
            return;
        };
        drag.position_y = f32::from(position.y);
        self.hide_line_format_toolbar_for_scroll(cx);
        self.refresh_editor_scrollbar_drag_after_layout();
        self.update_toolbar_visibility_for_scroll(cx);
        cx.notify();
    }

    pub(crate) fn stop_editor_scrollbar_drag(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.editor_scrollbar_drag.is_some() {
            self.apply_editor_scrollbar_drag_position(position, cx);
        }
        self.pending_editor_scrollbar_drag_position = None;
        self.editor_scrollbar_drag_task = None;
        if self.editor_scrollbar_drag.take().is_none() {
            return false;
        }

        self.editor_scrollbar_hovered = self.editor_scrollbar_region_contains(position);
        if self.editor_scrollbar_hovered {
            self.cancel_editor_scrollbar_idle_fade();
        } else if self.editor_scrollbar_revealed {
            self.schedule_editor_scrollbar_idle_fade(cx);
        }
        self.sync_editor_scrollbar_opacity(cx);
        self.sync_editor_scrollbar_width(cx);
        cx.notify();
        true
    }

    pub(super) fn code_block_horizontal_scrollbar_active_line(&self) -> Option<usize> {
        self.code_block_horizontal_scrollbar_drag
            .map(|drag| drag.start_line)
            .or_else(|| {
                (self.editor_uses_horizontal_text_scroll()
                    && self.hovered_editor_position.is_some()
                    && self
                        .code_block_horizontal_scrollbars
                        .iter()
                        .any(|geometry| {
                            geometry.start_line == NON_MARKDOWN_HORIZONTAL_SCROLL_TARGET
                        }))
                .then_some(NON_MARKDOWN_HORIZONTAL_SCROLL_TARGET)
            })
            .or_else(|| {
                self.hovering_code_block_start.filter(|start_line| {
                    self.code_block_horizontal_scrollbars
                        .iter()
                        .any(|geometry| geometry.start_line == *start_line)
                })
            })
    }

    pub(super) fn desired_code_block_horizontal_scrollbar_opacity(&self) -> f32 {
        code_block_horizontal_scrollbar_target_opacity(
            self.code_block_horizontal_scrollbar_active_line(),
            self.code_block_horizontal_scrollbar_hovered,
            self.code_block_horizontal_scrollbar_drag.is_some(),
            self.styles.self_drawn.scrollbar.opacity,
            self.styles.self_drawn.scrollbar.hover_opacity,
        )
    }

    pub(super) fn desired_code_block_horizontal_scrollbar_thickness(&self) -> f32 {
        crate::ui::self_drawn::ScrollbarControl::new(self.styles.self_drawn.scrollbar, 1.0).width(
            self.code_block_horizontal_scrollbar_hovered.is_some()
                || self.code_block_horizontal_scrollbar_drag.is_some(),
        )
    }

    pub(crate) fn sync_code_block_horizontal_scrollbar(&mut self, cx: &mut Context<Self>) {
        if let Some(active_line) = self.code_block_horizontal_scrollbar_active_line() {
            self.code_block_horizontal_scrollbar_visible_line = Some(active_line);
        }
        self.sync_code_block_horizontal_scrollbar_opacity(cx);
        self.sync_code_block_horizontal_scrollbar_thickness(cx);
    }

    pub(super) fn sync_code_block_horizontal_scrollbar_opacity(&mut self, cx: &mut Context<Self>) {
        let target = self.desired_code_block_horizontal_scrollbar_opacity();
        if !self.animations_enabled() {
            if self.code_block_horizontal_scrollbar_opacity != target {
                cx.notify();
            }
            self.code_block_horizontal_scrollbar_opacity_epoch = self
                .code_block_horizontal_scrollbar_opacity_epoch
                .wrapping_add(1);
            self.code_block_horizontal_scrollbar_opacity_task = None;
            self.code_block_horizontal_scrollbar_opacity = target;
            self.code_block_horizontal_scrollbar_opacity_target = target;
            if target <= 0.01 {
                self.code_block_horizontal_scrollbar_visible_line = None;
            }
            return;
        }
        if (self.code_block_horizontal_scrollbar_opacity_target - target).abs() > 0.001 {
            self.code_block_horizontal_scrollbar_opacity_target = target;
        } else if self.code_block_horizontal_scrollbar_opacity_task.is_some()
            || (self.code_block_horizontal_scrollbar_opacity - target).abs() <= 0.01
        {
            return;
        }

        self.code_block_horizontal_scrollbar_opacity_epoch = self
            .code_block_horizontal_scrollbar_opacity_epoch
            .wrapping_add(1);
        let epoch = self.code_block_horizontal_scrollbar_opacity_epoch;
        let frame_ms = self.styles.self_drawn.scrollbar.animation_frame_ms.max(1);
        let duration_ms = self.styles.self_drawn.scrollbar.fade_animation_ms.max(1);
        let step = (frame_ms as f32 / duration_ms as f32).clamp(0.08, 1.0);
        let pane_id = self.current_pane_id();
        self.code_block_horizontal_scrollbar_opacity_task =
            Some(cx.spawn(async move |this, cx| {
                loop {
                    let done = this
                        .update(cx, |this, cx| {
                            this.with_pane_if_alive(pane_id, |this| {
                                if this.code_block_horizontal_scrollbar_opacity_epoch != epoch {
                                    return true;
                                }
                                let diff = this.code_block_horizontal_scrollbar_opacity_target
                                    - this.code_block_horizontal_scrollbar_opacity;
                                if diff.abs() <= 0.01 {
                                    this.code_block_horizontal_scrollbar_opacity =
                                        this.code_block_horizontal_scrollbar_opacity_target;
                                    if this.code_block_horizontal_scrollbar_opacity <= 0.01 {
                                        this.code_block_horizontal_scrollbar_visible_line = None;
                                    }
                                    this.code_block_horizontal_scrollbar_opacity_task = None;
                                    cx.notify();
                                    return true;
                                }
                                this.code_block_horizontal_scrollbar_opacity += diff * step;
                                cx.notify();
                                false
                            })
                            .unwrap_or(true)
                        })
                        .unwrap_or(true);
                    if done {
                        return;
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(frame_ms))
                        .await;
                }
            }));
    }

    pub(super) fn sync_code_block_horizontal_scrollbar_thickness(
        &mut self,
        cx: &mut Context<Self>,
    ) {
        let target = self.desired_code_block_horizontal_scrollbar_thickness();
        if !self.animations_enabled() {
            if self.code_block_horizontal_scrollbar_thickness != target {
                cx.notify();
            }
            self.code_block_horizontal_scrollbar_thickness_epoch = self
                .code_block_horizontal_scrollbar_thickness_epoch
                .wrapping_add(1);
            self.code_block_horizontal_scrollbar_thickness_task = None;
            self.code_block_horizontal_scrollbar_thickness = target;
            self.code_block_horizontal_scrollbar_thickness_target = target;
            return;
        }
        if (self.code_block_horizontal_scrollbar_thickness_target - target).abs() > 0.001 {
            self.code_block_horizontal_scrollbar_thickness_target = target;
        } else if self
            .code_block_horizontal_scrollbar_thickness_task
            .is_some()
            || (self.code_block_horizontal_scrollbar_thickness - target).abs() <= 0.01
        {
            return;
        }

        self.code_block_horizontal_scrollbar_thickness_epoch = self
            .code_block_horizontal_scrollbar_thickness_epoch
            .wrapping_add(1);
        let epoch = self.code_block_horizontal_scrollbar_thickness_epoch;
        let frame_ms = self.styles.self_drawn.scrollbar.animation_frame_ms.max(1);
        let duration_ms = self.styles.self_drawn.scrollbar.width_animation_ms.max(1);
        let step = (frame_ms as f32 / duration_ms as f32).clamp(0.08, 1.0);
        let pane_id = self.current_pane_id();
        self.code_block_horizontal_scrollbar_thickness_task =
            Some(cx.spawn(async move |this, cx| {
                loop {
                    let done = this
                        .update(cx, |this, cx| {
                            this.with_pane_if_alive(pane_id, |this| {
                                if this.code_block_horizontal_scrollbar_thickness_epoch != epoch {
                                    return true;
                                }
                                let diff = this.code_block_horizontal_scrollbar_thickness_target
                                    - this.code_block_horizontal_scrollbar_thickness;
                                if diff.abs() <= 0.01 {
                                    this.code_block_horizontal_scrollbar_thickness =
                                        this.code_block_horizontal_scrollbar_thickness_target;
                                    this.code_block_horizontal_scrollbar_thickness_task = None;
                                    cx.notify();
                                    return true;
                                }
                                this.code_block_horizontal_scrollbar_thickness += diff * step;
                                cx.notify();
                                false
                            })
                            .unwrap_or(true)
                        })
                        .unwrap_or(true);
                    if done {
                        return;
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(frame_ms))
                        .await;
                }
            }));
    }

    pub(super) fn code_block_horizontal_scrollbar_at_position(
        &self,
        position: Point<Pixels>,
    ) -> Option<CodeBlockHorizontalScrollbarGeometry> {
        self.code_block_horizontal_scrollbars
            .iter()
            .find(|geometry| geometry.track_bounds.contains(&position))
            .copied()
    }

    pub(crate) fn code_block_horizontal_scrollbar_overlay_geometry(
        &self,
    ) -> Option<CodeBlockHorizontalScrollbarOverlayGeometry> {
        let active_line = self
            .code_block_horizontal_scrollbar_drag
            .map(|drag| drag.start_line)
            .or_else(|| {
                let position = self.hovered_editor_position?;
                if self.editor_uses_horizontal_text_scroll()
                    && self
                        .code_block_horizontal_scrollbars
                        .iter()
                        .any(|geometry| {
                            geometry.start_line == NON_MARKDOWN_HORIZONTAL_SCROLL_TARGET
                        })
                {
                    return Some(NON_MARKDOWN_HORIZONTAL_SCROLL_TARGET);
                }
                self.code_block_hover_areas
                    .iter()
                    .find(|(bounds, _)| bounds.contains(&position))
                    .map(|(_, start_line)| *start_line)
            })
            .or_else(|| {
                (self.code_block_horizontal_scrollbar_opacity > 0.01)
                    .then_some(self.code_block_horizontal_scrollbar_visible_line)
                    .flatten()
            })?;
        let geometry = self
            .code_block_horizontal_scrollbars
            .iter()
            .find(|geometry| geometry.start_line == active_line)?;
        let origin_x = f32::from(self.content_origin.x);
        let origin_y = f32::from(self.content_origin.y);
        let track_left = f32::from(geometry.track_bounds.origin.x) - origin_x;
        let track_top = f32::from(geometry.track_bounds.origin.y) - origin_y;
        let track_height = f32::from(geometry.track_bounds.size.height);
        let thumb_left =
            f32::from(geometry.thumb_bounds.origin.x) - f32::from(geometry.track_bounds.origin.x);
        let thumb_height = self
            .scaled(
                self.code_block_horizontal_scrollbar_thickness
                    .max(self.styles.self_drawn.scrollbar.width_px),
            )
            .min(track_height);
        Some(CodeBlockHorizontalScrollbarOverlayGeometry {
            track_left,
            track_top,
            track_width: f32::from(geometry.track_bounds.size.width),
            track_height,
            thumb_left,
            thumb_width: f32::from(geometry.thumb_bounds.size.width),
            thumb_height,
            opacity: self.code_block_horizontal_scrollbar_opacity.clamp(0.0, 1.0),
        })
    }

    pub(crate) fn set_code_block_horizontal_scrollbar_hovered(
        &mut self,
        hovered: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        if self.code_block_horizontal_scrollbar_hovered == hovered {
            return;
        }
        self.code_block_horizontal_scrollbar_hovered = hovered;
        self.sync_code_block_horizontal_scrollbar(cx);
    }

    pub(crate) fn start_code_block_horizontal_scrollbar_drag(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(geometry) = self
            .code_block_horizontal_scrollbars
            .iter()
            .find(|geometry| geometry.thumb_bounds.contains(&position))
            .copied()
        else {
            return false;
        };
        self.code_block_horizontal_scrollbar_drag = Some(CodeBlockHorizontalScrollbarDragState {
            start_line: geometry.start_line,
            start_position_x: f32::from(position.x),
            start_thumb_left: f32::from(geometry.thumb_bounds.origin.x)
                - f32::from(geometry.track_bounds.origin.x),
            track_travel: geometry.track_travel,
            max_scroll: geometry.max_scroll,
        });
        self.code_block_horizontal_scrollbar_hovered = Some(geometry.start_line);
        self.code_block_horizontal_scrollbar_visible_line = Some(geometry.start_line);
        self.sync_code_block_horizontal_scrollbar(cx);
        cx.notify();
        true
    }

    pub(crate) fn update_code_block_horizontal_scrollbar_drag(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.code_block_horizontal_scrollbar_drag.is_none() {
            return false;
        }
        self.pending_code_block_horizontal_scrollbar_drag_position = Some(position);
        if self.code_block_horizontal_scrollbar_drag_task.is_none() {
            self.apply_code_block_horizontal_scrollbar_drag_position(position, cx);
            self.pending_code_block_horizontal_scrollbar_drag_position = None;
            let pane_id = self.current_pane_id();
            self.code_block_horizontal_scrollbar_drag_task =
                Some(cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(16))
                            .await;
                        let keep_running = this
                            .update(cx, |this, cx| {
                                this.with_pane_if_alive(pane_id, |this| {
                                    if this.code_block_horizontal_scrollbar_drag.is_none() {
                                        this.pending_code_block_horizontal_scrollbar_drag_position =
                                            None;
                                        this.code_block_horizontal_scrollbar_drag_task = None;
                                        return false;
                                    }
                                    if let Some(position) = this
                                        .pending_code_block_horizontal_scrollbar_drag_position
                                        .take()
                                    {
                                        this.apply_code_block_horizontal_scrollbar_drag_position(
                                            position, cx,
                                        );
                                    }
                                    true
                                })
                                .unwrap_or(false)
                            })
                            .unwrap_or(false);
                        if !keep_running {
                            return;
                        }
                    }
                }));
        }
        true
    }

    pub(super) fn apply_code_block_horizontal_scrollbar_drag_position(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.code_block_horizontal_scrollbar_drag else {
            return;
        };
        let delta_x = f32::from(position.x) - drag.start_position_x;
        let thumb_left = (drag.start_thumb_left + delta_x).clamp(0.0, drag.track_travel);
        let offset = if drag.track_travel <= 0.0 {
            0.0
        } else {
            thumb_left / drag.track_travel * drag.max_scroll
        };
        if self.set_code_block_horizontal_offset(drag.start_line, offset) {
            self.hide_line_format_toolbar_for_scroll(cx);
            cx.notify();
        }
    }

    pub(crate) fn stop_code_block_horizontal_scrollbar_drag(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.code_block_horizontal_scrollbar_drag.is_some() {
            self.apply_code_block_horizontal_scrollbar_drag_position(position, cx);
        }
        self.pending_code_block_horizontal_scrollbar_drag_position = None;
        self.code_block_horizontal_scrollbar_drag_task = None;
        if self.code_block_horizontal_scrollbar_drag.take().is_none() {
            return false;
        }
        self.hovering_code_block_start = self
            .code_block_hover_areas
            .iter()
            .find(|(bounds, _)| bounds.contains(&position))
            .map(|(_, start_line)| *start_line);
        self.code_block_horizontal_scrollbar_hovered = self
            .code_block_horizontal_scrollbar_at_position(position)
            .map(|geometry| geometry.start_line);
        self.sync_code_block_horizontal_scrollbar(cx);
        cx.notify();
        true
    }

    pub(crate) fn clear_code_block_horizontal_scrollbar_hover(&mut self, cx: &mut Context<Self>) {
        if self.code_block_horizontal_scrollbar_drag.is_some() {
            return;
        }
        let changed = self.hovering_code_block_start.take().is_some()
            || self
                .code_block_horizontal_scrollbar_hovered
                .take()
                .is_some();
        if changed {
            self.sync_code_block_horizontal_scrollbar(cx);
            cx.notify();
        }
    }
}
