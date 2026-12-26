//! The Veyr mark: a solid arm for the frame the game draws, and an arm of
//! rising slabs for the frames that follow it. Same shape as `brand/veyr-mark.svg`.

use crate::text::{self, Face, TextStyle};
use crate::{Canvas, Point, Theme};

/// The mark's own units: 120 x 104.
const WIDTH: f32 = 120.0;

/// Draws the mark `width` wide with its top left corner at `at`.
pub(crate) fn mark(canvas: &mut Canvas, theme: &Theme, at: Point, width: f32) {
    let unit = width / WIDTH;
    let mut shape = |points: &[(f32, f32)], colour| {
        let points: Vec<_> = points.iter().map(|&(x, y)| Point::new(at.x + x * unit, at.y + y * unit)).collect();
        canvas.polygon(&points, colour);
    };
    shape(&[(3.0, 3.0), (35.0, 3.0), (62.8, 65.0), (89.2, 65.0), (73.0, 101.0), (45.0, 101.0)], theme.accent);
    shape(&[(69.1, 34.0), (103.1, 34.0), (92.3, 58.0), (67.7, 58.0), (63.0, 47.5)], theme.accent.mix(theme.fg, 0.42));
    shape(&[(83.0, 3.0), (117.0, 3.0), (106.2, 27.0), (72.2, 27.0)], theme.fg);
}

/// The mark and the name beside it, centred on `middle`.
pub(crate) fn lockup(canvas: &mut Canvas, theme: &Theme, x: f32, middle: f32, width: f32) {
    let style = TextStyle::new(Face::Black, width * 0.72);
    mark(canvas, theme, Point::new(x, middle - width * 52.0 / WIDTH), width);
    canvas.text(Point::new(x + width * 1.28, text::baseline(middle, style)), "VEYR", style, theme.fg);
}
