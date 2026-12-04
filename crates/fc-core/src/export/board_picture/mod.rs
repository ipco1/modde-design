//! A picture of a Draft board for agents that see (DR16.4.5, DR16.7): an SVG a renderer turns into the image an
//! agent looks at, to check a board it built or to compare one with a screenshot. It is the canvas as the user sees
//! it, drawn from the saved data, so it needs no app:
//!
//! - every card kind has a look of its own: notes and pages with their words, images, GIFs (first frame) and videos
//!   (poster frame) as their pictures, links with their preview, to-dos with their ticked tasks, tables, boards,
//!   files, swatches, comments, and so on, in the app's light theme and type scale;
//! - links run between the cards' edges with their arrowheads and labels, as the app routes them
//!   (`crate::link::route`);
//! - a card that sizes itself to its content (a note) is drawn at the size the app gives it when it shows the board.
//!
//! Three steps, so the caller can fetch the pictures in parallel and keep them for the next call:
//! [`BoardPlan::new`] picks what is drawn, [`BoardPlan::requests`] says which small pictures it needs and how big,
//! and [`BoardPlan::draw`] writes the SVG once the caller hands them in.
//!
//! Not the app's exact drawing: inline formatting inside a line, image adjustments, shadows and animation are left
//! out. Design shapes keep their fill and stroke; for a design space's exact look, `export::svg` draws it in full.

mod cards;
mod fit;
mod links;
mod look;
mod rich;
mod svg;
#[cfg(test)]
mod tests;
mod text;

use crate::assets::AssetId;
use crate::color::palette::Theme;
use crate::math::{Aabb, V2, v2};
use crate::model::{Document, Id, Item, ItemKind, Rgba};
use crate::project_info::{Label, Person, ProjectColor, ProjectFont};
use crate::query::BoardView;
use crate::workspace::{BoardId, BoardKind};
use look::{CANVAS, MIN_TEXT_PX};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use svg::{Svg, number};

/// Space around the content in the picture (world units).
const MARGIN: f32 = 24.0;
/// Most items one picture draws. A board has far fewer; this keeps a hostile file from making a huge picture.
pub const MAX_DRAWN_ITEMS: usize = 10_000;
/// Farthest from the origin, and biggest, an item may be and still be drawn (world units). A file with an item
/// further out would make a picture of nothing but distance.
const MAX_COORDINATE: f32 = 10_000_000.0;

/// What a small picture is a copy of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PictureKind {
    /// An image, an animated GIF (its first frame) or an SVG file.
    Still,
    /// A video's poster frame.
    VideoPoster,
}

/// Which small picture: a file, and what to take from it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PictureKey {
    pub asset: AssetId,
    pub kind: PictureKind,
}

/// A small picture the plan needs.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureRequest {
    pub key: PictureKey,
    /// How big the whole picture would be on the board (world units), at the pixel density of the card that shows
    /// the most of it. Times the picture's scale, that is the side to decode at.
    pub size: V2,
}

/// The small pictures handed to [`BoardPlan::draw`], as `data:` URIs. A picture that isn't here is drawn as a grey
/// box.
#[derive(Clone, Debug, Default)]
pub struct Pictures {
    stills: HashMap<AssetId, String>,
    posters: HashMap<AssetId, String>,
}

impl Pictures {
    pub fn insert(&mut self, key: PictureKey, uri: String) {
        match key.kind {
            PictureKind::Still => self.stills.insert(key.asset, uri),
            PictureKind::VideoPoster => self.posters.insert(key.asset, uri),
        };
    }

    pub fn get(&self, asset: &str, kind: PictureKind) -> Option<&str> {
        let by_asset = match kind {
            PictureKind::Still => &self.stills,
            PictureKind::VideoPoster => &self.posters,
        };
        by_asset.get(asset).map(String::as_str)
    }

    /// How many pictures are in.
    pub fn len(&self) -> usize {
        self.stills.len() + self.posters.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// What the picture is of.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Only these items and the cards in their walls. `None`: every item.
    pub items: Option<Vec<Id>>,
    /// Only this world area, cropped to it with no margin: what meets it is drawn. `None`: the whole content.
    pub region: Option<Aabb>,
    /// Write each card's id on it, so an agent can name what it sees.
    pub shows_ids: bool,
}

/// What the board's project and the other boards say, which the cards show.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// Swatches point at these.
    pub colors: Vec<ProjectColor>,
    /// Font cards point at these.
    pub fonts: Vec<ProjectFont>,
    pub labels: Vec<Label>,
    /// Who a comment's author or a task's assignee is.
    pub people: Vec<Person>,
    /// The boards a board card opens.
    pub boards: HashMap<BoardId, BoardFact>,
    /// What is behind the cards. `None`: the app's canvas grey.
    pub background: Option<Rgba>,
}

