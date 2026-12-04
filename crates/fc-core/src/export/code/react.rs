//! The React writer of the code export (K3.3): the design as `.tsx` files, from the same tree of elements as the
//! HTML export (`Builder::element`), with the instances of main components written as component calls.
//!
//! - **A page component** (`Home.tsx`, named after the exported node) with the whole design as JSX.
//! - **One component per main component the page uses** (`Button.tsx`). A component set is one component: its
//!   variants are the set's mains, and a stand-alone main is a component with no variants.
//! - **Props** come from the component's properties, as Figma's panel lists them: a boolean shows or hides its
//!   node (`showIcon?: boolean`), a text sets a text node's words (`label?: string`), an instance swap picks the
//!   component a nested instance shows (`icon?: ComponentType<{ className?: string }>`). Each has the property's
//!   default as its default value.
//! - **Variants** are a union type per axis (`export type ButtonState = "default" | "hover"`) and an optional prop
//!   of that type; the component returns the main that has those values (the first main of the set is the default).
//! - **`children`** goes where the component has a slot (see [`is_slot`]), and an instance's content for the slot
//!   is what the page puts between the tags.
//! - **Classes.** The elements keep the CSS classes of the HTML export, in one `react/styles.css`. A component's
//!   root takes a `className` prop so the page can place it (`position`, `left`, `flex`…); the root's own rule is
//!   written with `:where()` so the page's rule always wins whatever the order of the file.
//!
//! What an instance changes that is not a property or a variant (an override of a part, its own fill) is not a
//! prop: the component draws its main, and a note says what was dropped.
// ponytail: styles are one global `styles.css` that every `.tsx` imports. CSS modules would scope the classes per
// component, but a placement rule has to name the instance's class in the *page's* module and the component's own
// in its own; swap in modules if class names clash with the app's.
// ponytail: an SVG (icon, vector, SVG file) is `dangerouslySetInnerHTML` inside a `display: contents` wrapper:
// exact, but not JSX the designer can edit by hand. Convert the markup to JSX if that is wanted.

use super::{Body, Builder, Element, Placement, ReactFile, Tag, emit};
use crate::auto_layout::AutoLayout;
use crate::command::CommandError;
use crate::components::{self, ComponentProperty, ComponentRole, PropertyKind, PropertyValue, Tree};
use crate::design_tree::{self, spec::NodeProps};
use crate::model::{Document, Id, Item, ItemKind};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write;

/// Words a prop or a variable can't be named.
const RESERVED: &[&str] = &[
    "await", "break", "case", "catch", "class", "className", "children", "const", "continue", "debugger", "default",
    "delete", "do", "else", "enum", "export", "extends", "false", "finally", "for", "function", "if", "implements",
    "import", "in", "instanceof", "interface", "let", "new", "null", "package", "private", "protected", "public",
    "return", "static", "super", "switch", "this", "throw", "true", "try", "typeof", "var", "void", "while", "yield",
];

/// Whether a frame of a main component is a slot: the place instances fill with their own content, written as
/// `{children}`.
// ponytail: the slots track adds the model for this (a flag on the frame, or a component role). Until that lands
// no frame is a slot, so no component has `children`; the rest of this file already handles a slot (the prop, the
// `{children}` in the JSX, an instance's content passed between the tags). Wire this one function after the merge.
fn is_slot(_item: &Item) -> bool {
    false
}

/// What the React walk of a [`Builder`] keeps: the components found and what each element is in JSX.
pub(super) struct State {
    tree: Tree,
    page_name: String,
    /// Names taken in the `.tsx` files: the page, the components and their variant types.
    names: BTreeSet<String>,
    found: Vec<Component>,
    by_main: HashMap<Id, usize>,
    /// The class of the element each design node was written as, so a property finds the node it drives.
    pub(super) classes: HashMap<Id, String>,
    /// What an element is in JSX, by its class (classes are unique in one export).
    nodes: HashMap<String, NodeBinding>,
}

#[derive(Clone)]
struct Component {
    name: String,
    /// The mains of the set, the default first; one for a stand-alone main.
    variants: Vec<Variant>,
    axes: Vec<Axis>,
    props: Vec<PropDef>,
    has_slot: bool,
}

