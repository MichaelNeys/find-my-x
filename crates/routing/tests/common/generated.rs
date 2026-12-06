//! Generates buildings for the A* optimality check in `heuristic.rs`.
//!
//! The generated buildings have up to three levels, corridors, doors of every
//! type, steps, ramps within and between levels (the case that ruled out a
//! height term), a stairwell and an elevator with rides that pass stops,
//! one-way and closed edges, and several starts and goals. The profile
//! excludes nothing, so the result is either `Found` or `Unreachable`.
//!
//! Next to the snapshot, each case holds the arcs of the reference search: the
//! cost of every edge and ride, computed by the rules of `docs/routing.md`
//! without the router.

mod build;

use core_types::{Key, Node, RouteProfile, Snapshot};
use proptest::prelude::*;
use proptest::sample::Index;

use super::open_profile;

// Only `heuristic.rs` uses the generator; the other test files include it too.
#[allow(unused_imports)]
pub use build::build_case;

/// The most levels a generated building has.
pub const MAX_LEVELS: usize = 3;

/// The kind of a generated edge that is not stairs or an elevator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WalkKind {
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
pub struct WalkEdgeSpec {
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
pub struct StairsSpec {
    /// Seconds per metre of height difference.
    time_per_m_s: f64,
    /// The (x, y) of the stop on each level, in metres; [`MAX_LEVELS`] long.
    positions: Vec<(f64, f64)>,
    /// Whether the flight above each level is closed; [`MAX_LEVELS`] long.
    closed: Vec<bool>,
}

/// A generated elevator with stops on some of the levels.
#[derive(Debug, Clone)]
pub struct ElevatorSpec {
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
pub struct CaseSpec {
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
pub struct Case {
    /// The building.
    pub snapshot: Snapshot,
    /// The route profile.
    pub profile: RouteProfile,
    /// The start nodes.
    pub starts: Vec<Key<Node>>,
    /// The goal nodes.
    pub goals: Vec<Key<Node>>,
    /// Index of each start node in `snapshot.nodes`.
    pub start_indices: Vec<usize>,
    /// Index of each goal node in `snapshot.nodes`.
    pub goal_indices: Vec<usize>,
    /// For each node, the nodes it leads to and the cost in seconds.
    pub arcs: Vec<Vec<(usize, f64)>>,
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
    pub fn case_spec()(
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
