//! Cards: how each item kind looks and behaves on the canvas, one file per kind.
//!
//! The contract is the [`Card`] trait. [`card`] is the one dispatch place: it maps each `ItemKind` to its card.
//! Adding a kind means one new file here that implements `Card`, plus one arm in [`card`] (the match is
//! exhaustive, so a new `ItemKind` doesn't compile until it has one). Every method but `paint` has a default, so
//! a card only writes what it does differently: an inline editor, a double-click, the inspector's Content section.

mod audio;
mod board;
mod bookmark;
mod card_text;
mod comment;
mod drawing;
mod file;
mod font;
mod frame;
mod frame_preview;
mod free_wall;
mod group;
mod guide;
mod icon;
mod image_stack;
mod kanban;
mod map;
pub mod media;
mod media_panel;
mod note;
mod page;
mod path;
mod scene;
mod shapes;
mod swatch;
mod table;
mod text;
mod todo;
mod wall;
mod web;

pub use audio::{clock, source_of as audio_source};
pub use kanban::drop_ticket_cards;
pub use table::drop_page_on_table_row;
pub use wall::{MIN_WALL_WIDTH, is_wall_item, paint_drop_target as paint_wall_drop_slot};
pub use comment::{comment_on_words, comment_start};
pub(crate) use comment::{Target as CommentTarget, reaction_buttons as comment_reaction_buttons};
pub use comment::selection_section as comment_selection_section;
pub use free_wall::menu_section as free_wall_menu_section;
pub use page::word_label;
pub use todo::{due_label, initial, is_details_open, parse_due, parse_time, person_fill};
pub use guide::TITLE_PART as GUIDE_TITLE_PART;
pub use frame::title_rect as frame_title_rect;
/// An entry of a card's `ADD` slice.
pub use super::menu::AddEntry;

use super::{Field, Part};
use super::camera::Camera;
use super::editor::EditorSpec;
use super::paint::{self, Fonts, Geo};
use super::rich_card::{CardText, RichContext};
use crate::app::FrankApp;
use crate::media::MediaCache;
use crate::theme::color;
use eframe::egui::{self, Color32, Painter, Rect, Stroke};
use fc_core::{BoardId, Command, Document, Id, Item, ItemKind, Transform, V2, Workspace, command};
use std::collections::{HashMap, HashSet};

/// Each card file's context menu entries (its `ADD`), shown together as one menu section. A kind adds its entries
/// in its own file, so kinds built in parallel don't edit the same lines.
pub const ADD_ENTRIES: [&[super::menu::AddEntry]; 17] = [
    page::ADD,
    bookmark::ADD,
    map::ADD,
    file::ADD,
    image_stack::ADD,
    swatch::ADD,
    font::ADD,
    todo::ADD,
    table::ADD,
    kanban::ADD,
    drawing::ADD,
    comment::ADD,
    audio::ADD,
    guide::ADD,
    media::ADD,
    board::ADD,
    free_wall::ADD,
];

/// The card for an item kind.
pub fn card(kind: &ItemKind) -> &'static dyn Card {
    match kind {
        ItemKind::Note { .. } => &note::NoteCard,
        ItemKind::Scene { .. } => &scene::SceneCard,
        ItemKind::Text { .. } => &text::TextCard,
        ItemKind::Rect { .. } => &shapes::RectCard,
        ItemKind::Ellipse => &shapes::EllipseCard,
        ItemKind::Path { .. } => &path::PathCard,
        ItemKind::Media { .. } => &media::MediaCard,
        ItemKind::Wall { .. } => &wall::WallCard,
        ItemKind::BoardRef { .. } => &board::BoardCard,
        ItemKind::BoardShortcut { .. } => &board::BoardCard,
        ItemKind::Page(_) => &page::PageCard,
        ItemKind::Bookmark(_) => &bookmark::BookmarkCard,
        ItemKind::Map(_) => &map::MapCard,
        ItemKind::File(_) => &file::FileCard,
        ItemKind::ImageStack(_) => &image_stack::ImageStackCard,
        ItemKind::Swatch(_) => &swatch::SwatchCard,
        ItemKind::Font(_) => &font::FontCard,
        ItemKind::Todo(_) => &todo::TodoCard,
        ItemKind::Table(_) => &table::TableCard,
        ItemKind::Kanban(_) => &kanban::KanbanCard,
        ItemKind::Ticket(_) => &kanban::TicketCard,
        ItemKind::Drawing(_) => &drawing::DrawingCard,
        ItemKind::Comment(_) => &comment::CommentCard,
        ItemKind::Audio(_) => &audio::AudioCard,
        ItemKind::GuideStep(_) => &guide::GuideStepCard,
        ItemKind::Frame(_) => &frame::FrameCard,
        ItemKind::FreeWall(_) => &free_wall::FreeWallCard,
        ItemKind::Zone(_) => &free_wall::ZoneCard,
        ItemKind::Polygon(_) => &shapes::PolygonCard,
        ItemKind::Group(_) => &group::GroupCard,
        ItemKind::Icon(_) => &icon::IconCard,
        ItemKind::FramePreview(_) => &frame_preview::FramePreviewCard,
    }
}

