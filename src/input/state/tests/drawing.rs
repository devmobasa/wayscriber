use std::f64::consts;

use crate::draw::{PolygonKind, TextMeasurer, shape};
#[cfg(feature = "tablet-input")]
use crate::input::BOARD_ID_BLACKBOARD;
use crate::input::DragTool;
use crate::ui_text::UiTextEngine;
use crate::util::Rect;

use super::*;
use crate::draw::BlurStyle;
use crate::input::{DragBinding, DragButtonBindings, DragToolBindings};
use crate::ui::ShapeReadout;
use crate::ui::toolbar::ToolbarEvent;

fn left_drag_bindings(
    drag: Tool,
    shift_drag: Tool,
    ctrl_drag: Tool,
    ctrl_shift_drag: Tool,
    tab_drag: Tool,
) -> DragToolBindings {
    DragToolBindings {
        left: DragButtonBindings {
            drag: DragBinding::from_tool(drag),
            shift_drag: DragBinding::from_tool(shift_drag),
            ctrl_drag: DragBinding::from_tool(ctrl_drag),
            ctrl_shift_drag: DragBinding::from_tool(ctrl_shift_drag),
            tab_drag: DragBinding::from_tool(tab_drag),
        },
        right: DragButtonBindings::button_default(),
        middle: DragButtonBindings::button_default(),
    }
}

#[test]
fn mouse_drag_creates_shapes_for_each_tool() {
    let mut state = create_test_input_state();

    // Pen
    state.on_mouse_press(MouseButton::Left, 0, 0);
    state.on_mouse_motion(10, 10);
    state.on_mouse_release(MouseButton::Left, 10, 10);
    assert_eq!(state.boards.active_frame().shapes.len(), 1);
    state.clear_selection();

    // Line (Shift)
    state.modifiers.shift = true;
    state.on_mouse_press(MouseButton::Left, 20, 20);
    state.on_mouse_release(MouseButton::Left, 25, 25);
    assert_eq!(state.boards.active_frame().shapes.len(), 2);
    state.clear_selection();

    // Rectangle (Ctrl)
    state.modifiers.shift = false;
    state.modifiers.ctrl = true;
    state.on_mouse_press(MouseButton::Left, 40, 40);
    state.on_mouse_release(MouseButton::Left, 45, 45);
    assert_eq!(state.boards.active_frame().shapes.len(), 3);
    state.clear_selection();

    // Ellipse (Tab)
    state.modifiers.ctrl = false;
    state.modifiers.tab = true;
    state.on_mouse_press(MouseButton::Left, 60, 60);
    state.on_mouse_release(MouseButton::Left, 64, 64);
    assert_eq!(state.boards.active_frame().shapes.len(), 4);
    state.clear_selection();

    // Arrow (Ctrl+Shift)
    state.modifiers.tab = false;
    state.modifiers.ctrl = true;
    state.modifiers.shift = true;
    state.on_mouse_press(MouseButton::Left, 80, 80);
    state.on_mouse_release(MouseButton::Left, 86, 86);
    assert_eq!(state.boards.active_frame().shapes.len(), 5);
}

#[test]
fn live_shape_strokes_preview_and_commit_lines_and_circles() {
    use crate::input::tool::ProvisionalToolStroke;

    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::LiveShape)));

    state.on_mouse_press(MouseButton::Left, 0, 0);
    for point in [(20, 1), (40, -1), (60, 1), (80, 3)] {
        state.on_mouse_motion(point.0, point.1);
    }
    assert!(matches!(
        state.provisional_tool_stroke(80, 3),
        ProvisionalToolStroke::Recognized {
            shape: Shape::Line { y2: 0, .. },
            ..
        }
    ));
    state.on_mouse_release(MouseButton::Left, 80, 3);
    assert!(matches!(
        state.boards.active_frame().shapes[0].shape,
        Shape::Line {
            x1: 0,
            y1: 0,
            x2: 80,
            y2: 0,
            ..
        }
    ));

    state.on_mouse_press(MouseButton::Left, 120, 80);
    for index in 1..=32 {
        let angle = consts::TAU * f64::from(index) / 32.0;
        state.on_mouse_motion(
            80 + (40.0 * angle.cos()).round() as i32,
            80 + (40.0 * angle.sin()).round() as i32,
        );
    }
    assert!(matches!(
        state.provisional_tool_stroke(120, 80),
        ProvisionalToolStroke::Recognized {
            shape: Shape::Ellipse { .. },
            ..
        }
    ));
    state.on_mouse_release(MouseButton::Left, 120, 80);
    assert!(matches!(
        state.boards.active_frame().shapes[1].shape,
        Shape::Ellipse {
            cx: 80,
            cy: 80,
            rx: 40,
            ry: 40,
            fill: false,
            ..
        }
    ));

    state.on_mouse_press(MouseButton::Left, 0, 120);
    for point in [(20, 140), (40, 160), (60, 180)] {
        state.on_mouse_motion(point.0, point.1);
    }
    state.on_mouse_release(MouseButton::Left, 60, 180);
    assert!(matches!(
        state.boards.active_frame().shapes[2].shape,
        Shape::Line {
            x1: 0,
            y1: 120,
            x2: 60,
            y2: 180,
            ..
        }
    ));
    assert_eq!(state.boards.active_frame().shapes.len(), 3);
    // Each recognized stroke is two steps: its ink, then the recognition.
    assert_eq!(state.boards.active_frame().undo_stack_len(), 6);
}

