use std::time::{Duration, Instant};

use super::runtime::{UiDamageHistory, UiEffect};
use super::{RenderOutcome, force_full_damage_on_failure, render_acquired_frame};
use crate::backend::wayland::handlers::test_support::HandlerFixture;
use crate::backend::wayland::state::FullDamageReason;
use crate::backend::wayland::state::buffer_damage::BufferDamageTracker;
use crate::backend::wayland::state::ui_animation::UiAnimationClock;
use crate::config::Config;
use crate::input::state::test_support::make_test_input_state;
use crate::input::{EraserMode, InputState, MouseButton, Tool};
use crate::util::Rect;

struct FrameOwners {
    input: InputState,
    history: UiDamageHistory,
    clock: UiAnimationClock,
    now: Instant,
    previous: Rect,
    current: Rect,
    damage: Vec<Rect>,
    stages: Vec<&'static str>,
}

impl FrameOwners {
    fn new() -> Self {
        let mut input = make_test_input_state();
        input.update_screen_dimensions(800, 600);
        input.take_dirty_region_report();
        input.mark_selection_dirty_region(Rect::new(100, 100, 20, 20));
        let previous = Rect::new(20, 20, 10, 10).expect("old effect bounds");
        let current = Rect::new(60, 20, 10, 10).expect("new effect bounds");
        let mut history = UiDamageHistory::default();
        history.roll(UiEffect::ToolPreview, Some(previous), &mut Vec::new());
        let now = Instant::now();
        let mut clock = UiAnimationClock::from_fps(20);
        clock.schedule(now, true);
        Self {
            input,
            history,
            clock,
            now,
            previous,
            current,
            damage: Vec::new(),
            stages: Vec::new(),
        }
    }

    fn attempt(
        &mut self,
        acquired: Option<u8>,
        paint_result: anyhow::Result<()>,
        keep_rendering: bool,
    ) -> anyhow::Result<RenderOutcome> {
        // Exercise the production acquisition gate with real mutable owners.
        // The continuation stands in for preparation, painting and submission;
        // a busy acquisition must not enter any part of it.
        render_acquired_frame(acquired, |slot| {
            assert_eq!(slot, 7);
            self.stages.push("prepare");
            self.clock
                .schedule(self.now + Duration::from_millis(10), true);
            self.damage = self.input.take_dirty_region_report().regions;
            self.history
                .roll(UiEffect::ToolPreview, Some(self.current), &mut self.damage);
            self.stages.push("paint");
            paint_result?;
            self.stages.push("submit");
            Ok(keep_rendering)
        })
    }

    fn assert_prepared(&mut self) {
        assert!(self.input.take_dirty_region_report().regions.is_empty());
        assert_eq!(
            self.history.previous(UiEffect::ToolPreview),
            Some(self.current)
        );
        assert_eq!(
            self.clock.timeout(self.now),
            Some(Duration::from_millis(60))
        );
        assert!(self.damage.contains(&self.previous));
        assert!(self.damage.contains(&self.current));
        assert!(
            self.damage.len() > 2,
            "input damage was drained into the frame"
        );
    }
}

#[test]
fn busy_acquisition_preserves_pending_input_effect_history_and_animation_deadline() {
    let mut owners = FrameOwners::new();

    let outcome = owners.attempt(None, Ok(()), true).expect("deferred frame");

    assert_eq!(outcome, RenderOutcome::BuffersInFlight);
    assert!(
        owners.stages.is_empty(),
        "preparation, paint and submit are deferred"
    );
    assert!(owners.damage.is_empty());
    assert!(!owners.input.take_dirty_region_report().regions.is_empty());
    assert_eq!(
        owners.history.previous(UiEffect::ToolPreview),
        Some(owners.previous)
    );
    assert_eq!(
        owners.clock.timeout(owners.now),
        Some(Duration::from_millis(50))
    );
}

#[test]
fn acquired_frame_runs_the_continuation_and_preserves_redraw_outcome() {
    for keep_rendering in [false, true] {
        let mut owners = FrameOwners::new();

        let outcome = owners
            .attempt(Some(7), Ok(()), keep_rendering)
            .expect("committed frame");

        assert_eq!(outcome, RenderOutcome::Committed { keep_rendering });
        assert_eq!(owners.stages, ["prepare", "paint", "submit"]);
        owners.assert_prepared();
    }
}

#[test]
fn paint_failure_retains_preparation_mutations_without_reporting_a_commit() {
    let mut owners = FrameOwners::new();

    let error = owners
        .attempt(Some(7), Err(anyhow::anyhow!("paint failed")), true)
        .expect_err("paint failure must propagate");

    assert_eq!(error.to_string(), "paint failed");
    assert_eq!(owners.stages, ["prepare", "paint"]);
    owners.assert_prepared();
}

const POOL_GENERATION: u64 = 1;
const POOL_SIZE: usize = 4096;

/// Two settled slots with one dirty rect pending, and slot 1 already drained by
/// the frame that is about to fail or succeed.
fn tracker_with_drained_slot(dirty: Rect) -> BufferDamageTracker {
    let mut tracker = BufferDamageTracker::new(2);
    for slot in [1, 2] {
        let _ = tracker.take_buffer_damage_report(slot, 800, 600, POOL_GENERATION, POOL_SIZE);
    }
    tracker.mark_rect(dirty);

    let drained = tracker.take_buffer_damage_report(1, 800, 600, POOL_GENERATION, POOL_SIZE);
    assert_eq!(drained.regions, [dirty]);
    tracker
}

