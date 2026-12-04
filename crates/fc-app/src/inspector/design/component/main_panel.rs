//! The panels of a main component and a component set (kit `Props/ComponentMain` and `Props/ComponentSet`, C5.3 to
//! C5.8, C8.3): the name in violet with its header buttons, the description, how many instances use it across the
//! Design space, the variant properties of a set (with a default and a warning for repeated combinations) and the
//! component properties.
//!
//! Every edit is one `design_apply`: `variant_add`, `variant_set`, `variant_rename`, `component_properties`.

use super::super::{hint, section_with_actions};
use super::{Action, go_to_actions, linked_hint, properties, slots, title, variants};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::inspector::design::panel::titled_section;
use crate::widgets::panel::HeaderAction;
use crate::widgets::{self, MenuRowKind};
use eframe::egui;
use fc_core::components::{self, ComponentRole};
use fc_core::{Id, Item};

/// What the header buttons of a main or a set do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Header {
    SelectInstances,
    AddVariant,
    More,
}

/// "24 instances on 3 pages": every instance of the component (or of any variant of a set) on this page and on the
/// other pages of the Design space, and the pages that have one. Walks the pages' items once, only for the selected
/// component.
fn usage(app: &FrankApp, component: Id) -> (usize, usize) {
    let local = components::instances_of(&app.doc, component);
    let mut count = local.len();
    let mut pages = usize::from(!local.is_empty());
    let mains: Vec<Id> = match app.doc.item(component).and_then(components::role) {
        Some(ComponentRole::Set(_)) => app
            .doc
            .items
            .iter()
            .filter(|item| item.frame == Some(component) && components::is_main(item))
            .map(|item| item.id)
            .collect(),
        _ => vec![component],
    };
    let others = fc_core::design_pages::read(&app.ws, app.current).into_iter().flatten();
    for page in others.filter(|page| page.board != app.current) {
        let Some(board) = app.ws.board(page.board) else {
            continue;
        };
        // The other page holds a hidden copy of this main (a link back to this page); its instances follow the copy.
        let copies: Vec<Id> = board
            .doc
            .items
            .iter()
            .filter(|item| {
                components::linked(item).is_some_and(|link| link.page == app.current && mains.contains(&link.source))
            })
            .map(|item| item.id)
            .collect();
        if copies.is_empty() {
            continue;
        }
        let found = board
            .doc
            .items
            .iter()
            .filter_map(components::instance)
            .filter(|inner| copies.contains(&inner.main))
            .count();
        count += found;
        pages += usize::from(found > 0);
    }
    (count, pages)
}

fn usage_text(app: &FrankApp, component: Id) -> String {
    let (count, pages) = usage(app, component);
    let instances = if count == 1 { "instance" } else { "instances" };
    let page_word = if pages == 1 { "page" } else { "pages" };
    format!("{count} {instances} on {pages} {page_word}")
}

/// The panel of a main component.
pub(super) fn main_panel(
    app: &FrankApp,
    ui: &mut egui::Ui,
    item: &Item,
    (main, wants_focus): (&components::MainComponent, bool),
    out: &mut Vec<Action>,
) {
    let doc = &app.doc;
    let is_in_set = doc
        .item(item.id)
        .and_then(|found| found.frame)
        .and_then(|frame| doc.item(frame))
        .is_some_and(|holder| matches!(holder.component, Some(ComponentRole::Set(_))));
    let go_to_source = main
        .linked
        .as_ref()
        .map(|link| Action::OpenPage(link.page, link.source));
    let header: Vec<HeaderAction<'static>> = if go_to_source.is_some() {
        go_to_actions(true)
    } else {
        header_buttons(&[Header::More, Header::SelectInstances])
            .into_iter()
            .map(|(_, action)| action)
            .collect()
    };
    let usage = usage_text(app, item.id);
    titled_section(ui, title(&item.name), &header, |ui, responses| {
        match go_to_source {
            Some(go) => {
                linked_hint(ui);
                if responses[0].clicked() {
                    out.push(go);
                }
            }
            None => {
                if responses[1].clicked() {
                    out.push(Action::SelectInstances(item.id));
                }
                egui::Popup::menu(&responses[0])
                    .frame(widgets::overlay::menu_frame())
                    .width(200.0)
                    .show(|ui| {
                        if is_in_set && widgets::menu_row(ui, MenuRowKind::Default, None, "Add variant", "").clicked() {
                            out.push(Action::AddVariant(item.id));
                            ui.close();
                        }
                        if widgets::menu_row(ui, MenuRowKind::Default, None, "Copy as instance", "").clicked() {
                            out.push(Action::CopyAsInstance(item.id));
                            ui.close();
                        }
                    });
                slots::description_row(ui, item.id, main.description.as_deref(), out);
                variants::main_rows(ui, doc, item, (main, wants_focus), out);
            }
        }
        hint(ui, &usage);
    });
    if main.linked.is_none() {
        let definitions = components::definitions(doc, item.id);
        properties_section(ui, doc, item, &definitions, out);
    }
}

