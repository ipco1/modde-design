//! Components that would hold themselves (`C3.6`): the check before an instance or a swap default is placed, the
//! loop's names for the message, and the repair of a file that already has one.

use crate::components::{self, ComponentProperty, ComponentRole, PropertyKind, PropertyValue, Tree};
use crate::model::{Document, Id};
use std::collections::HashSet;

/// The main-by-name path loop between `holder` and `instance_of`, if putting an instance of `instance_of` into
/// `holder` makes one: the names of the mains on the way, from `holder` and back to it.
pub(crate) fn cycle_between(doc: &Document, holder: Id, instance_of: Id) -> Option<Vec<String>> {
    if holder == instance_of {
        let name = doc.item(holder).map(|item| item.name.clone()).unwrap_or_default();
        return Some(vec![name.clone(), name]);
    }
    let depends = dependencies(doc);
    let mut stack: Vec<(Id, Vec<Id>)> = vec![(instance_of, vec![holder, instance_of])];
    let mut seen: HashSet<Id> = HashSet::new();
    while let Some((main, path)) = stack.pop() {
        if !seen.insert(main) {
            continue;
        }
        for next in depends.get(&main).into_iter().flatten() {
            if *next == holder {
                let mut full = path.clone();
                full.push(holder);
                let name = |id: &Id| doc.item(*id).map(|item| item.name.clone()).unwrap_or_default();
                return Some(full.iter().map(name).collect());
            }
            let mut longer = path.clone();
            longer.push(*next);
            stack.push((*next, longer));
        }
    }
    None
}

/// For each main, the mains its content depends on: the instances placed inside it and its instance-swap defaults.
fn dependencies(doc: &Document) -> std::collections::HashMap<Id, Vec<Id>> {
    let tree = Tree::of(doc);
    let index = components::ItemIndex::of(doc);
    let mut depends: std::collections::HashMap<Id, Vec<Id>> = std::collections::HashMap::new();
    for item in &doc.items {
        if let Some(inner) = components::instance(item).filter(|inner| inner.source.is_none())
            && let Some(holder) = tree.enclosing_main(&index, doc, item.id).filter(|holder| *holder != item.id)
        {
            depends.entry(holder).or_default().push(inner.main);
        }
        if components::is_main(item) {
            for definition in components::definitions(doc, item.id) {
                if let PropertyValue::Component(default) = definition.default
                    && definition.kind == PropertyKind::InstanceSwap
                {
                    depends.entry(item.id).or_default().push(default);
                }
            }
        }
    }
    depends
}

/// Detaches one instance of every loop in a file that already has one (a file written before the check), and says
/// which. Run when a project is opened. A loop that comes only through an instance-swap default loses that default's
/// property instead.
pub(crate) fn repair_cycles(doc: &mut Document) -> Vec<String> {
    let mut notes = Vec::new();
    if !doc.items.iter().any(|item| components::instance(item).is_some()) {
        return notes;
    }
    for _ in 0..MAX_REPAIRS {
        let Some(path) = find_loop(&dependencies(doc)) else { break };
        let name = |id: &Id| doc.item(*id).map(|item| item.name.clone()).unwrap_or_default();
        let loop_names = path.iter().map(name).collect::<Vec<_>>().join(" → ");
        let (holder, held) = (path[0], path[1]);
        let tree = Tree::of(doc);
        let index = components::ItemIndex::of(doc);
        let placed = doc.items.iter().find(|item| {
            components::instance(item).is_some_and(|inner| inner.source.is_none() && inner.main == held)
                && tree.enclosing_main(&index, doc, item.id) == Some(holder)
        });
        if let Some(instance) = placed.map(|item| item.id) {
            if let Some(item) = doc.item_mut(instance) {
                item.component = None;
            }
            super::sync::clear_stray_parts(doc);
            notes.push(format!("The component loop {loop_names} was broken by detaching instance {instance}."));
        } else {
            drop_swap_default(doc, holder, held);
            notes.push(format!("The component loop {loop_names} was broken by removing an instance-swap property."));
        }
    }
    notes
}

/// Most loops one open repairs, so a file full of them can't stall the app.
const MAX_REPAIRS: usize = 64;

/// The mains of one loop, from one main back to itself (`A`, `B`, `A`), or `None`.
fn find_loop(depends: &std::collections::HashMap<Id, Vec<Id>>) -> Option<Vec<Id>> {
    let mut starts: Vec<Id> = depends.keys().copied().collect();
    starts.sort_unstable();
    let mut finished: HashSet<Id> = HashSet::new();
    for start in starts {
        let mut trail: Vec<Id> = Vec::new();
        if let Some(found) = walk(depends, start, &mut trail, &mut finished) {
            return Some(found);
        }
    }
    None
}

fn walk(
    depends: &std::collections::HashMap<Id, Vec<Id>>,
    main: Id,
    trail: &mut Vec<Id>,
    finished: &mut HashSet<Id>,
) -> Option<Vec<Id>> {
    if let Some(at) = trail.iter().position(|seen| *seen == main) {
        let mut path = trail[at..].to_vec();
        path.push(main);
        return Some(path);
    }
    if finished.contains(&main) || trail.len() > components::MAX_NESTING * 8 {
        return None;
    }
    trail.push(main);
    for next in depends.get(&main).into_iter().flatten() {
        if let Some(found) = walk(depends, *next, trail, finished) {
            return Some(found);
        }
    }
    trail.pop();
    finished.insert(main);
    None
}

/// Removes the instance-swap property of `holder` whose default is `held`.
fn drop_swap_default(doc: &mut Document, holder: Id, held: Id) {
    let Some(item) = doc.item_mut(holder) else { return };
    let drop = |properties: &mut Vec<ComponentProperty>| {
        properties.retain(|property| {
            !(property.kind == PropertyKind::InstanceSwap && property.default == PropertyValue::Component(held))
        });
    };
    match &mut item.component {
        Some(ComponentRole::Main(main)) => drop(&mut main.properties),
        Some(ComponentRole::Set(set)) => drop(&mut set.properties),
        _ => {}
    }
}

