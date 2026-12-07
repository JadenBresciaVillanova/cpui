//! The visual map: the colors and sizes it gives data, and the component drawn as `ECharts`'
//! continuous and piecewise views draw it.

use cpui_render::{Color, Path, Rect};

use super::draw::{Align, Ctx, LineStyle, VAlign, union};
use super::layout;
use super::number::{percent, to_fixed};
use super::style::{Fill, TextStyle, color_of};
use super::{Cell, symbol};
use crate::json::{Map, Value, js_number};

/// The visual maps that apply to one series, in the option's order: each sets the visuals its
/// option maps over those of the maps before it.
pub struct VisualMap {
    maps: Vec<One>,
}

impl VisualMap {
    /// The visual maps that apply to series `index`.
    pub fn of(o: &Value, index: usize) -> Option<VisualMap> {
        let maps: Vec<One> = o
            .get("visualMap")
            .list()
            .iter()
            .filter(|vm| {
                let si = vm.get("seriesIndex");
                si.is_null()
                    || si.str() == Some("all")
                    || si.list().iter().any(|x| x.num() == Some(index as f64))
            })
            .map(One::of)
            .collect();
        (!maps.is_empty()).then_some(VisualMap { maps })
    }

    /// The color an item with `cells` takes, when a map gives it one.
    pub fn color(&self, cells: &[Cell]) -> Option<Color> {
        self.recolor(cells, None)
    }

    /// `base`, an item's own color, with the maps' color visuals applied to it; none when no
    /// map changes it.
    pub fn recolor(&self, cells: &[Cell], base: Option<Color>) -> Option<Color> {
        let mut color = None;
        for map in &self.maps {
            if let Some(c) = map.paint(cells, color.or(base)) {
                color = Some(c);
            }
        }
        color
    }

    /// The symbol size an item with `cells` takes, when a map gives it one.
    pub fn size(&self, cells: &[Cell]) -> Option<f32> {
        self.maps.iter().rev().find_map(|m| m.size(cells)).map(|s| s as f32)
    }

    /// `getVisualMeta` of each map that gives one, in the option's order: the colors a line or
    /// area of color `base` takes along the dimension the map follows. Maps without a
    /// `dimension` follow the last of the series' `dims`.
    pub fn metas(&self, base: Color, dims: usize) -> Vec<Meta> {
        self.maps.iter().filter_map(|m| m.meta(base, dims)).collect()
    }
}

/// The colors one visual map gives a line or area: stops at data values along dimension `dim`,
/// and the colors before the first stop and after the last.
pub struct Meta {
    pub dim: usize,
    pub stops: Vec<(f64, Color)>,
    pub outer: [Option<Color>; 2],
}

/// Interpolates along `colors` at `t` (0–1), in sRGB as `ECharts` does.
pub fn lerp_colors(colors: &[Color], t: f32) -> Color {
    if colors.len() == 1 {
        return colors[0];
    }
    let f = t.clamp(0.0, 1.0) * (colors.len() - 1) as f32;
    let i = (f.floor() as usize).min(colors.len() - 2);
    let u = f - i as f32;
    let (a, b) = (colors[i], colors[i + 1]);
    Color {
        r: a.r + (b.r - a.r) * u,
        g: a.g + (b.g - a.g) * u,
        b: a.b + (b.b - a.b) * u,
        a: a.a + (b.a - a.a) * u,
    }
}

/// One visual map.
struct One {
    dim: Option<usize>,
    kind: Kind,
    /// The visuals for data in range and out of it: the option's `target`.
    target: [Visuals; 2],
    /// The visuals the component draws itself with: the option's `controller`.
    controller: [Visuals; 2],
    /// The color the component's items have when no visual gives one.
    content: Color,
}

enum Kind {
    Continuous { extent: [f64; 2], range: [f64; 2] },
    Pieces(Vec<Piece>),
}

/// One piece of a piecewise visual map, as `PiecewiseModel` lists it.
#[derive(Debug, Clone)]
struct Piece {
    /// Its index among the option's pieces or categories, or its place among the split ones.
    index: usize,
    interval: [f64; 2],
    /// Whether each end of `interval` belongs to the piece.
    close: [bool; 2],
    value: Option<f64>,
    category: Option<String>,
    color: Option<Color>,
    symbol: Option<String>,
    text: String,
    selected: bool,
}

impl Piece {
    /// `getSelectedMapKey`.
    fn key(&self) -> String {
        self.category.clone().unwrap_or_else(|| self.index.to_string())
    }

    /// `getRepresentValue`: the value the component draws the piece with.
    fn represent(&self) -> (Option<f64>, Option<String>) {
        if let Some(c) = &self.category {
            return (None, Some(c.clone()));
        }
        let v = self.value.unwrap_or_else(|| match self.interval {
            [f64::NEG_INFINITY, f64::INFINITY] => 0.0,
            [a, b] => (a + b) / 2.0,
        });
        (Some(v), None)
    }
}

/// Where a value falls in a state's visuals: along them, or at a category's index.
#[derive(Clone, Copy)]
enum Pos {
    Along(f64),
    Index(usize),
}

/// One state's visuals, as the option lists them.
#[derive(Default)]
struct Visuals {
    colors: Vec<Color>,
    /// Whether the colors are a list, one for each category, rather than one for all.
    each: bool,
    lightness: Vec<f64>,
    opacity: Vec<f64>,
    alpha: Vec<f64>,
    size: Vec<f64>,
    symbols: Vec<String>,
}

impl Visuals {
    fn of(v: &Value) -> Visuals {
        let nums = |k: &str| v.get(k).list().iter().filter_map(Value::num).collect::<Vec<_>>();
        Visuals {
            colors: v.get("color").list().iter().filter_map(color_of).collect(),
            each: matches!(v.get("color"), Value::Array(_)),
            lightness: nums("colorLightness"),
            opacity: nums("opacity"),
            alpha: nums("colorAlpha"),
            size: nums("symbolSize"),
            symbols: v
                .get("symbol")
                .list()
                .iter()
                .filter_map(|s| s.str().map(str::to_string))
                .collect(),
        }
    }

    fn color(&self, at: Pos) -> Option<Color> {
        match at {
            Pos::Along(t) => (!self.colors.is_empty()).then(|| lerp_colors(&self.colors, t as f32)),
            Pos::Index(i) if self.each => self.colors.get(i).copied(),
            Pos::Index(_) => self.colors.first().copied(),
        }
    }