#[derive(Clone)]
struct Variant {
    main: Id,
    values: BTreeMap<String, String>,
}

/// One variant property of a set (`state`): its prop and its union type.
#[derive(Clone)]
struct Axis {
    name: String,
    ident: String,
    type_name: String,
    values: Vec<String>,
    default: String,
}

/// One component property as a prop.
#[derive(Clone)]
struct PropDef {
    ident: String,
    property: ComponentProperty,
    /// For an instance swap: the component its default is.
    swap_default: Option<String>,
}

#[derive(Default)]
struct NodeBinding {
    /// The element is a call of a component.
    usage: Option<Usage>,
    /// The prop that sets the words of the text.
    text: Option<String>,
    /// The prop that shows or hides the element.
    visible: Option<String>,
    /// The prop that holds the component the element shows (its local name, and whether it can be missing).
    swap: Option<(String, bool)>,
    is_slot: bool,
}

struct Usage {
    component: String,
    props: Vec<(String, Prop)>,
}

enum Prop {
    Text(String),
    Bool(bool),
    Component(String),
}

/// What the React walk gives back: the files, and the elements the stylesheet has rules for.
pub(super) struct Built {
    pub files: Vec<ReactFile>,
    /// Every component's variant roots (their root rules go first and weak), then the page.
    pub roots: Vec<Element>,
    /// How many of `roots` are component roots.
    pub component_roots: usize,
}

impl State {
    pub(super) fn new(doc: &Document, page_title: &str) -> State {
        let page_name = pascal(page_title);
        State {
            tree: Tree::of(doc),
            names: BTreeSet::from([page_name.clone()]),
            page_name,
            found: Vec::new(),
            by_main: HashMap::new(),
            classes: HashMap::new(),
            nodes: HashMap::new(),
        }
    }

    /// The component of main `main` (a variant of a set, or a stand-alone main), made the first time it is asked
    /// for. `None` when `main` is not a main component.
    fn component_of(&mut self, doc: &Document, main: Id) -> Option<usize> {
        if let Some(index) = self.by_main.get(&main) {
            return Some(*index);
        }
        let main_item = doc.item(main).filter(|item| components::is_main(item))?;
        let set = self
            .tree
            .parent
            .get(&main)
            .and_then(|parent| doc.item(*parent))
            .filter(|parent| matches!(parent.component, Some(ComponentRole::Set(_))));
        let (title, mains) = match set {
            Some(set) => (set.name.clone(), mains_of(doc, &self.tree, set.id)),
            None => (main_item.name.clone(), vec![main]),
        };
        let variants: Vec<Variant> = mains
            .iter()
            .filter_map(|id| match doc.item(*id)?.component.as_ref()? {
                ComponentRole::Main(data) => Some(Variant { main: *id, values: data.variant.clone() }),
                _ => None,
            })
            .collect();
        let index = self.found.len();
        let name = unique(&mut self.names, &pascal(&title));
        for variant in &variants {
            self.by_main.insert(variant.main, index);
        }
        let has_slot = variants.iter().any(|variant| {
            self.tree.descendants(variant.main).into_iter().any(|id| doc.item(id).is_some_and(is_slot))
        });
        // The component is registered before its props are worked out: a swap default can lead back to it.
        self.found.push(Component {
            name: name.clone(),
            variants: variants.clone(),
            axes: Vec::new(),
            props: Vec::new(),
            has_slot,
        });
        let mut taken = BTreeSet::new();
        let axes: Vec<Axis> = axes_of(&variants)
            .into_iter()
            .map(|(axis, values, default)| Axis {
                ident: unique(&mut taken, &camel(&axis)),
                type_name: unique(&mut self.names, &format!("{name}{}", pascal(&axis))),
                name: axis,
                values,
                default,
            })
            .collect();
        let mut props: Vec<PropDef> = Vec::new();
        for variant in &variants {
            for property in own_properties(doc, &self.tree, variant.main) {
                if props.iter().all(|known| known.property.name != property.name) {
                    let ident = unique(&mut taken, &camel(&property.name));
                    props.push(PropDef { ident, property, swap_default: None });
                }
            }
        }
        for prop in &mut props {
            if let (PropertyKind::InstanceSwap, PropertyValue::Component(default)) =
                (prop.property.kind, &prop.property.default)
            {
                prop.swap_default = self.component_of(doc, *default).map(|found| self.found[found].name.clone());
            }
        }
        self.found[index].axes = axes;
        self.found[index].props = props;
        Some(index)
    }
}

