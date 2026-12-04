//! A clipboard snapshot of a layer's appearance, separate from its content and geometry.

use super::{design_doc, error, finish, nonempty};
use crate::command::{CommandError, Outcome};
use crate::design_tree::{NodeType, node_type};
use crate::model::{Id, Item, ItemKind, Style};
use crate::paint::{self, Paint, PaintCommand, PaintUpdate};
use crate::typeface::{self, Typeface};
use crate::typography::{LETTER_SPACING_PERCENT, LINE_HEIGHT_PERCENT, MAX_LINES, PARAGRAPH_SPACING};
use crate::variables::{Palette, TokenBindings, VariableKind};
use crate::{BoardId, Document, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Appearance to move between layers, without copying their content or placement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PropertyClip {
    pub style: Style,
    #[serde(default)]
    pub paint: Paint,
    #[serde(default)]
    pub tokens: TokenBindings,
    pub text: Option<TextProperties>,
    pub radius: Option<f32>,
    /// The four corner radii when they differ, and an image's.
    #[serde(default)]
    pub corners: Option<crate::corners::CornerRadii>,
    pub opacity: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TextProperties {
    pub font_size: f32,
    pub typeface: Option<Typeface>,
}

/// Gives the selected Design layers the properties copied from one source layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PasteProperties {
    pub board: BoardId,
    pub items: Vec<Id>,
    pub properties: Box<PropertyClip>,
    #[serde(default)]
    pub section: PropertySection,
}

/// Which compatible fields to transfer. Geometry, words and layer identity are never copied.
// ponytail: typography is layer-level; the clipboard does not map inline spans between different strings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PropertySection {
    #[default]
    All,
    Paint,
    Typography,
    Effects,
}

impl PropertyClip {
    pub fn copy(doc: &Document, id: Id) -> Result<Self, CommandError> {
        let item = doc.item(id).ok_or_else(|| error(format!("layer {id} does not exist")))?;
        if node_type(&item.kind) == NodeType::Other {
            return Err(error("copy properties needs a Design layer"));
        }
        let mut tokens = item.tokens.clone().unwrap_or_default();
        // Gap, padding and visibility are structure, not appearance; they belong to the destination.
        tokens.gap = None;
        tokens.padding = None;
        tokens.visible = None;
        let mut style = item.style.clone();
        if matches!(item.kind, ItemKind::Icon(_)) {
            style.text_color = style.fill;
        }
        Ok(Self {
            style,
            paint: item.paint.clone().unwrap_or_default(),
            tokens,
            text: match &item.kind {
                ItemKind::Text { font_size, .. } => Some(TextProperties { font_size: *font_size, typeface: item.typeface.clone() }),
                _ => None,
            },
            radius: match &item.kind {
                ItemKind::Rect { radius } => Some(*radius),
                ItemKind::Frame(frame) => Some(frame.radius),
                _ => None,
            },
            corners: item.corners,
            opacity: item.transform.opacity,
        })
    }
}

pub(crate) fn paste(ws: &mut Workspace, cmd: &PasteProperties) -> Result<Outcome, CommandError> {
    let doc = design_doc(ws, cmd.board)?;
    let targets = nonempty(doc, &cmd.items)?;
    let palette = Palette::of(ws, cmd.board);
    // Stage only the edited items so an incompatible or invalid last destination leaves the board untouched.
    let mut staged = Document { items: targets.into_iter().cloned().collect(), ..Default::default() };
    for &id in &cmd.items {
        set_properties(&mut staged, id, cmd, &palette)?;
    }
    let doc = super::super::super::doc_mut(ws, cmd.board)?;
    let before = crate::auto_layout::Before::note(doc);
    let watch = crate::components::watch::Watch::start(doc, &cmd.items, false);
    let updates: std::collections::HashMap<_, _> = staged.items.into_iter().map(|item| (item.id, item)).collect();
    let mut updates = updates;
    for item in &mut doc.items {
        if let Some(update) = updates.remove(&item.id) {
            *item = update;
        }
    }
    finish(doc, &palette, before, watch, &[])?;
    Ok(Outcome::default())
}

