//! Colors, gradients and text styles of an `ECharts` option.

use cpui_render::{Color, ColorStop, GradientShape, Rect};

use crate::json::Value;

/// Parses a CSS color: `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`, `hsl()`, `hsla()` or a
/// name.
pub fn parse_color(s: &str) -> Option<Color> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix('#') {
        let digits = |i: usize, n: usize| u32::from_str_radix(hex.get(i..i + n)?, 16).ok();
        return match hex.len() {
            3 | 4 => {
                let c = |i| digits(i, 1).map(|v| (v * 17) as f32 / 255.0);
                let a = if hex.len() == 4 { c(3)? } else { 1.0 };
                Some(Color {
                    r: c(0)?,
                    g: c(1)?,
                    b: c(2)?,
                    a,
                })
            }
            6 | 8 => {
                let c = |i| digits(i, 2).map(|v| v as f32 / 255.0);
                let a = if hex.len() == 8 { c(6)? } else { 1.0 };
                Some(Color {
                    r: c(0)?,
                    g: c(2)?,
                    b: c(4)?,
                    a,
                })
            }
            _ => None,
        };
    }
    let lower = s.to_ascii_lowercase();
    if let Some(open) = lower.find('(') {
        let name = &lower[..open];
        let inner = lower[open + 1..].trim_end_matches(')');
        let parts: Vec<&str> = inner.split([',', ' ', '/']).filter(|p| !p.is_empty()).collect();
        let num = |p: &str, max: f32| -> Option<f32> {
            match p.strip_suffix('%') {
                Some(v) => v.parse::<f32>().ok().map(|v| v / 100.0 * max),
                None => p.parse().ok(),
            }
        };
        let alpha = parts.get(3).and_then(|p| num(p, 1.0)).unwrap_or(1.0).clamp(0.0, 1.0);
        return match name {
            "rgb" | "rgba" if parts.len() >= 3 => {
                let c = |i: usize| num(parts[i], 255.0).map(|v| v.clamp(0.0, 255.0) / 255.0);
                Some(Color {
                    r: c(0)?,
                    g: c(1)?,
                    b: c(2)?,
                    a: alpha,
                })
            }
            "hsl" | "hsla" if parts.len() >= 3 => {
                let h = parts[0].trim_end_matches("deg").parse::<f32>().ok()?;
                let sat = num(parts[1], 1.0)?.clamp(0.0, 1.0);
                let l = num(parts[2], 1.0)?.clamp(0.0, 1.0);
                let (r, g, b) = hsl(h, sat, l);
                Some(Color { r, g, b, a: alpha })
            }
            _ => None,
        };
    }
    named(&lower)
}

fn hsl(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    let h = h.rem_euclid(360.0) / 360.0;
    let m2 = if l <= 0.5 {
        l * (s + 1.0)
    } else {
        l + s - l * s
    };
    let m1 = l * 2.0 - m2;
    let hue = |mut h: f32| {
        if h < 0.0 {
            h += 1.0;
        }
        if h > 1.0 {
            h -= 1.0;
        }
        if h * 6.0 < 1.0 {
            m1 + (m2 - m1) * h * 6.0
        } else if h * 2.0 < 1.0 {
            m2
        } else if h * 3.0 < 2.0 {
            m1 + (m2 - m1) * (2.0 / 3.0 - h) * 6.0
        } else {
            m1
        }
    };
    (hue(h + 1.0 / 3.0), hue(h), hue(h - 1.0 / 3.0))
}

