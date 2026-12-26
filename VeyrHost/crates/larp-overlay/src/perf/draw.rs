use super::layout::{
    Block, COLUMN_GAP, COUNTER_GAP, FIGURE, LABEL, Layout, PAD, POOL_GAP, POOL_LABEL_X, ROW, TITLE, UNIT, VALUE,
    digits, gb, pool_rows,
};
use super::{FrameGeneration, Lows, Vram, graph};
use crate::text::{Face, TextStyle, baseline, fit, measure};
use crate::{Canvas, Picture, Point, Rect, Rgb, Theme, widgets};

impl Layout<'_> {
    pub fn draw(self, t: &Theme, scale: f32, opacity: u32) -> Picture {
        let mut canvas = Canvas::panel(self.size, scale, t.bg, opacity);
        for (r, block) in self.blocks {
            let y = r.center().y;
            match block {
                Block::Counter { real, shown, words } => counter(&mut canvas, t, r, real, shown, words),
                Block::Resolution(render, fg) => resolution(&mut canvas, t, r, render, fg),
                Block::Graph(view) => graph::draw(&mut canvas, t, r, view),
                Block::Lows(lows) => trio(&mut canvas, t, r, lows),
                Block::Limiter { heading, tip, urgent } => {
                    canvas.surface(r, 0.0, t.panel);
                    let edge = if urgent { t.danger } else { t.accent };
                    canvas.slab(Rect::new(r.x + 6.0, r.y + 10.0, 3.0, ROW - 3.0), 1.0, edge, edge);
                    let mut middle = r.y + 9.0 + ROW / 2.0;
                    for line in heading {
                        left(&mut canvas, PAD, middle, &line, TITLE, t.fg);
                        middle += ROW;
                    }
                    for line in tip {
                        left(&mut canvas, PAD, middle, &line, LABEL, t.muted);
                        middle += ROW;
                    }
                }
                Block::Meter { label, value, fraction, warn } => {
                    let bar = Rect::new(r.x + 106.0, y - 2.5, r.width - 106.0 - 72.0, 5.0);
                    if let Some(f) = fraction.filter(|f| f.is_finite()) {
                        widgets::meter(&mut canvas, t, bar, f.clamp(0.0, 1.0), false);
                    }
                    left(&mut canvas, r.x, y, label, LABEL, t.muted);
                    let colour = if warn { t.warn } else { t.fg };
                    right(&mut canvas, r.right(), y, &fit(&value, VALUE, 62.0), VALUE, colour);
                }
                Block::Line { label, value, warn } => {
                    let end = left(&mut canvas, r.x, y, label, LABEL, t.muted);
                    let width = if label.is_empty() { r.width } else { r.right() - end - 10.0 };
                    let colour = if warn { t.warn } else { t.fg };
                    right(&mut canvas, r.right(), y, &fit(&value, VALUE, width), VALUE, colour);
                }
                Block::Memory(vram) => memory(&mut canvas, t, r, vram),
                Block::Divider => canvas.fill(r, t.line),
            }
        }
        canvas.finish(8.0)
    }
}

pub(super) fn left(c: &mut Canvas, x: f32, y: f32, text: &str, style: TextStyle, colour: Rgb) -> f32 {
    x + c.text(Point::new(x, baseline(y, style)), text, style, colour)
}

pub(super) fn right(c: &mut Canvas, x: f32, y: f32, text: &str, style: TextStyle, colour: Rgb) -> f32 {
    let start = x - measure(text, style);
    left(c, start, y, text, style, colour);
    start
}

/// White is what the game renders. Green is what reaches the screen with
/// frame generation, and only shows while it runs.
fn counter(c: &mut Canvas, t: &Theme, r: Rect, real: Option<f32>, shown: Option<f32>, words: bool) {
    let mut style = FIGURE;
    if words {
        style.size = 34.0;
    }
    let y = if words { r.y + 15.0 } else { r.center().y };
    let under = r.bottom() - ROW / 2.0;
    let part = |c: &mut Canvas, x: f32, fps, colour, word: &str| {
        let end = left(c, x, y, &digits(fps), style, colour);
        if words { end.max(left(c, x, under, word, LABEL, t.muted)) } else { end }
    };
    let mut x = part(c, r.x, real, t.fg, "Rendered");
    if shown.is_some() {
        x = part(c, x + if words { 28.0 } else { COUNTER_GAP }, shown, t.ok, "With frame generation");
    }
    if !words {
        // The unit stands on the baseline of the figures.
        c.text(Point::new(x + 6.0, baseline(y, style)), "FPS", UNIT, t.muted);
    }
}