/// What a board card says about the board it opens.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardFact {
    pub name: String,
    pub kind: BoardKind,
    /// The line under the name ("7 cards, 1 board").
    pub summary: String,
}

impl Facts {
    /// The facts of the board `view` reads, and of the boards its cards open.
    pub fn from_view(view: &BoardView, boards: HashMap<BoardId, BoardFact>) -> Facts {
        use crate::board_settings::Background;
        let colors = &view.project.colors;
        let background = match &view.settings.background {
            Background::Color { color } => Some(color.fill(Theme::Light, colors)),
            Background::Default | Background::Image { .. } => None,
        };
        Facts {
            colors: view.project.colors.clone(),
            fonts: view.project.fonts.clone(),
            labels: view.project.labels.clone(),
            people: view.people.clone(),
            boards,
            background,
        }
    }
}

/// Why there is nothing to plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanError {
    /// No item is left to draw.
    Empty,
    /// A named item isn't on the board.
    UnknownItem(Id),
}

/// A picture of a board, as an SVG.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardPicture {
    pub svg: String,
    /// The picture's size (world units, margin included).
    pub size: V2,
    /// The world point at the picture's top-left corner.
    pub origin: V2,
    /// How many cards of each kind are in the picture, by the name the app gives the kind.
    pub drawn: BTreeMap<&'static str, usize>,
    /// Cards whose picture wasn't handed in (the file is missing or unreadable): drawn as grey boxes.
    pub missing: Vec<Id>,
    /// Items left out because the picture is full ([`MAX_DRAWN_ITEMS`]).
    pub omitted: usize,
}

/// What a picture draws, decided once.
#[derive(Clone, Debug)]
pub struct BoardPlan {
    /// The board, with the cards that size themselves to their content at their size.
    doc: Document,
    facts: Facts,
    options: Options,
    /// Indexes into `doc.items` of what is drawn, back to front.
    drawn: Vec<usize>,
    /// The world area the picture shows, margin included.
    area: Aabb,
    /// Cards stacked in each wall.
    wall_counts: HashMap<Id, usize>,
    omitted: usize,
}

impl BoardPlan {
    /// Plans a picture of `doc`. A note is sized to its words first, as the app does when it shows it.
    pub fn new(mut doc: Document, facts: Facts, options: Options) -> Result<BoardPlan, PlanError> {
        let present: HashSet<Id> = doc.items.iter().map(|item| item.id).collect();
        if let Some(missing) = options.items.iter().flatten().copied().find(|id| !present.contains(id)) {
            return Err(PlanError::UnknownItem(missing));
        }
        fit::fit_notes(&mut doc);
        let wanted: Option<HashSet<Id>> = options.items.as_ref().map(|ids| ids.iter().copied().collect());
        // A hidden frame hides what is inside it, as a hidden linked copy of another page's component hides its parts.
        let hidden_content = crate::kinds::frame::hidden_content(&doc);
        let mut drawn = Vec::new();
        let mut omitted = 0;
        for (index, item) in doc.items.iter().enumerate() {
            if !is_drawable(item) || hidden_content.contains(&item.id) || !is_wanted(item, wanted.as_ref()) {
                continue;
            }
            if options
                .region
                .is_some_and(|region| !region.intersects(&bounds_of(item)))
            {
                continue;
            }
            if drawn.len() >= MAX_DRAWN_ITEMS {
                omitted += 1;
                continue;
            }
            drawn.push(index);
        }
        let area = match options.region {
            Some(region) => region,
            None => content_area(&doc, &drawn).ok_or(PlanError::Empty)?,
        };
        let mut wall_counts: HashMap<Id, usize> = HashMap::new();
        for wall in doc
            .items
            .iter()
            .filter(|item| !item.is_hidden)
            .filter_map(|item| item.parent)
        {
            *wall_counts.entry(wall).or_default() += 1;
        }
        Ok(BoardPlan {
            doc,
            facts,
            options,
            drawn,
            area,
            wall_counts,
            omitted,
        })
    }

    /// The picture's size in world units.
    pub fn size(&self) -> V2 {
        self.area.max - self.area.min
    }

    /// The world point at the picture's top-left corner.
    pub fn origin(&self) -> V2 {
        self.area.min
    }

    /// The boards the drawn cards open, so the caller can look their names up.
    pub fn board_ids(&self) -> Vec<BoardId> {
        let mut boards: Vec<BoardId> = self
            .drawn
            .iter()
            .filter_map(|index| match self.doc.items[*index].kind {
                ItemKind::BoardRef { board } | ItemKind::BoardShortcut { board } => Some(board),
                _ => None,
            })
            .collect();
        boards.sort_unstable();
        boards.dedup();
        boards
    }