    /// A numeric visual: `linearMap(t, [0, 1], list)` over its first two values.
    fn number(list: &[f64], at: Pos) -> Option<f64> {
        match (list, at) {
            ([], _) => None,
            ([a], _) => Some(*a),
            (_, Pos::Index(i)) => list.get(i).copied(),
            ([a, b, ..], Pos::Along(t)) => Some(a + (b - a) * t.clamp(0.0, 1.0)),
        }
    }

    /// `doMapToArray`: the symbol nearest along the list.
    fn symbol(&self, at: Pos) -> Option<&str> {
        let last = self.symbols.len().saturating_sub(1);
        let i = match at {
            Pos::Along(t) => (t.clamp(0.0, 1.0) * last as f64).round() as usize,
            Pos::Index(i) => i.min(last),
        };
        self.symbols.get(i).map(String::as_str)
    }

    /// `base` with this state's color visuals applied as `ECharts` orders them: the color, then
    /// its lightness, then alpha and opacity. None when the state has no color visual.
    fn paint(&self, at: Pos, base: Option<Color>, special: Option<Color>) -> Option<Color> {
        let own = special.or_else(|| self.color(at));
        let tints =
            !(self.lightness.is_empty() && self.opacity.is_empty() && self.alpha.is_empty());
        if own.is_none() && !tints {
            return None;
        }
        let mut c = own.or(base)?;
        if let Some(l) = Self::number(&self.lightness, at) {
            c = with_lightness(c, l as f32);
        }
        if let Some(a) = Self::number(&self.alpha, at) {
            c.a = a as f32;
        }
        if let Some(o) = Self::number(&self.opacity, at) {
            c.a *= o as f32;
        }
        Some(c)
    }
}

/// zrender's `modifyHSL` with only the lightness set.
fn with_lightness(c: Color, l: f32) -> Color {
    let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let d = max - min;
    let old = (max + min) / 2.0;
    let (h, s) = if d == 0.0 {
        (0.0, 0.0)
    } else {
        let s = if old < 0.5 {
            d / (max + min)
        } else {
            d / (2.0 - max - min)
        };
        let h = if max == c.r {
            (c.g - c.b) / d + if c.g < c.b { 6.0 } else { 0.0 }
        } else if max == c.g {
            (c.b - c.r) / d + 2.0
        } else {
            (c.r - c.g) / d + 4.0
        };
        ((h / 6.0).rem_euclid(1.0), s)
    };
    let l = l.clamp(0.0, 1.0);
    let m2 = if l <= 0.5 {
        l * (s + 1.0)
    } else {
        l + s - l * s
    };
    let m1 = l * 2.0 - m2;
    let hue = |t: f32| {
        let t = t.rem_euclid(1.0);
        let v = if t * 6.0 < 1.0 {
            m1 + (m2 - m1) * t * 6.0
        } else if t * 2.0 < 1.0 {
            m2
        } else if t * 3.0 < 2.0 {
            m1 + (m2 - m1) * (2.0 / 3.0 - t) * 6.0
        } else {
            m1
        };
        (v * 255.0).round() / 255.0
    };
    Color {
        r: hue(h + 1.0 / 3.0),
        g: hue(h),
        b: hue(h - 1.0 / 3.0),
        a: c.a,
    }
}

impl One {
    fn of(vm: &Value) -> One {
        // `getOption` keeps the visuals for data under `target`, completed from `inRange`.
        let state = |root: &str, state: &str| {
            let own = vm.path(&[root, state]);
            Visuals::of(if own.is_null() { vm.get(state) } else { own })
        };
        let kind = if piecewise(vm) {
            Kind::Pieces(pieces(vm))
        } else {
            let extent = extent(vm);
            Kind::Continuous {
                extent,
                range: selected_range(vm, extent),
            }
        };
        One {
            dim: vm.get("dimension").num().map(|d| d as usize),
            kind,
            target: [state("target", "inRange"), state("target", "outOfRange")],
            controller: [
                state("controller", "inRange"),
                state("controller", "outOfRange"),
            ],
            content: color_of(vm.get("contentColor")).unwrap_or(Color::hex(0x5070dd)),
        }
    }

