// Feeds pointer events (motion/buttons/scroll) into the drawing state to keep the canvas reactive.
use log::debug;
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use wayland_client::protocol::wl_pointer;
use wayland_client::{Connection, QueueHandle};

use crate::backend::wayland::state::{debug_toolbar_drag_logging_enabled, surface_id};

use super::super::state::WaylandState;
use super::route::InputSurface;

mod axis;
mod cursor;
mod enter_leave;
mod motion;
mod press;
mod release;

#[cfg(test)]
mod tests;

impl PointerHandler for WaylandState {
    fn pointer_frame(
        &mut self,
        conn: &Connection,
        qh: &QueueHandle<Self>,
        pointer: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            if self.wheel_replay.takes_echo(&event.kind) {
                continue;
            }
            let routed = self.route_input(&event.surface, event.position);
            if self.light_output_session_pending() {
                match event.kind {
                    // Focus and hover must survive the load. Releases still
                    // finish source contacts so they cannot hold off its save.
                    PointerEventKind::Enter { .. }
                    | PointerEventKind::Leave { .. }
                    | PointerEventKind::Release { .. } => {}
                    PointerEventKind::Motion { .. } => {
                        if let Some((x, y)) = routed.screen {
                            self.pointer
                                .set_position((x.round() as i32, y.round() as i32));
                        }
                        // Track the cursor without sending motion to a drawing
                        // interaction that still belongs to the source session.
                        continue;
                    }
                    _ => continue,
                }
            }

            if debug_toolbar_drag_logging_enabled() {
                debug!(
                    "pointer {:?}: seat={:?}, surface={}, on_toolbar={}, inline_active={}, pos=({:.1}, {:.1}), drag_active={}, toolbar_dragging={}, pointer_over_toolbar={}",
                    event.kind,
                    self.focus.current_seat_id(),
                    surface_id(&event.surface),
                    routed.surface == InputSurface::Toolbar,
                    routed.inline_toolbars,
                    event.position.0,
                    event.position.1,
                    self.toolbar_drag.is_moving(),
                    self.toolbar_drag.item_dragging(),
                    self.toolbar_chrome.pointer_over_toolbar()
                );
            }
            match event.kind {
                PointerEventKind::Enter { .. } => {
                    self.handle_pointer_enter(conn, event, routed);
                }
                PointerEventKind::Leave { .. } => {
                    self.wheel_replay.pointer_left();
                    self.handle_pointer_leave(event, routed);
                }
                PointerEventKind::Motion { .. } => {
                    self.handle_pointer_motion(conn, event, routed);
                }
                PointerEventKind::Press { button, serial, .. } => {
                    self.focus.note_activation_serial(serial);
                    self.wheel_replay.button(button, true);
                    let modal_before = self.input_state.screen_modal_is_active();
                    self.handle_pointer_press(conn, qh, event, routed, button);
                    self.refresh_screen_modal_cursor(modal_before, routed, conn);
                }
                PointerEventKind::Release { button, .. } => {
                    self.wheel_replay.button(button, false);
                    let modal_before = self.input_state.screen_modal_is_active();
                    self.handle_pointer_release(conn, event, routed, button);
                    self.refresh_screen_modal_cursor(modal_before, routed, conn);
                }
                PointerEventKind::Axis { .. } => {
                    self.handle_pointer_axis(conn, qh, pointer, event, routed);
                }
            }
        }
    }
}
