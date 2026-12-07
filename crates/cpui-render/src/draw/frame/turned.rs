//! Text drawn turned: shaped and rasterized as [`Frame::text`] draws it, the glyphs' coverage
//! gathered unturned and then drawn through the turn.

use std::f32::consts::TAU;

use crate::draw::canvas::IRect;
use crate::text::glyphs::GlyphFormat;
use crate::{Color, Font, Rect, TextAntialias};

use super::Frame;

/// Glyph coverage gathered instead of drawn, while text to turn is laid out.
pub(crate) struct GlyphCapture {
    /// The gathered area of the canvas, in physical pixels.
    area: IRect,
    /// Coverage 0–255 of `area`, row by row.
    data: Vec<u8>,
}

impl GlyphCapture {
    /// Adds the mask of a glyph placed at `at`, over what is there as a canvas would blend it.
    pub(crate) fn add(&mut self, format: GlyphFormat, at: IRect, data: &[u8]) {
        let bytes = match format {
            GlyphFormat::Coverage => 1,
            GlyphFormat::Subpixel => 3,
            GlyphFormat::Color => 4,
        };
        let seen = at.intersect(self.area);
        let (w, glyph_w) = (self.area.width(), at.width());
        for y in seen.y0..seen.y1 {
            let src_row = (y - at.y0) as usize * glyph_w;
            let dst_row = (y - self.area.y0) as usize * w;
            for x in seen.x0..seen.x1 {
                let i = (src_row + (x - at.x0) as usize) * bytes;
                let Some(px) = data.get(i..i + bytes) else {
                    continue;
                };
                let cover = match format {
                    GlyphFormat::Coverage => u32::from(px[0]),
                    GlyphFormat::Subpixel => px.iter().map(|&c| u32::from(c)).sum::<u32>() / 3,
                    GlyphFormat::Color => u32::from(px[3]),
                };
                let cell = &mut self.data[dst_row + (x - self.area.x0) as usize];
                let under = u32::from(*cell);
                *cell = (cover + under - cover * under / 255).min(255) as u8;
            }
        }
    }

    /// Coverage at `(x, y)` in canvas pixels, between pixel centers by bilinear interpolation.
    fn sample(&self, x: f32, y: f32) -> f32 {
        let (u, v) = (x - self.area.x0 as f32 - 0.5, y - self.area.y0 as f32 - 0.5);
        let (i, j) = (u.floor(), v.floor());
        let (fu, fv) = (u - i, v - j);
        let (w, h) = (self.area.width() as i32, self.area.height() as i32);
        let at = |x: i32, y: i32| {
            if x < 0 || y < 0 || x >= w || y >= h {
                0.0
            } else {
                f32::from(self.data[(y * w + x) as usize])
            }
        };
        let (i, j) = (i as i32, j as i32);
        let top = at(i, j) + (at(i + 1, j) - at(i, j)) * fu;
        let bottom = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * fu;
        top + (bottom - top) * fv
    }
}

