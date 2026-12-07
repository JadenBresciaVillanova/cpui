//! The CPUI side of the browser benchmark in `bench/`: the scenes in `scenes.rs`, started by the
//! page with [`start`] and driven with [`action`]. `main.rs` runs the same scenes natively.
//!
//! Empty outside the browser.
#![cfg(target_arch = "wasm32")]

mod scenes;

use wasm_bindgen::prelude::wasm_bindgen;

/// The page's clock, and `__bench` from bench/src/harness.js.
mod host {
    use wasm_bindgen::prelude::wasm_bindgen;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = performance)]
        pub fn now() -> f64;
        /// Tells the page that the action `name` took effect this frame.
        #[wasm_bindgen(js_namespace = __bench)]
        pub fn applied(name: &str);
        /// Records a timing, in milliseconds.
        #[wasm_bindgen(js_namespace = __bench)]
        pub fn mark(name: &str, ms: f64);
    }
}

/// Generates the data of `scene` with `rows` rows (or chart points) and starts the app in the
/// page's canvas `#cpui`.
#[wasm_bindgen]
pub fn start(scene: &str, rows: usize) {
    // Returns at once in a browser; errors go to the console.
    let _ = scenes::run(scene, rows, cpui::Options::new("CPUI bench"));
}

/// Asks for `name`: `sort`, `update:on`, `update:off`, `stream:on` or `stream:off`.
#[wasm_bindgen]
pub fn action(name: String) {
    scenes::action(name);
}
