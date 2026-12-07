//! Axis scales: category, value, log and time, with `ECharts`' nice extents and ticks.

use super::number::{add_commas, nice, precision, quantity, round};
use super::time;

/// The kind of an axis scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Categories at 0, 1, 2…
    Ordinal,
    /// Linear numbers.
    Interval,
    /// Logarithmic numbers.
    Log,
    /// Timestamps in milliseconds.
    Time,
}

/// A scale: the extent of data values an axis shows and its ticks.
#[derive(Debug, Clone)]
pub struct Scale {
    /// The kind.
    pub kind: Kind,
    /// The extent, in data values; for log scales, in powers of `base`.
    pub extent: [f64; 2],
    /// The tick interval (in powers for log scales).
    pub interval: f64,
    /// Decimals of tick values.
    pub precision: i32,
    /// The base of a log scale.
    pub base: f64,
    /// Category names of an ordinal scale.
    pub categories: Vec<String>,
    /// Tick values (data values; powers for log scales).
    pub ticks: Vec<f64>,
}

/// What the options fix about an extent.
#[derive(Debug, Clone, Copy, Default)]
pub struct Nice {
    /// `splitNumber`.
    pub split: Option<f64>,
    /// Whether min and max are fixed.
    pub fixed: [bool; 2],
    /// `interval`.
    pub interval: Option<f64>,
    /// `minInterval`.
    pub min_interval: Option<f64>,
    /// `maxInterval`.
    pub max_interval: Option<f64>,
}

impl Scale {
    /// A category scale.
    pub fn ordinal(categories: Vec<String>, count: usize) -> Scale {
        let n = count.max(categories.len());
        Scale {
            kind: Kind::Ordinal,
            extent: [0.0, n.saturating_sub(1) as f64],
            interval: 1.0,
            precision: 0,
            base: 10.0,
            categories,
            ticks: Vec::new(),
        }
    }

    /// A numeric scale over `extent` (data values), made nice.
    pub fn numeric(kind: Kind, extent: [f64; 2], base: f64, opt: Nice) -> Scale {
        let mut s = Scale {
            kind,
            extent,
            interval: 0.0,
            precision: 0,
            base,
            categories: Vec::new(),
            ticks: Vec::new(),
        };
        match kind {
            Kind::Log => {
                let lb = base.ln();
                let e = [
                    extent[0].max(f64::MIN_POSITIVE).ln() / lb,
                    extent[1].max(f64::MIN_POSITIVE).ln() / lb,
                ];
                s.extent = e;
                s.nice_interval(opt, true);
            }
            Kind::Time => {
                s.extent = valid_extent(extent, opt.fixed);
                let (ticks, interval) = time::ticks(s.extent, opt.split.unwrap_or(5.0));
                s.interval = interval;
                s.ticks = ticks;
            }
            _ => s.nice_interval(opt, false),
        }
        s
    }

    fn nice_interval(&mut self, opt: Nice, log: bool) {
        let mut e = valid_extent(self.extent, opt.fixed);
        let span = e[1] - e[0];
        let (mut interval, auto_precision) = if log {
            let split = valid_split(opt.split, 10.0);
            let mut interval = quantity(span).max(1.0);
            if split / span * interval <= 0.5 {
                interval *= 10.0;
            }
            (interval, precision(interval) + 2)
        } else {
            let split = valid_split(opt.split, 5.0);
            let mut interval = nice(span / split, true);
            if let Some(min) = opt.min_interval.filter(|&m| interval < m) {
                interval = min;
            }
            if let Some(max) = opt.max_interval.filter(|&m| interval > m) {
                interval = max;
            }
            (interval, precision(interval) + 2)
        };
        let auto = interval;
        if !opt.fixed[0] {
            e[0] = round((e[0] / auto).floor() * auto, auto_precision);
        }
        if !opt.fixed[1] {
            e[1] = round((e[1] / auto).ceil() * auto, auto_precision);
        }
        let mut prec = auto_precision;
        if let Some(user) = opt.interval.filter(|&i| i > 0.0) {
            interval = user;
            prec = precision(user) + 2;
        }
        self.extent = e;
        self.interval = interval;
        self.precision = prec;
        let nice_extent = if opt.interval.is_some() {
            e
        } else {
            [
                round((e[0] / interval).ceil() * interval, prec),
                round((e[1] / interval).floor() * interval, prec),
            ]
        };
        let mut ticks = Vec::new();
        if e[0] < nice_extent[0] {
            ticks.push(e[0]);
        }
        let mut tick = nice_extent[0];
        let mut guard = 0;
        while tick <= nice_extent[1] && tick.is_finite() && guard < 3000 {
            ticks.push(tick);
            tick = round(tick + interval, prec);
            guard += 1;
        }
        if ticks.last().is_some_and(|&last| last < e[1]) {
            ticks.push(e[1]);
        }
        self.ticks = ticks;
    }

