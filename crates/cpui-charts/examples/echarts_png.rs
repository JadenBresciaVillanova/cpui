//! Renders captured ECharts options to PNG files and times each, for comparison with the
//! browser's screenshots (`npm run charts:cpui` in bench/; see bench/charts/PROGRESS.md).
//!
//! ```text
//! cargo run --release -p cpui-charts --example echarts_png -- <options dir> <out dir> [name…]
//! ```
//!
//! Each `<name>.json` in the options directory is an option from `getOption()`. Writes
//! `<out>/<name>.png` and `<out>/timings.json` (milliseconds per paint, median of several).

use std::fs;
use std::path::Path;
use std::time::Instant;

use cpui_charts::echarts::Chart;
use cpui_render::{Color, FontSet, FontSpec, FontStack, Rect, Renderer};

const WIDTH: f32 = 800.0;
const HEIGHT: f32 = 560.0;
const RUNS: usize = 7;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // `--ref <dir>`: the browser's screenshots, to diff against.
    let reference = args.iter().position(|a| a == "--ref").map(|i| {
        let dir = args.get(i + 1).cloned().unwrap_or_default();
        args.drain(i..(i + 2).min(args.len()));
        dir
    });
    let [dir, out, names @ ..] = args.as_slice() else {
        eprintln!("usage: echarts_png <options dir> <out dir> [name…]");
        std::process::exit(2);
    };
    fs::create_dir_all(out).expect("out dir");
    // ECharts' default font on Windows.
    let mut fonts = FontSet::default();
    let yahei = fonts.add(FontStack::proportional(vec![FontSpec::Name(
        "Microsoft YaHei".into(),
    )]));
    let mut renderer =
        Renderer::offscreen_with(WIDTH, HEIGHT, 1.0, Color::hex(0xffffff), &fonts).expect("fonts");
    let mut entries: Vec<_> = fs::read_dir(dir)
        .expect("options dir")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .filter(|p| {
            let stem = p.file_stem().unwrap_or_default().to_string_lossy();
            names.is_empty() || names.iter().any(|n| *n == stem)
        })
        .collect();
    entries.sort();
    let mut timings = Vec::new();
    for path in entries {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let text = fs::read_to_string(&path).expect("read");
        let parse_start = Instant::now();
        let chart = match Chart::parse(&text) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("{name}: {e}");
                continue;
            }
        };
        let parse_ms = parse_start.elapsed().as_secs_f64() * 1000.0;
        let mut times = Vec::with_capacity(RUNS);
        for _ in 0..RUNS {
            let start = Instant::now();
            renderer.invalidate();
            renderer.draw(|frame| {
                let all = frame.bounds();
                frame.rect(all, Color::hex(0xffffff));
                chart.paint(frame, Rect::new(0.0, 0.0, WIDTH, HEIGHT), yahei);
            });
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        let median = times[RUNS / 2];
        let snap = renderer.snapshot().expect("offscreen");
        save(
            &Path::new(out).join(format!("{name}.png")),
            snap.width,
            snap.height,
            &snap.pixels,
        );
        let diff = reference.as_ref().and_then(|r| {
            let rgb = load(&Path::new(r).join(format!("{name}.png")))?;
            let d = compare(&snap.pixels, &rgb, snap.width, snap.height);
            save_diff(
                &Path::new(out).join(format!("{name}.diff.png")),
                snap.width,
                snap.height,
                &snap.pixels,
                &rgb,
            );
            Some(d)
        });
        let diff_json = diff.map_or(String::new(), |(mismatch, mae)| {
            format!(",\"mismatch\":{mismatch:.4},\"mae\":{mae:.3}")
        });
        timings.push(format!("\"{name}\":{{\"paintMs\":{median:.3},\"firstMs\":{:.3},\"parseMs\":{parse_ms:.3}{diff_json}}}", times[0].max(0.0)));
        match diff {
            Some((mismatch, mae)) => println!(
                "{name}: {median:.2} ms, {:.2}% differ, mean error {mae:.2}",
                mismatch * 100.0
            ),
            None => println!("{name}: {median:.2} ms"),
        }
    }
    fs::write(
        Path::new(out).join("timings.json"),
        format!("{{{}}}", timings.join(",\n")),
    )
    .expect("timings");
}

/// Reads a PNG as RGB bytes over white.
fn load(path: &Path) -> Option<Vec<u8>> {
    let file = fs::File::open(path).ok()?;
    let mut reader = png::Decoder::new(std::io::BufReader::new(file)).read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let buf = &buf[..info.buffer_size()];
    Some(match info.color_type {
        png::ColorType::Rgb => buf.to_vec(),
        png::ColorType::Rgba => buf
            .chunks_exact(4)
            .flat_map(|p| {
                let a = u32::from(p[3]);
                let over = |c: u8| ((u32::from(c) * a + 255 * (255 - a)) / 255) as u8;
                [over(p[0]), over(p[1]), over(p[2])]
            })
            .collect(),
        _ => return None,
    })
}

/// The share of pixels differing by more than 32 in a channel, and the mean channel error.
fn compare(pixels: &[u32], rgb: &[u8], w: u32, h: u32) -> (f64, f64) {
    let n = (w * h) as usize;
    if rgb.len() < n * 3 {
        return (1.0, 255.0);
    }
    let (mut differ, mut sum) = (0usize, 0u64);
    for (i, &p) in pixels.iter().take(n).enumerate() {
        let ours = [(p >> 16) as u8, (p >> 8) as u8, p as u8];
        let theirs = &rgb[i * 3..i * 3 + 3];
        let mut worst = 0;
        for c in 0..3 {
            let d = ours[c].abs_diff(theirs[c]);
            worst = worst.max(d);
            sum += u64::from(d);
        }
        if worst > 32 {
            differ += 1;
        }
    }
    (differ as f64 / n as f64, sum as f64 / (n * 3) as f64)
}

/// The reference faded, with pixels CPUI draws darker in blue and lighter in red.
fn save_diff(path: &Path, w: u32, h: u32, pixels: &[u32], rgb: &[u8]) {
    let n = (w * h) as usize;
    if rgb.len() < n * 3 {
        return;
    }
    let out: Vec<u32> = (0..n)
        .map(|i| {
            let p = pixels[i];
            let ours = [(p >> 16) as u8, (p >> 8) as u8, p as u8];
            let theirs = &rgb[i * 3..i * 3 + 3];
            let lum = |c: &[u8]| (u32::from(c[0]) * 3 + u32::from(c[1]) * 6 + u32::from(c[2])) / 10;
            let (lo, lt) = (lum(&ours), lum(theirs));
            let worst = (0..3).map(|c| ours[c].abs_diff(theirs[c])).max().unwrap_or(0);
            if worst > 32 {
                if lo < lt { 0x2050ff } else { 0xff3030 }
            } else {
                let g = 255 - (255 - lt) / 4;
                (g << 16) | (g << 8) | g
            }
        })
        .collect();
    save(path, w, h, &out);
}

fn save(path: &Path, w: u32, h: u32, pixels: &[u32]) {
    let file = fs::File::create(path).expect("png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    let mut data = Vec::with_capacity(pixels.len() * 3);
    for &p in pixels {
        data.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
    }
    writer.write_image_data(&data).expect("png data");
}
