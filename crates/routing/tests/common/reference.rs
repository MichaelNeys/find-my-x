//! A reference search for any snapshot: the arcs a route profile allows, with
//! their costs computed by the rules of `docs/routing.md` ("Cost function",
//! "Route profiles") without the router, and plain Dijkstra over them.

use std::collections::HashMap;

use core_types::{DoorType, Edge, EdgeKind, EdgeStatus, Node, RouteProfile, Snapshot};

/// For each node index in `snapshot.nodes`, the nodes it leads to and the
/// cost in seconds.
pub type Arcs = Vec<Vec<(usize, f64)>>;

/// Returns whether a route profile allows an edge.
///
/// # Arguments
///
/// * `profile` - The route profile.
/// * `edge` - The edge.
///
/// # Returns
///
/// `false` for stairs or a step the profile excludes, a slope above its
/// maximum or a width below its minimum; `true` otherwise.
pub fn profile_allows(profile: &RouteProfile, edge: &Edge) -> bool {
    let excluded_kind = match edge.kind {
        EdgeKind::Step => !profile.allow_steps,
        EdgeKind::Stairs => !profile.allow_stairs,
        _ => false,
    };
    !excluded_kind
        && profile
            .max_slope_pct
            .is_none_or(|max| edge.slope_pct <= max)
        && profile.min_width_m.is_none_or(|min| edge.width_m >= min)
}

/// Builds the arcs of a snapshot for a route profile, without closures.
///
/// Closed edges never count. Every edge but an elevator edge gives an arc
/// (two unless it is one-way); elevator edges give one arc per ride between
/// two stops of the same elevator.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `profile` - The route profile, for the speed and the penalties.
/// * `use_exclusions` - Whether the profile's exclusions apply.
///
/// # Returns
///
/// The arcs, indexed like `snapshot.nodes`.
pub fn arcs(snapshot: &Snapshot, profile: &RouteProfile, use_exclusions: bool) -> Arcs {
    let index: HashMap<&str, usize> = snapshot
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.key.as_str(), i))
        .collect();
    let usable: Vec<&Edge> = snapshot
        .edges
        .iter()
        .filter(|edge| edge.status == EdgeStatus::Open)
        .filter(|edge| !use_exclusions || profile_allows(profile, edge))
        .collect();
    let mut arcs = vec![Vec::new(); snapshot.nodes.len()];
    for edge in usable.iter().filter(|edge| edge.kind != EdgeKind::Elevator) {
        let (from, to) = (index[edge.from_node.as_str()], index[edge.to_node.as_str()]);
        let cost_s = walk_cost_s(snapshot, profile, edge);
        arcs[from].push((to, cost_s));
        if !edge.one_way {
            arcs[to].push((from, cost_s));
        }
    }
    let lift_edges: Vec<(usize, usize, bool)> = usable
        .iter()
        .filter(|edge| edge.kind == EdgeKind::Elevator)
        .map(|edge| {
            let from = index[edge.from_node.as_str()];
            (from, index[edge.to_node.as_str()], edge.one_way)
        })
        .collect();
    for start in 0..snapshot.nodes.len() {
        add_rides(snapshot, profile, &lift_edges, start, &mut arcs);
    }
    arcs
}

/// Returns the cost of walking an edge that is not an elevator edge.
///
/// # Arguments
///
/// * `snapshot` - The building, for levels and connectors.
/// * `profile` - The route profile.
/// * `edge` - The edge.
///
/// # Returns
///
/// The cost in seconds.
fn walk_cost_s(snapshot: &Snapshot, profile: &RouteProfile, edge: &Edge) -> f64 {
    let (from, to) = (
        node(snapshot, edge.from_node.as_str()),
        node(snapshot, edge.to_node.as_str()),
    );
    let walking_s = planar_m(from, to) / profile.walking_speed_m_s;
    if edge.kind == EdgeKind::Stairs {
        let height_m = (elevation_m(snapshot, to) - elevation_m(snapshot, from)).abs();
        return (time_per_m_s(snapshot, from) * height_m).max(walking_s);
    }
    let penalty_s = match edge.door_type {
        Some(DoorType::Automatic) => profile.door_penalty_s,
        Some(DoorType::Manual) => profile.manual_door_penalty_s,
        Some(DoorType::Open) | None => 0.0,
    };
    walking_s * edge.cost_factor + penalty_s
}

