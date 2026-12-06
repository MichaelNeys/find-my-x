//! Builds the snapshot and the reference arcs of a generated case.

use core_types::{
    DoorType, Edge, EdgeKind, EdgeStatus, Level, Node, RouteProfile, VerticalConnector,
};

use super::super::{elevator, junction, level, snapshot, stairwell, stop};
use super::{Case, CaseSpec, ElevatorSpec, StairsSpec, WalkEdgeSpec, WalkKind};

/// The parts of a case while [`build_case`] adds to them.
struct Parts {
    /// The elevation of each level, in metres.
    elevations_m: Vec<f64>,
    /// The nodes; node i is `nodes[i]`.
    nodes: Vec<Node>,
    /// The level index of each node.
    node_levels: Vec<usize>,
    /// The vertical connectors.
    connectors: Vec<VerticalConnector>,
    /// The edges.
    edges: Vec<Edge>,
    /// Arcs of the reference search, as (from, to, cost in seconds).
    arcs: Vec<(usize, usize, f64)>,
}

/// Returns the planar distance between two nodes.
///
/// # Arguments
///
/// * `from` - One node.
/// * `to` - The other node.
///
/// # Returns
///
/// The distance in metres, ignoring the levels.
fn planar_m(from: &Node, to: &Node) -> f64 {
    (to.x - from.x).hypot(to.y - from.y)
}

/// Returns the status of a generated edge.
///
/// # Arguments
///
/// * `closed` - Whether the edge is closed.
///
/// # Returns
///
/// `Closed` or `Open`.
fn edge_status(closed: bool) -> EdgeStatus {
    if closed {
        EdgeStatus::Closed
    } else {
        EdgeStatus::Open
    }
}

/// Builds the snapshot of a case and the arcs of the reference search.
///
/// # Arguments
///
/// * `spec` - What was generated.
///
/// # Returns
///
/// The case.
///
/// # Panics
///
/// Panics if the generated snapshot breaks a rule of `Snapshot::validate`.
pub fn build_case(spec: &CaseSpec) -> Case {
    let profile = spec.profile.clone();
    let (levels, mut parts) = start_parts(spec);
    if let Some(stairs) = spec.stairs.as_ref().filter(|_| levels.len() >= 2) {
        add_stairs(&mut parts, stairs, profile.walking_speed_m_s);
    }
    if let Some(lift) = &spec.elevator {
        add_elevator(&mut parts, lift, &profile);
    }
    for (index, walk) in spec.edges.iter().enumerate() {
        add_walk_edge(&mut parts, index, walk, &profile);
    }

    let mut arcs = vec![Vec::new(); parts.nodes.len()];
    for (from, to, cost_s) in parts.arcs {
        arcs[from].push((to, cost_s));
    }
    let nodes = parts.nodes;
    let start_indices: Vec<usize> = spec.starts.iter().map(|i| i.index(nodes.len())).collect();
    let goal_indices: Vec<usize> = spec.goals.iter().map(|i| i.index(nodes.len())).collect();
    let starts = start_indices
        .iter()
        .map(|&i| nodes[i].key.clone())
        .collect();
    let goals = goal_indices.iter().map(|&i| nodes[i].key.clone()).collect();
    Case {
        snapshot: snapshot(levels, parts.connectors, nodes, parts.edges),
        profile,
        starts,
        goals,
        start_indices,
        goal_indices,
        arcs,
    }
}

