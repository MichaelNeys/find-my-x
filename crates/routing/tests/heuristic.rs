//! Checks that A* stays optimal: on generated buildings its cost equals the
//! cost of a plain Dijkstra search, so the heuristic never overestimates.
//!
//! See `docs/routing.md` ("Heuristic across floors", "Cost function",
//! "Testing") and ADR 0008. The generated buildings have up to three levels,
//! corridors, doors of every type, steps, ramps within and between levels
//! (the case that ruled out a height term), a stairwell and an elevator with
//! rides that pass stops, one-way and closed edges, and several starts and
//! goals. The profile excludes nothing, so the result is either `Found` or
//! `Unreachable`.
//!
//! The reference below computes the cost of every edge and ride by the rules
//! of `docs/routing.md` on its own, and searches with Dijkstra (no heuristic).

#![allow(clippy::unwrap_used)]

mod common;

use common::{at, elevator, junction, level, open_profile, snapshot, stairwell, stop};
use core_types::{DoorType, Edge, EdgeKind, EdgeStatus, Key, Node, RouteProfile, Snapshot};
use proptest::prelude::*;
use proptest::sample::Index;
use routing::{Graph, RouteRequest, RouteResult, find_route};

/// Relative tolerance between the A* and the Dijkstra cost.
const RELATIVE_TOLERANCE: f64 = 1e-9;

/// The most levels a generated building has.
const MAX_LEVELS: usize = 3;

/// The kind of a generated edge that is not stairs or an elevator.
#[derive(Debug, Clone, Copy, PartialEq)]
enum WalkKind {
    /// A corridor.
    Corridor,
    /// A door that is always open.
    OpenDoor,
    /// A door that opens by itself.
    AutomaticDoor,
    /// A door that has to be pushed or pulled.
    ManualDoor,
    /// A step.
    Step,
    /// A ramp; also used for every edge between two levels.
    Ramp,
}

/// A generated edge between two of the generated nodes.
#[derive(Debug, Clone)]
struct WalkEdgeSpec {
    /// Picks the start node.
    from: Index,
    /// Picks the end node.
    to: Index,
    /// What kind of edge it is.
    kind: WalkKind,
    /// Multiplies the walking time; at least 1.
    cost_factor: f64,
    /// Whether the edge is one-way.
    one_way: bool,
    /// Whether the edge is closed.
    closed: bool,
}

/// A generated stairwell with a stop on every level.
#[derive(Debug, Clone)]
struct StairsSpec {
    /// Seconds per metre of height difference.
    time_per_m_s: f64,
    /// The (x, y) of the stop on each level, in metres; [`MAX_LEVELS`] long.
    positions: Vec<(f64, f64)>,
    /// Whether the flight above each level is closed; [`MAX_LEVELS`] long.
    closed: Vec<bool>,
}

/// A generated elevator with stops on some of the levels.
#[derive(Debug, Clone)]
struct ElevatorSpec {
    /// Seconds per metre of height difference.
    time_per_m_s: f64,
    /// Average wait, in seconds.
    wait_time_s: f64,
    /// Whether the elevator stops on each level; [`MAX_LEVELS`] long.
    stops_at: Vec<bool>,
    /// The (x, y) of the stop on each level, in metres; [`MAX_LEVELS`] long.
    positions: Vec<(f64, f64)>,
    /// Whether the elevator edge above each stop is closed; [`MAX_LEVELS`] long.
    closed: Vec<bool>,
}

/// Everything that is generated for one case.
#[derive(Debug, Clone)]
struct CaseSpec {
    /// The height of each level above the one below it, in metres; the first
    /// level is at 0 m.
    level_heights_m: Vec<f64>,
    /// The junctions: which level, x and y in metres.
    junctions: Vec<(Index, f64, f64)>,
    /// The stairwell, if any; only built with two levels or more.
    stairs: Option<StairsSpec>,
    /// The elevator, if any; only built with two stops or more.
    elevator: Option<ElevatorSpec>,
    /// The other edges.
    edges: Vec<WalkEdgeSpec>,
    /// The route profile.
    profile: RouteProfile,
    /// Pick the start nodes.
    starts: Vec<Index>,
    /// Pick the goal nodes.
    goals: Vec<Index>,
}

