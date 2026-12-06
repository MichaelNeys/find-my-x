//! Builders and helpers shared by the router tests.
//!
//! Small hand-made snapshots keep the arithmetic of a test visible: every
//! node, length and speed is in the test itself. The test building in
//! `fixtures/` is read for the checks on a realistic building.

// Each test file uses only some of the helpers.
#![allow(dead_code)]
#![allow(clippy::unwrap_used)]

use core_types::{
    Building, Closure, ConnectorKind, DoorType, Edge, EdgeKind, EdgeStatus, Key, Level, Node,
    NodeKind, Ordinal, RouteProfile, Snapshot, Timestamp, VerticalConnector,
};
use routing::{Graph, Route, RouteRequest, RouteResult, find_route};

/// The hand-made test building, embedded at compile time.
const TEST_BUILDING: &str = include_str!("../../../../fixtures/test-building.json");

/// Tolerance for comparing costs, in seconds.
pub const TOLERANCE_S: f64 = 1e-9;

/// Reads the test building.
///
/// # Returns
///
/// The validated snapshot of the test building.
pub fn test_building() -> Snapshot {
    Snapshot::from_json(TEST_BUILDING).unwrap()
}

/// Returns a route profile of the test building by name.
///
/// # Arguments
///
/// * `snapshot` - The snapshot that holds the profile.
/// * `name` - The name of the profile, such as "wheelchair".
///
/// # Returns
///
/// A copy of the profile.
///
/// # Panics
///
/// Panics if the snapshot has no profile with that name.
pub fn profile_named(snapshot: &Snapshot, name: &str) -> RouteProfile {
    snapshot
        .route_profiles
        .iter()
        .find(|profile| profile.name == name)
        .unwrap()
        .clone()
}

/// Returns a profile that excludes nothing, adds no penalty and walks 1 m/s.
///
/// Tests change the fields they are about with struct update syntax, so the
/// expected cost depends only on what the test shows.
///
/// # Returns
///
/// The profile.
pub fn open_profile() -> RouteProfile {
    RouteProfile {
        name: "open".to_owned(),
        allow_steps: true,
        allow_stairs: true,
        max_slope_pct: None,
        min_width_m: None,
        elevator_penalty_s: 0.0,
        door_penalty_s: 0.0,
        manual_door_penalty_s: 0.0,
        walking_speed_m_s: 1.0,
    }
}

/// Builds a level.
///
/// # Arguments
///
/// * `key` - The key of the level.
/// * `ordinal` - Its ordinal; unique within the snapshot.
/// * `elevation_m` - Its height above the ground floor, in metres.
///
/// # Returns
///
/// The level, without an outline.
pub fn level(key: &str, ordinal: f64, elevation_m: f64) -> Level {
    Level {
        key: Key::new(key),
        ordinal: Ordinal::new(ordinal).unwrap(),
        name: key.to_owned(),
        elevation_m,
        outline: Vec::new(),
    }
}

/// Builds a junction node.
///
/// # Arguments
///
/// * `key` - The key of the node.
/// * `level` - The key of its level.
/// * `x` - Distance east of the origin, in metres.
/// * `y` - Distance north of the origin, in metres.
///
/// # Returns
///
/// The node.
pub fn junction(key: &str, level: &str, x: f64, y: f64) -> Node {
    Node {
        key: Key::new(key),
        level: Key::new(level),
        x,
        y,
        kind: NodeKind::Junction,
        label: None,
        connector: None,
    }
}

/// Builds a stop of a stairwell, elevator or ramp.
///
/// # Arguments
///
/// * `key` - The key of the node.
/// * `level` - The key of its level.
/// * `x` - Distance east of the origin, in metres.
/// * `y` - Distance north of the origin, in metres.
/// * `connector` - The key of the vertical connector it belongs to.
///
/// # Returns
///
/// The connector node.
pub fn stop(key: &str, level: &str, x: f64, y: f64, connector: &str) -> Node {
    Node {
        kind: NodeKind::Connector,
        connector: Some(Key::new(connector)),
        ..junction(key, level, x, y)
    }
}