#[test]
fn live_shape_recognizes_densely_sampled_straight_diagonal() {
    use crate::input::tool::ProvisionalToolStroke;

    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::LiveShape)));

    state.on_mouse_press(MouseButton::Left, 10, 10);
    for sample in 1..=400 {
        let x = (10.0 + f64::from(sample) * 0.5).round() as i32;
        let y = (10.0 + f64::from(sample) * 0.25).round() as i32;
        state.on_mouse_motion(x, y);
    }

    assert!(matches!(
        state.provisional_tool_stroke(210, 110),
        ProvisionalToolStroke::Recognized {
            shape: Shape::Line { .. },
            ..
        }
    ));
    state.on_mouse_release(MouseButton::Left, 210, 110);
    assert!(matches!(
        state.boards.active_frame().shapes[0].shape,
        Shape::Line {
            x1: 10,
            y1: 10,
            x2: 210,
            y2: 110,
            ..
        }
    ));
}

#[test]
fn live_shape_previews_and_commits_hand_drawn_rectangles_and_ovals() {
    use crate::input::tool::ProvisionalToolStroke;

    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::LiveShape)));

    state.on_mouse_press(MouseButton::Left, 10, 10);
    for (x, y) in [
        (30, 8),
        (55, 11),
        (80, 9),
        (110, 10),
        (112, 30),
        (109, 55),
        (110, 90),
        (85, 92),
        (60, 89),
        (35, 91),
        (10, 90),
        (8, 70),
        (11, 45),
        (9, 25),
        (10, 10),
    ] {
        state.on_mouse_motion(x, y);
    }
    assert!(matches!(
        state.provisional_tool_stroke(10, 10),
        ProvisionalToolStroke::Recognized {
            shape: Shape::Rect { .. },
            ..
        }
    ));
    state.on_mouse_release(MouseButton::Left, 10, 10);
    assert!(matches!(
        state.boards.active_frame().shapes[0].shape,
        Shape::Rect {
            x: 8,
            y: 8,
            w: 104,
            h: 84,
            fill: false,
            ..
        }
    ));

    state.style.shape_recognition_sensitivity = 0;
    state.on_mouse_press(MouseButton::Left, 260, 80);
    for index in 1..=32 {
        let angle = consts::TAU * f64::from(index) / 32.0;
        state.on_mouse_motion(
            200 + (60.0 * angle.cos()).round() as i32,
            80 + (35.0 * angle.sin()).round() as i32,
        );
    }
    assert!(matches!(
        state.provisional_tool_stroke(260, 80),
        ProvisionalToolStroke::Recognized {
            shape: Shape::Ellipse { .. },
            ..
        }
    ));
    state.on_mouse_release(MouseButton::Left, 260, 80);
    assert!(matches!(
        state.boards.active_frame().shapes[1].shape,
        Shape::Ellipse {
            cx: 200,
            cy: 80,
            rx: 60,
            ry: 35,
            fill: false,
            ..
        }
    ));
}

#[test]
fn live_shape_sensitivity_recognizes_rough_lines_without_changing_precise_ink() {
    for (sensitivity, becomes_line) in [(0, false), (4, true)] {
        let mut state = create_test_input_state();
        state.style.shape_recognition_sensitivity = sensitivity;
        assert!(state.set_tool_override(Some(Tool::LiveShape)));

        state.on_mouse_press(MouseButton::Left, 0, 0);
        for (x, y) in [(20, 5), (40, -4), (60, 6), (80, 1)] {
            state.on_mouse_motion(x, y);
        }
        state.on_mouse_release(MouseButton::Left, 80, 1);

        assert_eq!(
            matches!(
                state.boards.active_frame().shapes[0].shape,
                Shape::Line { .. }
            ),
            becomes_line,
            "sensitivity {sensitivity}"
        );
    }
}

#[test]
fn live_shape_sensitivity_controls_rough_closed_shapes() {
    let rectangle = vec![
        (10, 10),
        (30, 16),
        (50, 18),
        (70, 16),
        (90, 10),
        (84, 30),
        (82, 50),
        (84, 70),
        (90, 90),
        (70, 84),
        (50, 82),
        (30, 84),
        (10, 90),
        (16, 70),
        (18, 50),
        (16, 30),
        (10, 10),
    ];
    let oval: Vec<_> = (0..=32)
        .map(|index| {
            let angle = consts::TAU * f64::from(index) / 32.0;
            let wobble = 1.0 + 0.13 * (3.0 * angle).sin();
            (
                200 + (50.0 * wobble * angle.cos()).round() as i32,
                80 + (40.0 * wobble * angle.sin()).round() as i32,
            )
        })
        .collect();

    for (path, expected_kind) in [(rectangle, "Rectangle"), (oval, "Ellipse")] {
        for (sensitivity, recognized) in [(0, false), (4, true)] {
            let mut state = create_test_input_state();
            state.style.shape_recognition_sensitivity = sensitivity;
            assert!(state.set_tool_override(Some(Tool::LiveShape)));

            let first = path[0];
            state.on_mouse_press(MouseButton::Left, first.0, first.1);
            for &(x, y) in &path[1..] {
                state.on_mouse_motion(x, y);
            }
            let last = *path.last().unwrap();
            state.on_mouse_release(MouseButton::Left, last.0, last.1);

            let kind = state.boards.active_frame().shapes[0].shape.kind_name();
            assert_eq!(
                kind,
                if recognized {
                    expected_kind
                } else {
                    "Freehand"
                },
                "{expected_kind} at sensitivity {sensitivity}"
            );
        }
    }
}

