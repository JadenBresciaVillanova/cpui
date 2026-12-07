//! Renders an `ECharts` option the way `ECharts` lays it out.
//!
//! The input is the option `chart.getOption()` returns: the defaults are filled in, so the
//! renderer reads the same values `ECharts` used. Functions in the option (formatters, callbacks)
//! cannot run here; the defaults are used in their place.
//!
//! Supported: title, legend, grid with category, value, log and time axes, and the line, bar,
//! scatter, effect scatter, pie, heatmap (cartesian), candlestick, boxplot, funnel, gauge and
//! radar series. Other series and components are skipped.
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

mod cartesian;
mod component;
mod draw;
mod interact;
mod layout;
mod number;
mod other;
mod pie;
mod sans;
mod scale;
mod style;
mod sunburst;
mod symbol;
mod time;
mod treemap;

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
        let grids = cartesian::Grids::build(&mut ctx, o, &series);
        // In z order: axes and split lines (0), series (2–3), legend (4), title (6).
        grids.paint_axes(&mut ctx, o, false);
        let mut pies = Vec::new();
        for s in &series {
            if view.hidden(o, &s.name) {
                continue;
            }
            match s.kind.as_str() {
                "line" | "bar" | "scatter" | "effectScatter" | "heatmap" | "candlestick" | "k"
                | "boxplot" | "pictorialBar" => grids.paint_series(&mut ctx, o, s, &series),
                "pie" => pies.push(s),
                "funnel" => other::funnel(&mut ctx, o, s),
                "gauge" => other::gauge(&mut ctx, o, s),
                "radar" => other::radar(&mut ctx, o, s),
                "treemap" => treemap::paint(&mut ctx, s),
                "sunburst" => sunburst::paint(&mut ctx, o, s),
                _ => {}
            }
        }
        for s in pies {
            pie::paint(&mut ctx, o, s);
        }
        grids.paint_axes(&mut ctx, o, true);
        grids.paint_sliders(&mut ctx, o);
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
        let mut on_dataset = 0;
        list.iter()
            .enumerate()
            .map(|(index, s)| {
                let kind = s.get("type").str().unwrap_or("").to_string();
                let (data, dims) = read_data(o, s, &kind);
                let ordinal = on_dataset;
                if s.get("data").is_null() {
                    on_dataset += 1;
                }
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
    let index = s.get("datasetIndex").num().unwrap_or(0.0) as usize;
    let dataset = o.get("dataset").list().get(index).unwrap_or(&Value::Null);
    let source = dataset.get("source");
    let rows = source.items();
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
