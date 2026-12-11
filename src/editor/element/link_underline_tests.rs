use super::*;
use gpui::{Render, canvas, div, prelude::*};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct Snapshot {
    underlines: Vec<Bounds<Pixels>>,
    overlays: Vec<Bounds<Pixels>>,
    fold_icons: Vec<(Bounds<Pixels>, Hsla)>,
    text_runs: Vec<(String, Vec<(u32, Hsla)>)>,
}

fn text_color_at(runs: &[(String, Vec<(u32, Hsla)>)], needle: &str) -> Hsla {
    let (text, decorations) = runs.iter().find(|(text, _)| text.contains(needle)).unwrap();
    let index = text.find(needle).unwrap();
    let mut start = 0;
    decorations
        .iter()
        .find_map(|(len, color)| {
            start += *len as usize;
            (index < start).then_some(*color)
        })
        .unwrap()
}

struct EditorProbe {
    editor: Entity<EditorView>,
    width: f32,
    snapshot: Rc<RefCell<Snapshot>>,
    _observer: gpui::Subscription,
}

impl Render for EditorProbe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(self.width))
            .h(px(600.0))
            .track_focus(&self.editor.read(cx).focus_handle)
            .on_modifiers_changed({
                let editor = self.editor.clone();
                move |event: &gpui::ModifiersChangedEvent, _, cx| {
                    editor.update(cx, |editor, cx| {
                        editor.sync_link_navigation_modifier(event.modifiers, cx)
                    });
                }
            })
            .child(ProbeElement {
                inner: EditorElement {
                    editor: self.editor.clone(),
                    pane_id: self.editor.read(cx).current_pane_id(),
                    caret_geometry: Default::default(),
                },
                snapshot: self.snapshot.clone(),
            })
    }
}

struct ProbeElement {
    inner: EditorElement,
    snapshot: Rc<RefCell<Snapshot>>,
}

impl Element for ProbeElement {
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
        inspector: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        self.inner.request_layout(id, inspector, window, cx)
    }
    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> EditorPrepaintState {
        let result = self
            .inner
            .prepaint(id, inspector, bounds, state, window, cx);
        *self.snapshot.borrow_mut() = Snapshot {
            underlines: result
                .link_underlines
                .iter()
                .map(|quad| quad.bounds)
                .collect(),
            overlays: result
                .inline_overlays
                .iter()
                .map(|(text, origin, height)| Bounds::new(*origin, size(text.width, *height)))
                .collect(),
            fold_icons: result
                .gutter_fold_icons
                .iter()
                .map(|(bounds, _, color)| (*bounds, *color))
                .collect(),
            text_runs: result
                .lines
                .iter()
                .map(|line| &line.wrapped)
                .chain(result.table_cell_texts.iter().map(|(text, _, _)| text))
                .map(|text| {
                    (
                        text.text.to_string(),
                        text.decoration_runs
                            .iter()
                            .map(|run| (run.len, run.color))
                            .collect(),
                    )
                })
                .collect(),
        };
        result
    }
    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut (),
        prepaint: &mut EditorPrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner
            .paint(id, inspector, bounds, state, prepaint, window, cx);
    }
}

