use log::{debug, warn};
use smithay_client_toolkit::compositor::Region;
use smithay_client_toolkit::seat::pointer::{
    AxisScroll, PointerData, PointerEvent, PointerEventKind,
};
use wayland_client::Proxy;
use wayland_client::protocol::wl_pointer::{Axis, WlPointer};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, QueueHandle};
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

use super::WaylandState;

/// `[ui] scroll_passthrough`: wheel frames replayed through a wlr virtual
/// pointer to the window under the overlay.
pub(in crate::backend::wayland) struct WheelReplay {
    manager: Option<ZwlrVirtualPointerManagerV1>,
    pointer: Option<(WlSeat, ZwlrVirtualPointerV1)>,
    /// Set by a replay, cleared by the overlay's re-enter that the replay ends
    /// with. A wheel frame arriving while it is set is the replay itself.
    in_flight: bool,
    echo_warned: bool,
}

impl WheelReplay {
    pub(in crate::backend::wayland) fn new(
        manager: Option<ZwlrVirtualPointerManagerV1>,
        enabled: bool,
    ) -> Self {
        if enabled && manager.is_none() {
            warn!(
                "ui.scroll_passthrough is on, but the compositor has no zwlr_virtual_pointer_manager_v1; the wheel stays with wayscriber"
            );
        }
        Self {
            manager,
            pointer: None,
            in_flight: false,
            echo_warned: false,
        }
    }

    pub(in crate::backend::wayland) fn available(&self) -> bool {
        self.manager.is_some()
    }

    pub(in crate::backend::wayland) fn pointer_entered(&mut self) {
        self.in_flight = false;
    }

    fn pointer_for(
        &mut self,
        seat: &WlSeat,
        qh: &QueueHandle<WaylandState>,
    ) -> &ZwlrVirtualPointerV1 {
        if self
            .pointer
            .as_ref()
            .is_some_and(|(owner, _)| owner != seat)
        {
            let (_, stale) = self.pointer.take().expect("checked above");
            stale.destroy();
        }
        let manager = self
            .manager
            .as_ref()
            .expect("the canvas wheel route replays only when the manager is bound");
        &self
            .pointer
            .get_or_insert_with(|| {
                (
                    seat.clone(),
                    manager.create_virtual_pointer(Some(seat), qh, ()),
                )
            })
            .1
    }
}

/// A frame's notches as `axis_discrete` steps. The virtual pointer has no
/// value120, so a partial high-resolution notch goes as continuous motion only.
fn whole_notches(scroll: AxisScroll) -> i32 {
    if scroll.value120 == 0 {
        scroll.discrete
    } else if scroll.value120 % 120 == 0 {
        scroll.value120 / 120
    } else {
        0
    }
}

fn send_axis_motion(pointer: &ZwlrVirtualPointerV1, time: u32, axis: Axis, scroll: AxisScroll) {
    let notches = whole_notches(scroll);
    // wlroots adds `axis` and `axis_discrete` deltas together, so one of them.
    if notches != 0 {
        pointer.axis_discrete(time, axis, scroll.absolute, notches);
    } else if scroll.absolute != 0.0 {
        pointer.axis(time, axis, scroll.absolute);
    }
}

impl WaylandState {
    /// Sends the wheel frame of `event` to the window below its surface.
    ///
    /// The overlay's input region is emptied, the virtual pointer re-picks
    /// focus with a zero motion, the frame is replayed, and region and focus
    /// are restored, all in one write. The compositor dispatches every request
    /// of one read before it routes the next physical event, so no button can
    /// reach the window below while the region is empty.
    pub(in crate::backend::wayland) fn replay_wheel_below(
        &mut self,
        conn: &Connection,
        qh: &QueueHandle<Self>,
        wheel_pointer: &WlPointer,
        event: &PointerEvent,
    ) {
        let PointerEventKind::Axis {
            time,
            horizontal,
            vertical,
            source,
        } = event.kind
        else {
            unreachable!("only the axis handler replays wheel frames");
        };
        let surface = &event.surface;
        if self.wheel_replay.in_flight {
            self.wheel_replay.in_flight = false;
            debug!("ui.scroll_passthrough: replayed wheel frame came back");
            if !self.wheel_replay.echo_warned {
                self.wheel_replay.echo_warned = true;
                warn!(
                    "ui.scroll_passthrough: a replayed wheel frame came back to the overlay and was dropped: a button went down first, or the compositor keeps pointer focus on a surface with an empty input region"
                );
            }
            return;
        }
        // The region is restored to accept input below, which would undo a
        // click-through that started while this frame was queued.
        if self.overlay_passthrough_requested() {
            return;
        }
        let seat = wheel_pointer
            .data::<PointerData>()
            .expect("SCTK creates every wl_pointer with PointerData")
            .seat()
            .clone();
        // The batch must start on an empty buffer: a flush forced in its middle
        // would split it across reads and let a button in between.
        if let Err(err) = conn.flush() {
            warn!("ui.scroll_passthrough: wheel frame dropped, connection did not flush: {err}");
            return;
        }
        let empty = Region::new(self.protocol.compositor())
            .expect("wl_compositor is bound for the lifetime of the overlay");
        let pointer = self.wheel_replay.pointer_for(&seat, qh);

        surface.set_input_region(Some(empty.wl_region()));
        surface.commit();
        pointer.motion(time, 0.0, 0.0);
        pointer.frame();

        if let Some(source) = source {
            pointer.axis_source(source);
        }
        send_axis_motion(pointer, time, Axis::VerticalScroll, vertical);
        send_axis_motion(pointer, time, Axis::HorizontalScroll, horizontal);
        pointer.frame();
        // wlroots zeroes an axis's pending delta on `axis_stop`, so the stop
        // gets a frame of its own.
        if vertical.stop || horizontal.stop {
            if let Some(source) = source {
                pointer.axis_source(source);
            }
            if vertical.stop {
                pointer.axis_stop(time, Axis::VerticalScroll);
            }
            if horizontal.stop {
                pointer.axis_stop(time, Axis::HorizontalScroll);
            }
            pointer.frame();
        }

        surface.set_input_region(None);
        surface.commit();
        pointer.motion(time, 0.0, 0.0);
        pointer.frame();
        self.wheel_replay.in_flight = true;

        // A failed flush here is retried by the event loop's own flush, which
        // reports a dead connection.
        if let Err(err) = conn.flush() {
            debug!("ui.scroll_passthrough: deferred flush: {err}");
        }
    }
}
