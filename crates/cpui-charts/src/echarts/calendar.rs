//! The calendar coordinate system and component, as `ECharts`' `Calendar` and `CalendarView`
//! lay them out and draw them: days in columns of weeks, the lines between months, and the
//! year's, months' and days' names; heatmaps, scatters and pies on the days.
//!
//! Dates are counted in days. Strings are read as `parseDate` reads them and timestamps in
//! UTC, as the time axis reads them.

use cpui_render::{Color, Rect};

use super::Series;
use super::draw::{Align, Ctx, LineStyle, VAlign};
use super::layout;
use super::number::percent;
use super::style::{Fill, TextStyle, color_of};
use super::time;
use crate::json::{Map, Value, js_number};

/// A day, counted from 1970-01-01.
type Day = i64;

const DAY_MS: f64 = 86_400_000.0;

/// English month abbreviations, `ECharts`' default locale.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The first letters of the English day abbreviations, from Sunday: the locale has no
/// `dayOfWeekShort`.
const DAYS: [&str; 7] = ["S", "M", "T", "W", "T", "F", "S"];

/// `parseDate` down to the day: a date string, or a timestamp.
fn day_of(v: &Value) -> Option<Day> {
    let t = match v {
        Value::Array(items) => return day_of(items.first()?),
        Value::Number(n) => n.round(),
        Value::String(s) => time::parse(s)?,
        Value::Object(_) => v.get("$date").num()?,
        _ => return None,
    };
    t.is_finite().then(|| (t / DAY_MS).floor() as Day)
}

/// Year, month (1–12) and day of the month of `day`.
fn civil(day: Day) -> (i64, i64, i64) {
    time::civil(day as f64 * DAY_MS)
}

/// The day of a year, month (1–12) and day of the month.
fn from_civil(y: i64, m: i64, d: i64) -> Day {
    (time::from_civil(y, m, d) / DAY_MS).round() as Day
}

/// The first day of the month after `day`'s.
fn next_month(day: Day) -> Day {
    let (y, m, _) = civil(day);
    if m == 12 {
        from_civil(y + 1, 1, 1)
    } else {
        from_civil(y, m + 1, 1)
    }
}

