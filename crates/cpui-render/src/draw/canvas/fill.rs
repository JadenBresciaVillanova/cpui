//! Filling shapes of any outline: concave, self-crossing, with holes.
//!
//! Each row accumulates the signed area that every edge crossing it leaves to its right, cell by
//! cell, as font rasterizers do; a running sum along the row then gives each pixel's exact area
//! coverage, so edges are antialiased without supersampling. Only the cells between a row's
//! leftmost and rightmost edge are summed: the winding is zero outside them.

use super::{BLEND_COST, Canvas, IRect, blend};
use crate::parallel;

/// One edge of a filled outline in physical pixels, from top to bottom.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Edge {
    x0: f32,
    y0: f32,
    y1: f32,
    /// x change per unit of y.
    dxdy: f32,
    /// +1 downward in the outline, -1 upward.
    dir: f32,
}

impl Edge {
    /// The edge from `a` to `b`, or `None` when horizontal or not finite.
    pub(crate) fn new(a: (f32, f32), b: (f32, f32)) -> Option<Edge> {
        if a.1 == b.1 || !(a.0.is_finite() && a.1.is_finite() && b.0.is_finite() && b.1.is_finite()) {
            return None;
        }
        let (dir, a, b) = if a.1 < b.1 { (1.0, a, b) } else { (-1.0, b, a) };
        Some(Edge {
            x0: a.0,
            y0: a.1,
            y1: b.1,
            dxdy: (b.0 - a.0) / (b.1 - a.1),
            dir,
        })
    }

    fn x_at(&self, y: f32) -> f32 {
        self.x0 + (y - self.y0) * self.dxdy
    }
}

/// What the pixels inside are blended with.
pub(crate) enum FillPaint<'p> {
    /// `0xAARRGGBB`, not premultiplied.
    Solid(u32),
    /// Colors from `ramp` at `t = (x - ox) * dx + (y - oy) * dy`, `t` clamped to 0–1.
    Linear {
        ramp: &'p [u32; 256],
        origin: (f32, f32),
        dir: (f32, f32),
    },
    /// Colors from `ramp` at the distance from `center` times `inv_radius`.
    Radial {
        ramp: &'p [u32; 256],
        center: (f32, f32),
        inv_radius: f32,
    },
}

impl FillPaint<'_> {
    #[inline(always)]
    fn at(&self, x: f32, y: f32) -> u32 {
        let (ramp, t) = match *self {
            FillPaint::Solid(c) => return c,
            FillPaint::Linear { ramp, origin, dir } => {
                (ramp, (x - origin.0) * dir.0 + (y - origin.1) * dir.1)
            }
            FillPaint::Radial { ramp, center, inv_radius } => {
                let (dx, dy) = (x - center.0, y - center.1);
                (ramp, (dx * dx + dy * dy).sqrt() * inv_radius)
            }
        };
        ramp[(t.clamp(0.0, 1.0) * 255.0 + 0.5) as usize]
    }
}

/// Adds to `acc` the area right of the part of an edge crossing one row, from `xa` (top) to `xb`
/// (bottom), both within `0..=acc.len() - 2`; `d` is its height in the row times its direction.
#[inline]
fn accumulate(acc: &mut [f32], xa: f32, xb: f32, d: f32) {
    let (x0, x1) = if xa < xb { (xa, xb) } else { (xb, xa) };
    let x0f = x0.floor();
    let x0i = x0f as usize;
    let x1c = x1.ceil();
    let x1i = x1c as usize;
    if x1i <= x0i + 1 {
        // Within one cell: the part right of its middle x.
        let xmf = 0.5 * (xa + xb) - x0f;
        acc[x0i] += d - d * xmf;
        acc[x0i + 1] += d * xmf;
        return;
    }
    let s = (x1 - x0).recip();
    let x0frac = x0 - x0f;
    let a0 = 0.5 * s * (1.0 - x0frac) * (1.0 - x0frac);
    let x1frac = x1 - x1c + 1.0;
    let am = 0.5 * s * x1frac * x1frac;
    acc[x0i] += d * a0;
    if x1i == x0i + 2 {
        acc[x0i + 1] += d * (1.0 - a0 - am);
    } else {
        let a1 = s * (1.5 - x0frac);
        acc[x0i + 1] += d * (a1 - a0);
        for cell in &mut acc[x0i + 2..x1i - 1] {
            *cell += d * s;
        }
        let a2 = a1 + (x1i - x0i - 3) as f32 * s;
        acc[x1i - 1] += d * (1.0 - a2 - am);
    }
    acc[x1i] += d * am;
}

