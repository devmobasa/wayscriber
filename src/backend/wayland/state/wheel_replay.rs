use log::{debug, warn};
use smithay_client_toolkit::compositor::Region;
use smithay_client_toolkit::seat::pointer::{
    AxisScroll, PointerData, PointerEvent, PointerEventKind,
};
use wayland_client::Proxy;
use wayland_client::protocol::wl_callback::{self, WlCallback};
use wayland_client::protocol::wl_pointer::{Axis, AxisSource, WlPointer};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

use super::WaylandState;

impl Dispatch<WlCallback, ReplayBatch> for WaylandState {
    fn event(
        state: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        batch: &ReplayBatch,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let wl_callback::Event::Done { .. } = event else {
            unreachable!("wl_callback has no other event");
        };
        state.wheel_replay.batch_done(batch.0);
    }
}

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
    batches_sent: u64,
    /// `batches_sent` at the last pointer leave: a batch sent before it moved
    /// focus off the overlay.
    left_after: u64,
    /// Consecutive batches the compositor finished without moving focus.
    strikes: u8,
}

/// Sequence number of a replay batch, on the `wl_display.sync` that ends it.
struct ReplayBatch(u64);

/// One strike is a button that went down before the compositor read the
/// batch; more in a row mean the compositor keeps pointer focus on a surface
/// with an empty input region, and every replay comes back to the overlay.
const STRIKES_TO_DISABLE: u8 = 3;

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
            batches_sent: 0,
            left_after: 0,
            strikes: 0,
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
        self.left_after = self.batches_sent;
    }

    fn batch_done(&mut self, batch: u64) {
        if self.left_after >= batch {
            self.strikes = 0;
            return;
        }
        self.strikes += 1;
        if self.strikes == STRIKES_TO_DISABLE {
            warn!(
                "ui.scroll_passthrough: off for this session: the compositor kept pointer focus on the overlay through {STRIKES_TO_DISABLE} replays in a row, so the wheel stays with wayscriber"
            );
            if let Some(PointerInjector::Wlr {
                pointer: Some((_, pointer)),
                ..
            }) = self.injector.take()
            {
                pointer.destroy();
            }
        }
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
        self.wheel_replay.batches_sent += 1;
        conn.display()
            .sync(qh, ReplayBatch(self.wheel_replay.batches_sent));

        // A failed flush here is retried by the event loop's own flush, which
        // reports a dead connection.
        if let Err(err) = conn.flush() {
            debug!("ui.scroll_passthrough: deferred flush: {err}");
        }
    }
}
