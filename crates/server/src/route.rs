//! A route to an item on the server, with the same `routing` code as the PWA.
//!
//! See `docs/architecture.md` ("Requesting a route") and `docs/routing.md`.
//! The router works on the snapshot visitors get (ADR 0010), so the server
//! and the PWA see the same data and give the same steps. The graph is built
//! once per published plan and kept in a [`GraphCache`].

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::Serialize;

use core_types::{
    Building, Closure, DirectionStep, Edge, Item, Key, Node, Ordinal, Snapshot, Timestamp,
};
use routing::{
    DirectionsError, Graph, GraphError, Route, RouteRequest, RouteResult, StartError, directions,
    find_route, goals_for_item, starts_for_rack,
};

/// Where the visitor starts.
#[derive(Debug, Clone, PartialEq)]
pub enum Start {
    /// The code of a scanned QR code.
    QrCode(String),
    /// A manual entry: a level and the code of the rack the visitor stands at.
    Rack {
        /// The ordinal of the level the visitor picked.
        ordinal: Ordinal,
        /// The rack code as typed, such as `K01`.
        code: String,
    },
}

/// Why no route can be asked for.
#[derive(Debug, thiserror::Error)]
pub enum RouteError {
    /// No QR code with this code points to a node of the building.
    #[error("unknown QR code {0:?}")]
    UnknownQrCode(String),
    /// The building has no level with this ordinal.
    #[error("unknown level {0}")]
    UnknownLevel(Ordinal),
    /// No active rack on the level has the typed code.
    #[error(transparent)]
    UnknownRack(#[from] StartError),
    /// The snapshot has no item with this key.
    #[error("unknown item {0:?}")]
    UnknownItem(Key<Item>),
    /// The snapshot has no route profile with this name.
    #[error("unknown route profile {0:?}")]
    UnknownProfile(String),
    /// The snapshot cannot become a graph; a broken published plan.
    #[error("cannot build the graph")]
    Graph(#[from] GraphError),
    /// The directions of a found route cannot be given; a broken published plan.
    #[error("cannot give the directions")]
    Directions(#[from] DirectionsError),
}

/// A route as JSON: the nodes and edges to walk, and its cost.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RouteJson {
    /// The nodes in walking order, from the start to the goal.
    pub nodes: Vec<Key<Node>>,
    /// The edges in walking order.
    pub edges: Vec<Key<Edge>>,
    /// Total cost of the route, in seconds.
    pub cost_s: f64,
}

/// The outcome of a route search as JSON, tagged by `kind`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RouteResponse {
    /// The cheapest route the profile allows, with its directions.
    Found {
        /// The route.
        route: RouteJson,
        /// The steps along the route.
        directions: Vec<DirectionStep>,
    },
    /// Only a route that the profile excludes exists.
    Blocked {
        /// That route, costed with the profile.
        fallback: RouteJson,
        /// The edges of it that the profile excludes, in walking order.
        blocking: Vec<Key<Edge>>,
    },
    /// Only a route through an active closure exists.
    Closed {
        /// The active closures on that route, in walking order.
        closures: Vec<Key<Closure>>,
    },
    /// No goal can be reached at all.
    Unreachable,
}

impl From<Route> for RouteJson {
    /// Keeps the nodes, edges and cost of a route.
    fn from(route: Route) -> Self {
        Self {
            nodes: route.nodes,
            edges: route.edges,
            cost_s: route.cost_s,
        }
    }
}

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

/// Finds the route from a start to an item for a route profile.
///
/// # Arguments
///
/// * `snapshot` - The snapshot visitors get of the building.
/// * `graphs` - The cache that gives the graph of the snapshot's plan.
/// * `start` - Where the visitor starts.
/// * `item` - The key of the item.
/// * `profile` - The name of the route profile, such as `wheelchair`.
/// * `at` - The moment the route is walked, in UTC.
///
/// # Returns
///
/// The [`RouteResult`] of `routing::find_route` from the start nodes to the
/// access nodes of the racks that hold the item at `at`, with the
/// directions of a found route.
///
/// # Errors
///
/// * [`RouteError::UnknownQrCode`] if no QR code of the snapshot with this
///   code points to a node.
/// * [`RouteError::UnknownLevel`] if no level has the ordinal of a manual
///   entry.
/// * [`RouteError::UnknownRack`] if no active rack on that level has the code.
/// * [`RouteError::UnknownItem`] if the snapshot has no item `item`.
/// * [`RouteError::UnknownProfile`] if the snapshot has no profile `profile`.
/// * [`RouteError::Graph`] or [`RouteError::Directions`] if the snapshot is
///   broken.
///
/// # Postconditions
///
/// * `snapshot` is not changed.
/// * `graphs` holds the graph of the snapshot's plan, unless it cannot be
///   built.
pub fn route_to_item(
    snapshot: &Snapshot,
    graphs: &GraphCache,
    start: &Start,
    item: &Key<Item>,
    profile: &str,
    at: Timestamp,
) -> Result<RouteResponse, RouteError> {
    let starts = start_nodes(snapshot, start, at)?;
    if !snapshot.items.iter().any(|known| &known.key == item) {
        return Err(RouteError::UnknownItem(item.clone()));
    }
    let profile = snapshot
        .route_profiles
        .iter()
        .find(|known| known.name == profile)
        .ok_or_else(|| RouteError::UnknownProfile(profile.to_owned()))?;
    let goals = goals_for_item(snapshot, item.clone(), at);
    let graph = graphs.graph(snapshot)?;
    let request = RouteRequest {
        starts: &starts,
        goals: &goals,
        profile,
        closures: &snapshot.closures,
        at,
    };
    let response = match find_route(&graph, &request) {
        RouteResult::Found(route) => RouteResponse::Found {
            directions: directions(snapshot, &route, at)?,
            route: route.into(),
        },
        RouteResult::Blocked { fallback, blocking } => RouteResponse::Blocked {
            fallback: fallback.into(),
            blocking,
        },
        RouteResult::Closed { closures } => RouteResponse::Closed { closures },
        RouteResult::Unreachable => RouteResponse::Unreachable,
    };
    Ok(response)
}

/// Returns the start nodes of a start.
///
/// # Arguments
///
/// * `snapshot` - The snapshot of the building.
/// * `start` - Where the visitor starts.
/// * `at` - The moment, in UTC; decides which temporary racks are active.
///
/// # Returns
///
/// The node of the QR code, or the access nodes of the rack.
///
/// # Errors
///
/// * [`RouteError::UnknownQrCode`], [`RouteError::UnknownLevel`] or
///   [`RouteError::UnknownRack`] as for [`route_to_item`].
fn start_nodes(
    snapshot: &Snapshot,
    start: &Start,
    at: Timestamp,
) -> Result<Vec<Key<Node>>, RouteError> {
    match start {
        Start::QrCode(code) => snapshot
            .qr_codes
            .iter()
            .find(|qr_code| &qr_code.code == code)
            .and_then(|qr_code| qr_code.node.clone())
            .map(|node| vec![node])
            .ok_or_else(|| RouteError::UnknownQrCode(code.clone())),
        Start::Rack { ordinal, code } => {
            let level = snapshot
                .levels
                .iter()
                .find(|level| level.ordinal == *ordinal)
                .ok_or(RouteError::UnknownLevel(*ordinal))?;
            Ok(starts_for_rack(snapshot, level.key.clone(), code, at)?)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// The test building, in the snapshot format.
    const TEST_BUILDING: &str = include_str!("../../../fixtures/test-building.json");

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
