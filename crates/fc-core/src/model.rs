//! Document model shared by every "organ" of the Frankenstein:
//! board notes (Milanote), story scenes + links (Storyflow),
//! vector shapes (Pen) and keyframes (Motion) all live on one canvas.
//!
//! An [`Item`] has the fields every kind shares (spec §1.2) and an [`ItemKind`] with the fields of
//! its kind (DR5). Kinds with their own data and commands live in `kinds/<kind>.rs`.

use crate::assets::{AssetId, MediaKind};
use crate::author::Stamp;
use crate::ids::{LabelId, PersonId, SyncGroupId};
use crate::kinds::{
    Attachment, Audio, Bookmark, CommentThread, Drawing, FontSample, ImageEdits, ImageStack, Kanban, Page, Place,
    Swatch, Table, TodoList,
};
use crate::math::{Aabb, V2, cubic_bezier, v2};
use crate::motion::{Prop, Timeline};
use serde::{Deserialize, Serialize};

pub use crate::link::Link;

pub type Id = u64;

/// Version 2 moved media captions to every item and made link ends objects; version 3 made note and text label
/// text Markdown; version 4 moved an image's credit to the item's `origin`; version 5 stores each item's frame
/// (`Item::frame`) instead of working it out from geometry (see `migrate.rs`); version 6 adds Motion (compositions,
/// their output settings and render queue, frame preview cards). A build refuses a file newer than its own version
/// instead of opening it and dropping what it doesn't know on the next save.
pub const FILE_VERSION: u32 = 8;

/// The body text size of a note nobody resized the text of (world units); `Item::font_size` is `None` at it.
pub const NOTE_FONT_SIZE: f32 = 14.0;
/// The sizes a note's text can have (world units): below the first nobody reads it, above the second one word fills
/// the card.
pub const MIN_NOTE_FONT_SIZE: f32 = 8.0;
pub const MAX_NOTE_FONT_SIZE: f32 = 96.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Rgba(pub [u8; 4]);

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Rgba([r, g, b, 255])
    }
    pub const TRANSPARENT: Rgba = Rgba([0, 0, 0, 0]);
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Transform {
    /// Center of the item in world space.
    pub pos: V2,
    /// Unscaled size of the item's local box.
    pub size: V2,
    /// Radians, clockwise on screen (y points down).
    pub rotation: f32,
    pub scale: f32,
    pub opacity: f32,
}

impl Transform {
    pub fn new(pos: V2, size: V2) -> Self {
        Transform { pos, size, rotation: 0.0, scale: 1.0, opacity: 1.0 }
    }

    pub fn local_to_world(&self, p: V2) -> V2 {
        self.pos + (p * self.scale).rotate(self.rotation)
    }

    pub fn world_to_local(&self, p: V2) -> V2 {
        (p - self.pos).rotate(-self.rotation) / self.scale.max(1e-4)
    }

    /// The four corners of the item box in world space (tl, tr, br, bl).
    pub fn corners(&self) -> [V2; 4] {
        let h = self.size * 0.5;
        [v2(-h.x, -h.y), v2(h.x, -h.y), v2(h.x, h.y), v2(-h.x, h.y)].map(|c| self.local_to_world(c))
    }

    pub fn aabb(&self) -> Aabb {
        let c = self.corners();
        let mut bb = Aabb::from_points(c[0], c[1]);
        for p in &c[2..] {
            bb.min = bb.min.min(*p);
            bb.max = bb.max.max(*p);
        }
        bb
    }

    pub fn get(&self, prop: Prop) -> f32 {
        match prop {
            Prop::X => self.pos.x,
            Prop::Y => self.pos.y,
            Prop::Rotation => self.rotation,
            Prop::Scale => self.scale,
            Prop::Opacity => self.opacity,
        }
    }

