//! The four benchmark scenes and the components page, shared by the browser build (lib.rs)
//! and the native app (main.rs). Each matches the shadcn/ui, shadcn-svelte and `ECharts` versions
//! in `bench/src`: the same rows from the same generator, the same layout and the same sizes.
//!
//! The host (`crate::host`) supplies the clock and tells the benchmark when an action has been
//! drawn: `__bench` in the browser, standard output natively.

use std::sync::{Mutex, OnceLock};

use cpui::{
    Align, App, BaseColor, ButtonVariant, Color, Font, FontSpec, Frame, IconName, Options, Rect,
    Sizing, Sort, SortDirection, Stroke, TableColumn, Theme, Ui, Waker,
};

use crate::host::{applied, mark, now};

/// Actions asked for, taken by the next frame.
static ACTIONS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static WAKER: OnceLock<Waker> = OnceLock::new();

/// Generates the data of `scene` with `rows` rows (or chart points) and runs it with `options`.
/// Returns at once in a browser.
pub fn run(scene: &str, rows: usize, options: Options) -> Result<(), cpui::Error> {
    let t0 = now();
    let bench = Bench::new(Scene::named(scene), rows);
    mark("dataMs", now() - t0);
    let mut options = options.theme(theme());
    options.fonts.ui.extend(fonts());
    cpui::run(options, bench)
}

/// The same two files the web pages load with @font-face.
fn fonts() -> [FontSpec; 2] {
    [
        FontSpec::Bytes(include_bytes!("../../../assets/fonts/Inter-Regular.ttf")),
        FontSpec::Bytes(include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf")),
    ]
}

/// The theme of the web pages: shadcn's neutral colors (`bench/src/index.css`), radii and control
/// heights.
pub fn theme() -> Theme {
    let base = Theme::light()
        .with_base_color(BaseColor::Neutral)
        .with_accent(Color::hex(0x171717));
    Theme {
        secondary: base.muted,
        danger: Color::hex(0xe7000b),
        ring: Color::hex(0xa1a1a1).alpha(0.5),
        radius_sm: 6.0,
        radius: 10.0,
        radius_lg: 14.0,
        // The nova style's small and large buttons.
        control_height_sm: 28.0,
        control_height_lg: 36.0,
        ..base
    }
}

/// Draws `scene` with `rows` rows into memory, `width` × `height` at 1×, with `theme` and
/// without transitions, and returns its pixels as RGBA, to compare with the web pages' shots.
#[cfg(not(target_arch = "wasm32"))]
pub fn snapshot(
    scene: &str,
    rows: usize,
    (width, height): (f32, f32),
    theme: Theme,
) -> Result<(u32, u32, Vec<u8>), cpui::Error> {
    let mut bench = Bench::new(Scene::named(scene), rows);
    let mut set = cpui::FontSet::default();
    set.ui.extend(fonts());
    let mut target = cpui::Offscreen::with_fonts(width, height, 1.0, &set)?;
    let mut ctx = cpui::Context::new(Theme {
        motion: 0.0,
        ..theme
    });
    // Layout settles over a few frames: measured sizes feed the next one.
    for _ in 0..4 {
        ctx.frame(&mut target, &mut bench);
    }
    let shot = target.snapshot();
    let rgba = shot
        .pixels
        .iter()
        .flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8, 0xff])
        .collect();
    Ok((shot.width, shot.height, rgba))
}

