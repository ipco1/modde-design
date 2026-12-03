//! Reading templates and guides (DR9.1.1 search and filter, DR16.4.8 the library and the guides' backs for agents,
//! DR9.4.7 a guide's context): `template_list`, `template_read` and `guide_read`. The app answers the same
//! questions live through [`TemplateQuery`].

use super::suggest::{TemplateSuggestArgs, suggest_for_board};
use super::system::SystemTemplate;
use super::{TemplateCategory, TemplateContent, TemplateOrigin, TemplateRef, content_of};
use crate::ids::GuideId;
use crate::items::clip::item_plain_text;
use crate::kinds::guide::{self, Progress, StepBack, StepFront};
use crate::model::{Document, Id};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Lists the template library (the library window's grid): the system templates, then your own, filtered like
/// the window's search field and category list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateListArgs {
    /// Words to find in a template's name, description or category. Empty lists everything.
    #[serde(default)]
    pub search: String,
    #[serde(default)]
    pub category: Option<TemplateCategory>,
    /// `system` for the library's own templates, `user` for the ones you saved.
    #[serde(default)]
    pub origin: Option<TemplateOrigin>,
}

/// One template as the library lists it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateSummary {
    /// Pass this to `template_apply` and `template_read`.
    pub template: TemplateRef,
    pub name: String,
    pub description: String,
    pub category: TemplateCategory,
    pub origin: TemplateOrigin,
    /// Boards the template holds, its root included.
    pub boards: usize,
    pub cards: usize,
    /// Cards left out when applied without sample content.
    pub sample_cards: usize,
    /// Guide steps (0 for a template that isn't a guide).
    pub steps: usize,
}