/// The panel of a component set.
pub(super) fn set_panel(
    app: &FrankApp,
    ui: &mut egui::Ui,
    item: &Item,
    set: &components::ComponentSet,
    out: &mut Vec<Action>,
) {
    let doc = &app.doc;
    let go_to_source = set.linked.as_ref().map(|link| Action::OpenPage(link.page, link.source));
    let header: Vec<HeaderAction<'static>> = if go_to_source.is_some() {
        go_to_actions(true)
    } else {
        header_buttons(&[Header::More, Header::AddVariant])
            .into_iter()
            .map(|(_, action)| action)
            .collect()
    };
    let usage = usage_text(app, item.id);
    let variant_count = doc
        .items
        .iter()
        .filter(|other| other.frame == Some(item.id) && components::is_main(other))
        .count();
    titled_section(ui, title(&item.name), &header, |ui, responses| {
        match go_to_source {
            Some(go) => {
                linked_hint(ui);
                if responses[0].clicked() {
                    out.push(go);
                }
            }
            None => {
                if responses[1].clicked() {
                    out.push(Action::AddVariant(item.id));
                }
                egui::Popup::menu(&responses[0])
                    .frame(widgets::overlay::menu_frame())
                    .width(200.0)
                    .show(|ui| {
                        if widgets::menu_row(ui, MenuRowKind::Default, None, "Select all instances", "").clicked() {
                            out.push(Action::SelectInstances(item.id));
                            ui.close();
                        }
                    });
                slots::description_row(ui, item.id, set.description.as_deref(), out);
                variants::default_row(ui, doc, item, out);
            }
        }
        hint(ui, &format!("{variant_count} variants · {usage}"));
    });
    if set.linked.is_none() {
        variants::variant_properties(doc, ui, item, out);
        properties_section(ui, doc, item, &set.properties, out);
    }
}

fn header_buttons(order: &[Header]) -> Vec<(Header, HeaderAction<'static>)> {
    order
        .iter()
        .map(|button| {
            let action = match button {
                Header::SelectInstances => HeaderAction::new(Icon::SelectionAll, "Select all instances"),
                Header::AddVariant => HeaderAction::new(Icon::Plus, "Add variant"),
                Header::More => HeaderAction::new(Icon::DotsThree, "More"),
            };
            (*button, action)
        })
        .collect()
}

/// The "Properties" section with its "+" (the form that adds one).
fn properties_section(
    ui: &mut egui::Ui,
    doc: &fc_core::Document,
    item: &Item,
    definitions: &[components::ComponentProperty],
    out: &mut Vec<Action>,
) {
    let flag = ui.make_persistent_id(("fc-adding-property", item.id));
    let is_adding: bool = ui.data(|data| data.get_temp(flag)).unwrap_or(false);
    let add = HeaderAction::new(Icon::Plus, "Add property").on(is_adding);
    section_with_actions(ui, "Properties", &[add], |ui, responses| {
        if responses[0].clicked() {
            ui.data_mut(|data| data.insert_temp(flag, !is_adding));
        }
        properties::editor(ui, doc, item, definitions, is_adding, out);
    });
}
