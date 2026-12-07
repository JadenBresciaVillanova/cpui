//! Text widths in the browser's `sans-serif` (Arial), for the estimates `ECharts` makes with
//! `getTextRect`, which ignores the global font: the legacy `containLabel` layout.

/// Arial advance widths of ASCII 32–126, in 1/2048 em.
const ARIAL: [u16; 95] = [
    569, 569, 727, 1139, 1139, 1821, 1366, 391, 682, 682, 797, 1196, 569, 682, 569,
    569, // ' '–'/'
    1139, 1139, 1139, 1139, 1139, 1139, 1139, 1139, 1139, 1139, // '0'–'9'
    569, 569, 1196, 1196, 1196, 1139, 2079, // ':'–'@'
    1366, 1366, 1479, 1479, 1366, 1251, 1593, 1479, 569, 1024, 1366, 1139, 1706, 1479,
    1593, // A–O
    1366, 1593, 1479, 1366, 1251, 1479, 1366, 1933, 1366, 1366, 1251, // P–Z
    569, 569, 569, 961, 1139, 682, // '['–'`'
    1139, 1139, 1024, 1139, 1139, 569, 1139, 1139, 455, 455, 1024, 455, 1706, 1139,
    1139, // a–o
    1139, 1139, 682, 1024, 569, 1139, 1024, 1479, 1024, 1024, 1024, // p–z
    684, 532, 684, 1196, // '{'–'~'
];

/// The width of the widest line of `text` at `size` pixels in Arial; other characters count
/// one em, as CJK fallback fonts do.
pub fn width(text: &str, size: f32) -> f32 {
    text.split('\n')
        .map(|line| {
            let units: u32 = line
                .chars()
                .map(|c| match c as u32 {
                    32..=126 => u32::from(ARIAL[c as usize - 32]),
                    _ => 2048,
                })
                .sum();
            units as f32 / 2048.0 * size
        })
        .fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    #[test]
    fn digits() {
        // Chrome: measureText("3,000") in 12px Arial.
        assert!((super::width("3,000", 12.0) - 30.03).abs() < 0.01);
    }
}