/// Reads a template's content (the library's preview): each board's cards with their kind and text, which ones
/// are sample content, and for a guide every step's front and back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateReadArgs {
    pub template: TemplateRef,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateView {
    pub summary: TemplateSummary,
    pub boards: Vec<TemplateBoardView>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateBoardView {
    pub name: String,
    pub cards: Vec<TemplateCardView>,
    /// The guides on this board, with their steps.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<GuideView>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateCardView {
    /// "Note", "Wall", "To-do"...
    pub kind: String,
    /// The card's words as plain text (empty for images and shapes).
    pub text: String,
    pub is_sample: bool,
}

/// Reads the step-by-step guides on a board (DR9.4.7): each guide's steps in order with their front (the user's
/// work) and back (the guide: why, how, questions, examples, exercise), progress, and the first step not done
/// yet, so an agent can help with the step the user is on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GuideReadArgs {
    pub board: BoardId,
    /// One guide only. Default: every guide on the board.
    #[serde(default)]
    pub guide: Option<GuideId>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GuideView {
    pub guide: GuideId,
    pub name: String,
    pub progress: Progress,
    /// Position (1-based) of the first step not done, `None` when every step is done.
    pub current_step: Option<usize>,
    pub steps: Vec<StepView>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StepView {
    /// The step card's item id (edit it with `guide_step_update`).
    pub item: Id,
    /// 1-based place among the guide's steps on the board.
    pub position: usize,
    pub front: StepFront,
    pub back: StepBack,
    pub is_done: bool,
    pub is_flipped: bool,
}

/// A read the app answers live (`remote::Request::Templates`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "query", rename_all = "snake_case")]
pub enum TemplateQuery {
    List(TemplateListArgs),
    Read(TemplateReadArgs),
    Guide(GuideReadArgs),
    Suggest(TemplateSuggestArgs),
}

/// Answers a query as JSON, for the live socket and fc-mcp.
pub fn run(ws: &Workspace, query: &TemplateQuery) -> Result<Value, String> {
    let to_json = |value: Result<Value, serde_json::Error>| value.map_err(|e| e.to_string());
    match query {
        TemplateQuery::List(args) => to_json(serde_json::to_value(list(ws, args))),
        TemplateQuery::Read(args) => to_json(serde_json::to_value(read(ws, args.template)?)),
        TemplateQuery::Suggest(args) => to_json(serde_json::to_value(suggest_for_board(ws, args.board)?)),
        TemplateQuery::Guide(args) => {
            let Some(board) = ws.board(args.board) else { return Err(format!("board {} does not exist", args.board)) };
            to_json(serde_json::to_value(guides(&board.doc, args.guide)))
        }
    }
}

/// The library, filtered: system templates first, then the user's in the order they were saved.
pub fn list(ws: &Workspace, args: &TemplateListArgs) -> Vec<TemplateSummary> {
    let system = SystemTemplate::ALL.into_iter().map(|template| {
        let info = template.info();
        let content = super::system::content(template);
        summary(TemplateRef::System(template), info.name, info.description, info.category, &content)
    });
    let user = ws.templates.templates.iter().map(|template| {
        let reference = TemplateRef::User(template.id);
        summary(reference, &template.name, &template.description, template.category, &template.content.0)
    });
    let words: Vec<String> = args.search.split_whitespace().map(str::to_lowercase).collect();
    let matches = |found: &TemplateSummary| {
        let is_category = args.category.is_none_or(|category| category == found.category);
        let is_origin = args.origin.is_none_or(|origin| origin == found.origin);
        let haystack = format!("{} {} {}", found.name, found.description, found.category.label()).to_lowercase();
        is_category && is_origin && words.iter().all(|word| haystack.contains(word.as_str()))
    };
    system.chain(user).filter(matches).collect()
}

/// A template's content for reading. An error for a deleted template.
pub fn read(ws: &Workspace, template: TemplateRef) -> Result<TemplateView, String> {
    let Some(content) = content_of(ws, template) else { return Err(format!("template {template:?} does not exist")) };
    let (name, description, category) = match template {
        TemplateRef::System(system) => {
            let info = system.info();
            (info.name.to_owned(), info.description.to_owned(), info.category)
        }
        TemplateRef::User(id) => {
            let found = ws.templates.get(id).expect("content_of found it");
            (found.name.clone(), found.description.clone(), found.category)
        }
    };
    let summary = summary(template, &name, &description, category, &content);
    let boards = content.boards.iter().map(|board| {
        let cards = board.doc.items.iter().map(|item| TemplateCardView {
            kind: item.kind.label().to_owned(),
            text: item_plain_text(item).unwrap_or_default(),
            is_sample: board.sample_items.contains(&item.id),
        });
        TemplateBoardView { name: board.name.clone(), cards: cards.collect(), guides: guides(&board.doc, None) }
    });
    Ok(TemplateView { summary, boards: boards.collect() })
}

/// The guides on a board (or only `only`), with their steps in order.
pub fn guides(doc: &Document, only: Option<GuideId>) -> Vec<GuideView> {
    let wanted = guide::guides_on(doc).into_iter().filter(|found| only.is_none_or(|only| only == *found));
    wanted.map(|id| guide_view(doc, id)).collect()
}

fn guide_view(doc: &Document, id: GuideId) -> GuideView {
    let steps: Vec<StepView> = guide::steps_of(doc, id)
        .into_iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let step = guide::step(item)?;
            Some(StepView {
                item: item.id,
                position: index + 1,
                front: step.front.clone(),
                back: step.back.clone(),
                is_done: step.is_done,
                is_flipped: step.is_flipped,
            })
        })
        .collect();
    let name = guide::steps_of(doc, id).first().and_then(|item| guide::step(item)).map(|step| step.guide_name.clone());
    let current_step = steps.iter().find(|step| !step.is_done).map(|step| step.position);
    GuideView { guide: id, name: name.unwrap_or_default(), progress: guide::progress(doc, id), current_step, steps }
}

/// One template as the library lists it. `None` for a deleted template.
pub(super) fn summary_of(ws: &Workspace, template: TemplateRef) -> Option<TemplateSummary> {
    let content = content_of(ws, template)?;
    match template {
        TemplateRef::System(system) => {
            let info = system.info();
            Some(summary(template, info.name, info.description, info.category, &content))
        }
        TemplateRef::User(id) => {
            let found = ws.templates.get(id)?;
            Some(summary(template, &found.name, &found.description, found.category, &content))
        }
    }
}

fn summary(
    template: TemplateRef,
    name: &str,
    description: &str,
    category: TemplateCategory,
    content: &TemplateContent,
) -> TemplateSummary {
    let steps = content.boards.iter().flat_map(|board| &board.doc.items).filter(|item| guide::step(item).is_some());
    TemplateSummary {
        template,
        name: name.to_owned(),
        description: description.to_owned(),
        category,
        origin: template.origin(),
        boards: content.boards.len(),
        cards: content.item_count(),
        sample_cards: content.sample_count(),
        steps: steps.count(),
    }
}
