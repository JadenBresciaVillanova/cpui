//! Number helpers ported from `ECharts` `util/number.js` and `util/format.js`.

use crate::json::js_number;

/// `+x.toFixed(precision)`, precision clamped to 0–20.
pub fn round(x: f64, precision: i32) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let p = precision.clamp(0, 20) as usize;
    format!("{x:.p$}").parse().unwrap_or(x)
}

/// `x.toFixed(precision)`: rounded as JavaScript rounds it, a tie away from zero where Rust's
/// formatting would take the even digit.
pub fn to_fixed(x: f64, precision: usize) -> String {
    if !x.is_finite() || x.abs() >= 1e21 {
        return js_number(x);
    }
    let p = precision.min(100);
    // Enough further digits that a double's own error shows before them.
    let s = format!("{:.*}", p + 25, x.abs());
    let dot = s.find('.').unwrap_or(s.len());
    let keep = if p == 0 { dot } else { dot + 1 + p };
    let up = s[keep..].bytes().find(u8::is_ascii_digit).is_some_and(|d| d >= b'5');
    let mut digits = s.as_bytes()[..keep].to_vec();
    if up {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, b'1');
                break;
            }
            i -= 1;
            match digits[i] {
                b'.' => continue,
                b'9' => digits[i] = b'0',
                d => {
                    digits[i] = d + 1;
                    break;
                }
            }
        }
    }
    let text = String::from_utf8(digits).unwrap_or_default();
    if x < 0.0 { format!("-{text}") } else { text }
}

/// The number of decimals `val` needs.
pub fn precision(val: f64) -> i32 {
    if !val.is_finite() {
        return 0;
    }
    if val > 1e-14 {
        let mut e = 1.0;
        for i in 0..15 {
            if (val * e).round() / e == val {
                return i;
            }
            e *= 10.0;
        }
    }
    precision_safe(val)
}

fn precision_safe(val: f64) -> i32 {
    let s = js_number(val).to_lowercase();
    let (mantissa, exp) = match s.split_once('e') {
        Some((m, e)) => (m.to_string(), e.parse::<i32>().unwrap_or(0)),
        None => (s, 0),
    };
    let decimals = mantissa.split_once('.').map_or(0, |(_, d)| d.len() as i32);
    (decimals - exp).max(0)
}

/// The exponent of `val` in base 10.
pub fn quantity_exponent(val: f64) -> i32 {
    if val == 0.0 {
        return 0;
    }
    let mut exp = val.log10().floor() as i32;
    if val / 10f64.powi(exp) >= 10.0 {
        exp += 1;
    }
    exp
}

/// `10 ^ quantity_exponent(val)`.
pub fn quantity(val: f64) -> f64 {
    10f64.powi(quantity_exponent(val))
}

/// A "nice" number near `val`: 1, 2, 3 or 5 times a power of ten.
pub fn nice(val: f64, rounding: bool) -> f64 {
    let exponent = quantity_exponent(val);
    let exp10 = 10f64.powi(exponent);
    let f = val / exp10;
    let nf = if rounding {
        if f < 1.5 {
            1.0
        } else if f < 2.5 {
            2.0
        } else if f < 4.0 {
            3.0
        } else if f < 7.0 {
            5.0
        } else {
            10.0
        }
    } else if f < 1.0 {
        1.0
    } else if f < 2.0 {
        2.0
    } else if f < 3.0 {
        3.0
    } else if f < 5.0 {
        5.0
    } else {
        10.0
    };
    let v = nf * exp10;
    if exponent >= -20 {
        round(v, if exponent < 0 { -exponent } else { 0 })
    } else {
        v
    }
}

/// Inserts thousands separators, as `ECharts` `addCommas`.
pub fn add_commas(text: &str) -> String {
    let (int, rest) = match text.find('.') {
        Some(i) => text.split_at(i),
        None => (text, ""),
    };
    let (sign, digits) = match int.strip_prefix('-') {
        Some(d) => ("-", d),
        None => ("", int),
    };
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + digits.len() / 3);
    out.push_str(sign);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out.push_str(rest);
    out
}

/// Parses `"50%"` of `total`, or a number.
pub fn percent(v: &crate::json::Value, total: f64) -> Option<f64> {
    match v {
        crate::json::Value::String(s) => {
            let s = s.trim();
            match s.strip_suffix('%') {
                Some(p) => p.trim().parse::<f64>().ok().map(|p| p / 100.0 * total),
                None => s.parse().ok(),
            }
        }
        crate::json::Value::Number(n) => Some(*n),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_fixed_rounds_ties_up_as_javascript_does() {
        assert_eq!(to_fixed(2.5, 0), "3");
        assert_eq!(to_fixed(0.25, 1), "0.3");
        assert_eq!(to_fixed(0.15, 1), "0.1");
        assert_eq!(to_fixed(9.995, 2), "9.99");
        assert_eq!(to_fixed(99.5, 0), "100");
        assert_eq!(to_fixed(-0.4, 0), "-0");
        assert_eq!(to_fixed(-0.0, 2), "0.00");
        assert_eq!(to_fixed(1234.5678, 2), "1234.57");
        assert_eq!(to_fixed(f64::INFINITY, 2), "Infinity");
    }

    #[test]
    fn nice_numbers() {
        assert_eq!(nice(40.0, true), 50.0);
        assert_eq!(nice(0.23, true), 0.2);
        assert_eq!(nice(260.0, true), 300.0);
        assert_eq!(nice(7.1, true), 10.0);
    }

    #[test]
    fn precision_and_round() {
        assert_eq!(precision(0.25), 2);
        assert_eq!(precision(100.0), 0);
        assert_eq!(precision(1e-20), 20);
        assert_eq!(round(0.1 + 0.2, 10), 0.3);
    }

    #[test]
    fn commas() {
        assert_eq!(add_commas("1234567.5"), "1,234,567.5");
        assert_eq!(add_commas("-1000"), "-1,000");
        assert_eq!(add_commas("999"), "999");
    }
}