/// `_initRangeOption`: the first and last day of `range`, a year, a month, a day, or two
/// dates in either order.
fn range_of(range: &Value) -> Option<(Day, Day)> {
    let range = match range {
        Value::Array(items) if items.len() == 1 => &items[0],
        r => r,
    };
    let (a, b) = match range {
        Value::Array(items) => (day_of(items.first()?)?, day_of(items.get(1)?)?),
        Value::Number(_) | Value::String(_) => {
            let text = match range {
                Value::Number(n) => js_number(*n),
                _ => range.str()?.to_string(),
            };
            let digits = |p: &str, n: std::ops::RangeInclusive<usize>| {
                n.contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit())
            };
            let parts: Vec<&str> = text.split(['-', '/', '|']).collect();
            let day = || day_of(&Value::String(text.clone()));
            match parts.as_slice() {
                [y] if digits(y, 4..=4) => {
                    let y = y.parse().ok()?;
                    (from_civil(y, 1, 1), from_civil(y, 12, 31))
                }
                [y, m] if digits(y, 4..=4) && digits(m, 1..=2) => {
                    let start = day()?;
                    (start, next_month(start) - 1)
                }
                [y, m, d] if digits(y, 4..=4) && digits(m, 1..=2) && digits(d, 1..=2) => {
                    let d = day()?;
                    (d, d)
                }
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(if a > b { (b, a) } else { (a, b) })
}

/// One calendar, laid out.
pub(crate) struct Calendar<'o> {
    opt: &'o Value,
    rect: Rect,
    /// A day's width and height.
    cell: (f32, f32),
    vertical: bool,
    first_day: i64,
    /// `itemStyle.borderWidth`, which a day's content keeps clear of.
    line_width: f32,
    start: Day,
    end: Day,
}

impl<'o> Calendar<'o> {
    /// `Calendar._update`: the range, and the box in `chart` its weeks fill, as wide and tall
    /// as `cellSize` makes them unless it is `auto`.
    fn new(opt: &'o Value, chart: Rect) -> Option<Calendar<'o>> {
        let (start, end) = range_of(opt.get("range"))?;
        let mut cal = Calendar {
            opt,
            rect: chart,
            cell: (0.0, 0.0),
            vertical: opt.get("orient").str() == Some("vertical"),
            first_day: opt.path(&["dayLabel", "firstDay"]).num().unwrap_or(0.0) as i64,
            line_width: opt.path(&["itemStyle", "borderWidth"]).num().unwrap_or(1.0) as f32,
            start,
            end,
        };
        let weeks = cal.span(start, end).0.max(1);
        // `cellSize`, one size for both or a pair; `auto` sizes come from the box.
        let given: [Option<f64>; 2] = match opt.get("cellSize") {
            Value::Array(items) => {
                let first = items.first().unwrap_or(&Value::Null);
                [first, items.get(1).unwrap_or(first)]
            }
            v => [v, v],
        }
        .map(|v| {
            if v.str() == Some("auto") {
                None
            } else {
                v.num()
            }
        });
        let numbers = if cal.vertical { [7, weeks] } else { [weeks, 7] };
        let mut params: Map = ["left", "top", "right", "bottom", "width", "height"]
            .into_iter()
            .map(|k| (k.to_string(), opt.get(k).clone()))
            .collect();
        for (i, key) in ["width", "height"].into_iter().enumerate() {
            if let Some(size) = given[i] {
                params.insert(key.into(), Value::Number(size * numbers[i] as f64));
            }
        }
        cal.rect = layout::rect(&Value::Object(params), chart, [0.0; 4]);
        cal.cell = (
            given[0].map_or(cal.rect.w / numbers[0] as f32, |s| s as f32),
            given[1].map_or(cal.rect.h / numbers[1] as f32, |s| s as f32),
        );
        Some(cal)
    }

    /// The day of the week of `day`, counted from `dayLabel.firstDay`.
    fn weekday(&self, day: Day) -> i64 {
        let sunday_first = (day + 4).rem_euclid(7);
        ((sunday_first + 7 - self.first_day) % 7).abs()
    }

    /// `_getRangeInfo`: how many weeks `a` to `b` touch, and the week of `b` counted from
    /// `a`'s, backwards when `b` comes first.
    fn span(&self, a: Day, b: Day) -> (i64, i64) {
        let (lo, hi, reversed) = if a > b { (b, a, true) } else { (a, b, false) };
        let weeks = (hi - lo + 1 + self.weekday(lo) + 6).div_euclid(7);
        (weeks, if reversed { 1 - weeks } else { weeks - 1 })
    }

    /// `dataToPoint`: the center of `day`'s cell; `None` out of the range when `clamp`.
    fn point(&self, day: Day, clamp: bool) -> Option<(f32, f32)> {
        if clamp && !(self.start..=self.end).contains(&day) {
            return None;
        }
        let week = self.weekday(day) as f32;
        let nth = self.span(self.start, day).1 as f32;
        let (col, row) = if self.vertical {
            (week, nth)
        } else {
            (nth, week)
        };
        let (sw, sh) = self.cell;
        Some((
            self.rect.x + col * sw + sw / 2.0,
            self.rect.y + row * sh + sh / 2.0,
        ))
    }

    /// `dataToCalendarLayout`: `day`'s cell.
    fn cell(&self, day: Day, clamp: bool) -> Option<Rect> {
        let (x, y) = self.point(day, clamp)?;
        let (sw, sh) = self.cell;
        Some(Rect::new(x - sw / 2.0, y - sh / 2.0, sw, sh))
    }

    /// `dataToLayout`'s `contentRect`: a cell less half the border on each side, or a line
    /// through its middle when the border is wider than it.
    fn content(&self, r: Rect) -> Rect {
        let d = (self.line_width / 2.0).max(0.0);
        let shrink = |at: f32, size: f32| {
            if size - 2.0 * d < 0.0 {
                (at + size / 2.0, 0.0)
            } else {
                (at + d, size - 2.0 * d)
            }
        };
        let (x, w) = shrink(r.x, r.w);
        let (y, h) = shrink(r.y, r.h);
        Rect::new(x, y, w, h)
    }

    /// Draws the days, under the series.
    fn paint_days(&self, ctx: &mut Ctx<'_, '_>) {
        let style = self.opt.get("itemStyle");
        let opacity = style.get("opacity").num().unwrap_or(1.0) as f32;
        let fill = Fill::of(style.get("color")).map(|f| f.faded(opacity));
        let border = color_of(style.get("borderColor")).map(|c| LineStyle {
            opacity,
            ..LineStyle::solid(c, self.line_width)
        });
        for day in self.start..=self.end {
            let Some(r) = self.cell(day, false) else {
                continue;
            };
            if let Some(fill) = &fill {
                ctx.fill_rect(r, fill);
            }
            if let Some(border) = border.as_ref().filter(|b| b.width > 0.0) {
                ctx.stroke_rect(r, border);
            }
        }
    }

    /// `_getLinePointsOfOneWeek`: the line along the week from `day`, between it and the days
    /// before it, from the first day of the week to the last.
    fn week_line(&self, day: Day) -> [(f32, f32); 14] {
        let mut points = [(0.0, 0.0); 14];
        for i in 0..7 {
            let d = day + i;
            let Some(r) = self.cell(d, false) else {
                continue;
            };
            let k = 2 * self.weekday(d) as usize;
            points[k] = (r.x, r.y);
            points[k + 1] = if self.vertical {
                (r.right(), r.y)
            } else {
                (r.x, r.bottom())
            };
        }
        points
    }

    /// Draws the lines between months and the names, over the series.
    fn paint_over(&self, ctx: &mut Ctx<'_, '_>) {
        // `_renderLines`: the first day, the first of every month after it, and the day after
        // the last.
        let mut firsts = vec![self.start];
        let mut first = next_month(self.start);
        while first <= self.end {
            firsts.push(first);
            first = next_month(first);
        }
        firsts.push(self.end + 1);
        let split = self.opt.get("splitLine");
        let line = LineStyle::of(split.get("lineStyle"), Color::hex(0x54555a), 1.0);
        let show = split.get("show").bool().unwrap_or(true);
        let clip = ctx.rect;
        let (mut tl, mut bl) = (Vec::new(), Vec::new());
        for &day in &firsts {
            let points = self.week_line(day);
            tl.push(points[0]);
            bl.push(points[13]);
            if show {
                ctx.polyline(&points, &line, clip);
            }
        }
        // `_getEdgesPoints`: the edges along the whole range, half a line longer at each end.
        if show {
            for ends in [&tl, &bl] {
                let (mut a, mut b) = (ends[0], ends[ends.len() - 1]);
                let half = line.width / 2.0;
                if self.vertical {
                    a.1 -= half;
                    b.1 += half;
                } else {
                    a.0 -= half;
                    b.0 += half;
                }
                ctx.polyline(&[a, b], &line, clip);
            }
        }
        self.year(ctx, &tl, &bl);
        self.months(ctx, &firsts, &tl, &bl);
        self.days(ctx);
    }

    /// `_renderYearText`: the year, or the first and last, beside the calendar.
    fn year(&self, ctx: &mut Ctx<'_, '_>, tl: &[(f32, f32)], bl: &[(f32, f32)]) {
        let label = self.opt.get("yearLabel");
        if !label.get("show").bool().unwrap_or(true) {
            return;
        }
        let margin = label.get("margin").num().unwrap_or(30.0) as f32;
        let position =
            label
                .get("position")
                .str()
                .unwrap_or(if self.vertical { "top" } else { "left" });
        let points = [tl[tl.len() - 1], bl[0]];
        let (xc, yc) = (
            (points[0].0 + points[1].0) / 2.0,
            (points[0].1 + points[1].1) / 2.0,
        );
        let idx = usize::from(self.vertical);
        let (mut x, mut y) = match position {
            "top" => (xc, points[idx].1),
            "bottom" => (xc, points[1 - idx].1),
            "left" => (points[1 - idx].0, yc),
            _ => (points[idx].0, yc),
        };
        let (start, end) = (civil(self.start).0, civil(self.end).0);
        let name = if end > start {
            format!("{start}-{end}")
        } else {
            start.to_string()
        };
        let text = match label.get("formatter").str() {
            Some(f) if !f.is_empty() => f
                .replace("{start}", &start.to_string())
                .replace("{end}", &end.to_string())
                .replace("{nameMap}", &name),
            _ => name,
        };
        let mut valign = VAlign::Bottom;
        match position {
            "bottom" => {
                y += margin;
                valign = VAlign::Top;
            }
            "left" => x -= margin,
            "right" => {
                x += margin;
                valign = VAlign::Top;
            }
            _ => y -= margin,
        }
        let rotation = if matches!(position, "left" | "right") {
            std::f32::consts::FRAC_PI_2
        } else {
            0.0
        };
        let st = TextStyle { ..ctx.base }.with(label);
        ctx.text_turned(&text, (x, y), Align::Center, valign, &st, rotation);
    }

    /// `_renderMonthText`: each month's name, along the first or last day of the week.
    fn months(&self, ctx: &mut Ctx<'_, '_>, firsts: &[Day], tl: &[(f32, f32)], bl: &[(f32, f32)]) {
        let label = self.opt.get("monthLabel");
        if !label.get("show").bool().unwrap_or(true) {
            return;
        }
        let names = label.get("nameMap");
        let start = label.get("position").str() != Some("end");
        let margin = label.get("margin").num().unwrap_or(5.0) as f32;
        let margin = if start { -margin } else { margin };
        let centered = label.get("align").str() == Some("center");
        let ends = if start { tl } else { bl };
        let st = TextStyle { ..ctx.base }.with(label);
        for i in 0..ends.len().saturating_sub(1) {
            let (mut x, mut y) = ends[i];
            let first = firsts[i];
            if centered {
                let Some(r) = self.cell(first, false) else {
                    continue;
                };
                if self.vertical {
                    y = (r.y + tl[i + 1].1) / 2.0;
                } else {
                    x = (r.x + tl[i + 1].0) / 2.0;
                }
            }
            let (yyyy, m, _) = civil(first);
            let name = match names {
                Value::Array(list) => {
                    list.get(m as usize - 1).and_then(Value::text).unwrap_or_default()
                }
                _ => MONTHS[m as usize - 1].to_string(),
            };
            let text = match label.get("formatter").str() {
                Some(f) if !f.is_empty() => {
                    let yyyy = yyyy.to_string();
                    f.replace("{yyyy}", &yyyy)
                        .replace("{yy}", yyyy.get(2..).unwrap_or(""))
                        .replace("{MM}", &format!("{m:02}"))
                        .replace("{M}", &m.to_string())
                        .replace("{nameMap}", &name)
                }
                _ => name,
            };
            // `_monthTextPositionControl`.
            let (align, valign) = if self.vertical {
                x += margin;
                (
                    if start { Align::Right } else { Align::Left },
                    if centered {
                        VAlign::Middle
                    } else {
                        VAlign::Top
                    },
                )
            } else {
                y += margin;
                (
                    if centered { Align::Center } else { Align::Left },
                    if start { VAlign::Bottom } else { VAlign::Top },
                )
            };
            ctx.text(&text, (x, y), align, valign, &st);
        }
    }

    /// `_renderWeekText`: the days' names, before the first week or after the last.
    fn days(&self, ctx: &mut Ctx<'_, '_>) {
        let label = self.opt.get("dayLabel");
        if !label.get("show").bool().unwrap_or(true) {
            return;
        }
        let names = label.get("nameMap");
        let start = label.get("position").str() != Some("end");
        let (sw, sh) = self.cell;
        let margin = percent(label.get("margin"), f64::from(sw.min(sh))).unwrap_or(0.0) as f32;
        let (from, margin) = if start {
            (self.start - (7 + self.weekday(self.start)), -margin)
        } else {
            (self.end + 7 - self.weekday(self.end), margin)
        };
        let st = TextStyle { ..ctx.base }.with(label);
        let side = if start { 1.0 } else { -1.0 };
        for i in 0..7 {
            let Some((mut x, mut y)) = self.point(from + i, false) else {
                continue;
            };
            let day = ((i + self.first_day) % 7).unsigned_abs() as usize;
            let name = match names {
                Value::Array(list) => list.get(day).and_then(Value::text).unwrap_or_default(),
                _ => DAYS[day].to_string(),
            };
            // `_weekTextPositionControl`.
            let (align, valign) = if self.vertical {
                y += margin + side * sh / 2.0;
                (
                    Align::Center,
                    if start { VAlign::Bottom } else { VAlign::Top },
                )
            } else {
                x += margin + side * sw / 2.0;
                (
                    if start { Align::Right } else { Align::Left },
                    VAlign::Middle,
                )
            };
            ctx.text(&name, (x, y), align, valign, &st);
        }
    }

    /// The day item `i` of `s` falls on, when it has a value: its first dimension.
    fn item_day(s: &Series<'_>, i: usize) -> Option<Day> {
        let item = s.opt.get("data").at(i);
        let value = match item {
            Value::Object(_) if !item.get("value").is_null() => item.get("value"),
            v => v,
        };
        day_of(value)
    }
}

/// The calendars of a chart.
pub(crate) struct Calendars<'o> {
    list: Vec<Option<Calendar<'o>>>,
    opts: &'o [Value],
}

impl<'o> Calendars<'o> {
    /// Lays out the chart's calendars in `chart`.
    pub fn build(o: &'o Value, chart: Rect) -> Calendars<'o> {
        let opts = o.get("calendar").list();
        let list = opts.iter().map(|opt| Calendar::new(opt, chart)).collect();
        Calendars { list, opts }
    }

    /// Draws every calendar's days, under the series.
    pub fn paint_days(&self, ctx: &mut Ctx<'_, '_>) {
        for c in self.list.iter().flatten() {
            c.paint_days(ctx);
        }
    }

    /// Draws every calendar's lines and names, over the series.
    pub fn paint_over(&self, ctx: &mut Ctx<'_, '_>) {
        for c in self.list.iter().flatten() {
            c.paint_over(ctx);
        }
    }

    /// Whether `opt`, a series or component, is laid out on a calendar.
    pub fn claims(&self, opt: &Value) -> bool {
        opt.get("coordinateSystem").str() == Some("calendar") && !self.opts.is_empty()
    }

    /// The calendar `opt` names with `calendarIndex` or `calendarId`.
    fn of(&self, opt: &Value) -> Option<&Calendar<'o>> {
        if !self.claims(opt) {
            return None;
        }
        let i = match opt.get("calendarId").text() {
            Some(id) => {
                (self.opts.iter()).position(|c| c.get("id").text().as_deref() == Some(&id))?
            }
            None => opt.get("calendarIndex").number().unwrap_or(0.0) as usize,
        };
        self.list.get(i)?.as_ref()
    }

    /// The box a pie or a component on a calendar is laid out in: the day its `coord` names,
    /// less half the border; for a pie without one, its `center` names the day and it is
    /// centered there. `None` for a day out of the range.
    pub fn place(&self, opt: &Value) -> Option<(Rect, Option<(f32, f32)>)> {
        let c = self.of(opt)?;
        let (coord, centered) = match opt.get("coord") {
            Value::Null => (opt.get("center"), true),
            coord => (coord, false),
        };
        let r = c.content(c.cell(day_of(coord)?, true)?);
        Some((r, centered.then(|| (r.x + r.w / 2.0, r.y + r.h / 2.0))))
    }

    /// Draws a heatmap or scatter series on its calendar.
    pub fn paint_series(&self, ctx: &mut Ctx<'_, '_>, o: &Value, s: &Series<'_>) {
        let Some(c) = self.of(s.opt) else {
            return;
        };
        match s.kind.as_str() {
            // Items without a value are left out.
            "heatmap" => super::matrix::heatmap_cells(ctx, o, s, |i| {
                s.data[i].cells.get(1).and_then(super::Cell::num)?;
                Some(c.content(c.cell(Calendar::item_day(s, i)?, true)?))
            }),
            "scatter" | "effectScatter" => {
                let at: Vec<Option<(f32, f32)>> =
                    (0..s.data.len()).map(|i| c.point(Calendar::item_day(s, i)?, true)).collect();
                let clip = ctx.rect;
                super::cartesian::scatter_at(ctx, o, s, &at, clip);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calendar(json: &str) -> (Value, Rect) {
        (
            Value::parse(json).unwrap(),
            Rect::new(0.0, 0.0, 800.0, 600.0),
        )
    }

    #[test]
    fn ranges_are_years_months_days_or_pairs() {
        let day = |s: &str| day_of(&Value::String(s.into())).unwrap();
        let year = range_of(&Value::Number(2017.0)).unwrap();
        assert_eq!(year, (day("2017-01-01"), day("2017-12-31")));
        let feb = range_of(&Value::parse(r#"["2016-02"]"#).unwrap()).unwrap();
        assert_eq!(feb, (day("2016-02-01"), day("2016-02-29")));
        let pair = range_of(&Value::parse(r#"["2017-03-31","2017-02"]"#).unwrap()).unwrap();
        assert_eq!(pair, (day("2017-02-01"), day("2017-03-31")));
        assert_eq!(day("1970-01-01"), 0);
        assert_eq!(day("2017-1-1"), day("2017-01-01"));
    }

    #[test]
    fn days_fill_columns_of_weeks() {
        // 2017 starts on a Sunday: Jan 1 heads the first column, Jan 8 the second.
        let (o, chart) = calendar(
            r#"{"range":"2017","left":80,"top":60,"cellSize":[20,20],"orient":"horizontal"}"#,
        );
        let c = Calendar::new(&o, chart).unwrap();
        assert_eq!(c.span(c.start, c.end).0, 53);
        assert_eq!(c.rect, Rect::new(80.0, 60.0, 1060.0, 140.0));
        let day = |s: &str| day_of(&Value::String(s.into())).unwrap();
        assert_eq!(c.point(day("2017-01-01"), true), Some((90.0, 70.0)));
        assert_eq!(c.point(day("2017-01-08"), true), Some((110.0, 70.0)));
        assert_eq!(c.point(day("2017-01-07"), true), Some((90.0, 190.0)));
        assert_eq!(c.point(day("2018-01-01"), true), None);
        // Weeks starting on Monday put Sunday last.
        let (o, chart) = calendar(
            r#"{"range":"2017","left":0,"top":0,"cellSize":[20,20],"dayLabel":{"firstDay":1}}"#,
        );
        let c = Calendar::new(&o, chart).unwrap();
        assert_eq!(c.point(day("2017-01-01"), true), Some((10.0, 130.0)));
        assert_eq!(c.point(day("2017-01-02"), true), Some((30.0, 10.0)));
    }

    #[test]
    fn auto_cells_share_the_box() {
        // A month from a Wednesday, in rows of weeks: five rows fill the height.
        let (o, chart) = calendar(
            r#"{"range":"2017-03","orient":"vertical","left":0,"top":0,"width":350,"height":500,
            "cellSize":["auto","auto"]}"#,
        );
        let c = Calendar::new(&o, chart).unwrap();
        assert_eq!(c.cell, (50.0, 100.0));
        let r = c.content(c.cell(c.start, true).unwrap());
        assert_eq!(r, Rect::new(150.5, 0.5, 49.0, 99.0));
    }
}
