//! Time axis ticks and labels, in UTC: an approximation of `ECharts`' leveled time scale.

const SECOND: f64 = 1000.0;
const MINUTE: f64 = 60.0 * SECOND;
const HOUR: f64 = 60.0 * MINUTE;
const DAY: f64 = 24.0 * HOUR;

/// Steps: a duration in milliseconds, or months.
#[derive(Clone, Copy)]
enum Step {
    Ms(f64),
    Months(i64),
}

const STEPS: &[Step] = &[
    Step::Ms(SECOND),
    Step::Ms(2.0 * SECOND),
    Step::Ms(5.0 * SECOND),
    Step::Ms(10.0 * SECOND),
    Step::Ms(15.0 * SECOND),
    Step::Ms(30.0 * SECOND),
    Step::Ms(MINUTE),
    Step::Ms(2.0 * MINUTE),
    Step::Ms(5.0 * MINUTE),
    Step::Ms(10.0 * MINUTE),
    Step::Ms(15.0 * MINUTE),
    Step::Ms(30.0 * MINUTE),
    Step::Ms(HOUR),
    Step::Ms(2.0 * HOUR),
    Step::Ms(3.0 * HOUR),
    Step::Ms(6.0 * HOUR),
    Step::Ms(12.0 * HOUR),
    Step::Ms(DAY),
    Step::Ms(2.0 * DAY),
    Step::Ms(4.0 * DAY),
    Step::Ms(7.0 * DAY),
    Step::Months(1),
    Step::Months(2),
    Step::Months(3),
    Step::Months(6),
    Step::Months(12),
    Step::Months(24),
    Step::Months(60),
    Step::Months(120),
    Step::Months(240),
    Step::Months(600),
];

fn approx(step: Step) -> f64 {
    match step {
        Step::Ms(ms) => ms,
        Step::Months(m) => m as f64 * 30.0 * DAY,
    }
}

/// Ticks across `extent` (milliseconds) about `extent / split` apart, and the interval.
pub fn ticks(extent: [f64; 2], split: f64) -> (Vec<f64>, f64) {
    let target = (extent[1] - extent[0]) / split.max(1.0);
    let step = STEPS
        .iter()
        .copied()
        .min_by(|&a, &b| {
            let (da, db) = ((approx(a) - target).abs(), (approx(b) - target).abs());
            da.total_cmp(&db)
        })
        .unwrap_or(Step::Ms(DAY));
    let mut ticks = Vec::new();
    match step {
        Step::Ms(ms) => {
            let mut t = (extent[0] / ms).ceil() * ms;
            while t <= extent[1] && ticks.len() < 1000 {
                ticks.push(t);
                t += ms;
            }
        }
        Step::Months(m) => {
            let (y, mo, d) = civil(extent[0]);
            let mut index = y * 12 + (mo - 1);
            if d > 1 || extent[0] % DAY != 0.0 {
                index += 1;
            }
            index = (index + m - 1).div_euclid(m) * m;
            loop {
                let t = from_civil(index.div_euclid(12), index.rem_euclid(12) + 1, 1);
                if t > extent[1] || ticks.len() >= 1000 {
                    break;
                }
                if t >= extent[0] {
                    ticks.push(t);
                }
                index += m;
            }
        }
    }
    (ticks, approx(step))
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The default label of tick `t`: the year, month, day or time it starts.
pub fn label(t: f64, interval: f64, _ticks: &[f64]) -> String {
    let (y, mo, d) = civil(t);
    let in_day = t.rem_euclid(DAY);
    let (h, mi, s) = (
        (in_day / HOUR) as i64,
        (in_day % HOUR / MINUTE) as i64,
        (in_day % MINUTE / SECOND) as i64,
    );
    if in_day == 0.0 && d == 1 && mo == 1 {
        format!("{y}")
    } else if in_day == 0.0 && d == 1 {
        MONTHS[(mo - 1) as usize].to_string()
    } else if in_day == 0.0 {
        format!("{d}")
    } else if interval < MINUTE || s != 0 {
        format!("{h:02}:{mi:02}:{s:02}")
    } else {
        format!("{h:02}:{mi:02}")
    }
}

/// Year, month (1–12) and day of a timestamp.
pub fn civil(t: f64) -> (i64, i64, i64) {
    let z = (t / DAY).floor() as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The timestamp of a date at midnight UTC.
pub fn from_civil(y: i64, m: i64, d: i64) -> f64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) as f64 * DAY
}

/// Parses a date string as JavaScript would for the common forms: `2024-01-31`,
/// `2024/1/31`, with an optional `HH:mm[:ss]` time. Dates without a zone are UTC here.
pub fn parse(s: &str) -> Option<f64> {
    let s = s.trim();
    let (date, time) = match s.split_once([' ', 'T']) {
        Some((d, t)) => (d, Some(t.trim_end_matches('Z'))),
        None => (s, None),
    };
    let mut parts = date.split(['-', '/']).map(|p| p.parse::<i64>());
    let y = parts.next()?.ok()?;
    let m = parts.next().unwrap_or(Ok(1)).ok()?;
    let d = parts.next().unwrap_or(Ok(1)).ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let mut t = from_civil(y, m, d);
    if let Some(time) = time {
        let mut hms = time.split(':').map(|p| p.parse::<f64>());
        t += hms.next().unwrap_or(Ok(0.0)).ok()? * HOUR;
        t += hms.next().unwrap_or(Ok(0.0)).ok()? * MINUTE;
        t += hms.next().unwrap_or(Ok(0.0)).ok()? * SECOND;
    }
    Some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        let t = from_civil(2026, 1, 15);
        assert_eq!(civil(t), (2026, 1, 15));
        assert_eq!(parse("2026-01-15"), Some(t));
        assert_eq!(parse("2026/1/15 12:00"), Some(t + 12.0 * HOUR));
    }

    #[test]
    fn month_ticks() {
        let e = [from_civil(2020, 1, 10), from_civil(2020, 12, 20)];
        let (ticks, _) = ticks(e, 5.0);
        assert!(ticks.iter().all(|&t| civil(t).2 == 1));
        assert_eq!(label(from_civil(2021, 1, 1), 1.0, &[]), "2021");
    }
}
