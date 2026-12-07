//! The matrix coordinate system and component (`coord/matrix`, `component/matrix`): a table
//! whose header trees along x and y lay out the cells that series sit in.
//!
//! Each header is a tree of cells. Its leaves line up with the columns (or rows) of the body,
//! and its levels stack away from the body. Sizes given to leaves and levels are taken first,
//! the rest is shared evenly, and the last leaf reaches the far edge. Cells of the body and of
//! the corner between the headers can be merged across several leaves.

use std::collections::{HashMap, HashSet};

use cpui_render::Rect;

use super::Series;
use super::cartesian::series_label;
use super::draw::{Ctx, LineStyle, crisp, dash, text_anchor};
use super::layout;
use super::number::percent;
use super::style::{Fill, TextStyle, color_of, label_color};
use super::visualmap::VisualMap;
use crate::json::{Map, Value, js_number};

static NONE: Value = Value::Null;

/// JavaScript's `Math.round`: halves round up.
fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// `Math.min`, which is NaN when either side is.
fn min_nan(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// `Math.max`, which is NaN when either side is.
fn max_nan(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// `confineSize`: `size` between 0 and `limit`.
fn confine(size: f64, limit: f64) -> f64 {
    max_nan(min_nan(size, limit), 0.0)
}

/// A point with `along` on dimension `idx` and `across` on the other.
fn on(idx: usize, along: i64, across: i64) -> [i64; 2] {
    let mut p = [0; 2];
    p[idx] = along;
    p[1 - idx] = across;
    p
}

/// `{value: v}`, the option of a header cell given as a bare value.
fn valued(v: Value) -> Value {
    Value::Object(Map::from_iter([("value".to_string(), v)]))
}

/// A header cell: a leaf, which a column or row of the body lines up with, or a parent over
/// several.
#[derive(Debug, Clone)]
struct DimCell {
    level: usize,
    /// The locator of its first leaf.
    first: usize,
    /// Its locators: along its own dimension its first leaf's, across it its level's, counted
    /// back from the body (-1 the level next to the body).
    id: [i64; 2],
    /// How many leaves and levels it covers.
    span: [i64; 2],
    option: Value,
    /// Its start and length along its own dimension.
    xy: f64,
    wh: f64,
    /// Its box: x, y, width and height.
    rect: [f64; 4],
}

/// A level of a header tree: a row of the x header or a column of the y header.
#[derive(Debug, Clone)]
struct Level<'o> {
    option: &'o Value,
    id: [i64; 2],
    /// Its start and length across its dimension.
    xy: f64,
    wh: f64,
}

/// `MatrixDim`: one header, its cells (the leaves first, in order) and its levels.
struct Dim<'o> {
    /// 0 for x, 1 for y.
    idx: usize,
    opt: &'o Value,
    cells: Vec<DimCell>,
    leaves: usize,
    levels: Vec<Level<'o>>,
    /// The cell each value names.
    by_value: HashMap<String, usize>,
    /// Whether the cells come from the option, where a number in series data is a cell's
    /// index, rather than from the values series give.
    given: bool,
}

