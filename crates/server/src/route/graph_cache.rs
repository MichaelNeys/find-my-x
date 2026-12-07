//! The graph cache: the graph of the latest published plan of each building.
//!
//! See `docs/architecture.md` ("Requesting a route") and ADR 0010.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_types::{Building, Key, Snapshot};
use routing::{Graph, GraphError};

/// The cached graph of each building, with the `plan_version` it was built
/// from.
type Graphs = HashMap<Key<Building>, (u32, Arc<Graph>)>;

/// The graph of the latest published plan of each building, so a route
/// request does not build it again (ADR 0010).
///
/// A graph is kept per building with the `plan_version` it was built from;
/// a snapshot with another `plan_version` (a new publish) gets a new graph.
#[derive(Debug, Default)]
pub struct GraphCache {
    /// The graph and its `plan_version`, by building.
    graphs: Mutex<Graphs>,
}

impl GraphCache {
    /// Returns the graph of the published plan of a snapshot.
    ///
    /// # Arguments
    ///
    /// * `snapshot` - The snapshot visitors get of a building.
    ///
    /// # Returns
    ///
    /// The cached graph of the building when it was built from the same
    /// `plan_version`; otherwise a graph built with [`Graph::from_snapshot`],
    /// which replaces the cached one.
    ///
    /// # Errors
    ///
    /// * [`GraphError`] if the snapshot cannot become a graph; nothing is
    ///   cached then.
    ///
    /// # Preconditions
    ///
    /// * Within a building, one `plan_version` always stands for the same
    ///   published plan, as `plan_revision.version` does (ADR 0010).
    pub fn graph(&self, snapshot: &Snapshot) -> Result<Arc<Graph>, GraphError> {
        let building = &snapshot.building;
        if let Some((version, graph)) = self.lock().get(&building.key)
            && *version == building.plan_version
        {
            return Ok(Arc::clone(graph));
        }
        // The graph only reads the plan part of the snapshot, so the volatile
        // rows of this request do not end up in the cache.
        let graph = Arc::new(Graph::from_snapshot(snapshot)?);
        self.lock().insert(
            building.key.clone(),
            (building.plan_version, Arc::clone(&graph)),
        );
        Ok(graph)
    }

    /// Locks the cached graphs.
    ///
    /// # Returns
    ///
    /// The guard of the map; a lock poisoned by a panic is taken over, since
    /// every entry is complete and a stale one is replaced by version.
    fn lock(&self) -> MutexGuard<'_, Graphs> {
        self.graphs.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// The test building, in the snapshot format.
    const TEST_BUILDING: &str = include_str!("../../../../fixtures/test-building.json");

    /// Checks that a second request for the same `plan_version` gets the
    /// cached graph instead of a new one.
    #[test]
    fn graph_cache_reuses_the_graph_of_the_same_plan_version() {
        let snapshot = Snapshot::from_json(TEST_BUILDING).unwrap();
        let graphs = GraphCache::default();

        let first = graphs.graph(&snapshot).unwrap();
        let second = graphs.graph(&snapshot).unwrap();

        assert!(Arc::ptr_eq(&first, &second));
    }

    /// Checks that a new `plan_version` of the building (a new publish) gets
    /// a new graph.
    #[test]
    fn graph_cache_builds_a_new_graph_for_a_new_plan_version() {
        let mut snapshot = Snapshot::from_json(TEST_BUILDING).unwrap();
        let graphs = GraphCache::default();
        let first = graphs.graph(&snapshot).unwrap();

        snapshot.building.plan_version += 1;
        let second = graphs.graph(&snapshot).unwrap();

        assert!(!Arc::ptr_eq(&first, &second));
    }
}
