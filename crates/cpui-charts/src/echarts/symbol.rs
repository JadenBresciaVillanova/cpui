//! ECharts symbols: circle, rect, roundRect, triangle, diamond, pin, arrow and `path://`.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use cpui_render::{Color, Path, Rect};

use super::draw::{Ctx, LineStyle, round_rect};
use super::style::Fill;

/// Adds symbol `kind` filling `r` to `path`; `false` for `none` or unknown kinds.
pub fn shape(path: &mut Path, kind: &str, r: Rect, keep_aspect: bool) -> bool {
    let kind = kind.strip_prefix("empty").map_or(kind, |k| k);
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    match kind.to_ascii_lowercase().as_str() {
        "circle" => {
            path.circle(cx, cy, r.w.min(r.h) / 2.0);
        }
        "rect" => {
            path.rect(r);
        }
        "roundrect" => {
            round_rect(path, r, [r.w.min(r.h) / 4.0; 4]);
        }
        "square" => {
            let s = r.w.min(r.h);
            path.rect(Rect::new(cx - s / 2.0, cy - s / 2.0, s, s));
        }
        "triangle" => {
            path.move_to(cx, r.y);
            path.line_to(r.right(), r.bottom());
            path.line_to(r.x, r.bottom());
            path.close();
        }
        "diamond" => {
            path.move_to(cx, r.y);
            path.line_to(r.right(), cy);
            path.line_to(cx, r.bottom());
            path.line_to(r.x, cy);
            path.close();
        }
        "pin" => {
            // zrender's pin: a circle narrowing to a point at the bottom center.
            let (x, y) = (cx, r.bottom());
            let w = r.w / 5.0 * 3.0;
            let h = w.max(r.h);
            let rad = w / 2.0;
            let dy = rad * rad / (h - rad);
            let ccy = y - h + rad + dy;
            let angle = (dy / rad).clamp(-1.0, 1.0).asin();
            let dx = angle.cos() * rad;
            let (tan_x, tan_y) = (angle.sin(), angle.cos());
            let (cp, cp2) = (rad * 0.6, rad * 0.7);
            path.move_to(x - dx, ccy + dy);
            path.arc(x, ccy, rad, PI - angle, TAU + angle);
            path.cubic_to(x + dx - tan_x * cp, ccy + dy + tan_y * cp, x, y - cp2, x, y);
            path.cubic_to(
                x,
                y - cp2,
                x - dx + tan_x * cp,
                ccy + dy + tan_y * cp,
                x - dx,
                ccy + dy,
            );
            path.close();
        }
        "arrow" => {
            let (w, h) = (r.w, r.h);
            path.move_to(cx, r.y);
            path.line_to(cx + w / 2.0, r.bottom());
            path.line_to(cx, r.bottom() - h / 4.0);
            path.line_to(cx - w / 2.0, r.bottom());
            path.close();
        }
        _ => {
            if let Some(d) = kind.strip_prefix("path://") {
                return svg(path, d, r, keep_aspect);
            }
            return false;
        }
    }
    true
}

/// Draws symbol `kind` of `size` centered at `at`; empty symbols are white with a `color` ring.
pub fn draw(
    ctx: &mut Ctx<'_, '_>,
    kind: &str,
    at: (f32, f32),
    size: (f32, f32),
    fill: &Fill,
    border: Option<&LineStyle>,
    rotate: f32,
) {
    if kind == "none" || size.0 <= 0.0 || size.1 <= 0.0 {
        return;
    }
    let r = Rect::new(at.0 - size.0 / 2.0, at.1 - size.1 / 2.0, size.0, size.1);
    let empty = kind.starts_with("empty");
    ctx.path.clear();
    let mut path = std::mem::take(&mut ctx.path);
    if !shape(&mut path, kind, r, true) {
        ctx.path = path;
        return;
    }
    if rotate != 0.0 {
        path = rotated(&path, at, rotate);
    }
    let clip = ctx.clip();
    if empty {
        let ring = LineStyle {
            color: fill.color(),
            width: border.map_or(2.0, |b| if b.width > 0.0 { b.width } else { 2.0 }),
            dash: None,
            opacity: 1.0,
        };
        ctx.fill_path(&path, &Fill::Solid(Color::hex(0xffffff)), clip);
        ctx.stroke_path(&path, &ring, clip);
    } else {
        ctx.fill_path(&path, fill, clip);
        if let Some(b) = border.filter(|b| b.width > 0.0 && b.color.a > 0.0) {
            ctx.stroke_path(&path, b, clip);
        }
    }
    ctx.path = path;
}