/// Asks for `name`: `sort`, `update:on`, `update:off`, `stream:on` or `stream:off`.
pub fn action(name: String) {
    ACTIONS.lock().unwrap_or_else(|e| e.into_inner()).push(name);
    if let Some(waker) = WAKER.get() {
        waker.wake();
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Scene {
    List,
    Table,
    Cards,
    Chart,
    /// One of each widget, to set beside the shadcn/ui component it is compared with.
    Components,
    /// The widgets the components scene leaves out, likewise.
    Controls,
    /// Navigation and grouping widgets, likewise.
    More,
}

impl Scene {
    fn named(name: &str) -> Scene {
        match name {
            "table" => Scene::Table,
            "cards" => Scene::Cards,
            "chart" => Scene::Chart,
            "components" => Scene::Components,
            "controls" => Scene::Controls,
            "more" => Scene::More,
            _ => Scene::List,
        }
    }
}

// --- Data: the same generator as `bench/src/data.js`. ---

const FIRST: [&str; 16] = [
    "Ava", "Ben", "Chloe", "Dan", "Ella", "Finn", "Grace", "Hugo", "Iris", "Jack", "Kira", "Leo",
    "Mia", "Noah", "Olive", "Paul",
];
const LAST: [&str; 16] = [
    "Adams", "Brown", "Clark", "Davis", "Evans", "Fisher", "Green", "Hall", "Irwin", "Jones",
    "King", "Lee", "Moore", "Nash", "Owens", "Price",
];
const STATUS: [&str; 4] = ["Active", "Paused", "Pending", "Failed"];
const ROW_SEED: u32 = 0x2545_F491;
const CHART_SEED: u32 = 0x9E37_79B9;

/// mulberry32, as in `data.js`.
fn next(state: &mut u32) -> u32 {
    *state = state.wrapping_add(0x6D2B_79F5);
    let mut t = *state;
    t = (t ^ (t >> 15)).wrapping_mul(t | 1);
    t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
    t ^ (t >> 14)
}

struct Row {
    id: u32,
    name: String,
    email: String,
    status: u8,
    amount: f64,
    progress: u8,
    enabled: bool,
}

fn rows(n: usize) -> Vec<Row> {
    let mut seed = ROW_SEED;
    (0..n)
        .map(|i| {
            let r = next(&mut seed);
            let (first, last) = (FIRST[(r % 16) as usize], LAST[((r >> 4) % 16) as usize]);
            let amount = f64::from(next(&mut seed) % 1_000_000) / 100.0;
            let id = i as u32 + 1;
            Row {
                id,
                name: format!("{first} {last}"),
                email: format!(
                    "{}.{}{id}@example.com",
                    first.to_lowercase(),
                    last.to_lowercase()
                ),
                status: ((r >> 8) % 4) as u8,
                amount,
                progress: ((r >> 12) % 100) as u8,
                enabled: (r >> 20) & 1 == 1,
            }
        })
        .collect()
}

/// A status badge as shadcn's pages show it (`statusVariant` in `bench/src/svelte/common.js`):
/// filled, secondary, outlined and destructive.
fn status_badge(ui: &mut Ui<'_>, status: u8) {
    let badge = ui.badge(STATUS[status as usize]);
    match status {
        0 => drop(badge.primary()),
        2 => drop(badge.outline()),
        3 => drop(badge.danger()),
        _ => drop(badge),
    }
}

// --- The app. ---

struct Bench {
    scene: Scene,
    rows: Vec<Row>,
    /// The table's row order.
    order: Vec<u32>,
    sort: Option<Sort>,
    /// The cards' filter, the filter `shown` was computed for, and the cards it shows.
    filter: String,
    filtered_for: Option<String>,
    shown: Vec<u32>,
    tick: u32,
    updating: bool,
    chart: Chart,
    streaming: bool,
    waker_set: bool,
    /// The components scene's two switches and filled input.
    gallery: (bool, bool, String),
    controls: Controls,
    more: More,
}

/// The values the "more" scene shows, as `bench/src/svelte/More.svelte` starts them.
struct More {
    path: Vec<&'static str>,
    page: usize,
}

/// The values the controls scene shows, as `bench/src/svelte/Controls.svelte` starts them.
struct Controls {
    terms: bool,
    news: bool,
    density: usize,
    volume: f64,
    tab: usize,
    bold: bool,
    italic: bool,
    align: Option<usize>,
    fruit: usize,
    message: String,
}

impl Bench {
    fn new(scene: Scene, n: usize) -> Bench {
        let (rows, chart) = match scene {
            Scene::Chart => (Vec::new(), Chart::new(n)),
            Scene::Components => (rows(6), Chart::new(0)),
            Scene::Controls | Scene::More => (Vec::new(), Chart::new(0)),
            _ => (rows(n), Chart::new(0)),
        };
        let order = (0..rows.len() as u32).collect();
        Bench {
            scene,
            rows,
            order,
            sort: None,
            filter: String::new(),
            filtered_for: None,
            shown: Vec::new(),
            tick: 0,
            updating: false,
            chart,
            streaming: false,
            waker_set: false,
            gallery: (true, false, "Ada Lovelace".to_owned()),
            controls: Controls {
                terms: true,
                news: false,
                density: 1,
                volume: 40.0,
                tab: 0,
                bold: true,
                italic: false,
                align: Some(0),
                fruit: 0,
                message: String::new(),
            },
            more: More {
                path: vec![
                    "Home",
                    "Documentation",
                    "Themes",
                    "GitHub",
                    "Components",
                    "Breadcrumb",
                ],
                page: 4,
            },
        }
    }

    /// Sorts the table from the original order, as `TanStack` Table does.
    fn resort(&mut self) {
        let rows = &self.rows;
        self.order.clear();
        self.order.extend(0..rows.len() as u32);
        if let Some(sort) = self.sort {
            self.order.sort_by(|&a, &b| {
                let (a, b) = (&rows[a as usize], &rows[b as usize]);
                sort.order(match sort.column {
                    0 => a.id.cmp(&b.id),
                    1 => a.name.cmp(&b.name),
                    2 => a.email.cmp(&b.email),
                    3 => STATUS[a.status as usize].cmp(STATUS[b.status as usize]),
                    _ => a.amount.total_cmp(&b.amount),
                })
            });
        }
    }

    /// Recomputes the shown cards when the filter changed, as `useMemo` does.
    fn refilter(&mut self) {
        if self.filtered_for.as_deref() == Some(self.filter.as_str()) {
            return;
        }
        let q = self.filter.trim().to_lowercase();
        self.shown.clear();
        for (i, r) in self.rows.iter().enumerate() {
            if q.is_empty()
                || format!("project {}", r.id).contains(&q)
                || r.name.to_lowercase().contains(&q)
            {
                self.shown.push(i as u32);
            }
        }
        self.filtered_for = Some(self.filter.clone());
    }

    fn header(&self, ui: &mut Ui<'_>) {
        let (title, detail) = match self.scene {
            Scene::List => ("Virtual list", format!("{} rows", self.rows.len())),
            Scene::Table => ("Data table", format!("{} rows", self.rows.len())),
            Scene::Cards => ("Projects", format!("{} cards", self.rows.len())),
            Scene::Chart => ("Line chart", format!("{} points", self.chart.ys.len())),
            Scene::Components => ("Components", "CPUI widgets".to_owned()),
            Scene::Controls => ("Controls", "CPUI widgets".to_owned()),
            Scene::More => ("More", "CPUI widgets".to_owned()),
        };
        ui.row().w_fill().h(48).px(16).gap(12).children(|ui| {
            ui.heading(title);
            ui.text(detail).muted();
        });
    }

    fn list(&mut self, ui: &mut Ui<'_>) {
        let rows = &self.rows;
        ui.list(rows.len()).row_height(32).fill().show(|ui, i| {
            let r = &rows[i];
            ui.row().fill().px(16).gap(16).children(|ui| {
                ui.text(r.id).muted().w(64);
                ui.text(&r.name).w(160).truncate();
                ui.text(&r.email).w_fill().truncate();
                status_badge(ui, r.status);
                ui.text(format_args!("${:.2}", r.amount)).w(96).text_align(Align::End);
            });
        });
    }

    fn table(&mut self, ui: &mut Ui<'_>) {
        let columns = [
            TableColumn::new("ID").w(80).sortable(),
            TableColumn::new("Name").w(180).sortable(),
            TableColumn::new("Email").w_fill().sortable(),
            TableColumn::new("Status").w(110).sortable(),
            TableColumn::new("Amount").w(120).align(Align::End).sortable(),
        ];
        let Bench {
            rows, order, sort, ..
        } = self;
        let table =
            ui.table(&columns, rows.len())
                .row_height(32)
                .h_fill()
                .sort(sort)
                .show(|row, i| {
                    let r = &rows[order[i] as usize];
                    row.text(r.id);
                    row.text(&r.name);
                    row.text(&r.email);
                    row.cell(|ui| status_badge(ui, r.status));
                    row.text(format_args!("${:.2}", r.amount));
                });
        if table.sort_changed() {
            self.resort();
        }
    }

    fn cards(&mut self, ui: &mut Ui<'_>) {
        ui.row().w_fill().px(16).py(8).gap(12).children(|ui| {
            ui.text_input(&mut self.filter)
                .placeholder("Filter projects…")
                .autofocus()
                .w(320);
            self.refilter();
            ui.text(format_args!("{} shown", self.shown.len())).muted();
        });
        let Bench {
            rows, shown, tick, ..
        } = self;
        let tick = *tick;
        ui.scroll().fill().p(16).gap(16).children(|ui| {
            for chunk in shown.chunks(3) {
                ui.row().w_fill().gap(16).children(|ui| {
                    for &i in chunk {
                        card(ui, &mut rows[i as usize], tick);
                    }
                    for _ in chunk.len()..3 {
                        ui.column().w_fill().children(|_| {});
                    }
                });
            }
        });
    }
}

impl Bench {
    /// One of each widget the scenes use, labeled with the shadcn/ui component it stands
    /// beside; `bench/src/shadcn/Components.jsx` is the same page in shadcn/ui.
    fn components(&mut self, ui: &mut Ui<'_>) {
        let Bench {
            rows,
            filter,
            gallery,
            ..
        } = self;
        ui.scroll().fill().px(16).py(8).gap(24).children(|ui| {
            section(ui, "Button", |ui| {
                ui.button("Primary").primary();
                ui.button("Secondary").variant(ButtonVariant::Secondary);
                ui.button("Outline").outline();
                ui.button("Ghost").ghost();
                ui.button("Danger").danger();
                ui.button("Small").primary().small();
            });
            section(ui, "Badge", |ui| {
                for status in 0..STATUS.len() as u8 {
                    status_badge(ui, status);
                }
            });
            section(ui, "Switch", |ui| {
                ui.switch(&mut gallery.0, "Enabled");
                ui.switch(&mut gallery.1, "Disabled");
            });
            section(ui, "Progress", |ui| {
                for value in [0.25, 0.6, 0.9] {
                    ui.progress(value).w(160);
                }
            });
            section(ui, "Input", |ui| {
                ui.text_input(filter).placeholder("Email").w(240);
                ui.text_input(&mut gallery.2).w(240);
            });
            section(ui, "Card", |ui| {
                ui.column().w(400).children(|ui| card(ui, &mut rows[0], 0));
            });
            section(ui, "Table", |ui| {
                // The page's column widths include the cells' 8 px on each side.
                let columns = [
                    TableColumn::new("ID").w(44),
                    TableColumn::new("Name").w(124),
                    TableColumn::new("Email").w_fill(),
                    TableColumn::new("Status").w(84),
                    TableColumn::new("Amount").w(84).align(Align::End),
                ];
                ui.column().w(720).children(|ui| {
                    // The rows, a 40 px header, its line and the frame.
                    ui.table(&columns, rows.len())
                        .row_height(32)
                        .h(32 * rows.len() as i32 + 43)
                        .show(|row, i| {
                            let r = &rows[i];
                            row.text(r.id);
                            row.text(&r.name);
                            row.text(&r.email);
                            row.cell(|ui| status_badge(ui, r.status));
                            row.text(format_args!("${:.2}", r.amount));
                        });
                });
            });
        });
    }
}

/// A project card, as `bench/src/svelte/Project.svelte` builds it from shadcn's card.
impl Bench {
    /// The widgets the components page leaves out; `bench/src/svelte/Controls.svelte` is the
    /// same page in shadcn-svelte.
    fn controls(&mut self, ui: &mut Ui<'_>) {
        let c = &mut self.controls;
        ui.scroll().fill().px(16).py(8).gap(24).children(|ui| {
            section(ui, "Checkbox", |ui| {
                ui.checkbox(&mut c.terms, "Accept terms");
                ui.checkbox(&mut c.news, "Subscribe");
            });
            section(ui, "Radio group", |ui| {
                for (i, option) in ["Default", "Comfortable", "Compact"].iter().enumerate() {
                    ui.radio(&mut c.density, i, option);
                }
            });
            section(ui, "Slider", |ui| {
                ui.slider(&mut c.volume, 0.0..=100.0).step(1.0).w(240);
            });
            section(ui, "Tabs", |ui| {
                ui.tabs(
                    &mut c.tab,
                    &[(0, "Account"), (1, "Password"), (2, "Settings")],
                );
            });
            section(ui, "Toggle", |ui| {
                ui.toggle(&mut c.bold, "Bold");
                ui.toggle(&mut c.italic, "Italic").outline();
                ui.toggle_group(&mut c.align).outline().children(|group| {
                    group.item(0, "Left");
                    group.item(1, "Center");
                    group.item(2, "Right");
                });
            });
            section(ui, "Select", |ui| {
                let fruits = [(0, "Apple"), (1, "Banana"), (2, "Cherry")];
                ui.select(&mut c.fruit, &fruits).w(192);
            });
            section(ui, "Textarea", |ui| {
                ui.textarea(&mut c.message).placeholder("Type your message here.").w(320);
            });
            section(ui, "Alert", |ui| {
                ui.column().w(400).children(|ui| {
                    let text = "You can add components to your app with the CLI.";
                    ui.alert(text).title("Heads up!");
                });
            });
            section(ui, "Avatar", |ui| {
                ui.avatar("Grace Hopper").small();
                ui.avatar("Ada Lovelace");
                ui.avatar("Katherine Johnson").large();
            });
            section(ui, "Kbd", |ui| {
                for key in ["Ctrl", "Shift", "K"] {
                    ui.kbd(key);
                }
            });
            section(ui, "Skeleton", |ui| {
                ui.skeleton().w(250).h(16);
                ui.skeleton().w(32).h(32).rounded_full();
            });
            section(ui, "Separator", |ui| {
                ui.column().w(240).children(|ui| ui.separator());
            });
            section(ui, "Accordion", |ui| {
                ui.column().w(400).children(|ui| {
                    ui.accordion().default_open(0).children(|a| {
                        a.item("Shipping").children(|ui| {
                            ui.text("Three to five working days.");
                        });
                        a.item("Returns").children(|ui| {
                            ui.text("Within 30 days.");
                        });
                    });
                });
            });
        });
    }
}

impl Bench {
    /// Navigation and grouping widgets; `bench/src/svelte/More.svelte` is the same page in
    /// shadcn-svelte.
    fn more(&mut self, ui: &mut Ui<'_>) {
        let m = &mut self.more;
        ui.scroll().fill().px(16).py(8).gap(24).children(|ui| {
            section(ui, "Breadcrumb", |ui| {
                ui.breadcrumb(&mut m.path).max(4);
            });
            section(ui, "Pagination", |ui| {
                ui.pagination(&mut m.page, 10);
            });
            section(ui, "Button group", |ui| {
                ui.button_group().children(|ui| {
                    ui.button("Archive").outline();
                    ui.button("Report").outline();
                    ui.button("Snooze").outline();
                });
                ui.button_group().children(|ui| {
                    ui.button("Copy");
                    ui.button_group_separator();
                    ui.button("Paste");
                });
            });
            section(ui, "Item", |ui| {
                ui.column().w(400).gap(16).children(|ui| {
                    ui.item("Basic Item")
                        .description("A simple item with title and description.")
                        .outline()
                        .children(|ui| {
                            ui.button("Action").outline().small();
                        });
                    let verified = ui.item("Your profile has been verified.");
                    verified.icon(IconName::Success).outline().children(|ui| {
                        ui.icon(IconName::ChevronRight).size(16);
                    });
                    ui.item("Muted Item").description("Half the muted color behind it.").muted();
                });
            });
        });
    }
}

/// A row of the components and controls pages: the label in a 120 px column, then the widgets.
fn section(ui: &mut Ui<'_>, label: &str, content: impl FnOnce(&mut Ui<'_>)) {
    ui.row().w_fill().gap(16).children(|ui| {
        ui.text(label).muted().w(120);
        ui.row().w_fill().gap(12).children(content);
    });
}

fn card(ui: &mut Ui<'_>, r: &mut Row, tick: u32) {
    ui.card().children(|ui| {
        ui.column().w_fill().gap(6).children(|ui| {
            ui.row().w_fill().gap(8).children(|ui| {
                ui.text(format_args!("Project {}", r.id)).text_size(18).font_medium();
                ui.spacer();
                status_badge(ui, r.status);
            });
            ui.text(format_args!("{} · {}", r.name, r.email)).muted().truncate();
        });
        ui.progress(f64::from((u32::from(r.progress) + tick) % 101) / 100.0).w_fill();
        ui.row().w_fill().gap(8).children(|ui| {
            ui.switch(&mut r.enabled, "Enabled");
            ui.spacer();
            ui.button("Open").primary().small();
        });
    });
}

impl App for Bench {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if !self.waker_set {
            let _ = WAKER.set(ui.waker());
            self.waker_set = true;
        }
        let actions = std::mem::take(&mut *ACTIONS.lock().unwrap_or_else(|e| e.into_inner()));
        for name in &actions {
            match name.as_str() {
                "sort" => {
                    self.sort = Some(match self.sort {
                        Some(Sort {
                            column: 4,
                            direction: SortDirection::Ascending,
                        }) => Sort::descending(4),
                        _ => Sort::ascending(4),
                    });
                    self.resort();
                }
                "update:on" => self.updating = true,
                "update:off" => self.updating = false,
                "stream:on" => self.streaming = true,
                "stream:off" => self.streaming = false,
                _ => {}
            }
        }
        if self.updating {
            self.tick = self.tick.wrapping_add(1);
        }
        if self.streaming {
            self.chart.advance();
        }

        self.header(ui);
        match self.scene {
            Scene::List => self.list(ui),
            Scene::Table => self.table(ui),
            Scene::Cards => self.cards(ui),
            Scene::Components => self.components(ui),
            Scene::Controls => self.controls(ui),
            Scene::More => self.more(ui),
            Scene::Chart => {
                ui.column().fill().p(16).children(|ui| {
                    ui.custom_area(0, Sizing::FILL, Sizing::FILL);
                });
            }
        }

        if self.updating || self.streaming {
            ui.request_repaint();
        }
        for name in &actions {
            applied(name);
        }
    }

    fn paint(&mut self, _tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        self.chart.paint(frame, rect);
    }
}