/// Builds a stairwell.
///
/// # Arguments
///
/// * `key` - The key of the connector.
/// * `time_per_m_s` - Seconds per metre of height difference.
///
/// # Returns
///
/// The connector.
pub fn stairwell(key: &str, time_per_m_s: f64) -> VerticalConnector {
    VerticalConnector {
        key: Key::new(key),
        kind: ConnectorKind::Stairs,
        name: key.to_owned(),
        time_per_m_s: Some(time_per_m_s),
        wait_time_s: None,
    }
}

/// Builds an elevator.
///
/// # Arguments
///
/// * `key` - The key of the connector.
/// * `time_per_m_s` - Seconds per metre of height difference.
/// * `wait_time_s` - Average wait for the elevator, in seconds.
///
/// # Returns
///
/// The connector.
pub fn elevator(key: &str, time_per_m_s: f64, wait_time_s: f64) -> VerticalConnector {
    VerticalConnector {
        key: Key::new(key),
        kind: ConnectorKind::Elevator,
        name: key.to_owned(),
        time_per_m_s: Some(time_per_m_s),
        wait_time_s: Some(wait_time_s),
    }
}

/// Builds an open, two-way edge of a kind, 1.5 m wide, flat, cost factor 1.
///
/// A `step` gets 1 step and a `stairs` edge 10, as the schema requires; a
/// `door` is an open door.
///
/// # Arguments
///
/// * `key` - The key of the edge.
/// * `kind` - What kind of connection it is.
/// * `from_node` - The key of the start node.
/// * `to_node` - The key of the end node.
///
/// # Returns
///
/// The edge.
pub fn edge(key: &str, kind: EdgeKind, from_node: &str, to_node: &str) -> Edge {
    let step_count = match kind {
        EdgeKind::Step => 1,
        EdgeKind::Stairs => 10,
        _ => 0,
    };
    let door_type = (kind == EdgeKind::Door).then_some(DoorType::Open);
    Edge {
        key: Key::new(key),
        from_node: Key::new(from_node),
        to_node: Key::new(to_node),
        kind,
        length_override_m: None,
        width_m: 1.5,
        step_count,
        slope_pct: 0.0,
        door_type,
        one_way: false,
        cost_factor: 1.0,
        status: EdgeStatus::Open,
    }
}

/// Builds an open, two-way corridor.
///
/// # Arguments
///
/// * `key` - The key of the edge.
/// * `from_node` - The key of the start node.
/// * `to_node` - The key of the end node.
///
/// # Returns
///
/// The edge, as [`edge`] builds it.
pub fn corridor(key: &str, from_node: &str, to_node: &str) -> Edge {
    edge(key, EdgeKind::Corridor, from_node, to_node)
}

/// Builds a door of a given type.
///
/// # Arguments
///
/// * `key` - The key of the edge.
/// * `door_type` - How the door opens.
/// * `from_node` - The key of the start node.
/// * `to_node` - The key of the end node.
///
/// # Returns
///
/// The edge, as [`edge`] builds it.
pub fn door(key: &str, door_type: DoorType, from_node: &str, to_node: &str) -> Edge {
    Edge {
        door_type: Some(door_type),
        ..edge(key, EdgeKind::Door, from_node, to_node)
    }
}

/// Builds a validated snapshot from levels, connectors, nodes and edges.
///
/// # Arguments
///
/// * `levels` - The levels.
/// * `connectors` - The vertical connectors.
/// * `nodes` - The nodes.
/// * `edges` - The edges.
///
/// # Returns
///
/// The snapshot, without floor plan, catalogue or profiles.
///
/// # Panics
///
/// Panics if the snapshot breaks a rule of `Snapshot::validate`, so a test
/// never routes on a snapshot the database would reject.
pub fn snapshot(
    levels: Vec<Level>,
    connectors: Vec<VerticalConnector>,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
) -> Snapshot {
    let snapshot = Snapshot {
        building: Building {
            key: Key::new("test"),
            name: "Test".to_owned(),
            timezone: "Europe/Brussels".to_owned(),
            plan_version: 1,
        },
        levels,
        walls: Vec::new(),
        zones: Vec::new(),
        aisles: Vec::new(),
        racks: Vec::new(),
        rack_accesses: Vec::new(),
        vertical_connectors: connectors,
        nodes,
        edges,
        qr_codes: Vec::new(),
        items: Vec::new(),
        placements: Vec::new(),
        route_profiles: Vec::new(),
        closures: Vec::new(),
    };
    snapshot.validate().unwrap();
    snapshot
}

