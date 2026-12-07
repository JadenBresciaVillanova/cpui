//! Renders an `ECharts` option the way `ECharts` lays it out.
//!
//! The input is the option `chart.getOption()` returns: the defaults are filled in, so the
//! renderer reads the same values `ECharts` used. Functions in the option (formatters, callbacks)
//! cannot run here; the defaults are used in their place.
//!
//! Supported: title, legend, grid with category, value, log and time axes, and the line, bar,
//! scatter, effect scatter, pie, heatmap (cartesian), candlestick, boxplot, funnel, gauge,
//! radar, treemap, sunburst and sankey series; matrices and calendars, with heatmaps, scatters
//! and pies on them. Other series and components are skipped.
//!
//! # Examples
//!
//! ```
//! use cpui_charts::echarts::Chart;
//! use cpui_render::{Color, FontKind, Rect};
//!
//! let option = r#"{"xAxis":[{"type":"category","data":["a","b"]}],"yAxis":[{"type":"value"}],
//!     "series":[{"type":"bar","data":[3,5]}]}"#;
//! let chart = Chart::parse(option).unwrap();
//! cpui_render::doctest::frame(|frame| {
//!     chart.paint(frame, Rect::new(0.0, 0.0, 300.0, 200.0), FontKind::Ui);
//! });
//! ```

mod calendar;
mod cartesian;
mod component;
mod draw;
mod interact;
mod layout;
mod matrix;
mod number;
mod other;
mod pie;
mod sankey;
mod sans;
mod scale;
mod style;
mod sunburst;
mod symbol;
mod time;
mod treemap;
mod visualmap;

use std::collections::HashMap;

use cpui_render::{Color, FontKind, Frame, Rect};

use crate::json::Value;
pub use interact::{Interaction, Layout, View};
pub use style::{Fill, TextStyle, parse_color};

use draw::Ctx;

/// The `ECharts` 6 default palette.
const PALETTE: [u32; 9] = [
    0x5070dd, 0xb6d634, 0x505372, 0xff994d, 0x0ca8df, 0xffd10a, 0xfb628b, 0x785db0, 0x3fbe95,
];

/// An `ECharts` option ready to paint.
#[derive(Debug, Clone)]
pub struct Chart {
    option: Value,
}

impl Chart {
    /// Wraps an option, as `getOption()` returns it.
    pub fn new(option: Value) -> Chart {
        Chart { option }
    }

    /// Parses an option from JSON.
    ///
    /// # Errors
    ///
    /// When `json` is not valid JSON.
    pub fn parse(json: &str) -> Result<Chart, String> {
        Value::parse(json).map(Chart::new)
    }

    /// The option.
    pub fn option(&self) -> &Value {
        &self.option
    }

    /// Paints the chart into `rect` of `frame`, with text in `font`: `ECharts`' default is
    /// "Microsoft `YaHei`" at 12 px.
    pub fn paint(&self, frame: &mut Frame<'_>, rect: Rect, font: FontKind) {
        self.render(frame, rect, font, &View::default());
    }

