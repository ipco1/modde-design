//! Copying a whole project (DR1.5): its boards, items, colours, fonts and labels.
//!
//! Rules (spec, from Storyflow): a **duplicate** has no members or sharing (there are none locally), no comment cards
//! and no undo history (the journal isn't part of the workspace). An **import** from a project archive is the whole
//! project moving in, so it keeps its comment threads and brings the people its boards name (`people/remap.rs`),
//! with every reference to a person rewritten. Both reference the same asset files, which are named by their
//! content hash and shared by every project in the folder.
//!
//! Board ids and workspace-level ids (colours, fonts, labels, synced groups) are unique in the whole workspace, so
//! the copy gets fresh ones and every reference inside it is rewritten. Item and link ids are unique per board, so
//! they stay as they are. References buried in item kinds (a swatch's colour, a kanban ticket's labels, a project
//! colour in rich text) are rewritten on the board's JSON, so a kind added later is covered as long as it uses the
//! shared shapes: `ColorRef`, a `labels` list, a `synced` group, or the `project-<id>` colour word in Markdown.
//! Internal links in any text (`fc://board/<id>`, `fc://item/<board>/<item>`, `fc://page/<board>/<item>`) that point
//! inside the project are rewritten to the copy's boards. The boards that items name (board cards and shortcuts, frame
//! previews, linked components) are rewritten by `board_refs.rs`.

use crate::ids::{ColorId, FontId, LabelId, PersonId};
use crate::model::{Id, ItemKind};
use crate::people::{PersonResolver, remap_document};
use crate::workspace::{Board, BoardId, Workspace};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// How a project colour is written in rich text's Markdown (`ColorRef::parse`): `project-12`.
const PROJECT_COLOR_WORD: &str = "project-";
/// How rich text links to a board and to an item on a board (`fc://item/<board>/<item>`).
const BOARD_LINK_PREFIX: &str = "fc://board/";
const ITEM_LINK_PREFIX: &str = "fc://item/";
/// `fc://page/<board>/<item>`. The one-id form `fc://page/<item>` has no board in it and is left alone.
const PAGE_LINK_PREFIX: &str = "fc://page/";

/// The new id of every old id the copy rewrites, by kind of id.
/// Also used by `templates::place`, which rewrites a template's ids into the board it is applied to.
#[derive(Debug, Default)]
pub(crate) struct IdMap {
    pub(crate) boards: HashMap<u64, u64>,
    pub(crate) colors: HashMap<u64, u64>,
    pub(crate) fonts: HashMap<u64, u64>,
    pub(crate) labels: HashMap<u64, u64>,
    pub(crate) sync_groups: HashMap<u64, u64>,
}

/// Copies `project` and every board inside it as a new project named `name`, placed right after the original.
/// Returns the new project first, then its boards in tree order. The caller checks that `project` is a project.
pub(crate) fn duplicate_project(ws: &mut Workspace, project: BoardId, name: &str) -> Result<Vec<BoardId>, String> {
    duplicate_project_mapped(ws, project, name).map(|(boards, _)| boards)
}

/// [`duplicate_project`], also returning which new id every old id got (a branch keeps it to merge exactly, `branch.rs`).
pub(crate) fn duplicate_project_mapped(
    ws: &mut Workspace,
    project: BoardId,
    name: &str,
) -> Result<(Vec<BoardId>, IdMap), String> {
    let originals = subtree(ws, project);
    let ids = allocate_ids(ws, project, &originals);
    let mut copies = Vec::with_capacity(originals.len());
    for original in &originals {
        let Some(board) = ws.board(*original) else { continue };
        copies.push(copy_board(board, &ids, CopyKind::Duplicate)?);
    }
    let mut new_ids = Vec::with_capacity(copies.len());
    for mut copy in copies {
        if copy.parent.is_none() {
            copy.name = name.to_owned();
        }
        new_ids.push(copy.id);
        ws.boards.insert(copy.id, copy);
    }
    let Some(&new_project) = new_ids.first() else { return Err("the project has no boards".into()) };
    let index = ws.projects.iter().position(|p| *p == project).map_or(ws.projects.len(), |i| i + 1);
    ws.projects.insert(index, new_project);
    Ok((new_ids, ids))
}

/// `project` and every board below it, parents before children, each once (a corrupt file can't loop).
pub(crate) fn subtree(ws: &Workspace, project: BoardId) -> Vec<BoardId> {
    let mut seen = HashSet::from([project]);
    let mut order = vec![project];
    let mut next = 0;
    while let Some(&board) = order.get(next) {
        next += 1;
        for child in ws.children(board) {
            if seen.insert(child) {
                order.push(child);
            }
        }
    }
    order
}

