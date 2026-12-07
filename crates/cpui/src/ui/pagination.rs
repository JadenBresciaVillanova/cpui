//! Pagination: links to the pages of something too long to show at once.

use std::any::Any;
use std::collections::BTreeSet;

use super::{ButtonVariant, Element, IconName, Kind, Response, Ui, Widget};
use crate::element::Content;
use crate::id::Id;
use crate::style::Style;

/// Page links, declared with [`Ui::pagination`].
///
/// # Examples
///
/// ```
/// # let mut page = 4;
/// # cpui::doctest::show(move |ui| {
/// ui.pagination(&mut page, 20).siblings(2);
/// # });
/// ```
#[derive(Debug)]
pub struct Pagination<'v> {
    page: &'v mut usize,
    pages: usize,
    siblings: usize,
}

impl<'a> Ui<'a> {
    /// Links to `pages` pages between Previous and Next, the one at `page` (counted from 0, and
    /// shown from 1) marked as the page shown. Clicking a link sets `page` and reports a change.
    ///
    /// The first and last pages always show, with the [`siblings`](Element::siblings) of the
    /// current one; an ellipsis stands for the pages between. While one of the links has focus,
    /// the arrow keys move it along them, and Home and End go to the ends.
    ///
    /// # Examples
    ///
    /// ```
    /// # let rows: Vec<u32> = (0..1000).collect();
    /// # let mut page = 0;
    /// # cpui::doctest::show(move |ui| {
    /// const PER_PAGE: usize = 50;
    /// let pages = rows.len().div_ceil(PER_PAGE);
    /// for row in rows.iter().skip(page * PER_PAGE).take(PER_PAGE) {
    ///     ui.text(row);
    /// }
    /// ui.pagination(&mut page, pages);
    /// # });
    /// ```
    pub fn pagination<'u>(
        &'u mut self,
        page: &'u mut usize,
        pages: usize,
    ) -> Element<'u, 'a, Pagination<'u>> {
        let siblings = 1;
        Element::new(
            self,
            Pagination {
                page,
                pages,
                siblings,
            },
        )
    }
}

impl Element<'_, '_, Pagination<'_>> {
    /// How many pages show on each side of the current one: 1 by default.
    ///
    /// # Examples
    ///
    /// ```
    /// # let mut page = 9;
    /// # cpui::doctest::show(move |ui| {
    /// // 1 … 8 9 10 11 12 … 40
    /// ui.pagination(&mut page, 40).siblings(2);
    /// # });
    /// ```
    pub fn siblings(self, count: usize) -> Self {
        self.with(|p| p.siblings = count)
    }
}

