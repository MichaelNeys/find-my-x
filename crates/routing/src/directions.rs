//! Directions: turns the node sequence of a route into steps for a visitor.
//!
//! See `docs/routing.md` ("From node sequence to directions"). A pure
//! function on the snapshot; after a scan or a manual entry the caller finds
//! a new route and asks for its directions again.

use core_types::{
    ArrivalRack, ConnectorKind, DirectionStep, Edge, EdgeKind, Key, Landmark, Level, Node,
    Snapshot, Timestamp, TurnDirection,
};

use crate::route::Route;
use crate::window::is_active;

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
/// A walk of 0 m is never given, wherever it falls, and the landmarks it
/// would pass are left out with it. Between two level changes, changes of
/// one kind on both sides of it merge into one run, and of different kinds
/// become two adjacent steps. At the start or before the arrival it is
/// simply left out, so a route can begin with a level change and end with a
/// level change directly followed by [`DirectionStep::Arrive`]. A route
/// whose only walking is 0 m gives only [`DirectionStep::Arrive`].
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
    let nodes = route_nodes(snapshot, route)?;
    let edges = route_edges(snapshot, route)?;
    let mut steps = StepBuilder::default();
    for (pair, edge) in nodes.windows(2).zip(&edges) {
        if let [(from, _), (to, to_level)] = pair {
            if from.level == to.level {
                steps.walk_segment(snapshot, from, to, at);
            } else {
                steps.change_level(edge, to_level)?;
            }
        }
    }
    let racks = nodes
        .last()
        .map(|(goal, _)| arrival_racks(snapshot, &goal.key, at))
        .unwrap_or_default();
    Ok(steps.finish(racks))
}

/// The steps of a route while they are being built, in walking order.
#[derive(Debug, Default)]
struct StepBuilder {
    /// The finished steps.
    steps: Vec<DirectionStep>,
    /// The walk in progress, if any: its planar length in metres and the
    /// landmarks passed so far.
    walk: Option<(f64, Vec<Landmark>)>,
    /// The direction of the last segment with a planar length, as (dx, dy)
    /// in metres; `None` at the start and after a level change.
    heading: Option<(f64, f64)>,
}

impl StepBuilder {
    /// Adds a segment walked on one level, from one route node to the next.
    ///
    /// A turn above [`STRAIGHT_MAX_DEG`] at `from` ends the walk in progress
    /// and starts a new one; otherwise `from` is passed inside the walk. A
    /// segment of zero planar length keeps the heading from before it.
    ///
    /// # Arguments
    ///
    /// * `snapshot` - The building, for the landmarks.
    /// * `from` - The node the segment starts at.
    /// * `to` - The node the segment ends at.
    /// * `at` - The moment the route is walked, in UTC.
    ///
    /// # Postconditions
    ///
    /// * A walk is in progress and its length grew by the planar length of
    ///   the segment.
    fn walk_segment(&mut self, snapshot: &Snapshot, from: &Node, to: &Node, at: Timestamp) {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let length_m = dx.hypot(dy);
        let heading = (length_m > 0.0).then_some((dx, dy));
        let turn = match (self.heading, heading) {
            (Some(incoming), Some(outgoing)) => turn_between(incoming, outgoing),
            _ => None,
        };
        let (distance_m, passes) = match (turn, self.walk.take()) {
            (Some((direction, angle_deg)), walk) => {
                self.end_walk(walk);
                self.steps.push(DirectionStep::Turn {
                    direction,
                    angle_deg,
                    at: landmark(snapshot, from, at),
                });
                (0.0, Vec::new())
            }
            (None, Some((distance_m, mut passes))) => {
                passes.extend(landmark(snapshot, from, at));
                (distance_m, passes)
            }
            // The node a walk starts at is never one of its landmarks.
            (None, None) => (0.0, Vec::new()),
        };
        self.walk = Some((distance_m + length_m, passes));
        if heading.is_some() {
            self.heading = heading;
        }
    }