impl Frame<'_> {
    /// Draws `text` in `font` turned by `angle` radians around `at`, the left end of its baseline
    /// before turning; as y points down, a positive angle turns clockwise. The text is shaped
    /// as [`Self::text`] shapes it, with fallback fonts, kerning and ligatures, and drawn with
    /// grayscale antialiasing; color glyphs, such as emoji, take `color`. Without a turn it is
    /// drawn as [`Self::text`] draws it.
    ///
    /// # Examples
    ///
    /// ```
    /// # use std::f32::consts::FRAC_PI_2;
    /// # use cpui_render::{Color, Font};
    /// # cpui_render::doctest::frame(|frame| {
    /// // A label reading upward, as on the left of a chart.
    /// let clip = frame.bounds();
    /// let ink = Color::hex(0x6e7079);
    /// frame.text_rotated(Font::ui(12.0), (20.0, 90.0), "Sales", -FRAC_PI_2, ink, clip);
    /// # });
    /// ```
    pub fn text_rotated(
        &mut self,
        font: Font,
        at: (f32, f32),
        text: &str,
        angle: f32,
        color: Color,
        clip: Rect,
    ) {
        let turn = angle.rem_euclid(TAU);
        if !turn.is_finite() || turn < 1e-5 || TAU - turn < 1e-5 {
            self.text(font, at, text, color, clip);
            return;
        }
        let color = self.faded(color);
        if color.a <= 0.0 || text.is_empty() {
            return;
        }
        let s = self.scale;
        let width = self.measure(font, text);
        let metrics = self.metrics(font);
        // The unturned text's box in canvas pixels, with room for ink past the metrics.
        let pivot = (
            at.0 * s + self.shift.0 as f32,
            at.1 * s + self.shift.1 as f32,
        );
        let spare = font.size * s * 0.3 + 2.0;
        let area = IRect {
            x0: (pivot.0 - spare).floor() as i32,
            y0: (pivot.1 - metrics.ascent * s - spare).floor() as i32,
            x1: (pivot.0 + width * s + spare).ceil() as i32,
            y1: (pivot.1 + metrics.descent * s + spare).ceil() as i32,
        };
        if area.is_empty() || area.pixels() > 1 << 24 {
            return;
        }
        let capture = GlyphCapture {
            area,
            data: vec![0; area.pixels()],
        };
        // Lay the glyphs out unturned, gathering their coverage instead of drawing them.
        let saved = (self.limit, self.antialias, self.opacity, self.toward);
        self.limit = area;
        self.antialias = TextAntialias::Grayscale;
        (self.opacity, self.toward) = (1.0, None);
        self.scratch.capture = Some(capture);
        let everywhere = self.limit_rect();
        self.text(font, at, text, Color::hex(0x000000), everywhere);
        let capture = self.scratch.capture.take();
        (self.limit, self.antialias, self.opacity, self.toward) = saved;
        let Some(capture) = capture else {
            return;
        };

        // The turned box, then each of its pixels sampled back through the turn.
        let (sin, cos) = angle.sin_cos();
        let turned = |(x, y): (f32, f32)| {
            let (dx, dy) = (x - pivot.0, y - pivot.1);
            (pivot.0 + dx * cos - dy * sin, pivot.1 + dx * sin + dy * cos)
        };
        let corners = [
            (area.x0, area.y0),
            (area.x1, area.y0),
            (area.x1, area.y1),
            (area.x0, area.y1),
        ]
        .map(|(x, y)| turned((x as f32, y as f32)));
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (x, y) in corners {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        let clip = self.clip(clip);
        let dest = IRect {
            x0: x0.floor() as i32,
            y0: y0.floor() as i32,
            x1: x1.ceil() as i32,
            y1: y1.ceil() as i32,
        }
        .intersect(clip);
        if dest.is_empty() {
            return;
        }
        let mut mask = vec![0u8; dest.pixels()];
        let w = dest.width();
        for y in dest.y0..dest.y1 {
            let row = (y - dest.y0) as usize * w;
            for x in dest.x0..dest.x1 {
                let (dx, dy) = (x as f32 + 0.5 - pivot.0, y as f32 + 0.5 - pivot.1);
                // Back through the turn.
                let (sx, sy) = (pivot.0 + dx * cos + dy * sin, pivot.1 - dx * sin + dy * cos);
                let cover = capture.sample(sx, sy);
                mask[row + (x - dest.x0) as usize] = cover.round().clamp(0.0, 255.0) as u8;
            }
        }
        self.settle(dest);
        self.canvas.coverage(dest, &mask, color.argb(), clip);
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    use std::sync::OnceLock;

    use crate::text::test_font::font_with_glyphs;
    use crate::{Color, Font, FontSet, FontSpec, Renderer};

    /// A font whose `█` is a block 1000 units wide and 700 tall, resting on the baseline.
    fn block_font() -> FontSpec {
        static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
        let bytes =
            BYTES.get_or_init(|| font_with_glyphs("TestBlock", &[('█', 1000, [0, 0, 1000, 700])]));
        FontSpec::Bytes(bytes.as_slice())
    }

    /// The box of the ink `paint` draws on a 120 × 80 black canvas at `scale`, as `[x0, y0, x1,
    /// y1]` in physical pixels; ink is more than a quarter of white.
    fn ink(scale: f32, paint: impl FnMut(&mut crate::Frame<'_>)) -> Option<[usize; 4]> {
        let fonts = FontSet {
            mono: vec![block_font()],
            ..FontSet::default()
        };
        let mut renderer =
            Renderer::offscreen_with(120.0, 80.0, scale, Color::hex(0), &fonts).expect("fonts");
        renderer.draw(paint);
        let image = renderer.snapshot().unwrap();
        let w = image.width as usize;
        let mut bounds: Option<[usize; 4]> = None;
        for (i, &p) in image.pixels.iter().enumerate() {
            if p & 0xff > 64 {
                let (x, y) = (i % w, i / w);
                let [x0, y0, x1, y1] = bounds.unwrap_or([x, y, x + 1, y + 1]);
                bounds = Some([x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1)]);
            }
        }
        bounds
    }

    /// The box of a 20 × 14 block on the baseline at (60, 40), turned by `angle` about the left
    /// end of its baseline, in physical pixels at `scale`.
    fn expected(scale: f32, angle: f32) -> [f32; 4] {
        let (sin, cos) = angle.sin_cos();
        let corners = [(0.0, 0.0), (20.0, 0.0), (20.0, -14.0), (0.0, -14.0)];
        let turned = corners.map(|(x, y): (f32, f32)| {
            let (x, y) = (60.0 + x * cos - y * sin, 40.0 + x * sin + y * cos);
            (x * scale, y * scale)
        });
        let xs = turned.map(|p| p.0);
        let ys = turned.map(|p| p.1);
        let min = |v: [f32; 4]| v.into_iter().fold(f32::MAX, f32::min);
        let max = |v: [f32; 4]| v.into_iter().fold(f32::MIN, f32::max);
        [min(xs), min(ys), max(xs), max(ys)]
    }

    #[test]
    fn turned_text_lands_where_the_turn_puts_it() {
        for scale in [1.0, 1.5] {
            for angle in [FRAC_PI_2, -FRAC_PI_2, FRAC_PI_4, -FRAC_PI_4, PI, 0.3] {
                let found = ink(scale, |frame| {
                    let all = frame.bounds();
                    let white = Color::hex(0xffffff);
                    frame.text_rotated(Font::mono(20.0), (60.0, 40.0), "█", angle, white, all);
                })
                .expect("ink");
                let want = expected(scale, angle);
                for (got, want) in found.iter().zip(want) {
                    assert!(
                        (*got as f32 - want).abs() <= 1.5,
                        "{found:?} is not {want:?} at {angle} and scale {scale}"
                    );
                }
            }
        }
    }

    #[test]
    fn unturned_text_draws_as_text_does() {
        let draw = |turned: bool| {
            let fonts = FontSet {
                mono: vec![block_font()],
                ..FontSet::default()
            };
            let mut renderer =
                Renderer::offscreen_with(120.0, 80.0, 1.0, Color::hex(0), &fonts).expect("fonts");
            renderer.draw(|frame| {
                let (all, white) = (frame.bounds(), Color::hex(0xffffff));
                match turned {
                    true => {
                        frame.text_rotated(Font::mono(20.0), (10.0, 40.0), "██", 0.0, white, all)
                    }
                    false => _ = frame.text(Font::mono(20.0), (10.0, 40.0), "██", white, all),
                }
            });
            renderer.snapshot().unwrap().pixels.clone()
        };
        assert_eq!(draw(true), draw(false));
    }

    #[test]
    fn turned_text_keeps_to_the_clip() {
        let found = ink(1.0, |frame| {
            let clip = crate::Rect::new(0.0, 0.0, 120.0, 50.0);
            let white = Color::hex(0xffffff);
            frame.text_rotated(Font::mono(20.0), (60.0, 40.0), "█", FRAC_PI_2, white, clip);
        })
        .expect("ink");
        assert!(found[3] <= 50, "{found:?} passes the clip");
        assert!(found[1] <= 41, "{found:?}");
    }
}
