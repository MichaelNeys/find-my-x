//! The database IDs that the keys of a snapshot became while it is seeded.
//!
//! Rows refer to each other by ID, the snapshot by key; these maps translate
//! one into the other (`docs/architecture.md`, "Snapshot format").

use std::collections::HashMap;

use core_types::{Aisle, Edge, Item, Key, Level, Node, Rack, VerticalConnector};

use super::SeedError;

/// The database IDs of the objects stored so far, by key.
#[derive(Debug)]
pub(super) struct Ids<'a> {
    /// The new levels.
    pub(super) levels: IdMap<'a, Level>,
    /// The new aisles.
    pub(super) aisles: IdMap<'a, Aisle>,
    /// The new racks.
    pub(super) racks: IdMap<'a, Rack>,
    /// The new vertical connectors.
    pub(super) connectors: IdMap<'a, VerticalConnector>,
    /// The new nodes.
    pub(super) nodes: IdMap<'a, Node>,
    /// The new edges.
    pub(super) edges: IdMap<'a, Edge>,
    /// The new items.
    pub(super) items: IdMap<'a, Item>,
}

impl Ids<'_> {
    /// Creates maps without any key.
    ///
    /// # Returns
    ///
    /// Empty maps, one per kind of object that other rows refer to.
    pub(super) fn new() -> Self {
        Self {
            levels: IdMap::new("level"),
            aisles: IdMap::new("aisle"),
            racks: IdMap::new("rack"),
            connectors: IdMap::new("vertical connector"),
            nodes: IdMap::new("node"),
            edges: IdMap::new("edge"),
            items: IdMap::new("item"),
        }
    }
}

/// The database IDs of the objects of one kind, by key.
#[derive(Debug)]
pub(super) struct IdMap<'a, T> {
    /// What kind of object the keys belong to, such as `level`; used in errors.
    kind: &'static str,
    /// The ID of the row of every key.
    ids: HashMap<&'a Key<T>, i64>,
}

impl<'a, T> IdMap<'a, T> {
    /// Creates a map without any key.
    ///
    /// # Arguments
    ///
    /// * `kind` - What kind of object the keys belong to, such as `level`.
    ///
    /// # Returns
    ///
    /// The empty map.
    fn new(kind: &'static str) -> Self {
        Self {
            kind,
            ids: HashMap::new(),
        }
    }

    /// Records the ID of the row that was stored for a key.
    ///
    /// # Arguments
    ///
    /// * `key` - The key of the object in the snapshot.
    /// * `id` - The database ID of its new row.
    ///
    /// # Errors
    ///
    /// * [`SeedError::Unresolved`] naming the object if the key was already
    ///   recorded: two objects of the snapshot share it.
    ///
    /// # Postconditions
    ///
    /// * On success, [`IdMap::resolve`] returns `id` for `key`.
    pub(super) fn insert(&mut self, key: &'a Key<T>, id: i64) -> Result<(), SeedError> {
        if self.ids.insert(key, id).is_some() {
            return Err(SeedError::Unresolved {
                owner: format!("{} {key:?}", self.kind),
                reason: format!("another {} has the same key", self.kind),
            });
        }
        Ok(())
    }

    /// Returns the ID of the row that was stored for a key.
    ///
    /// # Arguments
    ///
    /// * `key` - The key a row refers to.
    /// * `owner` - Describes the object that holds the reference, such as
    ///   `edge "stairs-2-3"`; only called on error.
    ///
    /// # Returns
    ///
    /// The database ID.
    ///
    /// # Errors
    ///
    /// * [`SeedError::Unresolved`] naming the owner if no row was stored for
    ///   `key`.
    pub(super) fn resolve(
        &self,
        key: &Key<T>,
        owner: impl FnOnce() -> String,
    ) -> Result<i64, SeedError> {
        self.ids
            .get(key)
            .copied()
            .ok_or_else(|| SeedError::Unresolved {
                owner: owner(),
                reason: format!("refers to unknown {} {key:?}", self.kind),
            })
    }

    /// Returns the key a stored object has in the published plan.
    ///
    /// # Arguments
    ///
    /// * `key` - The key of the object in the snapshot that was seeded.
    /// * `owner` - Describes the object that holds the reference; only called
    ///   on error.
    ///
    /// # Returns
    ///
    /// The database ID of its row as text (`docs/architecture.md`, "Snapshot
    /// format").
    ///
    /// # Errors
    ///
    /// * [`SeedError::Unresolved`] naming the owner if no row was stored for
    ///   `key`.
    pub(super) fn to_key(
        &self,
        key: &Key<T>,
        owner: impl FnOnce() -> String,
    ) -> Result<Key<T>, SeedError> {
        self.resolve(key, owner).map(|id| Key::new(id.to_string()))
    }
}