/// `path` rotated by `angle` radians (counterclockwise on screen, as ECharts) around `at`.
pub fn rotated(path: &Path, at: (f32, f32), angle: f32) -> Path {
    let (s, c) = (-angle).sin_cos();
    let mut out = Path::new();
    path.flatten(1.0, 0.1, |pts, closed| {
        for (i, &(x, y)) in pts.iter().enumerate() {
            let (dx, dy) = (x - at.0, y - at.1);
            let p = (at.0 + dx * c - dy * s, at.1 + dx * s + dy * c);
            if i == 0 {
                out.move_to(p.0, p.1);
            } else {
                out.line_to(p.0, p.1);
            }
        }
        if closed {
            out.close();
        }
    });
    out
}

/// Adds SVG path data `d`, scaled to fill `r`, to `path`.
pub fn svg(path: &mut Path, d: &str, r: Rect, keep_aspect: bool) -> bool {
    let mut raw = Path::new();
    if !parse_svg(&mut raw, d) {
        return false;
    }
    let Some(b) = raw.bounds() else { return false };
    let (mut sx, mut sy) = (r.w / b.w.max(1e-6), r.h / b.h.max(1e-6));
    let (mut ox, mut oy) = (r.x, r.y);
    if keep_aspect {
        let s = sx.min(sy);
        ox += (r.w - b.w * s) / 2.0;
        oy += (r.h - b.h * s) / 2.0;
        sx = s;
        sy = s;
    }
    raw.flatten(1.0, 0.05, |pts, closed| {
        for (i, &(x, y)) in pts.iter().enumerate() {
            let p = (ox + (x - b.x) * sx, oy + (y - b.y) * sy);
            if i == 0 {
                path.move_to(p.0, p.1);
            } else {
                path.line_to(p.0, p.1);
            }
        }
        if closed {
            path.close();
        }
    });
    true
}

/// Parses SVG path data into `path`, in the data's own units.
pub fn parse_svg(path: &mut Path, d: &str) -> bool {
    let mut tokens = Tokens {
        s: d.as_bytes(),
        i: 0,
    };
    let (mut cx, mut cy, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (mut last_ctrl, mut last_cmd) = ((0.0f32, 0.0f32), b' ');
    let mut cmd = b' ';
    let mut any = false;
    loop {
        tokens.skip();
        let Some(&c) = tokens.s.get(tokens.i) else {
            break;
        };
        if c.is_ascii_alphabetic() {
            cmd = c;
            tokens.i += 1;
            if cmd == b'z' || cmd == b'Z' {
                path.close();
                cx = sx;
                cy = sy;
                last_cmd = cmd;
                continue;
            }
        } else if cmd == b' ' {
            return false;
        }
        let rel = cmd.is_ascii_lowercase();
        let (bx, by) = if rel { (cx, cy) } else { (0.0, 0.0) };
        macro_rules! num {
            () => {
                match tokens.num() {
                    Some(v) => v,
                    None => return any,
                }
            };
        }
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let (x, y) = (bx + num!(), by + num!());
                path.move_to(x, y);
                (cx, cy, sx, sy) = (x, y, x, y);
                // Further pairs are lines.
                cmd = if rel { b'l' } else { b'L' };
                any = true;
            }
            b'L' => {
                let (x, y) = (bx + num!(), by + num!());
                path.line_to(x, y);
                (cx, cy) = (x, y);
            }
            b'H' => {
                let x = bx + num!();
                path.line_to(x, cy);
                cx = x;
            }
            b'V' => {
                let y = by + num!();
                path.line_to(cx, y);
                cy = y;
            }
            b'C' => {
                let (x1, y1, x2, y2, x, y) = (
                    bx + num!(),
                    by + num!(),
                    bx + num!(),
                    by + num!(),
                    bx + num!(),
                    by + num!(),
                );
                path.cubic_to(x1, y1, x2, y2, x, y);
                last_ctrl = (x2, y2);
                (cx, cy) = (x, y);
            }
            b'S' => {
                let (x2, y2, x, y) = (bx + num!(), by + num!(), bx + num!(), by + num!());
                let (x1, y1) = if matches!(last_cmd.to_ascii_uppercase(), b'C' | b'S') {
                    (2.0 * cx - last_ctrl.0, 2.0 * cy - last_ctrl.1)
                } else {
                    (cx, cy)
                };
                path.cubic_to(x1, y1, x2, y2, x, y);
                last_ctrl = (x2, y2);
                (cx, cy) = (x, y);
            }
            b'Q' => {
                let (x1, y1, x, y) = (bx + num!(), by + num!(), bx + num!(), by + num!());
                path.quad_to(x1, y1, x, y);
                last_ctrl = (x1, y1);
                (cx, cy) = (x, y);
            }
            b'T' => {
                let (x, y) = (bx + num!(), by + num!());
                let (x1, y1) = if matches!(last_cmd.to_ascii_uppercase(), b'Q' | b'T') {
                    (2.0 * cx - last_ctrl.0, 2.0 * cy - last_ctrl.1)
                } else {
                    (cx, cy)
                };
                path.quad_to(x1, y1, x, y);
                last_ctrl = (x1, y1);
                (cx, cy) = (x, y);
            }
            b'A' => {
                let (rx, ry, rot, large, sweep) = (num!(), num!(), num!(), num!(), num!());
                let (x, y) = (bx + num!(), by + num!());
                arc_to(
                    path,
                    (cx, cy),
                    (rx, ry),
                    rot,
                    large != 0.0,
                    sweep != 0.0,
                    (x, y),
                );
                (cx, cy) = (x, y);
            }
            _ => return any,
        }
        last_cmd = cmd;
    }
    any
}

