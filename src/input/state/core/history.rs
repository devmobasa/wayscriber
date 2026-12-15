use super::base::InputState;
use crate::draw::frame::UndoAction;
use crate::draw::{Frame, TextMeasurer};
use crate::util::Rect;

impl InputState {
    /// Applies side effects after an undoable action mutates the frame.
    pub fn apply_action_side_effects(&mut self, action: &UndoAction) {
        let measurer = TextMeasurer::default();
        self.apply_action_side_effects_with(&measurer, action);
    }

    pub fn apply_action_side_effects_with(&mut self, measurer: &TextMeasurer, action: &UndoAction) {
        self.invalidate_hit_cache_from_action(measurer, action);
        self.mark_dirty_from_action(measurer, action);
        self.clear_selection_with(measurer);
        self.needs_redraw = true;
        self.mark_session_dirty();
    }

    /// Runs one undo or redo step on the active frame and applies its side
    /// effects. Returns whether there was a step to run.
    ///
    /// The step clears the selection, so the selection chrome is measured
    /// first: the step may already have moved or removed the shapes the halo
    /// and handles were drawn around.
    pub(in crate::input::state) fn step_history_with(
        &mut self,
        measurer: &TextMeasurer,
        step: impl FnOnce(&mut Frame) -> Option<UndoAction>,
    ) -> bool {
        // A live slider drag holds snapshots from before it began; it has to
        // land as its own entry before history moves past it.
        self.finish_properties_slider_drag_with(measurer);
        let selection_chrome = self.selection_chrome_damage_with(measurer);
        let Some(action) = step(self.boards.active_frame_mut()) else {
            return false;
        };

        self.mark_selection_chrome_damage(selection_chrome);
        self.apply_action_side_effects_with(measurer, &action);
        // A recognition chip advertises this undo; once history moves it no
        // longer describes the canvas.
        self.clear_recognition_chip();
        true
    }

    fn mark_dirty_from_action(&mut self, measurer: &TextMeasurer, action: &UndoAction) {
        if self.is_properties_panel_open() {
            self.properties.mark_needs_refresh();
        }
        match action {
            UndoAction::Create { shapes } | UndoAction::Delete { shapes } => {
                for (_, shape) in shapes {
                    self.mark_history_bounds(shape.shape.bounding_box_with(measurer));
                }
            }
            UndoAction::Modify {
                before,
                after,
                shape_id,
                ..
            } => {
                self.mark_history_bounds(before.shape.bounding_box_with(measurer));
                self.mark_history_bounds(after.shape.bounding_box_with(measurer));
                self.invalidate_hit_cache_for_with(measurer, *shape_id);
            }
            UndoAction::ModifyImageBounds {
                shape_id,
                before,
                after,
            } => {
                self.mark_history_bounds(before.bounding_box());
                self.mark_history_bounds(after.bounding_box());
                self.invalidate_hit_cache_for_with(measurer, *shape_id);
            }
            UndoAction::Reorder { shape_id, .. } => {
                if let Some(shape) = self.boards.active_frame().shape(*shape_id) {
                    self.mark_history_bounds(shape.shape.bounding_box_with(measurer));
                    self.invalidate_hit_cache_for_with(measurer, *shape_id);
                }
            }
            UndoAction::Compound { actions } => {
                for action in actions {
                    self.mark_dirty_from_action(measurer, action);
                }
            }
        }
    }

    fn mark_history_bounds(&mut self, bounds: Option<Rect>) {
        if bounds.is_some() {
            self.mark_selection_dirty_region(bounds);
        } else {
            self.dirty_tracker.mark_full();
        }
    }

