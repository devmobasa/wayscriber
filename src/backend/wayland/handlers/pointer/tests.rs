use std::fs;
use std::time::Instant;

use crate::backend::wayland::session::driver;
use crate::config::Config;
use crate::draw::Shape;
use crate::input::{MouseButton, Tool};
use crate::session::SessionOptions;
use crate::{session, test_temp};

use super::*;
use crate::backend::wayland::handlers::test_support::HandlerFixture;
use crate::input::DrawingState;
use smithay_client_toolkit::seat::pointer::BTN_LEFT;
use wayland_client::Proxy;
use wayland_client::protocol::wl_pointer::WlPointer;

#[test]
fn unresolved_dirty_source_has_one_backoff_instead_of_an_idle_redraw_loop() {
    use crate::backend::wayland::session::SessionState;
    let temp = test_temp::tempdir().unwrap();
    let mut options = SessionOptions::new(temp.path().to_path_buf(), "failed-launch");
    options.persist_transparent = true;
    options.set_named_file_target(temp.path().join("failed.wayscriber-session"));
    fs::write(options.session_file_path(), b"unreadable").unwrap();
    fs::write(
        session::append_path_suffix(
            &options.session_file_path(),
            ".corrupt-18446744073709551615",
        ),
        b"occupied",
    )
    .unwrap();
    let mut fixture = HandlerFixture::new(Config::default());
    fixture.state.session = SessionState::new(Some(options));
    fixture
        .state
        .begin_session_output_transition(None, "failed first load");
    assert!(!fixture.state.session.is_loaded());
    fixture
        .state
        .input_state
        .on_mouse_press(MouseButton::Left, 600, 400);
    fixture.state.input_state.on_mouse_motion(620, 420);
    fixture
        .state
        .input_state
        .on_mouse_release(MouseButton::Left, 620, 420);
    fixture
        .state
        .session
        .cancel_output_transition_for_live_source();
    fixture.state.input_state.needs_redraw = false;
    for _ in 0..20 {
        assert!(
            !fixture
                .state
                .reconcile_live_source_interaction_if_idle("idle tick")
        );
        assert!(!fixture.state.input_state.needs_redraw);
    }
    assert!(
        fixture
            .state
            .session
            .pending_output_transition()
            .unwrap()
            .retry_at
            > Instant::now()
    );
}

fn draw_line(fixture: &mut HandlerFixture) -> Vec<Shape> {
    fixture
        .state
        .input_state
        .on_mouse_press(MouseButton::Left, 600, 400);
    fixture.state.input_state.on_mouse_motion(620, 420);
    fixture
        .state
        .input_state
        .on_mouse_release(MouseButton::Left, 620, 420);
    let shapes = fixture
        .state
        .input_state
        .boards
        .active_frame()
        .shapes
        .iter()
        .map(|shape| shape.shape.clone())
        .collect::<Vec<_>>();
    assert!(!shapes.is_empty());
    shapes
}

#[test]
fn leaving_the_per_output_placeholder_keeps_early_ink_and_finishes_before_input() {
    use crate::backend::wayland::session::SessionState;
    let temp = test_temp::tempdir().unwrap();
    let mut placeholder = SessionOptions::new(temp.path().to_path_buf(), "startup");
    placeholder.persist_transparent = true;
    placeholder.per_output = true;
    let mut fixture = HandlerFixture::new(Config::default());
    fixture.state.session = SessionState::new(Some(placeholder.clone()));
    fixture
        .state
        .begin_session_output_transition(None, "initial no-output");
    assert!(fixture.state.session.is_loaded());
    let early = draw_line(&mut fixture);

    fixture
        .state
        .begin_session_output_transition(Some("monitor-a".to_string()), "first monitor");

    // The switch ran to completion inside the callback: nothing is pending
    // that further input could abort, and the output's own session is active.
    assert!(fixture.state.session_transaction.is_none());
    let active = fixture.state.session_options().unwrap().clone();
    assert_eq!(active.output_identity(), Some("monitor_a"));
    assert!(!fixture.state.session.is_dirty());
    // The early ink went to the placeholder's own file, as on main, rather
    // than being held unsaveable on screen.
    let saved = session::load_snapshot(&placeholder)
        .unwrap()
        .expect("early ink saved");
    let points = |shape: &Shape| match shape {
        Shape::Freehand { points, .. } => points.clone(),
        other => panic!("expected the early stroke, got {other:?}"),
    };
    let saved_points = saved.boards[0].pages.pages[0]
        .shapes
        .iter()
        .map(|shape| points(&shape.shape))
        .collect::<Vec<_>>();
    assert_eq!(saved_points, early.iter().map(points).collect::<Vec<_>>());
    // Nothing is left that autosave would retry without pause.
    assert_eq!(
        fixture
            .state
            .session
            .autosave_timeout(Instant::now(), &active),
        None
    );
}