fn set_properties(doc: &mut Document, id: Id, cmd: &PasteProperties, palette: &Palette) -> Result<(), CommandError> {
    let source = &cmd.properties;
    let item = doc.item_mut(id).expect("preflight staged every destination");
    if node_type(&item.kind) == NodeType::Other {
        return Err(error(format!("layer {id} is not a Design layer")));
    }
    let is_all = cmd.section == PropertySection::All;
    let wants_paint = is_all || cmd.section == PropertySection::Paint;
    let wants_type = is_all || cmd.section == PropertySection::Typography;
    let wants_effects = is_all || cmd.section == PropertySection::Effects;
    let takes_fills = paint::takes_fills(&item.kind);
    let takes_effects = paint::takes_effects(&item.kind);
    let takes_color = matches!(item.kind, ItemKind::Text { .. } | ItemKind::Icon(_));
    if !is_all && match cmd.section {
        PropertySection::Paint => !takes_fills && !takes_color,
        PropertySection::Effects => !takes_effects,
        PropertySection::Typography => source.text.is_none() || !matches!(item.kind, ItemKind::Text { .. }),
        PropertySection::All => false,
    } {
        return Err(error(format!("layer {id} cannot receive this properties section")));
    }
    let mut tokens = item.tokens.take().unwrap_or_default();
    if wants_paint {
        if takes_fills {
            set_fill(item, &mut tokens, source, palette)?;
        }
        if takes_color {
            item.style.text_color = source.style.text_color;
            if matches!(item.kind, ItemKind::Icon(_)) {
                item.style.fill = source.style.text_color;
                tokens.fill = None;
            }
            tokens.color = binding(&source.tokens.color, VariableKind::Color, palette)?;
        }
    }
    let has_text = wants_type && source.text.is_some() && matches!(item.kind, ItemKind::Text { .. });
    if has_text {
        tokens.font_family = binding(&source.tokens.font_family, VariableKind::String, palette)?;
        tokens.font_size = binding(&source.tokens.font_size, VariableKind::Number, palette)?;
        tokens.text_style = match &source.tokens.text_style {
            Some(style) if !palette.text_styles.contains_key(style) => {
                return Err(error(format!("text style {style:?} does not exist on the destination")));
            }
            style => style.clone(),
        };
    }
    if wants_effects {
        if !(0.0..=1.0).contains(&source.opacity) {
            return Err(error("opacity must be between 0 and 1"));
        }
        item.transform.opacity = source.opacity;
    }
    item.tokens = if tokens.is_empty() { None } else { Some(tokens) };
    if let Some(text) = source.text.as_ref().filter(|_| has_text) {
        set_type(item, text)?;
    }
    let update = PaintUpdate {
        board: cmd.board,
        item: id,
        fills: (wants_paint && takes_fills).then(|| source.paint.fills.clone()),
        stroke: (wants_paint && takes_fills).then(|| source.paint.stroke.clone()),
        strokes: (wants_paint && takes_fills).then(|| source.paint.strokes.clone()),
        effects: (wants_effects && takes_effects).then(|| source.paint.effects.clone()),
        blend: (wants_effects && takes_effects).then_some(source.paint.blend),
        ..PaintUpdate::default()
    };
    paint::apply(doc, &PaintCommand::Update(update))?;
    Ok(())
}

fn set_fill(item: &mut Item, tokens: &mut TokenBindings, source: &PropertyClip, palette: &Palette) -> Result<(), CommandError> {
    if !(0.0..=super::super::super::MAX_STROKE_WIDTH).contains(&source.style.stroke_width) {
        return Err(error("stroke width must be between 0 and 200"));
    }
    item.style.fill = source.style.fill;
    item.style.stroke = source.style.stroke;
    item.style.stroke_width = source.style.stroke_width;
    // The pasted colours show, so a colour the destination had hidden must not come back.
    crate::paint::forget_hidden(item, true, true);
    tokens.fill = binding(&source.tokens.fill, VariableKind::Color, palette)?;
    tokens.stroke = binding(&source.tokens.stroke, VariableKind::Color, palette)?;
    tokens.stroke_width = binding(&source.tokens.stroke_width, VariableKind::Number, palette)?;
    if let Some(radius) = source.radius {
        if !radius.is_finite() || radius < 0.0 {
            return Err(error("corner radius must be finite and nonnegative"));
        }
        let target = match &mut item.kind {
            ItemKind::Rect { radius } => Some(radius),
            ItemKind::Frame(frame) => Some(&mut frame.radius),
            _ => None,
        };
        if let Some(target) = target {
            *target = radius;
            item.corners = source.corners;
            tokens.radius = binding(&source.tokens.radius, VariableKind::Number, palette)?;
        }
    }
    Ok(())
}

fn set_type(item: &mut Item, text: &TextProperties) -> Result<(), CommandError> {
    if !(1.0..=1_000.0).contains(&text.font_size) {
        return Err(error("font size must be between 1 and 1000"));
    }
    if let Some(face) = &text.typeface {
        typeface::check_weight(face.weight)?;
        if let Some(family) = &face.family {
            typeface::check_family(family)?;
        }
        let style = &face.typography;
        if style.line_height_percent.is_some_and(|height| !LINE_HEIGHT_PERCENT.contains(&height))
            || !LETTER_SPACING_PERCENT.contains(&style.letter_spacing_percent)
            || !PARAGRAPH_SPACING.contains(&style.paragraph_spacing)
            || style.max_lines.is_some_and(|lines| !(1..=MAX_LINES).contains(&lines))
        {
            return Err(error("invalid line height, letter spacing, paragraph spacing or line count"));
        }
    }
    if let ItemKind::Text { font_size, .. } = &mut item.kind {
        *font_size = text.font_size;
    }
    item.typeface = text.typeface.clone();
    Ok(())
}

fn binding(name: &Option<String>, kind: VariableKind, palette: &Palette) -> Result<Option<String>, CommandError> {
    if let Some(name) = name
        && palette.get(name)?.kind != kind
    {
        return Err(error(format!("variable {name:?} has the wrong type on the destination")));
    }
    Ok(name.clone())
}
