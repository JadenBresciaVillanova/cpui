//! Breadcrumbs: the way to the current page, each step back along it a link.

use std::fmt::Display;
use std::ops::Range;

use cpui_render::Font;

use super::{Element, IconName, Kind, Response, Ui, Widget};
use crate::element::Content;
use crate::input::KeySet;
use crate::style::Style;

/// Breadcrumbs, declared with [`Ui::breadcrumb`].
///
/// # Examples
///
/// ```
/// # let mut path = vec!["Home", "Documents", "Taxes", "2026", "Receipts"];
/// # cpui::doctest::show(move |ui| {
/// ui.breadcrumb(&mut path).max(4);
/// # });
/// ```
#[derive(Debug)]
pub struct Breadcrumb<'v, T> {
    path: &'v mut Vec<T>,
    max: usize,
}

impl<'a> Ui<'a> {
    /// The steps of `path` in a row, the last being the page shown: each earlier step is a link
    /// back to it. Clicking one, or pressing Enter or Space on it, cuts `path` after it and reports
    /// a change.
    ///
    /// # Examples
    ///
    /// ```
    /// # let mut path = vec!["Home".to_string(), "Documents".into(), "Taxes".into()];
    /// # cpui::doctest::show(move |ui| {
    /// if ui.breadcrumb(&mut path).changed() {
    ///     // Show the folder `path` now ends with.
    /// }
    /// # });
    /// ```
    pub fn breadcrumb<'u, T: Display>(
        &'u mut self,
        path: &'u mut Vec<T>,
    ) -> Element<'u, 'a, Breadcrumb<'u, T>> {
        let max = usize::MAX;
        Element::new(self, Breadcrumb { path, max })
    }
}

impl<T: Display> Element<'_, '_, Breadcrumb<'_, T>> {
    /// Shows at most `max` steps, at least 3: the first, then an ellipsis for the ones after it,
    /// which lists them in a menu, then the last `max - 2`.
    ///
    /// # Examples
    ///
    /// ```
    /// # let mut path = vec!["Home", "Projects", "CPUI", "Source", "Widgets"];
    /// # cpui::doctest::show(move |ui| {
    /// // Home › … › Source › Widgets
    /// ui.breadcrumb(&mut path).max(4);
    /// # });
    /// ```
    pub fn max(self, max: usize) -> Self {
        self.with(|b| b.max = max.max(3))
    }
}

impl<T: Display> Widget for Breadcrumb<'_, T> {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        let Breadcrumb { path, max } = self;
        let id = ui.next_id(Kind::Container);
        let disabled = ui.disabled;
        let mut response = ui.respond(id);
        let t = ui.ctx.theme;
        // As shadcn/ui's: muted links 6 px from 14 px chevrons, wrapping when they run out of room.
        let style = Style::row().items_center().gap(t.spacing * 0.75).flex_wrap();
        let node = ui.open(style.dimmed(&t, disabled), Content::Box);
        let n = path.len();
        let hidden = if n > max { 1..n + 2 - max } else { 0..0 };
        let mut chosen = None;
        ui.nested(id, |ui| {
            for (i, step) in path.iter().enumerate() {
                if hidden.contains(&i) && i != hidden.start {
                    continue;
                }
                if i > 0 {
                    ui.icon_leaf(IconName::ChevronRight, 14.0, t.muted_foreground);
                }
                if i == hidden.start && !hidden.is_empty() {
                    let left_out = &path[hidden.clone()];
                    if let Some(j) = ellipsis(ui, left_out) {
                        chosen = Some(hidden.start + j);
                    }
                    continue;
                }
                let text = ui.push_text(step);
                if crumb(ui, text, i + 1 == n).clicked {
                    chosen = Some(i);
                }
            }
        });
        ui.ctx.tree.close();
        if let Some(i) = chosen.filter(|&i| i + 1 < n) {
            path.truncate(i + 1);
            response.changed = true;
        }
        let label = ui.push_text(ui.locale().breadcrumb);
        ui.describe(id, node, accesskit::Role::Navigation).label = label;
        response
    }
}

/// One step: a link back to it, or, the last, the page shown.
fn crumb(ui: &mut Ui<'_>, text: Range<u32>, page: bool) -> Response {
    let id = ui.next_id(Kind::Button);
    let disabled = ui.disabled;
    let mut response = ui.respond(id);
    let t = ui.ctx.theme;
    let font = Font::ui(t.font_size);
    if page {
        let node = ui.font_leaf(text.clone(), font, t.foreground);
        let access = ui.describe(id, node, accesskit::Role::Link);
        (access.label, access.disabled) = (text, true);
        access.current = Some(accesskit::AriaCurrent::Page);
        return response;
    }
    let (focused, ring) = ui.take_focus(id, KeySet::ACTIVATE);
    if ui.activated(focused) {
        response.activate();
    }
    let hover = ui.ctx.animate(id, 0, if response.hovered { 1.0 } else { 0.0 });
    if response.hovered && !disabled {
        ui.ctx.cursor = crate::CursorIcon::Pointer;
    }
    let color = t.muted_foreground.mix(t.foreground, hover);
    let style = Style::row().items_center().rounded(t.radius_sm);
    let node = ui.open(style.focus_ring(&t, ring), Content::Box);
    ui.interactive(id, node);
    ui.font_leaf(text.clone(), font, color);
    ui.ctx.tree.close();
    let access = ui.describe(id, node, accesskit::Role::Link);
    (access.label, access.disabled) = (text, disabled);
    response
}

/// The steps `left_out` as an ellipsis, which lists them in a menu. Returns the one chosen.
fn ellipsis<T: Display>(ui: &mut Ui<'_>, left_out: &[T]) -> Option<usize> {
    let id = ui.next_id(Kind::Button);
    let disabled = ui.disabled;
    let mut response = ui.respond(id);
    let (focused, ring) = ui.take_focus(id, KeySet::ACTIVATE);
    if ui.activated(focused) {
        response.activate();
    }
    let t = ui.ctx.theme;
    let hover = ui.ctx.animate(id, 0, if response.hovered { 1.0 } else { 0.0 });
    let color = t.muted_foreground.mix(t.foreground, hover);
    // As shadcn/ui's: a 16 px icon in a 20 px square.
    let style = Style::row().w(20).h(20).center().rounded(t.radius_sm);
    let node = ui.open(style.focus_ring(&t, ring), Content::Box);
    ui.interactive(id, node);
    ui.icon_leaf(IconName::More, 16.0, color);
    ui.ctx.tree.close();
    let label = ui.push_text(ui.locale().more);
    let access = ui.describe(id, node, accesskit::Role::Button);
    (access.label, access.disabled) = (label, disabled);
    let mut chosen = None;
    ui.dropdown_menu(&response).children(|ui| {
        for (i, step) in left_out.iter().enumerate() {
            if ui.menu_item(step).clicked() {
                chosen = Some(i);
            }
        }
    });
    chosen
}