#[test]
fn early_ink_on_an_unloaded_per_output_session_is_kept_and_its_retry_backs_off() {
    use crate::backend::wayland::session::SessionState;
    let temp = test_temp::tempdir().unwrap();
    let mut options = SessionOptions::new(temp.path().to_path_buf(), "startup");
    options.persist_transparent = true;
    options.per_output = true;
    let mut fixture = HandlerFixture::new(Config::default());
    fixture.state.session = SessionState::new(Some(options.clone()));
    let shapes = draw_line(&mut fixture);
    fixture
        .state
        .begin_session_output_transition(Some("monitor-a".to_string()), "first monitor");
    driver::finish_pending_session_command(&mut fixture.state).unwrap();
    assert_eq!(
        fixture
            .state
            .input_state
            .boards
            .active_frame()
            .shapes
            .iter()
            .map(|shape| shape.shape.clone())
            .collect::<Vec<_>>(),
        shapes
    );
    assert!(
        !options.session_file_path().exists(),
        "ink drawn before any load must not enter a file it never loaded"
    );
    assert!(fixture.state.input_state.active_toast().is_some());
    fixture
        .state
        .session
        .cancel_output_transition_for_live_source();
    fixture.state.input_state.needs_redraw = false;
    for _ in 0..20 {
        assert!(
            !fixture
                .state
                .reconcile_live_source_interaction_if_idle("test tick")
        );
        assert!(!fixture.state.input_state.needs_redraw);
    }
    let retry = fixture.state.session.pending_output_transition().unwrap();
    assert!(retry.retry_at > Instant::now());
}

#[test]
fn fractional_pointer_motion_keeps_step_marker_preview_inside_its_damage() {
    let mut fixture = HandlerFixture::new(Config::default());
    let state = &mut fixture.state;
    state.input_state.set_tool_override(Some(Tool::StepMarker));
    state
        .input_state
        .on_mouse_press(MouseButton::Left, 600, 400);
    let surface = state.surface.wl_surface().unwrap().clone();

    for position in [(610.75, 401.25), (620.25, 402.75), (630.5, 403.5)] {
        let event = PointerEvent {
            surface: surface.clone(),
            position,
            kind: PointerEventKind::Motion { time: 1 },
        };
        let routed = state.route_input(&surface, position);
        state.handle_pointer_motion(&fixture.conn, &event, routed);

        let (x, y) = state.pointer.position();
        let preview = state
            .input_state
            .provisional_tool_stroke(x, y)
            .bounds_with(state.render.text_measurer())
            .expect("dragging a step marker should produce a preview");
        assert_eq!(
            state.input_state.provisional_bounds(),
            Some(preview),
            "damage must cover the entire marker drawn at {position:?}"
        );
    }
}

#[test]
fn alt_text_drag_ends_through_the_real_pointer_release_handler() {
    let mut config = Config::default();
    config.ui.show_onboarding_hints = false;
    let mut fixture = HandlerFixture::new(config);
    fixture.state.input_state.state = DrawingState::text_input(100, 100, "hello".to_string());
    fixture.state.input_state.modifiers.alt = true;
    let pointer = WlPointer::inert(fixture.conn.backend().downgrade());
    let surface = fixture.state.surface.wl_surface().unwrap().clone();
    let qh = fixture.queue.handle();

    for (start, end, expected) in [
        ((110.0, 100.0), (130.0, 115.0), (120, 115)),
        ((130.0, 115.0), (150.0, 130.0), (140, 130)),
    ] {
        let events = [
            PointerEvent {
                surface: surface.clone(),
                position: start,
                kind: PointerEventKind::Press {
                    time: 1,
                    button: BTN_LEFT,
                    serial: 1,
                },
            },
            PointerEvent {
                surface: surface.clone(),
                position: end,
                kind: PointerEventKind::Motion { time: 2 },
            },
            PointerEvent {
                surface: surface.clone(),
                position: end,
                kind: PointerEventKind::Release {
                    time: 3,
                    button: BTN_LEFT,
                    serial: 2,
                },
            },
        ];
        fixture
            .state
            .pointer_frame(&fixture.conn, &qh, &pointer, &events);
        assert!(
            !fixture.state.input_state.pointer_drag_active(),
            "the actual release must end the block move"
        );
        assert!(!fixture.state.input_state.has_active_pointer_interaction());
        fixture.state.pointer_frame(
            &fixture.conn,
            &qh,
            &pointer,
            &[PointerEvent {
                surface: surface.clone(),
                position: (180.0, 160.0),
                kind: PointerEventKind::Motion { time: 4 },
            }],
        );
        match &fixture.state.input_state.state {
            DrawingState::TextInput { x, y, buffer, .. } => {
                assert_eq!((*x, *y), expected);
                assert_eq!(buffer, "hello");
            }
            other => panic!("text draft changed: {other:?}"),
        }
    }
}