#[gpui::test]
fn expanded_link_underlines_url_but_not_title_and_brightens_only_hovered_link(
    cx: &mut gpui::TestAppContext,
) {
    let source = "[one](https://a \"title\") [two](https://b)\n[next](https://c)";
    let snapshot = Rc::new(RefCell::new(Snapshot::default()));
    let editor = cx.update(|cx| {
        cx.new(|cx| {
            let mut editor = EditorView::new_with_mode(cx, true, false, Some(source), false);
            editor.reading_mode = false;
            editor
                .cursor
                .move_to(source.find("https://a").unwrap(), &editor.buffer);
            editor
        })
    });
    let (_, window_cx) = cx.add_window_view(|_, cx| EditorProbe {
        _observer: cx.observe(&editor, |_, _, cx| cx.notify()),
        editor: editor.clone(),
        width: 600.0,
        snapshot: snapshot.clone(),
    });
    window_cx.update(|window, cx| {
        window.activate_window();
        let focus_handle = editor.read(cx).focus_handle.clone();
        window.focus(&focus_handle, cx);
    });
    window_cx.run_until_parked();
    window_cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let position = point(
                px(editor.last_editor_left + editor.padding_left() + 10.0),
                editor.content_origin.y + px(editor.line_y_offset(0) - editor.scroll_offset + 10.0),
            );
            editor.on_mouse_move(
                &gpui::MouseMoveEvent {
                    position,
                    pressed_button: None,
                    modifiers: Default::default(),
                },
                window,
                cx,
            );
        });
    });
    window_cx.run_until_parked();
    assert!(snapshot.borrow().underlines.is_empty());
    let expected = window_cx.update(|_, cx| {
        let theme = &editor.read(cx).theme;
        crate::ui::motion::interpolate_color(theme.link, theme.text_bright, 0.35)
    });
    assert_eq!(text_color_at(&snapshot.borrow().text_runs, "one"), expected);
    window_cx.simulate_event(gpui::ModifiersChangedEvent {
        modifiers: gpui::Modifiers {
            platform: cfg!(target_os = "macos"),
            control: !cfg!(target_os = "macos"),
            ..Default::default()
        },
        capslock: Default::default(),
    });
    window_cx.run_until_parked();
    let painted = snapshot.borrow();
    let first = painted
        .text_runs
        .iter()
        .find(|(text, _)| text.contains("one"))
        .unwrap();
    assert!(first.0.contains("https://a \"title\""), "{}", first.0);
    assert_eq!(painted.underlines.len(), 3, "{:?}", painted.underlines);
    assert_eq!(text_color_at(&painted.text_runs, "one"), expected);
    assert_eq!(text_color_at(&painted.text_runs, "https://a"), expected);
    assert_ne!(text_color_at(&painted.text_runs, "title"), expected);
    assert_ne!(text_color_at(&painted.text_runs, "two"), expected);
    assert_ne!(text_color_at(&painted.text_runs, "next"), expected);
    let next_link_position = point(
        painted.underlines.last().unwrap().left() + px(2.0),
        painted.underlines.last().unwrap().top() - px(8.0),
    );
    drop(painted);
    window_cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.on_mouse_move(
                &gpui::MouseMoveEvent {
                    position: next_link_position,
                    pressed_button: None,
                    modifiers: gpui::Modifiers {
                        platform: cfg!(target_os = "macos"),
                        control: !cfg!(target_os = "macos"),
                        ..Default::default()
                    },
                },
                window,
                cx,
            );
        });
    });
    window_cx.run_until_parked();
    let painted = snapshot.borrow();
    assert_ne!(text_color_at(&painted.text_runs, "one"), expected);
    assert_eq!(text_color_at(&painted.text_runs, "two"), expected);
    drop(painted);
    window_cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let position = point(
                px(editor.last_editor_left + editor.padding_left() + 10.0),
                editor.content_origin.y + px(editor.line_y_offset(1) - editor.scroll_offset + 10.0),
            );
            editor.on_mouse_move(
                &gpui::MouseMoveEvent {
                    position,
                    pressed_button: None,
                    modifiers: gpui::Modifiers {
                        platform: cfg!(target_os = "macos"),
                        control: !cfg!(target_os = "macos"),
                        ..Default::default()
                    },
                },
                window,
                cx,
            );
        });
    });
    window_cx.run_until_parked();
    let painted = snapshot.borrow();
    assert_eq!(painted.underlines.len(), 1);
    assert_eq!(text_color_at(&painted.text_runs, "next"), expected);
    assert_ne!(text_color_at(&painted.text_runs, "two"), expected);
}

#[gpui::test]
fn expanded_link_url_range_excludes_syntax_and_optional_title(cx: &mut gpui::TestAppContext) {
    for (source, expected) in [
        ("[one](https://a.example \"title\")", "https://a.example"),
        (
            "[one](<https://a.example/path> \"title\")",
            "https://a.example/path",
        ),
        (
            "[one](https://a.example/路径(test))",
            "https://a.example/路径(test)",
        ),
    ] {
        let editor = cx.update(|cx| {
            cx.new(|cx| EditorView::new_with_mode(cx, true, false, Some(source), false))
        });
        let range = cx.update(|cx| {
            let editor = editor.read(cx);
            let decoration = &editor.decorations[0];
            let span = decoration
                .inline_spans
                .iter()
                .find(|span| span.kind == crate::markdown::InlineKind::Link)
                .unwrap();
            expanded_link_url_range(decoration, span, source, &[0..source.len()]).unwrap()
        });
        assert_eq!(&source[range], expected);
    }
}