pub(super) fn low(ms: f32) -> String {
    if ms.is_finite() && ms > 0.0 {
        format!("{:.0}", (1000.0 / ms).min(9999.0))
    } else {
        "-".to_owned()
    }
}

fn badge(fg: &FrameGeneration) -> String {
    let backend = if fg.backend.is_empty() { "Frame gen" } else { &fg.backend };
    let ratio = fg.ratio;
    let nearest = ratio.round();
    if (nearest - 0.15..=nearest + 0.15).contains(&ratio) {
        format!("{backend} {nearest:.0}x")
    } else {
        format!("{backend} {ratio:.1}x")
    }
}

fn resolution(c: &mut Canvas, t: &Theme, r: Rect, render: Option<([u32; 2], [u32; 2])>, fg: Option<&FrameGeneration>) {
    let y = r.center().y;
    let mut end = r.right();
    if let Some(fg) = fg {
        let width = if render.is_some() { r.width * 0.4 } else { r.width };
        end = right(c, end, y, &fit(&badge(fg), VALUE, width), VALUE, t.fg) - 10.0;
    }
    if let Some(([w, h], [ow, oh])) = render {
        let from = fit(&format!("{w}×{h}"), VALUE, (end - r.x) * 0.5);
        let x = left(c, r.x, y, &from, VALUE, t.fg);
        left(c, x, y, &fit(&format!(" to {ow}×{oh}"), LABEL, end - x), LABEL, t.muted);
    }
}

fn trio(c: &mut Canvas, t: &Theme, r: Rect, lows: Lows) {
    let labels = ["1% low", "0.1% low", "Longest, last minute"];
    let figures = [low(lows.one_percent_ms), low(lows.tenth_percent_ms), format!("{:.1} ms", lows.longest_ms)];
    let widths = labels.map(|s| measure(s, LABEL));
    let gap = (r.width - widths.iter().sum::<f32>()) / 2.0;
    let style = TextStyle::new(Face::Bold, 16.0);
    let mut x = r.x;
    for ((label, value), width) in labels.into_iter().zip(figures).zip(widths) {
        left(c, x, r.y + ROW / 2.0, label, LABEL, t.muted);
        let value = fit(&value, style, (r.right() - x).min(width + gap - 4.0));
        left(c, x, r.bottom() - ROW / 2.0, &value, style, t.fg);
        x += width + gap;
    }
}

fn memory(c: &mut Canvas, t: &Theme, r: Rect, vram: &Vram) {
    let y = r.y + ROW / 2.0;
    left(c, r.x, y, "VRAM", LABEL, t.muted);
    let target = vram.target.filter(|&n| n > 0).unwrap_or(vram.budget);
    let of = if target > 0 { format!(" of {:.1} GB", gb(target)) } else { " GB".into() };
    let end = right(c, r.right(), y, &of, LABEL, t.muted);
    let colour = if target > 0 && vram.used > target { t.warn } else { t.fg };
    right(c, end, y, &format!("{:.1}", gb(vram.used)), VALUE, colour);

    let bar = Rect::new(r.x, r.y + ROW + 6.0, r.width, 8.0);
    widgets::vram_bar(c, t, bar, vram);
    let mut index = 0;
    let mut y = bar.bottom() + 8.0 + ROW / 2.0;
    for row in pool_rows(&vram.pools, r.width) {
        let column = if row.len() == 1 { r.width } else { (r.width - COLUMN_GAP) / 2.0 };
        let mut x = r.x;
        for pool in row {
            let colour = widgets::segment_colour(t, index, vram.pools.len());
            c.slab(Rect::new(x, y - 4.0, 8.0, 8.0), 1.0, colour, colour);
            let amount = fit(&format!("{:.1}", gb(pool.bytes)), VALUE, column * 0.5);
            let end = right(c, x + column, y, &amount, VALUE, t.fg);
            let label = fit(&pool.name, LABEL, end - x - POOL_LABEL_X - POOL_GAP);
            left(c, x + POOL_LABEL_X, y, &label, LABEL, t.muted);
            index += 1;
            x += column + COLUMN_GAP;
        }
        y += ROW + 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_badge_snaps_near_whole_multipliers() {
        let badge_for = |backend: &str, ratio| badge(&FrameGeneration { backend: backend.into(), ratio, fps: 124.0 });
        for ratio in [1.85, 2.0, 2.15] {
            assert_eq!(badge_for("DLSS", ratio), "DLSS 2x");
        }
        assert_eq!(badge_for("FSR", 3.0), "FSR 3x");
        assert_eq!(badge_for("DLSS", 3.99), "DLSS 4x");
        assert_eq!(badge_for("XeSS", 1.6), "XeSS 1.6x");
        assert_eq!(badge_for("", 2.0), "Frame gen 2x");
    }
}

