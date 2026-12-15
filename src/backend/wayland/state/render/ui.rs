use crate::backend::wayland::capture::RegionCapturePhase;
use crate::backend::wayland::state::eyedropper;
use crate::backend::wayland::toolbar;
use crate::input::state::RegionPurposeTag;
use crate::ui;
use crate::ui::{
    CommandPaletteView, HelpContentOptions, RegionAction, RegionActionBar,
    RegionCaptureLoupeVisual, RegionCutDragVisual, RegionResizeHandles,
};

use std::time::Instant;

use super::super::WaylandState;
use super::tool_preview::{
    CursorOverlayRedraw, draw_eraser_brush_outline, draw_stylus_hover_cursor, draw_tool_preview,
    eraser_brush_outline_redraw, mouse_tool_preview_redraw,
};
use crate::backend::wayland::state::region_capture::RegionPickerMeasurement;
use crate::backend::wayland::state::screen_image::{
    displayed_screen_image, image_point_for_screen_point, screen_source_is,
};
use crate::input::{DrawingState, EraserMode, Tool};

impl WaylandState {
    pub(super) fn render_ui_layer(
        &mut self,
        ctx: &cairo::Context,
        width: u32,
        height: u32,
        scale: i32,
        render_ui: bool,
    ) {
        let _ = ctx.save();
        if scale > 1 {
            ctx.scale(f64::from(scale), f64::from(scale));
        }
        self.render_ui_layers(ctx, width, height, render_ui);
        let _ = ctx.restore();
    }

    fn render_ui_layers(&mut self, ctx: &cairo::Context, width: u32, height: u32, render_ui: bool) {
        if !render_ui {
            self.input_state.clear_context_menu_layout();
            self.onboarding_card.set_layout(None);
            return;
        }
        let capture_picker = self.capture_picker_chrome_suppressed();
        if capture_picker {
            self.render_capture_picker(ctx, width, height);
        }
        self.render_cursor_chrome(ctx, width, height, capture_picker);
        self.render_mode_badges(ctx, width, height, capture_picker);
        self.render_status_surfaces(ctx, width, height, capture_picker);
        // Inline bars stand in for the layer-shell toolbar surfaces, but every
        // popup and modal below must paint above them.
        self.render_inline_toolbar_chrome(ctx, capture_picker);
        // Below the pickers: the color picker the panel opens has to cover it.
        self.render_properties_panel(ctx, width, height, capture_picker);
        self.render_help_and_pickers(ctx, width, height, capture_picker);
        self.render_radial_menu_and_feedback(ctx, width, height, capture_picker);
        self.render_context_menu(ctx, capture_picker);
        self.render_inline_and_modal_ui(ctx, width, height, capture_picker);
    }

    fn render_cursor_chrome(
        &mut self,
        ctx: &cairo::Context,
        width: u32,
        height: u32,
        capture_picker: bool,
    ) {
        let cursor_pos = self.cursor_chrome_position();
        if !capture_picker && self.eraser_brush_outline_eligible() {
            draw_eraser_brush_outline(
                ctx,
                self.input_state.style.eraser_size,
                self.input_state.style.eraser_kind,
                self.cursor_zoom_scale(),
                cursor_pos.0,
                cursor_pos.1,
            );
        }
        if !capture_picker && self.mouse_tool_preview_eligible() {
            draw_tool_preview(
                ctx,
                self.input_state.active_tool(),
                self.input_state
                    .color_for_tool(self.input_state.active_tool()),
                self.input_state.thickness_for_active_tool(),
                cursor_pos.0,
                cursor_pos.1,
                f64::from(width),
                f64::from(height),
            );
        }
        if !capture_picker {
            self.render_shape_measure_badge(ctx, width, height);
        }
        if let Some((cursor_x, cursor_y)) = self.stylus_hover_cursor_position()
            && !capture_picker
            && !self.cursor_blocked_by_toolbar()
        {
            draw_stylus_hover_cursor(
                ctx,
                self.input_state.active_tool(),
                self.input_state
                    .color_for_tool(self.input_state.active_tool()),
                cursor_x,
                cursor_y,
            );
        }
    }