#[test]
fn live_shape_keeps_ambiguous_strokes_as_freehand() {
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::LiveShape)));

    state.on_mouse_press(MouseButton::Left, 0, 0);
    for point in [(30, 30), (0, 30), (30, 0)] {
        state.on_mouse_motion(point.0, point.1);
    }
    state.on_mouse_release(MouseButton::Left, 30, 0);

    assert!(matches!(
        state.boards.active_frame().shapes[0].shape,
        Shape::Freehand { .. }
    ));

    state.style.shape_recognition_sensitivity = 4;
    state.on_mouse_press(MouseButton::Left, 40, 0);
    for point in [
        (50, 10),
        (60, 20),
        (70, 30),
        (80, 40),
        (70, 50),
        (60, 60),
        (50, 70),
        (40, 80),
        (30, 70),
        (20, 60),
        (10, 50),
        (0, 40),
        (10, 30),
        (20, 20),
        (30, 10),
        (40, 0),
    ] {
        state.on_mouse_motion(point.0, point.1);
    }
    state.on_mouse_release(MouseButton::Left, 40, 0);
    assert!(matches!(
        state.boards.active_frame().shapes[1].shape,
        Shape::Freehand { .. }
    ));
}

#[test]
fn live_shape_snaps_lines_to_visible_board_grid() {
    use crate::domain::{BoardGrid, BoardGridKind};
    use crate::input::BOARD_ID_WHITEBOARD;
    use crate::input::tool::ProvisionalToolStroke;

    let mut state = create_test_input_state();
    state.switch_board(BOARD_ID_WHITEBOARD);
    state.boards.active_board_mut().spec.grid = BoardGrid::new(BoardGridKind::Cartesian, 40);
    assert!(state.set_tool_override(Some(Tool::LiveShape)));

    state.on_mouse_press(MouseButton::Left, 0, 44);
    for point in [(30, 43), (60, 42), (100, 44)] {
        state.on_mouse_motion(point.0, point.1);
    }
    assert!(matches!(
        state.provisional_tool_stroke(100, 44),
        ProvisionalToolStroke::Recognized {
            shape: Shape::Line { y1: 40, y2: 40, .. },
            ..
        }
    ));
    state.on_mouse_release(MouseButton::Left, 100, 44);
    assert!(matches!(
        state.boards.active_frame().shapes[0].shape,
        Shape::Line {
            x1: 0,
            y1: 40,
            x2: 100,
            y2: 40,
            ..
        }
    ));

    state.boards.active_board_mut().spec.grid = BoardGrid::new(BoardGridKind::Isometric, 40);
    state.on_mouse_press(MouseButton::Left, 0, 1);
    for point in [(40, 23), (80, 47), (120, 69)] {
        state.on_mouse_motion(point.0, point.1);
    }
    state.on_mouse_release(MouseButton::Left, 120, 69);
    assert!(matches!(
        state.boards.active_frame().shapes[1].shape,
        Shape::Line {
            x1: 0,
            y1: 0,
            x2: 120,
            y2: 69,
            ..
        }
    ));
}

#[test]
fn regular_polygon_drag_stores_concrete_points_and_side_metadata() {
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::RegularPolygon)));
    assert!(state.set_polygon_sides(7));

    state.on_mouse_press(MouseButton::Left, 0, 0);
    state.on_mouse_release(MouseButton::Left, 100, 100);

    let shape = &state.boards.active_frame().shapes[0].shape;
    match shape {
        Shape::Polygon {
            kind: PolygonKind::Regular { sides },
            points,
            ..
        } => {
            assert_eq!(*sides, 7);
            assert_eq!(points.len(), 7);
        }
        other => panic!("expected regular polygon, got {other:?}"),
    }

    assert!(state.set_polygon_sides(3));
    match &state.boards.active_frame().shapes[0].shape {
        Shape::Polygon {
            kind: PolygonKind::Regular { sides },
            points,
            ..
        } => {
            assert_eq!(*sides, 7);
            assert_eq!(points.len(), 7);
        }
        other => panic!("expected regular polygon, got {other:?}"),
    }
}

#[test]
fn invalid_drag_polygon_tools_do_not_commit_ghost_shapes() {
    for (tool, start, end) in [
        (Tool::Triangle, (10, 10), (10, 10)),
        (Tool::RegularPolygon, (10, 10), (10, 10)),
        (Tool::Parallelogram, (0, 0), (1, 10)),
    ] {
        let mut state = create_test_input_state();
        assert!(state.set_tool_override(Some(tool)));

        state.on_mouse_press(MouseButton::Left, start.0, start.1);
        state.on_mouse_release(MouseButton::Left, end.0, end.1);

        assert!(
            state.boards.active_frame().shapes.is_empty(),
            "{tool:?} should not commit an invalid invisible polygon"
        );
    }
}

#[test]
fn alt_click_selects_filled_polygon_interior() {
    let mut state = create_test_input_state();
    let shape_id = state.boards.active_frame_mut().add_shape(Shape::Polygon {
        kind: PolygonKind::Triangle,
        points: vec![(10, 10), (40, 10), (25, 40)],
        fill: true,
        fill_color: None,
        color: state.style.current_color,
        thick: state.style.current_thickness,
    });

    state.modifiers.alt = true;
    state.on_mouse_press(MouseButton::Left, 25, 22);

    assert_eq!(state.selected_shape_ids(), &[shape_id]);
}

#[test]
fn freeform_polygon_double_click_finishes_without_duplicate_vertex() {
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::FreeformPolygon)));

    state.on_mouse_press(MouseButton::Left, 0, 0);
    state.on_mouse_press(MouseButton::Left, 20, 0);
    state.on_mouse_press(MouseButton::Left, 20, 20);
    state.on_mouse_press(MouseButton::Left, 20, 20);

    assert!(matches!(state.state, DrawingState::Idle));
    match &state.boards.active_frame().shapes[0].shape {
        Shape::Polygon {
            kind: PolygonKind::Freeform,
            points,
            ..
        } => assert_eq!(points, &vec![(0, 0), (20, 0), (20, 20)]),
        other => panic!("expected freeform polygon, got {other:?}"),
    }
}

