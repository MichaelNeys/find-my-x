//! The item search: items by title and author, with the racks that hold them.
//!
//! A pure function on the snapshot visitors get, so the search leaves out
//! placements on racks the published plan does not have, as that snapshot
//! does (ADR 0010).

use serde::Serialize;

use core_types::{Item, Rack, Snapshot, Timestamp};
use routing::racks_for_item;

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
/// The racks that hold an item at `at` come from `routing::racks_for_item`,
/// the same rule the router uses for its goals (ADR 0009, point 5).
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
            racks: racks_for_item(snapshot, item.key.clone(), at)
                .into_iter()
                .cloned()
                .collect(),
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