/// The mains a main or a set stands for: the set's variants in tree order, or the main itself.
fn mains_of(doc: &Document, tree: &Tree, id: Id) -> Vec<Id> {
    match doc.item(id).and_then(components::role) {
        Some(ComponentRole::Set(_)) => {
            tree.children_of(id).iter().copied().filter(|child| doc.item(*child).is_some_and(components::is_main)).collect()
        }
        Some(ComponentRole::Main(_)) => vec![id],
        _ => Vec::new(),
    }
}

/// The properties of a main: its own, else its set's.
fn own_properties(doc: &Document, tree: &Tree, main: Id) -> Vec<ComponentProperty> {
    if let Some(ComponentRole::Main(data)) = doc.item(main).and_then(components::role)
        && !data.properties.is_empty()
    {
        return data.properties.clone();
    }
    match tree.parent.get(&main).and_then(|set| doc.item(*set)).and_then(components::role) {
        Some(ComponentRole::Set(set)) => set.properties.clone(),
        _ => Vec::new(),
    }
}

/// The axes of a set's variants, by name: every value in the order met, and the first variant's as the default.
fn axes_of(variants: &[Variant]) -> Vec<(String, Vec<String>, String)> {
    let names: BTreeSet<&String> = variants.iter().flat_map(|variant| variant.values.keys()).collect();
    names
        .into_iter()
        .map(|name| {
            let mut values: Vec<String> = Vec::new();
            for variant in variants {
                if let Some(value) = variant.values.get(name)
                    && !values.contains(value)
                {
                    values.push(value.clone());
                }
            }
            let default = variants[0].values.get(name).cloned().unwrap_or_else(|| values[0].clone());
            (name.clone(), values, default)
        })
        .collect()
}

/// The hidden nodes a boolean property turns on: they are written too, behind their prop.
fn hidden_targets(doc: &Document, tree: &Tree) -> HashSet<Id> {
    let mut targets = HashSet::new();
    for item in &doc.items {
        if !matches!(item.component, Some(ComponentRole::Main(_) | ComponentRole::Set(_))) {
            continue;
        }
        for main in mains_of(doc, tree, item.id) {
            for property in own_properties(doc, tree, main).iter().filter(|p| p.kind == PropertyKind::Boolean) {
                targets.extend(tree.find(doc, main, &property.target));
            }
        }
    }
    targets
}

/// The design nodes by parent, as the HTML walk has them, plus the hidden nodes a boolean property can show.
pub(super) fn children_map(doc: &Document) -> HashMap<Id, Vec<&Item>> {
    let shown_when_hidden = hidden_targets(doc, &Tree::of(doc));
    let mut children: HashMap<Id, Vec<&Item>> = HashMap::new();
    let nodes = doc.items.iter().filter(|child| child.parent.is_none());
    for child in nodes.filter(|child| !child.is_hidden || shown_when_hidden.contains(&child.id)) {
        if let Some(parent) = design_tree::tree_parent(child) {
            children.entry(parent).or_default().push(child);
        }
    }
    children
}

// ------------------------------------------------------------------ names

/// `Nav/Item card` → `NavItemCard`; a name with no letter first gets a `C`.
fn pascal(name: &str) -> String {
    let mut out = String::new();
    for word in name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty()) {
        let (first, rest) = word.split_at(1);
        out.push_str(&first.to_ascii_uppercase());
        out.push_str(rest);
    }
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, 'C');
    }
    out
}

/// `show icon` → `showIcon`.
fn camel(name: &str) -> String {
    let mut ident = pascal(name);
    ident[..1].make_ascii_lowercase();
    ident
}

