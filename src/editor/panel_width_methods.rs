// Sidebar and utility-panel widths and their resize/animation sync,
// split out of mod.rs (Phase 2 file-size reduction; behaviour unchanged).
use super::*;

impl EditorView {
    pub(crate) fn sidebar_target_width(&self) -> f32 {
        self.active_sidebar_custom_width()
            .unwrap_or_else(|| self.scaled(self.styles.sidebar.sidebar_width_px))
    }

    /// The custom width shared by all left sidebar modes.
    pub(crate) fn active_sidebar_custom_width(&self) -> Option<f32> {
        self.sidebar.custom_width
    }

    pub(crate) fn set_active_sidebar_custom_width(&mut self, width: f32) {
        self.sidebar.custom_width = Some(width);
    }

    pub(crate) fn sidebar_width(&self) -> f32 {
        self.sidebar.display_width.max(0.0)
    }

    pub(crate) fn sidebar_layout_width(&self) -> f32 {
        if self.sidebar.resizing {
            self.sidebar.display_width.max(0.0)
        } else if self.sidebar.width_task.is_some() {
            self.sidebar.layout_width.max(0.0)
        } else {
            self.sidebar.display_width.max(0.0)
        }
    }

    pub(crate) fn should_render_sidebar_panel(&self) -> bool {
        // The file tree is driven by `sidebar_root`, not by the registered
        // `workspaces` list: a root restored from a previous session can still
        // be valid when the list is empty. Requiring a registered workspace
        // here hides the whole sidebar after SSH workspaces are removed.
        self.sidebar.visible
            || self.sidebar.width_task.is_some()
            || self.sidebar_width() > 0.5
            || self.workspace_search_panel_width() > 0.5
    }

    pub(crate) fn utility_panel_target_width(&self) -> f32 {
        match self.right_panel.utility_panel {
            Some(RightUtilityPanel::Outline) => self
                .right_panel
                .panel_custom_width
                .unwrap_or_else(|| self.outline_panel_preferred_width()),
            Some(panel) => self
                .utility_panel_custom_width_for(panel)
                .unwrap_or_else(|| self.scaled(self.styles.utility_panel.utility_panel_width_px)),
            None => self.scaled(self.styles.utility_panel.utility_panel_width_px),
        }
    }

    pub(crate) fn utility_panel_resize_bounds_for(&self, panel: RightUtilityPanel) -> (f32, f32) {
        if panel == RightUtilityPanel::Outline {
            self.outline_panel_resize_bounds()
        } else {
            (
                self.scaled(self.styles.utility_panel.utility_panel_resize_min_width_px),
                self.scaled(self.styles.utility_panel.utility_panel_resize_max_width_px),
            )
        }
    }

    pub(crate) fn utility_panel_custom_width_for(&self, panel: RightUtilityPanel) -> Option<f32> {
        match panel {
            RightUtilityPanel::Info => self.right_panel.info_custom_width,
            RightUtilityPanel::Outline => self.right_panel.panel_custom_width,
        }
    }

    pub(crate) fn set_utility_panel_custom_width_for(
        &mut self,
        panel: RightUtilityPanel,
        width: Option<f32>,
    ) {
        match panel {
            RightUtilityPanel::Info => self.right_panel.info_custom_width = width,
            RightUtilityPanel::Outline => self.right_panel.panel_custom_width = width,
        }
    }

    pub(crate) fn active_resizable_utility_panel(&self) -> Option<RightUtilityPanel> {
        self.right_panel
            .displayed_utility_panel
            .or(self.right_panel.utility_panel)
    }

    pub(crate) fn utility_panel_width(&self) -> f32 {
        self.right_panel.utility_display_width.max(0.0)
    }

    pub(crate) fn utility_panel_layout_width(&self) -> f32 {
        if self.right_panel.utility_resizing {
            self.right_panel.utility_display_width.max(0.0)
        } else if self.right_panel.utility_width_task.is_some() {
            self.right_panel.utility_layout_width.max(0.0)
        } else {
            self.right_panel.utility_display_width.max(0.0)
        }
    }

    pub(crate) fn should_render_utility_panel(&self) -> bool {
        self.right_panel.displayed_utility_panel.is_some()
            && (self.right_panel.utility_width_task.is_some() || self.utility_panel_width() > 0.5)
    }