/// An SVG elliptical arc, as cubic pieces.
fn arc_to(
    path: &mut Path,
    from: (f32, f32),
    radii: (f32, f32),
    rot: f32,
    large: bool,
    sweep: bool,
    to: (f32, f32),
) {
    let (mut rx, mut ry) = (radii.0.abs(), radii.1.abs());
    if rx == 0.0 || ry == 0.0 || from == to {
        path.line_to(to.0, to.1);
        return;
    }
    let phi = rot.to_radians();
    let (sp, cp) = phi.sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x1, y1) = (cp * dx + sp * dy, -sp * dx + cp * dy);
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = (num / den).max(0.0).sqrt();
    if large == sweep {
        co = -co;
    }
    let (cxp, cyp) = (co * rx * y1 / ry, -co * ry * x1 / rx);
    let (ccx, ccy) = (
        cp * cxp - sp * cyp + (from.0 + to.0) / 2.0,
        sp * cxp + cp * cyp + (from.1 + to.1) / 2.0,
    );
    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| {
        let a = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        a
    };
    let t1 = angle(1.0, 0.0, (x1 - cxp) / rx, (y1 - cyp) / ry);
    let mut dt = angle(
        (x1 - cxp) / rx,
        (y1 - cyp) / ry,
        (-x1 - cxp) / rx,
        (-y1 - cyp) / ry,
    );
    if !sweep && dt > 0.0 {
        dt -= TAU;
    } else if sweep && dt < 0.0 {
        dt += TAU;
    }
    let n = (dt.abs() / FRAC_PI_2).ceil().max(1.0) as usize;
    let step = dt / n as f32;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    let point = |t: f32| {
        let (s, c) = t.sin_cos();
        (
            ccx + rx * c * cp - ry * s * sp,
            ccy + rx * c * sp + ry * s * cp,
        )
    };
    let deriv = |t: f32| {
        let (s, c) = t.sin_cos();
        (-rx * s * cp - ry * c * sp, -rx * s * sp + ry * c * cp)
    };
    let mut t = t1;
    for _ in 0..n {
        let (p0, d0) = (point(t), deriv(t));
        let (p1, d1) = (point(t + step), deriv(t + step));
        path.cubic_to(
            p0.0 + k * d0.0,
            p0.1 + k * d0.1,
            p1.0 - k * d1.0,
            p1.1 - k * d1.1,
            p1.0,
            p1.1,
        );
        t += step;
    }
}

struct Tokens<'a> {
    s: &'a [u8],
    i: usize,
}

impl Tokens<'_> {
    fn skip(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b',' | b'\n' | b'\r' | b'\t')
        {
            self.i += 1;
        }
    }

    fn num(&mut self) -> Option<f32> {
        self.skip();
        let start = self.i;
        let mut seen_dot = false;
        let mut seen_e = false;
        while self.i < self.s.len() {
            let c = self.s[self.i];
            let ok = match c {
                b'0'..=b'9' => true,
                b'-' | b'+' => self.i == start || matches!(self.s[self.i - 1], b'e' | b'E'),
                b'.' if !seen_dot && !seen_e => {
                    seen_dot = true;
                    true
                }
                b'e' | b'E' if !seen_e && self.i > start => {
                    seen_e = true;
                    true
                }
                _ => false,
            };
            if !ok {
                break;
            }
            self.i += 1;
        }
        std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_paths() {
        let mut p = Path::new();
        assert!(parse_svg(
            &mut p,
            "M0,0 L10,0 l0,10 h-10 z M2 2 a3 3 0 1 0 6 0"
        ));
        let b = p.bounds().unwrap();
        assert!(b.w >= 10.0 && b.h >= 10.0);
    }
}