/// `wanted`, or `wanted2`, `wanted3`… when it is taken or reserved; the result is taken.
fn unique(taken: &mut BTreeSet<String>, wanted: &str) -> String {
    let mut name = wanted.to_owned();
    let mut number = 1;
    while RESERVED.contains(&name.as_str()) || !taken.insert(name.clone()) {
        number += 1;
        name = format!("{wanted}{number}");
    }
    name
}

/// The local name of a swap prop, which JSX needs capitalised to call it.
fn swap_local(ident: &str) -> String {
    format!("{}Component", pascal(ident))
}

/// A string as a JavaScript literal.
fn js_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_owned())
}

// ------------------------------------------------------------------ the walk

impl<'a> Builder<'a> {
    /// An instance as a call of its component, with the page's placement of it as its class. `None` for anything
    /// else (and for an instance whose main is gone, which stays the frame it is).
    pub(super) fn component_usage(
        &mut self,
        item: &'a Item,
        placement: Placement<'_>,
    ) -> Result<Option<Element>, CommandError> {
        let Some(instance) = components::instance(item) else { return Ok(None) };
        let doc = self.doc;
        let Some(react) = self.react.as_mut() else { return Ok(None) };
        let Some(index) = react.component_of(doc, instance.main) else { return Ok(None) };
        let component = react.found[index].clone();
        self.count += 1;
        if self.count > super::MAX_NODES {
            return Err(CommandError(format!("a code export takes at most {} nodes", super::MAX_NODES)));
        }
        let props = self.usage_props(instance, &component);
        let children = self.slot_content(item, &component)?;
        let mut element = Element {
            class: self.class(item),
            tag: Tag::Div,
            styles: Vec::new(),
            attributes: Vec::new(),
            body: Body::Children(children),
        };
        self.place(&mut element, item, placement);
        // The component's root has the main's size; where the instance hugs or fills, its own rule says `auto`.
        for property in ["width", "height"] {
            if !element.styles.iter().any(|(name, _)| *name == property) {
                element.styles.push((property, "auto".into()));
            }
        }
        if item.transform.opacity < 1.0 {
            element.styles.push(("opacity", super::number(item.transform.opacity)));
        }
        if !instance.overrides.is_empty() {
            self.note(
                item.id,
                format!(
                    "{} override(s) of this instance's parts are not props of {}; it draws its main component",
                    instance.overrides.len(),
                    component.name
                ),
            );
        }
        if instance.own != NodeProps::default() {
            self.note(item.id, format!("changes made to this instance itself are not props of {}", component.name));
        }
        let react = self.react.as_mut().expect("the React walk has its state");
        react.classes.insert(item.id, element.class.clone());
        react.nodes.entry(element.class.clone()).or_default().usage = Some(Usage { component: component.name, props });
        Ok(Some(element))
    }

    /// The props an instance sets: the variant axes where it is not the default, and the property values that
    /// differ from their defaults.
    fn usage_props(&mut self, instance: &components::Instance, component: &Component) -> Vec<(String, Prop)> {
        let doc = self.doc;
        let mut props = Vec::new();
        let variant = component.variants.iter().find(|variant| variant.main == instance.main);
        for axis in &component.axes {
            if let Some(value) = variant.and_then(|variant| variant.values.get(&axis.name)).filter(|v| **v != axis.default)
            {
                props.push((axis.ident.clone(), Prop::Text(value.clone())));
            }
        }
        let react = self.react.as_mut().expect("the React walk has its state");
        for prop in &component.props {
            let Some(value) = instance.properties.get(&prop.property.name) else { continue };
            if *value == prop.property.default || !prop.property.accepts(value) {
                continue;
            }
            let value = match value {
                PropertyValue::Bool(is_on) => Prop::Bool(*is_on),
                PropertyValue::Text(text) => Prop::Text(text.clone()),
                PropertyValue::Component(main) => match react.component_of(doc, *main) {
                    Some(found) => Prop::Component(react.found[found].name.clone()),
                    None => continue,
                },
            };
            props.push((prop.ident.clone(), value));
        }
        props
    }