    fn render_mode_badges(
        &self,
        ctx: &cairo::Context,
        width: u32,
        height: u32,
        capture_picker: bool,
    ) {
        let fallback_visible = !capture_picker && self.input_state.fallback_mode_badges_visible();
        let status_visible = self.input_state.status_hud_effectively_visible();
        if self.input_state.frozen_active()
            && !self.zoom.active
            && self.config.ui.show_frozen_badge
            && !status_visible
            && fallback_visible
        {
            ui::render_frozen_badge_with_engine(self.render.ui_text(), ctx, width, height);
        }
        let mut offset = 0.0;
        if self.input_state.zoom_active()
            && !status_visible
            && !self.zoom_chip_visible()
            && fallback_visible
        {
            offset += ui::render_zoom_badge_with_engine(
                self.render.ui_text(),
                ctx,
                width,
                height,
                self.input_state.zoom_scale(),
                self.input_state.zoom_locked(),
            );
        }
        if self.input_state.boards.pan_enabled()
            && self.input_state.boards.show_pan_badge()
            && !self.input_state.board_is_transparent()
            && !status_visible
            && fallback_visible
        {
            offset += ui::render_pan_badge_with_engine(
                self.render.ui_text(),
                ctx,
                width,
                height,
                self.input_state.boards.active_frame().view_offset() != (0, 0),
                offset,
            );
        }
        if matches!(self.input_state.state, DrawingState::TextInput { .. })
            && self.input_state.text_editing.edit_target().is_some()
            && !status_visible
            && fallback_visible
        {
            ui::render_editing_badge_with_engine(self.render.ui_text(), ctx, width, height, offset);
        }
    }

    fn render_status_surfaces(
        &self,
        ctx: &cairo::Context,
        width: u32,
        height: u32,
        capture_picker: bool,
    ) {
        if !capture_picker && self.input_state.floating_badge_visible() {
            ui::render_page_badge_with_engine(
                self.render.ui_text(),
                ctx,
                width,
                height,
                self.input_state.boards.active_index(),
                self.input_state.boards.board_count(),
                self.input_state.board_name(),
                self.input_state.boards.active_page_index(),
                self.input_state.boards.page_count(),
            );
        }
        if self.input_state.ui_visibility.show_status_bar {
            ui::render_status_bar_with_resources(
                self.render.ui_text(),
                ctx,
                self.render.theme(),
                &self.input_state,
                &self.config.ui.status_bar_style,
                width,
                height,
            );
            if let Some(tooltip) = self.input_state.status_hud.tooltip() {
                ui::draw_tooltip(self.render.ui_text(), ctx, tooltip.text, tooltip.rect);
            }
        }
        if !capture_picker && self.zoom_chip_visible() {
            ui::render_zoom_chip_with_resources(
                self.render.ui_text(),
                ctx,
                self.render.theme(),
                &self.input_state,
                &self.config.ui.status_bar_style,
                width,
                height,
            );
        }
        if !capture_picker && self.input_state.input_hud_visible() {
            ui::render_input_hud_with_engine(
                self.render.ui_text(),
                ctx,
                &self.input_state,
                &self.config.ui.status_bar_style,
                width,
                height,
            );
        }
    }

    fn render_help_and_pickers(
        &mut self,
        ctx: &cairo::Context,
        width: u32,
        height: u32,
        capture_picker: bool,
    ) {
        if !capture_picker && self.input_state.help_overlay.is_visible() {
            let result = {
                let (theme, caches, engine, content_cache) = self.render.help_parts_mut();
                let content = content_cache.get_or_build(
                    &self.input_state,
                    HelpContentOptions {
                        frozen_enabled: self.frozen.enabled(),
                        context_filter: self.config.ui.help_overlay_context_filter,
                        board_enabled: self.input_state.boards.board_count() > 1,
                        capture_enabled: self.config.capture.enabled,
                    },
                );
                let mut render = crate::ui::UiRenderCtx {
                    cairo: ctx,
                    theme,
                    caches,
                };
                ui::render_help_overlay_result_with_content(
                    engine,
                    &mut render,
                    &self.config.ui.help_overlay_style,
                    width,
                    height,
                    self.input_state.help_overlay.page(),
                    content,
                    self.input_state.help_overlay.query(),
                    self.input_state.help_overlay.scroll(),
                    self.input_state.help_overlay.is_quick_mode(),
                    self.input_state.help_overlay.shows_unbound(),
                )
            };
            self.input_state.help_overlay.install_render_result(result);
        }
        if !capture_picker && self.input_state.is_board_picker_open() {
            self.input_state
                .update_board_picker_layout(ctx, width, height);
            let (caches, ui_caches, engine, measurer) = self.render.draw_ui_text_parts_mut();
            let mut render = crate::draw::RenderCtx::new(ctx, caches);
            ui::render_board_picker_with_halo(
                engine,
                measurer,
                &mut ui_caches.thumbnails,
                &mut render,
                &self.input_state,
                width,
                height,
                self.config.drawing.text_halo_enabled,
            );
        } else {
            self.input_state.clear_board_picker_layout();
        }
        if !capture_picker && self.input_state.is_color_picker_popup_open() {
            self.input_state
                .update_color_picker_popup_layout(width, height);
            ui::render_color_picker_popup_with_engine(
                self.render.ui_text(),
                ctx,
                &self.input_state,
                width,
                height,
            );
        } else {
            self.input_state.clear_color_picker_popup_layout();
        }
        if !capture_picker && self.input_state.is_font_picker_open() {
            ui::render_font_picker(ctx, &self.input_state, width, height);
        }
        if !capture_picker && self.input_state.is_precision_entry_open() {
            self.render_precision_entry(ctx, width, height);
        }
        if !capture_picker {
            self.render_eyedropper_loupe(ctx, width, height);
        }
        self.render_ocr_selection(ctx, width, height);
    }