#[test]
fn freeform_polygon_backspace_does_not_prime_double_click_commit() {
    let route_measurer = TextMeasurer::default();
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::FreeformPolygon)));

    state.on_mouse_press(MouseButton::Left, 0, 0);
    state.on_mouse_press(MouseButton::Left, 20, 0);
    state.on_mouse_press(MouseButton::Left, 20, 20);
    state.on_mouse_press(MouseButton::Left, 0, 20);
    state.pop_building_polygon_point_with_measurer(&route_measurer);
    state.on_mouse_press(MouseButton::Left, 0, 20);

    assert!(state.boards.active_frame().shapes.is_empty());
    match &state.state {
        DrawingState::BuildingPolygon { points, .. } => {
            assert_eq!(points, &vec![(0, 0), (20, 0), (20, 20), (0, 20)]);
        }
        other => panic!("expected polygon still building, got {other:?}"),
    }
}

#[test]
fn freeform_polygon_commit_records_first_stroke_onboarding() {
    let test_text_measurer = TextMeasurer::default();

    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::FreeformPolygon)));

    state.on_mouse_press(MouseButton::Left, 0, 0);
    state.on_mouse_press(MouseButton::Left, 20, 0);
    state.on_mouse_press(MouseButton::Left, 20, 20);
    state.finish_building_polygon_with_measurer(&test_text_measurer);

    assert!(state.pending_onboarding_usage.first_stroke_done);
}

#[test]
fn freeform_polygon_preview_dirty_has_antialias_padding() {
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::FreeformPolygon)));

    state.on_mouse_press(MouseButton::Left, 10, 10);
    state.on_mouse_motion(20, 20);

    let DrawingState::BuildingPolygon { thick, .. } = state.state else {
        panic!("expected polygon building state");
    };
    let base = shape::bounding_box_for_points(&[(10, 10), (20, 20)], thick)
        .expect("preview should have bounds");
    assert_eq!(
        state.provisional_bounds(),
        base.inflated(2),
        "building polygon damage should be padded to clear antialias leftovers"
    );
}

#[test]
fn append_path_motion_dirties_only_new_tail_segment() {
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::Pen)));
    let _ = state.take_dirty_regions();

    state.on_mouse_press(MouseButton::Left, 10, 10);
    let _ = state.take_dirty_regions();
    state.on_mouse_motion(20, 10);
    let _ = state.take_dirty_regions();

    state.on_mouse_motion(30, 10);
    let dirty = state.take_dirty_regions();
    let thick = state.thickness_for_tool(Tool::Pen);
    let tail_bounds = shape::bounding_box_for_points(&[(20, 10), (30, 10)], thick)
        .expect("tail segment should have bounds");
    let full_bounds = shape::bounding_box_for_points(&[(10, 10), (30, 10)], thick)
        .expect("full provisional stroke should have bounds");
    let head_probe = Rect::new(10, 10, 1, 1).unwrap();

    assert!(
        dirty
            .iter()
            .any(|rect| test_rects_intersect(*rect, tail_bounds)),
        "dirty regions should include the new tail segment; dirty={dirty:?}, tail={tail_bounds:?}"
    );
    assert!(
        !dirty
            .iter()
            .any(|rect| test_rects_intersect(*rect, head_probe)),
        "append motion should not redraw the start of the accumulated stroke; dirty={dirty:?}"
    );
    assert_eq!(
        state.provisional_bounds(),
        Some(full_bounds),
        "cleanup bounds should still cover the whole active stroke"
    );
}

#[test]
fn append_path_long_diagonal_motion_splits_tail_damage() {
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::Pen)));
    let _ = state.take_dirty_regions();

    state.on_mouse_press(MouseButton::Left, 10, 10);
    let _ = state.take_dirty_regions();

    state.on_mouse_motion(900, 900);
    let dirty = state.take_dirty_regions();
    let thick = state.thickness_for_tool(Tool::Pen);
    let full_tail_bounds = shape::bounding_box_for_points(&[(10, 10), (900, 900)], thick)
        .expect("long tail segment should have bounds");

    assert!(
        dirty.len() > 1,
        "long diagonal append damage should be split; dirty={dirty:?}"
    );
    assert!(
        dirty.iter().all(
            |rect| rect.width < full_tail_bounds.width && rect.height < full_tail_bounds.height
        ),
        "split damage should avoid the full tail AABB; dirty={dirty:?}, full={full_tail_bounds:?}"
    );
    assert_eq!(
        state.provisional_bounds(),
        Some(full_tail_bounds),
        "cleanup bounds should still cover the whole active stroke"
    );
}

#[test]
fn append_path_long_diagonal_release_splits_finished_path_damage() {
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::Pen)));
    let _ = state.take_dirty_regions();

    state.on_mouse_press(MouseButton::Left, 10, 10);
    let _ = state.take_dirty_regions();
    state.on_mouse_motion(900, 900);
    let _ = state.take_dirty_regions();

    state.on_mouse_release(MouseButton::Left, 900, 900);
    let dirty = state.take_dirty_regions();
    let thick = state.thickness_for_tool(Tool::Pen);
    let full_path_bounds = shape::bounding_box_for_points(&[(10, 10), (900, 900)], thick)
        .expect("long finished path should have bounds");

    assert_eq!(state.boards.active_frame().shapes.len(), 1);
    assert_eq!(state.provisional_bounds(), None);
    assert!(
        dirty.iter().all(
            |rect| rect.width < full_path_bounds.width && rect.height < full_path_bounds.height
        ),
        "release should not reintroduce the full path AABB; dirty={dirty:?}, full={full_path_bounds:?}"
    );
}