    /// What an instance puts in the component's slot: the children of the slot's mirror in the instance, written
    /// as the page's own elements.
    // ponytail: the first slot only; a component with two slots gets one `children` for both, since the model of
    // named slots is the slots track's.
    fn slot_content(&mut self, instance: &'a Item, component: &Component) -> Result<Vec<Element>, CommandError> {
        if !component.has_slot {
            return Ok(Vec::new());
        }
        let doc = self.doc;
        let Some(react) = self.react.as_ref() else { return Ok(Vec::new()) };
        let is_slot_part = |part: &Item| {
            matches!(&part.component, Some(ComponentRole::Part(of)) if doc.item(of.source).is_some_and(is_slot))
        };
        let slot = react.tree.descendants(instance.id).into_iter().filter_map(|id| doc.item(id)).find(|part| is_slot_part(*part));
        let Some(slot) = slot else { return Ok(Vec::new()) };
        let frame = match &slot.kind {
            ItemKind::Frame(frame) => Some(frame),
            _ => None,
        };
        let origin = slot.transform.pos - slot.transform.size * 0.5;
        let mut elements = Vec::new();
        for child in self.children.get(&slot.id).cloned().unwrap_or_default() {
            let settings = frame.and_then(|frame| frame.children.get(&child.id)).copied().unwrap_or_default();
            let layout: Option<&'a AutoLayout> = frame.and_then(|frame| frame.layout.as_ref());
            let placement = match layout {
                Some(layout) if !settings.is_absolute => Placement::Flow { layout, settings },
                _ => Placement::Free { origin },
            };
            elements.push(self.element(child, placement)?);
        }
        Ok(elements)
    }

    /// The elements of every variant of component `index`, with its properties bound to the nodes they drive.
    fn build_component(&mut self, index: usize) -> Result<Vec<Element>, CommandError> {
        let doc = self.doc;
        let component = self.react.as_ref().expect("the React walk has its state").found[index].clone();
        if component.variants.is_empty() {
            return Ok(Vec::new());
        }
        // Without axes the variants can't be told apart, so only the first is written.
        let shown = if component.axes.is_empty() { &component.variants[..1] } else { &component.variants[..] };
        let mut roots = Vec::new();
        for variant in shown {
            let Some(main) = doc.item(variant.main) else { continue };
            roots.push(self.element(main, Placement::Root)?);
            self.bind(&component, variant);
        }
        if shown.len() < component.variants.len() {
            self.note(
                component.variants[0].main,
                format!("{} has variants with no values to tell them apart; only the first is written", component.name),
            );
        }
        Ok(roots)
    }

    /// Ties each property of the component to the node its target names in this variant, and marks the slots.
    fn bind(&mut self, component: &Component, variant: &Variant) {
        let doc = self.doc;
        let react = self.react.as_mut().expect("the React walk has its state");
        let mut missing = Vec::new();
        for property in own_properties(doc, &react.tree, variant.main) {
            let Some(prop) = component.props.iter().find(|prop| prop.property.name == property.name) else { continue };
            let node = react.tree.find(doc, variant.main, &property.target);
            let Some(class) = node.and_then(|node| react.classes.get(&node)).cloned() else {
                missing.push(format!("property `{}` drives `{}`, which this variant does not have", property.name, property.target));
                continue;
            };
            let binding = react.nodes.entry(class).or_default();
            match property.kind {
                PropertyKind::Text => binding.text = Some(prop.ident.clone()),
                PropertyKind::Boolean => binding.visible = Some(prop.ident.clone()),
                PropertyKind::InstanceSwap => {
                    binding.swap = Some((swap_local(&prop.ident), prop.swap_default.is_none()));
                }
            }
        }
        for id in react.tree.descendants(variant.main) {
            if doc.item(id).is_some_and(is_slot)
                && let Some(class) = react.classes.get(&id).cloned()
            {
                react.nodes.entry(class).or_default().is_slot = true;
            }
        }
        for message in missing {
            self.note(variant.main, message);
        }
    }