#[gpui::test]
fn modifier_underlines_only_links_on_hovered_line(cx: &mut gpui::TestAppContext) {
    for source in [
        "[a long link label that wraps onto several rows](https://example.com) and [another](https://example.org) reference[^note]\n\n[^note]: Definition\n",
    ] {
        for expanded in [false, true] {
            let snapshot = Rc::new(RefCell::new(Snapshot::default()));
            let editor = cx.update(|cx| {
                cx.new(|cx| {
                    let mut editor =
                        EditorView::new_with_mode(cx, true, false, Some(source), false);
                    editor.reading_mode = !expanded;
                    editor
                        .cursor
                        .move_to(source.find("[^note]").unwrap() + 3, &editor.buffer);
                    editor.command_held = false;
                    editor.hovered_editor_position = None;
                    editor
                })
            });
            let (_, window_cx) = cx.add_window_view(|_, cx| EditorProbe {
                _observer: cx.observe(&editor, |_, _, cx| cx.notify()),
                editor: editor.clone(),
                width: 240.0,
                snapshot: snapshot.clone(),
            });
            window_cx.update(|window, cx| {
                window.activate_window();
                let focus_handle = editor.read(cx).focus_handle.clone();
                window.focus(&focus_handle, cx);
            });
            window_cx.run_until_parked();
            window_cx.simulate_event(gpui::ModifiersChangedEvent {
                modifiers: gpui::Modifiers {
                    platform: cfg!(target_os = "macos"),
                    control: !cfg!(target_os = "macos"),
                    ..Default::default()
                },
                capslock: Default::default(),
            });
            window_cx.run_until_parked();
            window_cx.update(|_, cx| assert!(editor.read(cx).command_held));
            assert!(snapshot.borrow().underlines.is_empty());
            window_cx.update(|_, cx| {
                editor.update(cx, |editor, cx| {
                    editor.hovered_editor_position = Some(point(
                        px(editor.last_editor_left + editor.padding_left() + 10.0),
                        editor.content_origin.y
                            + px(editor.line_y_offset(0) - editor.scroll_offset + 10.0),
                    ));
                    cx.notify();
                });
            });
            window_cx.run_until_parked();
            let painted = snapshot.borrow();
            assert!(
                painted.underlines.len() >= 2,
                "{source}: {:?}",
                painted.underlines
            );
            assert_eq!(painted.overlays.len(), usize::from(!expanded), "{source}");
            if !expanded {
                let overlay = painted.overlays[0];
                assert!(
                    painted.underlines.iter().any(|underline| {
                        underline.left() == overlay.left()
                            && underline.size.width == overlay.size.width
                            && underline.top() == overlay.bottom() - px(2.0)
                    }),
                    "{source}: {:?}",
                    painted.underlines
                );
            }
            drop(painted);
            window_cx.simulate_event(gpui::ModifiersChangedEvent {
                modifiers: Default::default(),
                capslock: Default::default(),
            });
            window_cx.run_until_parked();
            assert!(snapshot.borrow().underlines.is_empty());
        }
    }
}

struct Probe;

impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            canvas(
                |_, window, _| {
                    let text = "link text that wraps across several visual rows";
                    let font = gpui::font("Arial");
                    let color = crate::theme::ThemeKind::OneDark.build().link;
                    let runs = inline_overlay_runs(text, &font, &font, color);
                    let shaped = window
                        .text_system()
                        .shape_wrapped(
                            text.to_owned().into(),
                            px(16.0),
                            &runs,
                            Some(px(90.0)),
                            None,
                        )
                        .unwrap();
                    let wrapped = &shaped[0];
                    let bounds = helpers::build_highlight_bounds(
                        text,
                        &runs,
                        wrapped,
                        0,
                        text.len(),
                        10.0,
                        20.0,
                        24.0,
                        16.0,
                        12.0,
                        0.0,
                        0.0,
                        window,
                    );
                    assert!(bounds.len() >= 3);
                    let mut quads = Vec::new();
                    for bounds in &bounds {
                        push_link_underline(*bounds, color, &mut quads);
                    }
                    assert_eq!(quads.len(), bounds.len());
                    for (quad, bounds) in quads.iter().zip(&bounds) {
                        assert_eq!(quad.bounds.left(), bounds.left());
                        assert_eq!(quad.bounds.size.width, bounds.size.width);
                        assert_eq!(quad.bounds.top(), bounds.bottom() - px(2.0));
                    }
                    let mut overlays = Vec::new();
                    let display = "x  ";
                    let runs = inline_overlay_runs(display, &font, &font, color);
                    let shaped = window
                        .text_system()
                        .shape_wrapped(display.to_owned().into(), px(16.0), &runs, None, None)
                        .unwrap();
                    let bounds = push_inline_text_overlay(
                        &mut overlays,
                        window,
                        &shaped[0],
                        "12",
                        1..3,
                        &font,
                        &font,
                        color,
                        16.0,
                        0.7,
                        InlineOverlayVerticalAlign::Offset(-24.0 * 0.14),
                        false,
                        10.0,
                        20.0,
                        12.0,
                        24.0,
                    )
                    .unwrap();
                    let (shaped, origin, height) = &overlays[0];
                    assert_eq!(bounds.origin, *origin);
                    assert_eq!(bounds.size, size(shaped.width, *height));
                    assert!(bounds.bottom() < px(20.0 + 24.0));
                    let mut quads = Vec::new();
                    push_link_underline(bounds, color, &mut quads);
                    assert_eq!(quads[0].bounds.size.width, shaped.width);
                    assert_eq!(quads[0].bounds.top(), origin.y + *height - px(2.0));
                },
                |_, _, _, _| {},
            )
            .size_full(),
        )
    }
}

#[gpui::test]
fn width_reflow_preserves_viewport_source_row(cx: &mut gpui::TestAppContext) {
    for mode in ["markdown", "source", "text", "table", "preview"] {
        let rows = (0..80)
            .map(|line| {
                format!(
                    "Row {line}: {} \n\n",
                    "wrapped content and words ".repeat(16)
                )
            })
            .collect::<String>();
        let source = match mode {
            "table" => format!(
                "| Name | Details |\n| --- | --- |\n| Test | {} |\n\n{rows}",
                "cell content ".repeat(60)
            ),
            "preview" => {
                format!("$$\nx + y\n$$\n\n{rows}")
            }
            _ => rows,
        };
        let editor = cx.update(|cx| {
            cx.new(|cx| {
                let mut editor = EditorView::new_with_mode(cx, true, false, Some(&source), false);
                if mode == "source" {
                    editor.source_mode = true;
                } else if mode == "text" {
                    editor.tab_state.active_file_kind_cache = Some(FileKind::Text);
                    editor.editor_left_aligned = true;
                    editor.reparse();
                }
                editor
            })
        });
        let (probe, window_cx) = cx.add_window_view(|_, cx| EditorProbe {
            _observer: cx.observe(&editor, |_, _, cx| cx.notify()),
            editor: editor.clone(),
            width: 480.0,
            snapshot: Rc::new(RefCell::new(Snapshot::default())),
        });
        window_cx.run_until_parked();
        window_cx.update(|_, cx| {
            editor.update(cx, |editor, cx| {
                editor.scroll_offset = editor.line_y_offset(40) + 50.0;
                editor
                    .cursor
                    .move_to(editor.buffer.line_start(42), &editor.buffer);
                editor.pending_scroll_to_cursor = false;
                editor.pending_typing_scroll_guard = None;
                cx.notify();
            })
        });
        window_cx.run_until_parked();
        let (offset, screen_y) = window_cx.update(|_, cx| {
            let editor = editor.read(cx);
            let line = editor.line_at_y(editor.scroll_offset);
            let info = editor.line_display_info[line].as_ref().unwrap();
            let text_y = editor.text_y_offset_for_line(line);
            let row = info
                .wrapped_line
                .row_for_y(px(editor.scroll_offset - text_y), px(info.line_height));
            let top = info.wrapped_line.row_top(row, px(info.line_height));
            let index = info
                .wrapped_line
                .closest_index_for_position(
                    point(px(0.0), top + px(info.line_height * 0.5)),
                    px(info.line_height),
                )
                .unwrap_or_else(|index| index);
            (
                editor.disp_to_buffer_offset(info, line, index),
                text_y + f32::from(top) - editor.scroll_offset,
            )
        });
        for width in [280.0, 400.0, 240.0, 480.0] {
            window_cx.update(|_, cx| {
                probe.update(cx, |probe, cx| {
                    probe.width = width;
                    cx.notify();
                })
            });
            window_cx.run_until_parked();
            window_cx.update(|_, cx| {
                let editor = editor.read(cx);
                let line = editor.buffer.offset_to_line_col(offset).0;
                let (top, _) = editor
                    .visual_row_vertical_bounds_for_offset(offset)
                    .expect("anchored row must be measured");
                let actual = editor.text_y_offset_for_line(line) + top - editor.scroll_offset;
                assert!(
                    (actual - screen_y).abs() <= 1.0,
                    "mode={mode}, width={width}, expected={screen_y}, actual={actual}"
                );
            });
        }
    }
}

