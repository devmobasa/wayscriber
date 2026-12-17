use log::{debug, warn};
use smithay_client_toolkit::compositor::Region;
use smithay_client_toolkit::seat::pointer::{
    AxisScroll, PointerData, PointerEvent, PointerEventKind,
};
use wayland_client::Proxy;
use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_callback::{self, WlCallback};
use wayland_client::protocol::wl_pointer::{Axis, AxisSource, WlPointer};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

use super::WaylandState;

impl Dispatch<WlCallback, ReplaySync> for WaylandState {
    fn event(
        state: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        sync: &ReplaySync,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let wl_callback::Event::Done { .. } = event else {
            unreachable!("wl_callback has no other event");
        };
        match sync {
            ReplaySync::Start => state.wheel_replay.batch_started(),
            ReplaySync::End => state.wheel_replay.batch_finished(),
        }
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
    /// Between the `wl_display.sync` pair around a batch: the compositor is
    /// dispatching it, so motion and wheel on the overlay are the batch's own.
    in_batch: bool,
    /// A button was down when the compositor read the batch, so its implicit
    /// grab kept focus on the overlay.
    grabbed: bool,
    left: bool,
    /// Consecutive batches the compositor finished without moving focus.
    strikes: u8,
}

/// The `wl_display.sync` on either side of a replay batch.
enum ReplaySync {
    Start,
    End,
}

/// The compositor keeps pointer focus on a surface with an empty input region,
/// so every replay comes back to the overlay.
const STRIKES_TO_DISABLE: u8 = 3;

impl WheelReplay {
    pub(in crate::backend::wayland) fn new(injector: Option<PointerInjector>) -> Self {
        Self {
            injector,
            held_buttons: Vec::new(),
            in_batch: false,
            grabbed: false,
            left: false,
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
        self.left = true;
    }

    /// Whether `kind` is the injected pointer's own motion or wheel, come back
    /// to the overlay instead of reaching the window below.
    pub(in crate::backend::wayland) fn takes_echo(&self, kind: &PointerEventKind) -> bool {
        self.in_batch
            && matches!(
                kind,
                PointerEventKind::Motion { .. } | PointerEventKind::Axis { .. }
            )
    }

    fn batch_started(&mut self) {
        assert!(
            !self.in_batch,
            "the compositor answers syncs in request order"
        );
        self.in_batch = true;
        self.grabbed = !self.held_buttons.is_empty();
        self.left = false;
    }

    fn batch_finished(&mut self) {
        assert!(self.in_batch, "each batch opens with its own sync");
        self.in_batch = false;
        if self.grabbed {
            return;
        }
        if self.left {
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
    /// `[ui] scroll_passthrough` is the only reason to bind an injector.
    pub(in crate::backend::wayland) fn bind(
        scroll_passthrough: bool,
        globals: &GlobalList,
        qh: &QueueHandle<WaylandState>,
    ) -> Option<Self> {
        if !scroll_passthrough {
            return None;
        }

        let injector = match globals.bind::<ZwlrVirtualPointerManagerV1, _, _>(qh, 1..=2, ()) {
            Ok(manager) => Some(Self::Wlr {
                manager,
                pointer: None,
            }),
            Err(err) => {
                debug!("zwlr_virtual_pointer_manager_v1 not available: {err}");
                globals
                    .bind::<OrgKdeKwinFakeInput, _, _>(qh, 1..=1, ())
                    .inspect_err(|err| debug!("org_kde_kwin_fake_input not available: {err}"))
                    .ok()
                    .map(|fake| {
                        fake.authenticate(
                            "wayscriber".into(),
                            "scroll the window under the overlay".into(),
                        );
                        Self::KwinFakeInput(fake)
                    })
            }
        };
        if injector.is_none() {
            warn!(
                "ui.scroll_passthrough is on, but the compositor offers neither zwlr_virtual_pointer_manager_v1 nor org_kde_kwin_fake_input; the wheel stays with wayscriber"
            );
        }
        injector
    }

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
    /// restored, all in one write. Compositors dispatch every request of one
    /// read before routing the next physical event, which keeps buttons off
    /// the window below while the region is empty; Wayland does not promise it.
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
        // position changes. The step away is taken while the overlay still
        // covers the screen, so focus is re-picked on the way back, under the
        // original pixel rather than in a neighbouring window.
        let step = if event.position.0 >= 1.0 { -1.0 } else { 1.0 };

        conn.display().sync(qh, ReplaySync::Start);
        injector.motion(&seat, qh, time, step);
        surface.set_input_region(Some(empty.wl_region()));
        surface.commit();
        injector.motion(&seat, qh, time, -step);
        injector.scroll(&seat, qh, time, source, vertical, horizontal);
        surface.set_input_region(None);
        surface.commit();
        injector.motion(&seat, qh, time, step);
        injector.motion(&seat, qh, time, -step);
        conn.display().sync(qh, ReplaySync::End);

        // A failed flush here is retried by the event loop's own flush, which
        // reports a dead connection.
        if let Err(err) = conn.flush() {
            debug!("ui.scroll_passthrough: deferred flush: {err}");
        }
    }
}