/// Adds an arc for every ride from one elevator stop up or down the chain of
/// usable elevator edges.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `profile` - The route profile.
/// * `lift_edges` - The usable elevator edges, as (from, to, one-way).
/// * `start` - The node index the rides start at.
/// * `arcs` - The arcs to add to.
fn add_rides(
    snapshot: &Snapshot,
    profile: &RouteProfile,
    lift_edges: &[(usize, usize, bool)],
    start: usize,
    arcs: &mut Arcs,
) {
    let first = &snapshot.nodes[start];
    let Some(lift) = snapshot
        .vertical_connectors
        .iter()
        .find(|connector| Some(&connector.key) == first.connector.as_ref())
    else {
        return;
    };
    // Walk the chain from `start`, never back to a stop already passed.
    let mut passed = vec![start];
    let mut stack = vec![(start, 0.0)];
    while let Some((at, walked_m)) = stack.pop() {
        for stop in next_stops(lift_edges, at) {
            let node = &snapshot.nodes[stop];
            if passed.contains(&stop) || node.connector != first.connector {
                continue;
            }
            passed.push(stop);
            let walked_m = walked_m + planar_m(&snapshot.nodes[at], node);
            let height_m = (elevation_m(snapshot, node) - elevation_m(snapshot, first)).abs();
            let ride_s = lift.wait_time_s.unwrap_or(0.0)
                + lift.time_per_m_s.unwrap_or(0.0) * height_m
                + profile.elevator_penalty_s;
            arcs[start].push((stop, ride_s.max(walked_m / profile.walking_speed_m_s)));
            stack.push((stop, walked_m));
        }
    }
}

/// Returns the stops one usable elevator edge away from a stop.
///
/// # Arguments
///
/// * `lift_edges` - The usable elevator edges, as (from, to, one-way).
/// * `at` - The node index of the stop.
///
/// # Returns
///
/// The node indices of the next stops, following one-way edges forwards only.
fn next_stops(lift_edges: &[(usize, usize, bool)], at: usize) -> impl Iterator<Item = usize> + '_ {
    lift_edges.iter().filter_map(move |&(from, to, one_way)| {
        if from == at {
            Some(to)
        } else if to == at && !one_way {
            Some(from)
        } else {
            None
        }
    })
}

/// Returns a node of a snapshot by key.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `key` - The key of the node, as text.
///
/// # Returns
///
/// The node.
///
/// # Panics
///
/// Panics if the snapshot has no node with that key.
fn node<'a>(snapshot: &'a Snapshot, key: &str) -> &'a Node {
    snapshot
        .nodes
        .iter()
        .find(|node| node.key.as_str() == key)
        .unwrap()
}

/// Returns the elevation of a node's level.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `node` - The node.
///
/// # Returns
///
/// The `elevation_m` of its level, in metres.
///
/// # Panics
///
/// Panics if the snapshot does not know the node's level.
fn elevation_m(snapshot: &Snapshot, node: &Node) -> f64 {
    snapshot
        .levels
        .iter()
        .find(|level| level.key == node.level)
        .unwrap()
        .elevation_m
}

/// Returns the time per metre of a stairs node's connector.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `node` - A stop of the stairwell.
///
/// # Returns
///
/// The connector's `time_per_m_s`, in seconds per metre.
///
/// # Panics
///
/// Panics if the node has no connector with a time per metre.
fn time_per_m_s(snapshot: &Snapshot, node: &Node) -> f64 {
    snapshot
        .vertical_connectors
        .iter()
        .find(|connector| Some(&connector.key) == node.connector.as_ref())
        .and_then(|connector| connector.time_per_m_s)
        .unwrap()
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

/// Finds the cheapest cost from any start to any goal with plain Dijkstra.
///
/// # Arguments
///
/// * `arcs` - For each node, the nodes it leads to and the cost in seconds.
/// * `starts` - The start nodes; each starts at cost 0.
/// * `goals` - The goal nodes.
///
/// # Returns
///
/// The lowest cost in seconds, or `None` if no goal can be reached.
pub fn dijkstra_cost_s(arcs: &Arcs, starts: &[usize], goals: &[usize]) -> Option<f64> {
    let mut costs_s = vec![f64::INFINITY; arcs.len()];
    let mut is_done = vec![false; arcs.len()];
    for &start in starts {
        costs_s[start] = 0.0;
    }
    while let Some(node) = (0..arcs.len())
        .filter(|&node| !is_done[node] && costs_s[node].is_finite())
        .min_by(|&a, &b| costs_s[a].total_cmp(&costs_s[b]))
    {
        is_done[node] = true;
        for &(to, cost_s) in &arcs[node] {
            costs_s[to] = costs_s[to].min(costs_s[node] + cost_s);
        }
    }
    goals
        .iter()
        .map(|&goal| costs_s[goal])
        .filter(|cost_s| cost_s.is_finite())
        .min_by(f64::total_cmp)
}
