//! Document model shared by every "organ" of the Frankenstein:
//! board notes (Milanote), story scenes + links (Storyflow),
//! vector shapes (Pen) and keyframes (Motion) all live on one canvas.

use crate::math::{Aabb, V2, cubic_bezier, v2};
use crate::assets::{AssetId, MediaKind};
use crate::motion::{Prop, Timeline};
use serde::{Deserialize, Serialize};

pub type Id = u64;

pub const FILE_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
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
    /// Milanote-style sticky card.
    Note { text: String },
    /// Storyflow node: a scene with outgoing choices (links).
    Scene { title: String, body: String },
    /// Free text label (Pen).
    Text { text: String, font_size: f32 },
    /// Pen shapes.
    Rect { radius: f32 },
    Ellipse,
    Path { points: Vec<PathPoint>, closed: bool },
    /// Mood board: an image, animated GIF or video stored in the project's asset folder.
    Media { asset: AssetId, media: MediaKind, caption: String },
    /// Mood board: a titled column that stacks the cards whose `parent` is this wall (Milanote column / Storyflow wall).
    Wall { title: String },
    /// Mood board: a card that opens a nested board or folder.
    BoardRef { board: Id },
}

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
            ItemKind::Rect { .. } | ItemKind::Ellipse => Style {
                fill: Rgba::rgb(255, 128, 32),
                stroke: Rgba::rgb(24, 20, 32),
                stroke_width: 2.0,
                text_color: dark,
            },
            ItemKind::Path { .. } => Style {
                fill: Rgba::TRANSPARENT,
                stroke: Rgba::rgb(120, 230, 120),
                stroke_width: 3.0,
                text_color: dark,
            },
            ItemKind::Media { .. } | ItemKind::BoardRef { .. } => Style {
                fill: Rgba::rgb(255, 255, 255),
                stroke: Rgba::TRANSPARENT,
                stroke_width: 0.0,
                text_color: Rgba::rgb(24, 24, 27),
            },
            ItemKind::Wall { .. } => Style {
                fill: Rgba::rgb(247, 247, 248),
                stroke: Rgba::rgb(228, 228, 231),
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
}

impl Item {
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

/// A connection between two items: a Storyflow choice or a Milanote arrow.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Link {
    pub id: Id,
    pub from: Id,
    pub to: Id,
    pub label: String,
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
        }
    }
}

impl Document {
    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(s)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("document is always serializable")
    }

    fn alloc_id(&mut self) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn add_item(&mut self, kind: ItemKind, pos: V2, size: V2) -> Id {
        let id = self.alloc_id();
        let n = self.items.iter().filter(|i| i.kind.label() == kind.label()).count() + 1;
        let name = format!("{} {n}", kind.label());
        let style = kind.default_style();
        self.items.push(Item { id, name, kind, transform: Transform::new(pos, size), style, parent: None });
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
        if from == to || self.links.iter().any(|l| l.from == from && l.to == to) {
            return None;
        }
        let id = self.alloc_id();
        self.links.push(Link { id, from, to, label: String::new() });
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
        self.links.retain(|l| !ids.contains(&l.from) && !ids.contains(&l.to));
        self.timeline.tracks.retain(|t| !ids.contains(&t.item));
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
        self.items.iter().rev().find(|item| self.item_contains(item, p, t)).map(|i| i.id)
    }

    fn item_contains(&self, item: &Item, p: V2, t: f32) -> bool {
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
            _ => l.x.abs() <= h.x && l.y.abs() <= h.y,
        }
    }

    pub fn items_in(&self, rect: Aabb, t: f32) -> Vec<Id> {
        self.items
            .iter()
            .filter(|i| rect.intersects(&self.transform_at(i, t).aabb()))
            .map(|i| i.id)
            .collect()
    }

    /// First Storyflow scene: a scene nobody links to, or else the first scene.
    pub fn story_start(&self) -> Option<Id> {
        let scenes = self.items.iter().filter(|i| matches!(i.kind, ItemKind::Scene { .. }));
        let mut first = None;
        for s in scenes {
            first.get_or_insert(s.id);
            if !self.links.iter().any(|l| l.to == s.id) {
                return Some(s.id);
            }
        }
        first
    }

    pub fn outgoing(&self, id: Id) -> impl Iterator<Item = &Link> {
        self.links.iter().filter(move |l| l.from == id)
    }
}

fn segments(pts: &[V2], closed: bool) -> impl Iterator<Item = (V2, V2)> + '_ {
    let n = pts.len();
    let count = if closed { n } else { n.saturating_sub(1) };
    (0..count).map(move |i| (pts[i], pts[(i + 1) % n]))
}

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
