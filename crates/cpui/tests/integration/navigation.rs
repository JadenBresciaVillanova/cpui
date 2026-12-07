//! Breadcrumbs and pagination: links along a path and across pages.

use crate::common::Driver;
use cpui::accesskit::{AriaCurrent, NodeId, Role};
use cpui::{App, Key, Ui};

struct Path {
    path: Vec<&'static str>,
    max: usize,
    changes: u32,
}

impl Path {
    fn new(path: &[&'static str], max: usize) -> Path {
        let path = path.to_vec();
        Path {
            path,
            max,
            changes: 0,
        }
    }
}

impl App for Path {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let changed = ui.breadcrumb(&mut self.path).max(self.max).changed();
        self.changes += u32::from(changed);
    }
}

fn focus<A: App>(d: &Driver<A>) -> NodeId {
    d.ctx.accessibility().focus
}

#[test]
fn a_step_back_along_the_path_cuts_it_there() {
    let mut d = Driver::new(Path::new(&["Home", "Docs", "Guide"], usize::MAX));
    d.node(Role::Navigation, "Breadcrumb");
    // The last step is the page shown, not a link to follow.
    let page = d.node(Role::Link, "Guide");
    assert_eq!(page.aria_current(), Some(AriaCurrent::Page));
    assert!(page.is_disabled());
    d.click(Role::Link, "Guide");
    assert_eq!(d.app.path, ["Home", "Docs", "Guide"]);
    d.click(Role::Link, "Docs");
    assert_eq!(d.app.path, ["Home", "Docs"]);
    assert_eq!(
        d.node(Role::Link, "Docs").aria_current(),
        Some(AriaCurrent::Page)
    );
    assert_eq!(d.app.changes, 1);
}

#[test]
fn a_step_takes_focus_and_enter_follows_it() {
    let mut d = Driver::new(Path::new(&["Home", "Docs", "Guide"], usize::MAX));
    d.key(Key::Tab);
    assert_eq!(focus(&d), d.id(Role::Link, "Home"));
    d.key(Key::Enter);
    assert_eq!(d.app.path, ["Home"]);
}

#[test]
fn a_long_path_leaves_out_the_middle_and_lists_it_in_a_menu() {
    let steps = [
        "Home",
        "Documentation",
        "Themes",
        "Components",
        "Breadcrumb",
    ];
    let mut d = Driver::new(Path::new(&steps, 4));
    let links: Vec<String> = (d.nodes().into_iter())
        .filter(|(_, n)| n.role() == Role::Link)
        .filter_map(|(_, n)| n.label().map(str::to_owned))
        .collect();
    assert_eq!(links, ["Home", "Components", "Breadcrumb"]);
    d.click(Role::Button, "More");
    d.click(Role::MenuItem, "Themes");
    assert_eq!(d.app.path, ["Home", "Documentation", "Themes"]);
    assert_eq!(d.app.changes, 1);
}

struct Pages {
    page: usize,
    pages: usize,
    changes: u32,
}

impl App for Pages {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let changed = ui.pagination(&mut self.page, self.pages).changed();
        self.changes += u32::from(changed);
    }
}

/// The page links shown, with "…" for an ellipsis, which is not described.
fn links(d: &Driver<Pages>) -> Vec<String> {
    let nodes = d.nodes().into_iter().filter(|(_, n)| n.role() == Role::Button);
    nodes.filter_map(|(_, n)| n.label().map(str::to_owned)).collect()
}

#[test]
fn the_links_mark_the_page_shown_and_move_to_others() {
    let mut d = Driver::with_size(
        Pages {
            page: 0,
            pages: 10,
            changes: 0,
        },
        600.0,
        200.0,
    );
    assert_eq!(links(&d), ["Previous", "1", "2", "3", "4", "10", "Next"]);
    assert_eq!(
        d.node(Role::Button, "1").aria_current(),
        Some(AriaCurrent::Page)
    );
    assert_eq!(d.node(Role::Button, "2").aria_current(), None);
    assert!(d.node(Role::Button, "Previous").is_disabled());
    d.click(Role::Button, "Next");
    assert_eq!(d.app.page, 1);
    d.click(Role::Button, "4");
    assert_eq!(d.app.page, 3);
    assert_eq!(links(&d), ["Previous", "1", "3", "4", "5", "10", "Next"]);
    d.click(Role::Button, "10");
    assert_eq!(d.app.page, 9);
    assert!(d.node(Role::Button, "Next").is_disabled());
    // The page shown is no change.
    d.click(Role::Button, "10");
    assert_eq!(d.app.changes, 3);
}

#[test]
fn arrows_move_focus_along_the_links() {
    let pages = Pages {
        page: 4,
        pages: 10,
        changes: 0,
    };
    let mut d = Driver::with_size(pages, 600.0, 200.0);
    d.click(Role::Button, "5");
    assert_eq!(focus(&d), d.id(Role::Button, "5"));
    d.key(Key::Right);
    assert_eq!(focus(&d), d.id(Role::Button, "6"));
    d.key(Key::Home);
    assert_eq!(focus(&d), d.id(Role::Button, "Previous"));
    d.key(Key::End);
    assert_eq!(focus(&d), d.id(Role::Button, "Next"));
    // Focus only: the page stays until a link is followed.
    assert_eq!(d.app.page, 4);
    d.key(Key::Enter);
    assert_eq!(d.app.page, 5);
}