    fn render_precision_entry(&mut self, ctx: &cairo::Context, width: u32, height: u32) {
        let snapshot = self.toolbar_snapshot();
        let (_, top_h) = toolbar::top_size(self.render.ui_text(), &snapshot);
        let top_offset = self.toolbar_chrome.top_offset();
        let anchor = (
            self.inline_top_base_x() + top_offset.0,
            self.inline_top_base_y() + top_offset.1 + f64::from(top_h) + 8.0,
        );
        ui::render_precision_entry_popup_with_engine(
            self.render.ui_text(),
            ctx,
            &self.input_state,
            width,
            height,
            anchor,
        );
    }

    fn render_radial_menu_and_feedback(
        &mut self,
        ctx: &cairo::Context,
        width: u32,
        height: u32,
        capture_picker: bool,
    ) {
        if !capture_picker && self.input_state.is_radial_menu_open() {
            self.input_state.update_radial_menu_layout(width, height);
            if self
                .input_state
                .radial_menu_mark_painted_if_due(Instant::now())
            {
                let (theme, caches, engine) = self.render.ui_parts_with_text_mut();
                let mut render = crate::ui::UiRenderCtx {
                    cairo: ctx,
                    theme,
                    caches,
                };
                ui::render_radial_menu_with_context(
                    engine,
                    &mut render,
                    &self.input_state,
                    width,
                    height,
                );
            }
        } else {
            self.input_state.clear_radial_menu_layout();
        }
        if !capture_picker {
            self.render_recognition_chip(ctx, width, height);
        }
        let toast_geometry = ui::render_ui_toast_with_engine(
            self.render.ui_text(),
            ctx,
            &self.input_state,
            width,
            height,
        );
        self.input_state.set_toast_geometry(
            toast_geometry.map(|geometry| geometry.0),
            toast_geometry.map_or([None, None], |geometry| geometry.1),
        );
        ui::render_preset_toast_with_engine(
            self.render.ui_text(),
            ctx,
            &self.input_state,
            width,
            height,
        );
        ui::render_blocked_feedback(ctx, &self.input_state, width, height);
    }

    fn render_properties_panel(
        &mut self,
        ctx: &cairo::Context,
        width: u32,
        height: u32,
        capture_picker: bool,
    ) {
        // Laid out in screen space from a zoom-aware anchor, so it draws over
        // a zoomed view too.
        if capture_picker || !self.input_state.is_properties_panel_open() {
            self.input_state.clear_properties_panel_layout();
            return;
        }
        self.input_state
            .update_properties_panel_layout_with_resources(
                self.render.ui_text(),
                self.render.text_measurer(),
                ctx,
                width,
                height,
            );
        ui::render_properties_panel_with_engine(
            self.render.ui_text(),
            ctx,
            &self.input_state,
            width,
            height,
        );
    }

    fn render_context_menu(&mut self, ctx: &cairo::Context, capture_picker: bool) {
        // Board and page menus open on top of the board picker, so the picker
        // must not hide this pass.
        if capture_picker {
            self.input_state.clear_context_menu_layout();
            return;
        }
        // An open menu was already laid out along with this frame's damage.
        if !self.input_state.is_context_menu_open() {
            self.input_state.clear_context_menu_layout();
        }
        ui::render_context_menu_with_engine(self.render.ui_text(), ctx, &self.input_state);
    }