    /// Maps a data value to 0–1 across the extent.
    pub fn normalize(&self, v: f64) -> f64 {
        let v = if self.kind == Kind::Log {
            v.max(f64::MIN_POSITIVE).ln() / self.base.ln()
        } else {
            v
        };
        let span = self.extent[1] - self.extent[0];
        if span == 0.0 {
            0.5
        } else {
            (v - self.extent[0]) / span
        }
    }

    /// Maps a tick value (powers for log scales) to 0–1.
    pub fn normalize_tick(&self, t: f64) -> f64 {
        let span = self.extent[1] - self.extent[0];
        if span == 0.0 {
            0.5
        } else {
            (t - self.extent[0]) / span
        }
    }

    /// The default label of tick `t`.
    pub fn label(&self, t: f64) -> String {
        match self.kind {
            Kind::Ordinal => self.categories.get(t as usize).cloned().unwrap_or_default(),
            Kind::Interval => {
                let p = precision(t);
                add_commas(&fixed(t, p))
            }
            Kind::Log => {
                let v = round(self.base.powf(t), precision(t.fract().abs()).max(0) + 10);
                add_commas(&crate::json::js_number(v))
            }
            Kind::Time => time::label(t, self.interval, &self.ticks),
        }
    }

    /// The number of categories.
    pub fn count(&self) -> usize {
        (self.extent[1] - self.extent[0]).max(0.0) as usize + 1
    }

    /// Whether 0 is a value inside or at the edge of the extent.
    pub fn contains_zero(&self) -> bool {
        self.kind == Kind::Interval && self.extent[0] <= 0.0 && self.extent[1] >= 0.0
    }
}

fn valid_split(split: Option<f64>, default: f64) -> f64 {
    let s = split.filter(|&s| s != 0.0 && !s.is_nan()).unwrap_or(default);
    s.max(1.0).round()
}

/// `intervalScaleEnsureValidExtent`.
fn valid_extent(mut e: [f64; 2], fixed: [bool; 2]) -> [f64; 2] {
    if e[0] == e[1] {
        if e[0] != 0.0 {
            let expand = e[0].abs();
            if !fixed[1] {
                e[1] += expand / 2.0;
            }
            e[0] -= expand / 2.0;
        } else {
            e[1] = 1.0;
        }
    }
    if !(e[1] - e[0]).is_finite() {
        e = [0.0, 1.0];
    }
    if e[1] < e[0] {
        e.swap(0, 1);
    }
    e
}

/// `toFixed(p)` without trailing noise: the shortest text for `round(v, p)`.
pub fn fixed(v: f64, p: i32) -> String {
    let p = p.clamp(0, 20) as usize;
    let s = format!("{v:.p$}");
    if s == "-0" || s.starts_with("-0.") && s[1..].bytes().all(|b| b == b'0' || b == b'.') {
        return s[1..].to_string();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_simple_ticks() {
        let s = Scale::numeric(Kind::Interval, [0.0, 200.0], 10.0, Nice::default());
        assert_eq!(s.ticks, vec![0.0, 50.0, 100.0, 150.0, 200.0]);
        assert_eq!(s.label(150.0), "150");
    }

    #[test]
    fn widened_extent() {
        let s = Scale::numeric(Kind::Interval, [0.0, 2570.0], 10.0, Nice::default());
        assert_eq!(s.extent, [0.0, 3000.0]);
        assert_eq!(s.label(3000.0), "3,000");
    }

    #[test]
    fn fixed_ends_become_ticks() {
        let opt = Nice {
            fixed: [true, true],
            ..Nice::default()
        };
        let s = Scale::numeric(Kind::Interval, [-5.0, 93.0], 10.0, opt);
        assert_eq!(s.ticks.first(), Some(&-5.0));
        assert_eq!(s.ticks.last(), Some(&93.0));
    }
}