/// Builds a validated snapshot on one level, `floor` at elevation 0 m.
///
/// # Arguments
///
/// * `nodes` - The nodes; all on level `floor`.
/// * `edges` - The edges.
///
/// # Returns
///
/// The snapshot, as [`snapshot`] builds it.
pub fn flat_snapshot(nodes: Vec<Node>, edges: Vec<Edge>) -> Snapshot {
    snapshot(vec![level("floor", 0.0, 0.0)], Vec::new(), nodes, edges)
}

/// Returns the moment every test route is walked.
///
/// # Returns
///
/// 7 December 2026, 10:00 UTC.
pub fn at() -> Timestamp {
    Timestamp::parse("2026-12-07T10:00:00Z").unwrap()
}

/// Reads a moment in UTC.
///
/// # Arguments
///
/// * `text` - A UTC time such as `2026-12-07T10:00:00Z`.
///
/// # Returns
///
/// The timestamp.
///
/// # Panics
///
/// Panics if `text` is not a valid UTC timestamp.
pub fn timestamp(text: &str) -> Timestamp {
    Timestamp::parse(text).unwrap()
}

/// Builds a closure of edges on level `floor`, without a polygon.
///
/// # Arguments
///
/// * `key` - The key of the closure.
/// * `edges` - The keys of the edges it lists.
/// * `valid_from` - Its start, a UTC time such as `2026-12-07T09:00:00Z`.
/// * `valid_to` - Its end, a UTC time after `valid_from`.
///
/// # Returns
///
/// The closure, with the reason "works".
///
/// # Panics
///
/// Panics if `valid_from` or `valid_to` is not a valid UTC timestamp.
pub fn closure(key: &str, edges: &[&str], valid_from: &str, valid_to: &str) -> Closure {
    Closure {
        key: Key::new(key),
        level: Key::new("floor"),
        edges: edges.iter().map(|edge| Key::new(*edge)).collect(),
        polygon: None,
        reason: "works".to_owned(),
        valid_from: timestamp(valid_from),
        valid_to: timestamp(valid_to),
    }
}

/// Turns texts into node keys.
///
/// # Arguments
///
/// * `keys` - The texts of the keys.
///
/// # Returns
///
/// The keys, in the same order.
pub fn node_keys(keys: &[&str]) -> Vec<Key<Node>> {
    keys.iter().map(|key| Key::new(*key)).collect()
}

/// Builds the graph of a snapshot and searches it.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `starts` - The keys of the start nodes.
/// * `goals` - The keys of the goal nodes.
/// * `profile` - The route profile.
///
/// # Returns
///
/// The result of `find_route`.
///
/// # Panics
///
/// Panics if the graph cannot be built from the snapshot.
pub fn route_in(
    snapshot: &Snapshot,
    starts: &[&str],
    goals: &[&str],
    profile: &RouteProfile,
) -> RouteResult {
    let graph = Graph::from_snapshot(snapshot).unwrap();
    route_on(&graph, starts, goals, profile)
}

/// Searches a graph that was already built.
///
/// # Arguments
///
/// * `graph` - The walking graph.
/// * `starts` - The keys of the start nodes.
/// * `goals` - The keys of the goal nodes.
/// * `profile` - The route profile.
///
/// # Returns
///
/// The result of `find_route`.
pub fn route_on(
    graph: &Graph,
    starts: &[&str],
    goals: &[&str],
    profile: &RouteProfile,
) -> RouteResult {
    let starts = node_keys(starts);
    let goals = node_keys(goals);
    let request = RouteRequest {
        starts: &starts,
        goals: &goals,
        profile,
        closures: &[],
        at: at(),
    };
    find_route(graph, &request)
}