/// A press that reaches the compositor before it reads a wheel replay keeps the
/// replay on the overlay under its implicit grab, so the frame comes back.
#[test]
fn a_press_racing_a_wheel_replay_keeps_the_width_and_the_passthrough() {
    let mut config = Config::default();
    config.ui.scroll_passthrough = true;
    let mut fixture = HandlerFixture::new(config);
    let pointer = fixture.enter_pointer(500, 400);
    let width = fixture.state.input_state.thickness_for_active_tool();
    let notch: [(u32, &[u32]); 3] = [(6, &[0]), (8, &[0, 1]), (4, &[0, 0, 15 * 256])];

    // Three in a row once switched the passthrough off for the session.
    for round in 0..3 {
        fixture.pointer_frame(pointer, &notch);
        fixture.pointer_frame(pointer, &[(3, &[1, 0, BTN_LEFT, 1])]);
        let mut syncs = fixture.replay_syncs();
        let end = syncs.pop().unwrap();
        for start in syncs {
            fixture.complete_callback(start);
        }
        fixture.pointer_frame(pointer, &[(2, &[0, 499 * 256, 400 * 256])]);
        fixture.pointer_frame(pointer, &notch);
        fixture.pointer_frame(pointer, &[(2, &[0, 500 * 256, 400 * 256])]);
        fixture.complete_callback(end);
        fixture.pointer_frame(pointer, &[(3, &[2, 0, BTN_LEFT, 0])]);

        assert_eq!(
            fixture.state.input_state.thickness_for_active_tool(),
            width,
            "round {round}: the echoed notch changed the stroke width"
        );
        let Some(Shape::Freehand { points, .. }) = fixture
            .state
            .input_state
            .boards
            .active_frame()
            .shapes
            .last()
            .map(|shape| &shape.shape)
        else {
            panic!("round {round}: the click left no dot");
        };
        assert!(
            points.iter().all(|point| *point == (500.0, 400.0)),
            "round {round}: the replay's pixel step reached the stroke: {points:?}"
        );
    }

    fixture.pointer_frame(pointer, &notch);
    assert!(!fixture.replay_syncs().is_empty());
}

#[test]
fn scroll_passthrough_off_binds_no_injector_the_compositor_offers() {
    let mut fixture = HandlerFixture::new(Config::default());
    let pointer = fixture.enter_pointer(500, 400);
    let width = fixture.state.input_state.thickness_for_active_tool();

    assert!(!fixture.state.wheel_replay.available());
    fixture.pointer_frame(pointer, &[(6, &[0]), (8, &[0, 1]), (4, &[0, 0, 15 * 256])]);
    assert_ne!(fixture.state.input_state.thickness_for_active_tool(), width);
}

/// A compositor that keeps pointer focus on an overlay with an empty input
/// region sends every replay back to it.
#[test]
fn three_replays_in_a_row_that_keep_focus_switch_the_passthrough_off() {
    let mut config = Config::default();
    config.ui.scroll_passthrough = true;
    let mut fixture = HandlerFixture::new(config);
    let pointer = fixture.enter_pointer(500, 400);
    let surface = fixture
        .state
        .surface
        .wl_surface()
        .unwrap()
        .id()
        .protocol_id();

    // The third round moves focus below, which restarts the count.
    for leaves in [false, false, true, false, false] {
        replay_notch(&mut fixture, pointer, surface, leaves);
    }
    assert!(fixture.state.wheel_replay.available());

    replay_notch(&mut fixture, pointer, surface, false);
    assert!(!fixture.state.wheel_replay.available());
    let width = fixture.state.input_state.thickness_for_active_tool();
    fixture.pointer_frame(pointer, &[(6, &[0]), (8, &[0, 1]), (4, &[0, 0, 15 * 256])]);
    assert_ne!(
        fixture.state.input_state.thickness_for_active_tool(),
        width,
        "the wheel is the stroke width again"
    );
}

fn replay_notch(fixture: &mut HandlerFixture, pointer: u32, surface: u32, leaves: bool) {
    fixture.pointer_frame(pointer, &[(6, &[0]), (8, &[0, 1]), (4, &[0, 0, 15 * 256])]);
    let mut syncs = fixture.replay_syncs();
    let end = syncs.pop().unwrap();
    for start in syncs {
        fixture.complete_callback(start);
    }

    if leaves {
        fixture.pointer_frame(pointer, &[(1, &[0, surface])]);
        fixture.pointer_frame(pointer, &[(0, &[0, surface, 500 * 256, 400 * 256])]);
    }
    fixture.complete_callback(end);
}
