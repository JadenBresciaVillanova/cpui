//! Box layout: `ECharts`' `getLayoutRect` and `positionElement`.

use cpui_render::Rect;

use super::number::percent;
use crate::json::Value;

fn part(v: &Value, total: f64) -> f64 {
    percent(v, total).unwrap_or(f64::NAN)
}

/// `getLayoutRect`: the rectangle `left`/`top`/`right`/`bottom`/`width`/`height` of `opt`
/// describe in `container`, with `margin` (top, right, bottom, left) inside it.
pub fn rect(opt: &Value, container: Rect, margin: [f64; 4]) -> Rect {
    let (cw, ch) = (f64::from(container.w), f64::from(container.h));
    let left0 = part(opt.get("left"), cw);
    let top0 = part(opt.get("top"), ch);
    let right = part(opt.get("right"), cw);
    let bottom = part(opt.get("bottom"), ch);
    let mut width = part(opt.get("width"), cw);
    let mut height = part(opt.get("height"), ch);
    let (mut left, mut top) = (left0, top0);
    let vm = margin[2] + margin[0];
    let hm = margin[1] + margin[3];
    if width.is_nan() {
        width = cw - right - hm - left;
    }
    if height.is_nan() {
        height = ch - bottom - vm - top;
    }
    if left.is_nan() {
        left = cw - right - width - hm;
    }
    if top.is_nan() {
        top = ch - bottom - height - vm;
    }
    let first = |a: &str, b: &str| {
        let v = opt.get(a);
        if v.truthy() {
            v.str().map(str::to_string)
        } else {
            opt.get(b).str().map(str::to_string)
        }
    };
    match first("left", "right").as_deref() {
        Some("center") => left = cw / 2.0 - width / 2.0 - margin[3],
        Some("right") => left = cw - width - hm,
        _ => {}
    }
    match first("top", "bottom").as_deref() {
        Some("middle" | "center") => top = ch / 2.0 - height / 2.0 - margin[0],
        Some("bottom") => top = ch - height - vm,
        _ => {}
    }
    if left.is_nan() {
        left = 0.0;
    }
    if top.is_nan() {
        top = 0.0;
    }
    if width.is_nan() {
        width = cw - hm - left - if right.is_nan() { 0.0 } else { right };
    }
    if height.is_nan() {
        height = ch - vm - top - if bottom.is_nan() { 0.0 } else { bottom };
    }
    Rect::new(
        container.x + (left + margin[3]) as f32,
        container.y + (top + margin[0]) as f32,
        width as f32,
        height as f32,
    )
}

/// Where a component of `size` (with its padding included) goes in `container`, as
/// `positionElement` places it.
pub fn place(opt: &Value, size: (f32, f32), container: Rect) -> (f32, f32) {
    let mut o = crate::json::Map::new();
    for k in ["left", "top", "right", "bottom"] {
        o.insert(k.to_string(), opt.get(k).clone());
    }
    o.insert("width".into(), Value::Number(f64::from(size.0)));
    o.insert("height".into(), Value::Number(f64::from(size.1)));
    let r = rect(&Value::Object(o), container, [0.0; 4]);
    (r.x, r.y)
}

/// Reads CSS-like padding: one number, or two or four.
pub fn padding(v: &Value) -> [f32; 4] {
    match v {
        Value::Number(n) => [*n as f32; 4],
        Value::Array(items) => {
            let g = |i: usize| items.get(i).and_then(|v| v.num()).unwrap_or(0.0) as f32;
            match items.len() {
                1 => [g(0); 4],
                2 | 3 => [g(0), g(1), g(0), g(1)],
                _ => [g(0), g(1), g(2), g(3)],
            }
        }
        _ => [0.0; 4],
    }
}