    /// Adds a segment that changes the level, over a vertical edge.
    ///
    /// The walk in progress ends where the connector is entered, and the
    /// heading starts afresh after it; a walk of 0 m directly after a level
    /// change is left out. When the step before is then a level change over
    /// an edge of the same kind, the run goes on and that step now ends on
    /// `level`.
    ///
    /// # Arguments
    ///
    /// * `edge` - The route edge between the two nodes.
    /// * `level` - The level of the node the segment ends at.
    ///
    /// # Errors
    ///
    /// * [`DirectionsError::NotVerticalEdge`] when `edge` is not a `stairs`,
    ///   `elevator` or `ramp` edge.
    ///
    /// # Postconditions
    ///
    /// * No walk is in progress and the heading is unknown.
    fn change_level(&mut self, edge: &Edge, level: &Level) -> Result<(), DirectionsError> {
        let connector = match edge.kind {
            EdgeKind::Stairs => ConnectorKind::Stairs,
            EdgeKind::Elevator => ConnectorKind::Elevator,
            EdgeKind::Ramp => ConnectorKind::Ramp,
            EdgeKind::Corridor | EdgeKind::Door | EdgeKind::Step => {
                return Err(DirectionsError::NotVerticalEdge {
                    edge: edge.key.clone(),
                });
            }
        };
        let walk = self.walk.take();
        let after_level_change =
            matches!(self.steps.last(), Some(DirectionStep::ChangeLevel { .. }));
        let is_zero_m = walk
            .as_ref()
            .is_some_and(|(distance_m, _)| *distance_m == 0.0);
        if !(after_level_change && is_zero_m) {
            self.end_walk(walk);
        }
        self.heading = None;
        let step = DirectionStep::ChangeLevel {
            connector,
            level: level.key.clone(),
            ordinal: level.ordinal,
            level_name: level.name.clone(),
        };
        // Every walked segment leaves a walk, so a level change as the last
        // step means only level changes and 0 m walks lie between the two.
        let continues_run = matches!(
            self.steps.last(),
            Some(DirectionStep::ChangeLevel { connector: last, .. }) if *last == connector
        );
        if continues_run {
            self.steps.pop();
        }
        self.steps.push(step);
        Ok(())
    }

    /// Adds a finished walk as a step.
    ///
    /// # Arguments
    ///
    /// * `walk` - The walk: its planar length in metres and the landmarks
    ///   passed; `None` adds nothing.
    fn end_walk(&mut self, walk: Option<(f64, Vec<Landmark>)>) {
        if let Some((distance_m, passes)) = walk {
            self.steps.push(DirectionStep::Walk { distance_m, passes });
        }
    }

    /// Returns the steps, ending the walk in progress and adding the arrival.
    ///
    /// # Arguments
    ///
    /// * `racks` - The racks at the goal node, for the arrival.
    ///
    /// # Returns
    ///
    /// The steps in walking order, the last one [`DirectionStep::Arrive`].
    fn finish(mut self, racks: Vec<ArrivalRack>) -> Vec<DirectionStep> {
        let walk = self.walk.take();
        self.end_walk(walk);
        self.steps.push(DirectionStep::Arrive { racks });
        self.steps
    }
}

/// Returns the nodes of a route with their levels, in walking order.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `route` - The route.
///
/// # Returns
///
/// Each route node with its level.
///
/// # Errors
///
/// * [`DirectionsError::UnknownNode`] or [`DirectionsError::UnknownLevel`]
///   for the first route node, in walking order, that is not in `snapshot`
///   or whose level is not.
fn route_nodes<'a>(
    snapshot: &'a Snapshot,
    route: &Route,
) -> Result<Vec<(&'a Node, &'a Level)>, DirectionsError> {
    route
        .nodes
        .iter()
        .map(|key| {
            let node = snapshot
                .nodes
                .iter()
                .find(|node| node.key == *key)
                .ok_or_else(|| DirectionsError::UnknownNode { node: key.clone() })?;
            let level = snapshot
                .levels
                .iter()
                .find(|level| level.key == node.level)
                .ok_or_else(|| DirectionsError::UnknownLevel {
                    node: key.clone(),
                    level: node.level.clone(),
                })?;
            Ok((node, level))
        })
        .collect()
}

