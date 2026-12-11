//! Integration test kept in the binary crate: exercises the real
//! EditorView pickers against moeka-ui's text-input context menu.
//! The widget and menu implementation live in moeka-ui; this test
//! needs EditorView, so it stays behind after the extraction.

use gpui::{
    Context, Entity, IntoElement, MouseButton, MouseDownEvent, Render, Window, point, prelude::*,
    px,
};

use moeka_ui::text_input::render_input_context_menu;
struct EditorHarness(Entity<crate::editor::EditorView>);

impl Render for EditorHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}

#[gpui::test]
fn picker_context_menu_keeps_the_real_command_palette_and_quick_open_visible(
    cx: &mut gpui::TestAppContext,
) {
    // Editor/fs deadline work completes on real threads and wakes
    // this scheduler off-thread; upstream treats that as
    // non-determinism unless parking is allowed.
    cx.executor().allow_parking();
    let editor = cx.update(|cx| cx.new(crate::editor::EditorView::new_without_session));
    let (_, cx) = cx.add_window_view(|_, _| EditorHarness(editor.clone()));
    for palette in [true, false] {
        let input = cx.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                if palette {
                    editor.toggle_command_palette(window, cx);
                    editor.command_palette_editor.as_ref().unwrap().clone()
                } else {
                    editor.toggle_quick_open(window, cx);
                    editor.quick_open_editor.as_ref().unwrap().clone()
                }
            })
        });
        cx.update(|_, cx| {
            input.update(cx, |input, cx| {
                input.set_text("copy me", cx);
                input.select_all(cx);
            });
        });
        cx.run_until_parked();
        let position = cx.update(|_, cx| input.read(cx).last_bounds().unwrap().center());
        let right_click = |cx: &mut gpui::VisualTestContext| {
            cx.simulate_event(MouseDownEvent {
                position,
                button: MouseButton::Right,
                ..Default::default()
            });
            cx.run_until_parked();
        };
        right_click(cx);
        let copy_position = cx.update(|window, cx| {
            assert!(render_input_context_menu(window, cx).is_some());
            let input = input.read(cx);
            let menu = &input.styles.menu;
            position
                + point(
                    px(20.0),
                    px(menu.menu_border_width_px
                        + (menu.menu_padding_y_px + menu.menu_item_height_px * 1.5)
                            * input.styles.menu_scale),
                )
        });
        cx.simulate_event(MouseDownEvent {
            position: copy_position,
            button: MouseButton::Left,
            ..Default::default()
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some("copy me".into())
            );
            assert!(if palette {
                editor.read(cx).command_palette_visible
            } else {
                editor.read(cx).quick_open_visible
            });
        });
        right_click(cx);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert!(render_input_context_menu(window, cx).is_none());
            assert!(input.read(cx).focus_handle.is_focused(window));
            assert!(if palette {
                editor.read(cx).command_palette_visible
            } else {
                editor.read(cx).quick_open_visible
            });
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert!(!if palette {
                editor.read(cx).command_palette_visible
            } else {
                editor.read(cx).quick_open_visible
            });
        });
    }
    // Drain background fs work so no completion wakes this test's
    // scheduler after it has finished (upstream test scheduler
    // treats that as non-determinism).
    for _ in 0..20 {
        crate::platform::fs_task::wait_for_idle();
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(2));
        cx.run_until_parked();
    }
}
