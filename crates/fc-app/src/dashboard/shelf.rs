//! The templates Home offers: the three shown on an empty Home and an empty project (H-01, D-01), the starting
//! points of the new project modal (H-05) and the Templates section. Each template's root board is laid out once,
//! for its thumbnail, and rebuilt only when the user's own templates change.

use fc_core::{Document, Workspace};
use fc_core::ids::TemplateId;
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
    /// The user's templates (id and name) the entries were built for; `None` before the first build.
    built_for: Option<Vec<(TemplateId, String)>>,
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
        let user_templates: Vec<(TemplateId, String)> =
            ws.templates.templates.iter().map(|found| (found.id, found.name.clone())).collect();
        if self.built_for.as_ref() == Some(&user_templates) {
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