/// A generated building, with the arcs the reference search walks.
struct Case {
    /// The building.
    snapshot: Snapshot,
    /// The route profile.
    profile: RouteProfile,
    /// The start nodes.
    starts: Vec<Key<Node>>,
    /// The goal nodes.
    goals: Vec<Key<Node>>,
    /// Index of each start node in `snapshot.nodes`.
    start_indices: Vec<usize>,
    /// Index of each goal node in `snapshot.nodes`.
    goal_indices: Vec<usize>,
    /// For each node, the nodes it leads to and the cost in seconds.
    arcs: Vec<Vec<(usize, f64)>>,
}

prop_compose! {
    /// Generates an edge that is not stairs or an elevator.
    fn walk_edge_spec()(
        from in any::<Index>(),
        to in any::<Index>(),
        kind in prop_oneof![
            Just(WalkKind::Corridor),
            Just(WalkKind::OpenDoor),
            Just(WalkKind::AutomaticDoor),
            Just(WalkKind::ManualDoor),
            Just(WalkKind::Step),
            Just(WalkKind::Ramp),
        ],
        cost_factor in 1.0..3.0_f64,
        one_way in prop::bool::weighted(0.2),
        closed in prop::bool::weighted(0.1),
    ) -> WalkEdgeSpec {
        WalkEdgeSpec { from, to, kind, cost_factor, one_way, closed }
    }
}

prop_compose! {
    /// Generates a stairwell.
    fn stairs_spec()(
        time_per_m_s in 0.5..6.0_f64,
        positions in prop::collection::vec((0.0..40.0_f64, 0.0..40.0_f64), MAX_LEVELS),
        closed in prop::collection::vec(prop::bool::weighted(0.1), MAX_LEVELS),
    ) -> StairsSpec {
        StairsSpec { time_per_m_s, positions, closed }
    }
}

prop_compose! {
    /// Generates an elevator.
    fn elevator_spec()(
        time_per_m_s in 0.5..4.0_f64,
        wait_time_s in 0.0..40.0_f64,
        stops_at in prop::collection::vec(prop::bool::weighted(0.8), MAX_LEVELS),
        positions in prop::collection::vec((0.0..40.0_f64, 0.0..40.0_f64), MAX_LEVELS),
        closed in prop::collection::vec(prop::bool::weighted(0.1), MAX_LEVELS),
    ) -> ElevatorSpec {
        ElevatorSpec { time_per_m_s, wait_time_s, stops_at, positions, closed }
    }
}

prop_compose! {
    /// Generates a profile that excludes nothing, with any speed and penalties.
    fn profile_spec()(
        walking_speed_m_s in 0.5..2.0_f64,
        elevator_penalty_s in 0.0..60.0_f64,
        door_penalty_s in 0.0..10.0_f64,
        manual_door_penalty_s in 0.0..20.0_f64,
    ) -> RouteProfile {
        RouteProfile {
            walking_speed_m_s,
            elevator_penalty_s,
            door_penalty_s,
            manual_door_penalty_s,
            ..open_profile()
        }
    }
}

