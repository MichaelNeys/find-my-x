//! Directions: turns the node sequence of a route into steps for a visitor.
//!
//! See `docs/routing.md` ("From node sequence to directions"). A pure
//! function on the snapshot; after a scan or a manual entry the caller finds
//! a new route and asks for its directions again.

use core_types::{DirectionStep, Edge, Key, Level, Node, Snapshot, Timestamp};

use crate::route::Route;

/// The largest turn angle, in degrees, that still counts as straight on.
pub const STRAIGHT_MAX_DEG: f64 = 20.0;

/// The largest turn angle, in degrees, that counts as a slight turn.
pub const SLIGHT_MAX_DEG: f64 = 45.0;

/// The smallest turn angle, in degrees, that counts as a sharp turn.
pub const SHARP_MIN_DEG: f64 = 135.0;

/// Why the directions of a route cannot be given.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DirectionsError {
    /// A node of the route is not in the snapshot.
    #[error("route node {node:?} is not in the snapshot")]
    UnknownNode {
        /// The first missing node, in walking order.
        node: Key<Node>,
    },
    /// A node of the route is on a level that is not in the snapshot.
    #[error("node {node:?} is on unknown level {level:?}")]
    UnknownLevel {
        /// The first node on a missing level, in walking order.
        node: Key<Node>,
        /// The level it names.
        level: Key<Level>,
    },
    /// An edge of the route is not in the snapshot.
    #[error("route edge {edge:?} is not in the snapshot")]
    UnknownEdge {
        /// The first missing edge, in walking order.
        edge: Key<Edge>,
    },
    /// An edge of the route joins two levels but is not a stairs, elevator
    /// or ramp edge, so the kind of the level change is unknown.
    #[error("edge {edge:?} changes the level but is not a vertical edge")]
    NotVerticalEdge {
        /// The edge.
        edge: Key<Edge>,
    },
}

/// Returns the steps a visitor follows along a route.
///
/// Coordinates are metres with x to the east and y to the north. The turn
/// angle at a node is the signed angle from the incoming to the outgoing
/// heading, in degrees in (-180, 180], positive to the left. An angle of at
/// most [`STRAIGHT_MAX_DEG`] is straight on: no turn, and the walks on both
/// sides merge. Up to [`SLIGHT_MAX_DEG`] it is a slight turn, from
/// [`SHARP_MIN_DEG`] a sharp one, and a plain left or right in between. A
/// segment of zero planar length has no heading, adds 0 m and counts as
/// straight on. Walk distances are planar; `length_override_m` plays no part.
///
/// Consecutive nodes on different levels are a level change. A run of
/// level changes over edges of one kind is one
/// [`DirectionStep::ChangeLevel`] to the level of the last node of the run;
/// a run is split where the edge kind changes, so stairs directly followed
/// by an elevator give two steps, each to the level at the end of its part.
/// Its connector is the kind of the level-changing edges in
/// `route.edges`: a `stairs`, `elevator` or `ramp` edge gives
/// [`ConnectorKind::Stairs`](core_types::ConnectorKind::Stairs),
/// `Elevator` or `Ramp`. Level-changing edges belong to that step: their
/// planar length is in no walk, and no turn is computed onto or off them, so
/// the walk before ends at the node where the connector is entered and the
/// heading starts afresh after it. A ramp with both ends on one level is
/// walking. A zero-length segment keeps the heading from before it, so a
/// turn right after it is still found.
///
/// A node is a landmark when it has a label or a QR code that is not retired
/// at `at`; the landmark lists the codes not retired at `at`, in snapshot
/// order. Landmarks strictly inside a walk are in its `passes`; the node of
/// a turn is its `at`. The start, the goal and the nodes of a level change
/// are never listed as landmarks.
///
/// # Arguments
///
/// * `snapshot` - The building the route was found in.
/// * `route` - The route, as `find_route` returns it.
/// * `at` - The moment the route is walked, in UTC; decides which QR codes
///   are in use and which racks are active.
///
/// # Returns
///
/// The steps in walking order. The last step is always [`DirectionStep::Arrive`]
/// with every rack active at `at` (`valid_from <= at < valid_to`, a missing
/// bound open) that has the goal node as an access point, with the access
/// point's label as its side, in snapshot order. A route of one node gives
/// only that [`DirectionStep::Arrive`].
///
/// # Errors
///
/// * [`DirectionsError::UnknownNode`] with the first node of the route, in
///   walking order, that is not in `snapshot`.
/// * [`DirectionsError::UnknownLevel`] with the first node of the route, in
///   walking order, whose level is not in `snapshot`.
/// * [`DirectionsError::UnknownEdge`] with the first edge of the route, in
///   walking order, that is not in `snapshot`.
/// * [`DirectionsError::NotVerticalEdge`] when an edge between two route
///   nodes on different levels is not a `stairs`, `elevator` or `ramp` edge.
///
/// # Panics
///
/// Never panics; missing nodes, levels and edges give an error.
///
/// # Preconditions
///
/// * `route.nodes` is not empty.
/// * `route.edges[i]` connects `route.nodes[i]` and `route.nodes[i + 1]`.
///
/// # Postconditions
///
/// * `snapshot` and `route` are not changed.
pub fn directions(
    snapshot: &Snapshot,
    route: &Route,
    at: Timestamp,
) -> Result<Vec<DirectionStep>, DirectionsError> {
    let _ = (snapshot, route, at);
    todo!("implemented by the implementer agent")
}
