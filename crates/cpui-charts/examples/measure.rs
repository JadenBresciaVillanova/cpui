//! Prints text widths and metrics, to compare with the browser's `measureText`.
use cpui_render::{Color, Font, FontSet, FontSpec, FontStack, FontWeight, Renderer};

fn main() {
    let mut fonts = FontSet::default();
    let yahei = fonts.add(FontStack::proportional(vec![FontSpec::Name(
        "Microsoft YaHei".into(),
    )]));
    let mut r =
        Renderer::offscreen_with(10.0, 10.0, 1.0, Color::hex(0xffffff), &fonts).expect("fonts");
    let words: Vec<String> = std::env::args().skip(1).collect();
    r.draw(|f| {
        for w in &words {
            let a = f.measure(Font::new(yahei, 12.0), w);
            let b = f.measure(Font::new(yahei, 18.0).weight(FontWeight(700)), w);
            println!("{w:?}: {a} bold18 {b}");
        }
        let m = f.metrics(Font::new(yahei, 12.0));
        println!(
            "metrics 12: ascent {} descent {} x {} cap {}",
            m.ascent, m.descent, m.x_height, m.cap_height
        );
    });
}