#[test]
fn failed_frame_forces_full_damage_on_every_slot() {
    let dirty = Rect::new(10, 10, 20, 20).expect("dirty rect");
    let full = Rect::new(0, 0, 800, 600).expect("surface rect");
    let mut tracker = tracker_with_drained_slot(dirty);

    let result = force_full_damage_on_failure(
        &mut tracker,
        Err::<RenderOutcome, _>(anyhow::anyhow!("paint failed")),
    );

    assert_eq!(
        result.expect_err("failure propagates").to_string(),
        "paint failed"
    );
    for slot in [1, 2] {
        let report = tracker.take_buffer_damage_report(slot, 800, 600, POOL_GENERATION, POOL_SIZE);
        assert_eq!(report.regions, [full], "slot {slot}");
        assert_eq!(report.full_reason, Some(FullDamageReason::RenderFailed));
    }
}

#[test]
fn committed_frame_keeps_partial_damage() {
    let dirty = Rect::new(10, 10, 20, 20).expect("dirty rect");
    let mut tracker = tracker_with_drained_slot(dirty);
    let committed = RenderOutcome::Committed {
        keep_rendering: false,
    };

    let outcome = force_full_damage_on_failure(&mut tracker, Ok(committed));

    assert_eq!(outcome.expect("committed frame"), committed);
    let drained = tracker.take_buffer_damage_report(1, 800, 600, POOL_GENERATION, POOL_SIZE);
    assert!(drained.regions.is_empty());
    let lagging = tracker.take_buffer_damage_report(2, 800, 600, POOL_GENERATION, POOL_SIZE);
    assert_eq!(lagging.regions, [dirty]);
    assert_eq!(lagging.full_reason, None);
}

#[test]
fn eraser_brush_outline_eligibility_tracks_mode_tool_focus_and_drawing() {
    let mut fixture = HandlerFixture::new(Config::default());
    fixture.state.surface.update_dimensions(800, 600);
    fixture.state.focus.set_pointer_focused(true);

    assert!(
        !fixture.state.eraser_brush_outline_eligible(),
        "non-eraser tools never show the eraser outline"
    );

    assert!(
        fixture
            .state
            .input_state
            .set_tool_override(Some(Tool::Eraser))
    );
    let _ = fixture.state.input_state.set_eraser_mode(EraserMode::Brush);
    assert!(
        fixture.state.eraser_brush_outline_eligible(),
        "focused brush eraser shows the outline while hovering"
    );

    assert!(
        fixture
            .state
            .input_state
            .set_eraser_mode(EraserMode::Stroke)
    );
    assert!(
        !fixture.state.eraser_brush_outline_eligible(),
        "stroke eraser uses stroke-highlight halos instead of the brush outline"
    );

    assert!(fixture.state.input_state.set_eraser_mode(EraserMode::Brush));
    fixture.state.toolbar_chrome.set_pointer_over_toolbar(true);
    assert!(
        !fixture.state.eraser_brush_outline_eligible(),
        "hovering over the toolbar hides the canvas brush outline"
    );

    fixture.state.toolbar_chrome.set_pointer_over_toolbar(false);
    fixture.state.input_state.open_color_picker_popup();
    assert!(
        !fixture.state.eraser_brush_outline_eligible(),
        "open popups suppress the brush outline"
    );
    fixture.state.input_state.close_color_picker_popup(true);

    fixture.state.focus.set_pointer_focused(false);
    assert!(!fixture.state.eraser_brush_outline_eligible());

    fixture
        .state
        .input_state
        .on_mouse_press(MouseButton::Left, 200, 200);
    assert!(
        fixture.state.eraser_brush_outline_eligible(),
        "an active brush eraser drag keeps the outline visible"
    );

    fixture.state.input_state.toggle_help_overlay();
    assert!(
        !fixture.state.eraser_brush_outline_eligible(),
        "help hides the outline even when opened during a brush drag"
    );

    fixture.state.input_state.close_help_overlay();
    assert!(
        fixture.state.eraser_brush_outline_eligible(),
        "closing help reveals the outline for the ongoing drag"
    );
}

#[test]
fn eraser_brush_outline_motion_requests_targeted_redraw_when_tool_preview_is_off() {
    let mut fixture = HandlerFixture::new(Config::default());
    fixture.state.surface.update_dimensions(800, 600);
    fixture.state.focus.set_pointer_focused(true);
    fixture.state.input_state.ui_visibility.show_tool_preview = false;
    assert!(
        fixture
            .state
            .input_state
            .set_tool_override(Some(Tool::Eraser))
    );
    let _ = fixture.state.input_state.set_eraser_mode(EraserMode::Brush);
    fixture.state.input_state.take_dirty_region_report();
    fixture.state.input_state.needs_redraw = false;

    fixture
        .state
        .mark_mouse_cursor_chrome_dirty((100, 100), (220, 180));

    assert!(fixture.state.input_state.needs_redraw);
    let report = fixture.state.input_state.take_dirty_region_report();
    assert_eq!(report.full_reason, None);
    assert_eq!(report.regions.len(), 2);
}
