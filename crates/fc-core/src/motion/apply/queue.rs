//! `motion_apply`'s render queue edits after an item is in the queue (MO23.2, MO23.3, MO23.4.1, MO23.6): change
//! what one item renders and how, reorder, duplicate. Adding and removing are in `apply.rs`.

use super::{Result, Run};
use crate::motion::markers::RangeInput;
use crate::motion::output::{self, ExportFormat, FixedSize, Overwrite, Quality};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Changes a render queue item (Motion: its row in the Render queue tab): what it renders (`range`: `"whole"`,
/// `"work_area"`, `{"from_marker": "Intro end", "to_marker": "Loop end"}` or `{"start_ms": 600, "end_ms": 1800}`),
/// its checkbox, frame rate, resolution, quality, output modules, folder, file name and what to do when a file
/// already exists. Fields left out stay; the ones marked "`null` clears" go back to what the composition says.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderQueueUpdate {
    /// The item's id (`render_queue_add` gave it).
    pub id: u64,
    #[serde(default)]
    pub range: Option<RangeInput>,
    /// The first output module's format.
    #[serde(default)]
    pub format: Option<ExportFormat>,
    /// × the frame's size, 0.25–4.
    #[serde(default)]
    pub scale: Option<f32>,
    /// The render checkbox: unchecked items are skipped by `render_queue_render` unless named in `ids`.
    #[serde(default)]
    pub enabled: Option<bool>,
    /// Frames per second for this item only, 1–240. `null` clears it (the composition's fps).
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub fps: Option<Option<f32>>,
    /// `best` (default), `good` or `draft`.
    #[serde(default)]
    pub quality: Option<Quality>,
    /// An exact size, `{"width": 1080, "height": 1080, "mode": "fit" | "crop"}`, instead of `scale`. `null`
    /// clears it.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub fixed_size: Option<Option<FixedSize>>,
    /// The other output modules: more formats written from the same frames, after `format`'s. `[]` leaves one.
    #[serde(default)]
    pub extra_formats: Option<Vec<ExportFormat>>,
    /// A folder inside the project, such as `renders/ads` (never an absolute path). `null` clears it (`renders`).
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub folder: Option<Option<String>>,
    /// The file name without extension, with variables: `{composition}`, `{format}`, `{width}`, `{height}`,
    /// `{size}`, `{fps}`, `{scale}`, `{date}`. `null` clears it (the composition's name).
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub name: Option<Option<String>>,
    /// What to do when a file exists: `ask` (the render stops and says which), `replace`, `rename` (keep both) or
    /// `skip`.
    #[serde(default)]
    pub overwrite: Option<Overwrite>,
    /// Motion blur for this item only (MO23.2): `true` or `false` replaces the composition's switch for this
    /// render; `null` goes back to following it. Layers still need their own switch on.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub has_motion_blur: Option<Option<bool>>,
}

/// Moves a render queue item (Motion: drag a row, or the row menu's Move up and Move down): to just before
/// another item, or to the end of the queue.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderQueueMove {
    pub id: u64,
    /// The item it goes before. Default: the end of the queue.
    #[serde(default)]
    pub before: Option<u64>,
}

/// Copies render queue items with the same settings (Motion: the row menu's Duplicate; also how a done item
/// renders again). Each copy sits right after its original, checked, with the next free id. Returns the new ids
/// in `items`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderQueueDuplicate {
    pub ids: Vec<u64>,
}

impl Run<'_> {
    fn queue_position(&self, id: u64) -> Result<usize> {
        self.render_queue
            .iter()
            .position(|item| item.id == id)
            .ok_or_else(|| format!("render queue item {id} does not exist"))
    }

    pub(super) fn render_queue_update(&mut self, update: &RenderQueueUpdate) -> Result<()> {
        let position = self.queue_position(update.id)?;
        // The item names its composition by `Composition::id`, so a frame's second composition is found too.
        let composition_id = self.render_queue[position].composition;
        if let Some(range) = &update.range {
            let composition = self
                .compositions
                .iter()
                .find(|composition| composition.id() == composition_id)
                .ok_or("the item's composition is missing")?;
            self.render_queue[position].range = range.resolve(composition)?;
        }
        let item = &mut self.render_queue[position];
        if let Some(scale) = update.scale {
            item.scale = output::check_scale(scale)?;
        }
        if let Some(format) = update.format {
            item.format = format;
        }
        if let Some(enabled) = update.enabled {
            item.enabled = enabled;
        }
        if let Some(fps) = update.fps {
            item.fps = fps.map(output::check_fps).transpose()?;
        }
        if let Some(quality) = update.quality {
            item.quality = quality;
        }
        if let Some(fixed_size) = update.fixed_size {
            item.fixed_size = fixed_size.map(FixedSize::checked).transpose()?;
        }
        if let Some(formats) = &update.extra_formats {
            item.extra_formats = output::check_modules(formats)?;
        }
        if let Some(folder) = &update.folder {
            item.folder = folder.as_deref().map(output::check_folder).transpose()?;
        }
        if let Some(name) = &update.name {
            item.name = name.as_deref().map(output::check_template).transpose()?;
        }
        if let Some(overwrite) = update.overwrite {
            item.overwrite = overwrite;
        }
        if let Some(has_motion_blur) = update.has_motion_blur {
            item.has_motion_blur = has_motion_blur;
        }
        // The first module's format is not also an extra one.
        let first = item.format;
        item.extra_formats.retain(|format| *format != first);
        Ok(())
    }

    pub(super) fn render_queue_move(&mut self, moved: &RenderQueueMove) -> Result<()> {
        let from = self.queue_position(moved.id)?;
        if moved.before == Some(moved.id) {
            return Ok(());
        }
        let before = moved.before.map(|id| self.queue_position(id)).transpose()?;
        let item = self.render_queue.remove(from);
        // Taking the item out shifts what came after it.
        let to = match before {
            Some(position) if position > from => position - 1,
            Some(position) => position,
            None => self.render_queue.len(),
        };
        self.render_queue.insert(to, item);
        Ok(())
    }

    pub(super) fn render_queue_duplicate(&mut self, duplicate: &RenderQueueDuplicate) -> Result<()> {
        if duplicate.ids.is_empty() {
            return Err("name at least one item in `ids`".into());
        }
        for id in &duplicate.ids {
            let position = self.queue_position(*id)?;
            if self.render_queue.len() >= output::MAX_QUEUE_ITEMS {
                return Err(format!("the render queue holds at most {} items", output::MAX_QUEUE_ITEMS));
            }
            let next_free = self.render_queue.iter().map(|item| item.id).max().map_or(1, |id| id.saturating_add(1));
            let mut copy = self.render_queue[position].clone();
            copy.id = next_free;
            copy.enabled = true;
            self.render_queue.insert(position + 1, copy);
            self.queued.push(next_free);
        }
        Ok(())
    }
}