/// Builds the levels and the junctions of a case.
///
/// # Arguments
///
/// * `spec` - What was generated.
///
/// # Returns
///
/// The levels, and the parts with the elevations and the junctions.
fn start_parts(spec: &CaseSpec) -> (Vec<Level>, Parts) {
    let level_count = spec.level_heights_m.len();
    let mut elevations_m = Vec::with_capacity(level_count);
    let mut elevation_m = 0.0;
    for (index, height_m) in spec.level_heights_m.iter().enumerate() {
        if index > 0 {
            elevation_m += height_m;
        }
        elevations_m.push(elevation_m);
    }
    let levels = elevations_m
        .iter()
        .enumerate()
        .map(|(index, elevation_m)| level(&format!("level-{index}"), index as f64, *elevation_m))
        .collect();

    let mut nodes = Vec::new();
    let mut node_levels = Vec::new();
    for (index, (level_index, x, y)) in spec.junctions.iter().enumerate() {
        let level_index = level_index.index(level_count);
        nodes.push(junction(
            &format!("junction-{index}"),
            &format!("level-{level_index}"),
            *x,
            *y,
        ));
        node_levels.push(level_index);
    }
    let parts = Parts {
        elevations_m,
        nodes,
        node_levels,
        connectors: Vec::new(),
        edges: Vec::new(),
        arcs: Vec::new(),
    };
    (levels, parts)
}

/// Adds a stairwell with a stop on every level, its flights and their arcs.
///
/// # Arguments
///
/// * `parts` - The case so far; it has two levels or more.
/// * `stairs` - The generated stairwell.
/// * `speed` - The walking speed of the profile, in m/s.
fn add_stairs(parts: &mut Parts, stairs: &StairsSpec, speed: f64) {
    let level_count = parts.elevations_m.len();
    parts
        .connectors
        .push(stairwell("stairs", stairs.time_per_m_s));
    let first = parts.nodes.len();
    for (level_index, &(x, y)) in stairs.positions.iter().take(level_count).enumerate() {
        parts.nodes.push(stop(
            &format!("stairs-{level_index}"),
            &format!("level-{level_index}"),
            x,
            y,
            "stairs",
        ));
        parts.node_levels.push(level_index);
    }
    for level_index in 0..level_count - 1 {
        let (down, up) = (first + level_index, first + level_index + 1);
        let closed = stairs.closed[level_index];
        parts.edges.push(Edge {
            status: edge_status(closed),
            ..super::super::edge(
                &format!("flight-{level_index}"),
                EdgeKind::Stairs,
                parts.nodes[down].key.as_str(),
                parts.nodes[up].key.as_str(),
            )
        });
        if !closed {
            let height_m =
                (parts.elevations_m[level_index + 1] - parts.elevations_m[level_index]).abs();
            let cost_s = (stairs.time_per_m_s * height_m)
                .max(planar_m(&parts.nodes[down], &parts.nodes[up]) / speed);
            parts.arcs.push((down, up, cost_s));
            parts.arcs.push((up, down, cost_s));
        }
    }
}

/// Adds an elevator with its stops and edges, if it has two stops or more.
///
/// # Arguments
///
/// * `parts` - The case so far.
/// * `lift` - The generated elevator.
/// * `profile` - The route profile.
fn add_elevator(parts: &mut Parts, lift: &ElevatorSpec, profile: &RouteProfile) {
    let level_count = parts.elevations_m.len();
    let stop_levels: Vec<usize> = (0..level_count).filter(|&i| lift.stops_at[i]).collect();
    if stop_levels.len() < 2 {
        return;
    }
    parts
        .connectors
        .push(elevator("lift", lift.time_per_m_s, lift.wait_time_s));
    let first = parts.nodes.len();
    for &level_index in &stop_levels {
        let (x, y) = lift.positions[level_index];
        parts.nodes.push(stop(
            &format!("lift-{level_index}"),
            &format!("level-{level_index}"),
            x,
            y,
            "lift",
        ));
        parts.node_levels.push(level_index);
    }
    // Elevator edge j joins stop j and stop j + 1.
    for j in 0..stop_levels.len() - 1 {
        parts.edges.push(Edge {
            status: edge_status(lift.closed[j]),
            ..super::super::edge(
                &format!("lift-edge-{j}"),
                EdgeKind::Elevator,
                parts.nodes[first + j].key.as_str(),
                parts.nodes[first + j + 1].key.as_str(),
            )
        });
    }
    add_rides(parts, lift, profile, first, &stop_levels);
}