/// Returns the edges of a route, in walking order.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `route` - The route.
///
/// # Returns
///
/// Each route edge.
///
/// # Errors
///
/// * [`DirectionsError::UnknownEdge`] for the first route edge, in walking
///   order, that is not in `snapshot`.
fn route_edges<'a>(
    snapshot: &'a Snapshot,
    route: &Route,
) -> Result<Vec<&'a Edge>, DirectionsError> {
    route
        .edges
        .iter()
        .map(|key| {
            snapshot
                .edges
                .iter()
                .find(|edge| edge.key == *key)
                .ok_or_else(|| DirectionsError::UnknownEdge { edge: key.clone() })
        })
        .collect()
}

/// Returns the turn from one heading to the next, unless it is straight on.
///
/// # Arguments
///
/// * `incoming` - The heading before the node, as (dx, dy) in metres; not
///   of zero length.
/// * `outgoing` - The heading after the node, as (dx, dy) in metres; not of
///   zero length.
///
/// # Returns
///
/// The turn class and the signed angle in degrees in (-180, 180], positive
/// to the left; `None` when the angle is at most [`STRAIGHT_MAX_DEG`].
fn turn_between(incoming: (f64, f64), outgoing: (f64, f64)) -> Option<(TurnDirection, f64)> {
    let cross = incoming.0 * outgoing.1 - incoming.1 * outgoing.0;
    let dot = incoming.0 * outgoing.0 + incoming.1 * outgoing.1;
    let mut angle_deg = cross.atan2(dot).to_degrees();
    // A U-turn with a cross product of -0.0 gives -180, outside (-180, 180].
    if angle_deg <= -180.0 {
        angle_deg = 180.0;
    }
    let size_deg = angle_deg.abs();
    let left = angle_deg > 0.0;
    let direction = if size_deg <= STRAIGHT_MAX_DEG {
        return None;
    } else if size_deg <= SLIGHT_MAX_DEG {
        if left {
            TurnDirection::SlightLeft
        } else {
            TurnDirection::SlightRight
        }
    } else if size_deg < SHARP_MIN_DEG {
        if left {
            TurnDirection::Left
        } else {
            TurnDirection::Right
        }
    } else if left {
        TurnDirection::SharpLeft
    } else {
        TurnDirection::SharpRight
    };
    Some((direction, angle_deg))
}

/// Returns a node as a landmark, if a visitor can recognise it.
///
/// # Arguments
///
/// * `snapshot` - The building, with its QR codes.
/// * `node` - The node.
/// * `at` - The moment the route is walked, in UTC.
///
/// # Returns
///
/// The landmark with the node's label and the codes of the QR codes that
/// point to it and are not retired at `at`, in snapshot order; `None` when
/// it has neither a label nor such a code.
fn landmark(snapshot: &Snapshot, node: &Node, at: Timestamp) -> Option<Landmark> {
    let qr_codes: Vec<String> = snapshot
        .qr_codes
        .iter()
        .filter(|qr_code| qr_code.node.as_ref() == Some(&node.key))
        .filter(|qr_code| qr_code.retired_at.is_none_or(|retired_at| retired_at > at))
        .map(|qr_code| qr_code.code.clone())
        .collect();
    (node.label.is_some() || !qr_codes.is_empty()).then(|| Landmark {
        node: node.key.clone(),
        label: node.label.clone(),
        qr_codes,
    })
}

/// Returns the racks a visitor reaches at the goal node.
///
/// # Arguments
///
/// * `snapshot` - The building, with its racks and access points.
/// * `goal` - The goal node.
/// * `at` - The moment the route is walked, in UTC.
///
/// # Returns
///
/// Every rack active at `at` with `goal` as an access point, with that
/// access point's label as its side, in snapshot order.
fn arrival_racks(snapshot: &Snapshot, goal: &Key<Node>, at: Timestamp) -> Vec<ArrivalRack> {
    snapshot
        .racks
        .iter()
        .filter(|rack| is_active(rack.valid_from, rack.valid_to, at))
        .filter_map(|rack| {
            let access = snapshot
                .rack_accesses
                .iter()
                .find(|access| access.rack == rack.key && access.node == *goal)?;
            Some(ArrivalRack {
                rack: rack.key.clone(),
                code: rack.code.clone(),
                side: access.label.clone(),
            })
        })
        .collect()
}