// --- The chart: drawn directly, as ECharts and Recharts draw theirs. ---

struct Chart {
    ys: Vec<f32>,
    /// The x of the first point.
    first: u64,
    y: f32,
    seed: u32,
    strokes: Vec<Stroke>,
}

impl Chart {
    fn new(n: usize) -> Chart {
        let mut chart = Chart {
            ys: Vec::with_capacity(n),
            first: 0,
            y: 0.0,
            seed: CHART_SEED,
            strokes: Vec::new(),
        };
        for _ in 0..n {
            let y = chart.step();
            chart.ys.push(y);
        }
        chart
    }

    /// The next point of the random walk.
    fn step(&mut self) -> f32 {
        self.y += ((next(&mut self.seed) % 2001) as f32 - 1000.0) / 1000.0;
        self.y
    }

    /// Drops the oldest 1% of the points and adds as many new ones.
    fn advance(&mut self) {
        let n = self.ys.len();
        if n == 0 {
            return;
        }
        let k = (n / 100).max(1);
        self.ys.copy_within(k.., 0);
        for i in n - k..n {
            self.ys[i] = self.step();
        }
        self.first += k as u64;
    }

    fn paint(&mut self, frame: &mut Frame<'_>, rect: Rect) {
        const LEFT: f32 = 56.0;
        const RIGHT: f32 = 24.0;
        const TOP: f32 = 16.0;
        const BOTTOM: f32 = 32.0;
        let grid = Color::hex(0xe4e4e7);
        let muted = Color::hex(0x71717a);
        let ink = Color::hex(0x2563eb);
        let font = Font::ui(12.0);

        frame.rect(rect, Color::hex(0xffffff));
        let plot = Rect::new(
            rect.x + LEFT,
            rect.y + TOP,
            rect.w - LEFT - RIGHT,
            rect.h - TOP - BOTTOM,
        );
        let n = self.ys.len();
        if n < 2 || plot.w <= 0.0 || plot.h <= 0.0 {
            return;
        }
        let (lo, hi) =
            self.ys.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &y| (lo.min(y), hi.max(y)));
        let (lo, hi, step) = nice(lo, hi);
        let y_of = |v: f32| plot.y + plot.h - (v - lo) / (hi - lo) * plot.h;