fn named(name: &str) -> Option<Color> {
    if name == "transparent" || name == "none" {
        return Some(Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        });
    }
    const NAMES: &[(&str, u32)] = &[
        ("black", 0x000000),
        ("white", 0xffffff),
        ("red", 0xff0000),
        ("green", 0x008000),
        ("blue", 0x0000ff),
        ("yellow", 0xffff00),
        ("orange", 0xffa500),
        ("purple", 0x800080),
        ("gray", 0x808080),
        ("grey", 0x808080),
        ("silver", 0xc0c0c0),
        ("maroon", 0x800000),
        ("navy", 0x000080),
        ("teal", 0x008080),
        ("olive", 0x808000),
        ("lime", 0x00ff00),
        ("aqua", 0x00ffff),
        ("cyan", 0x00ffff),
        ("fuchsia", 0xff00ff),
        ("magenta", 0xff00ff),
        ("pink", 0xffc0cb),
        ("brown", 0xa52a2a),
        ("gold", 0xffd700),
        ("tomato", 0xff6347),
        ("orangered", 0xff4500),
        ("darkred", 0x8b0000),
        ("darkgreen", 0x006400),
        ("darkblue", 0x00008b),
        ("lightblue", 0xadd8e6),
        ("lightgreen", 0x90ee90),
        ("lightgray", 0xd3d3d3),
        ("lightgrey", 0xd3d3d3),
        ("darkgray", 0xa9a9a9),
        ("darkgrey", 0xa9a9a9),
        ("dimgray", 0x696969),
        ("whitesmoke", 0xf5f5f5),
        ("skyblue", 0x87ceeb),
        ("steelblue", 0x4682b4),
        ("royalblue", 0x4169e1),
        ("dodgerblue", 0x1e90ff),
        ("deepskyblue", 0x00bfff),
        ("crimson", 0xdc143c),
        ("coral", 0xff7f50),
        ("salmon", 0xfa8072),
        ("indianred", 0xcd5c5c),
        ("seagreen", 0x2e8b57),
        ("limegreen", 0x32cd32),
        ("forestgreen", 0x228b22),
        ("yellowgreen", 0x9acd32),
        ("chartreuse", 0x7fff00),
        ("violet", 0xee82ee),
        ("orchid", 0xda70d6),
        ("plum", 0xdda0dd),
        ("indigo", 0x4b0082),
        ("khaki", 0xf0e68c),
        ("beige", 0xf5f5dc),
        ("ivory", 0xfffff0),
        ("lavender", 0xe6e6fa),
        ("tan", 0xd2b48c),
        ("chocolate", 0xd2691e),
        ("sienna", 0xa0522d),
        ("peru", 0xcd853f),
        ("turquoise", 0x40e0d0),
        ("darkorange", 0xff8c00),
        ("hotpink", 0xff69b4),
        ("deeppink", 0xff1493),
        ("slategray", 0x708090),
        ("lightyellow", 0xffffe0),
        ("lightskyblue", 0x87cefa),
        ("cadetblue", 0x5f9ea0),
        ("midnightblue", 0x191970),
        ("darkslategray", 0x2f4f4f),
        ("goldenrod", 0xdaa520),
        ("firebrick", 0xb22222),
        ("mediumseagreen", 0x3cb371),
        ("lightcoral", 0xf08080),
        ("aliceblue", 0xf0f8ff),
        ("gainsboro", 0xdcdcdc),
        ("snow", 0xfffafa),
        ("honeydew", 0xf0fff0),
        ("darkviolet", 0x9400d3),
        ("blueviolet", 0x8a2be2),
        ("mediumpurple", 0x9370db),
        ("lightpink", 0xffb6c1),
        ("palegreen", 0x98fb98),
        ("springgreen", 0x00ff7f),
        ("darkcyan", 0x008b8b),
        ("lightseagreen", 0x20b2aa),
        ("darkkhaki", 0xbdb76b),
        ("wheat", 0xf5deb3),
        ("moccasin", 0xffe4b5),
        ("linen", 0xfaf0e6),
        ("mintcream", 0xf5fffa),
        ("azure", 0xf0ffff),
        ("cornflowerblue", 0x6495ed),
        ("mediumblue", 0x0000cd),
        ("darkmagenta", 0x8b008b),
        ("olivedrab", 0x6b8e23),
        ("darkolivegreen", 0x556b2f),
        ("rosybrown", 0xbc8f8f),
        ("saddlebrown", 0x8b4513),
        ("sandybrown", 0xf4a460),
        ("burlywood", 0xdeb887),
        ("lightsteelblue", 0xb0c4de),
        ("powderblue", 0xb0e0e6),
        ("paleturquoise", 0xafeeee),
        ("darkturquoise", 0x00ced1),
        ("mediumturquoise", 0x48d1cc),
        ("aquamarine", 0x7fffd4),
        ("lawngreen", 0x7cfc00),
        ("greenyellow", 0xadff2f),
        ("lightsalmon", 0xffa07a),
        ("darksalmon", 0xe9967a),
        ("peachpuff", 0xffdab9),
        ("palevioletred", 0xdb7093),
        ("mediumvioletred", 0xc71585),
        ("thistle", 0xd8bfd8),
        ("slateblue", 0x6a5acd),
        ("darkslateblue", 0x483d8b),
        ("lightslategray", 0x778899),
        ("darkgoldenrod", 0xb8860b),
        ("lemonchiffon", 0xfffacd),
    ];
    NAMES.iter().find(|(n, _)| *n == name).map(|&(_, v)| Color::hex(v))
}