    fn render_inline_toolbar_chrome(&mut self, ctx: &cairo::Context, capture_picker: bool) {
        if capture_picker
            || self.toolbar_chrome_suppressed()
            || !self.toolbar.is_visible()
            || !self.inline_toolbars_render_active()
        {
            return;
        }
        let snapshot = self.toolbar_snapshot();
        if self.toolbar.update_snapshot(&snapshot) {
            self.toolbar.mark_dirty();
        }
        self.render_inline_toolbars(ctx, &snapshot);
    }

    fn render_inline_and_modal_ui(
        &mut self,
        ctx: &cairo::Context,
        width: u32,
        height: u32,
        capture_picker: bool,
    ) {
        if self.input_state.region_state().purpose() == Some(RegionPurposeTag::Measure) {
            self.render_capture_picker(ctx, width, height);
        }
        self.render_ocr_scan(ctx, width, height);
        if capture_picker {
            self.onboarding_card.set_layout(None);
            return;
        }
        let card_layout = self.first_run_onboarding_card().map(|card| {
            ui::render_onboarding_card_with_engine(
                self.render.ui_text(),
                ctx,
                width,
                height,
                &card,
                self.onboarding_card.hovered(),
            )
        });
        let painted_card = card_layout.as_ref().and_then(|card| {
            super::ui_effect_damage::effect_rect(
                (card.x, card.y, card.width, card.height),
                width,
                height,
            )
        });
        self.render
            .ui_damage_mut()
            .record_painted(super::UiEffect::OnboardingCard, painted_card);
        self.onboarding_card.set_layout(card_layout);
        let palette_view = CommandPaletteView::prepare(&self.input_state, width, height);
        ui::paint_command_palette(
            self.render.theme(),
            self.render.ui_text(),
            ctx,
            &palette_view,
            width,
            height,
        );
    }

    /// The scan band while recognition runs, then the outcome card. The card
    /// reports what happened, never the recognized text: keeping screen
    /// contents out of application state is an invariant of `src/ocr`.
    fn render_ocr_scan(&self, ctx: &cairo::Context, width: u32, height: u32) {
        let Some(scan) = self.input_state.ocr_scan() else {
            return;
        };
        let now = Instant::now();
        if let Some((outcome, shown)) = scan.result(now) {
            ui::render_ocr_scan_result(
                self.render.ui_text(),
                ctx,
                scan.region(),
                outcome,
                shown,
                (width, height),
            );
        } else if let Some(progress) = scan.sweep_progress(now) {
            ui::render_ocr_scan_sweep(ctx, scan.region(), progress);
        } else if scan.is_scanning() {
            // Reduced motion: the region is still marked as being read, just
            // without a band travelling across it.
            ui::render_ocr_scan_still(ctx, scan.region());
        }
    }