        let mut v = lo;
        while v <= hi + step * 0.5 {
            let y = y_of(v).round();
            frame.rect(Rect::new(plot.x, y, plot.w, 1.0), grid);
            frame.text(
                font,
                (rect.x + 8.0, y + 4.0),
                &format!("{v:.0}"),
                muted,
                rect,
            );
            v += step;
        }
        let (x0, x1) = (self.first as f32, (self.first + n as u64 - 1) as f32);
        let (lo_x, hi_x, step_x) = nice(x0, x1);
        let mut v = lo_x;
        while v <= hi_x + step_x * 0.5 {
            if v >= x0 && v <= x1 {
                let x = plot.x + (v - x0) / (x1 - x0) * plot.w;
                frame.text(
                    font,
                    (x - 12.0, plot.y + plot.h + 20.0),
                    &format!("{v:.0}"),
                    muted,
                    rect,
                );
            }
            v += step_x;
        }

        let dx = plot.w / (n - 1) as f32;
        self.strokes.clear();
        let mut prev = (plot.x, y_of(self.ys[0]));
        for (i, &y) in self.ys.iter().enumerate().skip(1) {
            let point = (plot.x + i as f32 * dx, y_of(y));
            self.strokes.push(Stroke::Line(prev.0, prev.1, point.0, point.1));
            prev = point;
        }
        frame.stroke(&self.strokes, 1.5, ink, plot);
    }
}

/// Rounds `lo..hi` out to about five steps of 1, 2 or 5 times a power of ten.
fn nice(lo: f32, hi: f32) -> (f32, f32, f32) {
    let span = (hi - lo).max(1e-6);
    let raw = span / 5.0;
    let power = 10f32.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|m| m * power)
        .find(|&s| s >= raw)
        .unwrap_or(10.0 * power);
    ((lo / step).floor() * step, (hi / step).ceil() * step, step)
}