impl<'o> Dim<'o> {
    /// The header `opt` describes, or the one the values `collected` from series make.
    fn new(idx: usize, opt: &'o Value, collected: Vec<String>) -> Dim<'o> {
        let mut dim = Dim {
            idx,
            opt,
            cells: Vec::new(),
            leaves: 0,
            levels: Vec::new(),
            by_value: HashMap::new(),
            given: true,
        };
        match (opt.get("data"), opt.get("length").number()) {
            (Value::Null, Some(n)) => dim.fill_items(&vec![Value::Null; n.max(0.0) as usize]),
            (Value::Null, None) => dim.fill_values(collected),
            (data, _) => dim.fill_items(data.items()),
        }
        dim
    }

    /// `_initByDimModelData`: the cells of a tree of values, ordered leaves first, then each
    /// leaf's parents level by level.
    fn fill_items(&mut self, items: &[Value]) {
        let mut lists: Vec<Vec<DimCell>> = Vec::new();
        let mut depth = 0;
        self.leaves = self.traverse(items, 0, 0, &mut lists, &mut depth);
        let total: usize = lists.iter().map(Vec::len).sum();
        let upper = if self.idx == 0 { "X" } else { "Y" };
        let mut dup_base = 0.0f64;
        let mut values = Vec::with_capacity(total);
        while self.cells.len() < total {
            for list in &mut lists {
                if let Some(cell) = list.pop() {
                    let value = cell.option.get("value").str().map(str::to_owned);
                    let made = (value.as_deref())
                        .and_then(|v| v.strip_prefix(upper))
                        .filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
                    if let Some(n) = made.and_then(|d| d.parse::<f64>().ok()) {
                        dup_base = dup_base.max(n + 1.0);
                    }
                    values.push(value);
                    self.cells.push(cell);
                }
            }
        }
        // `ensureValueUnique`: missing and repeated values get made-up ones, `X0`, `X1`…
        let mut seen = HashSet::new();
        for (i, value) in values.into_iter().enumerate() {
            let value = match value {
                Some(v) if !seen.contains(&v) => v,
                _ => {
                    let v = format!("{upper}{}", js_number(dup_base));
                    dup_base += 1.0;
                    if let Value::Object(map) = &mut self.cells[i].option {
                        map.insert("value".into(), Value::String(v.clone()));
                    }
                    v
                }
            };
            seen.insert(value.clone());
            self.by_value.insert(value, i);
        }
        let idx = self.idx;
        for cell in &mut self.cells[..self.leaves] {
            // A leaf reaches down to the body across the levels under it.
            cell.span[1 - idx] = (depth - cell.level) as i64;
        }
        for cell in &mut self.cells {
            cell.id = on(idx, cell.first as i64, cell.level as i64 - depth as i64);
        }
        self.set_levels(depth);
    }

    /// `traverseInitCells`: files the cells of `items`, the first starting at leaf `first`, by
    /// their first leaf; returns how many leaves they cover.
    fn traverse(
        &self,
        items: &[Value],
        mut first: usize,
        level: usize,
        lists: &mut Vec<Vec<DimCell>>,
        depth: &mut usize,
    ) -> usize {
        let mut total = 0;
        for item in items {
            let option = match item {
                Value::String(s) => valued(Value::String(s.clone())),
                Value::Object(_) if matches!(item.get("value"), Value::Null | Value::String(_)) => {
                    item.clone()
                }
                _ => valued(Value::Null),
            };
            let children = option.get("children").items().to_vec();
            if lists.len() <= first {
                lists.resize_with(first + 1, Vec::new);
            }
            lists[first].push(DimCell {
                level,
                first,
                id: [0, 0],
                span: [1, 1],
                option,
                xy: f64::NAN,
                wh: f64::NAN,
                rect: [f64::NAN; 4],
            });
            let at = lists[first].len() - 1;
            *depth = (*depth).max(level + 1);
            let span = self.traverse(&children, first, level + 1, lists, depth).max(1);
            lists[first][at].span[self.idx] = span as i64;
            total += span;
            first += span;
        }
        total
    }

    /// `_initBySeriesData`: one level of leaves, the values series give, in order.
    fn fill_values(&mut self, values: Vec<String>) {
        self.given = false;
        for (n, v) in values.into_iter().enumerate() {
            self.cells.push(DimCell {
                level: 0,
                first: n,
                id: on(self.idx, n as i64, -1),
                span: [1, 1],
                option: valued(Value::String(v.clone())),
                xy: f64::NAN,
                wh: f64::NAN,
                rect: [f64::NAN; 4],
            });
            self.by_value.entry(v).or_insert(n);
        }
        self.leaves = self.cells.len();
        self.set_levels(1);
    }

    /// `_initLevelIdOptions`: `count` levels, with the options `levels` gives them.
    fn set_levels(&mut self, count: usize) {
        let options = self.opt.get("levels").items();
        self.levels = (0..count)
            .map(|i| Level {
                option: options.get(i).unwrap_or(&NONE),
                id: on(self.idx, 0, i as i64 - count as i64),
                xy: f64::NAN,
                wh: f64::NAN,
            })
            .collect();
    }

    fn shown(&self) -> bool {
        self.opt.get("show").truthy()
    }

    /// `getCell`: the cell `value` names, a string by its value and a number by its index.
    fn cell(&self, value: &Value) -> Option<&DimCell> {
        let i = match value {
            Value::String(s) => *self.by_value.get(s)?,
            Value::Number(n) => {
                let i = js_round(*n);
                if i.is_nan() || i < 0.0 {
                    return None;
                }
                i as usize
            }
            _ => return None,
        };
        self.cells.get(i)
    }

    /// A series' value along this header as `getCell` takes it: given cells read a number as
    /// an index, collected ones as a value.
    fn key(&self, v: &Value) -> Value {
        match v {
            Value::Number(n) if !self.given => Value::String(js_number(*n)),
            other => other.clone(),
        }
    }
}

/// Where a locator along a dimension is: a header cell of that dimension, or a level of the
/// other header.
#[derive(Debug, Clone, Copy)]
struct Unit {
    id: [i64; 2],
    /// A header cell's span along the dimension; levels have none.
    span: Option<i64>,
}

/// The leaves and levels from one locator to another along each dimension, both included.
type Range = [[f64; 2]; 2];

const NAN_RANGE: Range = [[f64::NAN; 2]; 2];

fn valid(r: &Range) -> bool {
    r.iter().flatten().all(|v| !v.is_nan())
}

/// `MatrixClampOption`: whether a range is held to the body or the corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clamp {
    None,
    Body,
    Corner,
}

/// A cell of the body or the corner the option says something about.
#[derive(Debug, Clone)]
struct Given {
    /// The option the cell takes, in `Merges::options`.
    option: Option<usize>,
    /// The top left cell of the merged cell it is in.
    in_span_of: Option<(i64, i64)>,
    /// A merged cell's top left cell: what it covers.
    owner: bool,
    span: Option<[i64; 2]>,
    range: Range,
    span_rect: [f64; 4],
}

/// `MatrixBodyCorner`: the cells of the body or the corner the option gives, merged ones
/// among them.
#[derive(Default)]
struct Merges {
    options: Vec<Value>,
    cells: HashMap<(i64, i64), Given>,
    owners: Vec<(i64, i64)>,
}

/// A parsed `body.data` or `corner.data` item.
struct Parsed {
    id: [i64; 2],
    span: [i64; 2],
    range: Range,
    option: usize,
    owner: bool,
}

impl Parsed {
    fn new(range: Range, option: usize, owner: bool) -> Parsed {
        let id = [range[0][0] as i64, range[1][0] as i64];
        let span = [
            range[0][1] as i64 - id[0] + 1,
            range[1][1] as i64 - id[1] + 1,
        ];
        Parsed {
            id,
            span,
            range,
            option,
            owner,
        }
    }
}

/// `expandXYLocatorRangeIfIntersect`.
fn expand_if_intersect(this: &mut Range, other: &Range) -> bool {
    let meets = |d: usize| this[d][1] >= other[d][0] && this[d][0] <= other[d][1];
    if !meets(0) || !meets(1) {
        return false;
    }
    for d in 0..2 {
        this[d][0] = this[d][0].min(other[d][0]);
        this[d][1] = this[d][1].max(other[d][1]);
    }
    true
}

/// `resolveXYLocatorRangeByCellMerge`: grows `range` over every merged cell it meets among
/// `merges`, until it meets no more; marks those it took in.
fn resolve_merges(range: &mut Range, marks: &mut [bool], merges: &[(bool, Range)]) {
    marks.fill(false);
    loop {
        let mut grown = false;
        for (k, (owner, other)) in merges.iter().enumerate() {
            if !marks[k] && *owner && expand_if_intersect(range, other) {
                marks[k] = true;
                grown = true;
            }
        }
        if !grown {
            break;
        }
    }
}