#[gpui::test]
fn code_block_fold_icons_reveal_together_and_folded_icon_remains_visible(
    cx: &mut gpui::TestAppContext,
) {
    let source = "```rust\nfn main() {\n    run();\n}\nfn other() {\n    other();\n}\n```\nafter";
    let editor = cx.update(|cx| {
        cx.new(|cx| {
            let mut editor = EditorView::new_with_mode(cx, true, false, Some(source), false);
            editor.cursor = Cursor::new();
            editor
        })
    });
    let snapshot = Rc::new(RefCell::new(Snapshot::default()));
    let (_, window_cx) = cx.add_window_view(|_, cx| EditorProbe {
        _observer: cx.observe(&editor, |_, _, cx| cx.notify()),
        editor: editor.clone(),
        width: 480.0,
        snapshot: snapshot.clone(),
    });
    window_cx.run_until_parked();
    let (hit, other_hit, empty_row, before) = window_cx.update(|_, cx| {
        let editor = editor.read(cx);
        let hit = editor
            .gutter_fold_areas
            .iter()
            .find(|(_, line, is_image)| *line == 1 && !is_image)
            .expect("code block fold control")
            .0;
        let other_hit = editor
            .gutter_fold_areas
            .iter()
            .find(|(_, line, is_image)| *line == 4 && !is_image)
            .expect("second code block fold control")
            .0;
        let empty_row = editor
            .code_block_fold_hover_areas
            .iter()
            .find(|bounds| bounds.top() >= hit.bottom() && bounds.bottom() <= other_hit.top())
            .expect("code block row without a fold control")
            .center();
        assert!(f32::from(hit.left()) >= editor.last_editor_left + editor.padding_left());
        let number_left = editor.last_editor_left
            + editor.padding_left()
            + editor.scaled(
                editor
                    .styles
                    .code_block
                    .code_block_line_number_padding_left_px,
            )
            + editor.scaled(editor.styles.self_drawn.gutter_fold_icon_size_px + 4.0);
        assert!(f32::from(hit.right()) < number_left);
        assert!(
            !snapshot
                .borrow()
                .fold_icons
                .iter()
                .any(|(bounds, _)| hit.contains(&bounds.center()))
        );
        (hit, other_hit, empty_row, editor.line_y_offset(4))
    });
    window_cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.on_mouse_move(
                &gpui::MouseMoveEvent {
                    position: hit.center(),
                    ..Default::default()
                },
                window,
                cx,
            );
        })
    });
    window_cx.run_until_parked();
    window_cx.update(|_, cx| {
        let editor = editor.read(cx);
        assert_eq!(editor.hovering_fold_line, Some(1));
        let icon = snapshot
            .borrow()
            .fold_icons
            .iter()
            .find(|(bounds, color)| hit.contains(&bounds.center()) && color.a > 0.0)
            .map(|(bounds, _)| *bounds)
            .expect("hovered code fold icon");
        assert!(
            snapshot
                .borrow()
                .fold_icons
                .iter()
                .any(|(bounds, color)| other_hit.contains(&bounds.center()) && color.a > 0.0)
        );
        let expected_left = editor.last_editor_left
            + editor.padding_left()
            + editor.scaled(
                editor
                    .styles
                    .code_block
                    .code_block_line_number_padding_left_px,
            )
            - editor.scaled(8.0);
        assert!((f32::from(icon.left()) - expected_left).abs() <= 0.5);
    });
    window_cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.on_mouse_move(
                &gpui::MouseMoveEvent {
                    position: empty_row,
                    ..Default::default()
                },
                window,
                cx,
            );
        })
    });
    window_cx.run_until_parked();
    window_cx.update(|_, cx| {
        let editor = editor.read(cx);
        assert_eq!(editor.hovering_fold_line, None);
        assert!(editor.hovering_gutter_fold_area);
        assert!(
            snapshot
                .borrow()
                .fold_icons
                .iter()
                .any(|(bounds, color)| other_hit.contains(&bounds.center()) && color.a > 0.0)
        );
    });
    window_cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.on_mouse_move(
                &gpui::MouseMoveEvent {
                    position: point(hit.right() + px(20.0), hit.center().y),
                    ..Default::default()
                },
                window,
                cx,
            );
        })
    });
    window_cx.run_until_parked();
    window_cx.update(|_, cx| {
        assert_eq!(editor.read(cx).hovering_fold_line, None);
        assert!(
            !snapshot
                .borrow()
                .fold_icons
                .iter()
                .any(|(bounds, _)| hit.contains(&bounds.center()))
        );
    });
    window_cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.on_mouse_down(
                &gpui::MouseDownEvent {
                    button: gpui::MouseButton::Left,
                    position: hit.center(),
                    ..Default::default()
                },
                window,
                cx,
            );
        })
    });
    window_cx.run_until_parked();
    window_cx.update(|_, cx| {
        let editor = editor.read(cx);
        assert!(editor.folded_sections.contains(&1));
        assert!(editor.line_y_offset(4) < before);
        assert_eq!(editor.buffer.text(), source);
        assert!(!editor.folded_sections.contains(&0));
        assert!(
            snapshot
                .borrow()
                .fold_icons
                .iter()
                .any(|(bounds, color)| hit.contains(&bounds.center()) && color.a > 0.0)
        );
    });
    window_cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.on_mouse_down(
                &gpui::MouseDownEvent {
                    button: gpui::MouseButton::Left,
                    position: hit.center(),
                    ..Default::default()
                },
                window,
                cx,
            );
        })
    });
    window_cx.run_until_parked();
    window_cx.update(|_, cx| {
        let editor = editor.read(cx);
        assert!(!editor.folded_sections.contains(&1));
        assert!((editor.line_y_offset(4) - before).abs() <= 0.5);
    });
}

