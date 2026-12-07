//! The item search: items by title and author, with the racks that hold them.
//!
//! A pure function on the snapshot visitors get, so the search leaves out
//! placements on racks the published plan does not have, as that snapshot
//! does (ADR 0010).

use serde::Serialize;

use core_types::{Item, Placement, Rack, Snapshot, Timestamp};

/// The `meta` field of an item that holds its author.
const AUTHOR_FIELD: &str = "author";

/// One result of the item search.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ItemRacks {
    /// The item, as in the snapshot.
    pub item: Item,
    /// The racks that hold the item at the moment of the search, as in the
    /// snapshot.
    pub racks: Vec<Rack>,
}

/// Searches the items of a snapshot by title and author.
///
/// A rack holds an item at `at` when a placement of the item on it and the
/// rack itself are active (`valid_from <= at < valid_to`, a missing bound
/// open). While the item has an active temporary placement (one with a
/// bound) on an active rack, those replace its permanent placements, as for
/// `routing::goals_for_item` (ADR 0009, point 5).
///
/// # Arguments
///
/// * `snapshot` - The snapshot of the building.
/// * `text` - What the visitor typed.
/// * `at` - The moment of the search, in UTC.
///
/// # Returns
///
/// Every item whose title or `meta.author` contains `text`, ignoring case,
/// in snapshot order, each with the racks that hold it, each rack once, in
/// snapshot order.
///
/// # Postconditions
///
/// * `snapshot` is not changed.
pub fn search_items(snapshot: &Snapshot, text: &str, at: Timestamp) -> Vec<ItemRacks> {
    let text = text.to_lowercase();
    snapshot
        .items
        .iter()
        .filter(|item| matches(item, &text))
        .map(|item| ItemRacks {
            item: item.clone(),
            racks: racks_holding(snapshot, item, at),
        })
        .collect()
}

/// Returns whether the title or author of an item contains a text.
///
/// # Arguments
///
/// * `item` - The item.
/// * `text` - The text, in lowercase.
///
/// # Returns
///
/// `true` when the lowercase title or `meta.author` contains `text`.
fn matches(item: &Item, text: &str) -> bool {
    let author = item
        .meta
        .get(AUTHOR_FIELD)
        .and_then(|author| author.as_str())
        .unwrap_or_default();
    item.title.to_lowercase().contains(text) || author.to_lowercase().contains(text)
}

/// Returns the racks that hold an item at a moment.
///
/// # Arguments
///
/// * `snapshot` - The snapshot of the building.
/// * `item` - The item.
/// * `at` - The moment, in UTC.
///
/// # Returns
///
/// The active racks of the active placements of the item, with temporary
/// placements replacing permanent ones, each rack once, in snapshot order.
fn racks_holding(snapshot: &Snapshot, item: &Item, at: Timestamp) -> Vec<Rack> {
    let active: Vec<(&Placement, &Rack)> = snapshot
        .placements
        .iter()
        .filter(|placement| placement.item == item.key)
        .filter(|placement| is_active(placement.valid_from, placement.valid_to, at))
        .filter_map(|placement| {
            let rack = snapshot
                .racks
                .iter()
                .find(|rack| rack.key == placement.rack)?;
            is_active(rack.valid_from, rack.valid_to, at).then_some((placement, rack))
        })
        .collect();
    let has_temporary = active.iter().any(|(placement, _)| is_temporary(placement));
    snapshot
        .racks
        .iter()
        .filter(|rack| {
            active.iter().any(|(placement, active_rack)| {
                active_rack.key == rack.key && is_temporary(placement) == has_temporary
            })
        })
        .cloned()
        .collect()
}

/// Returns whether a half-open time window holds a moment.
///
/// # Arguments
///
/// * `valid_from` - The first moment of the window; `None` for open.
/// * `valid_to` - The first moment after the window; `None` for open.
/// * `at` - The moment, in UTC.
///
/// # Returns
///
/// `true` when `valid_from <= at < valid_to`.
fn is_active(valid_from: Option<Timestamp>, valid_to: Option<Timestamp>, at: Timestamp) -> bool {
    valid_from.is_none_or(|valid_from| valid_from <= at)
        && valid_to.is_none_or(|valid_to| at < valid_to)
}

/// Returns whether a placement is temporary.
///
/// # Arguments
///
/// * `placement` - The placement.
///
/// # Returns
///
/// `true` when it has at least one bound.
fn is_temporary(placement: &Placement) -> bool {
    placement.valid_from.is_some() || placement.valid_to.is_some()
}