impl Merges {
    /// `fillCellMap`: the cells `opt.data` gives, of the body (`Clamp::Body`) or the corner.
    fn new(kind: Clamp, opt: &Value, dims: &[Dim<'_>; 2]) -> Merges {
        let mut merges = Merges::default();
        let mut parsed = Vec::new();
        for item in opt.get("data").items() {
            if !matches!(item, Value::Object(_)) || !matches!(item.get("coord"), Value::Array(_)) {
                continue;
            }
            let clamp = if item.get("coordClamp").truthy() {
                kind
            } else {
                Clamp::None
            };
            let range = parse_range(
                dims,
                item.get("coord").at(0),
                item.get("coord").at(1),
                clamp,
            );
            if !valid(&range) {
                continue;
            }
            merges.options.push(item.clone());
            let owner = item.get("mergeCells").truthy();
            parsed.push(Parsed::new(range, merges.options.len() - 1, owner));
        }
        // Merged cells that meet join, and the one taking them in starts again at the joint
        // top left corner (its own option without `coord`).
        let mut marks = Vec::new();
        let mut i = 0;
        while i < parsed.len() {
            if parsed[i].owner {
                let before: Vec<(bool, Range)> =
                    parsed[..i].iter().map(|p| (p.owner, p.range)).collect();
                marks.resize(i, false);
                let mut range = parsed[i].range;
                resolve_merges(&mut range, &mut marks[..i], &before);
                parsed[i].range = range;
                for (p, &taken) in parsed[..i].iter_mut().zip(&marks[..i]) {
                    if taken {
                        p.owner = false;
                    }
                }
                let id = parsed[i].id;
                if range[0][0] != id[0] as f64 || range[1][0] != id[1] as f64 {
                    parsed[i].owner = false;
                    let mut option = merges.options[parsed[i].option].clone();
                    if let Value::Object(map) = &mut option {
                        map.insert("coord".into(), Value::Null);
                    }
                    merges.options.push(option);
                    parsed.push(Parsed::new(range, merges.options.len() - 1, true));
                }
            }
            i += 1;
        }
        let blank = || Given {
            option: None,
            in_span_of: None,
            owner: false,
            span: None,
            range: NAN_RANGE,
            span_rect: [f64::NAN; 4],
        };
        for p in &parsed {
            let top_left = (p.id[0], p.id[1]);
            let cell = merges.cells.entry(top_left).or_insert_with(blank);
            if p.owner {
                cell.owner = true;
                cell.span = Some(p.span);
                cell.range = p.range;
                merges.owners.push(top_left);
            }
            for y in 0..p.span[1] {
                for x in 0..p.span[0] {
                    let cell = merges.cells.entry((p.id[0] + x, p.id[1] + y)).or_insert_with(blank);
                    cell.option = Some(p.option);
                    if p.owner {
                        cell.in_span_of = Some(top_left);
                    }
                }
            }
        }
        merges
    }

    /// `expandRangeByCellMerge`: a range grown over the merged cells it meets.
    fn expand(&self, range: &mut Range) {
        if valid(range) && range[0][0] == range[0][1] && range[1][0] == range[1][1] {
            let at = (range[0][0] as i64, range[1][0] as i64);
            if let Some(owner) = self.cells.get(&at).and_then(|c| c.in_span_of) {
                *range = self.cells[&owner].range;
                return;
            }
        }
        let merges: Vec<(bool, Range)> = (self.owners.iter())
            .map(|k| (self.cells[k].owner, self.cells[k].range))
            .collect();
        let mut marks = vec![false; merges.len()];
        resolve_merges(range, &mut marks, &merges);
    }
}

/// `coordDataToAllCellLevelLayout`: the header cell `value` names along `d`, or for a negative
/// number, the level of the other header it counts back to.
fn locate(dims: &[Dim<'_>; 2], d: usize, value: &Value) -> Option<Unit> {
    if let Some(c) = dims[d].cell(value) {
        return Some(Unit {
            id: c.id,
            span: Some(c.span[d]),
        });
    }
    let n = value.number().filter(|&n| n < 0.0)?;
    let other = &dims[1 - d];
    let i = usize::try_from(js_round(n) as i64 + other.levels.len() as i64).ok()?;
    other.levels.get(i).map(|l| Unit {
        id: l.id,
        span: None,
    })
}

/// `getUnitLayoutInfo`: where locator `loc` starts along `d`, and its length: a leaf of that
/// header when not negative, else a level of the other.
fn unit(dims: &[Dim<'_>; 2], d: usize, loc: i64) -> Option<(f64, f64)> {
    if loc >= 0 {
        let dim = &dims[d];
        let c = dim.cells.get(loc as usize).filter(|_| (loc as usize) < dim.leaves)?;
        Some((c.xy, c.wh))
    } else {
        let other = &dims[1 - d];
        let i = usize::try_from(loc + other.levels.len() as i64).ok()?;
        other.levels.get(i).map(|l| (l.xy, l.wh))
    }
}

/// `layOutRectOneDimBasedOnUnit`: the start and length along `d` of `span` units from `id`.
fn extent(dims: &[Dim<'_>; 2], d: usize, id: [i64; 2], span: [i64; 2]) -> (f64, f64) {
    let Some((xy, wh)) = unit(dims, d, id[d]) else {
        return (f64::NAN, f64::NAN);
    };
    if span[d] > 1 {
        return match unit(dims, d, id[d] + span[d] - 1) {
            Some((xy2, wh2)) => (xy, xy2 + wh2 - xy),
            None => (xy, f64::NAN),
        };
    }
    (xy, wh)
}

/// `parseCoordRangeOptionOnOneDim`: the units a coordinate covers along `d`: one value or the
/// first and last of a list, each a header cell with all its leaves or a level.
fn parse_range_dim(dims: &[Dim<'_>; 2], d: usize, v: &Value, clamp: Clamp) -> [f64; 2] {
    let values: Vec<&Value> = match v {
        Value::Array(items) => items.iter().collect(),
        other => vec![other],
    };
    let mut r = [f64::INFINITY, f64::NEG_INFINITY];
    if values.is_empty() {
        r = [f64::NAN; 2];
    }
    let ends = if values.len() > 1 {
        vec![0, values.len() - 1]
    } else {
        vec![0]
    };
    for &k in ends.iter().filter(|_| !values.is_empty()) {
        match locate(dims, d, values[k]) {
            None => r = [f64::NAN; 2],
            Some(u) => {
                let a = u.id[d] as f64;
                let b = a + u.span.map_or(0, |s| s - 1) as f64;
                r = [min_nan(min_nan(r[0], a), b), max_nan(max_nan(r[1], a), b)];
            }
        }
    }
    if clamp != Clamp::None {
        let mut lo = -(dims[1 - d].levels.len() as f64);
        let mut hi = dims[d].leaves as f64 - 1.0;
        match clamp {
            Clamp::Body => lo = lo.max(0.0),
            Clamp::Corner => hi = hi.min(-1.0),
            Clamp::None => {}
        }
        if hi < lo {
            (lo, hi) = (f64::NAN, f64::NAN);
        }
        if r[0].is_nan() {
            r[0] = lo;
        }
        if r[1].is_nan() {
            r[1] = hi;
        }
        r = r.map(|v| max_nan(min_nan(v, hi), lo));
    }
    r
}

/// `parseCoordRangeOption` for a coordinate `[x, y]`.
fn parse_range(dims: &[Dim<'_>; 2], x: &Value, y: &Value, clamp: Clamp) -> Range {
    [
        parse_range_dim(dims, 0, x, clamp),
        parse_range_dim(dims, 1, y, clamp),
    ]
}

/// What the matrix draws: shapes in `z2` order, each cell's text just above it.
enum Mark {
    Rect {
        rect: Rect,
        fill: Option<Fill>,
        stroke: Option<LineStyle>,
    },
    Line {
        from: (f32, f32),
        to: (f32, f32),
        style: LineStyle,
    },
    Text {
        text: String,
        rect: Rect,
        label: Value,
    },
}

/// A matrix: its box, its headers, and the cells of its body and corner.
pub(crate) struct Matrix<'o> {
    opt: &'o Value,
    rect: [f64; 4],
    dims: [Dim<'o>; 2],
    body: Merges,
    corner: Merges,
}

impl<'o> Matrix<'o> {
    /// `Matrix._resize`: the headers, the units along each dimension and every cell's box.
    fn new(opt: &'o Value, chart: Rect, collected: [Vec<String>; 2]) -> Matrix<'o> {
        let [xs, ys] = collected;
        let dims = [Dim::new(0, opt.get("x"), xs), Dim::new(1, opt.get("y"), ys)];
        let body = Merges::new(Clamp::Body, opt.get("body"), &dims);
        let corner = Merges::new(Clamp::Corner, opt.get("corner"), &dims);
        let r = layout::rect(opt, chart, [0.0; 4]);
        let mut m = Matrix {
            opt,
            rect: [r.x, r.y, r.w, r.h].map(f64::from),
            dims,
            body,
            corner,
        };
        m.lay_out_units(0);
        m.lay_out_units(1);
        m.lay_out_cells(0);
        m.lay_out_cells(1);
        m.lay_out_merges();
        m
    }

    /// `layOutUnitsOnDimension`: along `d`, the other header's levels then this header's
    /// leaves: given sizes first, the rest shared, and the last leaf reaching the far edge.
    fn lay_out_units(&mut self, d: usize) {
        let size = self.rect[2 + d];
        let start = self.rect[d];
        let other_shown = self.dims[1 - d].shown();
        let other_opt = self.dims[1 - d].opt;
        let [first, second] = &mut self.dims;
        let (this, other) = if d == 0 {
            (first, second)
        } else {
            (second, first)
        };
        for c in &mut this.cells {
            (c.xy, c.wh) = (f64::NAN, f64::NAN);
        }
        for l in &mut other.levels {
            (l.xy, l.wh) = (f64::NAN, f64::NAN);
        }
        let mut rest = size;
        let mut count = this.leaves + other.levels.len();
        let mut take = |wh: &mut f64, v: &Value| {
            let given = confine(percent(v, size).unwrap_or(f64::NAN), size);
            if !given.is_nan() {
                *wh = confine(given, rest);
                rest = confine(rest - *wh, f64::INFINITY);
                count -= 1;
            }
        };
        let zero = Value::Number(0.0);
        for l in &mut other.levels {
            let v = if !other_shown {
                &zero
            } else if l.option.get("levelSize").is_null() {
                other_opt.get("levelSize")
            } else {
                l.option.get("levelSize")
            };
            take(&mut l.wh, v);
        }
        for c in &mut this.cells[..this.leaves] {
            take(&mut c.wh, c.option.get("size"));
        }
        let computed = if count > 0 { rest / count as f64 } else { 0.0 };
        let stretch = count > 0 || rest < 1.0;
        let last = this.leaves as i64 - 1;
        let mut at = start;
        let mut place = |xy: &mut f64, wh: &mut f64, id: i64| {
            if wh.is_nan() {
                *wh = computed;
            }
            *xy = at;
            if id == last && stretch {
                *wh = start + size - *xy;
            }
            at += *wh;
        };
        for l in &mut other.levels {
            place(&mut l.xy, &mut l.wh, l.id[d]);
        }
        for c in &mut this.cells[..this.leaves] {
            place(&mut c.xy, &mut c.wh, c.id[d]);
        }
    }

    /// `layOutDimCellsRestInfoByUnit`: every header cell's box, from the units it covers.
    fn lay_out_cells(&mut self, d: usize) {
        let boxes: Vec<[f64; 4]> = (self.dims[d].cells.iter())
            .map(|c| {
                let (x, w) = extent(&self.dims, 0, c.id, c.span);
                let (y, h) = extent(&self.dims, 1, c.id, c.span);
                [x, y, w, h]
            })
            .collect();
        let leaves = self.dims[d].leaves;
        for (i, (c, b)) in self.dims[d].cells.iter_mut().zip(boxes).enumerate() {
            c.rect = b;
            if i >= leaves {
                (c.xy, c.wh) = (b[d], b[2 + d]);
            }
        }
    }

    /// `layOutBodyCornerCellMerge`: the boxes of merged cells.
    fn lay_out_merges(&mut self) {
        for merges in [&mut self.body, &mut self.corner] {
            let keys: Vec<(i64, i64)> = merges.cells.keys().copied().collect();
            for key in keys {
                let cell = &merges.cells[&key];
                let Some(span) = cell.span else {
                    continue;
                };
                let id = [key.0, key.1];
                let (x, w) = extent(&self.dims, 0, id, span);
                let (y, h) = extent(&self.dims, 1, id, span);
                merges.cells.get_mut(&key).unwrap().span_rect = [x, y, w, h];
            }
        }
    }

    /// `dataToLayout`: the box of the cell at `[x, y]`, grown over the merged cells it meets.
    fn layout(&self, x: &Value, y: &Value) -> Option<Rect> {
        let mut range = parse_range(&self.dims, x, y, Clamp::None);
        self.body.expand(&mut range);
        self.corner.expand(&mut range);
        let mut out = [0.0; 4];
        for d in 0..2 {
            let lo = locate(&self.dims, d, &Value::Number(range[d][0]));
            let hi = locate(&self.dims, d, &Value::Number(range[d][1]));
            let (Some(lo), Some(hi)) = (lo, hi) else {
                return None;
            };
            let (a, _) = extent(&self.dims, d, lo.id, [1, 1]);
            let (b, bw) = extent(&self.dims, d, hi.id, [1, 1]);
            (out[d], out[2 + d]) = (a, b + bw - a);
        }
        out.iter()
            .all(|v| v.is_finite())
            .then(|| Rect::new(out[0] as f32, out[1] as f32, out[2] as f32, out[3] as f32))
    }

    /// The box of the cell a series item's `[x, y]` names.
    fn item_layout(&self, s: &Series<'_>, i: usize) -> Option<Rect> {
        let (x, y) = raw_xy(s, i);
        self.layout(&self.dims[0].key(x), &self.dims[1].key(y))
    }

    /// `MatrixView.render`: the cells of the headers, the body and the corner, the background,
    /// the outer border and the lines between the headers and the body.
    fn paint(&self, ctx: &mut Ctx<'_, '_>) {
        let mut marks: Vec<(f64, Mark)> = Vec::new();
        let rect = self.rect;
        for dim in &self.dims {
            if !dim.shown() {
                continue;
            }
            for c in &dim.cells {
                let text = c.option.get("value").text();
                cell(
                    &mut marks,
                    Some(&c.option),
                    dim.opt,
                    c.rect,
                    text,
                    (50.0, 125.0),
                    c.id,
                );
            }
        }
        let [xd, yd] = &self.dims;
        // The body, row by row.
        for y in &yd.cells[..yd.leaves] {
            for x in &xd.cells[..xd.leaves] {
                let at = [x.id[0], y.id[1]];
                let given = self.body.cells.get(&(at[0], at[1]));
                if given.and_then(|g| g.in_span_of).is_some_and(|k| k != (at[0], at[1])) {
                    continue;
                }
                let r = match given.filter(|g| g.span.is_some()) {
                    Some(g) => g.span_rect,
                    None => [x.xy, y.xy, x.wh, y.wh],
                };
                let option = given.and_then(|g| g.option).map(|k| &self.body.options[k]);
                let text = option.and_then(|o| o.get("value").text());
                cell(
                    &mut marks,
                    option,
                    self.opt.get("body"),
                    r,
                    text,
                    (25.0, 100.0),
                    at,
                );
            }
        }
        // The corner, between the headers' levels.
        if xd.shown() && yd.shown() {
            for xl in &xd.levels {
                for yl in &yd.levels {
                    let at = [yl.id[0], xl.id[1]];
                    let given = self.corner.cells.get(&(at[0], at[1]));
                    if given.and_then(|g| g.in_span_of).is_some_and(|k| k != (at[0], at[1])) {
                        continue;
                    }
                    let r = match given.filter(|g| g.span.is_some()) {
                        Some(g) => g.span_rect,
                        None => [yl.xy, xl.xy, yl.wh, xl.wh],
                    };
                    let option = given.and_then(|g| g.option).map(|k| &self.corner.options[k]);
                    let text = option.and_then(|o| o.get("value").text());
                    let corner = self.opt.get("corner");
                    cell(&mut marks, option, corner, r, text, (25.0, 100.0), at);
                }
            }
        }
        let bg = self.opt.get("backgroundStyle");
        let whole = Rect::new(
            rect[0] as f32,
            rect[1] as f32,
            rect[2] as f32,
            rect[3] as f32,
        );
        if let Some(fill) = Fill::of(bg.get("color")) {
            let fill = fill.faded(bg.get("opacity").number().unwrap_or(1.0) as f32);
            marks.push((
                0.0,
                Mark::Rect {
                    rect: whole,
                    fill: Some(fill),
                    stroke: None,
                },
            ));
        }
        let border_z2 = self.opt.get("borderZ2").number().unwrap_or(99.0);
        if let Some((rect, stroke)) = border(whole, bg) {
            marks.push((
                border_z2,
                Mark::Rect {
                    rect,
                    fill: None,
                    stroke: Some(stroke),
                },
            ));
        }
        if xd.leaves > 0 && yd.leaves > 0 {
            let (x0, y0) = (xd.cells[0].xy as f32, yd.cells[0].xy as f32);
            let (left, right) = (whole.x, whole.right());
            let (top, bottom) = (whole.y, whole.bottom());
            for (dim, horizontal) in [(xd, true), (yd, false)] {
                let v = dim.opt.get("dividerLineStyle");
                let Some(color) = color_of(v.get("color")).filter(|_| dim.shown()) else {
                    continue;
                };
                let style = LineStyle::of(v, color, 1.0);
                let w = style.width;
                let (from, to) = if horizontal {
                    let y = if w > 0.0 { crisp(y0, w, true) } else { y0 };
                    ((left, y), (right, y))
                } else {
                    let x = if w > 0.0 { crisp(x0, w, true) } else { x0 };
                    ((x, top), (x, bottom))
                };
                marks.push((border_z2 - 1.0, Mark::Line { from, to, style }));
            }
        }
        marks.sort_by(|a, b| a.0.total_cmp(&b.0));
        let clip = ctx.rect;
        for (_, mark) in marks {
            match mark {
                Mark::Rect { rect, fill, stroke } => {
                    if let Some(fill) = fill {
                        ctx.fill_rect(rect, &fill);
                    }
                    if let Some(stroke) = stroke {
                        ctx.stroke_rect(rect, &stroke);
                    }
                }
                Mark::Line { from, to, style } => ctx.line(from, to, &style, clip),
                Mark::Text { text, rect, label } => cell_text(ctx, &text, rect, &label),
            }
        }
    }
}

/// The raw `[x, y]` of series item `i`, before any parsing: header values that look like
/// numbers stay names.
fn raw_xy<'v>(s: &Series<'v>, i: usize) -> (&'v Value, &'v Value) {
    let item = s.opt.get("data").at(i);
    let v = if matches!(item, Value::Object(_)) {
        item.get("value")
    } else {
        item
    };
    (v.at(0), v.at(1))
}

/// The box `rect` of a cell, its edges on whole or half pixels for a border `width` wide, as
/// `createMatrixRect` puts them.
fn crisp_rect(rect: [f64; 4], width: f64) -> Rect {
    let [x, y, w, h] = rect.map(|v| v as f32);
    if width == 0.0 || width.is_nan() {
        return Rect::new(x, y, w, h);
    }
    let lw = width as f32;
    let (x0, y0) = (crisp(x, lw, true), crisp(y, lw, true));
    let (x1, y1) = (crisp(x + w, lw, true), crisp(y + h, lw, true));
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// The outer border `backgroundStyle` draws around `rect`.
fn border(rect: Rect, bg: &Value) -> Option<(Rect, LineStyle)> {
    let color = color_of(bg.get("borderColor"))?;
    let width = bg.get("borderWidth").number();
    let w = width.unwrap_or(1.0);
    if w <= 0.0 {
        return None;
    }
    let r = crisp_rect(
        [rect.x, rect.y, rect.w, rect.h].map(f64::from),
        width.unwrap_or(0.0),
    );
    let style = LineStyle {
        dash: dash(bg.get("borderType"), w as f32),
        ..LineStyle::solid(color, w as f32)
    };
    Some((r, style))
}

/// `createMatrixCell`: a cell's box in its `itemStyle`, and its text, from its own option over
/// `parent`'s (the header's, the body's or the corner's).
fn cell(
    marks: &mut Vec<(f64, Mark)>,
    own: Option<&Value>,
    parent: &Value,
    rect: [f64; 4],
    text: Option<String>,
    (normal, special): (f64, f64),
    at: [i64; 2],
) {
    let own = own.unwrap_or(&NONE);
    let pick = |group: &str, key: &str| {
        let v = own.path(&[group, key]);
        if v.is_null() {
            parent.path(&[group, key])
        } else {
            v
        }
    };
    let default_z2 = if own.get("itemStyle").truthy() {
        special
    } else {
        normal
    };
    let z2 = (own.get("z2").number())
        .or_else(|| parent.get("z2").number())
        .unwrap_or(default_z2);
    let opacity = pick("itemStyle", "opacity").number().unwrap_or(1.0) as f32;
    let width = pick("itemStyle", "borderWidth").number();
    let r = crisp_rect(rect, width.unwrap_or(0.0));
    let fill = Fill::of(pick("itemStyle", "color")).map(|f| f.faded(opacity));
    let w = width.unwrap_or(1.0) as f32;
    let stroke =
        color_of(pick("itemStyle", "borderColor"))
            .filter(|_| w > 0.0)
            .map(|c| LineStyle {
                dash: dash(pick("itemStyle", "borderType"), w),
                opacity,
                ..LineStyle::solid(c, w)
            });
    if fill.is_some() || stroke.is_some() {
        marks.push((
            z2,
            Mark::Rect {
                rect: r,
                fill,
                stroke,
            },
        ));
    }
    let Some(text) = text else {
        return;
    };
    let mut label = Map::new();
    for v in [parent.get("label"), own.get("label")] {
        for (k, v) in v.members() {
            label.insert(k.to_string(), v.clone());
        }
    }
    let label = Value::Object(label);
    if !label.get("show").truthy() {
        return;
    }
    // `formatTplSimple`: the template's `{name}`, `{value}` and `{coord}`.
    let text = match label.get("formatter").str() {
        Some(f) => f.replacen("{name}", &text, 1).replacen("{value}", &text, 1).replacen(
            "{coord}",
            &format!("{},{}", at[0], at[1]),
            1,
        ),
        None => text,
    };
    marks.push((
        z2 + 1.0,
        Mark::Text {
            text,
            rect: r,
            label,
        },
    ));
}

/// A cell's text, placed by its `position` (inside by default), wrapped to the cell's width
/// for `overflow: 'break'` and cut to the lines that fit for `lineOverflow: 'truncate'`.
fn cell_text(ctx: &mut Ctx<'_, '_>, text: &str, rect: Rect, label: &Value) {
    let st = TextStyle {
        color: color_of(label.get("color")).unwrap_or(ctx.base.color),
        ..ctx.base
    }
    .with(label);
    let pad = padding(label.get("padding"));
    let mut lines: Vec<String> = match label.get("overflow").str() {
        Some("break" | "breakAll") => {
            let all = label.get("overflow").str() == Some("breakAll");
            let width = rect.w - pad[1] - pad[3];
            text.split('\n').flat_map(|l| wrap(ctx, l, width, &st, all)).collect()
        }
        _ => text.split('\n').map(str::to_owned).collect(),
    };
    if label.get("lineOverflow").str() == Some("truncate") {
        let height = rect.h - pad[0] - pad[2];
        let fit = (height / st.line()).floor().max(0.0) as usize;
        lines.truncate(fit);
    }
    if lines.is_empty() {
        return;
    }
    let position = label.get("position").str().unwrap_or("inside");
    let distance = label.get("distance").number().unwrap_or(5.0) as f32;
    let (at, align, valign) = text_anchor(rect, position, distance);
    ctx.text(&lines.join("\n"), at, align, valign, &st);
}

/// `normalizeCssArray`: a padding as top, right, bottom, left.
fn padding(v: &Value) -> [f32; 4] {
    let n = |v: &Value| v.number().unwrap_or(0.0) as f32;
    match v.items() {
        [] => [n(v); 4],
        [a] => [n(a); 4],
        [a, b] => [n(a), n(b), n(a), n(b)],
        [a, b, c] => [n(a), n(b), n(c), n(b)],
        [a, b, c, d, ..] => [n(a), n(b), n(c), n(d)],
    }
}

/// zrender's `isWordBreakChar`: whether a line may break at `ch` rather than inside a word.
fn breaks_words(ch: char) -> bool {
    let code = ch as u32;
    let letter = (0x20..=0x24f).contains(&code)
        || (0x1e00..=0x206f).contains(&code)
        || (0x2c00..=0x2dff).contains(&code)
        || (0xa720..=0xa7ff).contains(&code);
    !letter || matches!(ch, ',' | '&' | '?' | '/' | ';' | ']' | ' ')
}

/// zrender's `wrapText`: `text` broken into lines no wider than `width`, between words unless
/// `all`, and inside a word too long for a line.
fn wrap(ctx: &mut Ctx<'_, '_>, text: &str, width: f32, st: &TextStyle, all: bool) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let (mut line, mut word) = (String::new(), String::new());
    let (mut line_w, mut word_w) = (0.0f32, 0.0f32);
    for ch in text.chars() {
        let ch_w = ctx.measure(&ch.to_string(), st);
        let in_word = !all && !breaks_words(ch);
        if line_w + ch_w > width {
            if line_w == 0.0 {
                if in_word {
                    // A word too long for one line is broken.
                    lines.push(std::mem::take(&mut word));
                    word.push(ch);
                    word_w = ch_w;
                } else {
                    lines.push(ch.to_string());
                }
            } else if !word.is_empty() || in_word {
                if in_word {
                    if line.is_empty() {
                        line = std::mem::take(&mut word);
                        word_w = 0.0;
                    }
                    lines.push(std::mem::take(&mut line));
                    word.push(ch);
                    word_w += ch_w;
                    line_w = word_w;
                } else {
                    line.push_str(&std::mem::take(&mut word));
                    word_w = 0.0;
                    lines.push(std::mem::replace(&mut line, ch.to_string()));
                    line_w = ch_w;
                }
            } else {
                lines.push(std::mem::replace(&mut line, ch.to_string()));
                line_w = ch_w;
            }
            continue;
        }
        line_w += ch_w;
        if in_word {
            word.push(ch);
            word_w += ch_w;
        } else {
            line.push_str(&std::mem::take(&mut word));
            word_w = 0.0;
            line.push(ch);
        }
    }
    if lines.is_empty() && line.is_empty() {
        line = text.to_owned();
        word.clear();
    }
    line.push_str(&word);
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// The matrices of a chart.
pub(crate) struct Matrices<'o> {
    list: Vec<Matrix<'o>>,
    opts: &'o [Value],
}

impl<'o> Matrices<'o> {
    /// Lays out the chart's matrices in `chart`; headers without data take the values of the
    /// series on them.
    pub fn build(o: &'o Value, chart: Rect, series: &[Series<'o>]) -> Matrices<'o> {
        let opts = o.get("matrix").list();
        let list = (opts.iter().enumerate())
            .map(|(k, opt)| {
                let mut collected = [Vec::new(), Vec::new()];
                for s in series.iter().filter(|s| index_of(opts, s.opt) == Some(k)) {
                    for i in 0..s.opt.get("data").items().len() {
                        let (x, y) = raw_xy(s, i);
                        for (d, v) in [x, y].into_iter().enumerate() {
                            if let Some(t) = v.text().filter(|t| !collected[d].contains(t)) {
                                collected[d].push(t);
                            }
                        }
                    }
                }
                Matrix::new(opt, chart, collected)
            })
            .collect();
        Matrices { list, opts }
    }

    /// Draws every matrix, under the series.
    pub fn paint(&self, ctx: &mut Ctx<'_, '_>) {
        for m in &self.list {
            m.paint(ctx);
        }
    }

    /// The matrix a series or component on one is laid out in.
    fn of(&self, opt: &Value) -> Option<&Matrix<'o>> {
        self.list.get(index_of(self.opts, opt)?)
    }

    /// The box a pie, a grid or another component on a matrix is laid out in: the cell its
    /// `coord` names; for a pie without one, its `center` names the cell and it is centered
    /// there.
    pub fn place(&self, opt: &Value) -> Option<(Rect, Option<(f32, f32)>)> {
        let m = self.of(opt)?;
        let (coord, centered) = match opt.get("coord") {
            Value::Null => (opt.get("center"), true),
            coord => (coord, false),
        };
        let r = m.layout(coord.at(0), coord.at(1))?;
        Some((r, centered.then(|| (r.x + r.w / 2.0, r.y + r.h / 2.0))))
    }

    /// Draws a heatmap or scatter series on its matrix.
    pub fn paint_series(&self, ctx: &mut Ctx<'_, '_>, o: &Value, s: &Series<'_>) {
        let Some(m) = self.of(s.opt) else {
            return;
        };
        match s.kind.as_str() {
            "heatmap" => heatmap_cells(ctx, o, s, |i| m.item_layout(s, i)),
            "scatter" | "effectScatter" => {
                let at: Vec<Option<(f32, f32)>> = (0..s.data.len())
                    .map(|i| m.item_layout(s, i).map(|r| (r.x + r.w / 2.0, r.y + r.h / 2.0)))
                    .collect();
                let clip = ctx.rect;
                super::cartesian::scatter_at(ctx, o, s, &at, clip);
            }
            _ => {}
        }
    }
}

/// The index of the matrix `opt` names with `matrixIndex` or `matrixId`, when it is on one.
fn index_of(opts: &[Value], opt: &Value) -> Option<usize> {
    if opt.get("coordinateSystem").str() != Some("matrix") {
        return None;
    }
    if let Some(id) = opt.get("matrixId").text() {
        return opts.iter().position(|m| m.get("id").text().as_deref() == Some(&id));
    }
    let i = opt.get("matrixIndex").number().unwrap_or(0.0);
    (i >= 0.0 && (i as usize) < opts.len()).then_some(i as usize)
}

/// A heatmap on a matrix or a calendar: each item fills the rectangle `layout` gives it, a
/// cell, merged cells included, or a day.
pub(crate) fn heatmap_cells(
    ctx: &mut Ctx<'_, '_>,
    o: &Value,
    s: &Series<'_>,
    layout: impl Fn(usize) -> Option<Rect>,
) {
    let visual = VisualMap::of(o, s.index);
    let style = s.opt.get("itemStyle");
    for (i, d) in s.data.iter().enumerate() {
        let Some(r) = layout(i) else {
            continue;
        };
        let own = d.item.map_or(&NONE, |it| it.get("itemStyle"));
        let pick = |k: &str| {
            let v = own.get(k);
            if v.is_null() { style.get(k) } else { v }
        };
        let base = Fill::of(own.get("color")).unwrap_or_else(|| s.color.clone());
        let fill = match visual.as_ref().and_then(|v| v.recolor(&d.cells, Some(base.color()))) {
            Some(c) => Fill::Solid(c),
            None => base,
        };
        let opacity = pick("opacity").number().unwrap_or(1.0) as f32;
        let fill = fill.faded(opacity);
        ctx.fill_round_rect(r, super::draw::radii(pick("borderRadius")), &fill);
        let bw = pick("borderWidth").number().unwrap_or(0.0) as f32;
        if bw > 0.0
            && let Some(bc) = color_of(pick("borderColor"))
        {
            ctx.stroke_rect(r, &LineStyle::solid(bc, bw));
        }
        if s.opt.path(&["label", "show"]).truthy() {
            let label = s.opt.get("label");
            let v = d.cells.get(2).and_then(super::Cell::num);
            let text = series_label(label, s, i, v);
            let st = TextStyle {
                color: label_color(label, &fill, true),
                ..ctx.base
            }
            .with(label);
            let position = label.get("position").str().unwrap_or("inside");
            let distance = label.get("distance").number().unwrap_or(5.0) as f32;
            let (at, align, valign) = text_anchor(r, position, distance);
            ctx.text(&text, at, align, valign, &st);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(json: &str) -> Value {
        Value::parse(json).unwrap()
    }

    /// `ECharts`' simple matrix example: x a tree three levels deep, y two rows.
    const SIMPLE: &str = r#"{"x":{"show":true,"data":[{"value":"A","children":["A1","A2",
        {"value":"A3","children":["A31","A32"]}]}]},"y":{"show":true,"data":["U","V"]},
        "left":0,"top":0,"width":600,"height":250}"#;

