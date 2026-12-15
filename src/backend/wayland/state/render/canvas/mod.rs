mod background;
mod context;
mod overlays;
mod text;

use crate::domain::BoardGrid;
use crate::draw;
use crate::draw::{
    DrawnShape, RenderCaches, SpotlightMagnifierOutcome, SpotlightMagnifierSource, SpotlightPass,
    TextMeasurer,
};
use crate::input::state::{SpotlightFrameRegions, Toast, ToastPriority};
use crate::input::tool::ProvisionalToolStroke;
use crate::util::Rect;

use super::super::WaylandState;
use super::super::perf::PerfRenderBreakdown;
use super::plan::LayerCacheUse;
use crate::i18n::tr;
use anyhow::Result;
pub(super) use context::CanvasRenderCtx;
use log::debug;
use std::time::Instant;

const SPOTLIGHT_MAGNIFIER_TOAST_SOURCE: &str = "spotlight-magnifier";

impl WaylandState {
    /// Answers one user action that asked for magnification the current
    /// surface cannot supply.
    ///
    /// Deliberately not deduped against the render loop's flag: the request is
    /// already coalesced to one per drained batch of input events, and the
    /// spec asks for a warning per *action*. Sharing the render flag would
    /// silence every action after the first for as long as the source stayed
    /// unavailable — which, on a transparent board, is the whole session.
    pub(in crate::backend::wayland) fn show_spotlight_magnifier_feedback_if_unavailable(&mut self) {
        let source = self.current_spotlight_magnifier_source();
        if source.is_complete() {
            return;
        }
        self.push_spotlight_magnifier_toast(tr(
            "Freeze the screen to preview Spotlight magnification.",
        ));
        // This toast already says what the standing page warning would, so
        // adopt its dedup key: the next frame must not repeat it.
        self.spotlight.note_page_source(source, true, true);
    }

    /// Warns once for magnified Spotlights the user arrived at rather than
    /// made — a page switch, a board switch, a restored session, an undo.
    ///
    /// Those have no originating action to hang a warning on, so the state is
    /// noticed here instead. The dedup key is the availability itself, so the
    /// warning repeats only once that changes, and a frame that cannot show
    /// transients does not record one the user never saw.
    fn warn_once_for_arrived_unavailable_magnification(
        &mut self,
        has_magnified_region: bool,
        source: SpotlightMagnifierSource,
        show_toast: bool,
    ) {
        if self
            .spotlight
            .note_page_source(source, has_magnified_region, show_toast)
        {
            self.push_spotlight_magnifier_toast(tr(
                "This page has magnified Spotlights. Freeze the screen to preview them.",
            ));
        }
    }

    /// Emits one warning per continuous run of failing frames.
    ///
    /// The dedup flag is armed only when a toast was actually shown. Frames
    /// that suppress transients — every frame while the capture picker is
    /// open — must not arm it, or the next real warning would be swallowed as
    /// a duplicate of a toast the user never saw.
    fn push_spotlight_magnifier_warning(&mut self, message: &str, show_toast: bool) {
        if self.spotlight.render_warning_due(show_toast) {
            self.push_spotlight_magnifier_toast(message);
        }
    }

    fn push_spotlight_magnifier_toast(&mut self, message: &str) {
        self.input_state.push_toast(
            ToastPriority::Critical,
            SPOTLIGHT_MAGNIFIER_TOAST_SOURCE,
            Toast::warning(message),
        );
    }