    pub(crate) fn is_utility_panel_active(&self, panel: RightUtilityPanel) -> bool {
        self.right_panel.utility_panel == Some(panel)
    }

    pub(crate) fn should_render_right_panels(&self) -> bool {
        self.should_render_utility_panel()
    }

    pub(crate) fn set_sidebar_width_immediately(&mut self, width: f32) {
        self.sidebar.width_epoch += 1;
        self.sidebar.display_width = width.max(0.0);
        self.sidebar.layout_width = self.sidebar.display_width;
        self.sidebar.width_target = self.sidebar.display_width;
        self.sidebar.width_task = None;
    }

    pub(crate) fn set_utility_panel_width_immediately(&mut self, width: f32) {
        self.right_panel.utility_width_epoch += 1;
        self.right_panel.utility_display_width = width.max(0.0);
        self.right_panel.utility_layout_width = self.right_panel.utility_display_width;
        self.right_panel.utility_width_target = self.right_panel.utility_display_width;
        self.right_panel.utility_width_task = None;
    }

    pub(crate) fn sync_panel_display_state(&mut self) {
        self.set_workspace_search_width_immediately(self.workspace_search_target_width());
        let sidebar_width = if self.sidebar.visible {
            self.sidebar_target_width()
        } else {
            0.0
        };
        self.sidebar.display_width = sidebar_width;
        self.sidebar.layout_width = sidebar_width;
        self.sidebar.width_target = sidebar_width;
        self.sidebar.width_task = None;

        let file_list_width = if self.file_list.visible {
            self.file_list_target_width()
        } else {
            0.0
        };
        self.file_list.display_width = file_list_width;
        self.file_list.layout_width = file_list_width;
        self.file_list.width_target = file_list_width;
        self.file_list.width_task = None;

        self.right_panel.displayed_utility_panel = self.right_panel.utility_panel;
        let utility_width = if self.right_panel.utility_panel.is_some() {
            self.utility_panel_target_width()
        } else {
            0.0
        };
        self.right_panel.utility_display_width = utility_width;
        self.right_panel.utility_layout_width = utility_width;
        self.right_panel.utility_width_target = utility_width;
        self.right_panel.utility_width_task = None;
    }

    pub(crate) fn sync_sidebar_width_animation(&mut self, cx: &mut Context<Self>) {
        let visible = self.sidebar.visible;
        if !self.animations_enabled() {
            self.sidebar.width_epoch = self.sidebar.width_epoch.wrapping_add(1);
            self.set_sidebar_width_immediately(if visible {
                self.sidebar_target_width()
            } else {
                0.0
            });
            return;
        }
        let target = if visible {
            self.sidebar_target_width()
        } else {
            0.0
        };
        if (self.sidebar.display_width - target).abs() <= 0.01
            && (self.sidebar.width_target - target).abs() <= 0.01
        {
            self.sidebar.display_width = target;
            self.sidebar.width_target = target;
            return;
        }

        let start = self.sidebar.display_width;
        self.sidebar.width_target = target;
        self.sidebar.layout_width = if target > start { target } else { start };
        self.sidebar.width_epoch += 1;
        let epoch = self.sidebar.width_epoch;
        let duration_ms = self.styles.sidebar.sidebar_visibility_animation_ms.max(1);
        self.sidebar.width_task = Some(cx.spawn(async move |this, cx| {
            let started_at = Instant::now();
            loop {
                let t = (started_at.elapsed().as_secs_f32() * 1000.0 / duration_ms as f32)
                    .clamp(0.0, 1.0);
                let ease = ease_in_out_cubic(t);
                let done = this
                    .update(cx, |this, cx| {
                        if this.sidebar.width_epoch != epoch {
                            return true;
                        }

                        this.sidebar.display_width = start + (target - start) * ease;
                        if t >= 1.0 {
                            this.sidebar.display_width = target;
                            this.sidebar.width_task = None;
                            this.notify_panel_presentation(cx);
                            return true;
                        }

                        this.notify_panel_presentation(cx);
                        false
                    })
                    .unwrap_or(true);
                if done {
                    return;
                }

                cx.background_executor()
                    .timer(Duration::from_millis(PANEL_ANIMATION_FRAME_MS))
                    .await;
            }
        }));
    }
}