/// A fill: a color or an `ECharts` gradient.
#[derive(Debug, Clone, PartialEq)]
pub enum Fill {
    /// One color.
    Solid(Color),
    /// `LinearGradient(x, y, x2, y2, stops, global)`.
    Linear {
        /// Start and end, in fractions of the shape's bounds unless `global`.
        line: [f32; 4],
        /// Offsets 0–1 and colors.
        stops: Vec<(f32, Color)>,
        /// Whether `line` is in pixels.
        global: bool,
    },
    /// `RadialGradient(x, y, r, stops, global)`.
    Radial {
        /// Center and radius, in fractions of the shape's bounds unless `global`.
        circle: [f32; 3],
        /// Offsets 0–1 and colors.
        stops: Vec<(f32, Color)>,
        /// Whether `circle` is in pixels.
        global: bool,
    },
}

impl Fill {
    /// Reads a color string or gradient object.
    pub fn of(v: &Value) -> Option<Fill> {
        if let Some(s) = v.str() {
            return parse_color(s).map(Fill::Solid);
        }
        let stops: Vec<(f32, Color)> = (v.get("colorStops").items().iter())
            .filter_map(|s| {
                Some((
                    s.get("offset").num()? as f32,
                    parse_color(s.get("color").str()?)?,
                ))
            })
            .collect();
        if stops.is_empty() {
            return None;
        }
        let f = |k: &str, d: f64| v.get(k).num().unwrap_or(d) as f32;
        let global = v.get("global").truthy();
        match v.get("type").str() {
            Some("radial") => Some(Fill::Radial {
                circle: [f("x", 0.5), f("y", 0.5), f("r", 0.5)],
                stops,
                global,
            }),
            _ => Some(Fill::Linear {
                line: [f("x", 0.0), f("y", 0.0), f("x2", 1.0), f("y2", 0.0)],
                stops,
                global,
            }),
        }
    }

    /// The color standing for the fill: the color, or a gradient's first stop.
    pub fn color(&self) -> Color {
        match self {
            Fill::Solid(c) => *c,
            Fill::Linear { stops, .. } | Fill::Radial { stops, .. } => stops[0].1,
        }
    }

    /// Multiplies the opacity.
    pub fn faded(mut self, opacity: f32) -> Fill {
        if opacity >= 1.0 {
            return self;
        }
        match &mut self {
            Fill::Solid(c) => c.a *= opacity,
            Fill::Linear { stops, .. } | Fill::Radial { stops, .. } => {
                stops.iter_mut().for_each(|(_, c)| c.a *= opacity);
            }
        }
        self
    }

    /// The gradient for a shape with `bounds` (logical pixels) in a chart at `origin`, laid out
    /// as zrender's `createLinearGradient` and `createRadialGradient` do; `None` for a color.
    pub fn gradient(&self, bounds: Rect, origin: (f32, f32)) -> Option<Laid> {
        let (stops, global) = match self {
            Fill::Solid(_) => return None,
            Fill::Linear { stops, global, .. } | Fill::Radial { stops, global, .. } => {
                (stops, *global)
            }
        };
        // Global positions are pixels from the chart's corner: fractions of a 1 × 1 box there.
        let area = if global {
            Rect::new(origin.0, origin.1, 1.0, 1.0)
        } else {
            bounds
        };
        let shape = match *self {
            Fill::Linear {
                line: [x, y, x2, y2],
                ..
            } => GradientShape::Line {
                from: (x, y),
                to: (x2, y2),
            },
            Fill::Radial {
                circle: [x, y, r], ..
            } => GradientShape::Circle {
                center: (x, y),
                radius: r,
            },
            Fill::Solid(_) => return None,
        };
        let stops = stops.iter().map(|&(at, c)| ColorStop::new(c, at)).collect();
        Some(Laid { shape, stops, area })
    }
}

