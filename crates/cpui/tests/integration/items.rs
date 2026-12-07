//! Items and button groups.

use crate::common::Driver;
use cpui::accesskit::{NodeId, Role};
use cpui::{App, Key, Ui};

struct Group;

impl App for Group {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.button_group().aria_label("Mail").children(|ui| {
            ui.button("Archive").outline();
            ui.button("Report").outline();
            ui.button("Snooze").outline();
        });
        ui.button_group().vertical().children(|ui| {
            ui.button("Copy");
            ui.button_group_separator();
            ui.button("Paste");
        });
    }
}

#[test]
fn outlined_buttons_in_a_group_share_the_line_between_them() {
    let d = Driver::new(Group);
    d.node(Role::Group, "Mail");
    let bounds = |label| d.node(Role::Button, label).bounds().unwrap();
    let (archive, report, snooze) = (bounds("Archive"), bounds("Report"), bounds("Snooze"));
    assert_eq!(report.x0, archive.x1 - 1.0);
    assert_eq!(snooze.x0, report.x1 - 1.0);
    assert_eq!((archive.y0, archive.y1), (report.y0, report.y1));
    // Buttons without a border meet a separator instead.
    let (copy, paste) = (bounds("Copy"), bounds("Paste"));
    assert_eq!(paste.y0, copy.y1 + 1.0);
    assert_eq!((copy.x0, copy.x1), (paste.x0, paste.x1));
}

#[derive(Default)]
struct Items {
    opened: u32,
    invited: u32,
}

impl App for Items {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().w(300).gap(8).children(|ui| {
            ui.item("Notes").description("Plain, not a control");
            let inbox = ui.item("Inbox").description("3 unread").outline();
            self.opened += u32::from(inbox.clicked());
            ui.item("Ada Lovelace").children(|ui| {
                self.invited += u32::from(ui.button("Invite").small().clicked());
            });
        });
    }
}

fn focus<A: App>(d: &Driver<A>) -> NodeId {
    d.ctx.accessibility().focus
}

#[test]
fn an_item_asked_for_its_response_is_clicked_like_a_link() {
    let mut d = Driver::new(Items::default());
    let inbox = d.node(Role::Button, "Inbox");
    assert_eq!(inbox.description(), Some("3 unread"));
    d.click(Role::Button, "Inbox");
    assert_eq!(d.app.opened, 1);
    // The click took focus, so Enter opens it too.
    assert_eq!(focus(&d), d.id(Role::Button, "Inbox"));
    d.key(Key::Enter);
    assert_eq!(d.app.opened, 2);
    // Without a response asked for, an item is not a control.
    let controls = d.nodes().into_iter().filter(|(_, n)| n.role() == Role::Button);
    assert!(controls.into_iter().all(|(_, n)| n.label() != Some("Notes")));
}

#[test]
fn an_items_actions_sit_at_its_end_and_keep_their_clicks() {
    let mut d = Driver::new(Items::default());
    let invite = d.node(Role::Button, "Invite").bounds().unwrap();
    let inbox = d.node(Role::Button, "Inbox").bounds().unwrap();
    // 12 px inside the item's 1 px edge, on the right of a 300 px column.
    assert_eq!(invite.x1, inbox.x1 - 13.0);
    d.click(Role::Button, "Invite");
    assert_eq!((d.app.invited, d.app.opened), (1, 0));
}