/// Runs the card's own action (`Card::act`) for `item` on the board on screen: what its double-click does.
pub fn card_act(app: &mut crate::app::FrankApp, item: Id) {
    let Some(found) = app.doc.item(item) else { return };
    card(&found.kind).act(app, item);
}

/// How one item kind looks and behaves on the canvas and in the inspector.
///
/// Methods get the whole `Item` and match their own `ItemKind` variant out of it. A card asked about another
/// kind's item (a bug) does nothing.
pub trait Card {
    /// Paints the card. Returns the size the item should have when its content decides it (a note grows to fit its
    /// text, a media card takes the file's aspect ratio) and differs from the current size, else `None`.
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2>;

    /// Corner radius of the selection outline (world units).
    fn outline_radius(&self) -> f32 {
        0.0
    }

    /// What a double-click with the Select tool does. `local` is the clicked point from the card's top-left
    /// corner and `size` the card's size, both in world units.
    fn double_click(&self, _item: &Item, _local: V2, _size: V2) -> DoubleClick {
        DoubleClick::Nothing
    }

    /// The inline editor for `field` of a card of `size` (world units), or `None` when the card has no such field.
    fn editor(&self, _item: &Item, _field: Field, _size: V2) -> Option<EditorSpec> {
        None
    }

    /// Edits one part of the card in place (`Field::Part`, started by `DoubleClick::Edit`). The card shows its own
    /// widget inside `edit.card` (a `richtext::editor::RichEditor` for rich text, or a `TextEdit`) and pushes a
    /// command for each change. Returns the widget's response, so the canvas focuses it when editing starts and
    /// ends editing when it loses focus. `None` when the card has no such part, which ends editing.
    fn edit_part(&self, _ui: &mut egui::Ui, _edit: PartEdit<'_>) -> Option<egui::Response> {
        None
    }

    /// The card's rich text for `field` (DR6): where it sits in a card of `size` and the command that stores it.
    /// Clicks on its checkboxes and links, typing on the selected card and the inline rich-text editor all read it
    /// (`canvas/rich_card.rs`). `None` when the field isn't rich text.
    fn rich_text<'a>(&self, _item: &'a Item, _field: Field, _size: V2, _context: &RichContext) -> Option<CardText<'a>> {
        None
    }
    /// What `DoubleClick::Act` does: an action of the card's own that needs the app, such as picking a file for a
    /// placeholder or playing a sound.
    fn act(&self, _app: &mut crate::app::FrankApp, _item: Id) {}

    /// The kind created when a connect drag from this card ends on empty space (Storyflow branching).
    fn branch_kind(&self, _item: &Item) -> Option<ItemKind> {
        None
    }

    /// Resizing with a handle keeps the card's aspect ratio.
    fn keeps_aspect(&self) -> bool {
        false
    }

    /// The inspector shows a text colour for this card.
    fn has_text_color(&self) -> bool {
        false
    }

    /// The inspector shows W and H fields. Off for cards whose size follows their content.
    fn is_size_editable(&self) -> bool {
        true
    }

    /// The inspector's Content section. Widgets edit copies of the item's values and push a command for each
    /// change; the inspector dispatches them.
    fn inspector(&self, _ui: &mut egui::Ui, _item: &Item, _board: BoardId, _edits: &mut Vec<Command>) {}

    /// Pointer input on controls the card draws (a checkbox, a drag handle, a button), called right after `paint`
    /// for each card on screen. Rects given to `ui.interact` here sit above the canvas, so they take the click or
    /// the drag before the canvas selects or moves the card. Push a command per change into `paint.commands`.
    /// Keep it cheap: register controls only for the card under the pointer (or the one being dragged).
    fn interact(&self, _ui: &egui::Ui, _paint: &mut CardPaint<'_>, _view: &CardView<'_>) {}
    /// The inspector's Content section for cards that need more than the item: the project's colours or fonts,
    /// or a command whose result the next one needs (create a project font, then point the card at it). It may
    /// dispatch through `app` itself; `edits` are dispatched after it, as for [`Card::inspector`], which is what
    /// the default calls. `item` is a copy taken before this frame's edits.
    fn inspector_with_app(&self, ui: &mut egui::Ui, item: &Item, app: &mut FrankApp, edits: &mut Vec<Command>) {
        self.inspector(ui, item, app.current, edits);
    }
}

/// What a double-click on a card does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoubleClick {
    Nothing,
    /// Edit a text field inline.
    Edit(Field),
    /// Open the board the card shows.
    OpenBoard(BoardId),
    /// Open the card's web link in the browser (link and map cards).
    OpenLink,
    /// Add a note at the click point (inside a wall, it stacks there).
    AddNote,
    /// Open the item in the large image viewer (`image_viewer.rs`): an image, or an image stack's gallery.
    OpenViewer,
    /// Run the card's own action (`Card::act`).
    Act,
    /// Select another item and double-click it: a table row's page (DR5.14.6).
    OpenItem(Id),
}

