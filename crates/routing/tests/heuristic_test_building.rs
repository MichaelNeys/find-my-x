//! Checks that A* stays optimal on the test building: for any start and goal
//! nodes and every route profile of the fixture, its cost equals the cost of
//! a plain Dijkstra search, and it gives `Found`, `Blocked` or `Unreachable`
//! exactly when that search says so.
//!
//! See `docs/routing.md` ("Heuristic across floors", "Cost function", "Route
//! profiles", "When no accessible route exists", "Testing"), ADR 0008 and
//! issue #14. The test building is read from `fixtures/test-building.json`;
//! the reference arcs come from `common/reference.rs`. The requests carry no
//! closures, so `Closed` never applies.

#![allow(clippy::unwrap_used)]

mod common;

use common::reference::{arcs, dijkstra_cost_s};
use common::{route_in, test_building};
use proptest::prelude::*;
use proptest::sample::Index;
use routing::RouteResult;

/// Relative tolerance between the A* and the Dijkstra cost.
const RELATIVE_TOLERANCE: f64 = 1e-9;

/// Returns whether a router cost equals a reference cost.
///
/// # Arguments
///
/// * `cost_s` - The cost the router returned, in seconds.
/// * `expected_s` - The reference cost, in seconds.
///
/// # Returns
///
/// `true` if they differ by at most [`RELATIVE_TOLERANCE`] of the larger of
/// `expected_s` and 1 s.
fn same_cost(cost_s: f64, expected_s: f64) -> bool {
    (cost_s - expected_s).abs() <= RELATIVE_TOLERANCE * expected_s.max(1.0)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// Checks that on the test building, for every route profile of the
    /// fixture, the router's result and cost match Dijkstra with the
    /// profile's exclusions (`Found`) or, when that finds nothing, Dijkstra
    /// without them (`Blocked`, the fallback's cost).
    #[test]
    fn find_route_cost_equals_dijkstra_cost_in_test_building(
        starts in prop::collection::vec(any::<Index>(), 1..=2),
        goals in prop::collection::vec(any::<Index>(), 1..=3),
    ) {
        let snapshot = test_building();
        let node_count = snapshot.nodes.len();
        let starts: Vec<usize> = starts.iter().map(|i| i.index(node_count)).collect();
        let goals: Vec<usize> = goals.iter().map(|i| i.index(node_count)).collect();
        let key = |&i: &usize| snapshot.nodes[i].key.as_str();
        let start_keys: Vec<&str> = starts.iter().map(key).collect();
        let goal_keys: Vec<&str> = goals.iter().map(key).collect();

        for profile in &snapshot.route_profiles {
            let normal_s = dijkstra_cost_s(&arcs(&snapshot, profile, true), &starts, &goals);
            let fallback_s = dijkstra_cost_s(&arcs(&snapshot, profile, false), &starts, &goals);

            let result = route_in(&snapshot, &start_keys, &goal_keys, profile);

            let agrees = match (&result, normal_s, fallback_s) {
                (RouteResult::Found(route), Some(expected_s), _) => {
                    same_cost(route.cost_s, expected_s)
                }
                (RouteResult::Blocked { fallback, .. }, None, Some(expected_s)) => {
                    same_cost(fallback.cost_s, expected_s)
                }
                (RouteResult::Unreachable, None, None) => true,
                _ => false,
            };
            prop_assert!(
                agrees,
                "{} got {result:?}, Dijkstra {normal_s:?} s, fallback {fallback_s:?} s",
                profile.name
            );
        }
    }
}
