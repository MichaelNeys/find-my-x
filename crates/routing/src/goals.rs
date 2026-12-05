//! The goal nodes of an item: where a visitor finds it at a given moment.
//!
//! See `docs/routing.md` ("Start and destination", "Closures and temporary
//! obstacles") and `docs/data-model.md` ("Time", "Racks, head racks and
//! tables"). A pure function on the snapshot: placements and temporary racks
//! change without a publish, so they are not part of the `Graph`.

use core_types::{Item, Key, Node, Placement, Snapshot, Timestamp};

use crate::window::{is_active, is_temporary};

/// Returns the access nodes of every rack that holds the item at a moment.
///
/// A placement or rack is active when `valid_from <= at < valid_to`; a
/// missing bound is open on that side, and one with neither bound is
/// permanent and always active. A placement with at least one bound is
/// temporary. While the item has an active temporary placement on an active
/// rack, those temporary placements replace all its permanent placements;
/// otherwise the permanent placements on active racks apply. A rack outside
/// its own time window is never a goal. Copies in several racks join one
/// goal set.
///
/// # Arguments
///
/// * `snapshot` - The building, with its racks, access points and
///   placements.
/// * `item` - The item the visitor looks for.
/// * `at` - The moment the route is walked, in UTC.
///
/// # Returns
///
/// The `rack_access` nodes of the racks chosen above, each node once, in no
/// particular order. Empty when `item` is not in the snapshot or has no
/// active placement on an active rack.
///
/// # Panics
///
/// Never panics.
///
/// # Postconditions
///
/// * `snapshot` is not changed.
pub fn goals_for_item(snapshot: &Snapshot, item: Key<Item>, at: Timestamp) -> Vec<Key<Node>> {
    let placements: Vec<&Placement> = snapshot
        .placements
        .iter()
        .filter(|placement| placement.item == item)
        .filter(|placement| is_active(placement.valid_from, placement.valid_to, at))
        .filter(|placement| is_rack_active(snapshot, placement, at))
        .collect();
    let has_temporary = placements
        .iter()
        .any(|placement| is_temporary(placement.valid_from, placement.valid_to));
    let mut goals: Vec<Key<Node>> = Vec::new();
    for placement in placements {
        // While a temporary placement applies, the permanent ones do not.
        if has_temporary && !is_temporary(placement.valid_from, placement.valid_to) {
            continue;
        }
        let accesses = snapshot
            .rack_accesses
            .iter()
            .filter(|access| access.rack == placement.rack);
        for access in accesses {
            if !goals.contains(&access.node) {
                goals.push(access.node.clone());
            }
        }
    }
    goals
}

/// Returns whether the rack of a placement is in the snapshot and active.
///
/// # Arguments
///
/// * `snapshot` - The building, with its racks.
/// * `placement` - The placement whose rack is checked.
/// * `at` - The moment the route is walked, in UTC.
///
/// # Returns
///
/// `true` when the snapshot has the rack and its time window holds `at`.
fn is_rack_active(snapshot: &Snapshot, placement: &Placement, at: Timestamp) -> bool {
    snapshot
        .racks
        .iter()
        .find(|rack| rack.key == placement.rack)
        .is_some_and(|rack| is_active(rack.valid_from, rack.valid_to, at))
}