    /// The small pictures the drawing wants, each once, with the biggest size any card shows it at.
    pub fn requests(&self) -> Vec<PictureRequest> {
        let mut by_key: BTreeMap<PictureKey, V2> = BTreeMap::new();
        for index in &self.drawn {
            for request in cards::pictures_of(&self.doc.items[*index]) {
                let size = by_key.entry(request.key).or_insert(request.size);
                if request.size.x.max(request.size.y) > size.x.max(size.y) {
                    *size = request.size;
                }
            }
        }
        by_key
            .into_iter()
            .map(|(key, size)| PictureRequest { key, size })
            .collect()
    }

    /// Writes the SVG. `scale` is how many pixels a world unit will get: text too small to read at that scale is
    /// left out.
    pub fn draw(&self, pictures: &Pictures, scale: f32) -> BoardPicture {
        let context = Context {
            plan: self,
            pictures,
            scale: scale.max(f32::EPSILON),
        };
        let size = self.size();
        let mut svg = Svg::new();
        svg.raw(&header(self.area, size));
        let background = self.facts.background.unwrap_or(CANVAS);
        svg.rect(
            svg::Area::new(self.area.min.x, self.area.min.y, size.x, size.y),
            0.0,
            svg::Look::fill(background),
        );
        links::draw(&context, &mut svg);
        let mut drawn: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut missing = Vec::new();
        for index in &self.drawn {
            let item = &self.doc.items[*index];
            cards::draw_item(&context, &mut svg, item);
            *drawn.entry(item.kind.label()).or_default() += 1;
            let lacks_picture = cards::pictures_of(item)
                .iter()
                .any(|request| pictures.get(&request.key.asset, request.key.kind).is_none());
            if lacks_picture {
                missing.push(item.id);
            }
        }
        if self.options.shows_ids {
            for index in &self.drawn {
                cards::draw_id_tag(&context, &mut svg, &self.doc.items[*index]);
            }
        }
        svg.raw("</svg>");
        BoardPicture {
            svg: svg.finish(),
            size,
            origin: self.area.min,
            drawn,
            missing,
            omitted: self.omitted,
        }
    }
}

/// What drawing a card needs to know: the plan, the pictures handed in and how many pixels a world unit gets.
struct Context<'a> {
    plan: &'a BoardPlan,
    pictures: &'a Pictures,
    scale: f32,
}

impl Context<'_> {
    /// The smallest text size (world units) that is written: smaller than [`MIN_TEXT_PX`] on screen can't be read.
    fn smallest_text(&self) -> f32 {
        MIN_TEXT_PX / self.scale
    }

    fn shows_text(&self, size: f32) -> bool {
        size >= self.smallest_text()
    }

    fn picture(&self, asset: &str, kind: PictureKind) -> Option<&str> {
        self.pictures.get(asset, kind)
    }
}

/// The opening tag of the picture, with the view box in world units.
fn header(area: Aabb, size: V2) -> String {
    let mut tag = String::new();
    let _ = write!(
        tag,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{x} {y} {w} {h}">"#,
        x = number(area.min.x),
        y = number(area.min.y),
        w = number(size.x),
        h = number(size.y),
    );
    tag
}

/// Whether the picture draws this item at all: not a hidden one, not one whose place isn't a sane number, not a
/// design helper (a section or a slice) or a group, which draw nothing of their own.
fn is_drawable(item: &Item) -> bool {
    let transform = &item.transform;
    let numbers = [
        transform.pos.x,
        transform.pos.y,
        transform.size.x,
        transform.size.y,
        transform.scale,
    ];
    let has_sane_place = numbers
        .iter()
        .all(|value| value.is_finite() && value.abs() <= MAX_COORDINATE);
    if item.is_hidden || !has_sane_place {
        return false;
    }
    match &item.kind {
        ItemKind::Frame(frame) => frame.role.is_artboard(),
        ItemKind::Group(_) => false,
        _ => true,
    }
}

/// Whether the options ask for this item: it is named, or it is stacked in a wall that is.
fn is_wanted(item: &Item, wanted: Option<&HashSet<Id>>) -> bool {
    let Some(wanted) = wanted else { return true };
    wanted.contains(&item.id) || item.parent.is_some_and(|wall| wanted.contains(&wall))
}

/// Where an item is on the board.
fn bounds_of(item: &Item) -> Aabb {
    item.transform.aabb()
}

/// The area that holds every drawn item, with a margin.
fn content_area(doc: &Document, drawn: &[usize]) -> Option<Aabb> {
    let bounds = drawn
        .iter()
        .map(|index| bounds_of(&doc.items[*index]))
        .reduce(|all, next| Aabb {
            min: all.min.min(next.min),
            max: all.max.max(next.max),
        })?;
    Some(Aabb {
        min: bounds.min - v2(MARGIN, MARGIN),
        max: bounds.max + v2(MARGIN, MARGIN),
    })
}
