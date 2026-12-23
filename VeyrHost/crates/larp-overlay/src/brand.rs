//! The Veyr mark: two strokes that meet in a point.

use crate::{Canvas, Point, Theme};

/// Draws the mark `width` wide with its top left corner at `at`.
pub(crate) fn mark(canvas: &mut Canvas, theme: &Theme, at: Point, width: f32) {
    let unit = width / 19.0;
    let shape = |points: [(f32, f32); 4]| points.map(|(x, y)| Point::new(at.x + x * unit, at.y + y * unit));
    canvas.polygon(&shape([(0.0, 0.0), (4.0, 0.0), (11.5, 15.0), (7.5, 15.0)]), theme.accent);
    canvas.polygon(&shape([(15.0, 0.0), (19.0, 0.0), (11.5, 15.0), (7.5, 15.0)]), theme.ok);
}
