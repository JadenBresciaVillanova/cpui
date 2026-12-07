//! Items: one thing in a row, with an icon, a title, a description and actions.

use std::fmt::Display;
use std::ops::Range;

use super::{IconName, Kind, Response, Ui};
use crate::element::Content;
use crate::input::KeySet;
use crate::style::Style;

/// The look of an [`Item`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Look {
    #[default]
    Plain,
    Outline,
    Muted,
}

/// One thing in a row, created by [`Ui::item`]: declared when dropped, by
/// [`children`](Item::children) with actions, or, clickable, by [`response`](Item::response),
/// [`clicked`](Item::clicked) or [`children_with_response`](Item::children_with_response).
///
/// # Examples
///
/// ```
/// # use cpui::IconName;
/// # cpui::doctest::show(move |ui| {
/// ui.item("Two-factor authentication")
///     .icon(IconName::Lock)
///     .description("Verify it's you with a code from your phone.")
///     .muted();
/// # });
/// ```
pub struct Item<'u, 'a> {
    ui: &'u mut Ui<'a>,
    title: Range<u32>,
    description: Option<Range<u32>>,
    icon: Option<IconName>,
    look: Look,
    shown: bool,
}

impl std::fmt::Debug for Item<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Item").finish_non_exhaustive()
    }
}

impl<'a> Ui<'a> {
    /// One thing in a row, as shadcn/ui's item: an icon, a title, and a description under it, in
    /// the remaining width, then the actions [`children`](Item::children) declares.
    ///
    /// Asking for its [`response`](Item::response) makes it clickable, as a link: filled under
    /// the pointer, and taking focus, so that Enter or Space clicks it too.
    ///
    /// # Examples
    ///
    /// ```
    /// # use cpui::IconName;
    /// # cpui::doctest::show(move |ui| {
    /// ui.item("Basic item")
    ///     .description("A simple item with a title and a description.")
    ///     .outline()
    ///     .children(|ui| {
    ///         ui.button("Action").outline().small();
    ///     });
    /// if ui.item("Your profile has been verified.").icon(IconName::Success).outline().clicked() {
    ///     // Show the profile.
    /// }
    /// # });
    /// ```
    pub fn item(&mut self, title: impl Display) -> Item<'_, 'a> {
        let title = self.push_text(title);
        Item {
            ui: self,
            title,
            description: None,
            icon: None,
            look: Look::Plain,
            shown: false,
        }
    }
}