    pub(super) fn render_canvas_layer(
        &mut self,
        canvas: &CanvasRenderCtx<'_>,
        mut perf: Option<&mut PerfRenderBreakdown>,
    ) -> Result<()> {
        let ctx = canvas.cairo;
        let width = canvas.geometry.width;
        let height = canvas.geometry.height;
        let scale = canvas.geometry.scale;
        let phys_width = canvas.geometry.physical_width;
        let phys_height = canvas.geometry.physical_height;
        let now = canvas.now;
        let damage_world = canvas.damage_world;
        let render_transients = canvas.canvas.render_transients;
        let canvas_transform_active = canvas.canvas.transform_active;
        let (canvas_origin_x, canvas_origin_y) = canvas.canvas.origin;
        let shapes_total = self.input_state.boards.active_frame().shapes.len();
        let text_halo_enabled = canvas.canvas.text_halo_enabled;

        // A partial miss replays only the damaged area and retains the surface
        // for the next full repaint.
        let layer_cache_start = perf.as_ref().map(|_| Instant::now());
        let layer_cache_ready = match canvas.canvas.layer_cache {
            LayerCacheUse::Off => {
                self.render.canvas_layer_cache_mut().clear();
                false
            }
            LayerCacheUse::ReuseOnly => {
                let inputs = self.canvas_layer_inputs(width, height, scale);
                let shapes = &self.input_state.boards.active_frame().shapes;
                self.render.canvas_layer_cache().is_current(shapes, inputs)
            }
            LayerCacheUse::ReuseOrRebuild => {
                let inputs = self.canvas_layer_inputs(width, height, scale);
                let shapes = &self.input_state.boards.active_frame().shapes;
                let (cache, draw_caches, measurer) = self.render.canvas_draw_parts_mut();
                cache.ensure(measurer, draw_caches, shapes, inputs)
            }
        };
        if let (Some(perf), Some(layer_cache_start)) = (perf.as_mut(), layer_cache_start) {
            perf.stages.completed_shapes = perf
                .stages
                .completed_shapes
                .saturating_add(Instant::now().saturating_duration_since(layer_cache_start));
        }

        let background_start = perf.as_ref().map(|_| Instant::now());
        let mut eraser_ctx = self.render_canvas_background(
            ctx,
            scale,
            phys_width,
            phys_height,
            !canvas.canvas.draw_committed,
        )?;
        if let (Some(perf), Some(background_start)) = (perf.as_mut(), background_start) {
            perf.stages.background = perf
                .stages
                .background
                .saturating_add(Instant::now().saturating_duration_since(background_start));
        }

        // A capture picker always selects against the frozen desktop. When its
        // captured intent includes drawings, replay committed annotations over
        // that backdrop so the preview matches the exported PNG. The layer
        // cache stays disabled because its baked board background is not the
        // frozen capture. Turning the Review toggle off keeps only the raw
        // backdrop. Transient handles, provisional strokes, text previews,
        // hover effects, and click highlights remain suppressed in both cases.
        if !canvas.canvas.draw_committed {
            self.spotlight.note_frame(false);
            if let Some(perf) = perf.as_mut() {
                perf.shapes_total = shapes_total;
                perf.shapes_tested = 0;
                perf.shapes_rendered = 0;
                perf.canvas_layer_cache_used = false;
            }
            return Ok(());
        }

        // Scale subsequent drawing to logical coordinates
        let _ = ctx.save();
        if scale > 1 {
            ctx.scale(f64::from(scale), f64::from(scale));
        }

        if canvas_transform_active {
            let _ = ctx.save();
            if let Some(zoom_scale) = canvas.canvas.zoom_scale {
                ctx.scale(zoom_scale, zoom_scale);
            }
            ctx.translate(-canvas_origin_x, -canvas_origin_y);
        }

        let completed_shapes_start = perf.as_ref().map(|_| Instant::now());
        let (layer_cache, draw_caches, measurer) = self.render.canvas_draw_parts_mut();
        render_committed_canvas_shapes(
            measurer,
            &self.input_state.boards.active_frame().shapes,
            layer_cache,
            draw_caches,
            canvas,
            layer_cache_ready,
            &mut eraser_ctx,
            self.input_state.boards.active_board().spec.grid,
            perf.as_deref_mut(),
        )?;
        if let (Some(perf), Some(completed_shapes_start)) = (perf.as_mut(), completed_shapes_start)
        {
            perf.stages.completed_shapes = perf
                .stages
                .completed_shapes
                .saturating_add(Instant::now().saturating_duration_since(completed_shapes_start));
        }

        // Spotlights dim everything around themselves, so they cannot be drawn in
        // z-order like other shapes: one pass covering every region at once.
        //
        // It has to run *after* the committed shapes, not before them. Eraser
        // strokes clear their path and replay the original backdrop into it, so a
        // dim layer painted earlier would be punched away and every past erasure
        // would show as a bright trail outside the openings.
        //
        // One collection serves the dim pass, the magnifier pass, and the
        // arrival warning. The warning reads `committed_magnified` rather than
        // the region list, because a drag still under the pointer describes
        // nothing the page holds: cancelling it leaves nothing behind, and
        // completing it warns through its own action instead.
        let spotlight_cursor = render_transients.then(|| {
            let (screen_x, screen_y) = self.pointer.position();
            self.canvas_world_coords(f64::from(screen_x), f64::from(screen_y))
        });
        let SpotlightFrameRegions {
            regions: spotlight_regions,
            committed_magnified,
        } = self.input_state.spotlight_frame_regions(spotlight_cursor);
        let magnifier_source = eraser_ctx.magnifier_source();
        self.warn_once_for_arrived_unavailable_magnification(
            committed_magnified,
            magnifier_source,
            render_transients,
        );
        match draw::render_spotlight_magnification_pass(
            ctx,
            &spotlight_regions,
            self.input_state.style.spotlight_feather,
            magnifier_source,
            Some((phys_width, phys_height)),
            self.spotlight.scratch_mut(),
        ) {
            // A missing pixel source is a standing condition, not an event:
            // the toolbar carries the inline unavailable state, and the one
            // warning toast belongs to the user action that asked for
            // magnification (see `show_spotlight_magnifier_feedback_if_unavailable`).
            // Warning again from the render loop would fire on every frame.
            //
            // It also ends any run of render failures: the flag below tracks
            // failing *renders*, and a frame that never attempted one must not
            // leave it armed to swallow the next real failure.
            Ok(SpotlightMagnifierOutcome::SourceUnavailable) => {
                self.spotlight.clear_render_warning();
            }
            Ok(SpotlightMagnifierOutcome::AllocationFailed) => {
                self.push_spotlight_magnifier_warning(
                    tr("Spotlight magnification could not allocate its render buffer."),
                    render_transients,
                );
            }
            Err(error) => {
                log::warn!("Spotlight magnifier render failed: {error}");
                self.push_spotlight_magnifier_warning(
                    tr("Spotlight magnification could not be rendered."),
                    render_transients,
                );
            }
            Ok(SpotlightMagnifierOutcome::Rendered(metrics)) => {
                if let Some(perf) = perf.as_mut() {
                    perf.stages.spotlight_snapshot = perf
                        .stages
                        .spotlight_snapshot
                        .saturating_add(metrics.snapshot_time);
                    perf.stages.spotlight_paint = perf
                        .stages
                        .spotlight_paint
                        .saturating_add(metrics.paint_time);
                    perf.spotlight_regions = metrics.regions;
                    perf.spotlight_copied_pixels = metrics.copied_pixels;
                    perf.spotlight_strategy = Some(metrics.strategy);
                }
                self.spotlight.clear_render_warning();
            }
            Ok(SpotlightMagnifierOutcome::NotNeeded) => {
                self.spotlight.clear_render_warning();
            }
        }
        // Remember for the next frame's damage decision: once the last spotlight
        // is gone this buffer still carries its dim until a full repaint.
        self.spotlight.note_frame(!spotlight_regions.is_empty());
        draw::render_spotlight_pass(
            ctx,
            &spotlight_regions,
            SpotlightPass {
                dim_opacity: self.input_state.style.spotlight_dim_opacity,
                feather: self.input_state.style.spotlight_feather,
            },
        );

        if !render_transients {
            if canvas_transform_active {
                let _ = ctx.restore();
            }
            let _ = ctx.restore();
            return Ok(());
        }

        self.render_selection_overlays(ctx);

        let (mx, my) = self.canvas_world_coords(
            f64::from(self.pointer.position().0),
            f64::from(self.pointer.position().1),
        );
        let (hover_mx, hover_my) = self
            .stylus_hover_cursor_position()
            .map_or((mx, my), |(x, y)| self.canvas_world_coords(x, y));

        self.render_eraser_hover_halos(ctx, hover_mx, hover_my);

        // Finished laser ink sits over committed shapes and under whatever is
        // being drawn now. It is a transient, so captures and the capture
        // picker, which render without transients, never include it.
        self.input_state.render_laser_ink(ctx);

        let replay_ctx = eraser_ctx.replay_context();
        // Use the same canvas coordinates as provisional damage tracking.
        let (preview_x, preview_y) = self.input_state.canvas_pointer_position();
        let provisional = self
            .input_state
            .provisional_tool_stroke(preview_x, preview_y);
        let provisional_points = provisional_point_count(&provisional);
        let provisional_start = perf.as_ref().map(|_| Instant::now());
        let (caches, measurer) = self.render.draw_text_parts_mut();
        let mut render = crate::draw::RenderCtx::new(ctx, caches);
        let rendered_provisional = match provisional {
            ProvisionalToolStroke::BlurReplayPreview(params) => {
                render.render_blur_rect(params, &replay_ctx);
                true
            }
            _ => self.input_state.render_provisional_shape_for_damage(
                measurer,
                &mut render,
                preview_x,
                preview_y,
                damage_world,
                text_halo_enabled,
            ),
        };
        if let (Some(perf), Some(provisional_start)) = (perf.as_mut(), provisional_start) {
            perf.provisional_points = provisional_points;
            perf.stages.provisional = perf
                .stages
                .provisional
                .saturating_add(Instant::now().saturating_duration_since(provisional_start));
        }
        if rendered_provisional {
            debug!("Rendered provisional shape");
        }

        // Render text cursor/buffer if in text mode
        self.render_text_input_preview(canvas);

        self.input_state.render_highlight_tool_ring(ctx, mx, my);

        // Render click highlight overlays before UI so status/help remain legible
        self.input_state.render_click_highlights(ctx, now);

        if canvas_transform_active {
            let _ = ctx.restore();
        }

        let _ = ctx.restore();

        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
fn render_committed_canvas_shapes(
    measurer: &TextMeasurer,
    shapes: &[DrawnShape],
    layer_cache: &super::super::canvas_layer::CanvasLayerCache,
    draw_caches: &mut RenderCaches,
    canvas: &CanvasRenderCtx<'_>,
    layer_cache_ready: bool,
    eraser_ctx: &mut background::CanvasEraserContext,
    grid: BoardGrid,
    mut perf: Option<&mut PerfRenderBreakdown>,
) -> Result<()> {
    let ctx = canvas.cairo;
    let damage_world = canvas.damage_world;
    let text_halo_enabled = canvas.canvas.text_halo_enabled;
    if layer_cache_ready && layer_cache.blit(ctx) {
        debug!("Rendered committed shapes from layer cache");
        if let Some(perf) = perf.as_mut() {
            perf.shapes_total = shapes.len();
            perf.canvas_layer_cache_used = true;
        }
        return Ok(());
    }
    // A successful blit already includes the board paper. Build and paint its
    // source only on the direct path, including a failed-cache fallback.
    eraser_ctx.prepare_paper(ctx, grid)?;
    let replay_ctx = eraser_ctx.replay_context();
    debug!("Rendering {} completed shapes", shapes.len());
    if let Some(perf) = perf.as_mut() {
        perf.shapes_total = shapes.len();
    }
    let mut render = crate::draw::RenderCtx {
        cairo: ctx,
        caches: draw_caches,
    };
    let mut render_shape = |shape: &DrawnShape| {
        super::super::canvas_layer::render_committed_shape(
            measurer,
            &mut render,
            shape,
            &replay_ctx,
            text_halo_enabled,
        );
    };
    // Only an originally empty list requests unbounded replay. Nonempty
    // damage entirely outside the viewport needs no committed shapes.
    if damage_world.is_empty() {
        for shape in shapes {
            render_shape(shape);
        }
        if let Some(perf) = perf.as_mut() {
            perf.shapes_tested = shapes.len();
            perf.shapes_rendered = shapes.len();
        }
        return Ok(());
    }
    let Some(view) = canvas.canvas.visible_world_rect(canvas.geometry) else {
        return Ok(());
    };
    let Some(safe_bounds) = safe_shape_damage_bounds(damage_world, view) else {
        return Ok(());
    };
    let mut shapes_rendered = 0usize;
    for shape in shapes {
        if shape
            .bounding_box_with(measurer)
            .is_some_and(|bounds| rects_intersect(bounds, safe_bounds))
        {
            render_shape(shape);
            shapes_rendered += 1;
        }
    }
    if let Some(perf) = perf.as_mut() {
        perf.shapes_tested = shapes.len();
        perf.shapes_rendered = shapes_rendered;
    }
    Ok(())
}

fn right(rect: Rect) -> i64 {
    i64::from(rect.x) + i64::from(rect.width)
}

fn bottom(rect: Rect) -> i64 {
    i64::from(rect.y) + i64::from(rect.height)
}

fn safe_shape_damage_bounds(regions: &[Rect], view: Rect) -> Option<Rect> {
    // Union only visible regions. Two off-screen regions on opposite sides
    // of the board must not turn into a full viewport of work.
    let mut visible = regions
        .iter()
        .copied()
        .filter(|r| rects_intersect(*r, view));
    let first = visible.next()?;
    let (mut min_x, mut min_y) = (first.x, first.y);
    let (mut max_x, mut max_y) = (right(first), bottom(first));
    for region in visible {
        min_x = min_x.min(region.x);
        min_y = min_y.min(region.y);
        max_x = max_x.max(right(region));
        max_y = max_y.max(bottom(region));
    }

    // Clip before narrowing the span so a distant edge cannot truncate
    // visible damage. The result is at most as large as the view.
    let x = min_x.saturating_sub(2).max(view.x);
    let y = min_y.saturating_sub(2).max(view.y);
    Rect::new(
        x,
        y,
        i32::try_from((max_x + 2).min(right(view)) - i64::from(x)).ok()?,
        i32::try_from((max_y + 2).min(bottom(view)) - i64::from(y)).ok()?,
    )
}

fn rects_intersect(a: Rect, b: Rect) -> bool {
    i64::from(a.x) < right(b)
        && right(a) > i64::from(b.x)
        && i64::from(a.y) < bottom(b)
        && bottom(a) > i64::from(b.y)
}

fn provisional_point_count(stroke: &ProvisionalToolStroke<'_>) -> usize {
    match stroke {
        crate::input::tool::ProvisionalToolStroke::BorrowedFreehand { points, .. }
        | crate::input::tool::ProvisionalToolStroke::BorrowedPressureFreehand { points, .. }
        | crate::input::tool::ProvisionalToolStroke::BorrowedMarker { points, .. }
        | crate::input::tool::ProvisionalToolStroke::EraserPreview { points, .. }
        | crate::input::tool::ProvisionalToolStroke::Laser { points, .. }
        | crate::input::tool::ProvisionalToolStroke::Recognized { ink: points, .. } => points.len(),
        ProvisionalToolStroke::Shape(_)
        | ProvisionalToolStroke::BlurReplayPreview(_)
        | ProvisionalToolStroke::None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::{rects_intersect, safe_shape_damage_bounds};
    use crate::util::Rect;

    #[test]
    fn damage_union_covers_every_region() {
        let view = Rect::new(-100, -100, 200, 200).unwrap();
        assert_eq!(
            safe_shape_damage_bounds(
                &[
                    Rect::new(10, 20, 30, 40).unwrap(),
                    Rect::new(-5, 50, 20, 10).unwrap(),
                ],
                view
            ),
            Rect::new(-7, 18, 49, 44),
            "replay bounds include the two-pixel margin around every visible region"
        );
    }

    #[test]
    fn damage_margin_is_clipped_to_the_visible_canvas() {
        let damage = [Rect::new(0, 0, 10, 10).unwrap()];
        assert_eq!(
            safe_shape_damage_bounds(&damage, Rect::new(0, 0, 100, 100).unwrap()),
            Rect::new(0, 0, 12, 12),
            "clipping the top and left must not extend the opposite edges"
        );
        assert_eq!(
            safe_shape_damage_bounds(&damage, Rect::new(-95, 4, 100, 100).unwrap()),
            Rect::new(-2, 4, 7, 8),
            "only the visible portion of a panned region needs replay"
        );
    }

    #[test]
    fn opposite_offscreen_regions_do_not_trigger_replay() {
        let view = Rect::new(-12, 8, 100, 100).unwrap();
        let distant = [
            Rect::new(i32::MIN, i32::MIN, 10, 10).unwrap(),
            Rect::new(i32::MAX - 5, i32::MAX - 5, 10, 10).unwrap(),
        ];
        assert_eq!(
            safe_shape_damage_bounds(&distant, view),
            None,
            "damage outside the panned view needs no shape replay"
        );
    }

    #[test]
    fn damage_spanning_both_coordinate_limits_preserves_the_visible_union() {
        let view = Rect::new(-10, -10, 20, 20).unwrap();
        let damage = [
            Rect::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX).unwrap(),
            Rect::new(-1, -1, i32::MAX, i32::MAX).unwrap(),
        ];
        assert_eq!(
            safe_shape_damage_bounds(&damage, view),
            Some(view),
            "a union wider than i32 must cover both halves of the viewport"
        );
    }

    #[test]
    fn edge_touching_shape_is_outside_damage() {
        let damage = Rect::new(10, 10, 20, 20).unwrap();
        assert!(!rects_intersect(Rect::new(0, 10, 10, 5).unwrap(), damage));
        assert!(rects_intersect(Rect::new(9, 10, 2, 5).unwrap(), damage));
    }
}

#[cfg(test)]
mod resource_tests;