prop_compose! {
    /// Generates one case.
    fn case_spec()(
        level_heights_m in prop::collection::vec(0.5..5.0_f64, 1..=MAX_LEVELS),
        junctions in prop::collection::vec((any::<Index>(), 0.0..40.0_f64, 0.0..40.0_f64), 2..=10),
        stairs in prop::option::of(stairs_spec()),
        elevator in prop::option::of(elevator_spec()),
        edges in prop::collection::vec(walk_edge_spec(), 0..=24),
        profile in profile_spec(),
        starts in prop::collection::vec(any::<Index>(), 1..=2),
        goals in prop::collection::vec(any::<Index>(), 1..=3),
    ) -> CaseSpec {
        CaseSpec { level_heights_m, junctions, stairs, elevator, edges, profile, starts, goals }
    }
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
fn build_case(spec: &CaseSpec) -> Case {
    let profile = spec.profile.clone();
    let speed = profile.walking_speed_m_s;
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

    // Node i is `nodes[i]` on level `node_levels[i]`.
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
    let mut connectors = Vec::new();
    let mut edges = Vec::new();
    // Arcs of the reference search, as (from, to, cost in seconds).
    let mut arcs_list: Vec<(usize, usize, f64)> = Vec::new();

    if let Some(stairs) = spec.stairs.as_ref().filter(|_| level_count >= 2) {
        connectors.push(stairwell("stairs", stairs.time_per_m_s));
        let first = nodes.len();
        for (level_index, &(x, y)) in stairs.positions.iter().take(level_count).enumerate() {
            nodes.push(stop(
                &format!("stairs-{level_index}"),
                &format!("level-{level_index}"),
                x,
                y,
                "stairs",
            ));
            node_levels.push(level_index);
        }
        for level_index in 0..level_count - 1 {
            let (down, up) = (first + level_index, first + level_index + 1);
            let closed = stairs.closed[level_index];
            edges.push(Edge {
                status: if closed {
                    EdgeStatus::Closed
                } else {
                    EdgeStatus::Open
                },
                ..common::edge(
                    &format!("flight-{level_index}"),
                    EdgeKind::Stairs,
                    nodes[down].key.as_str(),
                    nodes[up].key.as_str(),
                )
            });
            if !closed {
                let height_m = (elevations_m[level_index + 1] - elevations_m[level_index]).abs();
                let cost_s = (stairs.time_per_m_s * height_m)
                    .max(planar_m(&nodes[down], &nodes[up]) / speed);
                arcs_list.push((down, up, cost_s));
                arcs_list.push((up, down, cost_s));
            }
        }
    }

    if let Some(lift) = &spec.elevator {
        let stop_levels: Vec<usize> = (0..level_count).filter(|&i| lift.stops_at[i]).collect();
        if stop_levels.len() >= 2 {
            connectors.push(elevator("lift", lift.time_per_m_s, lift.wait_time_s));
            let first = nodes.len();
            for &level_index in &stop_levels {
                let (x, y) = lift.positions[level_index];
                nodes.push(stop(
                    &format!("lift-{level_index}"),
                    &format!("level-{level_index}"),
                    x,
                    y,
                    "lift",
                ));
                node_levels.push(level_index);
            }
            // Elevator edge j joins stop j and stop j + 1.
            for j in 0..stop_levels.len() - 1 {
                edges.push(Edge {
                    status: if lift.closed[j] {
                        EdgeStatus::Closed
                    } else {
                        EdgeStatus::Open
                    },
                    ..common::edge(
                        &format!("lift-edge-{j}"),
                        EdgeKind::Elevator,
                        nodes[first + j].key.as_str(),
                        nodes[first + j + 1].key.as_str(),
                    )
                });
            }
            // One ride per pair of stops, usable when no edge it passes is closed.
            for p in 0..stop_levels.len() {
                for q in p + 1..stop_levels.len() {
                    if (p..q).any(|j| lift.closed[j]) {
                        continue;
                    }
                    let walking_m: f64 = (p..q)
                        .map(|j| planar_m(&nodes[first + j], &nodes[first + j + 1]))
                        .sum();
                    let height_m =
                        (elevations_m[stop_levels[q]] - elevations_m[stop_levels[p]]).abs();
                    let ride_s = lift.wait_time_s
                        + lift.time_per_m_s * height_m
                        + profile.elevator_penalty_s;
                    let cost_s = ride_s.max(walking_m / speed);
                    arcs_list.push((first + p, first + q, cost_s));
                    arcs_list.push((first + q, first + p, cost_s));
                }
            }
        }
    }

    for (index, walk) in spec.edges.iter().enumerate() {
        let from = walk.from.index(nodes.len());
        let to = walk.to.index(nodes.len());
        if from == to {
            continue;
        }
        // Only a ramp may join two levels.
        let kind = if node_levels[from] == node_levels[to] {
            walk.kind
        } else {
            WalkKind::Ramp
        };
        let (edge_kind, door_type, penalty_s) = match kind {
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
        };
        edges.push(Edge {
            door_type,
            slope_pct: if edge_kind == EdgeKind::Ramp {
                6.0
            } else {
                0.0
            },
            one_way: walk.one_way,
            cost_factor: walk.cost_factor,
            status: if walk.closed {
                EdgeStatus::Closed
            } else {
                EdgeStatus::Open
            },
            ..common::edge(
                &format!("walk-{index}"),
                edge_kind,
                nodes[from].key.as_str(),
                nodes[to].key.as_str(),
            )
        });
        if !walk.closed {
            let cost_s = planar_m(&nodes[from], &nodes[to]) / speed * walk.cost_factor + penalty_s;
            arcs_list.push((from, to, cost_s));
            if !walk.one_way {
                arcs_list.push((to, from, cost_s));
            }
        }
    }

    let mut arcs = vec![Vec::new(); nodes.len()];
    for (from, to, cost_s) in arcs_list {
        arcs[from].push((to, cost_s));
    }
    let start_indices: Vec<usize> = spec.starts.iter().map(|i| i.index(nodes.len())).collect();
    let goal_indices: Vec<usize> = spec.goals.iter().map(|i| i.index(nodes.len())).collect();
    let starts = start_indices
        .iter()
        .map(|&i| nodes[i].key.clone())
        .collect();
    let goals = goal_indices.iter().map(|&i| nodes[i].key.clone()).collect();
    Case {
        snapshot: snapshot(levels, connectors, nodes, edges),
        profile,
        starts,
        goals,
        start_indices,
        goal_indices,
        arcs,
    }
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
fn dijkstra_cost_s(arcs: &[Vec<(usize, f64)>], starts: &[usize], goals: &[usize]) -> Option<f64> {
    let mut costs_s = vec![f64::INFINITY; arcs.len()];
    let mut is_done = vec![false; arcs.len()];
    for &start in starts {
        costs_s[start] = 0.0;
    }
    loop {
        let next = (0..arcs.len())
            .filter(|&node| !is_done[node] && costs_s[node].is_finite())
            .min_by(|&a, &b| costs_s[a].total_cmp(&costs_s[b]));
        let Some(node) = next else {
            break;
        };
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

/// Runs the router on a case.
///
/// # Arguments
///
/// * `case` - The generated building, starts, goals and profile.
///
/// # Returns
///
/// The result of `find_route`.
///
/// # Panics
///
/// Panics if the graph cannot be built from the snapshot.
fn route_case(case: &Case) -> RouteResult {
    let graph = Graph::from_snapshot(&case.snapshot).unwrap();
    let request = RouteRequest {
        starts: &case.starts,
        goals: &case.goals,
        profile: &case.profile,
        closures: &[],
        at: at(),
    };
    find_route(&graph, &request)
}

proptest! {
    /// Checks that the A* cost equals the Dijkstra cost, and that A* finds a
    /// route exactly when Dijkstra does.
    #[test]
    fn find_route_cost_equals_dijkstra_cost(spec in case_spec()) {
        let case = build_case(&spec);
        let expected_s = dijkstra_cost_s(&case.arcs, &case.start_indices, &case.goal_indices);

        let result = route_case(&case);

        match (&result, expected_s) {
            (RouteResult::Found(route), Some(expected_s)) => prop_assert!(
                (route.cost_s - expected_s).abs() <= RELATIVE_TOLERANCE * expected_s.max(1.0),
                "A* cost {} s, Dijkstra cost {} s",
                route.cost_s,
                expected_s
            ),
            (RouteResult::Unreachable, None) => {}
            _ => prop_assert!(false, "got {result:?}, Dijkstra cost {expected_s:?}"),
        }
    }

    /// Checks that a found route starts at a start, ends at a goal and has one
    /// edge fewer than it has nodes.
    #[test]
    fn find_route_returns_route_from_start_to_goal(spec in case_spec()) {
        let case = build_case(&spec);

        let result = route_case(&case);

        if let RouteResult::Found(route) = result {
            prop_assert!(case.starts.contains(route.nodes.first().unwrap()));
            prop_assert!(case.goals.contains(route.nodes.last().unwrap()));
            prop_assert_eq!(route.edges.len() + 1, route.nodes.len());
        }
    }
}