#[test]
fn first_stroke_onboarding_signal_keeps_release_damage_bounded() {
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::Pen)));
    state.update_screen_dimensions(1000, 1000);
    let _ = state.take_dirty_regions();

    state.on_mouse_press(MouseButton::Left, 10, 10);
    let _ = state.take_dirty_regions();
    state.on_mouse_motion(900, 900);
    let _ = state.take_dirty_regions();

    state.on_mouse_release(MouseButton::Left, 900, 900);
    let first_dirty = state.take_dirty_region_report();

    assert!(state.pending_onboarding_usage.first_stroke_done);
    assert_eq!(first_dirty.full_reason, None);
    assert!(
        first_dirty.regions.iter().all(|rect| {
            !(rect.x <= 0 && rect.y <= 0 && rect.width >= 1000 && rect.height >= 1000)
        }),
        "input onboarding usage should not force full-surface release damage; dirty={:?}",
        first_dirty.regions
    );
}

#[cfg(feature = "tablet-input")]
#[test]
fn pressure_preview_release_cleans_wide_preview_when_final_freehand_narrows() {
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::Pen)));
    assert!(state.set_thickness(2.0));
    state.update_screen_dimensions(1000, 1000);
    state.pending_onboarding_usage.first_stroke_done = true;
    state.style.pressure_variation_threshold = 1000.0;
    let _ = state.take_dirty_regions();

    state.on_mouse_press(MouseButton::Left, 10, 100);
    state.set_pressure_thickness_for_active_tool_with(&TextMeasurer::default(), 32.0);
    state.on_mouse_motion(900, 100);
    let wide_preview_bounds = state
        .provisional_bounds()
        .expect("wide pressure preview should track cleanup bounds");
    let wide_only_probe = Rect::new(450, wide_preview_bounds.y, 1, 1).unwrap();
    let final_bounds = shape::bounding_box_for_points(&[(10, 100), (900, 100)], 2.0)
        .expect("final freehand should have bounds");
    assert!(
        !test_rects_intersect(final_bounds, wide_only_probe),
        "test probe should be outside the final narrow stroke; final={final_bounds:?}, probe={wide_only_probe:?}"
    );
    let _ = state.take_dirty_regions();

    state.set_pressure_thickness_for_active_tool_with(&TextMeasurer::default(), 2.0);
    let _ = state.take_dirty_regions();
    state.on_mouse_release(MouseButton::Left, 900, 100);
    let dirty = state.take_dirty_regions();

    match &state.boards.active_frame().shapes[0].shape {
        Shape::Freehand { thick, .. } => assert_eq!(*thick, 2.0),
        other => panic!("expected final pressure samples to downgrade to Freehand, got {other:?}"),
    }
    assert_eq!(state.provisional_bounds(), None);
    assert!(
        dirty
            .iter()
            .any(|rect| test_rects_intersect(*rect, wide_only_probe)),
        "release should dirty pressure-preview pixels outside the final narrow path; dirty={dirty:?}, preview={wide_preview_bounds:?}, probe={wide_only_probe:?}"
    );
}

#[test]
fn append_path_limit_rejection_clears_provisional_damage() {
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::Pen)));
    state.boards.active_frame_mut().add_shape(Shape::Line {
        x1: 1,
        y1: 1,
        x2: 2,
        y2: 2,
        color: state.style.current_color,
        thick: state.style.current_thickness,
    });
    state.set_max_shapes_per_frame_for_test(1);
    let _ = state.take_dirty_regions();

    state.on_mouse_press(MouseButton::Left, 10, 10);
    let _ = state.take_dirty_regions();
    state.on_mouse_motion(900, 900);
    let provisional_bounds = state
        .provisional_bounds()
        .expect("active path preview should track cleanup bounds");
    let _ = state.take_dirty_regions();

    state.on_mouse_release(MouseButton::Left, 900, 900);
    let dirty = state.take_dirty_regions();

    assert_eq!(state.boards.active_frame().shapes.len(), 1);
    assert_eq!(state.provisional_bounds(), None);
    assert!(
        dirty
            .iter()
            .any(|rect| test_rects_intersect(*rect, provisional_bounds)),
        "rejected path should dirty the old preview bounds for cleanup; dirty={dirty:?}, provisional={provisional_bounds:?}"
    );
}

#[cfg(feature = "tablet-input")]
#[test]
fn pressure_sample_shrink_dirties_previous_full_provisional_bounds() {
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::Pen)));
    assert!(state.set_thickness(32.0));
    let _ = state.take_dirty_regions();

    state.on_mouse_press(MouseButton::Left, 10, 10);
    let old_full_bounds = state
        .provisional_bounds()
        .expect("initial pressure preview should have bounds");
    let old_only_probe = Rect::new(10, old_full_bounds.y, 1, 1).unwrap();
    let _ = state.take_dirty_regions();

    state.set_pressure_thickness_for_active_tool_with(&TextMeasurer::default(), 2.0);
    state.on_mouse_motion(30, 10);
    let dirty = state.take_dirty_regions();

    assert!(
        dirty
            .iter()
            .any(|rect| test_rects_intersect(*rect, old_only_probe)),
        "shrinking the first pressure sample should dirty old wide preview pixels; dirty={dirty:?}, old_full={old_full_bounds:?}, probe={old_only_probe:?}"
    );
}

