//! A route to an item on the server, with the same `routing` code as the PWA.
//!
//! See `docs/architecture.md` ("Requesting a route") and `docs/routing.md`.
//! The router works on the snapshot visitors get (ADR 0010), so the server
//! and the PWA see the same data and give the same steps. The graph is built
//! once per published plan and kept in a [`GraphCache`].

mod graph_cache;
mod response;

use core_types::{Item, Key, Node, Ordinal, Snapshot, Timestamp};
use routing::{
    DirectionsError, GraphError, RouteRequest, RouteResult, StartError, directions, find_route,
    goals_for_item, starts_for_rack,
};

pub use self::graph_cache::GraphCache;
pub use self::response::{RouteJson, RouteResponse};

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

/// A route request: where the visitor starts, the item, the route profile
/// and the moment.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteParameters {
    /// Where the visitor starts.
    pub start: Start,
    /// The key of the item.
    pub item: Key<Item>,
    /// The name of the route profile, such as `wheelchair`.
    pub profile: String,
    /// The moment the route is walked, in UTC.
    pub at: Timestamp,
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

/// Finds the route from a start to an item for a route profile.
///
/// # Arguments
///
/// * `snapshot` - The snapshot visitors get of the building.
/// * `graphs` - The cache that gives the graph of the snapshot's plan.
/// * `parameters` - The start, item, route profile and moment.
///
/// # Returns
///
/// The [`RouteResult`] of `routing::find_route` from the start nodes to the
/// access nodes of the racks that hold the item at the moment, with the
/// directions of a found route.
///
/// # Errors
///
/// * [`RouteError::UnknownQrCode`] if no QR code of the snapshot with this
///   code points to a node.
/// * [`RouteError::UnknownLevel`] if no level has the ordinal of a manual
///   entry.
/// * [`RouteError::UnknownRack`] if no active rack on that level has the code.
/// * [`RouteError::UnknownItem`] if the snapshot has no item with the key.
/// * [`RouteError::UnknownProfile`] if the snapshot has no profile with the
///   name.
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
    parameters: &RouteParameters,
) -> Result<RouteResponse, RouteError> {
    let RouteParameters {
        start,
        item,
        profile,
        at,
    } = parameters;
    let at = *at;
    let starts = start_nodes(snapshot, start, at)?;
    if !snapshot.items.iter().any(|known| &known.key == item) {
        return Err(RouteError::UnknownItem(item.clone()));
    }
    let profile = snapshot
        .route_profiles
        .iter()
        .find(|known| &known.name == profile)
        .ok_or_else(|| RouteError::UnknownProfile(profile.clone()))?;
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
