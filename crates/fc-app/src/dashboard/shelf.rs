//! The templates Home offers: the three shown on an empty Home and an empty project (H-01, D-01), the starting
//! points of the new project modal (H-05) and the Templates section. Each template's root board is laid out once,
//! for its thumbnail, and rebuilt only when the user's own templates change.

use fc_core::{Document, Workspace};
use std::hash::{DefaultHasher, Hash, Hasher};
use fc_core::templates::query::{TemplateListArgs, TemplateSummary, list};
use fc_core::templates::{SystemTemplate, TemplateRef, content_of, place::root_preview};

/// The templates suggested first, in this order (pen H-01 and D-01: a mood board, a brief, a plan).
pub(super) const FEATURED: [SystemTemplate; 3] =
    [SystemTemplate::MoodBoard, SystemTemplate::CreativeBrief, SystemTemplate::ProjectPlan];

/// One template and its root board, ready to draw small.
pub(super) struct ShelfEntry {
    pub summary: TemplateSummary,
    /// `None` when the template has no root board to show.
    pub preview: Option<Document>,
}

/// Every template in library order, with its preview. Lives in `DashboardState`.
#[derive(Default)]
pub(super) struct TemplateShelf {
    entries: Vec<ShelfEntry>,
    /// A fingerprint of the user's templates the entries were built for ([`user_templates_key`]); `None` before
    /// the first build.
    built_for: Option<u64>,
}

impl TemplateShelf {
    /// Every template, built when first asked for and again when the user's templates changed.
    pub(super) fn all(&mut self, ws: &Workspace) -> &[ShelfEntry] {
        self.refresh(ws);
        &self.entries
    }

    /// The featured templates that exist, in [`FEATURED`] order.
    pub(super) fn featured(&mut self, ws: &Workspace) -> Vec<&ShelfEntry> {
        self.refresh(ws);
        FEATURED
            .iter()
            .filter_map(|system| {
                let wanted = TemplateRef::System(*system);
                self.entries.iter().find(|entry| entry.summary.template == wanted)
            })
            .collect()
    }

    fn refresh(&mut self, ws: &Workspace) {
        let user_templates = user_templates_key(ws);
        if self.built_for == Some(user_templates) {
            return;
        }
        self.entries = list(ws, &TemplateListArgs::default())
            .into_iter()
            .map(|summary| {
                let content = content_of(ws, summary.template);
                let preview = content.and_then(|content| root_preview(&content, true));
                ShelfEntry { summary, preview }
            })
            .collect();
        self.built_for = Some(user_templates);
    }
}

/// A fingerprint of what the shelf shows of the user's templates: id, name, description and category. Hashing them
/// each frame costs no allocation; their content (the boards) changes only with a new id.
fn user_templates_key(ws: &Workspace) -> u64 {
    let mut hasher = DefaultHasher::new();
    for template in &ws.templates.templates {
        (template.id, &template.name, &template.description, template.category).hash(&mut hasher);
    }
    hasher.finish()
}