    /// The cell an item's visuals follow: `dimension`, or the last one.
    fn cell<'c>(&self, cells: &'c [Cell]) -> Option<&'c Cell> {
        let categories =
            matches!(&self.kind, Kind::Pieces(p) if p.iter().any(|p| p.category.is_some()));
        match self.dim {
            Some(d) => cells.get(d),
            None if categories => cells.last(),
            None => cells.iter().rev().find(|c| c.num().is_some()),
        }
    }

    /// Whether a value is in range, where it falls in the visuals, and the piece holding it when
    /// that piece is in range.
    fn locate(&self, num: Option<f64>, text: Option<&str>) -> Option<(bool, Pos, Option<&Piece>)> {
        match &self.kind {
            Kind::Continuous { extent, range } => {
                let v = num?;
                // `getValueState`: a range reaching an end of the extent holds what lies past it.
                let inside = (range[0] <= extent[0] || range[0] <= v)
                    && (range[1] >= extent[1] || v <= range[1]);
                Some((inside, Pos::Along(linear_map(v, *extent, [0.0, 1.0])), None))
            }
            Kind::Pieces(pieces) => {
                let found = find_piece(num, text, pieces, false);
                let inside = found.is_some_and(|i| pieces[i].selected);
                if pieces.iter().any(|p| p.category.is_some()) {
                    let at = found.map_or(Pos::Index(usize::MAX), |i| Pos::Index(pieces[i].index));
                    return Some((inside, at, None));
                }
                let piece = found.filter(|_| inside).map(|i| &pieces[i]);
                let i = find_piece(num, text, pieces, true)?;
                let last = pieces.len().saturating_sub(1) as f64;
                let at = Pos::Along(linear_map(i as f64, [0.0, last], [0.0, 1.0]));
                Some((inside, at, piece))
            }
        }
    }

    fn locate_cell(&self, cells: &[Cell]) -> Option<(bool, Pos, Option<&Piece>)> {
        match self.cell(cells)? {
            Cell::Num(n) => self.locate(Some(*n), Some(&js_number(*n))),
            Cell::Str(s) => self.locate(None, Some(s)),
            Cell::None => None,
        }
    }

    fn paint(&self, cells: &[Cell], base: Option<Color>) -> Option<Color> {
        let (inside, at, piece) = self.locate_cell(cells)?;
        let visuals = &self.target[usize::from(!inside)];
        visuals.paint(at, base, piece.and_then(|p| p.color))
    }

    fn size(&self, cells: &[Cell]) -> Option<f64> {
        let (inside, at, _) = self.locate_cell(cells)?;
        Visuals::number(&self.target[usize::from(!inside)].size, at)
    }

    /// `getColorVisual`: the target's color for `v` over `base`, in `state` or the value's own.
    fn target_color(&self, v: f64, state: Option<bool>, base: Color) -> Color {
        let Some((inside, at, piece)) = self.locate(Some(v), None) else {
            return base;
        };
        let inside = state.unwrap_or(inside);
        let special = piece.filter(|_| inside).and_then(|p| p.color);
        self.target[usize::from(!inside)].paint(at, Some(base), special).unwrap_or(base)
    }

    /// `getVisualMeta`: none for categories.
    fn meta(&self, base: Color, dims: usize) -> Option<Meta> {
        let dim = self.dim.unwrap_or(dims.saturating_sub(1));
        let mut stops = Vec::new();
        match &self.kind {
            Kind::Continuous { extent, range } => {
                // `getColorStopValues`: two hundred steps across an interval.
                let values = |[a, b]: [f64; 2]| {
                    if a == b {
                        return vec![a, b];
                    }
                    let step = (b - a) / 200.0;
                    let (mut out, mut v) = (Vec::new(), a);
                    while out.len() <= 200 && v < b {
                        out.push(v);
                        v += step;
                    }
                    out.push(b);
                    out
                };
                let (outs, ins) = (values(*extent), values(*range));
                let stop = |v: f64, inside: bool| (v, self.target_color(v, Some(inside), base));
                // Out of range, in range, out of range; a seam where they meet.
                let mut o = 0;
                while o < outs.len() && outs[o] <= ins[0] {
                    if outs[o] < ins[0] {
                        stops.push(stop(outs[o], false));
                    }
                    o += 1;
                }
                for (i, &v) in ins.iter().enumerate() {
                    if i == 0 && !stops.is_empty() {
                        stops.push(stop(v, false));
                    }
                    stops.push(stop(v, true));
                }
                let mut first = true;
                for &v in &outs[o..] {
                    if ins[ins.len() - 1] < v {
                        if first {
                            if let Some(&(last, _)) = stops.last() {
                                stops.push(stop(last, false));
                            }
                            first = false;
                        }
                        stops.push(stop(v, false));
                    }
                }
                let outer = [stops.first().map(|s| s.1), stops.last().map(|s| s.1)];
                Some(Meta { dim, stops, outer })
            }
            Kind::Pieces(pieces) => {
                if pieces.iter().any(|p| p.category.is_some()) {
                    return None;
                }
                let mut outer = [None, None];
                let mut intervals: Vec<[f64; 2]> = pieces.iter().map(|p| p.interval).collect();
                match (
                    intervals.first().map(|i| i[0]),
                    intervals.last().map(|i| i[1]),
                ) {
                    (Some(lo), Some(hi)) => {
                        if lo != f64::NEG_INFINITY {
                            intervals.insert(0, [f64::NEG_INFINITY, lo]);
                        }
                        if hi != f64::INFINITY {
                            intervals.push([hi, f64::INFINITY]);
                        }
                    }
                    _ => intervals.push([f64::NEG_INFINITY, f64::INFINITY]),
                }
                let mut set = |[a, b]: [f64; 2], state: Option<bool>| {
                    let represent = match (a, b) {
                        (f64::NEG_INFINITY, f64::INFINITY) => 0.0,
                        _ => (a + b) / 2.0,
                    };
                    let color = self.target_color(represent, state, base);
                    if a == f64::NEG_INFINITY {
                        outer[0] = Some(color);
                    } else if b == f64::INFINITY {
                        outer[1] = Some(color);
                    } else {
                        stops.push((a, color));
                        stops.push((b, color));
                    }
                };
                let mut curr = f64::NEG_INFINITY;
                for interval in intervals {
                    // A gap between pieces is out of range.
                    if interval[0] > curr {
                        set([curr, interval[0]], Some(false));
                    }
                    set(interval, None);
                    curr = interval[1];
                }
                Some(Meta { dim, stops, outer })
            }
        }
    }

    /// `getControllerVisual` for the color: the controller's visuals in `state` (or the value's
    /// own state) over the content color.
    fn controller_color(&self, num: Option<f64>, text: Option<&str>, state: Option<bool>) -> Color {
        let Some((inside, at, piece)) = self.locate(num, text) else {
            return self.content;
        };
        let inside = state.unwrap_or(inside);
        let special = piece.filter(|_| inside).and_then(|p| p.color);
        self.controller[usize::from(!inside)]
            .paint(at, Some(self.content), special)
            .unwrap_or(self.content)
    }
}

/// `visualMapTypeDefaulter`: piecewise when the option says so, or has pieces, categories or a
/// split number without handles.
fn piecewise(vm: &Value) -> bool {
    match vm.get("type").str() {
        Some(t) => t == "piecewise",
        None => {
            vm.get("categories").truthy()
                || !vm.get("pieces").items().is_empty()
                || (vm.get("splitNumber").num().unwrap_or(0.0) > 0.0
                    && !vm.get("calculable").truthy())
        }
    }
}

/// `resetExtent`: `min` and `max`, in order.
fn extent(vm: &Value) -> [f64; 2] {
    let min = vm.get("min").num().unwrap_or(0.0);
    let max = vm.get("max").num().unwrap_or(200.0);
    if min > max { [max, min] } else { [min, max] }
}

/// `ContinuousModel._resetRange`: `range` in order and within the extent, or the extent.
fn selected_range(vm: &Value, [min, max]: [f64; 2]) -> [f64; 2] {
    let r = vm.get("range").items();
    match (
        r.first().and_then(Value::num),
        r.get(1).and_then(Value::num),
    ) {
        (Some(a), Some(b)) => {
            let (a, b) = if a > b { (b, a) } else { (a, b) };
            [a.max(min), b.min(max)]
        }
        _ => [min, max],
    }
}

/// `linearMap` with clamping: `v` from `domain` to `range`.
fn linear_map(v: f64, domain: [f64; 2], range: [f64; 2]) -> f64 {
    let (d, r) = (domain[1] - domain[0], range[1] - range[0]);
    if d == 0.0 {
        return if r == 0.0 {
            range[0]
        } else {
            (range[0] + range[1]) / 2.0
        };
    }
    let rising = d > 0.0;
    if (rising && v <= domain[0]) || (!rising && v >= domain[0]) {
        return range[0];
    }
    if (rising && v >= domain[1]) || (!rising && v <= domain[1]) {
        return range[1];
    }
    (v - domain[0]) / d * r + range[0]
}

