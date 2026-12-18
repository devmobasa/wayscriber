use std::cmp::Ordering;
use std::time::Duration;

use log::debug;
use smithay_client_toolkit::seat::pointer::{AxisScroll, PointerEvent, PointerEventKind};
use std::time::Instant;
use wayland_client::protocol::wl_pointer;
use wayland_client::{Connection, QueueHandle};

use crate::draw::TextMeasurer;
use crate::input::DrawingState;

use super::super::route::{InputSurface, RoutedInput};
use crate::backend::wayland::state::WaylandState;
use crate::input::Tool;
use crate::input::modifiers::Modifiers;
use crate::input::state::{InputState, SpotlightWheelClaim, SpotlightWheelOutcome};

/// Quiet period after which a discrete wheel burst over a loupe is finished.
///
/// Long enough that a pause mid-scroll does not split one adjustment in two,
/// short enough that a later visit is separately undoable.
pub(super) const SPOTLIGHT_WHEEL_IDLE: Duration = Duration::from_millis(600);

fn scroll_direction(vertical: AxisScroll) -> i32 {
    if vertical.value120 != 0 {
        vertical.value120.signum()
    } else if vertical.discrete != 0 {
        vertical.discrete
    } else if vertical.absolute.abs() > 0.1 {
        if vertical.absolute > 0.0 { 1 } else { -1 }
    } else {
        0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AxisSurfaceRoute {
    Consumed,
    ScrollTopPopover,
    Canvas,
}

/// Resolves screen-modal and toolbar ownership together, so toolbar's early
/// return cannot be moved ahead of selector ownership without changing this
/// tested decision.
fn axis_surface_route(
    input_state: &InputState,
    over_toolbar: bool,
    over_top_toolbar: bool,
) -> AxisSurfaceRoute {
    if input_state.screen_modal_is_active() {
        AxisSurfaceRoute::Consumed
    } else if over_toolbar {
        if over_top_toolbar {
            AxisSurfaceRoute::ScrollTopPopover
        } else {
            AxisSurfaceRoute::Consumed
        }
    } else {
        AxisSurfaceRoute::Canvas
    }
}

fn finalize_spotlight_wheel_if_axis_stopped(
    input_state: &mut InputState,
    spotlight_wheel_idle_deadline: &mut Option<Instant>,
    stop: bool,
) {
    if stop {
        input_state.flush_spotlight_magnification_gesture();
        *spotlight_wheel_idle_deadline = None;
    }
}

/// Applies the Spotlight-owned part of an axis frame.
///
/// Stop finalization is deliberately owned by the outer axis handler after
/// routing: SCTK may aggregate a final movement and stop in one frame.
fn try_handle_spotlight_axis(
    input_state: &mut InputState,
    measurer: &TextMeasurer,
    spotlight_wheel_idle_deadline: &mut Option<Instant>,
    canvas_position: (i32, i32),
    vertical: AxisScroll,
    source: Option<wl_pointer::AxisSource>,
    now: Instant,
) -> bool {
    let (canvas_x, canvas_y) = canvas_position;
    // Horizontal scroll and a touchpad stop over a loupe stay off the window below.
    if scroll_direction(vertical) == 0 {
        return input_state.spotlight_covers(canvas_x, canvas_y);
    }
    let claim = input_state.claim_spotlight_wheel_axis_at(
        canvas_x,
        canvas_y,
        vertical.value120,
        vertical.discrete,
        vertical.absolute,
    );
    match claim {
        SpotlightWheelClaim::NotOverLoupe => return false,
        SpotlightWheelClaim::Locked => {
            debug!("Spotlight wheel at ({canvas_x}, {canvas_y}): locked");
        }
        SpotlightWheelClaim::Adjustable(steps) => {
            if steps != 0 {
                let outcome = input_state
                    .nudge_spotlight_magnification_at_with(measurer, canvas_x, canvas_y, steps);
                debug_assert_ne!(
                    outcome,
                    SpotlightWheelOutcome::NotOverLoupe,
                    "the wheel claim already found an adjustable loupe at this point"
                );
                debug!("Spotlight wheel at ({canvas_x}, {canvas_y}): {outcome:?}");
            }
        }
    }
    *spotlight_wheel_idle_deadline = if input_state.has_pending_spotlight_wheel_axis_sequence()
        && !matches!(source, Some(wl_pointer::AxisSource::Finger))
    {
        Some(now + SPOTLIGHT_WHEEL_IDLE)
    } else {
        None
    };
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CanvasWheelRoute {
    FontSize,
    Thickness,
    /// `[ui] scroll_passthrough`: replayed to the window under the overlay.
    WindowBelow,
    /// `[ui] scroll_passthrough` mid-gesture.
    Nowhere,
}

/// What a wheel frame no surface claimed does on the canvas. Shift+wheel sizes
/// text and any other modifier keeps the stroke width, so Alt+wheel is the
/// width while the plain wheel scrolls the window showing through the board.
/// A held button keeps the overlay under the compositor's implicit grab, so a
/// mid-gesture replay would come straight back.
fn canvas_wheel_route(
    modifiers: Modifiers,
    passthrough: bool,
    drawing_idle: bool,
    desktop_visible: bool,
) -> CanvasWheelRoute {
    let plain =
        !(modifiers.shift || modifiers.ctrl || modifiers.alt || modifiers.logo || modifiers.tab);
    if modifiers.shift {
        CanvasWheelRoute::FontSize
    } else if !(plain && passthrough && desktop_visible) {
        CanvasWheelRoute::Thickness
    } else if drawing_idle {
        CanvasWheelRoute::WindowBelow
    } else {
        CanvasWheelRoute::Nowhere
    }
}

/// Ctrl+wheel zooms at the pointer, as in most canvas apps; Ctrl+Alt+wheel is
/// the older binding and keeps working. Ctrl+Shift+wheel stays the font-size
/// gesture, and a plain wheel still sets the stroke width.
fn wheel_zooms(ctrl: bool, shift: bool, alt: bool) -> bool {
    ctrl && (alt || !shift)
}

impl WaylandState {
    pub(super) fn handle_pointer_axis(
        &mut self,
        conn: &Connection,
        qh: &QueueHandle<Self>,
        pointer: &wl_pointer::WlPointer,
        event: &PointerEvent,
        routed: RoutedInput,
    ) {
        self.pointer.reconcile_contacts(
            &self.input_state,
            self.zoom.panning,
            self.toolbar_drag.is_moving() || self.toolbar_drag.item_dragging(),
        );

        let stopped = matches!(
            event.kind,
            PointerEventKind::Axis {
                vertical: AxisScroll { stop: true, .. },
                ..
            }
        );
        self.handle_pointer_axis_inner(conn, qh, pointer, event, routed);
        // A finished scroll leaves no half notch waiting on a meter.
        if stopped {
            self.toolbar_chrome.reset_wheels();
        }
        finalize_spotlight_wheel_if_axis_stopped(
            &mut self.input_state,
            self.spotlight.wheel_idle_deadline_mut(),
            stopped,
        );
    }

    fn handle_pointer_axis_inner(
        &mut self,
        conn: &Connection,
        qh: &QueueHandle<Self>,
        pointer: &wl_pointer::WlPointer,
        event: &PointerEvent,
        routed: RoutedInput,
    ) {
        let PointerEventKind::Axis {
            vertical, source, ..
        } = event.kind
        else {
            unreachable!("pointer_frame hands only axis events to the axis handler");
        };
        let scroll_direction = scroll_direction(vertical);
        // Report the physical wheel tick to the input HUD before any surface
        // claims it. Positive axis values scroll the content down, so a
        // negative direction is the "scroll up" the user performed.
        if scroll_direction != 0 {
            self.input_state
                .note_input_hud_scroll(scroll_direction < 0, self.input_state.modifiers);
        }
        if routed.surface == InputSurface::Foreign {
            return;
        }
        // Handle radial menu scroll-to-thickness
        if self.input_state.is_radial_menu_open() {
            if scroll_direction != 0 {
                let delta = if scroll_direction > 0 { -1.0 } else { 1.0 };
                self.adjust_active_tool_thickness(delta, true);
            }
            return;
        }

        // Handle command palette scrolling (display-row space; selection is
        // kept inside the window, skipping group headers).
        if self.input_state.command_palette.is_open() {
            if scroll_direction != 0 {
                self.input_state
                    .command_palette_wheel_scroll(scroll_direction);
            }
            return;
        }

        // The font picker's own list. Three rows per tick, and the selection
        // rides along so Enter still applies the highlighted row.
        if self.input_state.is_font_picker_open() {
            if scroll_direction != 0 {
                self.input_state.font_picker_wheel_scroll(scroll_direction);
            }
            return;
        }

        if self.try_handle_help_axis(scroll_direction) {
            return;
        }
        if try_handle_board_appearance_axis(&mut self.input_state, event.position, scroll_direction)
        {
            return;
        }
        if try_handle_board_picker_page_panel_axis(
            &mut self.input_state,
            event.position,
            scroll_direction,
        ) {
            return;
        }
        if routed.surface == InputSurface::Canvas
            && !self.toolbar_chrome.pointer_over_toolbar()
            && try_handle_properties_panel_axis(
                &mut self.input_state,
                self.render.text_measurer(),
                event.position,
                scroll_direction,
            )
        {
            return;
        }
        let over_toolbar =
            routed.surface == InputSurface::Toolbar || self.toolbar_chrome.pointer_over_toolbar();
        let over_top_toolbar =
            over_toolbar && self.wheel_over_top_toolbar(&event.surface, event.position);
        match axis_surface_route(&self.input_state, over_toolbar, over_top_toolbar) {
            // Screen selectors own pointer input across every Wayscriber
            // surface, including toolbar popovers left open beneath them. A
            // top-strip wheel without a scrollable popover is also consumed.
            AxisSurfaceRoute::Consumed => {
                self.toolbar_chrome.reset_wheels();
                return;
            }
            // Meters receive raw frames, including tiny vertical travel and
            // horizontal-only frames that preserve a pending vertical notch.
            // Canvas/Session/Settings popovers use the shared direction gate.
            AxisSurfaceRoute::ScrollTopPopover => {
                if !self.step_style_meter_by_wheel(&event.surface, event.position, vertical)
                    && !self.step_style_slider_by_wheel(&event.surface, event.position, vertical)
                {
                    self.scroll_top_popover_by_wheel(scroll_direction);
                }
                return;
            }
            AxisSurfaceRoute::Canvas => self.toolbar_chrome.reset_wheels(),
        }
        // Everything below this line acts on the canvas or the active tool.
        // A surface covering the canvas has to stop here even when it has
        // nothing to scroll, or a wheel tick over it edits the tool behind it —
        // which is what a colour picker, a precise-entry popup, and the font
        // picker all used to do. The registry says which surfaces those are, so
        // the next one added is covered without touching this file.
        if self.input_state.modal_owns_wheel() {
            return;
        }

        if self.try_handle_zoom_wheel(scroll_direction, event.position) {
            return;
        }

        // A wheel over a loupe adjusts that loupe, before the wheel's usual
        // meaning applies. It is the cheapest route to the property: no
        // selection, no toolbar trip, and the magnification follows the ticks
        // live. Off a loupe, nothing here claims the event.
        let canvas_position = self.input_state.canvas_pointer_position();
        if try_handle_spotlight_axis(
            &mut self.input_state,
            self.render.text_measurer(),
            self.spotlight.wheel_idle_deadline_mut(),
            canvas_position,
            vertical,
            source,
            Instant::now(),
        ) {
            return;
        }

        let route = canvas_wheel_route(
            self.input_state.modifiers,
            self.config.ui.scroll_passthrough && self.wheel_replay.available(),
            matches!(self.input_state.state, DrawingState::Idle)
                && self.wheel_replay.no_button_held(),
            self.input_state.board_is_transparent()
                && !self.input_state.frozen_active()
                && !self.input_state.zoom_active(),
        );
        match (route, scroll_direction.cmp(&0)) {
            (CanvasWheelRoute::WindowBelow, _) => self.replay_wheel_below(conn, qh, pointer, event),
            (CanvasWheelRoute::Nowhere, _) => {}
            (CanvasWheelRoute::FontSize, Ordering::Greater) => {
                self.input_state.adjust_font_size(-2.0);
                debug!(
                    "Font size decreased: {:.1}px",
                    self.input_state.style.current_font_size
                );
            }
            (CanvasWheelRoute::FontSize, Ordering::Less) => {
                self.input_state.adjust_font_size(2.0);
                debug!(
                    "Font size increased: {:.1}px",
                    self.input_state.style.current_font_size
                );
            }
            (CanvasWheelRoute::Thickness, Ordering::Greater | Ordering::Less) => {
                let delta = if scroll_direction > 0 { -1.0 } else { 1.0 };
                self.adjust_active_tool_thickness(delta, false);
            }
            (CanvasWheelRoute::FontSize | CanvasWheelRoute::Thickness, Ordering::Equal) => {}
        }
    }

    /// Ctrl+wheel zoom at the pointer. Returns true when the wheel was a zoom
    /// gesture, including one consumed mid-stroke: Ctrl is also a drag-tool
    /// modifier, and a stroke in progress keeps its view.
    fn try_handle_zoom_wheel(&mut self, scroll_direction: i32, position: (f64, f64)) -> bool {
        let modifiers = self.input_state.modifiers;
        if !wheel_zooms(modifiers.ctrl, modifiers.shift, modifiers.alt) {
            return false;
        }

        if scroll_direction != 0 && matches!(self.input_state.state, DrawingState::Idle) {
            self.handle_zoom_scroll(scroll_direction < 0, position.0, position.1);
        }
        true
    }

    fn try_handle_help_axis(&mut self, scroll_direction: i32) -> bool {
        if !self.input_state.help_overlay.is_visible() {
            return false;
        }
        if scroll_direction == 0 {
            return true;
        }

        let delta = if scroll_direction > 0 { 48.0 } else { -48.0 };
        if self.input_state.help_overlay.scroll_by(delta) {
            self.input_state.dirty_tracker.mark_full();
            self.input_state.needs_redraw = true;
        }
        true
    }

    fn adjust_active_tool_thickness(&mut self, delta: f64, radial_menu_path: bool) {
        let eraser_active = self.input_state.active_tool() == Tool::Eraser;
        #[cfg(feature = "tablet-input")]
        let prev_thickness = self.input_state.style.current_thickness;

        let changed = if radial_menu_path {
            self.input_state
                .radial_menu_adjust_thickness_with_measurer(self.render.text_measurer(), delta)
        } else if self
            .input_state
            .nudge_thickness_for_active_tool_with(self.render.text_measurer(), delta)
        {
            self.input_state.needs_redraw = true;
            true
        } else {
            false
        };

        if changed {
            if eraser_active {
                debug!(
                    "Eraser size adjusted: {:.0}px",
                    self.input_state.style.eraser_size
                );
            } else {
                debug!(
                    "Thickness adjusted: {:.0}px",
                    self.input_state.style.current_thickness
                );
            }
        }

        #[cfg(feature = "tablet-input")]
        if !eraser_active
            && (self.input_state.style.current_thickness - prev_thickness).abs() > f64::EPSILON
        {
            if self.tablet.is_canvas_gesture() {
                self.tablet.pressure_thickness = Some(self.input_state.style.current_thickness);
                self.record_stylus_peak(self.input_state.style.current_thickness);
            } else {
                self.tablet.pressure_thickness = None;
                self.tablet.peak_thickness = None;
            }
        }
    }
}

/// Whether a surface that deliberately stays open over the board picker is
/// covering it: a page row's context menu, or the color picker on the paper
/// sheet's draft. Either owns the wheel, so nothing in the picker may scroll
/// or step out from under it. The modal registry swallows the tick afterwards.
fn board_picker_wheel_is_covered(input_state: &InputState) -> bool {
    input_state.is_context_menu_open() || input_state.is_color_picker_popup_open()
}

/// The paper sheet steps its size with the wheel and keeps the page panel
/// behind it from scrolling.
fn try_handle_board_appearance_axis(
    input_state: &mut InputState,
    position: (f64, f64),
    scroll_direction: i32,
) -> bool {
    if !input_state.is_board_picker_open() || board_picker_wheel_is_covered(input_state) {
        return false;
    }
    let x = position.0.round() as i32;
    let y = position.1.round() as i32;
    input_state.board_appearance_wheel(x, y, scroll_direction)
}

fn try_handle_board_picker_page_panel_axis(
    input_state: &mut InputState,
    position: (f64, f64),
    scroll_direction: i32,
) -> bool {
    if !input_state.is_board_picker_open() || scroll_direction == 0 {
        return false;
    }
    if board_picker_wheel_is_covered(input_state) {
        return false;
    }
    let x = position.0.round() as i32;
    let y = position.1.round() as i32;
    if !input_state.board_picker_page_panel_content_at(x, y) {
        return false;
    }
    let delta = if scroll_direction > 0 { 1 } else { -1 };
    let _ = input_state.board_picker_scroll_page_panel_rows(delta);
    true
}

/// A wheel tick over the properties panel steps the row under it, and one
/// anywhere else on the panel is swallowed rather than resizing the tool
/// behind it. A surface covering the panel (the color picker it opened) keeps
/// the tick.
fn try_handle_properties_panel_axis(
    input_state: &mut InputState,
    measurer: &TextMeasurer,
    position: (f64, f64),
    scroll_direction: i32,
) -> bool {
    if input_state.modal_owns_wheel() {
        return false;
    }
    let x = position.0.round() as i32;
    let y = position.1.round() as i32;
    input_state.properties_panel_wheel_with(measurer, x, y, scroll_direction)
}

#[cfg(test)]
mod tests {
    use crate::ui_text::UiTextEngine;

    use super::*;
    use crate::config::Action;
    use crate::draw::{Frame, Shape};
    use crate::input::state::BoardPickerFocus;
    use crate::input::state::test_support::make_test_input_state;
    use std::time::Duration;

    #[test]
    fn scroll_passthrough_takes_only_the_plain_idle_wheel_over_the_desktop() {
        let plain = Modifiers::new();
        assert_eq!(
            canvas_wheel_route(plain, true, true, true),
            CanvasWheelRoute::WindowBelow
        );
        assert_eq!(
            canvas_wheel_route(plain, false, true, true),
            CanvasWheelRoute::Thickness,
            "the option is off"
        );
        assert_eq!(
            canvas_wheel_route(plain, true, false, true),
            CanvasWheelRoute::Nowhere,
            "mid-stroke, the plain wheel is neither a scroll nor the stroke width"
        );
        assert_eq!(
            canvas_wheel_route(plain, true, true, false),
            CanvasWheelRoute::Thickness,
            "an opaque, frozen, or zoomed board hides the window below"
        );
        assert_eq!(
            canvas_wheel_route(Modifiers { alt: true, ..plain }, true, true, true),
            CanvasWheelRoute::Thickness,
            "Alt+wheel is the stroke width while the plain wheel scrolls"
        );
        assert_eq!(
            canvas_wheel_route(
                Modifiers {
                    logo: true,
                    ..plain
                },
                true,
                true,
                true
            ),
            CanvasWheelRoute::Thickness
        );
        assert_eq!(
            canvas_wheel_route(
                Modifiers {
                    shift: true,
                    ..plain
                },
                true,
                true,
                true
            ),
            CanvasWheelRoute::FontSize
        );
        assert_eq!(
            canvas_wheel_route(
                Modifiers {
                    shift: true,
                    ctrl: true,
                    ..plain
                },
                true,
                true,
                true
            ),
            CanvasWheelRoute::FontSize,
            "Ctrl+Shift+wheel stays font size"
        );
    }

    #[test]
    fn ctrl_wheel_zooms_but_ctrl_shift_wheel_keeps_font_size() {
        assert!(wheel_zooms(true, false, false), "Ctrl+wheel");
        assert!(wheel_zooms(true, false, true), "Ctrl+Alt+wheel");
        assert!(wheel_zooms(true, true, true), "Ctrl+Alt+Shift+wheel");
        assert!(
            !wheel_zooms(true, true, false),
            "Ctrl+Shift+wheel is font size"
        );
        assert!(
            !wheel_zooms(false, false, false),
            "a plain wheel sets width"
        );
        assert!(!wheel_zooms(false, true, false), "Shift+wheel is font size");
        assert!(!wheel_zooms(false, false, true));
    }

    fn update_picker_layout(input_state: &mut InputState) {
        let surface =
            cairo::ImageSurface::create(cairo::Format::ARgb32, 1280, 720).expect("image surface");
        let ctx = cairo::Context::new(&surface).expect("cairo context");
        input_state.update_board_picker_layout(&ctx, 1280, 720);
    }

    fn set_board_page_count(input_state: &mut InputState, board_index: usize, page_count: usize) {
        let pages = input_state.boards.board_states_mut()[board_index]
            .pages
            .pages_mut();
        pages.clear();
        pages.extend((0..page_count.max(1)).map(|_| Frame::new()));
    }

    #[test]
    fn board_picker_page_panel_axis_consumes_before_thickness_changes() {
        let mut input_state = make_test_input_state();
        input_state.open_board_picker_with_measurer(&TextMeasurer::default());
        let board_index = input_state
            .board_picker_page_panel_board_index()
            .expect("page panel board index");
        set_board_page_count(&mut input_state, board_index, 80);
        update_picker_layout(&mut input_state);

        let layout = *input_state.board_picker_layout().expect("layout");
        let position = (layout.page_viewport_x + 1.0, layout.page_viewport_y + 1.0);
        let thickness = input_state.style.current_thickness;
        input_state.board_picker_set_focus(BoardPickerFocus::PagePanel);

        assert!(try_handle_board_picker_page_panel_axis(
            &mut input_state,
            position,
            1,
        ));
        assert_eq!(input_state.style.current_thickness, thickness);
        update_picker_layout(&mut input_state);

        let layout = *input_state.board_picker_layout().expect("layout");
        assert_eq!(layout.page_scroll_row, 1);
    }

    #[test]
    fn the_paper_color_picker_takes_the_wheel_from_the_picker_under_it() {
        // The color picker opened from the paper sheet is the other surface
        // that stays open over the board picker, so the same rule applies to
        // both board-picker wheel routes before the registry swallows the tick.
        let mut input_state = make_test_input_state();
        input_state.switch_board_force("whiteboard");
        input_state.open_board_picker_with_measurer(&TextMeasurer::default());
        let board_index = input_state
            .board_picker_page_panel_board_index()
            .expect("page panel board index");
        set_board_page_count(&mut input_state, board_index, 80);
        update_picker_layout(&mut input_state);
        let layout = *input_state.board_picker_layout().expect("layout");
        let page_panel = (layout.page_viewport_x + 1.0, layout.page_viewport_y + 1.0);
        input_state.board_picker_set_focus(BoardPickerFocus::PagePanel);

        input_state.board_picker_edit_color_selected_with_measurer(&TextMeasurer::default());
        assert!(
            input_state
                .open_color_picker_popup_for_board_paper_with_measurer(&TextMeasurer::default())
        );
        assert!(input_state.is_board_picker_open());
        let frame = input_state.board_appearance_frame().expect("sheet frame");
        let row = input_state.board_appearance_size_row().expect("size row");
        let (rx, ry, rw, rh) = frame.to_surface(row.track);
        let size_row = (rx + rw / 2.0, ry + rh / 2.0);
        let spacing = input_state.board_appearance_edit().unwrap().spacing.clone();

        assert!(
            !try_handle_board_appearance_axis(&mut input_state, size_row, 1),
            "the sheet's size control is under the popup"
        );
        assert!(
            !try_handle_board_picker_page_panel_axis(&mut input_state, page_panel, 1),
            "the page panel is under the popup"
        );
        assert!(
            input_state.modal_owns_wheel(),
            "the registry swallows the tick after both routes decline it"
        );
        update_picker_layout(&mut input_state);
        let layout = *input_state.board_picker_layout().expect("layout");
        assert_eq!(layout.page_scroll_row, 0, "the list behind must not move");
        assert_eq!(
            input_state.board_appearance_edit().unwrap().spacing,
            spacing
        );

        // Cancelling the popup hands the wheel back to the sheet.
        input_state.close_color_picker_popup(true);
        assert!(try_handle_board_appearance_axis(
            &mut input_state,
            size_row,
            1
        ));
        assert_ne!(
            input_state.board_appearance_edit().unwrap().spacing,
            spacing
        );
    }

    #[test]
    fn an_active_screen_modal_prevents_the_toolbar_scroll_route() {
        let mut input_state = make_test_input_state();
        input_state.activate_eyedropper_with(&TextMeasurer::default(), None);

        assert_eq!(
            axis_surface_route(&input_state, true, true),
            AxisSurfaceRoute::Consumed
        );

        input_state.cancel_eyedropper();
        assert_eq!(
            axis_surface_route(&input_state, true, true),
            AxisSurfaceRoute::ScrollTopPopover,
            "without the selector the same wheel reaches the toolbar popover"
        );
    }

    #[test]
    fn a_page_context_menu_takes_the_wheel_from_the_picker_under_it() {
        // The page context menu is the one surface that deliberately stays open
        // over the board picker, which makes it the one that can have the list
        // scrolled out from under it.
        let mut input_state = make_test_input_state();
        input_state.open_board_picker_with_measurer(&TextMeasurer::default());
        let board_index = input_state
            .board_picker_page_panel_board_index()
            .expect("page panel board index");
        set_board_page_count(&mut input_state, board_index, 80);
        update_picker_layout(&mut input_state);
        let layout = *input_state.board_picker_layout().expect("layout");
        let position = (layout.page_viewport_x + 1.0, layout.page_viewport_y + 1.0);
        input_state.board_picker_set_focus(BoardPickerFocus::PagePanel);

        input_state.open_page_context_menu((10, 10), board_index, 0);
        assert!(input_state.is_context_menu_open());
        assert!(
            input_state.is_board_picker_open(),
            "this pair deliberately coexists; without that there is no defect"
        );

        assert!(
            !try_handle_board_picker_page_panel_axis(&mut input_state, position, 1),
            "the menu on top owns the wheel"
        );
        update_picker_layout(&mut input_state);
        let layout = *input_state.board_picker_layout().expect("layout");
        assert_eq!(layout.page_scroll_row, 0, "the list behind must not move");

        // And with the menu dismissed the picker takes it back.
        input_state.close_context_menu();
        assert!(try_handle_board_picker_page_panel_axis(
            &mut input_state,
            position,
            1
        ));
    }

    #[test]
    fn zero_direction_frames_keep_the_top_toolbar_scroll_route() {
        let input_state = make_test_input_state();

        assert_eq!(
            axis_surface_route(&input_state, true, true),
            AxisSurfaceRoute::ScrollTopPopover,
            "tiny vertical and horizontal-only frames must reach the meter without clearing its remainder"
        );
    }

    #[test]
    fn value120_keeps_shared_axis_routing_in_direction_space() {
        assert_eq!(
            scroll_direction(AxisScroll {
                value120: -240,
                ..AxisScroll::default()
            }),
            -1
        );
    }

    #[test]
    fn horizontal_scroll_and_a_bare_stop_over_a_loupe_stay_with_it() {
        let mut input_state = make_test_input_state();
        input_state
            .boards
            .active_frame_mut()
            .add_shape(Shape::Spotlight {
                cx: 200,
                cy: 200,
                rx: 60,
                ry: 40,
                magnification: 2.0,
            });
        let mut deadline = None;
        let stop = AxisScroll {
            stop: true,
            ..AxisScroll::default()
        };

        for position in [(200, 200), (10, 10)] {
            assert_eq!(
                try_handle_spotlight_axis(
                    &mut input_state,
                    &TextMeasurer::default(),
                    &mut deadline,
                    position,
                    stop,
                    Some(wl_pointer::AxisSource::Finger),
                    Instant::now(),
                ),
                position == (200, 200),
                "a frame without vertical travel at {position:?}"
            );
        }
        assert!(deadline.is_none());
    }

    #[test]
    fn a_final_axis_delta_and_stop_complete_one_spotlight_gesture() {
        let pointer_measurer = TextMeasurer::default();
        let test_ui_engine = UiTextEngine::default();
        let test_text_resources = crate::input::state::InputTextResources {
            measurer: &pointer_measurer,
            ui_engine: &test_ui_engine,
        };

        let mut input_state = make_test_input_state();
        let shape_id = input_state
            .boards
            .active_frame_mut()
            .add_shape(Shape::Spotlight {
                cx: 200,
                cy: 200,
                rx: 60,
                ry: 40,
                magnification: 2.0,
            });
        let mut deadline = None;
        let now = Instant::now();

        assert!(try_handle_spotlight_axis(
            &mut input_state,
            &pointer_measurer,
            &mut deadline,
            (200, 200),
            AxisScroll {
                absolute: -1.0,
                discrete: 0,
                stop: false,
                ..AxisScroll::default()
            },
            Some(wl_pointer::AxisSource::Wheel),
            now,
        ));
        assert!(deadline.is_some());
        assert!(try_handle_spotlight_axis(
            &mut input_state,
            &pointer_measurer,
            &mut deadline,
            (200, 200),
            AxisScroll {
                absolute: -1.0,
                discrete: 0,
                stop: true,
                ..AxisScroll::default()
            },
            Some(wl_pointer::AxisSource::Wheel),
            now + Duration::from_millis(10),
        ));
        finalize_spotlight_wheel_if_axis_stopped(&mut input_state, &mut deadline, true);
        assert!(
            deadline.is_none(),
            "axis stop owns the final deadline clear"
        );

        input_state.handle_action_with_resources(test_text_resources, Action::Undo);
        let magnification = match input_state
            .boards
            .active_frame()
            .shape(shape_id)
            .expect("spotlight")
            .shape
        {
            Shape::Spotlight { magnification, .. } => magnification,
            ref other => panic!("expected a spotlight, got {other:?}"),
        };
        assert_eq!(
            magnification, 2.0,
            "the final movement must be part of the gesture completed by stop"
        );
    }

    #[test]
    fn a_coalesced_value120_frame_applies_every_logical_step() {
        let pointer_measurer = TextMeasurer::default();
        let test_ui_engine = UiTextEngine::default();
        let test_text_resources = crate::input::state::InputTextResources {
            measurer: &pointer_measurer,
            ui_engine: &test_ui_engine,
        };

        let mut input_state = make_test_input_state();
        let shape_id = input_state
            .boards
            .active_frame_mut()
            .add_shape(Shape::Spotlight {
                cx: 200,
                cy: 200,
                rx: 60,
                ry: 40,
                magnification: 2.0,
            });
        let mut deadline = None;

        assert!(try_handle_spotlight_axis(
            &mut input_state,
            &pointer_measurer,
            &mut deadline,
            (200, 200),
            AxisScroll {
                value120: -240,
                stop: true,
                ..AxisScroll::default()
            },
            Some(wl_pointer::AxisSource::Wheel),
            Instant::now(),
        ));
        finalize_spotlight_wheel_if_axis_stopped(&mut input_state, &mut deadline, true);

        let Shape::Spotlight { magnification, .. } = input_state
            .boards
            .active_frame()
            .shape(shape_id)
            .expect("spotlight")
            .shape
        else {
            panic!("expected a spotlight");
        };
        assert_eq!(magnification, 2.5);

        input_state.handle_action_with_resources(test_text_resources, Action::Undo);
        let Shape::Spotlight { magnification, .. } = input_state
            .boards
            .active_frame()
            .shape(shape_id)
            .expect("spotlight")
            .shape
        else {
            panic!("expected a spotlight");
        };
        assert_eq!(magnification, 2.0);
    }

    #[test]
    fn partial_value120_frames_accumulate_before_applying_a_logical_step() {
        let pointer_measurer = TextMeasurer::default();
        let test_ui_engine = UiTextEngine::default();
        let test_text_resources = crate::input::state::InputTextResources {
            measurer: &pointer_measurer,
            ui_engine: &test_ui_engine,
        };

        let mut input_state = make_test_input_state();
        let shape_id = input_state
            .boards
            .active_frame_mut()
            .add_shape(Shape::Spotlight {
                cx: 200,
                cy: 200,
                rx: 60,
                ry: 40,
                magnification: 2.0,
            });
        let mut deadline = None;
        let now = Instant::now();
        let partial_tick = AxisScroll {
            value120: -60,
            ..AxisScroll::default()
        };

        assert!(try_handle_spotlight_axis(
            &mut input_state,
            &pointer_measurer,
            &mut deadline,
            (200, 200),
            partial_tick,
            Some(wl_pointer::AxisSource::Wheel),
            now,
        ));
        assert!(deadline.is_some(), "the partial unit must remain live");
        let Shape::Spotlight { magnification, .. } = input_state
            .boards
            .active_frame()
            .shape(shape_id)
            .expect("spotlight")
            .shape
        else {
            panic!("expected a spotlight");
        };
        assert_eq!(magnification, 2.0, "a partial unit must not move the loupe");

        assert!(try_handle_spotlight_axis(
            &mut input_state,
            &pointer_measurer,
            &mut deadline,
            (200, 200),
            AxisScroll {
                stop: true,
                ..partial_tick
            },
            Some(wl_pointer::AxisSource::Wheel),
            now + Duration::from_millis(10),
        ));
        finalize_spotlight_wheel_if_axis_stopped(&mut input_state, &mut deadline, true);
        let Shape::Spotlight { magnification, .. } = input_state
            .boards
            .active_frame()
            .shape(shape_id)
            .expect("spotlight")
            .shape
        else {
            panic!("expected a spotlight");
        };
        assert_eq!(magnification, 2.25);

        input_state.handle_action_with_resources(test_text_resources, Action::Undo);
        let Shape::Spotlight { magnification, .. } = input_state
            .boards
            .active_frame()
            .shape(shape_id)
            .expect("spotlight")
            .shape
        else {
            panic!("expected a spotlight");
        };
        assert_eq!(magnification, 2.0);
    }

    #[test]
    fn a_finger_axis_pause_longer_than_the_wheel_timeout_stays_one_gesture() {
        let pointer_measurer = TextMeasurer::default();
        let test_ui_engine = UiTextEngine::default();
        let test_text_resources = crate::input::state::InputTextResources {
            measurer: &pointer_measurer,
            ui_engine: &test_ui_engine,
        };

        let mut input_state = make_test_input_state();
        let shape_id = input_state
            .boards
            .active_frame_mut()
            .add_shape(Shape::Spotlight {
                cx: 200,
                cy: 200,
                rx: 60,
                ry: 40,
                magnification: 2.0,
            });
        let mut deadline = None;
        let now = Instant::now();
        let finger_delta = AxisScroll {
            absolute: -1.0,
            discrete: 0,
            stop: false,
            ..AxisScroll::default()
        };

        assert!(try_handle_spotlight_axis(
            &mut input_state,
            &pointer_measurer,
            &mut deadline,
            (200, 200),
            finger_delta,
            Some(wl_pointer::AxisSource::Finger),
            now,
        ));
        assert!(deadline.is_none(), "axis_stop owns finger completion");

        assert!(try_handle_spotlight_axis(
            &mut input_state,
            &pointer_measurer,
            &mut deadline,
            (200, 200),
            finger_delta,
            Some(wl_pointer::AxisSource::Finger),
            now + SPOTLIGHT_WHEEL_IDLE + Duration::from_millis(1),
        ));
        finalize_spotlight_wheel_if_axis_stopped(&mut input_state, &mut deadline, true);

        input_state.handle_action_with_resources(test_text_resources, Action::Undo);
        let Shape::Spotlight { magnification, .. } = input_state
            .boards
            .active_frame()
            .shape(shape_id)
            .expect("spotlight")
            .shape
        else {
            panic!("expected a spotlight");
        };
        assert_eq!(magnification, 2.0);
    }
}
