use log::{debug, warn};
use smithay_client_toolkit::compositor::Region;
use smithay_client_toolkit::seat::pointer::{
    AxisScroll, PointerData, PointerEvent, PointerEventKind,
};
use wayland_client::Proxy;
use wayland_client::protocol::wl_pointer::{Axis, AxisSource, WlPointer};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, QueueHandle};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

use super::WaylandState;

/// The compositor's protocol for injecting pointer input.
pub(in crate::backend::wayland) enum PointerInjector {
    Wlr {
        manager: ZwlrVirtualPointerManagerV1,
        pointer: Option<(WlSeat, ZwlrVirtualPointerV1)>,
    },
    /// KWin: single seat, no axis source, stop or discrete steps.
    KwinFakeInput(OrgKdeKwinFakeInput),
}

/// `[ui] scroll_passthrough`: wheel frames replayed through an injected
/// pointer to the window under the overlay.
pub(in crate::backend::wayland) struct WheelReplay {
    injector: Option<PointerInjector>,
    /// The compositor keeps pointer focus on the overlay while one is held,
    /// so a replay would come straight back.
    held_buttons: Vec<u32>,
    /// A wlr virtual pointer keeps the client's timestamps, so a frame with
    /// this time is the last replay coming back, unless the overlay was left
    /// since, which a replay that reached the window below does.
    replayed_time: Option<u32>,
    echo_warned: bool,
}

impl WheelReplay {
    pub(in crate::backend::wayland) fn new(
        injector: Option<PointerInjector>,
        enabled: bool,
    ) -> Self {
        if enabled && injector.is_none() {
            warn!(
                "ui.scroll_passthrough is on, but the compositor offers neither zwlr_virtual_pointer_manager_v1 nor org_kde_kwin_fake_input; the wheel stays with wayscriber"
            );
        }
        Self {
            injector,
            held_buttons: Vec::new(),
            replayed_time: None,
            echo_warned: false,
        }
    }

    pub(in crate::backend::wayland) fn available(&self) -> bool {
        self.injector.is_some()
    }

    pub(in crate::backend::wayland) fn no_button_held(&self) -> bool {
        self.held_buttons.is_empty()
    }

    pub(in crate::backend::wayland) fn button(&mut self, button: u32, pressed: bool) {
        if pressed {
            self.held_buttons.push(button);
        } else {
            // A release whose press went to another client is not ours to track.
            self.held_buttons.retain(|held| *held != button);
        }
    }

    /// Button state is undefined after leave (`wl_pointer`).
    pub(in crate::backend::wayland) fn pointer_left(&mut self) {
        self.held_buttons.clear();
        self.replayed_time = None;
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

impl PointerInjector {
    fn wlr_pointer(
        manager: &ZwlrVirtualPointerManagerV1,
        pointer: &mut Option<(WlSeat, ZwlrVirtualPointerV1)>,
        seat: &WlSeat,
        qh: &QueueHandle<WaylandState>,
    ) -> ZwlrVirtualPointerV1 {
        if pointer.as_ref().is_some_and(|(owner, _)| owner != seat) {
            let (_, stale) = pointer.take().expect("checked above");
            stale.destroy();
        }
        pointer
            .get_or_insert_with(|| {
                (
                    seat.clone(),
                    manager.create_virtual_pointer(Some(seat), qh, ()),
                )
            })
            .1
            .clone()
    }

    fn motion(&mut self, seat: &WlSeat, qh: &QueueHandle<WaylandState>, time: u32, dx: f64) {
        match self {
            Self::Wlr { manager, pointer } => {
                let pointer = Self::wlr_pointer(manager, pointer, seat, qh);
                pointer.motion(time, dx, 0.0);
                pointer.frame();
            }
            Self::KwinFakeInput(fake) => fake.pointer_motion(dx, 0.0),
        }
    }

    fn scroll(
        &mut self,
        seat: &WlSeat,
        qh: &QueueHandle<WaylandState>,
        time: u32,
        source: Option<AxisSource>,
        vertical: AxisScroll,
        horizontal: AxisScroll,
    ) {
        let axes = [
            (Axis::VerticalScroll, vertical),
            (Axis::HorizontalScroll, horizontal),
        ];
        match self {
            Self::Wlr { manager, pointer } => {
                let pointer = Self::wlr_pointer(manager, pointer, seat, qh);
                if let Some(source) = source {
                    pointer.axis_source(source);
                }
                for (axis, scroll) in axes {
                    send_axis_motion(&pointer, time, axis, scroll);
                }
                pointer.frame();
                // wlroots zeroes an axis's pending delta on `axis_stop`, so the
                // stop gets a frame of its own.
                if vertical.stop || horizontal.stop {
                    if let Some(source) = source {
                        pointer.axis_source(source);
                    }
                    for (axis, scroll) in axes {
                        if scroll.stop {
                            pointer.axis_stop(time, axis);
                        }
                    }
                    pointer.frame();
                }
            }
            Self::KwinFakeInput(fake) => {
                for (axis, scroll) in axes {
                    if scroll.absolute != 0.0 {
                        fake.axis(axis.into(), scroll.absolute);
                    }
                }
            }
        }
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
    /// The overlay's input region is emptied, the injected pointer re-picks
    /// focus with a motion, the frame is replayed, and region and focus are
    /// restored, all in one write. The compositor dispatches every request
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
        if self.wheel_replay.replayed_time == Some(time) {
            debug!("ui.scroll_passthrough: replayed wheel frame came back");
            if !self.wheel_replay.echo_warned {
                self.wheel_replay.echo_warned = true;
                warn!(
                    "ui.scroll_passthrough: a wheel frame with the last replay's timestamp reached the overlay before it was left, and was dropped as that replay coming back: the compositor may keep pointer focus on a surface with an empty input region"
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
        let injector = self
            .wheel_replay
            .injector
            .as_mut()
            .expect("the canvas wheel route replays only with an injector bound");
        // Hyprland re-picks pointer focus only when the cursor's whole-pixel
        // position changes, so focus moves with a pixel step taken back after.
        let step = if event.position.0 >= 1.0 { -1.0 } else { 1.0 };

        surface.set_input_region(Some(empty.wl_region()));
        surface.commit();
        injector.motion(&seat, qh, time, step);
        injector.scroll(&seat, qh, time, source, vertical, horizontal);
        surface.set_input_region(None);
        surface.commit();
        injector.motion(&seat, qh, time, -step);
        self.wheel_replay.replayed_time = Some(time);

        // A failed flush here is retried by the event loop's own flush, which
        // reports a dead connection.
        if let Err(err) = conn.flush() {
            debug!("ui.scroll_passthrough: deferred flush: {err}");
        }
    }
}
