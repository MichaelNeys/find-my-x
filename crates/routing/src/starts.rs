//! The start nodes of a manual entry: floor plus the code of a rack.
//!
//! See `docs/routing.md` ("Start and destination", "Closures and temporary
//! obstacles"). A pure function on the snapshot, because temporary racks
//! change without a publish.

use core_types::{Key, Level, Node, Snapshot, Timestamp};

use crate::window::is_active;

/// Why a manual entry gives no start nodes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StartError {
    /// No rack on the level has this code, or the rack with this code is a
    /// temporary rack outside its time window at the moment asked for.
    #[error("no rack with code {code:?} on level {level}")]
    UnknownRack {
        /// The level the visitor picked.
        level: Key<Level>,
        /// The rack code the visitor typed, as typed.
        code: String,
    },
}

/// Returns the access nodes of the rack a visitor says they stand at.
///
/// A rack is active when `valid_from <= at < valid_to`; a missing bound is
/// open on that side, and a rack with neither bound is permanent and always
/// active. An ordinary rack has one access node; a table or display has one
/// per free side. All ASCII whitespace is removed from `code`, around it and
/// in between, and the rest is compared with the rack's code ASCII
/// case-insensitively: only `a`-`z` and `A`-`Z` fold, as with SQLite
/// `NOCASE`. So " k 01 " finds `K01`, but "É01" does not find "é01". This
/// finds at most one rack, because a stored rack code contains no whitespace
/// and is unique per level regardless of ASCII case.
///
/// # Arguments
///
/// * `snapshot` - The building, with its racks and access points.
/// * `level` - The level the visitor picked.
/// * `code` - The rack code the visitor typed, such as `K01`.
/// * `at` - The moment of the entry, in UTC.
///
/// # Returns
///
/// The `rack_access` nodes of the rack with `code` on `level`, each node
/// once, in no particular order; empty when the rack has no access nodes.
///
/// # Errors
///
/// * [`StartError::UnknownRack`] with `level` and `code` as typed when no
///   rack on `level` matches `code` after removing whitespace and folding
///   ASCII case (also when `level` is not in the snapshot), or when that
///   rack is outside its time window at `at`.
///
/// # Panics
///
/// Never panics.
///
/// # Postconditions
///
/// * `snapshot` is not changed.
pub fn starts_for_rack(
    snapshot: &Snapshot,
    level: Key<Level>,
    code: &str,
    at: Timestamp,
) -> Result<Vec<Key<Node>>, StartError> {
    let typed: String = code.chars().filter(|&c| !is_code_whitespace(c)).collect();
    let rack = snapshot
        .racks
        .iter()
        .find(|rack| rack.level == level && rack.code.eq_ignore_ascii_case(&typed))
        .filter(|rack| is_active(rack.valid_from, rack.valid_to, at))
        .ok_or_else(|| StartError::UnknownRack {
            level,
            code: code.to_owned(),
        })?;
    let mut starts: Vec<Key<Node>> = Vec::new();
    for access in snapshot
        .rack_accesses
        .iter()
        .filter(|access| access.rack == rack.key)
    {
        if !starts.contains(&access.node) {
            starts.push(access.node.clone());
        }
    }
    Ok(starts)
}

/// Returns whether a character is whitespace that a typed rack code drops.
///
/// The set is the ASCII whitespace the schema keeps out of stored rack
/// codes: space, tab, line feed, carriage return, form feed and vertical
/// tab. [`char::is_ascii_whitespace`] leaves out the vertical tab.
///
/// # Arguments
///
/// * `c` - The character.
///
/// # Returns
///
/// `true` when `c` is one of those characters.
fn is_code_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0C' | '\x0B')
}
