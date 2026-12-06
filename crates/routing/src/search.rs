//! A* search over the walking graph.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use core_types::{Point, RouteProfile};

use crate::closures::ActiveClosures;
use crate::cost::{edge_cost_s, ride_cost_s, walking_time_s};
use crate::filter::{EdgeRules, Exclusions, blocking_edges};
use crate::graph::{Graph, Hop, Via};
use crate::route::Route;
use crate::route_request::RouteRequest;
use crate::route_result::RouteResult;

/// A route found by the search, with the numbers of its edges.
#[derive(Debug, Clone)]
struct FoundRoute {
    /// The route.
    route: Route,
    /// The numbers of the edges of `route`, in walking order.
    edge_numbers: Vec<usize>,
}

/// A node waiting on the open list of the search.
#[derive(Debug, Clone, Copy)]
struct OpenNode {
    /// The cost from the cheapest start plus the heuristic, in seconds.
    estimate_s: f64,
    /// The cost from the cheapest start, in seconds.
    cost_s: f64,
    /// The number of the node.
    node: usize,
}

impl PartialEq for OpenNode {
    /// Returns whether both have the same estimate.
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for OpenNode {}

impl PartialOrd for OpenNode {
    /// Orders by [`Ord`].
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OpenNode {
    /// Orders by estimate, the lowest first, so the max-heap
    /// [`BinaryHeap`] pops the most promising node.
    fn cmp(&self, other: &Self) -> Ordering {
        other.estimate_s.total_cmp(&self.estimate_s)
    }
}

/// The progress of one A* search.
#[derive(Debug, Clone)]
struct Search {
    /// For each node, the lowest cost from a start found so far, in seconds;
    /// infinite for a node not reached yet.
    costs_s: Vec<f64>,
    /// For each node reached, the node and the hop's [`Via`] it was reached
    /// from; `None` for a start and for a node not reached yet.
    came_from: Vec<Option<(usize, Via)>>,
    /// The nodes waiting to be expanded.
    open: BinaryHeap<OpenNode>,
}

impl Search {
    /// Starts a search with every start at cost 0.
    ///
    /// # Arguments
    ///
    /// * `node_count` - The number of nodes of the graph.
    /// * `starts` - The numbers of the start nodes.
    /// * `heuristic_s` - The estimate of the cost from a node to the nearest
    ///   goal, in seconds.
    ///
    /// # Returns
    ///
    /// The search, with every start on the open list.
    ///
    /// # Panics
    ///
    /// Panics if a number in `starts` is not below `node_count`.
    fn new(node_count: usize, starts: &[usize], heuristic_s: impl Fn(usize) -> f64) -> Self {
        let mut search = Self {
            costs_s: vec![f64::INFINITY; node_count],
            came_from: vec![None; node_count],
            open: BinaryHeap::new(),
        };
        for &start in starts {
            search.reach(start, 0.0, None, &heuristic_s);
        }
        search
    }