/// `formatValueText`: a value, or an interval with `edge` symbols at open ends, with the
/// option's `precision` and string `formatter`.
fn format_value(
    vm: &Value,
    value: Result<f64, [f64; 2]>,
    precision: usize,
    edge: [&str; 2],
) -> String {
    let fixed = |v: f64| {
        if v == f64::NEG_INFINITY {
            "min".to_string()
        } else if v == f64::INFINITY {
            "max".to_string()
        } else {
            to_fixed(v, precision.min(20))
        }
    };
    let formatter = vm.get("formatter").str();
    match value {
        Ok(v) => match formatter {
            Some(f) => f.replacen("{value}", &fixed(v), 1).replacen("{value2}", &fixed(v), 1),
            None => fixed(v),
        },
        Err([a, b]) => match formatter {
            Some(f) => f.replacen("{value}", &fixed(a), 1).replacen("{value2}", &fixed(b), 1),
            None if a == f64::NEG_INFINITY => format!("{} {}", edge[0], fixed(b)),
            None if b == f64::INFINITY => format!("{} {}", edge[1], fixed(a)),
            None => format!("{} - {}", fixed(a), fixed(b)),
        },
    }
}

/// `PiecewiseModel`'s piece list: the option's `pieces`, its `categories`, or its extent split
/// `splitNumber` ways; sorted and with shared bounds given to one side by `reformIntervals`.
fn pieces(vm: &Value) -> Vec<Piece> {
    let precision = vm.get("precision").num().unwrap_or(0.0).max(0.0) as usize;
    let mut list = Vec::new();
    let blank = |index: usize| Piece {
        index,
        interval: [f64::NEG_INFINITY, f64::INFINITY],
        close: [false, false],
        value: None,
        category: None,
        color: None,
        symbol: None,
        text: String::new(),
        selected: true,
    };
    // `normalizeReverse`: the list runs from the top of a vertical map down.
    let reverse = if vm.get("orient").str() == Some("horizontal") {
        vm.get("inverse").truthy()
    } else {
        !vm.get("inverse").truthy()
    };
    let options = vm.get("pieces").items();
    let categories = vm.get("categories").items();
    if !options.is_empty() {
        for (index, p) in options.iter().enumerate() {
            let mut piece = blank(index);
            let object = matches!(p, Value::Object(_));
            piece.text = p.get("label").text().unwrap_or_default();
            if !object || p.members().any(|(k, _)| k == "value") {
                let v = if object { p.get("value") } else { p };
                let v = v.num().unwrap_or(f64::NAN);
                piece.value = Some(v);
                piece.interval = [v, v];
                piece.close = [true, true];
            } else {
                let mut min_max = [false, false];
                let names = [["gte", "gt", "min"], ["lte", "lt", "max"]];
                for (lg, names) in names.iter().enumerate() {
                    let found =
                        names.iter().enumerate().find_map(|(i, n)| p.get(n).num().map(|v| (i, v)));
                    if let Some((i, v)) = found {
                        piece.interval[lg] = v;
                        piece.close[lg] = i != 1;
                        min_max[lg] = i == 2;
                    }
                }
                if min_max[0] && piece.interval[1] == f64::INFINITY {
                    piece.close[0] = false;
                }
                if min_max[1] && piece.interval[0] == f64::NEG_INFINITY {
                    piece.close[1] = false;
                }
                if piece.interval[0] == piece.interval[1] && piece.close == [true, true] {
                    piece.value = Some(piece.interval[0]);
                }
            }
            piece.color = color_of(p.get("color"));
            piece.symbol = p.get("symbol").str().map(str::to_string);
            list.push(piece);
        }
        if reverse {
            list.reverse();
        }
        reform_intervals(&mut list);
        for piece in &mut list {
            if piece.text.is_empty() {
                let edge = [
                    if piece.close[1] { "≤" } else { "<" },
                    if piece.close[0] { "≥" } else { ">" },
                ];
                let value = piece.value.ok_or(piece.interval);
                piece.text = format_value(vm, value, precision, edge);
            }
        }
    } else if !categories.is_empty() {
        for (index, c) in categories.iter().enumerate() {
            let text = c.text().unwrap_or_default();
            let mut piece = blank(index);
            piece.text = match vm.get("formatter").str() {
                Some(f) => f.replacen("{value}", &text, 1).replacen("{value2}", &text, 1),
                None => text.clone(),
            };
            piece.category = Some(text);
            list.push(piece);
        }
        if reverse {
            list.reverse();
        }
    } else {
        let [min, max] = extent(vm);
        let split = (vm.get("splitNumber").num().unwrap_or(5.0) as i64).max(1);
        let mut precision = precision.min(20);
        let mut step = (max - min) / split as f64;
        let round = |v: f64, p: usize| to_fixed(v, p).parse::<f64>().unwrap_or(v);
        while round(step, precision) != step && precision < 5 {
            precision += 1;
        }
        step = round(step, precision);
        let mut push = |interval: [f64; 2], close: [bool; 2]| {
            let mut piece = blank(0);
            (piece.interval, piece.close) = (interval, close);
            list.push(piece);
        };
        if vm.get("minOpen").truthy() {
            push([f64::NEG_INFINITY, min], [false, false]);
        }
        let mut curr = min;
        for index in 0..split {
            let hi = if index == split - 1 { max } else { curr + step };
            push([curr, hi], [true, true]);
            curr += step;
        }
        if vm.get("maxOpen").truthy() {
            push([max, f64::INFINITY], [false, false]);
        }
        reform_intervals(&mut list);
        for (index, piece) in list.iter_mut().enumerate() {
            piece.index = index;
            piece.text = format_value(vm, Err(piece.interval), precision, ["<", ">"]);
        }
    }
    let selected = vm.get("selected");
    for piece in &mut list {
        piece.selected = selected.get(&piece.key()).bool() != Some(false);
    }
    if vm.get("selectedMode").str() == Some("single") {
        let mut seen = false;
        for piece in &mut list {
            if piece.selected {
                piece.selected = !seen;
                seen = true;
            }
        }
    }
    list
}

