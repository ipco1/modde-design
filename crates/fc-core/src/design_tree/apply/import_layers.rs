//! The `import_layers` operation of `design_apply` (I7.4, C12.1, I7.3): a web page, an SVG file or a neutral tree of
//! layers becomes layers of the design space, in one undo step with the rest of the call.
//!
//! The conversion is `crate::import_layers`, pure text to a tree of nodes. This file inserts that tree like an
//! `insert` would, then gives the path rectangles (a rectangle with a key the converter named) their points, which
//! `insert` can't draw. The operation takes the text, not an address: the pictures a page needs were downloaded
//! before the call (`fc_net::web_import`) and come in `assets`, so the call itself never touches the network and
//! means the same thing on every machine (MCP parity, sync).

use super::{Result, Run};
use crate::design_tree::{NodeRef, NodeSpec};
use crate::import_layers::{self, ImportedImage, LayerSource, LayerTree, PathShape, SvgOptions, WebOptions, WebPage};
use crate::model::{ItemKind, PathPoint, Rgba};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Imports a web page, an SVG or a ready tree of layers as Design layers: "Import web page…" and "Import SVG as
/// layers…" in the canvas menu, "Convert to layers" on an SVG card, and pasting SVG or HTML from another tool. A page's
/// blocks are frames, flex and grid are auto layout, text is text layers, pictures are image layers (give the
/// downloaded ones in `assets`); an SVG's shapes are rectangles, ellipses and bezier paths. Returns the new root as
/// `key` when given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImportLayersOp {
    pub source: LayerSource,
    /// The frame or group the layers go in; leave out for the board itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<NodeRef>,
    /// The top-left corner, relative to `parent` (the board's origin at the top level). Default: free space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    /// A page's window width (default 1280), or an SVG frame's width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    /// An SVG frame's height. Without it the file's proportions are kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    /// The page's pictures already stored, by the address the page uses (`fc_net::web_import` makes it).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub assets: BTreeMap<String, ImportedImage>,
    /// An existing node (an SVG card) the layers take the place and size of; it is deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replace: Option<NodeRef>,
    /// A local name for the imported root, for later operations (`"@page"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

impl ImportLayersOp {
    /// An import of `source` placed in free space on the board.
    pub fn new(source: LayerSource) -> ImportLayersOp {
        ImportLayersOp {
            source,
            parent: None,
            x: None,
            y: None,
            width: None,
            height: None,
            assets: BTreeMap::new(),
            replace: None,
            key: None,
        }
    }
}

/// Most points one path layer has (the pen path's own limit).
const MAX_PATH_POINTS: usize = crate::vector::MAX_POINTS;

impl Run<'_> {
    pub(super) fn import_layers(&mut self, op: &ImportLayersOp) -> Result<()> {
        let (holder, index, replaced, card) = match &op.replace {
            Some(node) => {
                let id = self.resolve(node)?;
                self.refuse_inside_instance(id, "replace")?;
                let holder = self.holder_of(id);
                let index = self.index_in_holder(id);
                let item = self.doc.item(id).ok_or_else(|| format!("node {id} does not exist on this board"))?;
                let size = item.transform.size;
                let corner = item.transform.pos - size * 0.5 - self.origin(holder);
                (holder, index, Some(id), Some((corner, size)))
            }
            None => (self.holder_from(op.parent.as_ref())?, None, None, None),
        };

        let converted = match &op.source {
            LayerSource::Html { html, stylesheets, base_url } => {
                let page = WebPage { html: html.clone(), stylesheets: stylesheets.clone(), base_url: base_url.clone() };
                import_layers::convert_html(&page, &WebOptions { width: op.width }, &op.assets).map_err(|error| error.0)?.tree
            }
            LayerSource::Svg { svg } => {
                let size = card.map(|(_, size)| size);
                let options = SvgOptions {
                    width: op.width.or(size.map(|size| size.x)),
                    height: op.height.or(size.map(|size| size.y)),
                    current_color: Rgba::rgb(0, 0, 0),
                    key_prefix: "svg_".to_owned(),
                    name: None,
                };
                import_layers::convert_svg(svg, &options).map_err(|error| error.0)?.tree
            }
            LayerSource::Tree(tree) => tree.clone(),
        };
        let LayerTree { mut root, paths } = converted;
        let paths = rekey(&mut root, &format!("import{}_", self.created.len()), paths);
        check_paths(&paths)?;

        if let Some(x) = op.x.or(card.map(|(corner, _)| corner.x)) {
            root.props.x = Some(x);
        }
        if let Some(y) = op.y.or(card.map(|(corner, _)| corner.y)) {
            root.props.y = Some(y);
        }
        if op.key.is_some() {
            root.key = op.key.clone();
        }
        if let Some(id) = replaced {
            self.delete(id);
        }
        self.insert(holder, index, &root)?;
        for (key, shape) in &paths {
            let Some(id) = self.keys.remove(key) else { continue };
            let Some(item) = self.doc.item_mut(id) else { continue };
            let center = item.transform.size * 0.5;
            let points: Vec<PathPoint> =
                shape.points.iter().map(|point| PathPoint { p: point.p - center, handle: point.handle }).collect();
            item.kind = ItemKind::Path { points, closed: shape.closed };
            item.key = None;
        }
        Ok(())
    }
}

/// Gives every path rectangle's key a prefix that is this operation's own, so two imports in one call (or a key the
/// tree's author chose) can't meet.
fn rekey(root: &mut NodeSpec, prefix: &str, paths: BTreeMap<String, PathShape>) -> BTreeMap<String, PathShape> {
    let mut renamed = BTreeMap::new();
    let mut remaining = paths;
    rekey_node(root, prefix, &mut remaining, &mut renamed);
    renamed
}

fn rekey_node(
    node: &mut NodeSpec,
    prefix: &str,
    remaining: &mut BTreeMap<String, PathShape>,
    renamed: &mut BTreeMap<String, PathShape>,
) {
    if let Some(key) = node.key.clone()
        && let Some(shape) = remaining.remove(&key)
    {
        let new_key = format!("{prefix}{key}");
        node.key = Some(new_key.clone());
        renamed.insert(new_key, shape);
    }
    for child in &mut node.children {
        rekey_node(child, prefix, remaining, renamed);
    }
}

/// A tree comes from outside: its paths are bounded and finite.
fn check_paths(paths: &BTreeMap<String, PathShape>) -> Result<()> {
    for (key, shape) in paths {
        if shape.points.len() < 2 || shape.points.len() > MAX_PATH_POINTS {
            return Err(format!("path `{key}` has {} points; a path has 2 to {MAX_PATH_POINTS}", shape.points.len()));
        }
        let is_finite = shape.points.iter().all(|point| {
            [point.p.x, point.p.y, point.handle.x, point.handle.y].iter().all(|value| value.is_finite() && value.abs() < 1.0e6)
        });
        if !is_finite {
            return Err(format!("path `{key}` has points that are not finite numbers within ±1,000,000"));
        }
    }
    Ok(())
}