    fn render_capture_picker(&self, ctx: &cairo::Context, width: u32, height: u32) {
        let purpose = self.input_state.region_state().purpose();
        if !self.input_state.region_is_active()
            || !purpose
                .is_some_and(|purpose| purpose.is_capture() || purpose == RegionPurposeTag::Measure)
        {
            return;
        }

        let measure_mode = purpose == Some(RegionPurposeTag::Measure);

        let options = match self.capture.region_phase() {
            RegionCapturePhase::Reserved(intent) => Some(intent.options()),
            RegionCapturePhase::Idle
            | RegionCapturePhase::Submitting(_)
            | RegionCapturePhase::Accepted => None,
        };
        let geometry = self.region_selection_geometry();
        let selection = if measure_mode {
            self.region_measure_selection()
        } else {
            geometry.map(|geometry| geometry.display_selection())
        };
        let (pointer_x, pointer_y) = self.pointer.position();
        let pointer = (f64::from(pointer_x), f64::from(pointer_y));
        let measurement = (measure_mode
            || options.is_some_and(|options| options.show_size_readout()))
        .then(|| self.region_picker_measurement(pointer))
        .flatten()
        .map(|measurement| match measurement {
            RegionPickerMeasurement::Point { x, y } => format!("{x}, {y}"),
            RegionPickerMeasurement::Size { width, height } => {
                ui::capture_size_text((width, height))
            }
        });
        let region_state = self.input_state.region_state();
        let action_bar = if region_state.is_review() {
            geometry.map(|geometry| {
                RegionActionBar::place(geometry.display_selection(), (width, height))
            })
        } else {
            None
        };
        let hovered_action: Option<RegionAction> = action_bar.and_then(|bar| bar.hit(pointer));
        // Grips belong to the reviewed rectangle, not the window-mode
        // candidate, so they follow `region_selection_geometry` rather than
        // the effective selection the scrim cuts out.
        let resize_handles = (region_state.is_review()
            && !self.region_review_crop_locked()
            && !self.region_cut_mode_armed())
        .then(|| geometry.map(|geometry| RegionResizeHandles::place(geometry.display_selection())));
        let resize_handles = resize_handles.flatten();
        // A grip sitting under the action bar is painted over by it, so the
        // bar's hover wins the pointer.
        let hovered_handle = (hovered_action.is_none()
            && !action_bar.is_some_and(|bar| bar.contains(pointer)))
        .then(|| resize_handles.and_then(|handles| handles.hit(pointer)))
        .flatten();
        let loupe_enabled = options.is_some_and(|options| options.show_loupe())
            && (region_state.is_selecting() || region_state.is_review())
            && !self.region_review_loupe_suppressed();
        let loupe_source = if loupe_enabled {
            self.region_picker_source_token().and_then(|token| {
                let source = displayed_screen_image(
                    &self.zoom,
                    &self.frozen,
                    self.input_state.board_is_transparent(),
                )?;
                screen_source_is(&token, &source, &self.zoom, &self.frozen, (width, height))
                    .then_some((source, token))
            })
        } else {
            None
        };
        let loupe = loupe_source.as_ref().and_then(|(_source, token)| {
            let image_point = image_point_for_screen_point(token, pointer);
            RegionCaptureLoupeVisual::when_enabled(
                loupe_enabled,
                pointer,
                (image_point.x, image_point.y),
            )
        });
        let window = crate::ui::RegionCaptureWindowVisual {
            available: self.region_window_snap_available(),
            active: self.region_window_snap_active(),
            targets: self.region_window_snap_display_selections(),
            highlighted_target: self.region_window_snap_highlighted_index(),
        };

        ui::render_region_capture_picker(
            self.render.ui_text(),
            ctx,
            width,
            height,
            &crate::ui::RegionCapturePickerVisual {
                selection,
                pointer,
                measurement: measurement.as_deref(),
                show_scrim: !measure_mode,
                review: region_state.is_review(),
                resize_handles,
                hovered_handle,
                show_legend: options.is_some_and(|options| options.show_legend())
                    && !self.region_picker_legend_dismissed(),
                loupe,
                action_bar,
                hovered_action,
                include_drawings: self.region_picker_include_drawings(),
                cut: crate::ui::RegionCaptureCutVisual {
                    preview: self.region_cut_preview_pixels().and_then(|pixels| {
                        Some(crate::ui::RegionCutPreviewVisual {
                            pixels,
                            display: self.region_cut_displayed_selection()?,
                        })
                    }),
                    drag: self
                        .region_cut_drag_overlay()
                        .map(|(axis, band)| RegionCutDragVisual { axis, band }),
                    availability: self.region_cut_availability(),
                    cut_armed: self.region_cut_mode_armed(),
                    status: self.region_cut_status(),
                },
                window,
            },
            |image_x, image_y| {
                loupe_source.as_ref().and_then(|(source, _token)| {
                    eyedropper::sample_at(source.image, image_x, image_y)
                })
            },
        );
    }

    pub(super) fn cursor_chrome_position(&self) -> (f64, f64) {
        self.stylus_hover_cursor_position().unwrap_or_else(|| {
            let (x, y) = self.pointer.position();
            (f64::from(x), f64::from(y))
        })
    }

    pub(in crate::backend::wayland) fn cursor_zoom_scale(&self) -> f64 {
        if self.zoom.active {
            self.zoom.scale.max(f64::MIN_POSITIVE)
        } else {
            1.0
        }
    }

    /// The render-time and damage-time gate for the brush eraser cursor outline.
    ///
    /// Shown while the brush eraser is active on the canvas (both hovering and
    /// dragging) so the user can see the exact cleared area before and during a
    /// stroke. Hidden in stroke mode (which highlights whole strokes instead),
    /// while panning, over toolbars/popups, and during capture pickers.
    pub(in crate::backend::wayland) fn eraser_brush_outline_eligible(&self) -> bool {
        if self.capture_picker_chrome_suppressed()
            || self.zoom.panning
            || self.pointer.board_pan_active()
            || self.input_state.style.eraser_mode != EraserMode::Brush
            || self.input_state.active_tool() != Tool::Eraser
        {
            return false;
        }

        match self.input_state.state {
            DrawingState::Idle => {
                self.has_cursor_focus()
                    && !self.cursor_blocked_by_toolbar()
                    && self.input_state.engaged_modal().is_none()
                    && !self.input_state.screen_modal_is_active()
            }
            DrawingState::Drawing {
                tool: Tool::Eraser, ..
            } => true,
            _ => false,
        }
    }

