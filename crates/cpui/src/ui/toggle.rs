//! Toggle: a button that stays pressed.

use std::fmt::Display;
use std::ops::Range;

use cpui_render::{Font, FontWeight};

use super::{Element, IconName, Kind, Response, Size, Ui, Widget};
use crate::element::Content;
use crate::input::KeySet;
use crate::style::Style;

/// A toggle, declared with [`Ui::toggle`] and set up through [`Element`].
///
/// # Examples
///
/// ```
/// # use cpui::IconName;
/// # let mut starred = false;
/// # cpui::doctest::show(move |ui| {
/// ui.toggle(&mut starred, "Starred").icon(IconName::Star).outline();
/// # });
/// ```
#[derive(Debug)]
pub struct Toggle<'v> {
    pressed: &'v mut bool,
    text: Range<u32>,
    outline: bool,
    size: Size,
    icon: Option<IconName>,
    icon_only: bool,
}

impl<'a> Ui<'a> {
    /// A button that stays pressed: a click, Space or Enter flips `pressed`. For an option that
    /// applies at once and reads as a state of what is shown, such as bold text or a pinned
    /// panel; a [`switch`](Ui::switch) suits a setting, and [`tabs`](Ui::tabs) a choice of one.
    ///
    /// # Examples
    ///
    /// ```
    /// # let mut bold = false;
    /// # cpui::doctest::show(move |ui| {
    /// if ui.toggle(&mut bold, "Bold").changed() {
    ///     // Apply the style to the selection.
    /// }
    /// # });
    /// ```
    pub fn toggle<'u>(
        &'u mut self,
        pressed: &'u mut bool,
        text: impl Display,
    ) -> Element<'u, 'a, Toggle<'u>> {
        let text = self.push_text(text);
        let toggle = Toggle {
            pressed,
            text,
            outline: false,
            size: Size::Medium,
            icon: None,
            icon_only: false,
        };
        Element::new(self, toggle)
    }
}

impl Element<'_, '_, Toggle<'_>> {
    /// A border around it, for a toggle that stands alone.
    ///
    /// # Examples
    ///
    /// ```
    /// # let mut pinned = false;
    /// # cpui::doctest::show(move |ui| {
    /// ui.toggle(&mut pinned, "Pinned").outline();
    /// # });
    /// ```
    pub fn outline(self) -> Self {
        self.with(|t| t.outline = true)
    }

    /// The small size.
    ///
    /// # Examples
    ///
    /// ```
    /// # let mut wrap = true;
    /// # cpui::doctest::show(move |ui| {
    /// ui.toggle(&mut wrap, "Wrap lines").small();
    /// # });
    /// ```
    pub fn small(self) -> Self {
        self.with(|t| t.size = Size::Small)
    }

    /// The large size.
    ///
    /// # Examples
    ///
    /// ```
    /// # let mut wrap = true;
    /// # cpui::doctest::show(move |ui| {
    /// ui.toggle(&mut wrap, "Wrap lines").large();
    /// # });
    /// ```
    pub fn large(self) -> Self {
        self.with(|t| t.size = Size::Large)
    }

    /// The icon before the text.
    ///
    /// # Examples
    ///
    /// ```
    /// # use cpui::IconName;
    /// # let mut locked = false;
    /// # cpui::doctest::show(move |ui| {
    /// ui.toggle(&mut locked, "Locked").icon(IconName::Lock);
    /// # });
    /// ```
    pub fn icon(self, icon: IconName) -> Self {
        self.with(|t| t.icon = Some(icon))
    }

    /// Shows only the icon, in a square. The text still names the toggle to screen readers; add
    /// a [tooltip](Element::tooltip) for everyone else.
    ///
    /// # Examples
    ///
    /// ```
    /// # use cpui::IconName;
    /// # let mut starred = false;
    /// # cpui::doctest::show(move |ui| {
    /// ui.toggle(&mut starred, "Star").icon(IconName::Star).icon_only().tooltip("Star");
    /// # });
    /// ```
    pub fn icon_only(self) -> Self {
        self.with(|t| t.icon_only = true)
    }
}

