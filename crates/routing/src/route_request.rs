//! What a caller asks the router for.

use core_types::{Closure, Key, Node, RouteProfile, Timestamp};

/// The question for one route search: from where, to where, for whom, when.
#[derive(Debug, Clone, Copy)]
pub struct RouteRequest<'a> {
    /// The start nodes; usually one, several for a table with several access
    /// points. Each starts at cost 0.
    pub starts: &'a [Key<Node>],
    /// The goal nodes: the access points of every rack that holds the item.
    pub goals: &'a [Key<Node>],
    /// The route profile that excludes and weights edges.
    pub profile: &'a RouteProfile,
    /// The closures of the building; the router uses the ones active at `at`
    /// and skips every edge they list. Closures change without a publish, so
    /// they come with each request and are not part of the `Graph`.
    pub closures: &'a [Closure],
    /// The moment the route is walked, in UTC.
    pub at: Timestamp,
}
