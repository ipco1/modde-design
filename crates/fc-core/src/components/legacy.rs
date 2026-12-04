//! Opening files written before overrides lived on the parts. An instance used to keep a patch map keyed by layer
//! name path (`overrides`) and a patch of its own look (`own`); its parts held the patched values already, because
//! the last sync had applied them. So nothing is rewritten: each patch that still finds its part marks the groups
//! it named, where the part differs from the node it mirrors, as overridden. A path that finds no part is dropped
//! and counted.

use super::{ComponentRole, Group, Override, Tree, groups, instance};
use crate::design_tree::spec::NodeProps;
use crate::model::{Document, Id};

/// What converting one board's old overrides did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Converted {
    /// Patches that found their part.
    pub kept: usize,
    /// Patches whose path found no part (a layer renamed or removed since): dropped.
    pub dropped: usize,
}

/// The groups a patch names.
fn groups_of(props: &NodeProps) -> Vec<Group> {
    let named = [
        (Group::Name, props.name.is_some()),
        (
            Group::Size,
            props.width.is_some() || props.height.is_some() || props.min_width.is_some() || props.max_width.is_some(),
        ),
        (Group::Opacity, props.opacity.is_some()),
        (Group::Visible, props.visible.is_some()),
        (Group::Fill, props.fill.is_some() || props.fills.is_some()),
        (
            Group::Stroke,
            props.stroke.is_some()
                || props.strokes.is_some()
                || props.stroke_width.is_some()
                || props.stroke_widths.is_some(),
        ),
        (Group::Effects, props.effects.is_some()),
        (Group::Corners, props.radius.is_some() || props.corner_radii.is_some()),
        (Group::Clip, props.clip.is_some()),
        (
            Group::Layout,
            props.gap.is_some() || props.padding.is_some() || props.align.is_some() || props.justify.is_some(),
        ),
        (Group::Text, props.text.is_some() || props.rich_text.is_some()),
        (
            Group::Typography,
            props.font_size.is_some()
                || props.font_family.is_some()
                || props.font_weight.is_some()
                || props.line_height.is_some()
                || props.letter_spacing.is_some()
                || props.text_align.is_some()
                || props.vertical_align.is_some()
                || props.text_growth.is_some()
                || props.text_style.is_some(),
        ),
        (Group::TextColor, props.color.is_some()),
        (Group::Icon, props.icon.is_some()),
        (Group::Media, props.asset.is_some()),
        (Group::Mode, props.mode.is_some()),
    ];
    named.into_iter().filter(|(_, is_named)| *is_named).map(|(group, _)| group).collect()
}

fn groups_of_override(edit: &Override) -> Vec<Group> {
    let mut found = groups_of(&edit.props);
    if edit.component.is_some() || !edit.variant.is_empty() {
        found.push(Group::Swap);
    }
    if !edit.properties.is_empty() {
        found.push(Group::Props);
    }
    found
}

/// Marks the overridden groups of every instance and part that an old patch named, then drops the patches.
pub(crate) fn convert(doc: &mut Document) -> Converted {
    let has_old = doc.items.iter().any(|item| {
        instance(item).is_some_and(|inner| !inner.legacy_overrides.is_empty() || inner.legacy_own != NodeProps::default())
    });
    if !has_old {
        return Converted::default();
    }
    let tree = Tree::of(doc);
    let mut converted = Converted::default();
    let mut marks: Vec<(Id, Group)> = Vec::new();
    for item in &doc.items {
        let Some(inner) = instance(item) else { continue };
        let own_groups = groups_of(&inner.legacy_own);
        if !own_groups.is_empty() {
            let main = doc.item(inner.main);
            for group in own_groups {
                if main.is_some_and(|main| !groups::is_equal(item, main, group)) {
                    marks.push((item.id, group));
                }
            }
            converted.kept += 1;
        }
        for (path, edit) in &inner.legacy_overrides {
            let Some(target) = tree.find(doc, item.id, path).and_then(|id| doc.item(id)) else {
                converted.dropped += 1;
                continue;
            };
            converted.kept += 1;
            let Some(source) = source_of(doc, target) else { continue };
            for group in groups_of_override(edit) {
                if !groups::is_equal(target, source, group) {
                    marks.push((target.id, group));
                }
            }
        }
    }
    for (id, group) in marks {
        if let Some(item) = doc.item_mut(id) {
            super::watch::overridden_mut(item).insert(group);
        }
    }
    for item in doc.items.iter_mut() {
        if let Some(ComponentRole::Instance(inner)) = &mut item.component {
            inner.legacy_own = NodeProps::default();
            inner.legacy_overrides.clear();
        }
    }
    converted
}

fn source_of<'a>(doc: &'a Document, item: &crate::model::Item) -> Option<&'a crate::model::Item> {
    match item.component.as_ref()? {
        ComponentRole::Part(part) => doc.item(part.source),
        ComponentRole::Instance(inner) => doc.item(inner.source.unwrap_or(inner.main)),
        ComponentRole::Main(_) | ComponentRole::Set(_) => None,
    }
}