/// Coverage 0–255 from a winding sum.
#[inline(always)]
fn coverage(sum: f32, even_odd: bool) -> u32 {
    let c = if even_odd {
        let t = sum.abs() % 2.0;
        if t > 1.0 { 2.0 - t } else { t }
    } else {
        sum.abs().min(1.0)
    };
    (c * 255.0 + 0.5) as u32
}

/// One row's accumulation, cleared after each row.
struct Row {
    acc: Vec<f32>,
    /// The cells to sum, `lo..hi`.
    lo: usize,
    hi: usize,
}

impl Row {
    fn new(width: usize) -> Row {
        Row { acc: vec![0.0; width + 2], lo: usize::MAX, hi: 0 }
    }

    /// Adds the part of `e` within row `y`, with x relative to the visible area, `width` wide.
    fn add(&mut self, e: &Edge, y: f32, left: f32, width: f32) {
        let (ya, yb) = (e.y0.max(y), e.y1.min(y + 1.0));
        if yb <= ya {
            return;
        }
        let (xa, xb) = (e.x_at(ya) - left, e.x_at(yb) - left);
        // Left of the area, an edge only adds its winding to every pixel; right of it, nothing
        // visible. Split where it crosses either side, so that the part inside stays exact.
        let mut cuts = [0.0, 1.0, 1.0, 1.0];
        let mut n = 1;
        for at in [0.0, width] {
            if (xa < at) != (xb < at) {
                cuts[n] = ((at - xa) / (xb - xa)).clamp(0.0, 1.0);
                n += 1;
            }
        }
        if n == 3 && cuts[2] < cuts[1] {
            cuts.swap(1, 2);
        }
        cuts[n] = 1.0;
        for k in 0..n {
            let (t0, t1) = (cuts[k], cuts[k + 1]);
            let d = (yb - ya) * (t1 - t0) * e.dir;
            if d == 0.0 {
                continue;
            }
            let (pa, pb) = (xa + (xb - xa) * t0, xa + (xb - xa) * t1);
            let mid = 0.5 * (pa + pb);
            if mid >= width {
                // Its winding would only end beyond the area: what lies left of it stays filled.
                self.hi = self.hi.max(width as usize);
                continue;
            }
            if mid <= 0.0 {
                self.acc[0] += d;
                self.lo = 0;
                self.hi = self.hi.max(1);
                continue;
            }
            let (pa, pb) = (pa.clamp(0.0, width), pb.clamp(0.0, width));
            accumulate(&mut self.acc, pa, pb, d);
            self.lo = self.lo.min(pa.min(pb) as usize);
            self.hi = self.hi.max(pa.max(pb) as usize + 2);
        }
    }
}

