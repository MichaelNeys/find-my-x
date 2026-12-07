# Routing

A\* works for this, across multiple floors too, as long as the heuristic never overestimates the true cost. With a few thousand nodes even Dijkstra finishes in under a millisecond; A\* is mostly a matter of tidiness, not necessity.

The router lives in the `routing` crate and runs both on the server and in the browser (WebAssembly). It takes a graph, a profile, the closures and the moment `at` the route is walked, and returns a node sequence, which `directions` turns into [direction steps](#from-node-sequence-to-directions); temporary placements and racks decide the start and goal nodes. The [crate interface](#crate-interface) describes the API.

## Start and destination

- **Start** = one of:
  - the node behind the scanned QR code;
  - **manual entry**: the visitor picks the floor and types the code of the rack they are standing at (e.g. "Floor 2, K01"), useful when the camera does not work or a QR code is missing or damaged. The start is then that rack's access node (`starts_for_rack`): racks always stand back to back (or against a wall), so an ordinary rack has exactly one access point, in the aisle its code refers to. A code that matches no rack on that floor, or a temporary rack outside its [time window](#closures-and-temporary-obstacles), is an error (`StartError::UnknownRack`), never a panic, so the visitor can be asked to check the code. The router removes all whitespace from the typed code (around it and in between) and compares it case-insensitively (ASCII whitespace and ASCII case only, like SQLite `COLLATE NOCASE`, so the database and the router agree), so " k 01 " finds `K01`; the PWA may still tidy the input, but the router does not depend on it. This is unambiguous because a stored rack code never contains whitespace and is unique per level regardless of case ([data model](data-model.md#constraints-in-the-schema)). A rack without access nodes gives an empty start list (`Ok`, not an error), so `find_route` returns `Unreachable`; [publish validation](#validation-on-publish) is meant to catch such a rack.
- **Destination** = item → its active placements → racks (`racks_for_item`) → those racks' `rack_access` nodes (`goals_for_item`). `racks_for_item` holds the whole rule below, so the router and the server's item search share it:
  - A placement with a time window is temporary. While the item has an active temporary placement on an active rack, those temporary placements **replace** all its permanent placements. Otherwise (none active, or only on racks outside their window) the permanent placements apply.
  - A rack outside its own time window is never a goal, whatever its placements say.
  - If an item has copies in several racks, all their access points join one goal set.

A\* searches towards all those goal nodes at once; the nearest access point wins.

A start or goal node that is not in the graph is skipped. The result is `Unreachable` only when none of the start nodes or none of the goal nodes is known.

Only a table or display, with one access point per free side (2–4), gives more than one start node; those are then all pushed onto the open list with cost 0 (multi-source A\*). The heuristic is unaffected, because it only depends on the goals.

```mermaid
flowchart LR
    QR[QR code K-2] --> S((start nodes))
    M[manual entry<br/>Floor 2 + K01] --> S
    I[item] --> P{placement<br/>active now?}
    P -->|temporary| T[table T1]
    P -->|permanent| R[rack K01]
    T --> A1((access 1)) & A2((access 2))
    R --> A3((access))
    S -. "A* to {goals}" .-> A1 & A2 & A3
```

## Cost function

Cost in **seconds**, not metres, so walking, stairs and elevators are comparable. $v$ is the profile's `walking_speed_m_s`, $\Delta z$ the difference in `elevation_m` between the levels of the two nodes:

| Edge | Cost |
| --- | --- |
| corridor, step, ramp | `length_m` / $v$ × `cost_factor`; a cross-level ramp too, because walking up the slope is what it costs |
| door | `length_m` / $v$ × `cost_factor`, plus a penalty by `door_type`: nothing for `open`, the profile's `door_penalty_s` for `automatic`, its `manual_door_penalty_s` for `manual` |
| stairs | `time_per_m_s` × $\Delta z$ (set per connector) |
| elevator ride | `wait_time_s` + `time_per_m_s` × $\Delta z$ (set per connector) + the profile's `elevator_penalty_s` |

`length_m` is the planar length of every edge ([data model](data-model.md#design-rules)). The cost of a stairs edge or an elevator ride is never less than its walking time: the router takes the maximum of the cost above and `length_m` / $v$ (for a ride, the sum of the `length_m` of the edges it passes). This keeps the [heuristic](#heuristic-across-floors) admissible.

`length_override_m` plays no part in the cost, also not in that walking-time minimum. `cost_factor` applies to corridors, steps, ramps and doors only, not to stairs or elevator rides; a door penalty is added after the factor, so it is not multiplied.

**Elevator rides.** The wait and the profile's penalty are paid once per ride, not on every elevator edge between stops. The router's graph therefore has one ride between each pair of stops of the same elevator, with the height difference between those two stops; it replaces the separate elevator edges in the search. The router assumes one chain of elevator edges per pair of stops: the elevator edges of a connector form a simple chain between consecutive stops, and a ride follows that chain. A ride is unusable when one of the elevator edges it passes is closed, under an active closure, excluded by the profile or one-way in the wrong direction. A route still lists the underlying edges, so directions and the map show every stop passed.

## Heuristic across floors

Because all floors share the same (x, y) origin:

$$
h(n) = \min_{g \in G} \frac{d_{xy}(n, g)}{v_{max}}
$$

- $d_{xy}$: straight-line distance in the plane;
- $v_{max}$: the walking speed of the profile;
- $G$: the set of goal nodes.

This is always an underestimate (admissible), so A\* stays optimal: every edge costs at least `length_m` / $v_{max}$, because `cost_factor >= 1`, penalties are never negative and stairs and elevators are taken as at least their walking time ([cost function](#cost-function)), and `length_m` equals $d_{xy}$ between its two nodes. For the same reason $h$ is also consistent, so a node closed by A\* never needs to be reopened.

There is no height term. An earlier version added $|z_n - z_g| \cdot c_{z,min}$, with $c_{z,min}$ the cheapest vertical cost per metre. A ramp, however, gains height for its walking time alone, which the planar term already counts, so the height term could overestimate. In a building with a ramp the only safe $c_{z,min}$ is 0, so the term adds nothing.

## Route profiles

Profiles filter and weight edges at search time, without modifying the graph. Thresholds are stored in `route_profile` per tenant.

| Profile | Excludes | Weights more heavily |
| --- | --- | --- |
| Default | closed edges | elevator (small penalty, so people who can walk take the stairs) |
| Wheelchair | stairs, steps, edges steeper than the maximum slope, edges narrower than the minimum width | manual doors |
| Step-free (walker, pushchair) | stairs, steps, edges steeper than the maximum slope | manual doors |

The thresholds are inclusive. `max_slope_pct` excludes every edge whose `slope_pct` is above the maximum, whatever its kind, not only ramps; a slope exactly at the maximum is allowed. `min_width_m` excludes every edge whose `width_m` is below the minimum; exactly the minimum is allowed. A profile without a threshold excludes nothing on that property.

Door penalties in the demo profiles (`door_penalty_s` / `manual_door_penalty_s`): default 2 / 4 s, wheelchair 2 / 15 s, step-free 2 / 8 s.

### When no accessible route exists

The router tries up to three searches, in this order, all with the request's own walking speed and penalties. Edges with `status = closed` never count.

1. **Normal search:** the profile's exclusions and the active closures apply. A path gives `Found`.
2. **Profile fallback:** the profile's exclusions are ignored; active closures still apply. A path gives `Blocked`, with the edges on the fallback that the profile excludes, listed in walking order. Show them: *"No wheelchair-accessible route: stairs between floor 3 and 3.5"*. Highlight that spot on the map and offer a button to alert staff.
3. **Closure fallback:** both the profile's exclusions and the active closures are ignored. A path gives `Closed`, with the active closures whose edges that path passes, in walking order, each listed once; closures that first appear on the same edge follow the order of the request's `closures`. `Closed` gives the reason (*"Closed for works until 18:00"*), not a route through the closed area. Without active closures this search equals the profile fallback and is skipped.

When none of them finds a path, the result is `Unreachable`.

## Closures and temporary obstacles

**Time windows are half-open.** A closure, placement or rack is active at `at` when `valid_from <= at < valid_to`: from `valid_from` on, up to but not including `valid_to`. A placement or rack may have only one bound; the missing side is then open: only `valid_from` means active from then on, only `valid_to` means active until then. A placement or rack with at least one bound is temporary (and for a placement, the replace rule under [start and destination](#start-and-destination) applies); one with neither bound is permanent and always active. `at` is UTC and is passed by the caller; `routing` never reads the clock ([data model](data-model.md#time)).

**Closures come with the request.** An edge drops out if `status = closed` or if a closure that is active at `at` lists it. The caller passes the closures in `RouteRequest.closures`; the router keeps the ones active at `at`. Closures change without a publish ([changes](changes-and-scaling.md)), so they are not part of the `Graph`: nothing is redrawn or rebuilt. An edge in a closure that the graph does not know is skipped; the closure's other edges still apply. The closure's level plays no part in the router (publish checks that its edges are on that level).

**A closure with only a polygon blocks nothing yet.** The router only looks at a closure's edges, never at its polygon. The edges a closure polygon intersects are flagged as the closure's edges when the closure is saved (phase 7); closures are never published ([changes](changes-and-scaling.md)). Until then such a closure blocks no edge.

**A temporary table does not change edge widths in the router.** The router uses each edge's stored `width_m`. The width a table leaves free is the editor's concern: its validation layer (phase 6) warns before the table goes live when less than the minimum width remains ([data model](data-model.md#racks-head-racks-and-tables)). While it is active, a table is a start and a goal like any other rack.

## From node sequence to directions

`directions(snapshot, route, at)` turns a `Route` into a list of direction steps (`DirectionStep`): `Walk`, `Turn`, `ChangeLevel` and, always last, `Arrive`. The UI turns each step into a message (*"Turn left at QR point K-2"*); the steps hold data, not text.

**Turn angle.** Coordinates use mathematical axes ([data model](data-model.md#design-rules)). The turn angle at a node is the signed angle from the incoming heading to the outgoing heading, in degrees in (−180, 180]: positive (counter-clockwise) is left, negative is right. The three thresholds are named constants in `routing`:

| Absolute angle | Result |
| --- | --- |
| at most `STRAIGHT_MAX_DEG` (20) | straight on: no `Turn`, the walks on both sides merge into one `Walk` |
| above `STRAIGHT_MAX_DEG`, at most `SLIGHT_MAX_DEG` (45) | `SlightLeft` / `SlightRight` |
| above `SLIGHT_MAX_DEG`, below `SHARP_MIN_DEG` (135) | `Left` / `Right` |
| at least `SHARP_MIN_DEG` | `SharpLeft` / `SharpRight` |

`Turn.angle_deg` carries the signed angle, so the UI can draw it.

**Walk.** The distance of a `Walk` is the sum of the planar (x, y) distances between the consecutive nodes of the merged segment, like `length_m`; `length_override_m` plays no part, and the planar length of a level-changing edge goes into no `Walk`. A zero-length segment (two nodes at the same x, y on one level) has no heading: it adds 0 m, counts as straight on, and the heading before it carries over to the next segment. A `Walk` of 0 m is never given, wherever it falls: between level changes, at the start before a level change, or before `Arrive`; any landmarks it would pass (only possible with three or more coincident nodes) are dropped with it. A route on one level whose only walking is 0 m gives just `[Arrive]`.

**Level change.** Two consecutive route nodes on different levels are a level change, and the route edge between them a level-changing edge. A run of consecutive level changes (stairs passing a landing, an elevator passing stops) is one `ChangeLevel` step per edge kind: stairs directly followed by an elevator give two steps. Because a `Walk` of 0 m is never given, the level changes on both sides of one count as one run: stairs to a landing, a 0 m corridor to a coincident stop of another stairwell and stairs on give one *"Take the stairs to Floor 4"*; with different kinds they stay two `ChangeLevel` steps, now adjacent. A `Walk` longer than 0 m is always kept. Each goes to the level of the last node of its part, with that level's key, `ordinal` and `name` (*"Take the elevator to Floor 3"*). `connector` is the kind of the level-changing edge: `stairs`, `elevator` or `ramp`. Level-changing edges belong to the `ChangeLevel` step: no `Turn` is computed onto or off them, so headings do not carry across a level change and no `Turn` directly follows a `ChangeLevel`. A ramp within one level is just walking.

**Landmarks.** A node is a landmark when it has a `label` or at least one QR code that points to it and is not retired at `at` (`retired_at` empty or after `at`); its `qr_codes` are those codes, in snapshot order. Landmarks strictly inside a `Walk` go in its `passes`, in walking order (*"You pass QR point K-2"*); the node of a `Turn` is its `at`, or none when that node is no landmark. The start node, the goal node and the nodes of a `ChangeLevel` are never listed as landmarks.

**Arrive.** The last step lists every rack active at `at` (its [time window](#closures-and-temporary-obstacles), as in `starts_for_rack`) that has the goal node as an access point, with its code and the access point's `label` as `side`, in snapshot order; an empty list when there is none. A route of one node gives exactly `[Arrive]`.

A route node, level or edge that the snapshot does not know, or a level-changing edge that is not `stairs`, `elevator` or `ramp`, gives a `DirectionsError`, never a panic; the error reports the first failing route node in walking order.

**Recompute on every scan or manual entry.** The new start gives a new `find_route` call followed by `directions`; there is no separate API for it. It is cheap and catches wrong turns.

## Coarse navigation

Works without the graph, straight from the location hierarchy: *Building B › Floor 2 › Aisle K › Rack K01*. It is also the fallback when the graph of a floor is not finished yet.

## Validation on publish

Check per profile that every rack is reachable via at least one access point from every QR node. For a connected graph without one-way edges, a single Dijkstra from one entrance suffices; with `one_way` edges a search on the reversed graph is also needed. The editor shows unreachable racks in red.

Publish also checks the rules that span several rows and that the schema cannot enforce ([data model](data-model.md#constraints-in-the-schema)): the aisle and access points of a rack are on its level, both nodes of an edge are in one building, vertical edges connect different levels and other edges one level, a `stairs` or `elevator` edge connects two stops of one connector of the same kind, connector nodes are in their connector's building, access points are `access_point` nodes, QR codes point to nodes in their own building, and the edges of a closure are on its level. A plan that breaks one of them cannot be published.

## Crate interface

The public API of the `routing` crate (`crates/routing/src/`). The doc comments there are the detailed contracts.

```rust
impl Graph {
    pub fn from_snapshot(snapshot: &Snapshot) -> Result<Graph, GraphError>;
}

pub enum GraphError {
    UnknownNode { edge: Key<Edge>, node: Key<Node> },  // an edge points to a node not in the snapshot
    UnknownLevel { node: Key<Node>, level: Key<Level> },
    VerticalEdgeWithoutConnector { edge: Key<Edge> },   // stairs/elevator edge without a matching connector
}

pub struct RouteRequest<'a> {
    pub starts: &'a [Key<Node>],   // usually one node; several only for a table with multiple access points
    pub goals: &'a [Key<Node>],
    pub profile: &'a RouteProfile,
    pub closures: &'a [Closure],   // core's type; the router uses the ones active at `at`
    pub at: Timestamp,             // UTC, passed by the caller
}

pub struct Route {
    pub nodes: Vec<Key<Node>>,     // walking order, start to goal
    pub edges: Vec<Key<Edge>>,     // edges[i] connects nodes[i] and nodes[i + 1]
    pub cost_s: f64,
}

pub enum RouteResult {
    Found(Route),
    Blocked { fallback: Route, blocking: Vec<Key<Edge>> },
    Closed { closures: Vec<Key<Closure>> },  // active closures on the path that ignores them, walking order, each once; ties on one edge in request order
    Unreachable,
}

pub fn find_route(graph: &Graph, request: &RouteRequest) -> RouteResult;

pub fn racks_for_item(snapshot: &Snapshot, item: Key<Item>, at: Timestamp) -> Vec<&Rack>;  // each rack once, snapshot order
pub fn goals_for_item(snapshot: &Snapshot, item: Key<Item>, at: Timestamp) -> Vec<Key<Node>>;  // rack_access nodes of racks_for_item
pub fn starts_for_rack(snapshot: &Snapshot, level: Key<Level>, code: &str, at: Timestamp)
    -> Result<Vec<Key<Node>>, StartError>;

pub enum StartError {
    UnknownRack { level: Key<Level>, code: String },  // no rack with this code on the level, or a temporary rack outside its window
}

pub fn directions(snapshot: &Snapshot, route: &Route, at: Timestamp) -> Result<Vec<DirectionStep>, DirectionsError>;

pub enum DirectionsError {
    UnknownNode { node: Key<Node> },
    UnknownLevel { node: Key<Node>, level: Key<Level> },
    UnknownEdge { edge: Key<Edge> },       // a route edge not in the snapshot
    NotVerticalEdge { edge: Key<Edge> },   // a level-changing edge that is not stairs, elevator or ramp
}

pub const STRAIGHT_MAX_DEG: f64 = 20.0;
pub const SLIGHT_MAX_DEG: f64 = 45.0;
pub const SHARP_MIN_DEG: f64 = 135.0;

// In `core`:
pub enum DirectionStep {  // serde: tagged by "kind", snake_case
    Walk { distance_m: f64, passes: Vec<Landmark> },
    Turn { direction: TurnDirection, angle_deg: f64, at: Option<Landmark> },
    ChangeLevel { connector: ConnectorKind, level: Key<Level>, ordinal: Ordinal, level_name: String },
    Arrive { racks: Vec<ArrivalRack> },
}

pub enum TurnDirection { SlightLeft, Left, SharpLeft, SlightRight, Right, SharpRight }

pub struct Landmark { pub node: Key<Node>, pub label: Option<String>, pub qr_codes: Vec<String> }

pub struct ArrivalRack { pub rack: Key<Rack>, pub code: String, pub side: Option<String> }  // side = rack_access.label
```

A `Graph` is built once per published plan and holds every edge; profiles and closures filter edges at search time, so one graph serves every request and every moment. `racks_for_item`, `goals_for_item` and `starts_for_rack` are pure functions on the `Snapshot`, because placements change without a publish and temporary racks become active and inactive without one; an item without an active placement gives no racks and no goals. `racks_for_item` is the only place that decides which racks hold an item at `at`: `goals_for_item` and the server's item search both call it, so the rule cannot drift. `starts_for_rack` removes all ASCII whitespace from `code` and matches it ignoring ASCII case only (as `COLLATE NOCASE`) and gives `Ok` with an empty list for a rack without access nodes. `directions` is a pure function on the `Snapshot` and a `Route`; it does not change `Route` or `find_route`. The step types live in `core`, not in `routing`, because they are data the server and the PWA exchange: `ts-rs` can generate their TypeScript types (phase 4) like the other `core` types.

The server serves a `RouteResult` as JSON tagged by `kind` ([API](architecture.md#api)); which crate owns that JSON type is an [open question](roadmap.md#open-questions) for phase 4.

## Testing

The router is built and tested first on a hand-made test building (phase 2). Minimum test cases:

- a wheelchair route to 3.5 gives `Blocked` (the fallback over the stairs) without an elevator stop or ramp, and `Found` with either;
- a step in a corridor blocks the wheelchair profile; a parallel ramp lifts that;
- with several access points, the nearest one wins;
- an active closure reroutes the path; from `valid_to` on it no longer does;
- a route that only exists through an active closure gives `Closed` with that closure;
- a temporary `placement` replaces the permanent one while it is active;
- directions on the test building: a route on one floor with a left and a right turn, a route with stairs, a route with the elevator (the wheelchair route over the lift) and the ramp to the mezzanine;
- the heuristic never overestimates: a property test (`proptest`, a dev-dependency of `routing`) checks that the A\* cost equals the Dijkstra cost on generated graphs.

A test of a single rule (a cost, a threshold, a skipped start node) builds a small graph in code. A building-wide case loads the test building or one of its [variants](development.md#test-data). The `proptest` regression files (`crates/routing/tests/*.proptest-regressions`) are committed, so a failing case found once is replayed on every run.