impl Widget for Pagination<'_> {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        let Pagination {
            page,
            pages,
            siblings,
        } = self;
        let id = ui.next_id(Kind::Container);
        let mut response = ui.respond(id);
        let t = ui.ctx.theme;
        let current = (*page).min(pages.saturating_sub(1));
        let key = id.with("roving");
        let last = match ui.ctx.locals.remove(&key) {
            Some((kept, _)) => kept.downcast::<Vec<Id>>().map(|v| *v).unwrap_or_default(),
            None => Vec::new(),
        };
        ui.roving_focus(&last, true);
        // As shadcn/ui's: ghost buttons 2 px apart, the current page's outlined.
        let node = ui.open(Style::row().items_center().gap(2), Content::Box);
        let locale = ui.locale();
        let mut links = Vec::new();
        let mut chosen = None;
        ui.nested(id, |ui| {
            let at_start = current == 0;
            let text = ui.push_text(locale.previous_page);
            let back = ui.button_from(text).ghost().icon(IconName::ChevronLeft);
            // shadcn/ui's arrows sit 6 px inside their border.
            let back = back.padding_x(7.0, t.spacing * 1.25 + 1.0);
            let back = back.disabled(at_start).response();
            if back.clicked {
                chosen = Some(current.saturating_sub(1));
            }
            if !at_start {
                links.push(back.id);
            }
            for item in page_items(current, pages, siblings) {
                let Some(p) = item else {
                    let side = t.control_height;
                    ui.open(Style::row().w(side).h(side).center(), Content::Box);
                    ui.icon_leaf(IconName::More, 16.0, t.foreground);
                    ui.ctx.tree.close();
                    continue;
                };
                let text = ui.push_text(p + 1);
                let active = p == current;
                let look = if active {
                    ButtonVariant::Outline
                } else {
                    ButtonVariant::Ghost
                };
                let link = ui.button_from(text).variant(look).square();
                let link = link.current_page(active).response();
                if link.clicked {
                    chosen = Some(p);
                }
                links.push(link.id);
            }
            let at_end = current + 1 >= pages;
            let text = ui.push_text(locale.next_page);
            let next = ui.button_from(text).ghost().icon_end(IconName::ChevronRight);
            let next = next.padding_x(t.spacing * 1.25 + 1.0, 7.0);
            let next = next.disabled(at_end).response();
            if next.clicked {
                chosen = Some(current + 1);
            }
            if !at_end {
                links.push(next.id);
            }
        });
        ui.ctx.tree.close();
        let frame = ui.ctx.frames;
        ui.ctx.locals.insert(key, (Box::new(links) as Box<dyn Any>, frame));
        if let Some(p) = chosen.filter(|&p| p != *page && p < pages) {
            *page = p;
            response.changed = true;
        }
        ui.describe(id, node, accesskit::Role::Navigation);
        response
    }
}

/// The pages to link to, from 0, with `None` for an ellipsis, chosen as bits-ui chooses them: the
/// first and the last, `siblings` on each side of `current`, and, near either end, the pages up to
/// it, so that no ellipsis stands for a single page there.
fn page_items(current: usize, pages: usize, siblings: usize) -> Vec<Option<usize>> {
    if pages == 0 {
        return Vec::new();
    }
    // Counted from 1, as in bits-ui.
    let (page, total) = (current + 1, pages);
    let mut shown = BTreeSet::from([1, total]);
    let first_with_siblings = 3 + siblings;
    let last_with_siblings = total.saturating_sub(2 + siblings);
    if first_with_siblings > last_with_siblings {
        shown.extend(2..total);
    } else if page < first_with_siblings {
        shown.extend(2..=first_with_siblings.min(total));
    } else if page > last_with_siblings {
        shown.extend(last_with_siblings.max(2)..total);
    } else {
        shown.extend(page.saturating_sub(siblings).max(2)..=(page + siblings).min(total));
    }
    let mut items = Vec::new();
    let mut last = 0;
    for p in shown {
        if p - last > 1 {
            items.push(None);
        }
        items.push(Some(p - 1));
        last = p;
    }
    items
}

#[cfg(test)]
mod tests {
    use super::page_items;

    /// Pages as shown, from 1, with 0 for an ellipsis.
    fn shown(current: usize, pages: usize, siblings: usize) -> Vec<usize> {
        let items = page_items(current, pages, siblings);
        items.into_iter().map(|p| p.map_or(0, |p| p + 1)).collect()
    }

    #[test]
    fn pages_are_chosen_as_bits_ui_chooses_them() {
        assert_eq!(shown(0, 10, 1), [1, 2, 3, 4, 0, 10]);
        assert_eq!(shown(4, 10, 1), [1, 0, 4, 5, 6, 0, 10]);
        assert_eq!(shown(9, 10, 1), [1, 0, 7, 8, 9, 10]);
        assert_eq!(shown(2, 5, 1), [1, 2, 3, 4, 5]);
        assert_eq!(shown(9, 40, 2), [1, 0, 8, 9, 10, 11, 12, 0, 40]);
        assert_eq!(shown(0, 1, 1), [1]);
        assert!(shown(0, 0, 1).is_empty());
    }
}
