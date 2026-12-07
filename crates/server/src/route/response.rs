//! A route result as JSON, as the route endpoint answers it.
//!
//! See `docs/architecture.md` ("Requesting a route").

use serde::Serialize;

use core_types::{Closure, DirectionStep, Edge, Key, Node};
use routing::Route;

/// A route as JSON: the nodes and edges to walk, and its cost.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RouteJson {
    /// The nodes in walking order, from the start to the goal.
    pub nodes: Vec<Key<Node>>,
    /// The edges in walking order.
    pub edges: Vec<Key<Edge>>,
    /// Total cost of the route, in seconds.
    pub cost_s: f64,
}

/// The outcome of a route search as JSON, tagged by `kind`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RouteResponse {
    /// The cheapest route the profile allows, with its directions.
    Found {
        /// The route.
        route: RouteJson,
        /// The steps along the route.
        directions: Vec<DirectionStep>,
    },
    /// Only a route that the profile excludes exists.
    Blocked {
        /// That route, costed with the profile.
        fallback: RouteJson,
        /// The edges of it that the profile excludes, in walking order.
        blocking: Vec<Key<Edge>>,
    },
    /// Only a route through an active closure exists.
    Closed {
        /// The active closures on that route, in walking order.
        closures: Vec<Key<Closure>>,
    },
    /// No goal can be reached at all.
    Unreachable,
}

impl From<Route> for RouteJson {
    /// Keeps the nodes, edges and cost of a route.
    fn from(route: Route) -> Self {
        Self {
            nodes: route.nodes,
            edges: route.edges,
            cost_s: route.cost_s,
        }
    }
}