    /// The whole React export of `root`: the page, every component it uses (and the ones those use), as files.
    pub(super) fn react_files(&mut self, root: &'a Item) -> Result<Built, CommandError> {
        let mut page = self.element(root, Placement::Root)?;
        // A board in a mode other than the first (`data-mode`), as the HTML page has it.
        let first_mode = self.palette.modes.first().map(String::as_str);
        if let Some(mode) = self.palette.board_mode.as_deref().filter(|mode| first_mode != Some(*mode))
            && !page.attributes.iter().any(|(name, _)| *name == "data-mode")
        {
            page.attributes.push(("data-mode", mode.to_owned()));
        }
        let mut built: Vec<Vec<Element>> = Vec::new();
        while built.len() < self.react.as_ref().expect("the React walk has its state").found.len() {
            let roots = self.build_component(built.len())?;
            built.push(roots);
        }
        let react = self.react.as_ref().expect("the React walk has its state");
        let mut files =
            vec![ReactFile { file_name: format!("{}.tsx", react.page_name), source: page_file(react, &page) }];
        for (component, roots) in react.found.iter().zip(&built) {
            files.push(ReactFile {
                file_name: format!("{}.tsx", component.name),
                source: component_file(react, component, roots),
            });
        }
        let mut roots: Vec<Element> = built.into_iter().flatten().collect();
        let component_roots = roots.len();
        roots.push(page);
        Ok(Built { files, roots, component_roots })
    }
}

// ------------------------------------------------------------------ the files

const HEADER: &str = "// Exported from Frankencanvas Design.\n";

/// The names of the components an element and what is in it calls.
fn collect_calls(react: &State, element: &Element, found: &mut BTreeSet<String>) {
    if let Some(usage) = react.nodes.get(&element.class).and_then(|binding| binding.usage.as_ref()) {
        found.insert(usage.component.clone());
    }
    if let Body::Children(children) = &element.body {
        for child in children {
            collect_calls(react, child, found);
        }
    }
}

fn import_lines(out: &mut String, names: &BTreeSet<String>) {
    for name in names {
        let _ = writeln!(out, "import {{ {name} }} from \"./{name}\";");
    }
    out.push_str("import \"./styles.css\";\n\n");
}

fn page_file(react: &State, page: &Element) -> String {
    let mut out = String::from(HEADER);
    out.push_str("// The pictures and fonts are loaded from /assets and /fonts: copy those folders into your public folder.\n");
    let mut calls = BTreeSet::new();
    collect_calls(react, page, &mut calls);
    import_lines(&mut out, &calls);
    let _ = writeln!(out, "export function {}() {{\n  return (", react.page_name);
    node(react, &mut out, page, 2, false);
    let _ = writeln!(out, "  );\n}}\n\nexport default {};", react.page_name);
    out
}

fn component_file(react: &State, component: &Component, roots: &[Element]) -> String {
    let mut out = String::from(HEADER);
    if roots.is_empty() {
        return out;
    }
    let mut types = Vec::new();
    if component.props.iter().any(|prop| prop.property.kind == PropertyKind::InstanceSwap) {
        types.push("ComponentType");
    }
    if component.has_slot {
        types.push("ReactNode");
    }
    if !types.is_empty() {
        let _ = writeln!(out, "import type {{ {} }} from \"react\";", types.join(", "));
    }
    let mut calls = BTreeSet::new();
    for root in roots {
        collect_calls(react, root, &mut calls);
    }
    calls.extend(component.props.iter().filter_map(|prop| prop.swap_default.clone()));
    calls.remove(&component.name);
    import_lines(&mut out, &calls);

    for axis in &component.axes {
        let union: Vec<String> = axis.values.iter().map(|value| js_string(value)).collect();
        let _ = writeln!(out, "export type {} = {};", axis.type_name, union.join(" | "));
    }
    if !component.axes.is_empty() {
        out.push('\n');
    }
    let _ = writeln!(out, "export interface {}Props {{", component.name);
    for axis in &component.axes {
        let _ = writeln!(out, "  {}?: {};", axis.ident, axis.type_name);
    }
    for prop in &component.props {
        let ts_type = match prop.property.kind {
            PropertyKind::Boolean => "boolean",
            PropertyKind::Text => "string",
            PropertyKind::InstanceSwap => "ComponentType<{ className?: string }>",
        };
        let _ = writeln!(out, "  {}?: {ts_type};", prop.ident);
    }
    if component.has_slot {
        out.push_str("  children?: ReactNode;\n");
    }
    out.push_str("  className?: string;\n}\n\n");

    let _ = writeln!(out, "export function {}({{", component.name);
    for axis in &component.axes {
        let _ = writeln!(out, "  {} = {},", axis.ident, js_string(&axis.default));
    }
    for prop in &component.props {
        let _ = writeln!(out, "  {},", parameter(prop));
    }
    if component.has_slot {
        out.push_str("  children,\n");
    }
    let _ = writeln!(out, "  className,\n}}: {}Props) {{", component.name);

    let shown = &component.variants[..roots.len()];
    if component.axes.is_empty() || shown.len() == 1 {
        out.push_str("  return (\n");
        node(react, &mut out, &roots[0], 2, true);
        out.push_str("  );\n}\n");
        return out;
    }
    let idents: Vec<&str> = component.axes.iter().map(|axis| axis.ident.as_str()).collect();
    let _ = writeln!(out, "  const variant = [{}].join(\"/\");\n  switch (variant) {{", idents.join(", "));
    // The first variant is the default: it answers every value that no other variant has.
    for (index, variant) in shown.iter().enumerate().skip(1).chain(shown.iter().enumerate().take(1)) {
        if index == 0 {
            out.push_str("    default:\n");
        } else {
            let key: Vec<&str> = component
                .axes
                .iter()
                .map(|axis| variant.values.get(&axis.name).map_or("", String::as_str))
                .collect();
            let _ = writeln!(out, "    case {}:", js_string(&key.join("/")));
        }
        out.push_str("      return (\n");
        node(react, &mut out, &roots[index], 4, true);
        out.push_str("      );\n");
    }
    out.push_str("  }\n}\n");
    out
}

