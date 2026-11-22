//! The "Add a person" field under a task's or ticket's assignees: a name typed and Enter adds that person to the
//! workspace's people list (`Command::People`, tool `people_add`), so they can be ticked as an assignee.
// ponytail: a plain name field, my layout; inviting a real member is DR10 (accounts).

use eframe::egui;
use fc_core::Command;
use fc_core::people::{PeopleCommand, PersonAdd};

/// The field, with its draft kept in egui's memory under `id_salt`. Returns the command to run when the user
/// pressed Enter on a name.
pub fn add_field(ui: &mut egui::Ui, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Option<Command> {
    let id = ui.make_persistent_id(("fc-add-person", id_salt));
    let mut draft = ui.data(|data| data.get_temp::<String>(id)).unwrap_or_default();
    let field = egui::TextEdit::singleline(&mut draft).hint_text("Add a person…").desired_width(f32::INFINITY);
    let response = ui.add(field);
    let is_submitted = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    if is_submitted && !draft.trim().is_empty() {
        ui.data_mut(|data| data.remove::<String>(id));
        return Some(Command::People(PeopleCommand::Add(PersonAdd { name: draft.trim().to_owned() })));
    }
    ui.data_mut(|data| data.insert_temp(id, draft));
    None
}