/// Adds the arcs of every elevator ride that passes no closed edge.
///
/// # Arguments
///
/// * `parts` - The case so far, with the elevator stops added.
/// * `lift` - The generated elevator.
/// * `profile` - The route profile.
/// * `first` - The node index of the lowest stop.
/// * `stop_levels` - The level index of each stop, from low to high.
fn add_rides(
    parts: &mut Parts,
    lift: &ElevatorSpec,
    profile: &RouteProfile,
    first: usize,
    stop_levels: &[usize],
) {
    let nodes = &parts.nodes;
    for p in 0..stop_levels.len() {
        for q in p + 1..stop_levels.len() {
            if (p..q).any(|j| lift.closed[j]) {
                continue;
            }
            let walking_m: f64 = (p..q)
                .map(|j| planar_m(&nodes[first + j], &nodes[first + j + 1]))
                .sum();
            let height_m =
                (parts.elevations_m[stop_levels[q]] - parts.elevations_m[stop_levels[p]]).abs();
            let ride_s =
                lift.wait_time_s + lift.time_per_m_s * height_m + profile.elevator_penalty_s;
            let cost_s = ride_s.max(walking_m / profile.walking_speed_m_s);
            parts.arcs.push((first + p, first + q, cost_s));
            parts.arcs.push((first + q, first + p, cost_s));
        }
    }
}

/// Adds a generated edge that is not stairs or an elevator, and its arcs.
///
/// An edge from a node to itself is skipped, and an edge between two levels
/// becomes a ramp.
///
/// # Arguments
///
/// * `parts` - The case so far, with all nodes added.
/// * `index` - The number of the edge, for its key.
/// * `walk` - The generated edge.
/// * `profile` - The route profile.
fn add_walk_edge(parts: &mut Parts, index: usize, walk: &WalkEdgeSpec, profile: &RouteProfile) {
    let from = walk.from.index(parts.nodes.len());
    let to = walk.to.index(parts.nodes.len());
    if from == to {
        return;
    }
    // Only a ramp may join two levels.
    let kind = if parts.node_levels[from] == parts.node_levels[to] {
        walk.kind
    } else {
        WalkKind::Ramp
    };
    let (edge_kind, door_type, penalty_s) = walk_kind_parts(kind, profile);
    parts.edges.push(Edge {
        door_type,
        slope_pct: if edge_kind == EdgeKind::Ramp {
            6.0
        } else {
            0.0
        },
        one_way: walk.one_way,
        cost_factor: walk.cost_factor,
        status: edge_status(walk.closed),
        ..super::super::edge(
            &format!("walk-{index}"),
            edge_kind,
            parts.nodes[from].key.as_str(),
            parts.nodes[to].key.as_str(),
        )
    });
    if !walk.closed {
        let cost_s = planar_m(&parts.nodes[from], &parts.nodes[to]) / profile.walking_speed_m_s
            * walk.cost_factor
            + penalty_s;
        parts.arcs.push((from, to, cost_s));
        if !walk.one_way {
            parts.arcs.push((to, from, cost_s));
        }
    }
}

/// Returns the edge kind, door type and penalty of a generated walk kind.
///
/// # Arguments
///
/// * `kind` - The generated kind.
/// * `profile` - The route profile, for the door penalties.
///
/// # Returns
///
/// The edge kind, the door type if it is a door, and the penalty in seconds.
fn walk_kind_parts(kind: WalkKind, profile: &RouteProfile) -> (EdgeKind, Option<DoorType>, f64) {
    match kind {
        WalkKind::Corridor => (EdgeKind::Corridor, None, 0.0),
        WalkKind::OpenDoor => (EdgeKind::Door, Some(DoorType::Open), 0.0),
        WalkKind::AutomaticDoor => (
            EdgeKind::Door,
            Some(DoorType::Automatic),
            profile.door_penalty_s,
        ),
        WalkKind::ManualDoor => (
            EdgeKind::Door,
            Some(DoorType::Manual),
            profile.manual_door_penalty_s,
        ),
        WalkKind::Step => (EdgeKind::Step, None, 0.0),
        WalkKind::Ramp => (EdgeKind::Ramp, None, 0.0),
    }
}