/// Builds the graph of a snapshot and searches it with closures at a moment.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `starts` - The keys of the start nodes.
/// * `goals` - The keys of the goal nodes.
/// * `profile` - The route profile.
/// * `closures` - The closures passed with the request.
/// * `at` - The moment the route is walked, in UTC.
///
/// # Returns
///
/// The result of `find_route`.
///
/// # Panics
///
/// Panics if the graph cannot be built from the snapshot.
pub fn route_with_closures(
    snapshot: &Snapshot,
    starts: &[&str],
    goals: &[&str],
    profile: &RouteProfile,
    closures: &[Closure],
    at: Timestamp,
) -> RouteResult {
    let graph = Graph::from_snapshot(snapshot).unwrap();
    let starts = node_keys(starts);
    let goals = node_keys(goals);
    let request = RouteRequest {
        starts: &starts,
        goals: &goals,
        profile,
        closures,
        at,
    };
    find_route(&graph, &request)
}

/// Returns the route of a [`RouteResult::Found`].
///
/// # Arguments
///
/// * `result` - The result of a search.
///
/// # Returns
///
/// The route.
///
/// # Panics
///
/// Panics if `result` is not `Found`.
pub fn expect_found(result: RouteResult) -> Route {
    let RouteResult::Found(route) = result else {
        panic!("expected a route, got {result:?}");
    };
    route
}

/// Returns the fallback route and the blocking edges of a
/// [`RouteResult::Blocked`].
///
/// # Arguments
///
/// * `result` - The result of a search.
///
/// # Returns
///
/// The fallback route and the texts of the blocking edge keys, in the order
/// the router gave them (walking order).
///
/// # Panics
///
/// Panics if `result` is not `Blocked`.
pub fn expect_blocked(result: RouteResult) -> (Route, Vec<String>) {
    let RouteResult::Blocked { fallback, blocking } = result else {
        panic!("expected a blocked route, got {result:?}");
    };
    let blocking = blocking.iter().map(ToString::to_string).collect();
    (fallback, blocking)
}

/// Returns the closures of a [`RouteResult::Closed`].
///
/// # Arguments
///
/// * `result` - The result of a search.
///
/// # Returns
///
/// The texts of the closure keys, in the order the router gave them
/// (walking order).
///
/// # Panics
///
/// Panics if `result` is not `Closed`.
pub fn expect_closed(result: RouteResult) -> Vec<String> {
    let RouteResult::Closed { closures } = result else {
        panic!("expected a closed route, got {result:?}");
    };
    closures.iter().map(ToString::to_string).collect()
}

/// Returns node keys as sorted text, to compare sets of nodes.
///
/// # Arguments
///
/// * `nodes` - The node keys, in any order.
///
/// # Returns
///
/// The texts of the keys, sorted, duplicates kept.
pub fn sorted_nodes(nodes: &[Key<Node>]) -> Vec<&str> {
    let mut texts: Vec<&str> = nodes.iter().map(Key::as_str).collect();
    texts.sort_unstable();
    texts
}

/// Returns the node keys of a route as text.
///
/// # Arguments
///
/// * `route` - The route.
///
/// # Returns
///
/// The texts of the node keys, in walking order.
pub fn route_nodes(route: &Route) -> Vec<&str> {
    route.nodes.iter().map(Key::as_str).collect()
}

/// Returns the edge keys of a route as text.
///
/// # Arguments
///
/// * `route` - The route.
///
/// # Returns
///
/// The texts of the edge keys, in walking order.
pub fn route_edges(route: &Route) -> Vec<&str> {
    route.edges.iter().map(Key::as_str).collect()
}

/// Checks that a cost equals the expected one within [`TOLERANCE_S`].
///
/// # Arguments
///
/// * `cost_s` - The cost the router returned, in seconds.
/// * `expected_s` - The cost worked out by hand, in seconds.
///
/// # Panics
///
/// Panics if the two differ by more than the tolerance.
pub fn assert_cost(cost_s: f64, expected_s: f64) {
    assert!(
        (cost_s - expected_s).abs() < TOLERANCE_S,
        "cost {cost_s} s, expected {expected_s} s"
    );
}