/// A gradient laid out over an area, ready to draw.
pub struct Laid {
    pub shape: GradientShape,
    pub stops: Vec<ColorStop>,
    pub area: Rect,
}

/// Reads a color string; gradients give their first stop.
/// The color zrender gives a series label: its own `color`; the shape's color for `inherit`;
/// or else, inside a shape filled with `fill`, a gray picked by the fill's luminance, and
/// outside it `#333`.
pub fn label_color(label: &Value, fill: &Fill, inside: bool) -> Color {
    match label.get("color") {
        Value::String(c) if c == "inherit" || c == "auto" => return fill.color(),
        own => {
            if let Some(c) = color_of(own) {
                return c;
            }
        }
    }
    if !inside {
        return Color::hex(0x333333);
    }
    // `Path.getInsideTextFill`: by luminance over black; gradients take the light gray.
    let Fill::Solid(c) = fill else {
        return Color::hex(0xcccccc);
    };
    let lum = (0.299 * c.r + 0.587 * c.g + 0.114 * c.b) * c.a;
    if lum > 0.5 {
        Color::hex(0x333333)
    } else if lum > 0.2 {
        Color::hex(0xeeeeee)
    } else {
        Color::hex(0xcccccc)
    }
}

pub fn color_of(v: &Value) -> Option<Color> {
    Fill::of(v).map(|f| f.color())
}

/// The font settings of a text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// Size in pixels.
    pub size: f32,
    /// Color.
    pub color: Color,
    /// Weight, 100–900.
    pub weight: u16,
    /// Line height; `None` uses the size.
    pub line_height: Option<f32>,
}

impl TextStyle {
    /// Applies the settings in `v` (an `ECharts` text style) over `self`.
    pub fn with(mut self, v: &Value) -> TextStyle {
        if let Some(size) = v.get("fontSize").num() {
            self.size = size as f32;
        }
        if let Some(c) = color_of(v.get("color")) {
            self.color = c;
        }
        match v.get("fontWeight") {
            Value::String(w) => {
                self.weight = match w.as_str() {
                    "bold" | "bolder" => 700,
                    "lighter" => 300,
                    "normal" => 400,
                    other => other.parse().unwrap_or(self.weight),
                }
            }
            Value::Number(n) => self.weight = *n as u16,
            _ => {}
        }
        if let Some(lh) = v.get("lineHeight").num() {
            self.line_height = Some(lh as f32);
        }
        self
    }

    /// The height of one line.
    pub fn line(&self) -> f32 {
        self.line_height.unwrap_or(self.size)
    }
}

/// Removes rich-text markup, `{style|text}`, keeping the text.
pub fn plain(text: &str) -> String {
    if !text.contains('{') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let tail = &rest[open + 1..];
        match (tail.find('|'), tail.find('}')) {
            (Some(bar), Some(close)) if bar < close => {
                out.push_str(&tail[bar + 1..close]);
                rest = &tail[close + 1..];
            }
            _ => {
                out.push('{');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        assert_eq!(parse_color("#fff"), Some(Color::hex(0xffffff)));
        assert_eq!(parse_color("#5070dd"), Some(Color::hex(0x5070dd)));
        let c = parse_color("rgba(180, 180, 180, 0.2)").unwrap();
        assert!((c.r - 180.0 / 255.0).abs() < 1e-6 && (c.a - 0.2).abs() < 1e-6);
        assert_eq!(parse_color("red"), Some(Color::hex(0xff0000)));
        assert!(parse_color("hsl(120, 100%, 50%)").is_some_and(|c| c.g > 0.99 && c.r < 0.01));
    }

    #[test]
    fn rich_text() {
        assert_eq!(plain("{a|Hello} {b|World}"), "Hello World");
        assert_eq!(plain("{value} kg"), "{value} kg");
    }
}