    /// Paints the chart in the state `view` describes, with its tooltip under the pointer, and
    /// returns what the pointer can reach, for [`Interaction`].
    pub fn render(&self, frame: &mut Frame<'_>, rect: Rect, font: FontKind, view: &View) -> Layout {
        let o = &self.option;
        let base = TextStyle {
            size: 12.0,
            color: Color::hex(0x333333),
            weight: 400,
            line_height: None,
        }
        .with(o.get("textStyle"));
        let mut ctx = Ctx::new(frame, rect, font, base);
        ctx.view = view.clone();
        if let Some(bg) = Fill::of(o.get("backgroundColor")) {
            ctx.fill_rect(rect, &bg);
        }
        let series = Series::collect(o);
        // Matrices (z -50) go under everything else.
        let matrices = matrix::Matrices::build(o, rect, &series);
        matrices.paint(&mut ctx);
        // Calendars (z 2) draw their days under the series and their lines and names over.
        let calendars = calendar::Calendars::build(o, rect);
        calendars.paint_days(&mut ctx);
        for kind in ["grid", "title", "legend"] {
            for (i, opt) in o.get(kind).list().iter().enumerate() {
                if let Some((cell, _)) = matrices.place(opt).or_else(|| calendars.place(opt)) {
                    ctx.boxes.insert((kind, i), cell);
                }
            }
        }
        let grids = cartesian::Grids::build(&mut ctx, o, &series);
        // In z order: axes and split lines (0), series (2–3), legend (4), title (6).
        grids.paint_axes(&mut ctx, o, false);
        let mut pies = Vec::new();
        for s in &series {
            if view.hidden(o, &s.name) {
                continue;
            }
            if s.opt.get("coordinateSystem").str() == Some("matrix") && s.kind != "pie" {
                matrices.paint_series(&mut ctx, o, s);
                continue;
            }
            if calendars.claims(s.opt) && s.kind != "pie" {
                calendars.paint_series(&mut ctx, o, s);
                continue;
            }
            match s.kind.as_str() {
                "line" | "bar" | "scatter" | "effectScatter" | "heatmap" | "candlestick" | "k"
                | "boxplot" | "pictorialBar" => grids.paint_series(&mut ctx, o, s, &series),
                "pie" => pies.push(s),
                "funnel" => other::funnel(&mut ctx, o, s),
                "sankey" => sankey::paint(&mut ctx, o, s),
                "gauge" => other::gauge(&mut ctx, o, s),
                "radar" => other::radar(&mut ctx, o, s),
                "treemap" => treemap::paint(&mut ctx, s),
                "sunburst" => sunburst::paint(&mut ctx, o, s),
                _ => {}
            }
        }
        for s in pies {
            let place = matrices.place(s.opt).or_else(|| calendars.place(s.opt));
            // A pie on a day out of its calendar's range has no center.
            if place.is_none() && calendars.claims(s.opt) {
                continue;
            }
            pie::paint(&mut ctx, o, s, place);
        }
        calendars.paint_over(&mut ctx);
        grids.paint_axes(&mut ctx, o, true);
        grids.paint_sliders(&mut ctx, o);
        visualmap::paint(&mut ctx, o);
        component::legend(&mut ctx, o, &series);
        component::title(&mut ctx, o);
        component::toolbox(&mut ctx, o);
        interact::overlay(&mut ctx, o, &series, &grids);
        std::mem::take(&mut ctx.out)
    }
}

/// One cell of a data item.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Cell {
    Num(f64),
    Str(String),
    None,
}

impl Cell {
    fn of(v: &Value) -> Cell {
        match v {
            Value::Number(n) => Cell::Num(*n),
            Value::String(s) => match s.trim().parse::<f64>() {
                Ok(n) if !s.trim().is_empty() => Cell::Num(n),
                _ if s == "-" => Cell::None,
                _ => Cell::Str(s.clone()),
            },
            Value::Object(_) if !v.get("$date").is_null() => {
                v.get("$date").num().map_or(Cell::None, Cell::Num)
            }
            _ => Cell::None,
        }
    }

    pub(crate) fn num(&self) -> Option<f64> {
        match self {
            Cell::Num(n) if n.is_finite() => Some(*n),
            _ => None,
        }
    }
}

/// A data item: its cells, name and own option (for item styles and labels).
#[derive(Debug, Clone)]
pub(crate) struct Datum<'o> {
    pub cells: Vec<Cell>,
    pub name: Option<String>,
    pub item: Option<&'o Value>,
    /// Whether the item was a lone value, not an array.
    pub scalar: bool,
}

/// A series with its data read and its palette color.
#[derive(Debug)]
pub(crate) struct Series<'o> {
    pub index: usize,
    pub opt: &'o Value,
    pub kind: String,
    pub name: String,
    pub color: Fill,
    pub data: Vec<Datum<'o>>,
    /// Dimension names from a dataset header, for `encode`.
    pub dims: Vec<String>,
    /// The position among series reading a dataset: series `i` reads column `i + 1`.
    pub ordinal: usize,
}