/// `reformIntervals`: sorts pieces by their lower bounds, gives a bound two pieces share to the
/// lower one, and drops pieces left empty.
fn reform_intervals(list: &mut Vec<Piece>) {
    fn less(a: &Piece, b: &Piece, lg: usize) -> bool {
        let (x, y) = (a.interval[lg], b.interval[lg]);
        let (ca, cb) = (i32::from(a.close[lg]), i32::from(b.close[lg]));
        let wins = if lg == 0 { 1 } else { -1 };
        x < y || (x == y && (ca - cb == wins || (lg == 0 && less(a, b, 1))))
    }
    list.sort_by(|a, b| {
        if less(a, b, 0) {
            std::cmp::Ordering::Less
        } else if less(b, a, 0) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    let (mut curr, mut curr_close) = (f64::NEG_INFINITY, true);
    let mut i = 0;
    while i < list.len() {
        let piece = &mut list[i];
        for lg in 0..2 {
            if piece.interval[lg] <= curr {
                piece.interval[lg] = curr;
                piece.close[lg] = lg == 1 || !curr_close;
            }
            curr = piece.interval[lg];
            curr_close = piece.close[lg];
        }
        if piece.interval[0] == piece.interval[1] && !(piece.close[0] && piece.close[1]) {
            list.remove(i);
        } else {
            i += 1;
        }
    }
}

/// `VisualMapping.findPieceIndex`: the piece holding a value (a number, or a category's text);
/// with `closest`, the nearest one when none does.
fn find_piece(
    num: Option<f64>,
    text: Option<&str>,
    pieces: &[Piece],
    closest: bool,
) -> Option<usize> {
    let mut best: Option<(f64, usize)> = None;
    let mut near = |at: f64, i: usize| {
        if let Some(v) = num {
            let d = (at - v).abs();
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, i));
            }
        }
    };
    for (i, p) in pieces.iter().enumerate() {
        if p.category.is_some() && p.category.as_deref() == text {
            return Some(i);
        }
        if let Some(pv) = p.value {
            if num == Some(pv) {
                return Some(i);
            }
            near(pv, i);
        }
    }
    let v = num?;
    let below = |close: bool, a: f64, b: f64| if close { a <= b } else { a < b };
    for (i, p) in pieces.iter().enumerate() {
        if p.category.is_some() {
            continue;
        }
        let [lo, hi] = p.interval;
        let inside = if lo == f64::NEG_INFINITY {
            below(p.close[1], v, hi)
        } else if hi == f64::INFINITY {
            below(p.close[0], lo, v)
        } else {
            below(p.close[0], lo, v) && below(p.close[1], v, hi)
        };
        if inside {
            return Some(i);
        }
        near(lo, i);
        near(hi, i);
    }
    if !closest {
        return None;
    }
    if v == f64::INFINITY {
        return pieces.len().checked_sub(1);
    }
    if v == f64::NEG_INFINITY {
        return (!pieces.is_empty()).then_some(0);
    }
    best.map(|(_, i)| i)
}

/// The visual map's text style.
fn text_style(ctx: &Ctx<'_, '_>, vm: &Value) -> TextStyle {
    TextStyle {
        color: Color::hex(0x333333),
        ..ctx.base
    }
    .with(vm.get("textStyle"))
}

/// The box of a `w` × `h` text aligned at `at`.
fn text_rect((x, y): (f32, f32), (w, h): (f32, f32), align: Align, valign: VAlign) -> Rect {
    let left = match align {
        Align::Left => x,
        Align::Center => x - w / 2.0,
        Align::Right => x - w,
    };
    let top = match valign {
        VAlign::Top => y,
        VAlign::Middle => y - h / 2.0,
        VAlign::Bottom => y - h,
    };
    Rect::new(left, top, w, h)
}

fn align_of(word: &str) -> Align {
    match word {
        "left" => Align::Left,
        "right" => Align::Right,
        _ => Align::Center,
    }
}

fn valign_of(word: &str) -> VAlign {
    match word {
        "top" => VAlign::Top,
        "bottom" => VAlign::Bottom,
        _ => VAlign::Middle,
    }
}

/// `getItemAlign`: where items sit, `align` unless `auto`, which picks the side of the chart
/// nearer the box.
fn item_align(vm: &Value, item_width: f32, size: (f32, f32)) -> String {
    if let Some(a) = vm.get("align").str().filter(|a| *a != "auto") {
        return a.to_string();
    }
    let horizontal = vm.get("orient").str() == Some("horizontal");
    let (reals, fakes) = if horizontal {
        (["top", "bottom", "height"], ["left", "right", "width"])
    } else {
        (["left", "right", "width"], ["top", "bottom", "height"])
    };
    let mut input = Map::new();
    input.insert(fakes[0].into(), Value::Number(0.0));
    input.insert(fakes[2].into(), Value::Number(10.0));
    input.insert(reals[0].into(), vm.get(reals[0]).clone());
    input.insert(reals[1].into(), vm.get(reals[1]).clone());
    input.insert(reals[2].into(), Value::Number(f64::from(item_width)));
    let pad = layout::padding(vm.get("padding"));
    let r = layout::rect(
        &Value::Object(input),
        Rect::new(0.0, 0.0, size.0, size.1),
        pad.map(f64::from),
    );
    let near = if horizontal {
        pad[0] + r.y + r.h * 0.5 < size.1 * 0.5
    } else {
        pad[3] + r.x + r.w * 0.5 < size.0 * 0.5
    };
    reals[usize::from(!near)].to_string()
}

/// Draws each visual map the option shows.
pub fn paint(ctx: &mut Ctx<'_, '_>, o: &Value) {
    for vm in o.get("visualMap").list() {
        if vm.get("show").bool() == Some(false) {
            continue;
        }
        let map = One::of(vm);
        match &map.kind {
            Kind::Continuous { .. } => continuous_view(ctx, vm, &map),
            Kind::Pieces(pieces) => piecewise_view(ctx, vm, &map, pieces),
        }
    }
}

/// The background behind `bounds` and its padding, placed where the option puts the box;
/// returns the offset to add to coordinates in the box's own frame.
fn place_box(ctx: &mut Ctx<'_, '_>, vm: &Value, bounds: Rect) -> (f32, f32) {
    let pad = layout::padding(vm.get("padding"));
    let bg = Rect::new(
        bounds.x - pad[3],
        bounds.y - pad[0],
        bounds.w + pad[1] + pad[3],
        bounds.h + pad[0] + pad[2],
    );
    let bw = vm.get("borderWidth").num().unwrap_or(0.0) as f32;
    let border = color_of(vm.get("borderColor")).filter(|_| bw > 0.0);
    // The box is measured with its border's stroke.
    let grow = if border.is_some() { bw / 2.0 } else { 0.0 };
    let (x, y) = layout::place(vm, (bg.w + 2.0 * grow, bg.h + 2.0 * grow), ctx.rect);
    let offset = (x + grow - bg.x, y + grow - bg.y);
    let at = Rect::new(bg.x + offset.0, bg.y + offset.1, bg.w, bg.h);
    if let Some(fill) = Fill::of(vm.get("backgroundColor")) {
        ctx.fill_rect(at, &fill);
    }
    if let Some(c) = border {
        ctx.stroke_rect(at, &LineStyle::solid(c, bw));
    }
    offset
}