    /// The render-time gate for the mouse-anchored tool-preview bubble: it is
    /// drawn only for eligible idle states, with cursor focus and no toolbar
    /// blocking. Shared by the render pass (above) and the pointer handler so
    /// idle-motion damage and the actual draw can never disagree about whether
    /// the bubble is visible.
    pub(in crate::backend::wayland) fn mouse_tool_preview_eligible(&self) -> bool {
        self.input_state.ui_visibility.show_tool_preview
            && self.has_cursor_focus()
            && !self.cursor_blocked_by_toolbar()
            && !self.input_state.canvas_press_dismisses_popup()
            && matches!(
                self.input_state.state,
                DrawingState::Idle | DrawingState::PendingTextClick { .. }
            )
    }

    /// The render/damage/hit-test gate for the interactive bottom-right zoom
    /// chip: shown whenever zoom actions and the persisted `show_zoom_chip`
    /// master preference are enabled and the `zoom_chip_display` policy allows
    /// it. Like the status bar,
    /// the chip is a PERSISTENT fixed-corner control, not a cursor-follower, so
    /// it is deliberately NOT gated on cursor focus or toolbar blocking: gating
    /// it that way regressed the zoom readout to nothing whenever the pointer
    /// sat over the toolbar or off-surface (e.g. while clicking the Canvas
    /// popover's Zoom buttons). Effective chip visibility is also the fallback
    /// suppression gate, so outside Focus Mode exactly one zoom indicator shows
    /// in every state — never zero, never two. Focus Mode intentionally hides
    /// both the chip and its fallback badges. Otherwise, hiding the chip via
    /// `ToggleZoomChip` hands the readout to the status-HUD badge when the bar is
    /// visible, or the passive top-corner badge when it is hidden. Shared by the
    /// render pass, the damage collector (which caches the layout), and the
    /// pointer/touch press guards, so all three agree on whether the chip exists
    /// this frame.
    pub(in crate::backend::wayland) fn zoom_chip_visible(&self) -> bool {
        self.input_state.zoom_chip_enabled()
    }

    fn apply_cursor_overlay_redraw(&mut self, redraw: CursorOverlayRedraw) {
        if !redraw.redraw {
            return;
        }

        if redraw.rects.is_empty() {
            self.input_state.dirty_tracker.mark_full();
        } else {
            for rect in redraw.rects {
                self.input_state.dirty_tracker.mark_rect(rect);
            }
        }
        self.input_state.needs_redraw = true;
    }

    /// Damage the previous and current mouse-anchored cursor overlays (tool
    /// preview bubble and brush eraser outline) so they track pointer motion
    /// from `prev` to `next` (screen-space, matching the pointer runtime
    /// position).
    ///
    /// Only mouse-anchored overlays are handled here: when a stylus is hovering
    /// the overlays follow the stylus position instead, and the tablet frame
    /// handler owns that damage via `mark_stylus_hover_cursor_dirty`.
    pub(in crate::backend::wayland) fn mark_mouse_cursor_chrome_dirty(
        &mut self,
        prev: (i32, i32),
        next: (i32, i32),
    ) {
        if self.stylus_hover_cursor_position().is_some() {
            return;
        }

        let prev_f = (f64::from(prev.0), f64::from(prev.1));
        let next_f = (f64::from(next.0), f64::from(next.1));
        let width = self.surface.width();
        let height = self.surface.height();

        let preview = mouse_tool_preview_redraw(
            self.mouse_tool_preview_eligible(),
            self.input_state.thickness_for_active_tool(),
            prev_f,
            next_f,
            width,
            height,
        );
        self.apply_cursor_overlay_redraw(preview);

        let outline = eraser_brush_outline_redraw(
            self.eraser_brush_outline_eligible(),
            self.input_state.style.eraser_size,
            self.cursor_zoom_scale(),
            prev_f,
            next_f,
            width,
            height,
        );
        self.apply_cursor_overlay_redraw(outline);
    }
}
