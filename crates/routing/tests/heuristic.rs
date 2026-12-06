//! Checks that A* stays optimal: on generated buildings its cost equals the
//! cost of a plain Dijkstra search, so the heuristic never overestimates.
//!
//! See `docs/routing.md` ("Heuristic across floors", "Cost function",
//! "Testing") and ADR 0008. The buildings come from `common/generated.rs`.
//!
//! The reference below searches the arcs of a generated case, whose costs
//! follow the rules of `docs/routing.md` on their own, with Dijkstra (no
//! heuristic).

#![allow(clippy::unwrap_used)]

mod common;

use common::at;
use common::generated::{Case, build_case, case_spec};
use common::reference::dijkstra_cost_s;
use proptest::prelude::*;
use routing::{Graph, RouteRequest, RouteResult, find_route};

/// Relative tolerance between the A* and the Dijkstra cost.
const RELATIVE_TOLERANCE: f64 = 1e-9;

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