/// A prop in the function's parameter list, with its default.
fn parameter(prop: &PropDef) -> String {
    match (prop.property.kind, &prop.property.default) {
        (PropertyKind::Boolean, PropertyValue::Bool(is_on)) => format!("{} = {is_on}", prop.ident),
        (PropertyKind::Text, PropertyValue::Text(text)) => format!("{} = {}", prop.ident, js_string(text)),
        (PropertyKind::InstanceSwap, _) => match &prop.swap_default {
            Some(default) => format!("{}: {} = {default}", prop.ident, swap_local(&prop.ident)),
            None => format!("{}: {}", prop.ident, swap_local(&prop.ident)),
        },
        _ => prop.ident.clone(),
    }
}

// ------------------------------------------------------------------ JSX

/// What goes between an element's tags.
enum Content<'e> {
    None,
    Inline(String),
    Children(&'e [Element]),
}

/// An element as JSX at `depth`. `is_component_root`: its class joins the `className` the component is given.
fn node(react: &State, out: &mut String, element: &Element, depth: usize, is_component_root: bool) {
    let binding = react.nodes.get(&element.class);
    let visible = binding.and_then(|binding| binding.visible.as_deref());
    let indent = "  ".repeat(depth);
    if let Some(prop) = visible {
        let _ = writeln!(out, "{indent}{{{prop} && (");
    }
    tag(react, out, element, binding, depth + usize::from(visible.is_some()), is_component_root);
    if visible.is_some() {
        let _ = writeln!(out, "{indent})}}");
    }
}

