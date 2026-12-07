//! Widget catalog, one widget per row.

#[path = "common/catalog.rs"]
mod catalog;

#[cfg(target_arch = "wasm32")]
#[path = "../../../assets/fonts.rs"]
mod web_fonts;

use cpui::{Locale, Options};

fn main() -> Result<(), cpui::Error> {
    let options = Options::new("CPUI Catalog")
        .size(900, 760)
        .min_size(480, 320)
        .locale(Locale::zh_cn());
    // A browser has no system fonts.
    #[cfg(target_arch = "wasm32")]
    let options = options.fonts(web_fonts::set());
    cpui::run(options, catalog::Catalog::new())
}