impl Widget for Toggle<'_> {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        let face = Face {
            text: self.text,
            icon: self.icon,
            icon_only: self.icon_only,
            outline: self.outline,
            size: self.size,
            inside: false,
            ends: (false, false),
            tab_stop: true,
        };
        face.show(ui, |clicked| {
            *self.pressed ^= clicked;
            *self.pressed
        })
    }
}

/// How a toggle looks, alone or in a [group](Ui::toggle_group).
pub(super) struct Face {
    pub(super) text: Range<u32>,
    pub(super) icon: Option<IconName>,
    pub(super) icon_only: bool,
    pub(super) outline: bool,
    pub(super) size: Size,
    /// In a group: it fills the group's height, without a border of its own, and rounds only
    /// the corners at the group's ends.
    pub(super) inside: bool,
    /// In a group, whether it is the first and the last.
    pub(super) ends: (bool, bool),
    /// Takes a place in the Tab order; a group keeps one for all its toggles.
    pub(super) tab_stop: bool,
}

impl Face {
    /// Declares the toggle. `press` is told whether it was clicked or activated by a key, and
    /// returns whether it is pressed now. The response reports that as its change.
    pub(super) fn show(self, ui: &mut Ui<'_>, press: impl FnOnce(bool) -> bool) -> Response {
        let id = ui.next_id(Kind::Button);
        let disabled = ui.disabled;
        let mut response = ui.respond(id);
        let (focused, ring) = ui.take_focus(id, KeySet::ACTIVATE);
        response.changed = response.clicked || ui.activated(focused);
        let pressed = press(response.changed);
        let t = ui.ctx.theme;
        let on = ui.ctx.animate(id, 0, f32::from(pressed));
        let hover = ui.ctx.animate(id, 1, f32::from(response.hovered));
        // As shadcn/ui's: clear at rest, the muted fill under the pointer and while pressed, and
        // the text in the foreground color throughout.
        let background = t.muted.alpha(t.muted.a * hover.max(on));
        let color = t.foreground;
        let (height, font) = (self.size.height(&t), self.size.font(&t));
        let icon_only = self.icon_only && self.icon.is_some();
        debug_assert!(
            !icon_only || ui.tooltip_pending,
            "an icon-only toggle needs a tooltip"
        );
        // shadcn/ui's padding: 10 px, and 8 in a group.
        let px = match self.inside {
            true => t.spacing,
            false => self.size.padding(&t) * 10.0 / 14.0,
        };
        let mut style = Style::row().px(px).gap(t.spacing * 0.5).bg(background).center();
        style = match self.inside {
            true => {
                // The group's ends, inside its border if it has one.
                let r = if self.outline {
                    (t.radius - 1.0).max(0.0)
                } else {
                    t.radius
                };
                let style = style.h_fill();
                let style = if self.ends.0 {
                    style.rounded_l(r)
                } else {
                    style
                };
                if self.ends.1 {
                    style.rounded_r(r)
                } else {
                    style
                }
            }
            false => style.h(height).rounded(t.radius),
        };
        if icon_only {
            // A square, as high as a group leaves inside its border.
            let side = match self.inside && self.outline {
                true => height - 2.0,
                false => height,
            };
            style = style.w(side).p(0);
        }
        if self.outline && !self.inside {
            style = style.border(1, t.border);
        }
        style = style.focus_ring(&t, ring).dimmed(&t, disabled);
        let node = ui.open(style, Content::Box);
        match self.tab_stop {
            true => ui.interactive(id, node),
            false if !disabled => ui.ctx.widgets.push((id, node)),
            false => {}
        }
        if let Some(icon) = self.icon {
            ui.icon_leaf(icon, font + 2.0, color);
        }
        if !icon_only {
            let font = Font::ui(font).weight(FontWeight::MEDIUM);
            ui.font_leaf(self.text.clone(), font, color);
        }
        ui.ctx.tree.close();
        let access = ui.describe(id, node, accesskit::Role::Button);
        (access.label, access.toggled) = (self.text, Some(pressed));
        access.disabled = disabled;
        response
    }
}

/// Space between a group's border and its toggles, in logical pixels.
pub(super) const INSET: f32 = 3.0;
