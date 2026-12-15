use std::f64::consts;

use super::types::EraserReplayContext;
use crate::draw::Color;
use crate::draw::shape::{EraserBrush, EraserKind};

/// Render freehand stroke (polyline through points)
///
/// This function accepts a borrowed slice, avoiding clones for better performance.
/// Use this for rendering provisional shapes during drawing to prevent quadratic behavior.
pub fn render_freehand_borrowed<T: Copy + Into<f64>>(
    ctx: &cairo::Context,
    points: &[(T, T)],
    color: Color,
    thick: f64,
) {
    if points.is_empty() {
        return;
    }

    ctx.set_source_rgba(color.r, color.g, color.b, color.a);
    ctx.set_line_width(thick);
    ctx.set_line_cap(cairo::LineCap::Round);
    ctx.set_line_join(cairo::LineJoin::Round);

    // Start at first point
    let (x0, y0) = points[0];
    ctx.move_to(x0.into(), y0.into());

    // Draw lines through all points
    for &(x, y) in &points[1..] {
        ctx.line_to(x.into(), y.into());
    }

    let _ = ctx.stroke();
}

pub(crate) fn render_eraser_stroke(
    ctx: &cairo::Context,
    points: &[(i32, i32)],
    brush: &EraserBrush,
    eraser_ctx: &EraserReplayContext<'_>,
) {
    let Some((&start, rest)) = points.split_first() else {
        return;
    };

    let stroke_width = brush.size.max(1.0);
    let (cap, join) = match brush.kind {
        EraserKind::Circle => (cairo::LineCap::Round, cairo::LineJoin::Round),
        EraserKind::Rect => (cairo::LineCap::Square, cairo::LineJoin::Miter),
    };

    // Repeated samples can round to the same canvas pixel. A stationary
    // brush already defines its full footprint, so stroking its boundary
    // would erase another half-width on every side.
    let stationary = rest.iter().all(|&point| point == start);
    let (x, y) = (f64::from(start.0), f64::from(start.1));
    let draw_pass = || {
        ctx.new_path();
        if stationary {
            let half = stroke_width / 2.0;
            match brush.kind {
                EraserKind::Circle => ctx.arc(x, y, half, 0.0, consts::PI * 2.0),
                EraserKind::Rect => ctx.rectangle(x - half, y - half, stroke_width, stroke_width),
            }
            let _ = ctx.fill();
        } else {
            ctx.move_to(x, y);
            for &(px, py) in rest {
                ctx.line_to(f64::from(px), f64::from(py));
            }
            let _ = ctx.stroke();
        }
    };

    let _ = ctx.save();
    ctx.set_line_width(stroke_width);
    ctx.set_line_cap(cap);
    ctx.set_line_join(join);

    // Clear pass
    ctx.set_operator(cairo::Operator::Clear);
    draw_pass();

    // Paint background back into the cleared region, if available
    if let Some(pattern) = eraser_ctx.pattern {
        ctx.set_operator(cairo::Operator::Over);
        let _ = ctx.set_source(pattern);
        draw_pass();
    } else if let Some(color) = eraser_ctx.bg_color {
        ctx.set_operator(cairo::Operator::Over);
        ctx.set_source_rgba(color.r, color.g, color.b, color.a);
        draw_pass();
    }

    let _ = ctx.restore();
}

/// Render a marker stroke with soft edges and screen blending to mimic a physical highlighter.
pub fn render_marker_stroke_borrowed<T: Copy + Into<f64>>(
    ctx: &cairo::Context,
    points: &[(T, T)],
    color: Color,
    thick: f64,
) {
    if points.is_empty() {
        return;
    }

    // Reduce opacity to keep underlying text visible; clamp to avoid invisible strokes.
    let base_alpha = (color.a * 0.32).clamp(0.05, 0.85);
    let soft_width = (thick * 1.25).max(thick + 1.0);

    let draw_pass = |ctx: &cairo::Context, width: f64, alpha: f64| {
        ctx.set_source_rgba(color.r, color.g, color.b, alpha);
        ctx.set_line_width(width);
        ctx.set_line_cap(cairo::LineCap::Round);
        ctx.set_line_join(cairo::LineJoin::Round);
        let (x0, y0) = points[0];
        ctx.move_to(x0.into(), y0.into());
        for &(x, y) in &points[1..] {
            ctx.line_to(x.into(), y.into());
        }
        let _ = ctx.stroke();
    };

    ctx.save().ok();
    ctx.set_operator(cairo::Operator::Screen);
    // Soft outer pass for feathered edges
    draw_pass(ctx, soft_width, base_alpha * 0.7);
    // Core pass for body of the marker
    draw_pass(ctx, thick, base_alpha);
    ctx.restore().ok();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::BLUE;
    use cairo::{Context, Format, ImageSurface, SolidPattern};

    #[test]
    fn eraser_taps_stay_inside_the_brush_outline() {
        let green = SolidPattern::from_rgb(0.0, 1.0, 0.0);
        for (pattern, bg_color, erased) in [
            (None, None, 0),
            (None, Some(BLUE), 0xff00_00ff),
            (Some(green.as_ref()), Some(BLUE), 0xff00_ff00),
        ] {
            let replay = EraserReplayContext {
                pattern,
                surface: None,
                backdrop_cache_key: None,
                bg_color,
                logical_to_image_scale_x: 1.0,
                logical_to_image_scale_y: 1.0,
                logical_image_origin_x: 0.0,
                logical_image_origin_y: 0.0,
            };

            for kind in [EraserKind::Circle, EraserKind::Rect] {
                check_eraser_tap(kind, &[(32, 32)], &replay, erased);
                check_eraser_tap(kind, &[(32, 32), (32, 32)], &replay, erased);
            }
        }
    }

    fn check_eraser_tap(
        kind: EraserKind,
        points: &[(i32, i32)],
        replay: &EraserReplayContext<'_>,
        erased: u32,
    ) {
        let brush = EraserBrush { kind, size: 24.0 };
        let mut surface = ImageSurface::create(Format::ARgb32, 64, 64).unwrap();
        let ctx = Context::new(&surface).unwrap();
        ctx.set_source_rgb(1.0, 0.0, 0.0);
        ctx.paint().unwrap();
        ctx.rectangle(1.0, 1.0, 4.0, 4.0);

        render_eraser_stroke(&ctx, points, &brush, replay);
        drop(ctx);

        let stride = surface.stride() as usize;
        let data = surface.data().unwrap();
        let pixel = |x: usize, y: usize| {
            let offset = y * stride + x * 4;
            u32::from_ne_bytes(data[offset..offset + 4].try_into().unwrap())
        };
        let ink = 0xffff_0000;
        let corner = if kind == EraserKind::Rect {
            erased
        } else {
            ink
        };

        assert_eq!(pixel(32, 32), erased, "{kind:?} must clear the center");
        assert_eq!(pixel(42, 32), erased, "{kind:?} must reach the edge");
        assert_eq!(pixel(44, 32), ink, "{kind:?} exceeded its 12 px radius");
        assert_eq!(pixel(42, 42), corner, "{kind:?} must match its outline");
        assert_eq!(pixel(3, 3), ink, "{kind:?} must ignore a prior Cairo path");
    }
}