impl<'o> Series<'o> {
    fn collect(o: &'o Value) -> Vec<Series<'o>> {
        let palette = palette(o);
        let mut names: Vec<String> = Vec::new();
        let list = o.get("series").list();
        // `makeSeriesEncodeForAxisCoordSys`: series without an `encode` take a dataset's
        // columns in turn, counted apart for each dataset and layout.
        let mut on_dataset: HashMap<(usize, bool), usize> = HashMap::new();
        list.iter()
            .enumerate()
            .map(|(index, s)| {
                let kind = s.get("type").str().unwrap_or("").to_string();
                let (mut data, dims) = read_data(o, s, &kind);
                let from_dataset = s.get("data").is_null();
                let name_based = matches!(kind.as_str(), "pie" | "funnel");
                if from_dataset && name_based {
                    name_based_encode(s, &mut data, &dims);
                }
                let ordinal = if from_dataset && !name_based && s.get("encode").is_null() {
                    let dataset = dataset_index(o, s.get("datasetId"), s.get("datasetIndex"));
                    let by_row = s.get("seriesLayoutBy").str() == Some("row");
                    let next = on_dataset.entry((dataset.unwrap_or(0), by_row)).or_default();
                    *next += 1;
                    *next - 1
                } else {
                    0
                };
                let mut name = s.get("name").text().unwrap_or_default();
                if name.is_empty() && !dims.is_empty() && s.get("encode").is_null() {
                    name = dims.get(ordinal + 1).cloned().unwrap_or_default();
                }
                let own = s.get("color");
                let own = Fill::of(s.path(&["itemStyle", "color"]))
                    .or_else(|| Fill::of(own))
                    .or_else(|| own.at(0).str().and_then(parse_color).map(Fill::Solid));
                // Series without their own color take the palette's: one per name, and each
                // unnamed one the next.
                let color = own.unwrap_or_else(|| {
                    let key = if name.is_empty() {
                        format!("\0series{index}")
                    } else {
                        name.clone()
                    };
                    let slot = names.iter().position(|n| *n == key).unwrap_or_else(|| {
                        names.push(key);
                        names.len() - 1
                    });
                    palette[slot % palette.len()].clone()
                });
                Series {
                    index,
                    opt: s,
                    kind,
                    name,
                    color,
                    data,
                    dims,
                    ordinal,
                }
            })
            .collect()
    }

    /// The dimension `encode[key]` names, as an index.
    pub(crate) fn encode(&self, key: &str) -> Option<usize> {
        self.encode_all(key).first().copied()
    }

    /// Every column `encode` maps to `key`, in order.
    pub(crate) fn encode_all(&self, key: &str) -> Vec<usize> {
        let e = self.opt.path(&["encode", key]);
        let items = if let Value::Array(items) = e {
            items.as_slice()
        } else {
            std::slice::from_ref(e)
        };
        items
            .iter()
            .filter_map(|v| match v {
                Value::Number(n) => Some(*n as usize),
                Value::String(s) => self.dims.iter().position(|d| d == s),
                _ => None,
            })
            .collect()
    }
}

/// The option's palette.
pub(crate) fn palette(o: &Value) -> Vec<Fill> {
    let own: Vec<Fill> = o.get("color").items().iter().filter_map(Fill::of).collect();
    if own.is_empty() {
        PALETTE.iter().map(|&c| Fill::Solid(Color::hex(c))).collect()
    } else {
        own
    }
}

/// Reads a series' data, from `series.data` or its dataset.
fn read_data<'o>(o: &'o Value, s: &'o Value, kind: &str) -> (Vec<Datum<'o>>, Vec<String>) {
    let data = s.get("data");
    if !data.is_null() {
        let items = data.items();
        // A typed array in large mode is flat: x, y, x, y, …
        if s.get("large").truthy()
            && matches!(kind, "scatter" | "effectScatter")
            && items.len() > 1
            && items.iter().all(|v| matches!(v, Value::Number(_)))
        {
            let out = items
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| Datum {
                    cells: p.iter().map(Cell::of).collect(),
                    name: None,
                    item: None,
                    scalar: false,
                })
                .collect();
            return (out, Vec::new());
        }
        let out = items
            .iter()
            .map(|item| match item {
                Value::Array(cells) => Datum {
                    cells: cells.iter().map(Cell::of).collect(),
                    name: None,
                    item: None,
                    scalar: false,
                },
                Value::Object(_) => {
                    let v = item.get("value");
                    let (cells, scalar) = match v {
                        Value::Array(cells) => (cells.iter().map(Cell::of).collect(), false),
                        other => (vec![Cell::of(other)], true),
                    };
                    Datum {
                        cells,
                        name: item.get("name").text(),
                        item: Some(item),
                        scalar,
                    }
                }
                other => Datum {
                    cells: vec![Cell::of(other)],
                    name: None,
                    item: None,
                    scalar: true,
                },
            })
            .collect();
        return (out, Vec::new());
    }
    // A dataset: a header row of dimension names, then rows (or objects).
    let index = dataset_index(o, s.get("datasetId"), s.get("datasetIndex")).unwrap_or(0);
    let (mut table, mut dims) = dataset_table(o, index, 0);
    let by_row = s.get("seriesLayoutBy").str() == Some("row");
    if by_row {
        // Transpose: series read rows; dimension names come from the first column.
        let width = table.iter().map(Vec::len).max().unwrap_or(0);
        let mut t = vec![Vec::new(); width];
        let mut names = dims.clone();
        for row in &table {
            for (i, cell) in row.iter().enumerate() {
                t[i].push(cell.clone());
            }
        }
        // The header row becomes the first column.
        if !names.is_empty() {
            for (i, col) in t.iter_mut().enumerate() {
                col.insert(0, names.get(i).map_or(Cell::None, |n| Cell::Str(n.clone())));
            }
        }
        names = t
            .first()
            .map(|c| {
                c.iter()
                    .map(|c| match c {
                        Cell::Str(s) => s.clone(),
                        Cell::Num(n) => crate::json::js_number(*n),
                        Cell::None => String::new(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        table = t.into_iter().skip(1).collect();
        dims = names;
    }
    let _ = kind;
    let out = table
        .into_iter()
        .map(|cells| Datum {
            cells,
            name: None,
            item: None,
            scalar: false,
        })
        .collect();
    (out, dims)
}

/// `makeSeriesEncodeForNameBased`: a pie or funnel reading a dataset takes its value from
/// `encode.value`, or else the first column of numbers, and its name from `encode.itemName`, or
/// else the first column of text; each item keeps its value as its only cell.
fn name_based_encode(s: &Value, data: &mut [Datum<'_>], dims: &[String]) {
    let pick = |key: &str| dimension(s.path(&["encode", key]).list().first()?, dims);
    let (value, name) = match (pick("value"), pick("itemName")) {
        (Some(v), Some(n)) => (Some(v), Some(n)),
        (v, n) => {
            let guessed = guess_name_and_value(data, dims);
            (v.or(guessed.map(|g| g.0)), n.or(guessed.map(|g| g.1)))
        }
    };
    let Some(value) = value else {
        return;
    };
    for d in data.iter_mut() {
        if d.name.is_none() {
            d.name = name.and_then(|n| match d.cells.get(n) {
                Some(Cell::Str(s)) => Some(s.clone()),
                Some(Cell::Num(v)) => Some(crate::json::js_number(*v)),
                _ => None,
            });
        }
        d.cells = vec![d.cells.get(value).cloned().unwrap_or(Cell::None)];
    }
}

/// The value and name columns `makeSeriesEncodeForNameBased` guesses from the first five
/// rows of each of the first five columns: the first column of numbers for the value, and the
/// first column of text, or another, for the name.
fn guess_name_and_value(data: &[Datum<'_>], dims: &[String]) -> Option<(usize, usize)> {
    #[derive(PartialEq, Clone, Copy)]
    enum Guess {
        Number,
        Text,
    }
    let width = data.iter().map(|d| d.cells.len()).max().unwrap_or(0).max(dims.len());
    let named = dims.iter().position(|d| d == "name");
    let guess = |i: usize| {
        data.iter()
            .take(5)
            .find_map(|d| match d.cells.get(i) {
                Some(Cell::Num(_)) => Some(Guess::Number),
                Some(Cell::Str(_)) => Some(Guess::Text),
                _ => None,
            })
            .unwrap_or(Guess::Number)
    };
    let (mut value, mut name): (Option<usize>, Option<usize>) = (None, None);
    let mut guesses = Vec::new();
    for i in 0..width.min(5) {
        let g = guess(i);
        guesses.push(g);
        let number = g == Guess::Number;
        if number && value.is_none() && Some(i) != named {
            value = Some(i);
        }
        if name.is_none_or(|n| Some(n) == value || (!number && guesses[n] == Guess::Number)) {
            name = Some(i);
        }
        if let (Some(v), Some(n)) = (value, name)
            && guesses[n] != Guess::Number
        {
            return Some((v, named.unwrap_or(n)));
        }
    }
    Some((value?, named.or(name)?))
}

/// The index of the dataset `id` names, or else `index`.
fn dataset_index(o: &Value, id: &Value, index: &Value) -> Option<usize> {
    if let Some(id) = id.text() {
        let datasets = o.get("dataset").list();
        if let Some(i) = datasets.iter().position(|d| d.get("id").text().as_deref() == Some(&id)) {
            return Some(i);
        }
    }
    index.num().map(|i| i as usize)
}

/// A dataset's rows and dimension names: its `source`, or its upstream's rows through its
/// `transform`s.
fn dataset_table(o: &Value, index: usize, depth: usize) -> (Vec<Vec<Cell>>, Vec<String>) {
    let Some(dataset) = o.get("dataset").list().get(index) else {
        return (Vec::new(), Vec::new());
    };
    let transform = dataset.get("transform");
    if !transform.is_null() && depth < 8 {
        let from = dataset_index(
            o,
            dataset.get("fromDatasetId"),
            dataset.get("fromDatasetIndex"),
        )
        .unwrap_or(0);
        if from != index {
            let (mut table, dims) = dataset_table(o, from, depth + 1);
            for step in transform.list() {
                let config = step.get("config");
                match step.get("type").str() {
                    Some("filter") => table.retain(|row| holds(config, row, &dims)),
                    Some("sort") => sort_rows(config, &mut table, &dims),
                    Some("ecStat:regression") => table = regression(config, &table, &dims),
                    _ => {}
                }
            }
            return (table, dims);
        }
    }
    let rows = dataset.get("source").items();
    let mut dims: Vec<String> = dataset
        .get("dimensions")
        .items()
        .iter()
        .filter_map(|d| d.text().or_else(|| d.get("name").text()))
        .collect();
    let mut table: Vec<Vec<Cell>> = Vec::new();
    if let Some(first) = rows.first() {
        if let Value::Object(map) = first {
            if dims.is_empty() {
                dims = map.keys().cloned().collect();
            }
            for r in rows {
                table.push(dims.iter().map(|d| Cell::of(r.get(d))).collect());
            }
        } else {
            let header = dims.is_empty()
                && first
                    .items()
                    .iter()
                    .any(|c| matches!(c, Value::String(s) if s.parse::<f64>().is_err()))
                && first.items().iter().skip(1).all(|c| c.str().is_some());
            let start = if header {
                dims = first.items().iter().map(|c| c.text().unwrap_or_default()).collect();
                1
            } else {
                0
            };
            for r in &rows[start..] {
                table.push(r.items().iter().map(Cell::of).collect());
            }
        }
    }
    (table, dims)
}

/// `ecStat:regression`: each row with numbers in the two dimensions, its y moved onto the fitted
/// linear, exponential, logarithmic or polynomial curve, sorted by x, with the formula in
/// column 2 of the last row (or the rows `formulaOn` names).
fn regression(config: &Value, table: &[Vec<Cell>], dims: &[String]) -> Vec<Vec<Cell>> {
    let picked = config.get("dimensions");
    let xi = dimension(picked.at(0), dims).unwrap_or(0);
    let yi = dimension(picked.at(1), dims).unwrap_or(1);
    let rows: Vec<&Vec<Cell>> = table
        .iter()
        .filter(|r| {
            r.get(xi).and_then(Cell::num).is_some() && r.get(yi).and_then(Cell::num).is_some()
        })
        .collect();
    let at = |r: &Vec<Cell>, i: usize| r.get(i).and_then(Cell::num).unwrap_or(f64::NAN);
    let points: Vec<(f64, f64)> = rows.iter().map(|r| (at(r, xi), at(r, yi))).collect();
    let n = points.len() as f64;
    let round = |v: f64, places: i32| {
        let k = 10f64.powi(places);
        crate::json::js_number((v * k).round() / k)
    };
    let (fit, expression): (Box<dyn Fn(f64) -> f64>, String) =
        match config.get("method").str().unwrap_or("linear") {
            "exponential" => {
                let (mut sy, mut sxy, mut sxxy, mut sylny, mut sxylny) = (0.0, 0.0, 0.0, 0.0, 0.0);
                for &(x, y) in &points {
                    sy += y;
                    sxy += x * y;
                    sxxy += x * x * y;
                    sylny += y * y.ln();
                    sxylny += x * y * y.ln();
                }
                let denominator = sy * sxxy - sxy * sxy;
                let coefficient = ((sxxy * sylny - sxy * sxylny) / denominator).exp();
                let index = (sy * sxylny - sxy * sylny) / denominator;
                let text = format!("y = {}e^({}x)", round(coefficient, 2), round(index, 2));
                (Box::new(move |x| coefficient * (index * x).exp()), text)
            }
            "logarithmic" => {
                let (mut slnx, mut sylnx, mut sy, mut slnx2) = (0.0, 0.0, 0.0, 0.0);
                for &(x, y) in &points {
                    slnx += x.ln();
                    sylnx += y * x.ln();
                    sy += y;
                    slnx2 += x.ln() * x.ln();
                }
                let gradient = (n * sylnx - sy * slnx) / (n * slnx2 - slnx * slnx);
                let intercept = (sy - gradient * slnx) / n;
                let text = format!("y = {} + {}ln(x)", round(intercept, 2), round(gradient, 2));
                (Box::new(move |x| gradient * x.ln() + intercept), text)
            }
            "polynomial" => {
                let order = config.get("order").num().unwrap_or(2.0).max(0.0) as usize;
                let k = order + 1;
                // The normal equations: sum(x^(i+j)) c_j = sum(y x^i).
                let mut a = vec![vec![0.0f64; k + 1]; k];
                for (i, row) in a.iter_mut().enumerate() {
                    for (j, cell) in row.iter_mut().take(k).enumerate() {
                        *cell = points.iter().map(|&(x, _)| x.powi((i + j) as i32)).sum();
                    }
                    row[k] = points.iter().map(|&(x, y)| y * x.powi(i as i32)).sum();
                }
                let c = solve(a);
                let mut text = String::from("y = ");
                for i in (0..c.len()).rev() {
                    if i > 1 {
                        let places = i as i32 + 1;
                        text += &format!("{}x^{i} + ", round(c[i], places));
                    } else if i == 1 {
                        text += &format!("{}x + ", round(c[i], 2));
                    } else {
                        text += &round(c[i], 2);
                    }
                }
                let fit =
                    move |x: f64| c.iter().enumerate().map(|(j, c)| c * x.powi(j as i32)).sum();
                (Box::new(fit), text)
            }
            _ => {
                let (mut sx, mut sy, mut sxy, mut sxx) = (0.0, 0.0, 0.0, 0.0);
                for &(x, y) in &points {
                    sx += x;
                    sy += y;
                    sxy += x * y;
                    sxx += x * x;
                }
                let gradient = (n * sxy - sx * sy) / (n * sxx - sx * sx);
                let intercept = sy / n - gradient * sx / n;
                let text = format!("y = {}x + {}", round(gradient, 2), round(intercept, 2));
                (Box::new(move |x| gradient * x + intercept), text)
            }
        };
    let mut out: Vec<Vec<Cell>> = rows
        .iter()
        .map(|r| {
            let mut r = (*r).clone();
            let x = at(&r, xi);
            r[yi] = Cell::Num(fit(x));
            r
        })
        .collect();
    out.sort_by(|a, b| at(a, xi).total_cmp(&at(b, xi)));
    let on = config.get("formulaOn").str().unwrap_or("end");
    if on != "none" {
        let last = out.len().saturating_sub(1);
        for (i, r) in out.iter_mut().enumerate() {
            if r.len() < 3 {
                r.resize(3, Cell::None);
            }
            let shown = on == "all" || (on == "start" && i == 0) || (on == "end" && i == last);
            r[2] = Cell::Str(if shown {
                expression.clone()
            } else {
                String::new()
            });
        }
    }
    out
}

/// Solves `k` linear equations given as rows of coefficients and the right-hand side, by
/// Gaussian elimination with partial pivoting.
fn solve(mut a: Vec<Vec<f64>>) -> Vec<f64> {
    let k = a.len();
    for col in 0..k {
        let pivot = (col..k)
            .max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))
            .unwrap_or(col);
        a.swap(col, pivot);
        for row in col + 1..k {
            let f = a[row][col] / a[col][col];
            for c in col..=k {
                a[row][c] -= f * a[col][c];
            }
        }
    }
    let mut x = vec![0.0; k];
    for row in (0..k).rev() {
        let rest: f64 = (row + 1..k).map(|c| a[row][c] * x[c]).sum();
        x[row] = (a[row][k] - rest) / a[row][row];
    }
    x
}

/// The column a transform's `dimension` names, by name or index.
fn dimension(v: &Value, dims: &[String]) -> Option<usize> {
    match v {
        Value::Number(n) => Some(*n as usize),
        Value::String(s) => dims.iter().position(|d| d == s),
        _ => None,
    }
}

/// A raw value as a filter or sort compares it: a number, a string, or neither.
#[derive(Debug, Clone, PartialEq)]
enum Raw {
    Num(f64),
    Str(String),
    None,
}

impl Raw {
    fn of_cell(cell: Option<&Cell>) -> Raw {
        match cell {
            Some(Cell::Num(n)) => Raw::Num(*n),
            Some(Cell::Str(s)) => Raw::Str(s.clone()),
            _ => Raw::None,
        }
    }

    fn of_value(v: &Value) -> Raw {
        match v {
            Value::Number(n) => Raw::Num(*n),
            Value::String(s) => Raw::Str(s.clone()),
            _ => Raw::None,
        }
    }

    /// `numericToNumber`: the number, or the number a string holds; `NaN` otherwise.
    fn float(&self) -> f64 {
        match self {
            Raw::Num(n) => *n,
            Raw::Str(s) if !s.trim().is_empty() => s.trim().parse().unwrap_or(f64::NAN),
            _ => f64::NAN,
        }
    }

    /// `getRawValueParser`: `time`, `trim` or `number`.
    fn parsed(self, parser: Option<&str>) -> Raw {
        match (parser, self) {
            (Some("time"), Raw::Str(s)) => time::parse(&s).map_or(Raw::None, Raw::Num),
            (Some("trim"), Raw::Str(s)) => Raw::Str(s.trim().to_string()),
            (Some("number"), raw) => Raw::Num(raw.float()),
            (_, raw) => raw,
        }
    }
}

/// Whether `row` meets a filter transform's condition: `and`, `or`, `not`, or a dimension's
/// relations, as `parseConditionalExpression` evaluates them.
fn holds(cond: &Value, row: &[Cell], dims: &[String]) -> bool {
    match cond {
        Value::Bool(b) => return *b,
        Value::Object(_) => {}
        _ => return false,
    }
    if cond.get("and").truthy() {
        return cond.get("and").items().iter().all(|c| holds(c, row, dims));
    }
    if cond.get("or").truthy() {
        return cond.get("or").items().iter().any(|c| holds(c, row, dims));
    }
    if cond.get("not").truthy() {
        return !holds(cond.get("not"), row, dims);
    }
    let parser = cond.get("parser").str();
    let column = dimension(cond.get("dimension"), dims);
    let value = Raw::of_cell(column.and_then(|i| row.get(i))).parsed(parser);
    cond.members().filter(|(key, _)| !matches!(*key, "parser" | "dimension")).all(
        |(key, operand)| {
            let operand = Raw::of_value(operand).parsed(parser);
            relation(key, &value, &operand)
        },
    )
}

/// One relation of a filter: `createFilterComparator`, or a regular expression reduced to a
/// literal match with optional `^` and `$` anchors.
fn relation(op: &str, value: &Raw, operand: &Raw) -> bool {
    let op = match op {
        "value" | "=" => "eq",
        "<" => "lt",
        "<=" => "lte",
        ">" => "gt",
        ">=" => "gte",
        "!=" | "<>" => "ne",
        op => op,
    };
    let equal = || match (value, operand) {
        (Raw::Num(a), Raw::Num(b)) => a == b,
        (Raw::Str(a), Raw::Str(b)) => a == b,
        (Raw::Num(_), Raw::Str(_)) | (Raw::Str(_), Raw::Num(_)) => value.float() == operand.float(),
        _ => false,
    };
    let (a, b) = (value.float(), operand.float());
    match op {
        "eq" => equal(),
        "ne" => !equal(),
        "lt" => a < b,
        "lte" => a <= b,
        "gt" => a > b,
        "gte" => a >= b,
        "reg" => {
            let text = match value {
                Raw::Num(n) => crate::json::js_number(*n),
                Raw::Str(s) => s.clone(),
                Raw::None => return false,
            };
            let Raw::Str(pattern) = operand else {
                return false;
            };
            let (start, pattern) = match pattern.strip_prefix('^') {
                Some(p) => (true, p),
                None => (false, pattern.as_str()),
            };
            let (end, pattern) = match pattern.strip_suffix('$') {
                Some(p) => (true, p),
                None => (false, pattern),
            };
            match (start, end) {
                (true, true) => text == pattern,
                (true, false) => text.starts_with(pattern),
                (false, true) => text.ends_with(pattern),
                (false, false) => text.contains(pattern),
            }
        }
        _ => true,
    }
}

/// A sort transform: `SortOrderComparator` on each of the config's dimensions in turn, keeping
/// the order of rows that compare equal.
fn sort_rows(config: &Value, table: &mut [Vec<Cell>], dims: &[String]) {
    let keys: Vec<(usize, bool, Option<&str>, f64)> = config
        .list()
        .iter()
        .filter_map(|key| {
            let column = dimension(key.get("dimension"), dims)?;
            let desc = key.get("order").str() == Some("desc");
            let incomparable = match key.get("incomparable").str() {
                Some("min") => f64::NEG_INFINITY,
                Some("max") => f64::INFINITY,
                _ if desc => f64::NEG_INFINITY,
                _ => f64::INFINITY,
            };
            Some((column, desc, key.get("parser").str(), incomparable))
        })
        .collect();
    table.sort_by(|a, b| {
        for &(column, desc, parser, incomparable) in &keys {
            let a = Raw::of_cell(a.get(column)).parsed(parser);
            let b = Raw::of_cell(b.get(column)).parsed(parser);
            let order = sort_order(&a, &b, incomparable);
            let order = if desc { order.reverse() } else { order };
            if order != std::cmp::Ordering::Equal {
                return order;
            }
        }
        std::cmp::Ordering::Equal
    });
}

/// How `SortOrderComparator` orders two values ascending: numbers by value, what is not a number
/// as `incomparable`, and two strings that are not numbers by their text.
fn sort_order(a: &Raw, b: &Raw, incomparable: f64) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (fa, fb) = (a.float(), b.float());
    match (fa.is_nan(), fb.is_nan()) {
        (true, true) => match (a, b) {
            (Raw::Str(x), Raw::Str(y)) => x.cmp(y),
            (Raw::Str(_), _) => 0.0f64.partial_cmp(&incomparable).unwrap_or(Ordering::Equal),
            (_, Raw::Str(_)) => incomparable.partial_cmp(&0.0).unwrap_or(Ordering::Equal),
            _ => Ordering::Equal,
        },
        (true, false) => incomparable.partial_cmp(&fb).unwrap_or(Ordering::Equal),
        (false, true) => fa.partial_cmp(&incomparable).unwrap_or(Ordering::Equal),
        (false, false) => fa.partial_cmp(&fb).unwrap_or(Ordering::Equal),
    }
}

/// The palette color of item `i` in series coloring by data (pie, funnel).
pub(crate) fn data_color(o: &Value, s: &Series<'_>, i: usize) -> Fill {
    let item = s.data.get(i).and_then(|d| d.item);
    if let Some(c) = item.and_then(|it| Fill::of(it.path(&["itemStyle", "color"]))) {
        return c;
    }
    if let Some(c) = Fill::of(s.opt.path(&["itemStyle", "color"])) {
        return c;
    }
    let own: Vec<Fill> = s.opt.get("color").items().iter().filter_map(Fill::of).collect();
    let palette = if own.is_empty() { palette(o) } else { own };
    palette[i % palette.len()].clone()
}
