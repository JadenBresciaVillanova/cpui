//! Button groups: buttons joined into one control.

use std::fmt::Display;
use std::ops::Range;

use super::{Kind, Ui};
use crate::element::Content;
use crate::layout::Tree;
use crate::style::Style;

/// Buttons joined into one control, created by [`Ui::button_group`].
///
/// # Examples
///
/// ```
/// # cpui::doctest::show(move |ui| {
/// ui.button_group().vertical().children(|ui| {
///     ui.button("Up").outline();
///     ui.button("Down").outline();
/// });
/// # });
/// ```
#[must_use = "a button group is declared by `children`"]
pub struct ButtonGroup<'u, 'a> {
    ui: &'u mut Ui<'a>,
    vertical: bool,
    label: Option<Range<u32>>,
}

impl std::fmt::Debug for ButtonGroup<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ButtonGroup").finish_non_exhaustive()
    }
}

impl<'a> Ui<'a> {
    /// Buttons side by side as one control, as shadcn/ui's button group: only the outer corners
    /// are rounded, and outlined buttons share the line between them.
    ///
    /// Buttons, toggles and anything else declared directly in it join, each keeping its own
    /// look; [`Ui::button_group_separator`] draws a line between two that have no border.
    ///
    /// # Examples
    ///
    /// ```
    /// # use cpui::IconName;
    /// # cpui::doctest::show(move |ui| {
    /// ui.button_group().children(|ui| {
    ///     ui.button("Archive").outline();
    ///     ui.button("Report").outline();
    ///     ui.button("More").icon(IconName::More).icon_only().outline().tooltip("More");
    /// });
    /// # });
    /// ```
    pub fn button_group(&mut self) -> ButtonGroup<'_, 'a> {
        ButtonGroup {
            ui: self,
            vertical: false,
            label: None,
        }
    }

    /// A line between two buttons of a [button group](Ui::button_group) that have no border of
    /// their own, as between secondary buttons.
    ///
    /// # Examples
    ///
    /// ```
    /// # cpui::doctest::show(move |ui| {
    /// ui.button_group().children(|ui| {
    ///     ui.button("Copy");
    ///     ui.button_group_separator();
    ///     ui.button("Paste");
    /// });
    /// # });
    /// ```
    pub fn button_group_separator(&mut self) {
        self.next_id(Kind::Separator);
        let color = self.ctx.theme.border;
        let parent = self.ctx.tree.current();
        let across = self.ctx.tree.nodes.get(parent as usize);
        let vertical = across.is_some_and(|n| n.style.direction == crate::style::Direction::Column);
        let line = if vertical {
            Style::default().w_fill().h(1)
        } else {
            Style::default().w(1).h_fill()
        };
        self.leaf(line.bg(color), (0.0, 0.0), Content::Box);
    }
}

impl<'a> ButtonGroup<'_, 'a> {
    /// Stacks the buttons, rounding the top and bottom ones.
    ///
    /// # Examples
    ///
    /// ```
    /// # cpui::doctest::show(move |ui| {
    /// ui.button_group().vertical().children(|ui| {
    ///     ui.button("Zoom in").outline();
    ///     ui.button("Zoom out").outline();
    /// });
    /// # });
    /// ```
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }

    /// The group's name for assistive technology.
    ///
    /// # Examples
    ///
    /// ```
    /// # cpui::doctest::show(move |ui| {
    /// ui.button_group().aria_label("Text formatting").children(|ui| {
    ///     ui.button("Bold").outline();
    ///     ui.button("Italic").outline();
    /// });
    /// # });
    /// ```
    pub fn aria_label(mut self, text: impl Display) -> Self {
        self.label = Some(self.ui.push_text(text));
        self
    }

    /// Declares the buttons with `f`.
    ///
    /// # Examples
    ///
    /// ```
    /// # cpui::doctest::show(move |ui| {
    /// ui.button_group().children(|ui| {
    ///     ui.button("Day").outline();
    ///     ui.button("Week").outline();
    ///     ui.button("Month").outline();
    /// });
    /// # });
    /// ```
    pub fn children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> R {
        let ui = self.ui;
        let id = ui.next_id(Kind::Container);
        let style = if self.vertical {
            Style::column()
        } else {
            Style::row()
        };
        let node = ui.open(style.items_stretch(), Content::Box);
        let result = f(ui);
        ui.ctx.tree.close();
        join(&mut ui.ctx.tree, node, self.vertical);
        ui.describe(id, node, accesskit::Role::Group).label = self.label.unwrap_or_default();
        result
    }
}

/// Squares the inner corners of the children of `node`, laid out across or `vertical`, and lays
/// each bordered one over the border of a bordered one before it, so that the two share a line.
fn join(tree: &mut Tree, node: u32, vertical: bool) {
    let children = tree.in_flow_indices(node);
    let n = children.len();
    let mut bordered = false;
    for (k, &child) in children.iter().enumerate() {
        let style = &mut tree.nodes[child as usize].style;
        let corners = &mut style.radius;
        if k > 0 {
            if vertical {
                (corners.top_left, corners.top_right) = (0.0, 0.0);
            } else {
                (corners.top_left, corners.bottom_left) = (0.0, 0.0);
            }
        }
        if k + 1 < n {
            if vertical {
                (corners.bottom_left, corners.bottom_right) = (0.0, 0.0);
            } else {
                (corners.top_right, corners.bottom_right) = (0.0, 0.0);
            }
        }
        let border = style.border.map(|(width, _)| width);
        if let (true, Some(width)) = (bordered, border) {
            if vertical {
                style.margin.top -= width;
            } else {
                style.margin.left -= width;
            }
        }
        bordered = border.is_some();
    }
}
