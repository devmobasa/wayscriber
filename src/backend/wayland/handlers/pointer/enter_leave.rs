use log::debug;
use smithay_client_toolkit::seat::pointer::PointerEvent;
use wayland_client::Connection;

use crate::input::{EraserMode, Tool};

use super::super::route::{InputSurface, RoutedInput};
use crate::backend::wayland::state::WaylandState;
use crate::input::state::RegionInputSource;

impl WaylandState {
    pub(super) fn handle_pointer_enter(
        &mut self,
        conn: &Connection,
        event: &PointerEvent,
        routed: RoutedInput,
    ) {
        self.wheel_replay.pointer_entered();
        if routed.surface == InputSurface::Foreign {
            return;
        }

        self.pointer.reconcile_contacts(
            &self.input_state,
            self.zoom.panning,
            self.toolbar_drag.is_moving() || self.toolbar_drag.item_dragging(),
        );
        let on_toolbar = routed.surface == InputSurface::Toolbar;
        let preview_was_eligible = self.mouse_tool_preview_eligible();
        let outline_was_eligible = self.eraser_brush_outline_eligible();
        debug!(
            "Pointer entered at ({}, {}), on_toolbar={}, is_move_dragging={}",
            event.position.0,
            event.position.1,
            on_toolbar,
            self.toolbar_drag.is_moving()
        );
        self.focus.set_pointer_focused(true);
        self.toolbar_chrome.set_pointer_over_toolbar(on_toolbar);
        if on_toolbar {
            if let Some((sx, sy)) = routed.screen {
                self.pointer.set_position((sx as i32, sy as i32));
                let (wx, wy) = self.zoomed_world_coords(sx, sy);
                self.input_state
                    .update_pointer_positions(sx as i32, sy as i32, wx, wy);
            } else {
                self.pointer
                    .set_position((event.position.0 as i32, event.position.1 as i32));
            }
            // Ensure pointer-driven visuals (e.g. eraser hover) update once on enter.
            self.input_state.needs_redraw = true;
        }
        if routed.surface == InputSurface::Canvas {
            self.pointer
                .set_position((event.position.0 as i32, event.position.1 as i32));
            let (wx, wy) = self.zoomed_world_coords(event.position.0, event.position.1);
            self.input_state.update_pointer_positions(
                event.position.0.round() as i32,
                event.position.1.round() as i32,
                wx,
                wy,
            );
            if self.input_state.active_tool() == Tool::Eraser {
                self.input_state.needs_redraw = true;
            }
            let (x, y) = self.input_state.pointer_position();
            self.input_state.update_status_hud_hover_from_pointer(x, y);
            self.input_state.update_zoom_chip_hover_from_pointer(x, y);
        } else {
            self.input_state.clear_chrome_hover();
        }
        self.update_pointer_cursor(on_toolbar, conn);
        if routed.inline_toolbars
            && routed.surface == InputSurface::Canvas
            && !self.pointer.contact_motion().skips_inline_strip()
        {
            self.inline_toolbar_motion(event.position);
        }
        if preview_was_eligible != self.mouse_tool_preview_eligible()
            || outline_was_eligible != self.eraser_brush_outline_eligible()
        {
            self.input_state.needs_redraw = true;
        }
    }

    pub(super) fn handle_pointer_leave(&mut self, event: &PointerEvent, routed: RoutedInput) {
        let on_toolbar = routed.surface == InputSurface::Toolbar;
        let preview_was_eligible = self.mouse_tool_preview_eligible();
        let outline_was_eligible = self.eraser_brush_outline_eligible();
        debug!(
            "Pointer left surface: on_toolbar={}, is_move_dragging={}",
            on_toolbar,
            self.toolbar_drag.is_moving()
        );
        self.focus.set_pointer_focused(false);
        // The pointer is gone, so no further wheel tick can extend the burst.
        self.input_state.flush_spotlight_magnification_gesture();
        self.toolbar_chrome.reset_wheels();
        self.spotlight.clear_wheel_idle_deadline();
        if routed.surface == InputSurface::Canvas {
            self.cancel_region_selection_from(RegionInputSource::Pointer);
        }
        if on_toolbar {
            self.toolbar_chrome.set_pointer_over_toolbar(false);
            self.toolbar.pointer_leave(&event.surface);
            // Don't clear drag state if we're in a move drag - the user may be
            // dragging the toolbar and their pointer left the toolbar surface.
            // The drag will continue on the main surface.
            if self.toolbar_drag.is_moving() {
                debug!("Preserving move drag state on toolbar leave");
            } else {
                debug!("Clearing toolbar drag state on leave");
                self.finish_toolbar_item_drag(false);
                self.toolbar_drag.set_item_dragging(false);
                self.cancel_toolbar_move_drag();
            }
            self.toolbar.mark_dirty();
            // Ensure pointer-driven visuals (e.g. eraser hover) update once on leave.
            self.input_state.needs_redraw = true;
        }
        if routed.surface == InputSurface::Canvas
            && self.input_state.style.eraser_mode == EraserMode::Stroke
            && self.input_state.active_tool() == Tool::Eraser
        {
            self.input_state.needs_redraw = true;
        }
        if routed.inline_toolbars {
            self.inline_toolbar_leave();
        }
        if (on_toolbar || routed.inline_toolbars) && !self.toolbar_drag.is_moving() {
            self.end_toolbar_move_drag();
        }
        if preview_was_eligible != self.mouse_tool_preview_eligible()
            || outline_was_eligible != self.eraser_brush_outline_eligible()
        {
            self.input_state.needs_redraw = true;
        }
        self.input_state.clear_chrome_hover();
        self.pointer.reset_cursor_on_enter();
    }
}