#[test]
fn marker_size_increase_updates_accumulated_cleanup_bounds() {
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::Marker)));
    assert!(state.set_thickness(2.0));
    let _ = state.take_dirty_regions();

    state.on_mouse_press(MouseButton::Left, 10, 10);
    state.on_mouse_motion(20, 10);
    let _ = state.take_dirty_regions();

    assert!(state.set_thickness(32.0));
    let _ = state.take_dirty_regions();

    state.cancel_active_interaction_with(&TextMeasurer::default());
    let dirty = state.take_dirty_regions();
    let marker_width = (32.0f64 * 1.35).max(32.0 + 1.0);
    let expanded_bounds = shape::bounding_box_for_points(&[(10, 10), (20, 10)], marker_width)
        .expect("expanded marker preview should have bounds");
    let expanded_only_probe = Rect::new(10, expanded_bounds.y, 1, 1).unwrap();

    assert!(
        dirty
            .iter()
            .any(|rect| test_rects_intersect(*rect, expanded_only_probe)),
        "cancel should dirty marker pixels exposed by a mid-stroke size increase; dirty={dirty:?}, expanded={expanded_bounds:?}, probe={expanded_only_probe:?}"
    );
    assert_eq!(state.provisional_bounds(), None);
}

#[test]
fn eraser_size_increase_updates_accumulated_cleanup_bounds() {
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::Eraser)));
    assert!(state.set_eraser_size(2.0));
    let _ = state.take_dirty_regions();

    state.on_mouse_press(MouseButton::Left, 10, 10);
    state.on_mouse_motion(20, 10);
    let _ = state.take_dirty_regions();

    assert!(state.set_eraser_size(32.0));
    let _ = state.take_dirty_regions();

    state.cancel_active_interaction_with(&TextMeasurer::default());
    let dirty = state.take_dirty_regions();
    let expanded_bounds = shape::bounding_box_for_eraser(&[(10, 10), (20, 10)], 32.0)
        .expect("expanded eraser preview should have bounds");
    let expanded_only_probe = Rect::new(10, expanded_bounds.y, 1, 1).unwrap();

    assert!(
        dirty
            .iter()
            .any(|rect| test_rects_intersect(*rect, expanded_only_probe)),
        "cancel should dirty eraser pixels exposed by a mid-stroke size increase; dirty={dirty:?}, expanded={expanded_bounds:?}, probe={expanded_only_probe:?}"
    );
    assert_eq!(state.provisional_bounds(), None);
}

#[test]
fn cancel_active_path_dirties_full_accumulated_provisional_bounds() {
    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::Pen)));
    let _ = state.take_dirty_regions();

    state.on_mouse_press(MouseButton::Left, 10, 10);
    state.on_mouse_motion(20, 10);
    state.on_mouse_motion(30, 10);
    let _ = state.take_dirty_regions();

    state.cancel_active_interaction_with(&TextMeasurer::default());
    let dirty = state.take_dirty_regions();
    let thick = state.thickness_for_tool(Tool::Pen);
    let full_bounds = shape::bounding_box_for_points(&[(10, 10), (30, 10)], thick)
        .expect("full provisional stroke should have bounds");

    assert!(
        dirty
            .iter()
            .any(|rect| test_rects_intersect(*rect, full_bounds)),
        "cancel should dirty the full active stroke bounds; dirty={dirty:?}, full={full_bounds:?}"
    );
    assert_eq!(state.provisional_bounds(), None);
}

#[test]
fn freeform_polygon_freezes_style_on_first_click() {
    let test_text_measurer = TextMeasurer::default();

    let mut state = create_test_input_state();
    assert!(state.set_tool_override(Some(Tool::FreeformPolygon)));
    let original = state.style.current_color;
    let changed = Color {
        r: 0.0,
        g: 0.0,
        b: 1.0,
        a: 1.0,
    };

    state.on_mouse_press(MouseButton::Left, 0, 0);
    assert!(state.set_color(changed));
    state.on_mouse_press(MouseButton::Left, 20, 0);
    state.on_mouse_press(MouseButton::Left, 20, 20);
    state.finish_building_polygon_with_measurer(&test_text_measurer);

    match &state.boards.active_frame().shapes[0].shape {
        Shape::Polygon { color, .. } => assert_eq!(*color, original),
        other => panic!("expected freeform polygon, got {other:?}"),
    }
}

#[test]
fn custom_drag_bindings_remap_default_and_modifier_tools() {
    let mut state = create_test_input_state();
    assert!(state.set_drag_tool_bindings(left_drag_bindings(
        Tool::Arrow,
        Tool::Eraser,
        Tool::Pen,
        Tool::Rect,
        Tool::Ellipse,
    )));

    assert_eq!(state.active_tool(), Tool::Arrow);
    assert!(state.set_tool_override(Some(Tool::Arrow)));
    assert_eq!(state.active_tool(), Tool::Arrow);

    state.modifiers.ctrl = true;
    assert_eq!(state.active_tool(), Tool::Pen);

    state.modifiers.ctrl = false;
    state.modifiers.shift = true;
    assert_eq!(state.active_tool(), Tool::Eraser);

    state.modifiers.ctrl = true;
    assert_eq!(state.active_tool(), Tool::Rect);
}

#[test]
fn blur_drag_requests_frozen_capture_on_press() {
    let mut state = create_test_input_state();
    assert!(state.set_drag_tool_bindings(left_drag_bindings(
        Tool::Blur,
        Tool::Line,
        Tool::Rect,
        Tool::Arrow,
        Tool::Ellipse,
    )));

    state.on_mouse_press(MouseButton::Left, 12, 14);

    assert!(state.take_pending_frozen_toggle());
    assert!(matches!(
        state.state,
        DrawingState::Drawing {
            tool: Tool::Blur,
            ..
        }
    ));
}