fn tag(
    react: &State,
    out: &mut String,
    element: &Element,
    binding: Option<&NodeBinding>,
    depth: usize,
    is_component_root: bool,
) {
    let indent = "  ".repeat(depth);
    if let Some((local, is_optional)) = binding.and_then(|binding| binding.swap.as_ref()) {
        let call = format!("<{local} className=\"{}\" />", element.class);
        let _ = if *is_optional { writeln!(out, "{indent}{{{local} && {call}}}") } else { writeln!(out, "{indent}{call}") };
        return;
    }
    if let Some(usage) = binding.and_then(|binding| binding.usage.as_ref()) {
        usage_call(react, out, element, usage, depth);
        return;
    }
    if let (Tag::Svg, Body::Markup(markup)) = (&element.tag, &element.body) {
        out.push_str(&indent);
        out.push_str("<div style={{ display: \"contents\" }} dangerouslySetInnerHTML={{ __html: ");
        out.push_str(&js_string(markup));
        out.push_str(" }} />\n");
        return;
    }
    let name = if element.tag == Tag::Img { "img" } else { emit::tag_name(element.tag) };
    let mut attributes = vec![if is_component_root {
        format!("className={{`{} ${{className ?? \"\"}}`}}", element.class)
    } else {
        format!("className=\"{}\"", element.class)
    }];
    attributes.extend(element.attributes.iter().map(|(attribute, value)| jsx_attribute(attribute, value)));
    let text_prop = binding.and_then(|binding| binding.text.as_deref());
    let content = match &element.body {
        Body::Children(_) if binding.is_some_and(|binding| binding.is_slot) => Content::Inline("{children}".to_owned()),
        Body::Children(children) if !children.is_empty() => Content::Children(children),
        Body::Text(_) | Body::Html(_) | Body::Empty if text_prop.is_some() => {
            Content::Inline(format!("{{{}}}", text_prop.unwrap_or_default()))
        }
        Body::Text(words) => Content::Inline(jsx_text(words)),
        Body::Html(markup) => {
            attributes.push(format!("dangerouslySetInnerHTML={{{{ __html: {} }}}}", js_string(markup)));
            Content::None
        }
        _ => Content::None,
    };
    let open = format!("{indent}<{name} {}", attributes.join(" "));
    match content {
        Content::None => {
            let _ = writeln!(out, "{open} />");
        }
        Content::Inline(text) => {
            let _ = writeln!(out, "{open}>{text}</{name}>");
        }
        Content::Children(children) => {
            let _ = writeln!(out, "{open}>");
            for child in children {
                node(react, out, child, depth + 1, false);
            }
            let _ = writeln!(out, "{indent}</{name}>");
        }
    }
}

/// `<Button className="hero-button" label="Go" showIcon={false} />`, with the slot's content between the tags.
fn usage_call(react: &State, out: &mut String, element: &Element, usage: &Usage, depth: usize) {
    let indent = "  ".repeat(depth);
    let mut attributes = vec![format!("className=\"{}\"", element.class)];
    for (ident, prop) in &usage.props {
        attributes.push(match prop {
            Prop::Text(text) => string_attribute(ident, text),
            Prop::Bool(true) => ident.clone(),
            Prop::Bool(false) => format!("{ident}={{false}}"),
            Prop::Component(name) => format!("{ident}={{{name}}}"),
        });
    }
    let open = format!("{indent}<{} {}", usage.component, attributes.join(" "));
    match &element.body {
        Body::Children(children) if !children.is_empty() => {
            let _ = writeln!(out, "{open}>");
            for child in children {
                node(react, out, child, depth + 1, false);
            }
            let _ = writeln!(out, "{indent}</{}>", usage.component);
        }
        _ => {
            let _ = writeln!(out, "{open} />");
        }
    }
}

/// Words as JSX text when they are plain, else as a string expression (JSX folds spaces and line breaks, and
/// `{`, `<` and `&` mean something in it).
fn jsx_text(words: &str) -> String {
    let is_plain = !words.is_empty()
        && words == words.trim()
        && !words.contains("  ")
        && !words.contains(['\n', '\r', '\t', '{', '}', '<', '>', '&', '\\']);
    if is_plain { words.to_owned() } else { format!("{{{}}}", js_string(words)) }
}

/// `name="value"`, or `name={"value"}` when the value holds a character a JSX string can't.
fn string_attribute(name: &str, value: &str) -> String {
    if value.contains(['"', '\\', '{', '}', '<', '>', '&', '\n', '\r']) {
        format!("{name}={{{}}}", js_string(value))
    } else {
        format!("{name}=\"{value}\"")
    }
}

/// An HTML attribute as JSX: React's names, and a bare name for the on/off ones.
fn jsx_attribute(name: &str, value: &str) -> String {
    let name = match name {
        "autoplay" => "autoPlay",
        "playsinline" => "playsInline",
        other => other,
    };
    if value.is_empty() && matches!(name, "autoPlay" | "muted" | "loop" | "playsInline") {
        name.to_owned()
    } else {
        string_attribute(name, value)
    }
}

#[cfg(test)]
mod tests;