/// The bar's frame in the box: how a point along the bar (`y`, from the low end) and across it
/// (`x`) lands, as `_createBarGroup` turns and flips it.
#[derive(Clone, Copy)]
struct Turn {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
}

impl Turn {
    fn at(self, (x, y): (f32, f32)) -> (f32, f32) {
        (self.a * x + self.c * y, self.b * x + self.d * y)
    }

    /// zrender's `transformDirection`.
    fn direction(self, word: &str) -> &'static str {
        let v = match word {
            "left" => (-1.0, 0.0),
            "right" => (1.0, 0.0),
            "top" => (0.0, -1.0),
            _ => (0.0, 1.0),
        };
        let (x, y) = self.at(v);
        if x.abs() > y.abs() {
            if x > 0.0 { "right" } else { "left" }
        } else if y > 0.0 {
            "bottom"
        } else {
            "top"
        }
    }

    /// The upright rectangle `x0..x1` across and `y0..y1` along the bar cover.
    fn rect(self, (x0, y0): (f32, f32), (x1, y1): (f32, f32)) -> Rect {
        let (a, b) = (self.at((x0, y0)), self.at((x1, y1)));
        Rect::new(
            a.0.min(b.0),
            a.1.min(b.1),
            (a.0 - b.0).abs(),
            (a.1 - b.1).abs(),
        )
    }
}

/// `ContinuousView`: a gradient bar with the ends' texts, and handles when `calculable`.
fn continuous_view(ctx: &mut Ctx<'_, '_>, vm: &Value, map: &One) {
    let Kind::Continuous { extent, range } = map.kind else {
        return;
    };
    let w = vm.get("itemWidth").num().unwrap_or(20.0) as f32;
    let h = vm.get("itemHeight").num().unwrap_or(140.0) as f32;
    let horizontal = vm.get("orient").str() == Some("horizontal");
    let inverse = vm.get("inverse").truthy();
    let precision = vm.get("precision").num().unwrap_or(0.0).max(0.0) as usize;
    let along = |v: f64| linear_map(v, extent, [0.0, f64::from(h)]) as f32;
    let align = item_align(vm, w, (ctx.rect.w, ctx.rect.h));
    let side = |near: &str| if align == near { 1.0 } else { -1.0 };
    let turn = match (horizontal, inverse) {
        (true, false) => Turn {
            a: 0.0,
            b: -side("bottom"),
            c: 1.0,
            d: 0.0,
        },
        (true, true) => Turn {
            a: 0.0,
            b: -side("bottom"),
            c: -1.0,
            d: 0.0,
        },
        (false, false) => Turn {
            a: side("left"),
            b: 0.0,
            c: 0.0,
            d: -1.0,
        },
        (false, true) => Turn {
            a: side("left"),
            b: 0.0,
            c: 0.0,
            d: 1.0,
        },
    };
    let color = |v: f64, inside: bool| map.controller_color(Some(v), None, Some(inside));
    let size = |v: f64, inside: bool| {
        let at = Pos::Along(linear_map(v, extent, [0.0, 1.0]));
        Visuals::number(&map.controller[usize::from(!inside)].size, at).map_or(w, |s| s as f32)
    };
    // `_makeColorGradient`: a hundred samples across the interval.
    let stops = |[a, b]: [f64; 2], inside: bool| {
        let step = (b - a) / 100.0;
        let mut out = vec![(0.0, color(a, inside))];
        for i in 1..100 {
            let v = a + step * f64::from(i);
            if v > b {
                break;
            }
            out.push((i as f32 / 100.0, color(v, inside)));
        }
        out.push((1.0, color(b, inside)));
        out
    };
    let st = text_style(ctx, vm);
    let gap = vm.get("textGap").num().unwrap_or(10.0) as f32;
    // `_createBarPoints`: the bar narrows where the controller's symbol size does.
    let out_sizes = [size(extent[0], false), size(extent[1], false)];
    let in_sizes = [size(range[0], true), size(range[1], true)];
    let widest = out_sizes[0].max(out_sizes[1]).max(in_sizes[0]).max(in_sizes[1]);
    let mut bounds = turn.rect((w - widest, 0.0), (w, h));
    let mut texts: Vec<(String, (f32, f32), Align, VAlign)> = Vec::new();
    // The handles, sized as the controller's symbols, with their values beside them; measured
    // at the bar's ends, where `ECharts` sketches them for the box.
    let handle_size =
        percent(vm.get("handleSize"), f64::from(w)).unwrap_or(f64::from(w) * 1.2) as f32;
    let icon = vm.get("handleIcon").str().unwrap_or("circle").to_string();
    let handle_style = vm.get("handleStyle");
    let border = color_of(handle_style.get("borderColor")).unwrap_or(Color::hex(0xffffff));
    let border_width = handle_style.get("borderWidth").num().unwrap_or(1.0) as f32 * 2.0;
    let ends = [along(range[0]), along(range[1])];
    let mut thumbs: Vec<(Path, Color)> = Vec::new();
    if vm.get("calculable").truthy() {
        let left = turn.direction("left");
        let half = handle_size / 2.0;
        let icon_box = Rect::new(-half, -half, handle_size, handle_size);
        for i in 0..2 {
            let label = format_value(vm, Ok(range[i]), precision, ["<", ">"]);
            let s = in_sizes[i];
            let scale = s / w;
            for (end, kept) in [([0.0, h][i], false), (ends[i], true)] {
                let mut path = Path::new();
                if !symbol::shape(&mut path, &icon, icon_box, true) {
                    continue;
                }
                let at = turn.at((w - s / 2.0, end));
                let (a, b, c, d) = (turn.a, turn.b, turn.c, turn.d);
                path.transform([a * scale, b * scale, c * scale, d * scale, at.0, at.1]);
                let mut point = turn.at((w - s / 2.0 + handle_size * scale, end));
                if horizontal {
                    let lead = left == "left" || left == "top";
                    point.1 += if lead { (w - s) / 2.0 } else { (w - s) / -2.0 };
                }
                let al = if horizontal {
                    Align::Center
                } else {
                    align_of(left)
                };
                if kept {
                    thumbs.push((path, color(range[i], true)));
                    texts.push((label.clone(), point, al, VAlign::Middle));
                } else {
                    if let Some(r) = path.bounds() {
                        let g = border_width / 2.0;
                        bounds = union(
                            bounds,
                            Rect::new(r.x - g, r.y - g, r.w + 2.0 * g, r.h + 2.0 * g),
                        );
                    }
                    let size = ctx.text_size(&label, &st);
                    bounds = union(bounds, text_rect(point, size, al, VAlign::Middle));
                }
            }
        }
    }
    // The ends' texts: `text[1]` at the low end, `text[0]` at the high end.
    let ends_text = vm.get("text");
    if !ends_text.is_null() {
        let ts = vm.get("textStyle");
        for (index, local, word) in [(0, -gap, "bottom"), (1, h + gap, "top")] {
            let text = ends_text.at(1 - index).text().unwrap_or_default();
            let at = turn.at((w / 2.0, local));
            let dir = turn.direction(word);
            let al = match ts.get("align").str() {
                Some(a) => align_of(a),
                None if horizontal => align_of(dir),
                None => Align::Center,
            };
            let va = ts.get("verticalAlign").str();
            let va = valign_of(va.unwrap_or(if horizontal { "middle" } else { dir }));
            if text.is_empty() {
                // An empty text measures as a point where the bar starts.
                bounds = union(bounds, Rect::new(0.0, 0.0, 0.0, 0.0));
                continue;
            }
            let size = ctx.text_size(&text, &st);
            bounds = union(bounds, text_rect(at, size, al, va));
            texts.push((text, at, al, va));
        }
    }
    let (ox, oy) = place_box(ctx, vm, bounds);
    // The bar: out of range over the whole extent, then in range over the selection, both
    // within the bar's rounded outline.
    let (gx, gy) = (ox - ctx.rect.x, oy - ctx.rect.y);
    let gradient = |interval: [f64; 2], inside: bool, from: f32, to: f32| {
        let (a, b) = (turn.at((0.0, from)), turn.at((0.0, to)));
        Fill::Linear {
            line: [a.0 + gx, a.1 + gy, b.0 + gx, b.1 + gy],
            stops: stops(interval, inside),
            global: true,
        }
    };
    let whole = turn.rect((0.0, 0.0), (w, h));
    let whole = Rect::new(whole.x + ox, whole.y + oy, whole.w, whole.h);
    let bars = [
        ([0.0, h], out_sizes, gradient(extent, false, 0.0, h)),
        (ends, in_sizes, gradient(range, true, ends[0], ends[1])),
    ];
    let clip = ctx.clip();
    for ([lo, hi], sizes, fill) in bars {
        if hi <= lo {
            continue;
        }
        if sizes == [w, w] {
            let part = turn.rect((0.0, lo), (w, hi));
            let part = Rect::new(part.x + ox, part.y + oy, part.w, part.h);
            ctx.fill_round_rect(part, corner_radii(whole, part, 3.0), &fill);
            continue;
        }
        let points = [(w - sizes[0], lo), (w, lo), (w, hi), (w - sizes[1], hi)];
        let mut path = Path::new();
        for (i, p) in points.into_iter().enumerate() {
            let (x, y) = turn.at(p);
            if i == 0 {
                path.move_to(x + ox, y + oy);
            } else {
                path.line_to(x + ox, y + oy);
            }
        }
        path.close();
        ctx.fill_path(&path, &fill, clip);
    }
    for (mut path, color) in thumbs {
        path.transform([1.0, 0.0, 0.0, 1.0, ox, oy]);
        if border_width > 0.0 {
            ctx.stroke_path(&path, &LineStyle::solid(border, border_width), clip);
        }
        ctx.fill_path(&path, &Fill::Solid(color), clip);
    }
    for (text, at, al, va) in texts {
        ctx.text(&text, (at.0 + ox, at.1 + oy), al, va, &st);
    }
}