impl Canvas<'_> {
    /// Fills the outline made of `edges` (physical pixels) with `paint`. Sorts `edges`.
    pub(crate) fn fill_edges(&mut self, edges: &mut [Edge], even_odd: bool, paint: &FillPaint<'_>, clip: IRect) {
        let Some(first) = edges.first() else {
            return;
        };
        let (mut x0, mut y0, mut x1, mut y1) = (first.x0, first.y0, first.x0, first.y1);
        for e in edges.iter() {
            let xb = e.x_at(e.y1);
            (x0, x1) = (x0.min(e.x0).min(xb), x1.max(e.x0).max(xb));
            (y0, y1) = (y0.min(e.y0), y1.max(e.y1));
        }
        let area = IRect {
            x0: crate::geometry::pixel(x0.floor()),
            y0: crate::geometry::pixel(y0.floor()),
            x1: crate::geometry::pixel(x1.ceil()),
            y1: crate::geometry::pixel(y1.ceil()),
        };
        let Some(v) = self.visible(area, clip) else {
            return;
        };
        edges.sort_unstable_by(|a, b| a.y0.total_cmp(&b.y0));
        let edges = &*edges;
        let (stride, threads, shape) = (self.stride, self.threads, self.shape());
        let width = v.width();
        let work = v.pixels() * BLEND_COST + edges.len() * 64;
        parallel::bands(self.lines(v.y0, v.y1), stride, threads, work, |first, band| {
            let rows = band.len().div_ceil(stride.max(1)) as i32;
            let top = v.y0 + first as i32;
            let bottom = (top + rows).min(v.y1);
            let mut band = Canvas::band(band, top as usize, shape);
            let mut row = Row::new(width);
            let mut active: Vec<&Edge> = Vec::new();
            let mut next = 0;
            for y in top..bottom {
                let fy = y as f32;
                while next < edges.len() && edges[next].y0 < fy + 1.0 {
                    if edges[next].y1 > fy {
                        active.push(&edges[next]);
                    }
                    next += 1;
                }
                active.retain(|e| e.y1 > fy);
                if active.is_empty() {
                    continue;
                }
                for e in &active {
                    row.add(e, fy, v.x0 as f32, width as f32);
                }
                let (lo, hi) = (row.lo.min(width), row.hi.min(width + 2));
                let pixels = band.row(y, v);
                let mut sum = 0.0;
                let py = fy + 0.5;
                for x in lo..hi {
                    sum += std::mem::take(&mut row.acc[x]);
                    if x >= width {
                        continue;
                    }
                    let c = coverage(sum, even_odd);
                    if c > 0 {
                        let src = paint.at((v.x0 + x as i32) as f32 + 0.5, py);
                        pixels[x] = blend(pixels[x], src, c);
                    }
                }
                (row.lo, row.hi) = (usize::MAX, 0);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fills `contours` black on white in a `w` × `h` canvas clipped to `clip`, and returns each
    /// pixel's coverage 0–255.
    fn fill(contours: &[Vec<(f32, f32)>], even_odd: bool, w: usize, h: usize, clip: IRect) -> Vec<u32> {
        let mut px = vec![0xffff_ffffu32; w * h];
        let mut canvas = Canvas::new(&mut px, w, h, w);
        let mut edges: Vec<Edge> = contours
            .iter()
            .flat_map(|c| (0..c.len()).filter_map(|i| Edge::new(c[i], c[(i + 1) % c.len()])))
            .collect();
        canvas.fill_edges(&mut edges, even_odd, &FillPaint::Solid(0xff00_0000), clip);
        px.iter().map(|p| 255 - (p & 0xff)).collect()
    }

    /// Winding of `contours` around `(x, y)`.
    fn winding(contours: &[Vec<(f32, f32)>], x: f32, y: f32) -> i32 {
        let mut w = 0;
        for c in contours {
            for i in 0..c.len() {
                let (a, b) = (c[i], c[(i + 1) % c.len()]);
                if (a.1 <= y) != (b.1 <= y) {
                    let xc = a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0);
                    if xc > x {
                        w += if b.1 > a.1 { 1 } else { -1 };
                    }
                }
            }
        }
        w
    }

    /// Coverage 0–255 by testing 16 × 16 points per pixel.
    fn reference(contours: &[Vec<(f32, f32)>], even_odd: bool, w: usize, h: usize, clip: IRect) -> Vec<u32> {
        let mut out = vec![0; w * h];
        for y in clip.y0.max(0)..clip.y1.min(h as i32) {
            for x in clip.x0.max(0)..clip.x1.min(w as i32) {
                let mut inside = 0;
                for sy in 0..16 {
                    for sx in 0..16 {
                        let (px, py) = (x as f32 + (sx as f32 + 0.5) / 16.0, y as f32 + (sy as f32 + 0.5) / 16.0);
                        let n = winding(contours, px, py);
                        inside += u32::from(if even_odd { n % 2 != 0 } else { n != 0 });
                    }
                }
                out[(y as usize) * w + x as usize] = (inside * 255 + 128) / 256;
            }
        }
        out
    }

    /// Checks the fill against point sampling. Each of `crossings`, points where edges cross inside
    /// a pixel, may leave that pixel off: the area sum averages the windings around the crossing.
    fn check(contours: &[Vec<(f32, f32)>], even_odd: bool, clip: IRect, crossings: usize) {
        let (w, h) = (64, 48);
        let got = fill(contours, even_odd, w, h, clip);
        let want = reference(contours, even_odd, w, h, clip);
        // Exact area against 256 samples: within a few levels at edges, equal elsewhere.
        let off: Vec<usize> = (0..w * h).filter(|&i| got[i].abs_diff(want[i]) > 18).collect();
        assert!(
            off.len() <= crossings,
            "{} pixels off: {:?}",
            off.len(),
            off.iter().map(|&i| ((i % w, i / w), got[i], want[i])).collect::<Vec<_>>()
        );
        let total = |v: &[u32]| v.iter().map(|&c| c as i64).sum::<i64>();
        let (a, b) = (total(&got), total(&want));
        assert!((a - b).abs() <= b / 100 + 255 * crossings as i64 + 255, "total coverage {a} vs {b}");
    }

    const ALL: IRect = IRect { x0: 0, y0: 0, x1: 64, y1: 48 };

    fn star(cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
        // A five-pointed star drawn in one stroke: its middle is wound twice.
        (0..5)
            .map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * 4.0 * std::f32::consts::PI / 5.0;
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect()
    }

    #[test]
    fn concave_and_crossing_shapes_match_point_sampling() {
        let arrow = vec![(4.3, 6.2), (40.7, 20.1), (12.2, 24.0), (44.9, 41.6), (2.1, 30.3)];
        check(&[arrow.clone()], false, ALL, 0);
        check(&[star(30.2, 24.7, 21.3)], false, ALL, 5);
        check(&[star(30.2, 24.7, 21.3)], true, ALL, 5);
    }

    #[test]
    fn holes_and_overlaps_follow_the_rule() {
        let outer = vec![(5.0, 5.0), (55.5, 5.0), (55.5, 43.2), (5.0, 43.2)];
        let inner_reversed = vec![(18.3, 15.7), (18.3, 30.1), (40.6, 30.1), (40.6, 15.7)];
        let inner_same = vec![(18.3, 15.7), (40.6, 15.7), (40.6, 30.1), (18.3, 30.1)];
        check(&[outer.clone(), inner_reversed], false, ALL, 0);
        check(&[outer.clone(), inner_same.clone()], false, ALL, 0);
        check(&[outer, inner_same], true, ALL, 0);
    }

    #[test]
    fn shapes_past_the_clip_stay_exact_inside_it() {
        let wide = vec![(-30.4, 3.3), (90.2, 10.7), (70.1, 44.9), (-12.6, 38.2)];
        check(&[wide.clone()], false, ALL, 0);
        check(&[wide.clone()], false, IRect { x0: 10, y0: 6, x1: 50, y1: 40 }, 0);
        check(&[star(10.0, 20.0, 30.0)], true, IRect { x0: 3, y0: 2, x1: 61, y1: 47 }, 5);
        // Steep and nearly horizontal edges.
        let thin = vec![(2.0, 10.0), (62.0, 11.0), (61.5, 12.5), (2.5, 10.8)];
        check(&[thin], false, ALL, 0);
    }

    #[test]
    fn paints_pick_colors_by_position() {
        let mut ramp = [0u32; 256];
        for (i, c) in ramp.iter_mut().enumerate() {
            *c = 0xff00_0000 | i as u32;
        }
        let (w, h) = (16, 8);
        let mut px = vec![0xffff_ffffu32; w * h];
        let mut canvas = Canvas::new(&mut px, w, h, w);
        let square = [(0.0, 0.0), (16.0, 0.0), (16.0, 8.0), (0.0, 8.0)];
        let mut edges: Vec<Edge> = (0..4).filter_map(|i| Edge::new(square[i], square[(i + 1) % 4])).collect();
        let paint = FillPaint::Linear { ramp: &ramp, origin: (0.0, 0.0), dir: (1.0 / 16.0, 0.0) };
        canvas.fill_edges(&mut edges, false, &paint, IRect::new(0, 0, 16, 8));
        let blues: Vec<u32> = px[..w].iter().map(|p| p & 0xff).collect();
        assert!(blues.windows(2).all(|w| w[0] < w[1]), "{blues:?}");
        assert!(blues[0] < 16 && blues[15] > 240, "{blues:?}");
    }
}
