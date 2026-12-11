// Line-diff gutter painting and preview shaping, split out of
// element.rs (Phase 2 file-size reduction; behaviour unchanged).
use super::*;

pub(super) struct LineDiffGutterContext<'a> {
    pub(super) editor_left: f32,
    pub(super) editor_width: f32,
    pub(super) viewport_top: f32,
    pub(super) viewport_bottom: f32,
    pub(super) mouse_position: Point<Pixels>,
    pub(super) markers: &'a HashMap<usize, Vec<line_diff::LineDiffMarker>>,
    pub(super) editor: &'a EditorView,
    pub(super) styles: &'a crate::style::LineDiffStyles,
}

pub(super) fn line_diff_text_color(
    styles: &crate::style::LineDiffStyles,
    kind: line_diff::LineDiffKind,
) -> Hsla {
    match kind {
        line_diff::LineDiffKind::Added => styles.added_text_background_color,
        line_diff::LineDiffKind::Modified => styles.modified_text_background_color,
        line_diff::LineDiffKind::Deleted => styles.deleted_text_background_color,
    }
}

pub(super) fn line_diff_feedback(
    editor: &EditorView,
    hunk_index: usize,
    role: &str,
    target: f32,
    window: &mut Window,
) -> f32 {
    crate::ui::motion::value_transition(
        ElementId::Name(
            format!(
                "line-diff-{role}-{}-{}-{hunk_index}",
                editor.current_pane_id(),
                editor.tab_state.active_tab_id.as_deref().unwrap_or("")
            )
            .into(),
        ),
        target,
        editor
            .styles
            .ui
            .spec
            .motion_duration(editor.styles.line_diff.feedback_duration),
        window,
    )
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod line_diff_feedback_tests {
    use super::*;
    use gpui::{AppContext as _, Render, canvas, div, prelude::*};
    use std::{cell::RefCell, rc::Rc, time::Duration};

    struct FeedbackProbe {
        editor: Entity<EditorView>,
        targets: Rc<RefCell<(f32, f32)>>,
        values: Rc<RefCell<(f32, f32)>>,
    }

    impl Render for FeedbackProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let editor = self.editor.clone();
            let targets = self.targets.clone();
            let values = self.values.clone();
            div().size_full().child(
                canvas(
                    move |_, window, cx| {
                        let editor = editor.read(cx);
                        let (hover, opacity) = *targets.borrow();
                        *values.borrow_mut() = (
                            line_diff_feedback(editor, 0, "restore-hover", hover, window),
                            line_diff_feedback(editor, 1, "opacity", opacity, window),
                        );
                    },
                    |_, _, _, _| {},
                )
                .size_full(),
            )
        }
    }

    struct StripeProbe {
        editor: Entity<EditorView>,
        bars: Rc<RefCell<Vec<(Bounds<Pixels>, usize)>>>,
        mouse: Rc<RefCell<Point<Pixels>>>,
        painted: Rc<RefCell<Vec<(Bounds<Pixels>, Hsla)>>>,
    }

    impl Render for StripeProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let editor = self.editor.clone();
            let bars = self.bars.clone();
            let mouse = self.mouse.clone();
            let painted = self.painted.clone();
            div().size_full().child(
                canvas(
                    move |_, window, cx| {
                        *painted.borrow_mut() = resolve_line_diff_gutter_bars(
                            bars.borrow().clone(),
                            editor.read(cx),
                            *mouse.borrow(),
                            window,
                        );
                    },
                    |_, _, _, _| {},
                )
                .size_full(),
            )
        }
    }

    #[gpui::test]
    fn line_diff_merged_stripes_share_hover_without_merging_modified_rows(
        cx: &mut gpui::TestAppContext,
    ) {
        let editor = cx.update(|cx| {
            cx.new(|cx| {
                let mut editor = EditorView::new_with_mode(cx, true, false, Some(""), false);
                editor.styles.ui.spec.animations_enabled = false;
                editor.line_diff = line_diff::TextLineDiff::between("a\nz", "a\nfirst\nsecond\nz");
                editor
            })
        });
        let bounds = |top, height| Bounds::new(point(px(0.0), px(top)), size(px(3.0), px(height)));
        let bars = Rc::new(RefCell::new(vec![
            (bounds(0.0, 40.0), 0),
            (bounds(40.0, 20.0), 1),
        ]));
        let mouse = Rc::new(RefCell::new(point(px(1.0), px(50.0))));
        let painted = Rc::new(RefCell::new(Vec::new()));
        let (_, cx) = cx.add_window_view(|_, _| StripeProbe {
            editor: editor.clone(),
            bars: bars.clone(),
            mouse: mouse.clone(),
            painted: painted.clone(),
        });
        cx.run_until_parked();
        let hover_color = cx.update(|_, cx| {
            let styles = &editor.read(cx).styles.line_diff;
            crate::theme::with_alpha(
                crate::ui::motion::interpolate_color(
                    styles.added_stripe_color,
                    styles.added_stripe_hover_color,
                    1.0,
                ),
                styles.stripe_hover_opacity,
            )
        });
        assert_eq!(*painted.borrow(), vec![(bounds(0.0, 60.0), hover_color)]);
        cx.update(|window, cx| {
            editor.update(cx, |editor, _| {
                editor.line_diff = line_diff::TextLineDiff::between(
                    "old first\nold second",
                    "new first\nnew second",
                );
            });
            window.refresh();
        });
        cx.run_until_parked();
        assert_eq!(painted.borrow().len(), 2);
        assert_ne!(painted.borrow()[0].1, painted.borrow()[1].1);
        *bars.borrow_mut() = vec![(bounds(0.0, 4.0), 0)];
        *mouse.borrow_mut() = point(px(1.0), px(3.0));
        cx.update(|window, cx| {
            editor.update(cx, |editor, _| {
                editor.line_diff = line_diff::TextLineDiff::between("a\nfirst\nsecond\nz", "a\nz");
            });
            window.refresh();
        });
        cx.run_until_parked();
        assert_eq!(painted.borrow().len(), 1);
        assert_eq!(painted.borrow()[0].0, bounds(0.0, 4.0));
    }

    type RestorePaint = (Bounds<Pixels>, ShapedLine, Hsla, Point<Pixels>, Pixels);

    struct RestoreProbe {
        editor: Entity<EditorView>,
        paints: Rc<RefCell<Vec<RestorePaint>>>,
        _observer: gpui::Subscription,
    }

    impl Render for RestoreProbe {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .on_mouse_move(|_, _, cx| cx.stop_propagation())
                .child(RestoreProbeElement {
                    inner: EditorElement {
                        editor: self.editor.clone(),
                        pane_id: self.editor.read(cx).current_pane_id(),
                        caret_geometry: Default::default(),
                    },
                    paints: self.paints.clone(),
                })
        }
    }

    struct RestoreProbeElement {
        inner: EditorElement,
        paints: Rc<RefCell<Vec<RestorePaint>>>,
    }

    impl Element for RestoreProbeElement {
        type RequestLayoutState = ();
        type PrepaintState = EditorPrepaintState;

        fn id(&self) -> Option<ElementId> {
            self.inner.id()
        }

        fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
            None
        }

        fn request_layout(
            &mut self,
            id: Option<&GlobalElementId>,
            inspector_id: Option<&gpui::InspectorElementId>,
            window: &mut Window,
            cx: &mut App,
        ) -> (LayoutId, ()) {
            self.inner.request_layout(id, inspector_id, window, cx)
        }

        fn prepaint(
            &mut self,
            id: Option<&GlobalElementId>,
            inspector_id: Option<&gpui::InspectorElementId>,
            bounds: Bounds<Pixels>,
            state: &mut (),
            window: &mut Window,
            cx: &mut App,
        ) -> EditorPrepaintState {
            let prepaint = self
                .inner
                .prepaint(id, inspector_id, bounds, state, window, cx);
            if let Some((label, origin, height)) = prepaint.line_diff_restore_labels.first() {
                self.paints.borrow_mut().push((
                    prepaint.line_diff_restore_hitboxes[0].bounds,
                    label.clone(),
                    prepaint
                        .line_diff_restore_label_colors
                        .first()
                        .copied()
                        .unwrap_or_default(),
                    *origin,
                    *height,
                ));
            }
            prepaint
        }

        fn paint(
            &mut self,
            id: Option<&GlobalElementId>,
            inspector_id: Option<&gpui::InspectorElementId>,
            bounds: Bounds<Pixels>,
            state: &mut (),
            prepaint: &mut EditorPrepaintState,
            window: &mut Window,
            cx: &mut App,
        ) {
            self.inner
                .paint(id, inspector_id, bounds, state, prepaint, window, cx);
        }
    }

    #[gpui::test]
    fn line_diff_restore_hover_animates_painted_text_and_only_text_is_clickable(
        cx: &mut gpui::TestAppContext,
    ) {
        let clock = crate::ui::motion::test_clock::Clock::new();
        let editor = cx.update(|cx| {
            cx.new(|cx| {
                let mut editor =
                    EditorView::new_with_mode(cx, true, false, Some("new value\nlast"), false);
                editor.embedded_editor = false;
                editor.app_settings.auto_save = false;
                editor.styles.ui.spec.animations_enabled = false;
                let index = editor.active_tab_index().unwrap();
                editor.tab_state.tabs[index].history.saved_text = Some("old value\nlast".into());
                editor.refresh_line_diff();
                editor.toggle_line_diff_hunk(0, cx);
                editor.styles.ui.spec.animations_enabled = true;
                editor.styles.line_diff.feedback_duration = Duration::from_millis(200);
                editor
            })
        });
        let paints = Rc::new(RefCell::new(Vec::new()));
        let (_, cx) = cx.add_window_view(|_, cx| RestoreProbe {
            editor: editor.clone(),
            paints: paints.clone(),
            _observer: cx.observe(&editor, |_, _, cx| cx.notify()),
        });
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        let (bounds, label, normal, origin, height) = paints.borrow().last().unwrap().clone();
        assert_eq!(bounds.size.width, label.width);
        assert_eq!(bounds.size.height, label.ascent + label.descent);
        assert_eq!(bounds.left(), origin.x);
        cx.update(|_, cx| {
            let editor = editor.read(cx);
            let marker_right = editor
                .line_diff_areas
                .iter()
                .map(|(bounds, _)| bounds.right())
                .max()
                .expect("diff marker");
            assert!(bounds.left() >= marker_right + px(editor.scaled(4.0)));
        });
        assert_eq!(
            bounds.top(),
            origin.y + (height - label.ascent - label.descent) * 0.5
        );
        let hover = cx.update(|_, cx| {
            let styles = &editor.read(cx).styles.line_diff;
            crate::ui::motion::interpolate_color(
                styles.restore_text_color,
                styles.restore_hover_text_color,
                1.0,
            )
        });
        assert!(hover.a > normal.a);
        for outside in [
            point(bounds.right() + px(1.0), bounds.center().y),
            point(bounds.center().x, bounds.top() - px(1.0)),
            point(bounds.center().x, bounds.bottom() + px(1.0)),
        ] {
            cx.simulate_mouse_move(outside, None, Default::default());
            cx.simulate_click(outside, Default::default());
            cx.run_until_parked();
            cx.update(|_, cx| {
                assert_eq!(editor.read(cx).buffer.text(), "new value\nlast");
                assert!(editor.read(cx).line_diff.hunks[0].expanded);
            });
            assert_eq!(paints.borrow().last().unwrap().2, normal);
        }
        let bounds = paints.borrow().last().unwrap().0;
        let frames_before = paints.borrow().len();
        cx.simulate_mouse_move(bounds.center(), None, Default::default());
        cx.run_until_parked();
        assert!(paints.borrow().len() > frames_before);
        clock.advance(Duration::from_millis(80));
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
        let midway = paints.borrow().last().unwrap().2;
        assert!(
            midway.a > normal.a && midway.a < hover.a,
            "normal={normal:?}, midway={midway:?}, hover={hover:?}"
        );
        clock.advance(Duration::from_millis(230));
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
        assert_eq!(paints.borrow().last().unwrap().2, hover);
        cx.simulate_mouse_move(
            point(bounds.right() + px(1.0), bounds.center().y),
            None,
            Default::default(),
        );
        cx.run_until_parked();
        clock.advance(Duration::from_millis(230));
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
        assert_eq!(paints.borrow().last().unwrap().2, normal);
        cx.simulate_click(bounds.center(), Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(editor.read(cx).buffer.text(), "old value\nlast");
            assert!(editor.read(cx).line_diff.hunks.is_empty());
        });
    }

    #[gpui::test]
    fn line_diff_feedback_animates_hover_dimming_and_reversal_and_snaps_reduced_motion(
        cx: &mut gpui::TestAppContext,
    ) {
        let clock = crate::ui::motion::test_clock::Clock::new();
        let editor = cx.update(|cx| {
            cx.new(|cx| {
                let mut editor = EditorView::new_with_mode(cx, true, false, Some("text"), false);
                editor.styles.ui.spec.animations_enabled = true;
                editor.styles.line_diff.feedback_duration = Duration::from_millis(200);
                editor
            })
        });
        let targets = Rc::new(RefCell::new((0.0, 0.5)));
        let values = Rc::new(RefCell::new((0.0, 0.0)));
        let (_, cx) = cx.add_window_view(|_, _| FeedbackProbe {
            editor: editor.clone(),
            targets: targets.clone(),
            values: values.clone(),
        });
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        assert_eq!(*values.borrow(), (0.0, 0.5));
        *targets.borrow_mut() = (1.0, 0.16);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(values.borrow().0 < 0.5);
        assert!(values.borrow().1 > 0.3);
        clock.advance(Duration::from_millis(80));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let midway = *values.borrow();
        assert!(midway.0 > 0.0 && midway.0 < 1.0);
        assert!(midway.1 > 0.16 && midway.1 < 0.5);
        *targets.borrow_mut() = (0.0, 0.9);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!((values.borrow().0 - midway.0).abs() < 0.1);
        assert!((values.borrow().1 - midway.1).abs() < 0.1);
        clock.advance(Duration::from_millis(230));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert_eq!(*values.borrow(), (0.0, 0.9));
        cx.update(|_, cx| {
            editor.update(cx, |editor, _| {
                editor.styles.ui.spec.animations_enabled = false;
            })
        });
        *targets.borrow_mut() = (1.0, 0.5);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert_eq!(*values.borrow(), (1.0, 0.5));
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn add_line_diff_gutter_markers(
    line: usize,
    line_top: f32,
    line_height: f32,
    context: &LineDiffGutterContext<'_>,
    gutter_bars: &mut Vec<(Bounds<Pixels>, usize)>,
    line_backgrounds: &mut Vec<PaintQuad>,
    hit_areas: &mut Vec<(Bounds<Pixels>, usize)>,
) {
    if line_top + line_height < context.viewport_top || line_top > context.viewport_bottom {
        return;
    }

    let Some(markers) = context.markers.get(&line) else {
        return;
    };
    for marker in markers {
        let bar_width = context.editor.scaled(context.styles.gutter_width_px);
        let (mark_top, mark_height) = if marker.kind == line_diff::LineDiffKind::Deleted {
            let marker_height = context.editor.scaled(2.0);
            let anchor_y = if marker.at_end {
                line_top + line_height
            } else {
                line_top
            };
            let stack_offset = (marker.deleted_ordinal as f32
                - (marker.deleted_count.saturating_sub(1) as f32 / 2.0))
                * marker_height;
            (anchor_y - marker_height / 2.0 + stack_offset, marker_height)
        } else {
            (line_top, line_height.max(1.0))
        };
        let mark_bounds = Bounds::new(
            point(px(context.editor_left), px(mark_top)),
            size(px(bar_width), px(mark_height)),
        );
        gutter_bars.push((mark_bounds, marker.hunk_index));
        hit_areas.push((mark_bounds, marker.hunk_index));

        if marker.expanded && marker.kind != line_diff::LineDiffKind::Deleted {
            let background = match marker.kind {
                line_diff::LineDiffKind::Added => context.styles.added_background_color,
                line_diff::LineDiffKind::Modified => context.styles.modified_background_color,
                line_diff::LineDiffKind::Deleted => unreachable!(),
            };
            line_backgrounds.push(fill(
                Bounds::new(
                    point(px(context.editor_left), px(line_top)),
                    size(px(context.editor_width), px(line_height)),
                ),
                background,
            ));
        }
    }
}

fn merge_line_diff_stripe_bounds(mut bounds: Vec<Bounds<Pixels>>) -> Vec<Bounds<Pixels>> {
    bounds.sort_by(|a, b| f32::from(a.origin.y).total_cmp(&f32::from(b.origin.y)));
    let mut merged: Vec<Bounds<Pixels>> = Vec::new();
    for bounds in bounds {
        if let Some(previous) = merged.last_mut()
            && previous.origin.x == bounds.origin.x
            && previous.size.width == bounds.size.width
            && bounds.origin.y <= previous.bottom() + px(0.01)
        {
            previous.size.height = previous.bottom().max(bounds.bottom()) - previous.origin.y;
        } else {
            merged.push(bounds);
        }
    }
    merged
}

pub(super) fn resolve_line_diff_gutter_bars(
    bars: Vec<(Bounds<Pixels>, usize)>,
    editor: &EditorView,
    mouse_position: Point<Pixels>,
    window: &mut Window,
) -> Vec<(Bounds<Pixels>, Hsla)> {
    if bars.is_empty() {
        return Vec::new();
    }
    let groups = editor.line_diff.stripe_groups();
    let mut grouped = std::collections::BTreeMap::<usize, Vec<Bounds<Pixels>>>::new();
    for (bounds, index) in bars {
        grouped.entry(groups[index]).or_default().push(bounds);
    }
    let styles = &editor.styles.line_diff;
    let expanded_hunk_open = editor.line_diff.hunks.iter().any(|hunk| hunk.expanded);
    let mut expanded_groups = std::collections::HashSet::new();
    for (index, hunk) in editor.line_diff.hunks.iter().enumerate() {
        if hunk.expanded {
            expanded_groups.insert(groups[index]);
        }
    }
    let mut resolved = Vec::new();
    for (index, bounds) in grouped {
        let bounds = merge_line_diff_stripe_bounds(bounds);
        let hovered = bounds.iter().any(|bounds| bounds.contains(&mouse_position));
        let (color, hover_color) = match editor.line_diff.hunks[index].kind {
            line_diff::LineDiffKind::Added => {
                (styles.added_stripe_color, styles.added_stripe_hover_color)
            }
            line_diff::LineDiffKind::Modified => (
                styles.modified_stripe_color,
                styles.modified_stripe_hover_color,
            ),
            line_diff::LineDiffKind::Deleted => (
                styles.deleted_stripe_color,
                styles.deleted_stripe_hover_color,
            ),
        };
        let progress = line_diff_feedback(
            editor,
            index,
            "hover",
            if hovered { 1.0 } else { 0.0 },
            window,
        );
        let resting_opacity = if expanded_hunk_open && !expanded_groups.contains(&index) {
            styles.stripe_inactive_opacity
        } else {
            styles.stripe_opacity
        };
        let opacity = line_diff_feedback(
            editor,
            index,
            "opacity",
            if hovered {
                styles.stripe_hover_opacity
            } else {
                resting_opacity
            },
            window,
        );
        let color = crate::theme::with_alpha(
            crate::ui::motion::interpolate_color(color, hover_color, progress),
            opacity,
        );
        resolved.extend(bounds.into_iter().map(|bounds| (bounds, color)));
    }
    resolved
}

#[cfg(test)]
mod line_diff_stripe_tests {
    use super::*;

    #[test]
    fn stripe_bounds_merge_contiguous_wrapped_rows_but_not_hidden_gaps() {
        let bounds = |top, height| Bounds::new(point(px(0.0), px(top)), size(px(3.0), px(height)));
        assert_eq!(
            merge_line_diff_stripe_bounds(vec![bounds(40.0, 20.0), bounds(0.0, 40.0)]),
            vec![bounds(0.0, 60.0)]
        );
        assert_eq!(
            merge_line_diff_stripe_bounds(vec![bounds(0.0, 2.0), bounds(2.0, 2.0)]),
            vec![bounds(0.0, 4.0)]
        );
        assert_eq!(
            merge_line_diff_stripe_bounds(vec![bounds(0.0, 20.0), bounds(40.0, 20.0)]).len(),
            2
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn append_line_diff_removed_rows(
    lines: Vec<line_diff::LineDiffPreviewLine>,
    top: f32,
    row_height: f32,
    left: f32,
    width: f32,
    text_left: f32,
    wrap_width: f32,
    monospace_font: &Font,
    body_font: &Font,
    body_cjk_font: &Font,
    heading_font: &Font,
    heading_cjk_font: &Font,
    italic_font: &Font,
    italic_cjk_font: &Font,
    editor: &EditorView,
    window: &mut Window,
    previews: &mut Vec<LineDiffPreviewPaint>,
    selection_layouts: &mut Vec<LineDiffSelectionLayout>,
    body_space_width: f32,
    collapsed_task_prefix_display_columns: usize,
    checkbox_indent_step_display_columns: usize,
    task_source_indent_step_chars: usize,
    front_matter_content_left: f32,
    code_block_content_left: f32,
    code_block_horizontal_offset: f32,
    non_markdown_horizontal_offset: f32,
    checkbox_text_gap_px: f32,
) {
    let styles = &editor.styles.line_diff;
    let mut row_offset = 0;
    let source_text: Arc<str> = lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
        .into();
    let mut source_start = 0;
    for line in lines {
        let source_range = source_start..source_start + line.text.len();
        source_start = source_range.end + 1;
        let backgrounds = &mut Vec::new();
        let caret_quads = &mut Vec::new();
        let overlays = &mut Vec::new();
        let unordered_list_markers = &mut Vec::new();
        let gutter_quads = &mut Vec::new();
        let gutter_svgs = &mut Vec::new();
        let font_size = editor.font_size_for_block(&line.decoration.block_type);
        let wrapping_width = editor
            .editor_wraps_to_available_width()
            .then_some(wrap_width.max(1.0));
        let Some(shaped) = shape_line_diff_preview(
            &line,
            font_size,
            monospace_font,
            body_font,
            body_cjk_font,
            heading_font,
            heading_cjk_font,
            italic_font,
            italic_cjk_font,
            editor,
            window,
            wrapping_width,
            collapsed_task_prefix_display_columns,
            checkbox_indent_step_display_columns,
            task_source_indent_step_chars,
        ) else {
            continue;
        };
        let LineDiffPreviewShaped {
            wrapped,
            display_text,
            buffer_to_display,
            display_to_buffer,
            prefix_collapsed,
        } = shaped;
        let visual_rows = wrapped.wrap_boundaries.len() + 1;
        let visual_height = row_height * visual_rows as f32;
        let row_top = top + row_offset as f32 * row_height;
        row_offset += visual_rows;
        let progress = editor.line_diff_reveal_progress;
        let revealed_bottom = top
            + editor.line_diff_preview_row_count(
                editor.line_diff.hunks[line.hunk_index]
                    .current_lines
                    .start
                    .min(editor.buffer.line_count().saturating_sub(1)),
                editor.line_diff.hunks[line.hunk_index].current_lines.start
                    >= editor.buffer.line_count(),
            ) as f32
                * row_height
                * progress;
        let clip = Bounds::new(
            point(px(left), px(row_top)),
            size(
                px(width),
                px((revealed_bottom - row_top).clamp(0.0, visual_height)),
            ),
        );
        if line
            .decoration
            .block_contexts
            .contains(&crate::markdown::BlockContext::Blockquote)
        {
            let leading_whitespace =
                line.text.len() - line.text.trim_start_matches([' ', '\t']).len();
            let quote_indent = leading_whitespace as f32 * body_space_width;
            let quote_styles = &editor.styles.quote_block;
            let border_width = editor.scaled(quote_styles.quote_block_border_width_px);
            let padding_right = editor.scaled(quote_styles.quote_block_padding_right_px);
            let (quote_background, quote_border) =
                quote_block_colors(editor, line.decoration.callout_kind);
            let background_left = text_left + quote_indent;
            let background_width = (wrap_width - quote_indent).max(0.0);
            if background_width > 0.0 {
                backgrounds.push(quad(
                    Bounds::new(
                        point(px(background_left), px(row_top)),
                        size(px(background_width), px(visual_height)),
                    ),
                    Corners::all(px(editor.scaled(quote_styles.quote_block_radius_px))),
                    quote_background,
                    px(0.0),
                    gpui::transparent_black(),
                    BorderStyle::default(),
                ));
                backgrounds.push(fill(
                    Bounds::new(
                        point(px(background_left), px(row_top)),
                        size(px(border_width), px(visual_height)),
                    ),
                    quote_border,
                ));
                if padding_right > 0.0 {
                    backgrounds.push(fill(
                        Bounds::new(
                            point(
                                px(background_left + background_width - padding_right),
                                px(row_top),
                            ),
                            size(px(padding_right), px(visual_height)),
                        ),
                        quote_background,
                    ));
                }
            }
        }
        let background = match line.kind {
            line_diff::LineDiffKind::Added => styles.added_background_color,
            line_diff::LineDiffKind::Modified => styles.modified_background_color,
            line_diff::LineDiffKind::Deleted => styles.deleted_background_color,
        };
        backgrounds.push(fill(
            Bounds::new(
                point(px(left), px(row_top)),
                size(px(width), px(visual_height)),
            ),
            background,
        ));
        let decoration = if editor.active_tab_is_non_markdown_text() {
            crate::markdown::LineDecoration::default()
        } else {
            line.decoration.clone()
        };
        let block_type = &decoration.block_type;
        let is_front_matter = decoration.front_matter.is_some();
        let is_code_block = matches!(block_type, BlockType::CodeBlock | BlockType::CodeBlockFence);
        let is_quote_line = decoration
            .block_contexts
            .contains(&crate::markdown::BlockContext::Blockquote);
        let quote_indent_px = if is_quote_line {
            let leading_whitespace =
                line.text.len() - line.text.trim_start_matches([' ', '\t']).len();
            leading_whitespace as f32 * body_space_width
        } else {
            0.0
        };
        let quote_content_indent_px = if is_quote_line
            && matches!(
                block_type,
                BlockType::UnorderedList | BlockType::OrderedList | BlockType::TaskList(_)
            ) {
            editor.scaled(editor.styles.quote_block.quote_block_line_syntax_indent_px)
        } else {
            0.0
        };
        let quote_left_inset = if is_quote_line {
            quote_indent_px
                + editor.scaled(editor.styles.quote_block.quote_block_border_width_px)
                + editor.scaled(editor.styles.quote_block.quote_block_padding_left_px)
                + quote_content_indent_px
        } else {
            0.0
        };
        let mut content_left = if is_front_matter {
            front_matter_content_left
        } else if is_code_block {
            code_block_content_left - code_block_horizontal_offset
        } else {
            text_left - non_markdown_horizontal_offset + quote_left_inset
        };
        let is_list_type = matches!(
            block_type,
            BlockType::UnorderedList | BlockType::OrderedList | BlockType::TaskList(_)
        );
        let prefix_bytes = if is_front_matter {
            decoration
                .front_matter
                .as_ref()
                .and_then(|info| buffer_to_display.get(info.value_range.start))
                .copied()
                .unwrap_or(0)
        } else if is_list_type {
            helpers::compute_display_prefix_bytes(
                &display_text,
                block_type,
                prefix_collapsed,
                collapsed_task_prefix_display_columns,
            )
        } else {
            0
        };
        let indent_px = if prefix_bytes > 0 && prefix_bytes <= display_text.len() {
            wrapped
                .position_for_index(prefix_bytes, px(row_height))
                .map(|position| f32::from(position.x))
                .unwrap_or(0.0)
        } else {
            0.0
        };
        if matches!(block_type, BlockType::TaskList(_)) && prefix_collapsed {
            let checkbox_size = font_size * editor.styles.checkbox.checkbox_size_factor;
            let target_prefix_width = helpers::task_prefix_target_width_px(
                &line.text,
                checkbox_size,
                checkbox_text_gap_px,
                task_source_indent_step_chars,
            )
            .unwrap_or(indent_px);
            content_left += target_prefix_width - indent_px;
        }
        let task_content_x = content_left;
        for change in &line.changes {
            add_line_diff_text_background(
                &change.saved_range,
                &buffer_to_display,
                &display_text,
                &wrapped,
                row_top,
                row_height,
                content_left,
                wrap_width.max(1.0),
                indent_px,
                line_diff_text_color(styles, change.kind),
                backgrounds,
            );
        }
        if let Some(selection) = editor.line_diff_selection
            && selection.hunk_index == line.hunk_index
        {
            add_line_diff_text_background(
                &(selection
                    .range()
                    .start
                    .max(source_range.start)
                    .saturating_sub(source_range.start)
                    ..selection
                        .range()
                        .end
                        .min(source_range.end)
                        .saturating_sub(source_range.start)),
                &buffer_to_display,
                &display_text,
                &wrapped,
                row_top,
                row_height,
                content_left,
                wrap_width.max(1.0),
                indent_px,
                editor
                    .styles
                    .document_selection_color(editor.has_extra_cursors()),
                backgrounds,
            );
            if selection.anchor == selection.head
                && source_range.start <= selection.head
                && selection.head <= source_range.end
            {
                let display_index = display_to_buffer
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, source_offset)| {
                        source_offset.abs_diff(selection.head - source_range.start)
                    })
                    .map(|(index, _)| index)
                    .unwrap_or(0);
                let position =
                    if selection.affinity == Some(WrapBoundaryAffinityKind::Downstream) {
                        downstream_wrap_boundary_position(
                            &wrapped,
                            &display_text,
                            display_index,
                            row_height,
                        )
                    } else {
                        None
                    }
                    .or_else(|| wrapped.position_for_index(display_index, px(row_height)));
                if let Some(position) = position {
                    let visual_row = wrapped.row_for_y(position.y, px(row_height));
                    let caret_height = f32::from(wrapped.row_height(visual_row, px(row_height)));
                    caret_quads.push(fill(
                        Bounds::new(
                            point(
                                px(content_left + f32::from(position.x)),
                                px(row_top + f32::from(position.y)),
                            ),
                            size(
                                px(editor.styles.cursor.cursor_width_px.max(1.0)),
                                px(caret_height),
                            ),
                        ),
                        editor.styles.cursor.cursor_color,
                    ));
                }
            }
        }
        let mut ignored_checkbox_hits = Vec::new();
        push_task_checkbox_paint(
            editor,
            block_type,
            prefix_collapsed,
            &display_text,
            &wrapped,
            font_size,
            row_height,
            task_content_x,
            row_top,
            row_top,
            visual_height,
            collapsed_task_prefix_display_columns,
            None,
            checkbox_text_gap_px,
            None,
            window,
            gutter_quads,
            gutter_svgs,
            &mut ignored_checkbox_hits,
        );
        push_unordered_list_marker_paint(
            editor,
            &line.text,
            block_type,
            prefix_collapsed,
            &wrapped,
            &buffer_to_display,
            font_size,
            row_height,
            task_content_x,
            text_left,
            row_top,
            monospace_font,
            window,
            unordered_list_markers,
        );
        if let Some(callout_kind) = line.decoration.callout_kind
            && let Some(replacement) =
                line.decoration
                    .display_replacements
                    .iter()
                    .find(|replacement| {
                        line.text
                            .get(replacement.source_range.clone())
                            .is_some_and(|source| source.trim_start().starts_with("[!"))
                    })
        {
            let display_start = helpers::buffer_to_display_offset(
                &buffer_to_display,
                replacement.source_range.start,
            );
            let display_end = (display_start
                + callout_icon_placeholder_len(&replacement.display_text))
            .min(display_text.len());
            if let (Some(start), Some(end)) = (
                wrapped.position_for_index(display_start, px(row_height)),
                wrapped.position_for_index(display_end, px(row_height)),
            ) && start.y == end.y
            {
                let display_width = f32::from(end.x - start.x);
                let quote_styles = &editor.styles.quote_block;
                let callout_gap = editor.scaled(quote_styles.quote_block_callout_icon_label_gap_px);
                let available_icon_width = (display_width - callout_gap).max(0.0);
                if available_icon_width > 0.0 {
                    let icon_size = callout_icon_size(
                        available_icon_width,
                        font_size,
                        row_height,
                        quote_styles.quote_block_callout_icon_size_factor,
                        editor.scaled(quote_styles.quote_block_callout_icon_min_px),
                        quote_styles.quote_block_callout_icon_max_line_height_factor,
                    );
                    let visual_row_height = f32::from(
                        wrapped
                            .row_height(wrapped.row_for_y(start.y, px(row_height)), px(row_height)),
                    );
                    gutter_svgs.push((
                        Bounds::new(
                            point(
                                px(text_left + f32::from(start.x)),
                                px(row_top
                                    + f32::from(start.y)
                                    + (visual_row_height - icon_size) / 2.0),
                            ),
                            size(px(icon_size), px(icon_size)),
                        ),
                        callout_icon_path(callout_kind),
                        quote_styles.quote_block_callout_icon_color,
                    ));
                }
            }
        }
        let origin = point(px(content_left), px(row_top));
        selection_layouts.push(LineDiffSelectionLayout {
            hunk_index: line.hunk_index,
            source_text: source_text.clone(),
            source_range: source_range.clone(),
            display_text,
            display_to_buffer: display_to_buffer
                .into_iter()
                .map(|offset| offset + source_range.start)
                .collect(),
            wrapped: wrapped.clone(),
            origin,
            line_height: row_height,
            wrap_width,
            clip,
        });
        overlays.push((wrapped, origin, px(row_height)));
        previews.push(LineDiffPreviewPaint {
            clip,
            opacity: styles.old_row_opacity * progress,
            quads: std::mem::take(backgrounds)
                .into_iter()
                .chain(std::mem::take(gutter_quads))
                .collect(),
            carets: std::mem::take(caret_quads),
            texts: std::mem::take(overlays)
                .into_iter()
                .chain(std::mem::take(unordered_list_markers))
                .collect(),
            svgs: std::mem::take(gutter_svgs),
        });
    }
}

pub(super) struct LineDiffPreviewPaint {
    pub(super) clip: Bounds<Pixels>,
    pub(super) opacity: f32,
    pub(super) quads: Vec<PaintQuad>,
    pub(super) carets: Vec<PaintQuad>,
    pub(super) texts: Vec<(WrappedLine, Point<Pixels>, Pixels)>,
    pub(super) svgs: Vec<(Bounds<Pixels>, &'static str, Hsla)>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn add_line_diff_text_background(
    source_range: &Range<usize>,
    buffer_to_display: &[usize],
    display_text: &str,
    wrapped: &WrappedLine,
    top: f32,
    line_height: f32,
    text_left: f32,
    wrap_width: f32,
    indent_px: f32,
    color: Hsla,
    backgrounds: &mut Vec<PaintQuad>,
) {
    if source_range.is_empty() || display_text.is_empty() {
        return;
    }
    let display_start = helpers::buffer_to_display_offset(buffer_to_display, source_range.start)
        .min(display_text.len());
    let display_end = helpers::buffer_to_display_offset(buffer_to_display, source_range.end)
        .min(display_text.len());
    if display_start >= display_end {
        return;
    }

    let wrap_boundaries = helpers::wrap_boundary_byte_indices(wrapped, display_text);
    let row_ranges = helpers::wrap_segment_byte_ranges(display_text.len(), &wrap_boundaries);
    for (row_index, row_range) in row_ranges.iter().enumerate() {
        let start = display_start.max(row_range.start);
        let end = display_end.min(row_range.end);
        if start >= end {
            continue;
        }
        let start_position = if row_index > 0 && start == row_range.start {
            downstream_wrap_boundary_position(wrapped, display_text, start, line_height)
        } else {
            wrapped.position_for_index(start, px(line_height))
        };
        let Some(start_position) = start_position else {
            continue;
        };
        let start_indent = helpers::indent_for_y(indent_px, start_position.y, line_height);
        let left = text_left + start_indent + f32::from(start_position.x);
        let right = if let Some(end_position) = wrapped.position_for_index(end, px(line_height)) {
            text_left + start_indent + f32::from(end_position.x)
        } else {
            continue;
        };
        let row_top = top + f32::from(start_position.y);
        let height = f32::from(wrapped.row_height(row_index, px(line_height)));
        if right > left && height > 0.0 {
            backgrounds.push(fill(
                Bounds::new(
                    point(px(left), px(row_top)),
                    size(px((right - left).min(wrap_width)), px(height)),
                ),
                color,
            ));
        }
    }
}

pub(super) struct LineDiffPreviewShaped {
    pub(super) wrapped: WrappedLine,
    pub(super) display_text: String,
    pub(super) buffer_to_display: Vec<usize>,
    pub(super) display_to_buffer: Vec<usize>,
    pub(super) prefix_collapsed: bool,
}

#[derive(Clone)]
pub(crate) struct LineDiffSelectionLayout {
    pub(crate) hunk_index: usize,
    pub(crate) source_text: Arc<str>,
    pub(crate) source_range: Range<usize>,
    pub(crate) display_text: String,
    pub(crate) display_to_buffer: Vec<usize>,
    pub(crate) wrapped: WrappedLine,
    pub(crate) origin: Point<Pixels>,
    pub(crate) line_height: f32,
    pub(crate) wrap_width: f32,
    pub(super) clip: Bounds<Pixels>,
}

impl LineDiffSelectionLayout {
    #[cfg(all(test, feature = "gpui-test-support"))]
    pub(crate) fn clip_top(&self) -> Pixels {
        self.clip.top()
    }
    #[cfg(all(test, feature = "gpui-test-support"))]
    pub(crate) fn clip_bottom(&self) -> Pixels {
        self.clip.bottom()
    }
    pub(crate) fn display_index(&self, offset: usize) -> usize {
        self.display_to_buffer
            .iter()
            .enumerate()
            .min_by_key(|(_, source)| source.abs_diff(offset))
            .map_or(0, |(index, _)| index)
    }

    pub(crate) fn position_for_selection(
        &self,
        selection: line_diff::LineDiffSelection,
    ) -> Option<Point<Pixels>> {
        if !self.source_range.contains(&selection.head) && selection.head != self.source_range.end {
            return None;
        }
        let index = self.display_index(selection.head);
        if selection.affinity == Some(WrapBoundaryAffinityKind::Downstream)
            && let Some(position) = downstream_wrap_boundary_position(
                &self.wrapped,
                &self.display_text,
                index,
                self.line_height,
            )
        {
            return Some(position);
        }
        self.wrapped.position_for_index(index, px(self.line_height))
    }

    pub(crate) fn selection_at(
        &self,
        position: Point<Pixels>,
    ) -> (usize, Option<WrapBoundaryAffinityKind>) {
        let local = point(
            (position.x - self.origin.x).clamp(px(0.0), px(self.wrap_width)),
            px(EditorView::clamp_wrapped_hit_y(
                &self.wrapped,
                f32::from(position.y - self.origin.y),
                self.line_height,
            )),
        );
        let index = match self
            .wrapped
            .closest_index_for_position(local, px(self.line_height))
        {
            Ok(index) | Err(index) => index.min(self.display_text.len()),
        };
        let row = self.wrapped.row_for_y(local.y, px(self.line_height));
        (
            self.source_offset_for_index(index),
            EditorView::wrap_boundary_affinity_for_row(
                &self.wrapped,
                &self.display_text,
                index,
                row,
            ),
        )
    }

    pub(crate) fn source_offset_for_index(&self, index: usize) -> usize {
        self.display_to_buffer
            .get(index)
            .copied()
            .unwrap_or(self.source_range.end)
            .min(self.source_text.len())
    }
    pub(crate) fn contains_position(&self, position: Point<Pixels>) -> bool {
        self.contains_y(position)
            && self.clip.contains(&position)
            && position.x >= self.origin.x
            && position.x <= self.origin.x + px(self.wrap_width)
    }

    fn contains_y(&self, position: Point<Pixels>) -> bool {
        position.y >= self.origin.y
            && position.y < self.origin.y + self.wrapped.size(px(self.line_height)).height
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn shape_line_diff_preview(
    line: &line_diff::LineDiffPreviewLine,
    font_size: f32,
    monospace_font: &Font,
    body_font: &Font,
    body_cjk_font: &Font,
    heading_font: &Font,
    heading_cjk_font: &Font,
    italic_font: &Font,
    italic_cjk_font: &Font,
    editor: &EditorView,
    window: &mut Window,
    wrap_width: Option<f32>,
    collapsed_task_prefix_display_columns: usize,
    checkbox_indent_step_display_columns: usize,
    task_source_indent_step_chars: usize,
) -> Option<LineDiffPreviewShaped> {
    let active_ranges: [Range<usize>; 0] = [];
    let decoration = if editor.active_tab_is_non_markdown_text() {
        crate::markdown::LineDecoration::default()
    } else {
        line.decoration.clone()
    };
    let (display, display_to_buffer, buffer_to_display, prefix_collapsed) =
        helpers::build_display_text(
            &line.text,
            &decoration,
            &active_ranges,
            false,
            None,
            collapsed_task_prefix_display_columns,
            checkbox_indent_step_display_columns,
            task_source_indent_step_chars,
            0,
            0,
            1.0,
            1.0,
            1.0,
        );
    let mut display = display;
    editor.apply_list_display_styles(&line.text, &decoration, &mut display, prefix_collapsed);
    let runs = helpers::build_text_runs_for_display_with_language(
        &display,
        &line.text,
        &display_to_buffer,
        &decoration,
        &active_ranges,
        false,
        prefix_collapsed,
        body_font,
        body_cjk_font,
        monospace_font,
        heading_font,
        heading_cjk_font,
        italic_font,
        italic_cjk_font,
        collapsed_task_prefix_display_columns,
        font_size,
        &editor.theme,
        editor.styles.wiki_link.wiki_link_text_color,
        editor.styles.wiki_link.wiki_link_text_weight,
        editor.styles.editor.editor_list_marker_text_color,
        editor.styles.editor.editor_list_marker_font_weight,
        editor.styles.editor.editor_heading_marker_text_color,
        Some(editor.styles.table.front_matter_key_text_color),
        editor.active_tab_is_non_markdown_text(),
        None,
    );
    let mut wrapped = window
        .text_system()
        .shape_wrapped(
            SharedString::from(display.clone()),
            px(font_size),
            &runs,
            wrap_width.map(px),
            None,
        )
        .ok()?
        .into_iter()
        .next()?;
    helpers::apply_letter_spacing(&mut wrapped, editor.styles.editor.editor_letter_spacing_px);
    Some(LineDiffPreviewShaped {
        wrapped,
        display_text: display,
        buffer_to_display,
        display_to_buffer,
        prefix_collapsed,
    })
}