/// Fresh ids for the boards, the project's colours, fonts and labels, and every synced group used inside.
fn allocate_ids(ws: &mut Workspace, project: BoardId, boards: &[BoardId]) -> IdMap {
    let (info, sync_groups) = ids_to_rewrite(ws, project, boards);
    allocate(ws, boards, &info, sync_groups)
}

/// What a copy of `project` (from `source`) gives new ids to, besides its boards: its info and its synced groups.
fn ids_to_rewrite(
    source: &Workspace,
    project: BoardId,
    boards: &[BoardId],
) -> (crate::project_info::ProjectInfo, HashSet<u64>) {
    let info = source.project_info(project).clone();
    let sync_groups: HashSet<u64> = boards
        .iter()
        .filter_map(|board| source.board(*board))
        .flat_map(|board| board.doc.items.iter().chain(&board.doc.tray.items))
        .filter_map(|item| item.synced.map(|group| group.0))
        .collect();
    (info, sync_groups)
}

/// New ids from `target` for every board, colour, font, label and synced group of the copy.
fn allocate(
    target: &mut Workspace,
    boards: &[BoardId],
    info: &crate::project_info::ProjectInfo,
    sync_groups: HashSet<u64>,
) -> IdMap {
    let mut ids = IdMap::default();
    for board in boards {
        ids.boards.insert(*board, target.alloc_id());
    }
    for color in &info.colors {
        ids.colors.insert(color.id.0, target.alloc_id());
    }
    for font in &info.fonts {
        ids.fonts.insert(font.id.0, target.alloc_id());
    }
    for label in &info.labels {
        ids.labels.insert(label.id.0, target.alloc_id());
    }
    // Sorted, so every replica that applies the same import hands out the same ids (code-style 8.2).
    let mut sync_groups: Vec<u64> = sync_groups.into_iter().collect();
    sync_groups.sort_unstable();
    for group in sync_groups {
        ids.sync_groups.insert(group, target.alloc_id());
    }
    ids
}

/// What a copy does with the comment threads and the people of the boards it copies.
enum CopyKind<'a, 'b> {
    /// "Duplicate project": comment cards are left out, and people stay as they are (same workspace).
    Duplicate,
    /// A project archive coming in: comment cards stay, and people are rewritten to the workspace's.
    Import(&'a mut PersonResolver<'b>),
}

/// What an import added.
pub(crate) struct Imported {
    /// The new project first, then its boards in tree order.
    pub(crate) boards: Vec<BoardId>,
    /// The people the import added to the workspace's list.
    pub(crate) people: Vec<PersonId>,
}

/// Copies `project` and its boards from another workspace (a project archive, DR14.4) into `ws` as a new last
/// project, with fresh ids, as [`duplicate_project`] does, but keeping the comment threads and bringing the people
/// the boards name (see [`CopyKind::Import`]). `source.people` is the archive's people list.
pub(crate) fn import_project(
    ws: &mut Workspace,
    source: &Workspace,
    project: BoardId,
    name: Option<&str>,
) -> Result<Imported, String> {
    let originals = subtree(source, project);
    let (info, sync_groups) = ids_to_rewrite(source, project, &originals);
    let ids = allocate(ws, &originals, &info, sync_groups);
    let mut people = PersonResolver::new(ws, &source.people);
    let mut copies = Vec::with_capacity(originals.len());
    for original in &originals {
        let Some(board) = source.board(*original) else { continue };
        copies.push(copy_board(board, &ids, CopyKind::Import(&mut people))?);
    }
    let added_people = people.into_added();
    let mut new_ids = Vec::with_capacity(copies.len());
    for mut copy in copies {
        if copy.parent.is_none()
            && let Some(name) = name
        {
            copy.name = name.to_owned();
        }
        new_ids.push(copy.id);
        ws.boards.insert(copy.id, copy);
    }
    let Some(&new_project) = new_ids.first() else { return Err("the archive has no boards".into()) };
    ws.projects.push(new_project);
    Ok(Imported { boards: new_ids, people: added_people })
}