    pub fn set(&mut self, prop: Prop, value: f32) {
        match prop {
            Prop::X => self.pos.x = value,
            Prop::Y => self.pos.y = value,
            Prop::Rotation => self.rotation = value,
            Prop::Scale => self.scale = value.max(0.01),
            Prop::Opacity => self.opacity = value.clamp(0.0, 1.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Style {
    pub fill: Rgba,
    pub stroke: Rgba,
    pub stroke_width: f32,
    pub text_color: Rgba,
}

/// A path anchor. `handle` is the outgoing bezier handle relative to `p`;
/// the incoming handle mirrors it (smooth point). Zero handle = corner point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PathPoint {
    pub p: V2,
    pub handle: V2,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum ItemKind {
    /// Milanote-style sticky card. `text` is rich text as Markdown (DR6).
    Note { text: String },
    /// Storyflow node: a scene with outgoing choices (links).
    Scene { title: String, body: String },
    /// Free text label (Pen). `text` is rich text as Markdown (DR6).
    Text { text: String, font_size: f32 },
    /// Pen shapes.
    Rect { radius: f32 },
    Ellipse,
    Path { points: Vec<PathPoint>, closed: bool },
    /// Mood board: an image, animated GIF or video stored in the project's asset folder.
    /// Its caption is the item's `caption`.
    Media { asset: AssetId, media: MediaKind },
    /// Mood board: a titled column that stacks the cards whose `parent` is this wall (Milanote column / Storyflow wall).
    Wall { title: String },
    /// Mood board: a card that opens a nested board or folder.
    BoardRef { board: Id },
    /// A card that points at a board that lives somewhere else (DR2.4). It opens that board and shows its name,
    /// icon and summary; it reads as broken once the board is deleted. Unlike `BoardRef`, it doesn't make the board
    /// a child of this one.
    BoardShortcut { board: Id },
    /// Long text shown as a compact card and edited in a large editor (spec "Document", DR5.3).
    /// Called a page because a board's content is already a `Document`.
    Page(Page),
    /// A web link with its preview, or an embedded web video (DR5.4, DR5.8.1).
    Bookmark(Bookmark),
    /// A place from a maps link (DR5.10).
    Map(Place),
    /// Any file, as a downloadable card (DR5.7).
    File(Attachment),
    /// Several images in one stacked card (DR5.6).
    ImageStack(ImageStack),
    /// A project colour (DR5.11).
    Swatch(Swatch),
    /// A project font with sample text (DR5.12).
    Font(FontSample),
    /// A to-do list (DR5.13).
    Todo(TodoList),
    /// A small spreadsheet (DR5.14).
    Table(Table),
    /// Columns of tickets (DR5.15).
    Kanban(Kanban),
    /// One kanban ticket on its own, as a card (DR5.15.3).
    Ticket(crate::kinds::Ticket),
    /// Freehand strokes (DR5.17).
    Drawing(Drawing),
    /// A comment thread as its own card (DR5.18).
    Comment(CommentThread),
    /// A sound file or stream with a player (DR5.9).
    Audio(Audio),
    /// One step of a step-by-step guide, with a front and a back (DR9.4).
    GuideStep(crate::kinds::GuideStep),
    /// A Design artboard (B3): a titled box with a fill that holds the items drawn over it (`kinds/frame.rs`).
    /// Its title is the item's `name`.
    Frame(crate::kinds::Frame),
    /// A titled area of a Draft board that groups what is inside it and moves it as one (DR7.1, `kinds/free_wall.rs`).
    /// The spec calls it a Wall; our stacking `Wall` is the spec's Column.
    FreeWall(crate::kinds::FreeWall),
    /// A titled box that marks an area without grouping it: a slide, an export area (DR7.6, `kinds/zone.rs`).
    Zone(crate::kinds::Zone),
    /// A Design polygon or star (C1.7, C1.8, `kinds/polygon.rs`).
    Polygon(crate::kinds::Polygon),
    /// A Design group (B3.5, `kinds/group.rs`): its members point at it with `Item::group`; its box is theirs.
    Group(crate::kinds::Group),
    /// A Design icon: one Phosphor regular icon drawn in its box in `style.fill` (`kinds/icon.rs`).
    Icon(crate::kinds::Icon),
    /// A Design frame's preview on a Draft board, playing its composition when it has one (MO28,
    /// `kinds/frame_preview.rs`).
    FramePreview(crate::kinds::FramePreview),
}

/// The fill a new wall gets. The app paints a wall that still has it in the theme's column colours, so it reads in
/// light and dark; a fill the user picked is painted as it is.
pub const WALL_DEFAULT_FILL: Rgba = Rgba::rgb(247, 247, 248);
/// The edge a new wall gets; like [`WALL_DEFAULT_FILL`], it means "the theme's column edge".
pub const WALL_DEFAULT_STROKE: Rgba = Rgba::rgb(228, 228, 231);

impl ItemKind {
    pub fn label(&self) -> &'static str {
        match self {
            ItemKind::Note { .. } => "Note",
            ItemKind::Scene { .. } => "Scene",
            ItemKind::Text { .. } => "Text",
            ItemKind::Rect { .. } => "Rectangle",
            ItemKind::Ellipse => "Ellipse",
            ItemKind::Path { .. } => "Path",
            ItemKind::Media { media: MediaKind::Image, .. } => "Image",
            ItemKind::Media { media: MediaKind::Gif, .. } => "GIF",
            ItemKind::Media { media: MediaKind::Video, .. } => "Video",
            ItemKind::Wall { .. } => "Wall",
            ItemKind::BoardRef { .. } => "Board",
            ItemKind::BoardShortcut { .. } => "Board shortcut",
            ItemKind::Page(_) => "Page",
            ItemKind::Bookmark(bookmark) if bookmark.embed.is_some() => "Web video",
            ItemKind::Bookmark(_) => "Link",
            ItemKind::Map(_) => "Map",
            ItemKind::File(_) => "File",
            ItemKind::ImageStack(_) => "Image stack",
            ItemKind::Swatch(_) => "Swatch",
            ItemKind::Font(_) => "Font",
            ItemKind::Todo(_) => "To-do",
            ItemKind::Table(_) => "Table",
            ItemKind::Kanban(_) => "Kanban",
            ItemKind::Ticket(_) => "Ticket",
            ItemKind::Drawing(_) => "Drawing",
            ItemKind::Comment(_) => "Comment",
            ItemKind::Audio(_) => "Audio",
            ItemKind::GuideStep(_) => "Guide step",
            ItemKind::Frame(frame) => match frame.role {
                crate::kinds::frame::FrameRole::Artboard => "Frame",
                crate::kinds::frame::FrameRole::Section => "Section",
                crate::kinds::frame::FrameRole::Slice => "Slice",
            },
            ItemKind::FreeWall(_) => "Free wall",
            ItemKind::Zone(_) => "Zone",
            ItemKind::Polygon(polygon) if polygon.is_star() => "Star",
            ItemKind::Polygon(_) => "Polygon",
            ItemKind::Group(group) if group.is_mask => "Mask",
            ItemKind::Group(_) => "Group",
            ItemKind::Icon(_) => "Icon",
            ItemKind::FramePreview(_) => "Frame preview",
        }
    }

    pub fn default_style(&self) -> Style {
        let dark = Rgba::rgb(24, 20, 32);
        match self {
            // Mood-board notes are white cards (Milanote, v3 design).
            ItemKind::Note { .. } => Style {
                fill: Rgba::rgb(255, 255, 255),
                stroke: Rgba::TRANSPARENT,
                stroke_width: 0.0,
                text_color: dark,
            },
            ItemKind::Scene { .. } => Style {
                fill: Rgba::rgb(46, 36, 66),
                stroke: Rgba::rgb(160, 110, 255),
                stroke_width: 2.0,
                text_color: Rgba::rgb(236, 230, 255),
            },
            ItemKind::Text { .. } => Style {
                fill: Rgba::TRANSPARENT,
                stroke: Rgba::TRANSPARENT,
                stroke_width: 0.0,
                text_color: Rgba::rgb(24, 24, 27),
            },
            // No stroke until someone gives the shape one, as in Figma.
            ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Polygon(_) => Style {
                fill: Rgba::rgb(255, 128, 32),
                stroke: Rgba::TRANSPARENT,
                stroke_width: 0.0,
                text_color: dark,
            },
            ItemKind::Icon(_) => Style {
                fill: Rgba::rgb(24, 24, 27),
                stroke: Rgba::TRANSPARENT,
                stroke_width: 0.0,
                text_color: Rgba::rgb(24, 24, 27),
            },
            ItemKind::Path { .. } => Style {
                fill: Rgba::TRANSPARENT,
                stroke: Rgba::rgb(120, 230, 120),
                stroke_width: 3.0,
                text_color: dark,
            },
            ItemKind::Drawing(_) | ItemKind::Group(_) => Style {
                fill: Rgba::TRANSPARENT,
                stroke: Rgba::TRANSPARENT,
                stroke_width: 0.0,
                text_color: dark,
            },
            // ponytail: every new card kind starts as a white v3 card; phase 2 tunes each kind.
            ItemKind::Media { .. }
            | ItemKind::BoardRef { .. }
            | ItemKind::BoardShortcut { .. }
            | ItemKind::FramePreview(_)
            | ItemKind::Page(_)
            | ItemKind::Bookmark(_)
            | ItemKind::Map(_)
            | ItemKind::File(_)
            | ItemKind::ImageStack(_)
            | ItemKind::Swatch(_)
            | ItemKind::Font(_)
            | ItemKind::Todo(_)
            | ItemKind::Table(_)
            | ItemKind::Kanban(_)
            | ItemKind::Ticket(_)
            | ItemKind::Comment(_)
            | ItemKind::Audio(_)
            | ItemKind::GuideStep(_) => Style {
                fill: Rgba::rgb(255, 255, 255),
                stroke: Rgba::TRANSPARENT,
                stroke_width: 0.0,
                text_color: Rgba::rgb(24, 24, 27),
            },
            ItemKind::Frame(_) => Style {
                fill: Rgba::rgb(255, 255, 255),
                stroke: Rgba::TRANSPARENT,
                stroke_width: 0.0,
                text_color: Rgba::rgb(24, 24, 27),
            },
            ItemKind::FreeWall(_) => Style {
                fill: crate::kinds::free_wall::DEFAULT_FILL,
                stroke: WALL_DEFAULT_STROKE,
                stroke_width: 1.0,
                text_color: Rgba::rgb(24, 24, 27),
            },
            // ponytail: a zone's tint is the agent's pick (the accent at low alpha); the owner may change it.
            ItemKind::Zone(_) => Style {
                fill: Rgba([0, 112, 214, 18]),
                stroke: Rgba([0, 112, 214, 160]),
                stroke_width: 1.5,
                text_color: Rgba::rgb(24, 24, 27),
            },
            ItemKind::Wall { .. } => Style {
                fill: WALL_DEFAULT_FILL,
                stroke: WALL_DEFAULT_STROKE,
                stroke_width: 1.0,
                text_color: Rgba::rgb(24, 24, 27),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Item {
    pub id: Id,
    pub name: String,
    pub kind: ItemKind,
    pub transform: Transform,
    pub style: Style,
    /// Wall that stacks this card, if any. Cards in a wall are laid out by `wall::layout`.
    #[serde(default)]
    pub parent: Option<Id>,
    /// Optional text under the item (DR5.5, DR5.8.4).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    /// Can't be moved, resized or deleted by accident; its content stays editable (DR4.8).
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_locked: bool,
    /// Not drawn (hidden drawings, DR5.17.7).
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_hidden: bool,
    /// Project labels on this item (DR7.4), in the order they were added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<LabelId>,
    /// Emoji reactions (DR7.5).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<Reaction>,
    /// Who created it and when. Set by `command::apply`; `None` in files from before stamping.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<Stamp>,
    /// The last change to it (DR4.16 shows both).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited: Option<Stamp>,
    /// Synced copies share their content with every item of the same group (DR4.6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synced: Option<SyncGroupId>,
    /// Where its content came from, shown as attribution (an image added from a URL, DR5.5.1, DR5.5.9).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<crate::origin::Origin>,
    /// Crop, fixed ratio, adjustments and origin of an image, GIF or video card (DR5.5). `None` for other kinds
    /// and for media nobody edited. Changed with the `image_*` commands (`kinds/image.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageEdits>,
    /// What the item shows, in words and tags, for search (DR12.3). Set with `item_describe`; not drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<crate::search::Description>,
    /// Font family and weight of a text label, chosen in Design's properties panel (`item_style`). `None`: the
    /// label's own look (the app font, semibold).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typeface: Option<crate::typeface::Typeface>,
    /// Body text size of a note (DR5.1), in world units: the headings, small text and spacing inside it scale with
    /// it. `None`: the standard size, [`NOTE_FONT_SIZE`]. Set with `item_update` `font_size`; other kinds keep
    /// their own size (a text label's is in its kind).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    /// The Design group this item is a member of (`kinds/group.rs`). `None`: in no group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<Id>,
    /// The frame this item is directly inside: Design's explicit parent (`kinds/frame.rs`). Group members carry
    /// their group's frame. `None`: on the board itself. Cards stacked in a wall never have one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Id>,
    /// A radius for each corner, when they differ (rectangles and frames) or for an image (`corners.rs`). `None`: the
    /// rectangle's or frame's single `radius`, or square corners.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corners: Option<crate::corners::CornerRadii>,
    /// Variables (tokens) this item's style follows, such as `{"fill": "surface"}` (`variables.rs`). The resolved
    /// values are written into the style after every command, so drawing and export read plain colours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<crate::variables::TokenBindings>,
    /// Design paint beyond the style: stacked fills, gradients, image fills, stroke position and dashes, effects,
    /// blend mode (`paint.rs`). `None` for items nobody styled this way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paint: Option<crate::paint::Paint>,
    /// Optional Design projection. Unset items retain their ordinary 2D transform.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projection: Option<crate::projection::Projection>,
    /// A Design node's stable local name, given as `key` in `design_apply`. Component overrides find a node by it
    /// (else by its layer name). `None`: none given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Its part in a component: a main, a set of variants, an instance or a node inside one (`components.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<crate::components::ComponentRole>,
}

/// One emoji and the people who reacted with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Reaction {
    pub emoji: String,
    pub people: Vec<PersonId>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl Item {
    /// An item with every common field at its default (no caption, labels or stamps).
    pub fn new(id: Id, name: String, kind: ItemKind, transform: Transform) -> Item {
        let style = kind.default_style();
        Item {
            id,
            name,
            kind,
            transform,
            style,
            parent: None,
            caption: String::new(),
            is_locked: false,
            is_hidden: false,
            labels: Vec::new(),
            reactions: Vec::new(),
            created: None,
            edited: None,
            synced: None,
            origin: None,
            image: None,
            description: None,
            typeface: None,
            font_size: None,
            group: None,
            frame: None,
            corners: None,
            tokens: None,
            paint: None,
            projection: None,
            key: None,
            component: None,
        }
    }

    /// Polyline of a path item in local space (beziers flattened).
    pub fn path_outline(points: &[PathPoint], closed: bool) -> Vec<V2> {
        const STEPS: usize = 16;
        let mut out = Vec::new();
        let n = points.len();
        if n == 0 {
            return out;
        }
        out.push(points[0].p);
        let segs = if closed { n } else { n.saturating_sub(1) };
        for i in 0..segs {
            let a = points[i];
            let b = points[(i + 1) % n];
            if a.handle == V2::ZERO && b.handle == V2::ZERO {
                out.push(b.p);
                continue;
            }
            let (c1, c2) = (a.p + a.handle, b.p - b.handle);
            for s in 1..=STEPS {
                out.push(cubic_bezier(a.p, c1, c2, b.p, s as f32 / STEPS as f32));
            }
        }
        if closed {
            out.pop(); // last point duplicates the first
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    #[serde(default = "file_version")]
    pub version: u32,
    /// Back-to-front draw order.
    pub items: Vec<Item>,
    pub links: Vec<Link>,
    pub timeline: Timeline,
    pub next_id: Id,
    /// Items that belong to the board but have no place on it yet (the Unsorted tray, DR7.3, `tray.rs`).
    #[serde(default, skip_serializing_if = "crate::tray::Tray::is_empty")]
    pub tray: crate::tray::Tray,
}

fn file_version() -> u32 {
    FILE_VERSION
}

impl Default for Document {
    fn default() -> Self {
        Document {
            version: FILE_VERSION,
            items: Vec::new(),
            links: Vec::new(),
            timeline: Timeline::default(),
            next_id: 1,
            tray: crate::tray::Tray::default(),
        }
    }
}

impl Document {
    /// Reads a single-board file, migrating files written by older versions (see `migrate.rs`).
    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        let mut doc: Document = crate::migrate::document_from_json(s)?;
        doc.version = FILE_VERSION;
        doc.timeline.settle_legacy();
        Ok(doc)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("document is always serializable")
    }

    pub(crate) fn alloc_id(&mut self) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn add_item(&mut self, kind: ItemKind, pos: V2, size: V2) -> Id {
        let id = self.alloc_id();
        let n = self.items.iter().filter(|i| i.kind.label() == kind.label()).count() + 1;
        let name = format!("{} {n}", kind.label());
        self.items.push(Item::new(id, name, kind, Transform::new(pos, size)));
        id
    }

    /// Adds a path from world-space points; recenters it so `pos` is the bbox center.
    pub fn add_path(&mut self, mut points: Vec<PathPoint>, closed: bool) -> Option<Id> {
        if points.len() < 2 {
            return None;
        }
        let outline = Item::path_outline(&points, closed);
        let (mut lo, mut hi) = (outline[0], outline[0]);
        for p in &outline {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        let center = (lo + hi) * 0.5;
        for p in &mut points {
            p.p = p.p - center;
        }
        let size = (hi - lo).max(v2(1.0, 1.0));
        Some(self.add_item(ItemKind::Path { points, closed }, center, size))
    }

    pub fn add_link(&mut self, from: Id, to: Id) -> Option<Id> {
        let is_linked = |l: &Link| l.from.item_id() == Some(from) && l.to.item_id() == Some(to);
        if from == to || self.links.iter().any(is_linked) {
            return None;
        }
        let id = self.alloc_id();
        self.links.push(Link::between(id, from, to));
        Some(id)
    }

    pub fn item(&self, id: Id) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn item_mut(&mut self, id: Id) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    pub fn remove(&mut self, ids: &[Id]) {
        self.items.retain(|i| !ids.contains(&i.id));
        self.links.retain(|l| !ids.iter().any(|id| l.touches(*id)));
        self.timeline.forget(ids);
    }

    pub fn remove_link(&mut self, id: Id) {
        self.links.retain(|l| l.id != id);
    }

    /// Duplicates items (and their animation tracks), offset slightly. Returns new ids.
    pub fn duplicate(&mut self, ids: &[Id], offset: V2) -> Vec<Id> {
        let mut new_ids = Vec::new();
        for id in ids {
            let Some(src) = self.item(*id).cloned() else { continue };
            let new_id = self.alloc_id();
            let mut copy = src;
            copy.id = new_id;
            copy.name = format!("{} copy", copy.name);
            // A duplicate keeps its labels, not its reactions, and is not a synced copy (DR4.5.1).
            copy.reactions.clear();
            copy.synced = None;
            copy.transform.pos = copy.transform.pos + offset;
            self.items.push(copy);
            let tracks: Vec<_> = self.timeline.tracks.iter().filter(|t| t.item == *id).cloned().collect();
            for mut t in tracks {
                t.item = new_id;
                if matches!(t.prop, Prop::X | Prop::Y) {
                    let d = if t.prop == Prop::X { offset.x } else { offset.y };
                    t.keys.iter_mut().for_each(|k| k.value += d);
                }
                self.timeline.tracks.push(t);
            }
            new_ids.push(new_id);
        }
        new_ids
    }

    /// Moves items one step towards the front (`dir > 0`) or back (`dir < 0`).
    pub fn reorder(&mut self, id: Id, dir: i32) {
        let Some(i) = self.items.iter().position(|it| it.id == id) else { return };
        let j = (i as i64 + dir as i64).clamp(0, self.items.len() as i64 - 1) as usize;
        let item = self.items.remove(i);
        self.items.insert(j, item);
    }

    /// Transform of an item at time `t`, with animated props applied.
    pub fn transform_at(&self, item: &Item, t: f32) -> Transform {
        let mut tr = item.transform;
        for track in self.timeline.tracks.iter().filter(|k| k.item == item.id) {
            if let Some(v) = track.sample(t) {
                tr.set(track.prop, v);
            }
        }
        tr
    }

    /// Sets a transform property. If the property is animated (or `record` is on)
    /// the value is written as a keyframe at `t`, otherwise to the base transform.
    pub fn set_prop(&mut self, id: Id, prop: Prop, value: f32, t: f32, record: bool) {
        if record || self.timeline.track(id, prop).is_some() {
            self.timeline.set_key(id, prop, t, value);
        } else if let Some(item) = self.item_mut(id) {
            item.transform.set(prop, value);
        }
    }

    /// Topmost item under a world point at time `t`.
    pub fn hit_test(&self, p: V2, t: f32) -> Option<Id> {
        self.items.iter().rev().find(|item| !item.is_hidden && self.item_contains(item, p, t)).map(|i| i.id)
    }

    /// Whether the world point `p` is on `item` at time `t` (its box, its ellipse, or near its path).
    pub fn item_contains(&self, item: &Item, p: V2, t: f32) -> bool {
        let tr = self.transform_at(item, t);
        let l = tr.world_to_local(p);
        let h = tr.size * 0.5;
        match &item.kind {
            ItemKind::Ellipse => {
                let (nx, ny) = (l.x / h.x.max(1e-3), l.y / h.y.max(1e-3));
                nx * nx + ny * ny <= 1.0
            }
            ItemKind::Path { points, closed } => {
                let outline = Item::path_outline(points, *closed);
                let tol = (item.style.stroke_width * 0.5 + 6.0) / tr.scale.max(1e-3);
                let near_edge = segments(&outline, *closed).any(|(a, b)| dist_to_segment(l, a, b) <= tol);
                near_edge || (*closed && item.style.fill.0[3] > 0 && point_in_polygon(l, &outline))
            }
            ItemKind::Polygon(polygon) => point_in_polygon(l, &polygon.outline(tr.size)),
            // A group is picked through its members (`kinds/group.rs`), so the gaps between them stay clickable.
            ItemKind::Group(_) => false,
            // A drawing is hit on its ink, so the card under it stays clickable.
            ItemKind::Drawing(drawing) => drawing.contains_local(l, h, DRAWING_HIT_TOLERANCE / tr.scale.max(1e-3)),
            _ => l.x.abs() <= h.x && l.y.abs() <= h.y,
        }
    }

    pub fn items_in(&self, rect: Aabb, t: f32) -> Vec<Id> {
        self.items
            .iter()
            .filter(|i| !i.is_hidden && rect.intersects(&self.transform_at(i, t).aabb()))
            .map(|i| i.id)
            .collect()
    }

    /// First Storyflow scene: a scene nobody links to, or else the first scene.
    pub fn story_start(&self) -> Option<Id> {
        let scenes = self.items.iter().filter(|i| matches!(i.kind, ItemKind::Scene { .. }));
        let mut first = None;
        for s in scenes {
            first.get_or_insert(s.id);
            if !self.links.iter().any(|l| l.to.item_id() == Some(s.id)) {
                return Some(s.id);
            }
        }
        first
    }

    pub fn outgoing(&self, id: Id) -> impl Iterator<Item = &Link> {
        self.links.iter().filter(move |l| l.from.item_id() == Some(id))
    }
}

fn segments(pts: &[V2], closed: bool) -> impl Iterator<Item = (V2, V2)> + '_ {
    let n = pts.len();
    let count = if closed { n } else { n.saturating_sub(1) };
    (0..count).map(move |i| (pts[i], pts[(i + 1) % n]))
}

/// A click this close to a drawing's ink hits it (world units).
const DRAWING_HIT_TOLERANCE: f32 = 6.0;

pub fn dist_to_segment(p: V2, a: V2, b: V2) -> f32 {
    let ab = b - a;
    let len2 = ab.x * ab.x + ab.y * ab.y;
    let t = if len2 > 0.0 { (((p - a).x * ab.x + (p - a).y * ab.y) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p - (a + ab * t)).length()
}

fn point_in_polygon(p: V2, poly: &[V2]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}
