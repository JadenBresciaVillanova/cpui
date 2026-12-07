//! The CPUI side of `bench/charts/live.html`: the page passes an `ECharts` option (the JSON of
//! `getOption()` from the real chart beside it) to [`load`], and this draws it with
//! `cpui-charts` in the canvas `#cpui`, with legend toggles, tooltips, data zoom and the
//! toolbox's restore working as in `ECharts`.
//!
//! Empty outside the browser.
#![cfg(target_arch = "wasm32")]

use std::sync::{Mutex, OnceLock};

use cpui::{App, CursorIcon, FontKind, FontSpec, Frame, Options, Rect, Ui, Waker};
use cpui_charts::echarts::{Chart, Interaction};
use wasm_bindgen::prelude::wasm_bindgen;

mod host {
    use wasm_bindgen::prelude::wasm_bindgen;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = performance)]
        pub fn now() -> f64;
        /// Reports a load: parse time, or an error.
        #[wasm_bindgen(js_namespace = __live)]
        pub fn loaded(parse_ms: f64, error: &str);
        /// Reports a paint's time in milliseconds.
        #[wasm_bindgen(js_namespace = __live)]
        pub fn painted(ms: f64);
    }
}

/// The option to show next, taken by the next frame.
static PENDING: Mutex<Option<String>> = Mutex::new(None);
static WAKER: OnceLock<Waker> = OnceLock::new();
/// The view as last painted, as JSON, for [`state`].
static STATE: Mutex<String> = Mutex::new(String::new());

/// ECharts' chart size in the page.
const WIDTH: f32 = 800.0;
const HEIGHT: f32 = 560.0;

/// Starts the app in the canvas `#cpui` with the font ECharts uses (Microsoft YaHei, regular and
/// bold), as the page fetched them.
#[wasm_bindgen]
pub fn start(regular: Vec<u8>, bold: Vec<u8>) {
    let mut options = Options::new("CPUI charts");
    for bytes in [regular, bold] {
        if !bytes.is_empty() {
            options = options.font(FontSpec::Bytes(Box::leak(bytes.into_boxed_slice())));
        }
    }
    // Returns at once in a browser; errors go to the console.
    let _ = cpui::run(options, Live::default());
}

/// Shows the option `json`.
#[wasm_bindgen]
pub fn load(json: String) {
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(json);
    if let Some(waker) = WAKER.get() {
        waker.wake();
    }
}

#[derive(Default)]
struct Live {
    chart: Option<Chart>,
    interaction: Interaction,
    revision: u64,
    /// Where the chart was last painted.
    rect: Option<Rect>,
    waker_set: bool,
}

impl App for Live {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if !self.waker_set {
            let _ = WAKER.set(ui.waker());
            self.waker_set = true;
        }
        if let Some(json) = PENDING.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let t0 = host::now();
            match Chart::parse(&json) {
                Ok(chart) => {
                    self.chart = Some(chart);
                    host::loaded(host::now() - t0, "");
                }
                Err(e) => {
                    self.chart = None;
                    host::loaded(0.0, &e);
                }
            }
            self.interaction = Interaction::new();
            self.revision += 1;
        }

        let origin = self.rect.map_or((0.0, 0.0), |r| (r.x, r.y));
        let input = ui.input();
        let at = input.pointer.map(|(x, y)| (x - origin.0, y - origin.1));
        let inside = at.filter(|&(x, y)| (0.0..WIDTH).contains(&x) && (0.0..HEIGHT).contains(&y));
        let (pressed, released, scroll) = (input.pressed, input.released, input.scroll);
        let mut changed = self.interaction.moved(inside);
        if let Some(at) = inside {
            if pressed {
                changed |= self.interaction.pressed(at);
            }
            if scroll != 0.0 {
                changed |= self.interaction.wheel(at, scroll);
            }
            if self.interaction.layout().clickable(at) {
                ui.set_cursor(CursorIcon::Pointer);
            }
        }
        if released {
            self.interaction.released();
        }
        if changed {
            self.revision += 1;
        }
        ui.custom_area(0, WIDTH, HEIGHT)
            .opaque()
            .pointer_moves()
            .revision(self.revision);
    }

    fn paint(&mut self, _tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        self.rect = Some(rect);
        frame.rect(rect, cpui::Color::hex(0xffffff));
        let Some(chart) = &self.chart else { return };
        let t0 = host::now();
        let layout = chart.render(frame, rect, FontKind::Ui, &self.interaction.view);
        host::painted(host::now() - t0);
        self.interaction.set_layout(layout);
        let zoom: Vec<String> = self
            .interaction
            .zoom_windows()
            .iter()
            .map(|[s, e]| format!("[{s},{e}]"))
            .collect();
        let toggled: Vec<String> =
            self.interaction.view.toggled.iter().map(|t| format!("{t:?}")).collect();
        *STATE.lock().unwrap_or_else(|e| e.into_inner()) = format!(
            "{{\"zoom\":[{}],\"toggled\":[{}]}}",
            zoom.join(","),
            toggled.join(",")
        );
    }
}

/// The chart's state as last painted: `{"zoom": [[start, end], …], "toggled": [names]}`, with
/// windows in percent, to compare with ECharts' `getOption().dataZoom`.
#[wasm_bindgen]
pub fn state() -> String {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