#[gpui::test]
fn local_fold_code_controls_and_table_typing_preserve_viewport(cx: &mut gpui::TestAppContext) {
    use gpui::EntityInputHandler;
    let prefix = "A long paragraph with words that wrap repeatedly. ".repeat(100);
    let source = format!(
        "{prefix}\n\n# Section\n\nhidden text\n\n```rust\n{}\n```\n\n{}\n\n| Name | Details |\n| --- | --- |\n| Tall | {} |\n| Test | value |\n\n{}",
        "let value = 42; ".repeat(30),
        "another long paragraph ".repeat(100),
        "tall table row text ".repeat(100),
        "after paragraph\n\n".repeat(80)
    );
    let editor = cx.update(|cx| {
        cx.new(|cx| {
            let mut editor = EditorView::new_with_mode(cx, true, false, Some(&source), false);
            editor.cursor = Cursor::new();
            editor
        })
    });
    let (_, window_cx) = cx.add_window_view(|_, cx| EditorProbe {
        _observer: cx.observe(&editor, |_, _, cx| cx.notify()),
        editor: editor.clone(),
        width: 480.0,
        snapshot: Rc::new(RefCell::new(Snapshot::default())),
    });
    window_cx.run_until_parked();
    let heading = source[..source.find("# Section").unwrap()]
        .matches('\n')
        .count();
    let fence = source[..source.find("```rust").unwrap()]
        .matches('\n')
        .count();
    let cell = source.find("value |").unwrap();
    window_cx.update(|_, cx| {
        editor.update(cx, |editor, cx| {
            editor.scroll_offset = editor.line_y_offset(heading) - 50.0;
            editor.cursor.move_to(cell + 2, &editor.buffer);
            cx.notify();
        })
    });
    window_cx.run_until_parked();
    for action in [
        CodeBlockDisplayAction::LineNumbers,
        CodeBlockDisplayAction::LineNumbers,
        CodeBlockDisplayAction::WordWrap,
        CodeBlockDisplayAction::WordWrap,
    ] {
        let before = window_cx.update(|_, cx| {
            editor.update(cx, |editor, cx| {
                let before = (editor.scroll_offset, editor.line_y_offset(heading));
                editor.toggle_code_block_display_action(fence, action, cx);
                before
            })
        });
        window_cx.run_until_parked();
        window_cx.update(|_, cx| {
            let editor = editor.read(cx);
            assert!((editor.scroll_offset - before.0).abs() <= 0.5);
            assert!(
                (editor.line_y_offset(heading) - before.1).abs() <= 0.5,
                "code controls must not reflow unrelated preceding text"
            );
        });
    }
    for _ in 0..2 {
        let before = window_cx.update(|_, cx| {
            editor.update(cx, |editor, cx| {
                let before = (editor.scroll_offset, editor.line_y_offset(heading));
                editor.toggle_fold(heading, cx);
                before
            })
        });
        window_cx.run_until_parked();
        window_cx.update(|_, cx| {
            let editor = editor.read(cx);
            assert!((editor.scroll_offset - before.0).abs() <= 0.5);
            assert!(
                (editor.line_y_offset(heading) - before.1).abs() <= 0.5,
                "folding must not discard preceding wrapped heights"
            );
        });
    }
    window_cx.update(|_, cx| {
        editor.update(cx, |editor, cx| {
            editor.fold_scroll_guard = None;
            editor.cursor.move_to(cell + 2, &editor.buffer);
            editor.scroll_offset = editor.text_y_offset_for_line(editor.cursor_line()) - 100.0;
            cx.notify();
        })
    });
    window_cx.run_until_parked();
    // A caret inside a painted table has no visual bounds; reveal the
    // table source first, then walk the viewport to the caret line using
    // painted geometry (height estimates drift after fold toggles).
    window_cx.update(|_, cx| {
        editor.update(cx, |editor, cx| {
            let start = editor.decorations[editor.cursor_line()]
                .table_info
                .as_ref()
                .unwrap()
                .table_start_line;
            editor.show_table_source(start, cx);
            editor.fold_scroll_guard = None;
            let from = editor.buffer.line_start(start);
            let cell = editor.buffer.text()[from..].find("value").unwrap() + from;
            editor.cursor.move_to(cell + 2, &editor.buffer);
        })
    });
    window_cx.run_until_parked();
    for _ in 0..16 {
        window_cx.run_until_parked();
        let done = window_cx.update(|_, cx| {
            editor.update(cx, |editor, cx| {
                let line = editor.cursor_line();
                let geom = &editor.visible_line_geometry;
                if let Some((_, top, _)) = geom.iter().find(|(l, _, _)| *l == line) {
                    let delta = *top - 100.0;
                    if delta.abs() > 1.0 {
                        editor.scroll_offset = (editor.scroll_offset + delta).max(0.0);
                        cx.notify();
                    }
                    return true;
                }
                if let Some((near_line, top, _)) = geom
                    .iter()
                    .min_by_key(|(l, _, _)| (*l as isize - line as isize).abs())
                {
                    let target_top = if *near_line < line { 100.0 } else { 400.0 };
                    let delta = *top - target_top;
                    if delta.abs() > 1.0 {
                        editor.scroll_offset = (editor.scroll_offset + delta).max(0.0);
                        cx.notify();
                    }
                }
                false
            })
        });
        if done {
            break;
        }
    }
    window_cx.run_until_parked();
    for text in ["x", "中", " more", " ", "tail"] {
        let before = window_cx.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                assert!(editor.cursor_visible_in_viewport());
                let before = editor.scroll_offset;
                editor.replace_text_in_range(None, text, window, cx);
                before
            })
        });
        window_cx.run_until_parked();
        window_cx.update(|_, cx| {
            assert!(
                (editor.read(cx).scroll_offset - before).abs() <= 0.5,
                "typing {text} moved the viewport"
            )
        });
    }
    window_cx.run_until_parked();
    let before = window_cx.update(|_, cx| {
        editor.update(cx, |editor, cx| {
            let before = (editor.scroll_offset, editor.line_y_offset(heading));
            // While table source is shown its lines are masked as code
            // blocks; find the header by scanning the buffer text.
            let mut start = editor.cursor_line();
            while start > 0
                && editor
                    .buffer
                    .line_content(start - 1)
                    .trim_start()
                    .starts_with('|')
            {
                start -= 1;
            }
            editor.show_table_source(start, cx);
            before
        })
    });
    window_cx.run_until_parked();
    window_cx.update(|_, cx| {
        let editor = editor.read(cx);
        assert!((editor.scroll_offset - before.0).abs() <= 0.5);
        assert!((editor.line_y_offset(heading) - before.1).abs() <= 0.5);
    });
    window_cx.update(|_, cx| {
        editor.update(cx, |editor, cx| {
            let offset = editor.buffer.text().find("tail").unwrap() + 2;
            editor.fold_scroll_guard = None;
            editor.cursor.move_to(offset, &editor.buffer);
            editor.scroll_offset = editor.text_y_offset_for_line(editor.cursor_line()) - 100.0;
            cx.notify();
        })
    });
    window_cx.run_until_parked();
    let before = window_cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let before = (editor.scroll_offset, editor.line_y_offset(heading));
            editor.replace_text_in_range(None, "x", window, cx);
            before
        })
    });
    window_cx.run_until_parked();
    window_cx.update(|_, cx| {
        let editor = editor.read(cx);
        assert!(
            (editor.scroll_offset - before.0).abs() <= 0.5,
            "table source formatting moved scroll"
        );
        assert!(
            (editor.line_y_offset(heading) - before.1).abs() <= 0.5,
            "table source formatting dropped unrelated heights"
        );
    });
}