    fn invalidate_hit_cache_from_action(&mut self, measurer: &TextMeasurer, action: &UndoAction) {
        match action {
            UndoAction::Create { shapes } | UndoAction::Delete { shapes } => {
                for (_, shape) in shapes {
                    self.invalidate_hit_cache_for_with(measurer, shape.id);
                }
            }
            UndoAction::Modify { shape_id, .. }
            | UndoAction::ModifyImageBounds { shape_id, .. } => {
                self.invalidate_hit_cache_for_with(measurer, *shape_id);
            }
            UndoAction::Reorder { shape_id, .. } => {
                self.invalidate_hit_cache_for_with(measurer, *shape_id);
            }
            UndoAction::Compound { actions } => {
                for action in actions {
                    self.invalidate_hit_cache_from_action(measurer, action);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::input::BOARD_ID_BLACKBOARD;
    use crate::input::state::test_support;

    use super::*;
    use crate::draw::frame::ShapeSnapshot;
    use crate::draw::{Color, Shape};

    fn make_state() -> InputState {
        let mut state = test_support::make_test_input_state();
        state.update_screen_dimensions(200, 120);
        let _ = state.take_dirty_regions();
        state
    }

    fn rect(x: i32, y: i32) -> Shape {
        Shape::Rect {
            x,
            y,
            w: 10,
            h: 12,
            fill: false,
            fill_color: None,
            color: Color {
                r: 0.2,
                g: 0.4,
                b: 0.8,
                a: 1.0,
            },
            thick: 2.0,
        }
    }

    #[test]
    fn undo_and_redo_on_a_panned_board_track_screen_damage() {
        let mut state = make_state();
        state.switch_board(BOARD_ID_BLACKBOARD);
        state.boards.active_frame_mut().set_view_offset(-62, 905);
        let frame = state.boards.active_frame_mut();
        let id = frame.add_shape(rect(40, 930));
        let shape = frame
            .shape(id)
            .expect("test shape was just created")
            .clone();
        frame.push_undo_action(
            UndoAction::Create {
                shapes: vec![(0, shape)],
            },
            100,
        );
        let _ = state.take_dirty_regions();
        let measurer = TextMeasurer::default();

        for (step, exists) in [
            (
                Frame::undo_last as fn(&mut Frame) -> Option<UndoAction>,
                false,
            ),
            (Frame::redo_last, true),
        ] {
            assert!(state.step_history_with(&measurer, step));
            assert_eq!(state.boards.active_frame().shape(id).is_some(), exists);
            assert!(state.dirty_tracker.has_only_screen_regions());
            let damage = state.take_dirty_region_report();
            assert_eq!(damage.full_reason, None);
            assert!(damage.regions.iter().any(|rect| rect.contains(107, 30)));
            assert!(
                damage
                    .regions
                    .iter()
                    .all(|rect| rect.width < 100 && rect.height < 60)
            );
        }
    }

    #[test]
    fn apply_action_side_effects_clears_selection_and_sets_redraw_flags() {
        let mut state = make_state();
        let shape_id = state.boards.active_frame_mut().add_shape(rect(10, 20));
        let drawn = state
            .boards
            .active_frame()
            .shape(shape_id)
            .expect("shape")
            .clone();
        state.set_selection(vec![shape_id]);
        let _ = state.take_dirty_regions();
        state.needs_redraw = false;
        state.clear_session_dirty();

        state.apply_action_side_effects(&UndoAction::Create {
            shapes: vec![(0, drawn)],
        });

        assert!(state.selected_shape_ids().is_empty());
        assert!(state.needs_redraw);
        assert!(state.is_session_dirty());
        assert!(!state.take_dirty_regions().is_empty());
    }

    #[test]
    fn apply_action_side_effects_closes_properties_panel_after_modify() {
        let route_measurer = TextMeasurer::default();
        let mut state = make_state();
        let shape_id = state.boards.active_frame_mut().add_shape(rect(10, 20));
        state.set_selection(vec![shape_id]);
        assert!(state.show_properties_panel_with(&route_measurer));
        assert!(state.is_properties_panel_open());
        let _ = state.take_dirty_regions();

        state.apply_action_side_effects(&UndoAction::Modify {
            shape_id,
            before: ShapeSnapshot {
                shape: rect(10, 20),
                locked: false,
            },
            after: ShapeSnapshot {
                shape: rect(30, 40),
                locked: false,
            },
        });

        assert!(!state.is_properties_panel_open());
        assert!(state.selected_shape_ids().is_empty());
        assert!(state.needs_redraw);
        assert!(!state.take_dirty_regions().is_empty());
    }

    #[test]
    fn apply_action_side_effects_marks_dirty_for_reorder_when_shape_still_exists() {
        let mut state = make_state();
        let shape_id = state.boards.active_frame_mut().add_shape(rect(5, 5));
        let _ = state.take_dirty_regions();
        state.needs_redraw = false;

        state.apply_action_side_effects(&UndoAction::Reorder {
            shape_id,
            from: 0,
            to: 1,
        });

        assert!(state.needs_redraw);
        assert!(!state.take_dirty_regions().is_empty());
    }

    #[test]
    fn apply_action_side_effects_marks_dirty_for_compound_actions() {
        let mut state = make_state();
        let first_id = state.boards.active_frame_mut().add_shape(rect(0, 0));
        let second_id = state.boards.active_frame_mut().add_shape(rect(40, 40));
        let first = state
            .boards
            .active_frame()
            .shape(first_id)
            .expect("first shape")
            .clone();
        let second = state
            .boards
            .active_frame()
            .shape(second_id)
            .expect("second shape")
            .clone();
        let _ = state.take_dirty_regions();

        state.apply_action_side_effects(&UndoAction::Compound {
            actions: vec![
                UndoAction::Create {
                    shapes: vec![(0, first)],
                },
                UndoAction::Delete {
                    shapes: vec![(1, second)],
                },
            ],
        });

        assert!(state.is_session_dirty());
        assert!(!state.take_dirty_regions().is_empty());
    }
}