    /// Records a way to a node, if it is cheaper than the best one known.
    ///
    /// # Arguments
    ///
    /// * `node` - The number of the node reached.
    /// * `cost_s` - The cost of the way from a start, in seconds.
    /// * `came_from` - The node and the hop's [`Via`] it is reached from;
    ///   `None` for a start.
    /// * `heuristic_s` - The estimate of the cost from a node to the nearest
    ///   goal, in seconds.
    ///
    /// # Postconditions
    ///
    /// * When `cost_s` is below the best known cost of `node`, it becomes that
    ///   cost, `came_from` is kept for `node` and `node` is pushed on the open
    ///   list; otherwise nothing changes.
    ///
    /// # Panics
    ///
    /// Panics if `node` is not below the node count of the search.
    fn reach(
        &mut self,
        node: usize,
        cost_s: f64,
        came_from: Option<(usize, Via)>,
        heuristic_s: impl Fn(usize) -> f64,
    ) {
        if cost_s < self.costs_s[node] {
            self.costs_s[node] = cost_s;
            self.came_from[node] = came_from;
            self.open.push(OpenNode {
                estimate_s: cost_s + heuristic_s(node),
                cost_s,
                node,
            });
        }
    }
}

/// Finds the cheapest route from the start nodes to any of the goal nodes.
///
/// Costs are in seconds, per `docs/routing.md` ("Cost function"), with the
/// walking speed and penalties of `request.profile` and the connector times
/// of the snapshot. Every start begins at cost 0 (multi-source); the search
/// ends at the goal with the lowest total cost. A `one_way` edge is only
/// followed from `from_node` to `to_node`. Edges with `status = closed` are
/// never used. Edges listed by a closure of `request.closures` that is
/// active at `request.at` (`valid_from <= at < valid_to`) are skipped; a
/// closure's polygon and level play no part, and an edge it lists that is
/// not in `graph` is ignored while its other edges still apply. The profile
/// excludes `step` edges unless `allow_steps`, `stairs` edges unless
/// `allow_stairs`, edges of any kind whose `slope_pct` is above
/// `max_slope_pct` and edges whose `width_m` is below `min_width_m`; a slope
/// or width exactly at the threshold is allowed. An elevator ride is
/// excluded when one of the elevator edges it passes is closed, under an
/// active closure or excluded.
///
/// A start or goal key that is not a node of `graph` is skipped; the other
/// starts and goals are searched as usual.
///
/// # Arguments
///
/// * `graph` - The walking graph of the building.
/// * `request` - The start and goal nodes, the route profile, the closures
///   and the moment the route is walked.
///
/// # Returns
///
/// * [`RouteResult::Found`] with the cheapest route the profile allows,
///   avoiding active closures.
/// * [`RouteResult::Blocked`] when only a route that the profile excludes
///   exists: the cheapest such route, costed with the walking speed and
///   penalties of `request.profile` and its exclusions ignored (closed edges
///   and active closures still apply), and the edges of it that the profile
///   excludes, in walking order and each once.
/// * [`RouteResult::Closed`] when only a route through an active closure
///   exists: the active closures whose edges the cheapest route that ignores
///   both the profile's exclusions and the active closures passes, in
///   walking order and each once; closures that first appear on the same
///   edge keep their order in `request.closures`.
/// * [`RouteResult::Unreachable`] when no known goal can be reached from a
///   known start, even with the exclusions and the active closures ignored,
///   and when none of the starts or none of the goals is a node of `graph`.
///
/// # Panics
///
/// Never panics; unknown nodes give [`RouteResult::Unreachable`].
///
/// # Preconditions
///
/// * `request.profile` follows the rules of `Snapshot::validate`: a walking
///   speed above 0 m/s and penalties of at least 0 s.
///
/// # Postconditions
///
/// * `graph` is not changed.
/// * A returned route starts at one of `request.starts` and ends at one of
///   `request.goals`, both nodes of `graph`.
pub fn find_route(graph: &Graph, request: &RouteRequest) -> RouteResult {
    let starts: Vec<usize> = request
        .starts
        .iter()
        .filter_map(|key| graph.node_number(key))
        .collect();
    let goals: Vec<usize> = request
        .goals
        .iter()
        .filter_map(|key| graph.node_number(key))
        .collect();
    let active = ActiveClosures::new(graph, request.closures, request.at);
    let mut rules = EdgeRules {
        profile: request.profile,
        exclusions: Exclusions::Apply,
        closures: Some(&active),
    };
    if let Some(found) = cheapest_route(graph, &starts, &goals, &rules) {
        return RouteResult::Found(found.route);
    }
    rules.exclusions = Exclusions::Ignore;
    if let Some(fallback) = cheapest_route(graph, &starts, &goals, &rules) {
        return RouteResult::Blocked {
            blocking: blocking_edges(graph, request.profile, &fallback.edge_numbers),
            fallback: fallback.route,
        };
    }
    // Without an active closure, the closure fallback would be the profile
    // fallback again, which found nothing.
    if active.is_empty() {
        return RouteResult::Unreachable;
    }
    rules.closures = None;
    match cheapest_route(graph, &starts, &goals, &rules) {
        Some(through) => RouteResult::Closed {
            closures: active.on_route(graph, &through.edge_numbers),
        },
        None => RouteResult::Unreachable,
    }
}

/// Finds the cheapest route, with A*.
///
/// Every start begins at cost 0. The heuristic is the planar distance to the
/// nearest goal divided by the walking speed (`docs/routing.md`, "Heuristic
/// across floors"); every hop costs at least its walking time, so it never
/// overestimates.
///
/// # Arguments
///
/// * `graph` - The walking graph.
/// * `starts` - The numbers of the start nodes.
/// * `goals` - The numbers of the goal nodes.
/// * `rules` - The route profile that weights edges, and which edges the
///   search may use.
///
/// # Returns
///
/// The cheapest route from a start to a goal that only uses edges `rules`
/// allows; `None` when there is none, also when `starts` or `goals` is
/// empty.
///
/// # Panics
///
/// Panics if a number in `starts` or `goals` is not a node of `graph`.
fn cheapest_route(
    graph: &Graph,
    starts: &[usize],
    goals: &[usize],
    rules: &EdgeRules,
) -> Option<FoundRoute> {
    let profile = rules.profile;
    let goal_positions: Vec<Point> = goals
        .iter()
        .map(|&goal| graph.node(goal).position)
        .collect();
    let heuristic_s =
        |node: usize| nearest_goal_time_s(graph.node(node).position, &goal_positions, profile);
    let mut is_goal = vec![false; graph.node_count()];
    for &goal in goals {
        is_goal[goal] = true;
    }
    let mut search = Search::new(graph.node_count(), starts, heuristic_s);
    while let Some(OpenNode { cost_s, node, .. }) = search.open.pop() {
        // A node is pushed again when a cheaper way to it is found; the
        // older, dearer entry is skipped.
        if cost_s > search.costs_s[node] {
            continue;
        }
        if is_goal[node] {
            return Some(build_route(graph, &search.came_from, node, cost_s));
        }
        for hop in graph.hops_from(node) {
            let Some(hop_cost_s) = hop_cost_s(graph, hop, rules) else {
                continue;
            };
            search.reach(
                hop.to,
                cost_s + hop_cost_s,
                Some((node, hop.via)),
                heuristic_s,
            );
        }
    }
    None
}

/// Returns the heuristic of the search: the walking time to the nearest goal.
///
/// The time covers the planar distance only (`docs/routing.md`, "Heuristic
/// across floors"), so it never overestimates the cost of a route.
///
/// # Arguments
///
/// * `position` - The position of the node to estimate from.
/// * `goal_positions` - The positions of the goal nodes.
/// * `profile` - The route profile, for its walking speed.
///
/// # Returns
///
/// The walking time in seconds; infinite when `goal_positions` is empty.
fn nearest_goal_time_s(position: Point, goal_positions: &[Point], profile: &RouteProfile) -> f64 {
    let nearest_m = goal_positions
        .iter()
        .map(|goal| position.distance_m(goal))
        .fold(f64::INFINITY, f64::min);
    walking_time_s(nearest_m, profile)
}

/// Returns the cost of a hop, if the search may take it.
///
/// An edge may be taken when `rules` allow it; an elevator ride when they
/// allow every edge it passes.
///
/// # Arguments
///
/// * `graph` - The walking graph that holds the hop.
/// * `hop` - The hop.
/// * `rules` - The route profile, for the cost, and which edges are allowed.
///
/// # Returns
///
/// The cost in seconds, or `None` when the hop may not be taken.
///
/// # Panics
///
/// Panics if `hop` is not a hop of `graph`.
fn hop_cost_s(graph: &Graph, hop: &Hop, rules: &EdgeRules) -> Option<f64> {
    let profile = rules.profile;
    let is_usable = |edge: usize| rules.allows(graph, edge);
    match hop.via {
        Via::Edge(edge) => is_usable(edge).then(|| edge_cost_s(graph, graph.edge(edge), profile)),
        Via::Ride { ride, .. } => {
            let ride = graph.ride(ride);
            ride.edges
                .iter()
                .all(|&edge| is_usable(edge))
                .then(|| ride_cost_s(graph, ride, profile))
        }
    }
}

/// Builds the route that the search found to a goal.
///
/// An elevator ride is listed as the elevator edges it passes, with every
/// stop in between.
///
/// # Arguments
///
/// * `graph` - The walking graph.
/// * `came_from` - For each node reached, the node and the hop's [`Via`] it
///   was reached from; `None` for a start.
/// * `goal` - The number of the goal reached.
/// * `cost_s` - The cost of the route, in seconds.
///
/// # Returns
///
/// The route from the start the search left to `goal`, with its edge
/// numbers.
///
/// # Panics
///
/// Panics if `came_from` holds a number that is not part of `graph`.
fn build_route(
    graph: &Graph,
    came_from: &[Option<(usize, Via)>],
    goal: usize,
    cost_s: f64,
) -> FoundRoute {
    let (start, steps) = trace_back(came_from, goal);
    let mut node = start;
    let mut nodes = vec![graph.node(node).key.clone()];
    let mut edges = Vec::new();
    let mut edge_numbers = Vec::new();
    for via in steps {
        for (edge, to) in passed_by(graph, via, node) {
            edges.push(graph.edge(edge).edge.key.clone());
            edge_numbers.push(edge);
            nodes.push(graph.node(to).key.clone());
            node = to;
        }
    }
    FoundRoute {
        route: Route {
            nodes,
            edges,
            cost_s,
        },
        edge_numbers,
    }
}

/// Follows the search back from a goal to the start it left.
///
/// # Arguments
///
/// * `came_from` - For each node reached, the node and the hop's [`Via`] it
///   was reached from; `None` for a start.
/// * `goal` - The number of the goal reached.
///
/// # Returns
///
/// The number of the start, and the [`Via`] of each hop from it to `goal`,
/// in walking order.
///
/// # Panics
///
/// Panics if `goal`, or a node `came_from` leads back to, is not an index of
/// `came_from`.
fn trace_back(came_from: &[Option<(usize, Via)>], goal: usize) -> (usize, Vec<Via>) {
    let mut steps = Vec::new();
    let mut node = goal;
    while let Some((previous, via)) = came_from[node] {
        steps.push(via);
        node = previous;
    }
    steps.reverse();
    (node, steps)
}

/// Returns the edges one hop passes, and the node each of them leads to.
///
/// An elevator ride passes every elevator edge between its two stops.
///
/// # Arguments
///
/// * `graph` - The walking graph that holds the hop.
/// * `via` - What the hop walks.
/// * `node` - The number of the node the hop leaves.
///
/// # Returns
///
/// The edge numbers in walking order, each with the number of the node it
/// leads to; the last of these is the node the hop reaches.
///
/// # Panics
///
/// Panics if `via` holds a number that is not part of `graph`.
fn passed_by(graph: &Graph, via: Via, node: usize) -> Vec<(usize, usize)> {
    match via {
        Via::Edge(edge) => {
            let graph_edge = graph.edge(edge);
            let to = if graph_edge.from == node {
                graph_edge.to
            } else {
                graph_edge.from
            };
            vec![(edge, to)]
        }
        Via::Ride { ride, is_reversed } => {
            let ride = graph.ride(ride);
            // Edge i joins stop i and stop i + 1: forwards it leads to
            // stop i + 1, backwards to stop i.
            let stops_reached = ride.stops.iter().copied().skip(usize::from(!is_reversed));
            let passed = ride.edges.iter().copied().zip(stops_reached);
            if is_reversed {
                passed.rev().collect()
            } else {
                passed.collect()
            }
        }
    }
}
