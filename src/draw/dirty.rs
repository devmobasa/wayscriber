//! Dirty region tracking for incremental rendering.
//!
//! Collects axis-aligned rectangles that need repainting between frames.

use std::mem;

use super::Shape;
use crate::draw::TextMeasurer;
use crate::util::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirtyFullReason {
    CanvasClear,
    FirstRunOnboarding,
    InlineToolbar,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirtyRegionReport {
    pub regions: Vec<Rect>,
    pub full_reason: Option<DirtyFullReason>,
}

/// Tracks dirty rectangles accumulated between renders.
#[derive(Debug, Clone)]
pub struct DirtyTracker {
    regions: Vec<Rect>,
    has_unmapped_regions: bool,
    force_full: bool,
    force_full_reason: Option<DirtyFullReason>,
}

impl Default for DirtyTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl DirtyTracker {
    /// Creates a new, empty tracker with pre-allocated capacity.
    #[must_use]
    pub fn new() -> Self {
        Self {
            regions: Vec::with_capacity(8), // Typical frame has 4-8 dirty regions
            has_unmapped_regions: false,
            force_full: false,
            force_full_reason: None,
        }
    }

    /// Marks the entire surface as dirty. Clears any accumulated rectangles.
    pub fn mark_full(&mut self) {
        self.mark_full_with_reason(None);
    }

    pub fn mark_full_for(&mut self, reason: DirtyFullReason) {
        self.mark_full_with_reason(Some(reason));
    }

    fn mark_full_with_reason(&mut self, reason: Option<DirtyFullReason>) {
        self.force_full = true;
        self.force_full_reason = reason;
        self.regions.clear();
    }

    /// Adds a dirty rectangle if the tracker is not already full.
    pub fn mark_rect(&mut self, rect: Rect) {
        if rect.is_valid() && !self.force_full {
            self.has_unmapped_regions = true;
            self.regions.push(rect);
        }
    }

    /// Records bounds already mapped to the overlay's screen coordinates.
    pub(crate) fn mark_screen_rect(&mut self, rect: Rect) {
        if rect.is_valid() && !self.force_full {
            self.regions.push(rect);
        }
    }

    pub(crate) fn has_only_screen_regions(&self) -> bool {
        !self.force_full && !self.has_unmapped_regions && !self.regions.is_empty()
    }

    /// Adds a dirty rectangle when present.
    pub fn mark_optional_rect(&mut self, rect: Option<Rect>) {
        if let Some(rect) = rect {
            self.mark_rect(rect);
        }
    }

    /// Adds the bounding box for the given shape, or full damage if none is available.
    pub fn mark_shape(&mut self, shape: &Shape) {
        let measurer = TextMeasurer::default();
        self.mark_shape_with(shape, &measurer);
    }

    /// Adds bounds measured with the supplied owner, or full damage if unavailable.
    pub fn mark_shape_with(&mut self, shape: &Shape, measurer: &TextMeasurer) {
        match shape.bounding_box_with(measurer) {
            Some(rect) => self.mark_rect(rect),
            None => self.mark_full(),
        }
    }

    /// Drains the dirty regions gathered so far.
    ///
    /// When the full surface is marked, returns a single rectangle covering the
    /// entire surface; otherwise returns accumulated rectangles.
    #[allow(dead_code)]
    pub fn take_regions(&mut self, width: i32, height: i32) -> Vec<Rect> {
        self.take_region_report(width, height).regions
    }

    pub fn take_region_report(&mut self, width: i32, height: i32) -> DirtyRegionReport {
        self.has_unmapped_regions = false;
        if self.force_full {
            self.force_full = false;
            let full_reason = self.force_full_reason.take();
            self.regions.clear();
            if width > 0
                && height > 0
                && let Some(full) = Rect::new(0, 0, width, height)
            {
                return DirtyRegionReport {
                    regions: vec![full],
                    full_reason,
                };
            }
            DirtyRegionReport {
                regions: Vec::new(),
                full_reason,
            }
        } else {
            self.force_full_reason = None;
            self.regions.retain(Rect::is_valid);
            DirtyRegionReport {
                regions: mem::take(&mut self.regions),
                full_reason: None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::{Color, Shape};

    #[test]
    fn mapped_damage_is_only_safe_until_mixed_with_unmapped_damage() {
        let mut tracker = DirtyTracker::new();
        let rect = Rect::new(1, 2, 3, 4).unwrap();

        tracker.mark_screen_rect(rect);
        assert!(tracker.has_only_screen_regions());
        tracker.mark_rect(rect);
        assert!(!tracker.has_only_screen_regions());
        let _ = tracker.take_region_report(100, 100);

        tracker.mark_screen_rect(rect);
        assert!(tracker.has_only_screen_regions());
        tracker.mark_full();
        assert!(!tracker.has_only_screen_regions());
    }

    #[test]
    fn mark_shape_records_rectangles() {
        let mut tracker = DirtyTracker::new();
        tracker.mark_shape(&Shape::Line {
            x1: 0,
            y1: 0,
            x2: 10,
            y2: 10,
            color: Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            thick: 2.0,
        });

        let rects = tracker.take_regions(100, 100);
        assert_eq!(rects.len(), 1);
        assert!(rects[0].width > 0);
        assert!(rects[0].height > 0);
    }

    #[test]
    fn mark_full_takes_precedence() {
        let mut tracker = DirtyTracker::new();
        tracker.mark_shape(&Shape::Rect {
            x: 5,
            y: 5,
            w: 10,
            h: 10,
            fill: false,
            fill_color: None,
            color: Color {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            thick: 2.0,
        });
        tracker.mark_full();
        tracker.mark_shape(&Shape::Rect {
            x: 20,
            y: 20,
            w: 15,
            h: 15,
            fill: false,
            fill_color: None,
            color: Color {
                r: 0.0,
                g: 1.0,
                b: 0.0,
                a: 1.0,
            },
            thick: 2.0,
        });

        let rects = tracker.take_regions(200, 100);
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0], Rect::new(0, 0, 200, 100).unwrap());
    }

    #[test]
    fn mark_rect_ignores_invalid_rectangles() {
        let mut tracker = DirtyTracker::new();
        tracker.mark_rect(Rect {
            x: 0,
            y: 0,
            width: 0,
            height: 5,
        });
        let rects = tracker.take_regions(100, 100);
        assert!(rects.is_empty());
    }

    #[test]
    fn mark_optional_rect_only_adds_when_present() {
        let mut tracker = DirtyTracker::new();
        tracker.mark_optional_rect(None);
        tracker.mark_optional_rect(Rect::new(1, 2, 3, 4));
        let rects = tracker.take_regions(100, 100);
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0], Rect::new(1, 2, 3, 4).unwrap());
    }

    #[test]
    fn take_region_report_exposes_full_reason_and_drains_it() {
        let mut tracker = DirtyTracker::new();
        tracker.mark_full_for(DirtyFullReason::CanvasClear);

        let report = tracker.take_region_report(100, 50);
        assert_eq!(report.regions, vec![Rect::new(0, 0, 100, 50).unwrap()]);
        assert_eq!(report.full_reason, Some(DirtyFullReason::CanvasClear));

        let drained = tracker.take_region_report(100, 50);
        assert!(drained.regions.is_empty());
        assert_eq!(drained.full_reason, None);
    }
}
