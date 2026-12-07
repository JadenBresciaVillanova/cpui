//! The benchmark scenes as a native CPUI app: CPUI as it is meant to run, drawing with its own
//! threads and presenting straight to the window.
//!
//! ```text
//! cpui-bench-native --scene list --rows 100000 [--x 0 --y 0 --width 1280 --height 800 --zoom 1]
//! cpui-bench-native --scene components --snapshot shot.png [--theme cpui]
//! ```
//!
//! Reads commands on standard input, one per line: `sort`, `update:on`, `update:off`,
//! `stream:on`, `stream:off`, `quit`. Writes `mark <name> <ms>` and `applied <name> <end, ms since
//! the Unix epoch>` on standard output. With `CPUI_FRAMES=1`, CPUI reports every frame on
//! standard error. `--zoom` shows the same layout scaled, in a window that many times the size.
//! `--snapshot` draws the scene once into memory and saves it as a PNG instead of opening a
//! window, in the web pages' theme or, with `--theme cpui`, CPUI's own.
//! bench/scripts/run.mjs and bench/scripts/compare.mjs drive it.

#[cfg(not(target_arch = "wasm32"))]
mod scenes;

/// The clock and the reports, on standard output.
#[cfg(not(target_arch = "wasm32"))]
mod host {
    use std::sync::OnceLock;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    static START: OnceLock<Instant> = OnceLock::new();

    /// Milliseconds since the first call.
    pub fn now() -> f64 {
        START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
    }

    fn epoch() -> f64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64() * 1000.0)
    }

    /// The action `name` took effect in the frame being built; CPUI's frame report follows.
    pub fn applied(name: &str) {
        println!("applied {name} {:.3}", epoch());
    }

    pub fn mark(name: &str, ms: f64) {
        println!("mark {name} {ms:.3}");
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use std::io::BufRead;

    let mut scene = String::from("list");
    let mut rows = 10_000;
    let (mut x, mut y, mut width, mut height, mut zoom) = (None, None, 1280.0, 800.0, 1.0_f32);
    let (mut snapshot, mut theme) = (None, scenes::theme());
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_default();
        match arg.as_str() {
            "--scene" => scene = value(),
            "--rows" => rows = value().parse().unwrap_or(rows),
            "--x" => x = value().parse::<f32>().ok(),
            "--y" => y = value().parse::<f32>().ok(),
            "--width" => width = value().parse().unwrap_or(width),
            "--height" => height = value().parse().unwrap_or(height),
            "--zoom" => zoom = value().parse().unwrap_or(zoom),
            "--snapshot" => snapshot = Some(value()),
            "--theme" => {
                if value() == "cpui" {
                    theme = cpui::Theme::light();
                }
            }
            _ => {
                eprintln!("unknown option {arg}");
                std::process::exit(2);
            }
        }
    }

    if let Some(path) = snapshot {
        match scenes::snapshot(&scene, rows, (width, height), theme) {
            Ok((w, h, rgba)) => {
                if let Err(error) = std::fs::write(&path, cpui_render::png::encode(w, h, &rgba)) {
                    eprintln!("{path}: {error}");
                    std::process::exit(1);
                }
            }
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return;
    }

    std::thread::spawn(|| {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            match line.trim() {
                "" => {}
                "quit" => std::process::exit(0),
                command => scenes::action(command.to_owned()),
            }
        }
    });

    let mut options = cpui::Options::new(format!("CPUI (native) · {scene} · {rows}"))
        .size(width * zoom, height * zoom)
        .zoom(zoom);
    if let (Some(x), Some(y)) = (x, y) {
        options = options.position(x, y);
    }
    if let Err(error) = scenes::run(&scene, rows, options) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {}