#[test]
fn black_out_drag_does_not_request_frozen_capture_on_press() {
    let mut state = create_test_input_state();
    assert!(state.set_blur_style(BlurStyle::BlackOut));
    assert!(state.set_drag_tool_bindings(left_drag_bindings(
        Tool::Blur,
        Tool::Line,
        Tool::Rect,
        Tool::Arrow,
        Tool::Ellipse,
    )));

    state.on_mouse_press(MouseButton::Left, 12, 14);

    assert!(!state.take_pending_frozen_toggle());
    assert!(matches!(
        state.state,
        DrawingState::Drawing {
            tool: Tool::Blur,
            ..
        }
    ));
}

#[test]
fn drag_mapped_highlight_reports_highlight_active() {
    let mut state = create_test_input_state();
    assert!(state.set_drag_tool_bindings(left_drag_bindings(
        Tool::Highlight,
        Tool::Line,
        Tool::Rect,
        Tool::Arrow,
        Tool::Ellipse,
    )));

    assert_eq!(state.active_tool(), Tool::Highlight);
    assert!(state.highlight_tool_active());

    state.modifiers.shift = true;
    assert_eq!(state.active_tool(), Tool::Line);
    assert!(!state.highlight_tool_active());
}

#[test]
fn right_button_drag_uses_configured_tool() {
    let mut state = create_test_input_state();
    let mut bindings = DragToolBindings::default();
    bindings.right.drag = DragBinding::from_tool(Tool::Line);
    assert!(state.set_drag_tool_bindings(bindings));

    state.on_mouse_press(MouseButton::Right, 10, 20);
    assert!(matches!(
        state.state,
        DrawingState::Drawing {
            tool: Tool::Line,
            ..
        }
    ));
    state.on_mouse_release(MouseButton::Right, 30, 40);

    assert_eq!(state.boards.active_frame().shapes.len(), 1);
    assert!(matches!(
        state.boards.active_frame().shapes[0].shape,
        Shape::Line { .. }
    ));
}

#[test]
fn configured_non_left_drag_closes_context_menu_before_drawing() {
    let mut state = create_test_input_state();
    let mut bindings = DragToolBindings::default();
    bindings.right.drag = DragBinding::from_tool(Tool::Pen);
    assert!(state.set_drag_tool_bindings(bindings));
    state.open_context_menu((0, 0), Vec::new(), ContextMenuKind::Canvas, None);

    state.on_mouse_press(MouseButton::Right, 300, 300);
    state.on_mouse_motion(320, 320);
    state.on_mouse_release(MouseButton::Right, 320, 320);

    assert!(!state.is_context_menu_open());
    assert!(matches!(state.state, DrawingState::Idle));
    assert!(state.boards.active_frame().shapes.is_empty());
}

#[test]
fn drag_binding_color_overrides_stroke_without_changing_current_color() {
    let mut state = create_test_input_state();
    let original_color = state.style.current_color;
    let blue = Color {
        r: 0.0,
        g: 0.0,
        b: 1.0,
        a: 1.0,
    };
    let mut bindings = DragToolBindings::default();
    bindings.right.drag = DragBinding::new(DragTool::Pen, Some(blue));
    assert!(state.set_drag_tool_bindings(bindings));

    state.on_mouse_press(MouseButton::Right, 0, 0);
    state.on_mouse_motion(10, 10);
    state.on_mouse_release(MouseButton::Right, 10, 10);

    assert_eq!(state.style.current_color, original_color);
    match &state.boards.active_frame().shapes[0].shape {
        Shape::Freehand { color, .. } => assert_eq!(*color, blue),
        other => panic!("expected freehand shape, got {other:?}"),
    }
}

#[test]
fn toggle_click_highlight_action_changes_state() {
    let test_text_measurer = TextMeasurer::default();
    let test_ui_engine = UiTextEngine::default();
    let test_text_resources = crate::input::state::InputTextResources {
        measurer: &test_text_measurer,
        ui_engine: &test_ui_engine,
    };

    let mut state = create_test_input_state();
    assert!(!state.click_highlight_enabled());

    state.handle_action_with_resources(test_text_resources, Action::ToggleClickHighlight);
    assert!(state.click_highlight_enabled());
    assert!(state.needs_redraw);

    state.needs_redraw = false;
    state.handle_action_with_resources(test_text_resources, Action::ToggleClickHighlight);
    assert!(!state.click_highlight_enabled());
    assert!(state.needs_redraw);
}

#[test]
fn toolbar_select_highlight_syncs_click_highlight_state() {
    let mut state = create_test_input_state();
    assert!(!state.highlight_tool_active());
    assert!(!state.click_highlight_enabled());

    assert!(state.apply_toolbar_event(ToolbarEvent::SelectTool(Tool::Highlight)));

    assert_eq!(state.tool_override(), Some(Tool::Highlight));
    assert!(state.highlight_tool_active());
    assert!(state.click_highlight_enabled());
}

#[test]
fn toolbar_select_highlight_sticks_when_highlight_is_active_via_modifier() {
    let mut state = create_test_input_state();
    let mut bindings = DragToolBindings::default();
    bindings.left.shift_drag = DragBinding::from_tool(Tool::Highlight);
    assert!(state.set_drag_tool_bindings(bindings));
    assert!(state.set_tool_override(Some(Tool::Pen)));

    state.on_key_press(Key::Shift);
    assert_eq!(state.active_tool(), Tool::Highlight);
    assert_eq!(state.tool_override(), Some(Tool::Pen));

    assert!(state.apply_toolbar_event(ToolbarEvent::SelectTool(Tool::Highlight)));
    state.on_key_release(Key::Shift);

    assert_eq!(state.tool_override(), Some(Tool::Highlight));
    assert_eq!(state.active_tool(), Tool::Highlight);
    assert!(state.click_highlight_enabled());
}