#[gpui::test]
fn width_reflow_anchor_yields_to_navigation_and_stale_identity(cx: &mut gpui::TestAppContext) {
    let editor = cx.update(|cx| {
        cx.new(|cx| EditorView::new_with_mode(cx, true, false, Some("one\n\ntwo\n"), false))
    });
    cx.update(|cx| {
        editor.update(cx, |editor, _| {
            editor.last_viewport_height = 600.0;
            editor.last_text_width = 400.0;
            editor.pending_scroll_to_cursor = true;
            editor.capture_width_reflow_scroll_anchor(240.0);
            assert!(editor.document_mode_scroll_anchor.is_none());
            editor.pending_scroll_to_cursor = false;
            editor.capture_width_reflow_scroll_anchor(240.0);
            assert!(editor.document_mode_scroll_anchor_is_current());
            editor.scroll_anim_epoch = editor.scroll_anim_epoch.wrapping_add(1);
            assert!(!editor.restore_document_mode_scroll_anchor(true));
            assert!(editor.document_mode_scroll_anchor.is_none());
            editor.capture_width_reflow_scroll_anchor(240.0);
            editor.tab_state.active_tab_id = Some("different-tab".to_string());
            assert!(!editor.restore_document_mode_scroll_anchor(true));
            assert!(editor.document_mode_scroll_anchor.is_none());
        })
    });
}

#[gpui::test]
fn link_underlines_cover_every_wrap_row_and_scaled_footnote_glyphs(cx: &mut gpui::TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Probe);
    cx.run_until_parked();
}