/// A copy of one board with every id rewritten, and (for a duplicate) its comment cards removed.
fn copy_board(board: &Board, ids: &IdMap, kind: CopyKind) -> Result<Board, String> {
    let mut source = board.clone();
    if matches!(kind, CopyKind::Duplicate) {
        let comments: Vec<Id> = source
            .doc
            .items
            .iter()
            .filter(|item| matches!(item.kind, ItemKind::Comment(_)))
            .map(|item| item.id)
            .collect();
        source.doc.remove(&comments);
    }
    let mut json = serde_json::to_value(&source).map_err(|e| e.to_string())?;
    rewrite_references(&mut json, ids);
    let mut copy: Board = serde_json::from_value(json).map_err(|e| e.to_string())?;
    copy.id = new_id(&ids.boards, board.id);
    copy.parent = board.parent.map(|parent| new_id(&ids.boards, parent));
    copy.created = None;
    copy.changed = None;
    // A copy of a branch is a plain project: its link points at the original's boards.
    copy.branch = None;
    // Every board an item names (cards, shortcuts, Send to Draft previews, linked components), on the canvas and in
    // the tray. One exhaustive walk (`board_refs.rs`), so a new kind can't be left out.
    crate::board_refs::remap_document(&mut copy.doc, &ids.boards);
    if let Some(info) = &mut copy.project {
        info.colors.iter_mut().for_each(|color| color.id = ColorId(new_id(&ids.colors, color.id.0)));
        info.fonts.iter_mut().for_each(|font| font.id = FontId(new_id(&ids.fonts, font.id.0)));
        info.labels.iter_mut().for_each(|label| label.id = LabelId(new_id(&ids.labels, label.id.0)));
    }
    if let CopyKind::Import(people) = kind {
        remap_document(&mut copy.doc, people);
    }
    Ok(copy)
}

/// The copy's id for `old`, or `old` itself when the copy doesn't rewrite it (an id from another project).
fn new_id(map: &HashMap<u64, u64>, old: u64) -> u64 {
    map.get(&old).copied().unwrap_or(old)
}