/// One frame of editing a part of a card (`Card::edit_part`).
pub struct PartEdit<'a> {
    pub item: &'a Item,
    pub board: BoardId,
    pub part: Part,
    /// The card's box on screen (before rotation).
    pub card: Rect,
    /// Screen points per world unit (the zoom times the item's scale).
    pub scale: f32,
    /// The text being edited, kept between frames. Fill it from the part when `is_loaded` is false.
    pub buffer: &'a mut String,
    pub is_loaded: bool,
    /// Commands for this frame's changes. The canvas dispatches them after `edit_part` returns.
    pub commands: &'a mut Vec<Command>,
    /// For the project's labels, colours and people.
    pub ws: &'a Workspace,
    /// Set to move editing to another part of the same card from the next frame (Enter in a list goes to the new
    /// task). The canvas applies it after `commands`, so the part may be one those commands create.
    pub next_part: &'a mut Option<Part>,
    /// The board being shown (newer than its copy in `ws` while it is open).
    pub doc: &'a Document,
}

/// What every card can read and write while the frame paints items.
pub struct CardPaint<'a> {
    pub painter: &'a Painter,
    pub fonts: &'a Fonts,
    pub cam: Camera,
    /// The canvas rect on screen.
    pub rect: Rect,
    /// The board being shown.
    pub board: BoardId,
    pub ws: &'a Workspace,
    /// The shown board's content (`app.doc`; the copy in `ws` is stale while the board is open).
    pub doc: &'a Document,
    pub media: &'a mut MediaCache,
    /// Media cards already matched to their file's aspect ratio (board, item).
    pub sized_media: &'a mut HashSet<(BoardId, Id)>,
    /// Number of cards stacked in each wall.
    pub wall_counts: &'a HashMap<Id, usize>,
    pub selection: &'a [Id],
    pub hovered: Option<Id>,
    /// Set by a card that is still loading (it paints the flat `paint::skeleton()`), so the frame checks back.
    pub is_loading: bool,
    /// Link and map cards whose preview is being fetched (board, item); they show a skeleton.
    pub fetching: &'a HashSet<(BoardId, Id)>,
    /// Commands from the cards' controls this frame (`Card::interact`), dispatched after every card is painted.
    pub commands: Vec<Command>,
    /// How cards write dates (Settings › Language and region › Date format), read once per frame.
    pub date_format: fc_core::remote::DateFormat,
    /// Settings › Canvas › Helpers (the to-do card's suggested title and done-tasks bin), read once per frame.
    pub helpers: crate::prefs::Helpers,
}

/// One item to paint.
pub struct CardView<'a> {
    pub item: &'a Item,
    /// The item's transform at the current time (it may be animated).
    pub transform: &'a Transform,
    pub geo: &'a Geo,
    /// The field being edited inline; the card leaves it out so the editor shows instead.
    pub editing: Option<Field>,
    /// Paint the item's colours as stored, in either theme (a design space: a white frame stays white, as in the
    /// file it exports to). Otherwise they follow the theme (`paint::surface`, `paint::ink`).
    pub has_literal_colors: bool,
}

impl CardView<'_> {
    /// The item's fill as painted in the active theme (`paint::surface`: a palette colour's dark variant in dark
    /// mode), faded by the item's opacity.
    pub fn fill(&self) -> Color32 {
        color(self.themed(self.item.style.fill), self.geo.opacity)
    }

    /// The item's fill as painted, without opacity: what its text sits on.
    pub fn surface(&self) -> fc_core::Rgba {
        self.themed(self.item.style.fill)
    }

    /// The item's outline, scaled with the zoom.
    pub fn stroke(&self) -> Stroke {
        let style = &self.item.style;
        Stroke::new(style.stroke_width * self.geo.scale, color(self.themed(style.stroke), self.geo.opacity))
    }

    /// One stroke of the item's stack as painted: its own weight scaled with the zoom, its colour themed and faded
    /// by the item's opacity.
    pub fn stroke_of(&self, layer: fc_core::paint::StrokeLayer) -> Stroke {
        Stroke::new(layer.width * self.geo.scale, color(self.themed(layer.color), self.geo.opacity))
    }

    /// The item's text colour, readable on its fill in the active theme (`paint::ink`).
    pub fn text_color(&self) -> Color32 {
        if self.has_literal_colors {
            return color(self.item.style.text_color, self.geo.opacity);
        }
        color(paint::ink(self.item.style.text_color, self.surface()), self.geo.opacity)
    }

    /// A stored colour as painted: as it is with literal colours, else in the active theme.
    fn themed(&self, stored: fc_core::Rgba) -> fc_core::Rgba {
        if self.has_literal_colors { stored } else { paint::surface(stored) }
    }

    /// Secondary text (meta, counts) on the item's fill.
    pub fn meta_color(&self) -> Color32 {
        paint::ink_secondary(self.surface()).gamma_multiply(self.geo.opacity)
    }
}

/// An `ItemUpdate` for `item` with no fields set.
pub fn update(board: BoardId, item: Id) -> command::ItemUpdate {
    command::ItemUpdate { board, item, ..Default::default() }
}