impl<'a> Item<'_, 'a> {
    /// Muted text under the title, up to two lines.
    ///
    /// # Examples
    ///
    /// ```
    /// # cpui::doctest::show(move |ui| {
    /// ui.item("Backups").description("Every night at 2:00, kept for 30 days.");
    /// # });
    /// ```
    pub fn description(mut self, text: impl Display) -> Self {
        self.description = Some(self.ui.push_text(text));
        self
    }

    /// An icon before the title.
    ///
    /// # Examples
    ///
    /// ```
    /// # use cpui::IconName;
    /// # cpui::doctest::show(move |ui| {
    /// ui.item("Notifications").icon(IconName::Bell);
    /// # });
    /// ```
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A border around it.
    ///
    /// # Examples
    ///
    /// ```
    /// # cpui::doctest::show(move |ui| {
    /// ui.item("Storage").description("12 GB of 50 GB used.").outline();
    /// # });
    /// ```
    pub fn outline(mut self) -> Self {
        self.look = Look::Outline;
        self
    }

    /// Half the muted color behind it.
    ///
    /// # Examples
    ///
    /// ```
    /// # cpui::doctest::show(move |ui| {
    /// ui.item("Storage").description("12 GB of 50 GB used.").muted();
    /// # });
    /// ```
    pub fn muted(mut self) -> Self {
        self.look = Look::Muted;
        self
    }

    /// Declares the item, with the actions declared by `f` at its end.
    ///
    /// # Examples
    ///
    /// ```
    /// # cpui::doctest::show(move |ui| {
    /// ui.item("Ada Lovelace").description("ada@example.com").children(|ui| {
    ///     ui.button("Invite").small();
    /// });
    /// # });
    /// ```
    pub fn children<R>(mut self, f: impl FnOnce(&mut Ui<'a>) -> R) -> R {
        self.build(f, true, false).0
    }

    /// Declares the item, clickable, with the actions declared by `f` at its end. A click on an
    /// action belongs to the action.
    ///
    /// # Examples
    ///
    /// ```
    /// # cpui::doctest::show(move |ui| {
    /// let (_, item) = ui.item("Inbox").children_with_response(|ui| {
    ///     ui.badge("3");
    /// });
    /// if item.clicked() {
    ///     // Open the inbox.
    /// }
    /// # });
    /// ```
    pub fn children_with_response<R>(mut self, f: impl FnOnce(&mut Ui<'a>) -> R) -> (R, Response) {
        self.build(f, true, true)
    }

    /// Declares the item, clickable, and returns its response.
    ///
    /// # Examples
    ///
    /// ```
    /// # cpui::doctest::show(move |ui| {
    /// let item = ui.item("Settings").outline().response();
    /// if item.hovered() {
    ///     // Preload the settings.
    /// }
    /// # });
    /// ```
    pub fn response(mut self) -> Response {
        self.build(|_| {}, false, true).1
    }

    /// Declares the item, clickable, and returns whether it was clicked, or Enter or Space was
    /// pressed on it.
    ///
    /// # Examples
    ///
    /// ```
    /// # cpui::doctest::show(move |ui| {
    /// if ui.item("Sign out").clicked() {
    ///     // Sign out.
    /// }
    /// # });
    /// ```
    pub fn clicked(self) -> bool {
        self.response().clicked
    }

    /// Without `actions`, no action area or its gap, and `f` is not called inside the item.
    fn build<R>(
        &mut self,
        f: impl FnOnce(&mut Ui<'a>) -> R,
        actions: bool,
        clickable: bool,
    ) -> (R, Response) {
        self.shown = true;
        let ui = &mut *self.ui;
        let id = ui.next_id(Kind::Container);
        let disabled = ui.disabled;
        let mut response = ui.respond(id);
        let t = ui.ctx.theme;
        let (mut ring, mut hover) = (0.0, 0.0);
        if clickable {
            let focused;
            (focused, ring) = ui.take_focus(id, KeySet::ACTIVATE);
            if ui.activated(focused) {
                response.activate();
            }
            hover = ui.ctx.animate(id, 0, if response.hovered { 1.0 } else { 0.0 });
            if response.hovered && !disabled {
                ui.ctx.cursor = crate::CursorIcon::Pointer;
            }
        }
        // As shadcn/ui's: 12 px across and 10 down inside a 1 px border, 10 px gaps, and the
        // muted color under the pointer when it is a link.
        let rest = match self.look {
            Look::Muted => t.muted.alpha(t.muted.a * 0.5),
            Look::Plain | Look::Outline => t.muted.alpha(0.0),
        };
        let fill = rest.mix(t.muted, hover);
        let mut style = Style::row().w_fill().items_center().gap(10).px(13).py(11);
        style = style.rounded(t.radius).bg(fill);
        if self.look == Look::Outline {
            style = style.border(1, t.border);
        }
        let node = ui.open(
            style.focus_ring(&t, ring).dimmed(&t, disabled),
            Content::Box,
        );
        if clickable {
            ui.interactive(id, node);
        }
        let described = self.description.is_some();
        if let Some(icon) = self.icon {
            // Beside a description, the icon lines up with the title.
            let media = Style::row().center();
            let media = if described {
                media.self_start().mt(2)
            } else {
                media
            };
            ui.open(media, Content::Box);
            ui.icon_leaf(icon, 16.0, t.foreground);
            ui.ctx.tree.close();
        }
        ui.open(Style::column().w_fill().gap(4), Content::Box);
        // As shadcn/ui's: title lines 1.375 times the text size, description lines 1.5 times.
        let line = t.font_size / t.text_scale;
        let title = ui.text_from(self.title.clone()).font_medium().truncate();
        title.line_height(line * 1.375);
        if let Some(text) = self.description.clone() {
            let description = ui.text_from(text).muted().line_clamp(2);
            description.line_height(line * 1.5);
        }
        ui.ctx.tree.close();
        let result = if actions {
            let row = Style::row().items_center().gap(t.spacing);
            let result = ui.container(row).children(f);
            ui.ctx.tree.close();
            result
        } else {
            ui.ctx.tree.close();
            f(ui)
        };
        if clickable {
            let access = ui.describe(id, node, accesskit::Role::Button);
            (access.label, access.disabled) = (self.title.clone(), disabled);
            access.description = self.description.clone().unwrap_or_default();
        }
        (result, response)
    }
}

impl Drop for Item<'_, '_> {
    fn drop(&mut self) {
        if !self.shown && !std::thread::panicking() {
            self.build(|_| {}, false, false);
        }
    }
}