#[test]
fn highlight_tool_prevents_drawing() {
    let test_text_measurer = TextMeasurer::default();
    let test_ui_engine = UiTextEngine::default();
    let test_text_resources = crate::input::state::InputTextResources {
        measurer: &test_text_measurer,
        ui_engine: &test_ui_engine,
    };

    let mut state = create_test_input_state();
    assert_eq!(state.active_tool(), Tool::Pen);
    assert!(!state.highlight_tool_active());

    state.handle_action_with_resources(test_text_resources, Action::ToggleHighlightTool);
    assert!(state.highlight_tool_active());
    assert_eq!(state.active_tool(), Tool::Highlight);

    // Enable highlight effect to ensure no shapes are added while clicks happen
    state.handle_action_with_resources(test_text_resources, Action::ToggleClickHighlight);

    let initial_shapes = state.boards.active_frame().shapes.len();
    state.on_mouse_press(MouseButton::Left, 10, 10);
    state.on_mouse_release(MouseButton::Left, 20, 20);
    assert_eq!(state.boards.active_frame().shapes.len(), initial_shapes);
    assert!(matches!(state.state, DrawingState::Idle));

    // Toggle highlight tool off and ensure pen drawing resumes
    state.handle_action_with_resources(test_text_resources, Action::ToggleHighlightTool);
    assert!(!state.highlight_tool_active());
    state.on_mouse_press(MouseButton::Left, 0, 0);
    state.on_mouse_release(MouseButton::Left, 5, 5);
    assert_eq!(state.boards.active_frame().shapes.len(), initial_shapes + 1);
}

#[test]
fn sync_highlight_color_marks_dirty_when_pen_color_changes() {
    let mut state = create_test_input_state();
    state.needs_redraw = false;
    state.style.tool_settings.pen.color = Color {
        r: 0.25,
        g: 0.5,
        b: 0.75,
        a: 1.0,
    };
    state.sync_highlight_color();
    assert!(state.needs_redraw);
}

#[test]
fn provisional_shape_readout_reports_rect_and_ellipse_logical_extents() {
    let mut state = create_test_input_state();

    for tool in [Tool::Rect, Tool::Ellipse] {
        state.state = DrawingState::Drawing {
            tool,
            start_x: 140,
            start_y: 95,
            points: Vec::new(),
            point_thicknesses: Vec::new(),
        };

        assert_eq!(
            state.provisional_shape_readout(20, 175),
            Some(ShapeReadout::size(120, 80))
        );
    }

    state.state = DrawingState::Drawing {
        tool: Tool::Ellipse,
        start_x: 11,
        start_y: 15,
        points: Vec::new(),
        point_thicknesses: Vec::new(),
    };
    assert_eq!(
        state.provisional_shape_readout(0, 0),
        Some(ShapeReadout::size(10, 14))
    );

    state.state = DrawingState::Drawing {
        tool: Tool::Rect,
        start_x: 7,
        start_y: 9,
        points: Vec::new(),
        point_thicknesses: Vec::new(),
    };
    assert_eq!(
        state.provisional_shape_readout(7, 9),
        Some(ShapeReadout::size(0, 0))
    );
}

#[test]
fn provisional_shape_readout_excludes_freehand_and_non_size_badge_tools() {
    let mut state = create_test_input_state();

    // A single Shape Pen point is still ink, so it has no readout either.
    let tools_without_readout = Tool::ALL
        .into_iter()
        .filter(|tool| !matches!(tool, Tool::Rect | Tool::Ellipse));
    for tool in tools_without_readout {
        state.state = DrawingState::Drawing {
            tool,
            start_x: 10,
            start_y: 20,
            points: vec![(10.0, 20.0)],
            point_thicknesses: vec![2.0],
        };

        assert_eq!(state.provisional_shape_readout(40, 70), None, "{tool:?}");
    }

    state.state = DrawingState::Idle;
    assert_eq!(state.provisional_shape_readout(40, 70), None);
}

fn test_rects_intersect(a: Rect, b: Rect) -> bool {
    let a_right = a.x.saturating_add(a.width);
    let a_bottom = a.y.saturating_add(a.height);
    let b_right = b.x.saturating_add(b.width);
    let b_bottom = b.y.saturating_add(b.height);

    !(a.x >= b_right || a_right <= b.x || a.y >= b_bottom || a_bottom <= b.y)
}

#[cfg(feature = "tablet-input")]
#[test]
fn panned_pressure_stroke_release_has_bounded_screen_damage() {
    let mut state = create_test_input_state();
    state.update_screen_dimensions(800, 600);
    state.switch_board(BOARD_ID_BLACKBOARD);
    state.boards.active_frame_mut().set_view_offset(-62, 905);
    state.set_tool_override(Some(Tool::Pen));
    state.pending_onboarding_usage.first_stroke_done = true;
    let _ = state.take_dirty_regions();
    let measurer = TextMeasurer::default();

    state.on_mouse_press(MouseButton::Left, 60, 1005);
    for x in 61..=360 {
        let thickness = if x < 180 { 4.0 } else { 10.0 };
        state.set_pressure_thickness_for_active_tool_with(&measurer, thickness);
        state.on_mouse_motion(x, 1005);
    }
    let _ = state.take_dirty_regions();
    state.on_mouse_release(MouseButton::Left, 360, 1005);

    assert!(matches!(
        state.boards.active_frame().shapes[0].shape,
        Shape::FreehandPressure { .. }
    ));
    assert!(state.dirty_tracker.has_only_screen_regions());
    let damage = state.take_dirty_region_report();
    assert_eq!(damage.full_reason, None);
    assert!(damage.regions.len() <= 2);
    for x in [122, 422] {
        assert!(damage.regions.iter().any(|rect| rect.contains(x, 100)));
    }
}