    fn simple(o: &Value) -> Matrix<'_> {
        Matrix::new(
            o,
            Rect::new(0.0, 0.0, 800.0, 600.0),
            [Vec::new(), Vec::new()],
        )
    }

    #[test]
    fn leaves_come_first_then_their_parents_level_by_level() {
        let o = option(SIMPLE);
        let m = simple(&o);
        let x = &m.dims[0];
        let values: Vec<String> =
            x.cells.iter().filter_map(|c| c.option.get("value").text()).collect();
        // One cell from each leaf's pile per pass: A is filed under leaf 0, A3 under leaf 2.
        assert_eq!(values, ["A1", "A2", "A31", "A32", "A", "A3"]);
        assert_eq!((x.leaves, x.levels.len()), (4, 3));
        // A1 and A2 reach down from level 1 to the body across two levels; A31 across one.
        assert_eq!(x.cells[0].span, [1, 2]);
        assert_eq!(x.cells[2].span, [1, 1]);
        assert_eq!(x.cells[4].span, [4, 1]);
        assert_eq!(x.cells[4].id, [0, -3]);
        assert_eq!(x.cells[5].id, [2, -2]);
    }

    #[test]
    fn units_share_the_box_and_cells_cover_theirs() {
        let o = option(SIMPLE);
        let m = simple(&o);
        // Five columns (one y level and four leaves) of 120, five rows (three x levels and two
        // leaves) of 50.
        let x = &m.dims[0];
        assert_eq!((x.cells[0].xy, x.cells[0].wh), (120.0, 120.0));
        assert_eq!(x.cells[4].rect, [120.0, 0.0, 480.0, 50.0]);
        // A1 spans the two levels under A.
        assert_eq!(x.cells[0].rect, [120.0, 50.0, 120.0, 100.0]);
        let v = m.layout(&Value::String("A3".into()), &Value::String("V".into()));
        assert_eq!(v, Some(Rect::new(360.0, 200.0, 240.0, 50.0)));
        // A negative number is a level of the other header: the corner.
        let corner = m.layout(&Value::Number(-1.0), &Value::Number(-3.0));
        assert_eq!(corner, Some(Rect::new(0.0, 0.0, 120.0, 50.0)));
    }

    #[test]
    fn merged_cells_take_in_the_cells_they_meet() {
        let o = option(
            r#"{"x":{"show":true,"data":["a","b","c"]},"y":{"show":true,"data":["p","q","r"]},
            "body":{"data":[{"coord":[["a","b"],"p"],"mergeCells":true},
            {"coord":["b",["p","q"]],"mergeCells":true}]},
            "left":0,"top":0,"width":400,"height":400}"#,
        );
        let m = simple(&o);
        // The second merge meets the first, so it covers a–b by p–q, from a's corner.
        let r = m.layout(&Value::String("a".into()), &Value::String("q".into()));
        assert_eq!(r, Some(Rect::new(100.0, 100.0, 200.0, 200.0)));
        let c = m.layout(&Value::String("c".into()), &Value::String("r".into()));
        assert_eq!(c, Some(Rect::new(300.0, 300.0, 100.0, 100.0)));
    }

    #[test]
    fn headers_without_data_take_the_series_values() {
        let o = option(
            r#"{"x":{"show":true},"y":{"show":true},"left":0,"top":0,"width":300,"height":300}"#,
        );
        let m = Matrix::new(
            &o,
            Rect::new(0.0, 0.0, 800.0, 600.0),
            [vec!["2".into(), "1".into()], vec!["k".into()]],
        );
        // Numbers in the data are values here, not indices.
        assert_eq!(
            m.dims[0].key(&Value::Number(1.0)),
            Value::String("1".into())
        );
        let r = m.layout(&Value::String("1".into()), &Value::String("k".into()));
        assert_eq!(r, Some(Rect::new(200.0, 150.0, 100.0, 150.0)));
    }
}