/// Rewrites the ids that item kinds and settings point at: project colours (`{"type": "project", "color": 12}`, a
/// swatch's `color`, `project-12` in Markdown), fonts (a font card's `font`), labels (any `labels` list of ids) and
/// synced groups (`synced`).
pub(crate) fn rewrite_references(value: &mut Value, ids: &IdMap) {
    match value {
        Value::Object(fields) => {
            let is_project_color = fields.get("type").and_then(Value::as_str) == Some("project");
            for (key, child) in fields.iter_mut() {
                match key.as_str() {
                    "color" if is_project_color => rewrite_number(child, &ids.colors),
                    "labels" => rewrite_list(child, &ids.labels),
                    "synced" => rewrite_number(child, &ids.sync_groups),
                    "Swatch" => rewrite_field(child, "color", &ids.colors),
                    "Font" => rewrite_field(child, "font", &ids.fonts),
                    _ => {}
                }
                rewrite_references(child, ids);
            }
        }
        Value::Array(list) => list.iter_mut().for_each(|child| rewrite_references(child, ids)),
        Value::String(text) => {
            rewrite_color_words(text, &ids.colors);
            rewrite_board_links(text, &ids.boards);
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn rewrite_number(value: &mut Value, map: &HashMap<u64, u64>) {
    if let Some(new) = value.as_u64().and_then(|old| map.get(&old)) {
        *value = Value::from(*new);
    }
}

fn rewrite_list(value: &mut Value, map: &HashMap<u64, u64>) {
    if let Value::Array(list) = value {
        list.iter_mut().for_each(|entry| rewrite_number(entry, map));
    }
}

fn rewrite_field(value: &mut Value, field: &str, map: &HashMap<u64, u64>) {
    if let Some(child) = value.get_mut(field) {
        rewrite_number(child, map);
    }
}

/// Rewrites every whole word `project-<id>` whose id is in `colors` (rich text colour marks).
fn rewrite_color_words(text: &mut String, colors: &HashMap<u64, u64>) {
    rewrite_id_words(text, PROJECT_COLOR_WORD, colors);
}

/// Rewrites internal links to the copied boards (`fc://board/<id>`, `fc://item/<board>/<item>`), so a link inside
/// the copy opens the copy's board, not the original's. Links to boards of other projects stay as they are.
fn rewrite_board_links(text: &mut String, boards: &HashMap<u64, u64>) {
    rewrite_id_words(text, BOARD_LINK_PREFIX, boards);
    rewrite_id_words(text, ITEM_LINK_PREFIX, boards);
    rewrite_two_id_words(text, PAGE_LINK_PREFIX, boards);
}

/// [`rewrite_id_words`] for links with a board and an item (`<prefix><board>/<item>`): only the two-id form is
/// rewritten, since the one-id form's id is an item.
fn rewrite_two_id_words(text: &mut String, prefix: &str, boards: &HashMap<u64, u64>) {
    if boards.is_empty() || !text.contains(prefix) {
        return;
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find(prefix) {
        let after_prefix = &rest[start + prefix.len()..];
        let digits = after_prefix.bytes().take_while(u8::is_ascii_digit).count();
        let has_item = after_prefix[digits..].strip_prefix('/').is_some_and(|tail| tail.starts_with(|c: char| c.is_ascii_digit()));
        let is_word_start = rest[..start].chars().last().is_none_or(|c| !c.is_alphanumeric() && c != '-');
        let new = after_prefix[..digits].parse::<u64>().ok().filter(|_| has_item && is_word_start).and_then(|old| boards.get(&old));
        out.push_str(&rest[..start]);
        out.push_str(prefix);
        match new {
            Some(new) => out.push_str(&new.to_string()),
            None => out.push_str(&after_prefix[..digits]),
        }
        rest = &after_prefix[digits..];
    }
    out.push_str(rest);
    *text = out;
}

/// Rewrites every `<prefix><id>` that starts a word and whose id is in `map`. A prefix glued to a letter or a
/// dash before it, or an id followed by a letter, is left alone (`myproject-12`, `project-12x`).
fn rewrite_id_words(text: &mut String, prefix: &str, map: &HashMap<u64, u64>) {
    if map.is_empty() || !text.contains(prefix) {
        return;
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find(prefix) {
        out.push_str(&rest[..start]);
        let after_prefix = &rest[start + prefix.len()..];
        let digit_count = after_prefix.bytes().take_while(u8::is_ascii_digit).count();
        let word_len = prefix.len() + digit_count;
        let is_word_start = out.chars().last().is_none_or(|c| !c.is_alphanumeric() && c != '-');
        let is_word_end = after_prefix[digit_count..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        let old = after_prefix[..digit_count].parse::<u64>().ok().filter(|_| is_word_start && is_word_end);
        match old.and_then(|old| map.get(&old)) {
            Some(new) => {
                out.push_str(prefix);
                out.push_str(&new.to_string());
            }
            None => out.push_str(&rest[start..start + word_len]),
        }
        rest = &rest[start + word_len..];
    }
    out.push_str(rest);
    *text = out;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::{Color16, ColorRef};
    use crate::ids::SyncGroupId;
    use crate::kinds::{CommentThread, FontSample, Swatch};
    use crate::math::{V2, v2};
    use crate::project_info::{FontSource, Label, ProjectColor, ProjectFont};
    use crate::workspace::BoardKind;

    /// "Manor" with a child board "Cellar", one colour, one font, one label, a swatch, a font card, a labelled
    /// note with the colour in its text, two synced notes and a comment card.
    fn manor() -> (Workspace, BoardId, BoardId) {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let cellar = ws.add_child(project, "Cellar", BoardKind::Board, v2(400.0, 0.0)).unwrap();
        let color = ColorId(ws.alloc_id());
        let font = FontId(ws.alloc_id());
        let label = LabelId(ws.alloc_id());
        let group = SyncGroupId(ws.alloc_id());
        let info = ws.project_info_mut(project).unwrap();
        let blood = Color16::from_hex("#8a0303").unwrap();
        info.colors.push(ProjectColor { id: color, name: "Blood".into(), value: blood, is_in_palette: true });
        let inter = ProjectFont {
            id: font,
            family: "Inter".into(),
            source: FontSource::System,
            weights: vec![400],
            faces: Vec::new(),
        };
        info.fonts.push(inter);
        info.labels.push(Label { id: label, name: "Act I".into(), color: ColorRef::Project { color } });
        let doc = &mut ws.board_mut(cellar).unwrap().doc;
        let swatch = Swatch { color, format: Default::default(), style: Default::default() };
        doc.add_item(ItemKind::Swatch(swatch), V2::ZERO, v2(100.0, 100.0));
        doc.add_item(ItemKind::Font(FontSample { font, sample: String::new(), weights: Vec::new() }), V2::ZERO, v2(100.0, 100.0));
        let text = format!("{{color:project-{0}}} red, not project-{0}x or myproject-{0}", color.0);
        let note = doc.add_item(ItemKind::Note { text }, V2::ZERO, v2(100.0, 100.0));
        doc.item_mut(note).unwrap().labels.push(label);
        doc.item_mut(note).unwrap().synced = Some(group);
        let twin = doc.add_item(ItemKind::Note { text: "twin".into() }, V2::ZERO, v2(100.0, 100.0));
        doc.item_mut(twin).unwrap().synced = Some(group);
        doc.add_item(ItemKind::Comment(CommentThread::default()), V2::ZERO, v2(100.0, 100.0));
        (ws, project, cellar)
    }

    fn copy_of(ws: &mut Workspace, project: BoardId) -> Vec<BoardId> {
        duplicate_project(ws, project, "Manor copy").unwrap()
    }

    #[test]
    fn the_copy_is_a_new_project_after_the_original_with_fresh_board_ids() {
        let (mut ws, project, cellar) = manor();
        let other = ws.add_project("Lighthouse");
        let boards = copy_of(&mut ws, project);
        assert_eq!(ws.projects, vec![project, boards[0], other]);
        assert_eq!(ws.board(boards[0]).unwrap().name, "Manor copy");
        let child = ws.children(boards[0]);
        assert_eq!(child, vec![boards[1]], "the copy's card points at the copied board");
        assert_ne!(boards[1], cellar);
        assert_eq!(ws.board(boards[1]).unwrap().parent, Some(boards[0]));
        assert_eq!(ws.children(project), vec![cellar], "the original is untouched");
    }

    #[test]
    fn colours_fonts_labels_and_synced_groups_get_new_ids_everywhere_in_the_copy() {
        let (mut ws, project, cellar) = manor();
        let old_info = ws.project_info(project).clone();
        let boards = copy_of(&mut ws, project);
        let new_info = ws.project_info(boards[0]).clone();
        let (old_color, new_color) = (old_info.colors[0].id, new_info.colors[0].id);
        assert_ne!(old_color, new_color);
        assert_ne!(old_info.fonts[0].id, new_info.fonts[0].id);
        assert_ne!(old_info.labels[0].id, new_info.labels[0].id);
        assert_eq!(new_info.labels[0].color, ColorRef::Project { color: new_color });

        let copy = &ws.board(boards[1]).unwrap().doc;
        let original = &ws.board(cellar).unwrap().doc;
        assert!(matches!(&copy.items[0].kind, ItemKind::Swatch(swatch) if swatch.color == new_color));
        assert!(matches!(&copy.items[1].kind, ItemKind::Font(sample) if sample.font == new_info.fonts[0].id));
        let ItemKind::Note { text } = &copy.items[2].kind else { panic!("a note") };
        let old = old_color.0;
        let expected = format!("{{color:project-{}}} red, not project-{old}x or myproject-{old}", new_color.0);
        assert_eq!(text, &expected, "only whole colour words change");
        assert_eq!(copy.items[2].labels, vec![new_info.labels[0].id]);
        assert_eq!(copy.items[2].synced, copy.items[3].synced, "the copies stay synced with each other");
        assert_ne!(copy.items[2].synced, original.items[2].synced, "but not with the original");
    }

    #[test]
    fn the_copy_leaves_out_comment_cards() {
        let (mut ws, project, cellar) = manor();
        let boards = copy_of(&mut ws, project);
        let has_comment = |board: BoardId| {
            ws.board(board).unwrap().doc.items.iter().any(|item| matches!(item.kind, ItemKind::Comment(_)))
        };
        assert!(has_comment(cellar));
        assert!(!has_comment(boards[1]));
    }

    #[test]
    fn internal_links_to_the_copied_boards_point_at_the_copies() {
        let (mut ws, project, cellar) = manor();
        let other = ws.add_project("Lighthouse");
        let text = format!("[a](fc://board/{cellar}) [b](fc://item/{cellar}/7) [c](fc://board/{other})");
        let note = ws.board_mut(project).unwrap().doc.add_item(ItemKind::Note { text }, V2::ZERO, v2(100.0, 100.0));
        let boards = copy_of(&mut ws, project);
        let copied_cellar = boards[1];
        let ItemKind::Note { text } = &ws.board(boards[0]).unwrap().doc.item(note).unwrap().kind else { panic!() };
        let expected = format!(
            "[a](fc://board/{copied_cellar}) [b](fc://item/{copied_cellar}/7) [c](fc://board/{other})"
        );
        assert_eq!(text, &expected, "a link to another project's board is kept");
    }

    /// "Site": a Moodboard, a design space "Web" (card on the project's board) with a second page whose component
    /// mirrors one of Web's; on the Moodboard a shortcut, a Send to Draft preview and a tray shortcut to Web.
    fn site() -> (Workspace, BoardId, [BoardId; 3]) {
        use crate::components::{ComponentRole, Linked, MainComponent};
        use crate::kinds::{Frame, FramePreview};
        let mut ws = Workspace::default();
        let project = ws.add_project("Site");
        let mood = ws.add_child(project, "Moodboard", BoardKind::Board, v2(0.0, 0.0)).unwrap();
        let web = ws.add_child(project, "Web", BoardKind::Design, v2(400.0, 0.0)).unwrap();
        let page = ws.add_design_page(web, "Page 2");
        let frame = ws.board_mut(web).unwrap().doc.add_item(ItemKind::Frame(Frame::default()), V2::ZERO, v2(300.0, 200.0));
        let main = ws.board_mut(page).unwrap().doc.add_item(ItemKind::Frame(Frame::default()), V2::ZERO, v2(10.0, 10.0));
        let linked = Linked { page: web, source: frame, ids: Default::default() };
        let role = ComponentRole::Main(MainComponent { linked: Some(linked), ..Default::default() });
        ws.board_mut(page).unwrap().doc.item_mut(main).unwrap().component = Some(role);
        let doc = &mut ws.board_mut(mood).unwrap().doc;
        doc.add_item(ItemKind::BoardShortcut { board: web }, V2::ZERO, v2(100.0, 100.0));
        doc.add_item(ItemKind::FramePreview(FramePreview { board: web, frame }), V2::ZERO, v2(100.0, 100.0));
        let tray_card = doc.add_item(ItemKind::BoardShortcut { board: web }, V2::ZERO, v2(100.0, 100.0));
        let moved = doc.items.pop().unwrap();
        assert_eq!(moved.id, tray_card);
        doc.tray.items.push(moved);
        (ws, project, [mood, web, page])
    }

    /// Every board the items of `boards` name, by item.
    fn named(ws: &Workspace, boards: &[BoardId]) -> Vec<BoardId> {
        let items = |board: &BoardId| {
            let doc = &ws.board(*board).unwrap().doc;
            doc.items.iter().chain(&doc.tray.items).flat_map(crate::board_refs::named_boards).collect::<Vec<_>>()
        };
        boards.iter().flat_map(items).collect()
    }

    #[test]
    fn an_import_points_cards_shortcuts_previews_and_linked_components_at_the_new_boards() {
        let (source, project, [_, web, _]) = site();
        let mut ws = Workspace::default();
        ws.add_project("Other");
        let imported = import_project(&mut ws, &source, project, None).unwrap();
        let new_web = imported.boards.iter().copied().find(|id| ws.board(*id).unwrap().name == "Web").unwrap();
        assert_ne!(new_web, web);
        assert!(crate::board_refs::dangling(&ws).is_empty(), "{:?}", crate::board_refs::dangling(&ws));
        let mood = imported.boards.iter().copied().find(|id| ws.board(*id).unwrap().name == "Moodboard").unwrap();
        let page = imported.boards.iter().copied().find(|id| ws.board(*id).unwrap().name == "Page 2").unwrap();
        assert_eq!(named(&ws, &[mood]), vec![new_web, new_web, new_web], "shortcut, preview, tray shortcut");
        assert_eq!(named(&ws, &[page]), vec![new_web], "the linked component's page");
        let project_card = named(&ws, &[imported.boards[0]]);
        assert!(project_card.contains(&new_web) && project_card.contains(&mood), "the project's own cards: {project_card:?}");
    }

    #[test]
    fn a_duplicate_points_previews_and_linked_components_at_its_own_boards_not_the_original() {
        let (mut ws, project, originals) = site();
        let copies = duplicate_project(&mut ws, project, "Site copy").unwrap();
        assert!(crate::board_refs::dangling(&ws).is_empty());
        let named_by_copy = named(&ws, &copies);
        assert!(!named_by_copy.is_empty());
        assert!(
            named_by_copy.iter().all(|board| copies.contains(board)),
            "the copy names {named_by_copy:?}, which are not all its own boards {copies:?} (original: {originals:?})"
        );
    }

    #[test]
    fn a_link_to_a_page_with_a_board_and_an_item_follows_the_board_and_the_one_id_form_is_left() {
        let mut text = "fc://page/4/9 and fc://page/4 and fc://page/44/9 and xfc://page/4/9".to_owned();
        rewrite_board_links(&mut text, &HashMap::from([(4, 40)]));
        assert_eq!(text, "fc://page/40/9 and fc://page/4 and fc://page/44/9 and xfc://page/4/9");
    }
}