/// The radii of `part`'s corners: `r` where they meet the corners of `whole`, as the bar's
/// rounded clip cuts them.
fn corner_radii(whole: Rect, part: Rect, r: f32) -> [f32; 4] {
    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
    let (left, right) = (near(part.x, whole.x), near(part.right(), whole.right()));
    let (top, bottom) = (near(part.y, whole.y), near(part.bottom(), whole.bottom()));
    let at = |a: bool, b: bool| if a && b { r } else { 0.0 };
    [
        at(top, left),
        at(top, right),
        at(bottom, right),
        at(bottom, left),
    ]
}

/// `PiecewiseView`: a symbol for each piece with its text, in a row or a column, between the
/// ends' texts.
fn piecewise_view(ctx: &mut Ctx<'_, '_>, vm: &Value, map: &One, pieces: &[Piece]) {
    let w = vm.get("itemWidth").num().unwrap_or(20.0) as f32;
    let h = vm.get("itemHeight").num().unwrap_or(14.0) as f32;
    let horizontal = vm.get("orient").str() == Some("horizontal");
    let inverse = vm.get("inverse").truthy();
    let gap = vm.get("textGap").num().unwrap_or(10.0) as f32;
    let item_gap = vm.get("itemGap").num().unwrap_or(10.0) as f32;
    let st = text_style(ctx, vm);
    let ends_option = vm.get("text");
    let mut ends: Vec<String> =
        ends_option.items().iter().map(|t| t.text().unwrap_or_default()).collect();
    let show_label = vm.get("showLabel").bool().unwrap_or(ends_option.is_null());
    let align = if horizontal {
        let own = vm.get("align").str().filter(|a| *a != "auto");
        own.unwrap_or("left").to_string()
    } else {
        item_align(vm, w, (ctx.rect.w, ctx.rect.h))
    };
    let ts = vm.get("textStyle");
    let label_align = ts.get("align").str().map_or(align_of(&align), align_of);
    let label_valign = valign_of(ts.get("verticalAlign").str().unwrap_or("middle"));
    // `_getViewData`: pieces run low to high; the view puts them in screen order.
    let mut order: Vec<usize> = (0..pieces.len()).collect();
    if horizontal == inverse {
        order.reverse();
    } else {
        ends.reverse();
    }
    let item_symbol = vm.get("itemSymbol").str().unwrap_or("roundRect").to_string();
    // Each piece's color, symbol and state, as the controller gives them.
    let looks: Vec<(Color, String, bool)> = pieces
        .iter()
        .map(|p| {
            let (num, text) = p.represent();
            let color = map.controller_color(num, text.as_deref(), None);
            let found = map.locate(num, text.as_deref());
            let inside = found.as_ref().is_some_and(|f| f.0);
            let kind = p
                .symbol
                .clone()
                .filter(|_| inside)
                .or_else(|| {
                    let (_, at, _) = found?;
                    let state = &map.controller[usize::from(!inside)];
                    state.symbol(at).map(str::to_string)
                })
                .unwrap_or_else(|| item_symbol.clone());
            (color, kind, inside)
        })
        .collect();
    enum Item {
        End(String),
        Piece(usize),
    }
    let mut items = Vec::new();
    if let Some(first) = ends.first().filter(|t| !t.is_empty()) {
        items.push(Item::End(first.clone()));
    }
    items.extend(order.iter().map(|&i| Item::Piece(i)));
    if let Some(last) = ends.get(1).filter(|t| !t.is_empty()) {
        items.push(Item::End(last.clone()));
    }
    let end_at = if show_label {
        (if align == "right" { w } else { 0.0 }, h / 2.0)
    } else {
        (w / 2.0, h / 2.0)
    };
    let end_align = if show_label {
        align_of(&align)
    } else {
        Align::Center
    };
    let label_at = (if align == "right" { -gap } else { w + gap }, h / 2.0);
    let rects: Vec<Rect> = items
        .iter()
        .map(|item| match item {
            Item::End(text) => {
                let size = ctx.text_size(text, &st);
                text_rect(end_at, size, end_align, VAlign::Middle)
            }
            Item::Piece(i) => {
                let mut path = Path::new();
                let mut r = Rect::new(0.0, 0.0, w, h);
                if symbol::shape(&mut path, &looks[*i].1, r, false)
                    && let Some(b) = path.bounds()
                {
                    r = b;
                }
                if show_label {
                    let size = ctx.text_size(&pieces[*i].text, &st);
                    r = union(r, text_rect(label_at, size, label_align, label_valign));
                }
                r
            }
        })
        .collect();
    // `layout.box`: each item follows the last one's box, `itemGap` on.
    let mut origins = Vec::with_capacity(items.len());
    let (mut x, mut y) = (0.0f32, 0.0f32);
    for (i, r) in rects.iter().enumerate() {
        origins.push((x, y));
        let next = rects.get(i + 1);
        if horizontal {
            x += r.w + next.map_or(0.0, |n| r.x - n.x) + item_gap;
        } else {
            y += r.h + next.map_or(0.0, |n| r.y - n.y) + item_gap;
        }
    }
    let bounds = rects
        .iter()
        .zip(&origins)
        .map(|(r, o)| Rect::new(r.x + o.0, r.y + o.1, r.w, r.h))
        .reduce(union)
        .unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
    let (ox, oy) = place_box(ctx, vm, bounds);
    for (item, (x, y)) in items.iter().zip(origins) {
        let (x, y) = (x + ox, y + oy);
        match item {
            Item::End(text) => {
                let at = (x + end_at.0, y + end_at.1);
                ctx.text(text, at, end_align, VAlign::Middle, &st);
            }
            Item::Piece(i) => {
                let (color, kind, inside) = &looks[*i];
                let center = (x + w / 2.0, y + h / 2.0);
                symbol::draw(ctx, kind, center, (w, h), &Fill::Solid(*color), None, 0.0);
                if show_label {
                    let fade = if *inside { 1.0 } else { 0.5 };
                    let opacity = ts.get("opacity").num().map_or(fade, |o| o as f32);
                    let faded = TextStyle {
                        color: Color {
                            a: st.color.a * opacity,
                            ..st.color
                        },
                        ..st
                    };
                    let at = (x + label_at.0, y + label_at.1);
                    ctx.text(&pieces[*i].text, at, label_align, label_valign, &faded);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn option(json: &str) -> Value {
        Value::parse(json).unwrap()
    }

    #[test]
    fn split_pieces_give_shared_bounds_to_the_lower_piece() {
        let vm = option(r##"{"min":0,"max":10,"splitNumber":4,"orient":"vertical"}"##);
        let list = pieces(&vm);
        let texts: Vec<&str> = list.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(texts, ["0.0 - 2.5", "2.5 - 5.0", "5.0 - 7.5", "7.5 - 10.0"]);
        assert_eq!(list[1].close, [false, true]);
        assert_eq!(find_piece(Some(2.5), None, &list, false), Some(0));
    }

    #[test]
    fn open_pieces_read_with_edge_symbols() {
        let vm =
            option(r##"{"pieces":[{"gt":300},{"gt":0,"lte":50},{"lt":0}],"orient":"vertical"}"##);
        let texts: Vec<String> = pieces(&vm).into_iter().map(|p| p.text).collect();
        assert_eq!(texts, ["< 0", "0 - 50", "> 300"]);
    }

    #[test]
    fn a_range_at_the_extent_holds_values_past_it() {
        let o = option(
            r##"{"visualMap":[{"min":0,"max":10,"range":[0,10],
                "target":{"inRange":{"color":["#000000","#ffffff"]},"outOfRange":{"color":["rgba(0,0,0,0)"]}}}]}"##,
        );
        let vm = VisualMap::of(&o, 0).unwrap();
        let c = vm.color(&[Cell::Num(25.0)]).unwrap();
        assert_eq!((c.r, c.a), (1.0, 1.0));
        let o = option(
            r##"{"visualMap":[{"min":0,"max":10,"range":[2,8],
                "target":{"inRange":{"color":["#000000","#ffffff"]},"outOfRange":{"color":["rgba(0,0,0,0)"]}}}]}"##,
        );
        let vm = VisualMap::of(&o, 0).unwrap();
        assert_eq!(vm.color(&[Cell::Num(9.0)]).unwrap().a, 0.0);
    }

    #[test]
    fn categories_take_their_own_colors() {
        let o = option(
            r##"{"visualMap":[{"type":"piecewise","categories":["a","b","c"],"orient":"vertical",
                "target":{"inRange":{"color":["#ff0000","#00ff00","#0000ff"]},"outOfRange":{"color":"#dddddd"}}}]}"##,
        );
        let vm = VisualMap::of(&o, 0).unwrap();
        let c = vm.color(&[Cell::Str("b".into())]).unwrap();
        assert_eq!((c.r, c.g, c.b), (0.0, 1.0, 0.0));
        let c = vm.color(&[Cell::Str("z".into())]).unwrap();
        assert!((c.r - 0xdd as f32 / 255.0).abs() < 1e-6);
    }
}
