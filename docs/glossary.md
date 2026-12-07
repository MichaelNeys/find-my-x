# Glossary

Terms as used in the documentation and the UI, and their name in the schema and code.

| Term | Schema/code | Meaning |
| --- | --- | --- |
| Organisation | `tenant` | Customer of the SaaS platform; sees only its own buildings |
| Building | `building` | Unit of publishing and of the offline snapshot |
| Timezone | `building.timezone` | IANA name of the building's timezone (`Europe/Brussels`); times are stored in UTC and shown in this timezone |
| Floor, level | `level` | One plane with its own outline; also a mezzanine |
| Ordinal | `ordinal` | Decimal sort and uniqueness key of a level (e.g. 3.5) |
| Aisle | `aisle` | Walkway with racks on one or both sides, with a code ("K"); every rack along it is numbered K01, K02, … |
| Rack | `rack` | Anything items are stored on: rack, head rack, table, display case |
| Head rack | `rack` with `kind = head_rack` | Rack at the head of a block of racks, reached via the main aisle |
| Access point | `rack_access` | Spot in the aisle where you stand in front of a rack; points to a node |
| Item, book | `item` | What is being searched for: book, product, artwork |
| Placement | `placement` | Where an item is, possibly temporarily |
| Temporary rack | `rack` with `valid_from`/`valid_to` | A rack, usually a table or display, with a time window; outside its window it is never a start or a goal |
| Temporary placement | `placement` with `valid_from`/`valid_to` | A placement with a time window; while it and its rack are active, the item's temporary placements replace all its permanent ones |
| Time window | `valid_from`, `valid_to` | When a closure, placement or rack is active: half-open, `valid_from <= at < valid_to`; a placement or rack may have only one bound, the missing side is then open; with at least one bound it is temporary, with neither it is permanent and always active |
| Node | `node` | Point in the walking graph: junction, entrance, door, access point or connector node |
| Connector node | `node` with `kind = connector` | A stop of a stairwell, elevator or ramp on one level; `connector_id` says which |
| Edge | `edge` | Connection between two nodes with physical properties |
| Corridor, aisle | `edge` with `kind = corridor` | Ordinary walkable connection |
| Step | `edge` with `kind = step` | Small step(s) within one floor; not a [direction step](routing.md#from-node-sequence-to-directions) |
| Stairs | `edge` with `kind = stairs` | Stairs between levels |
| Ramp | `edge` with `kind = ramp` | Sloped connection, within or between levels |
| Elevator | `edge` with `kind = elevator` | Connection between the stops of one elevator |
| Vertical connector | `vertical_connector` | Groups the nodes of one stairwell, elevator or ramp across levels |
| Time per metre, waiting time | `time_per_m_s`, `wait_time_s` | Cost of a vertical connector: seconds to climb or ride one metre of height difference, and the average wait for an elevator, paid once per ride |
| Route profile | `route_profile` | Rules that exclude or weight edges (default, wheelchair, step-free) |
| Walking speed | `route_profile.walking_speed_m_s` | A profile's speed in m/s; gives the walking time of every edge (doors too), the minimum cost of stairs and elevator rides, and the heuristic |
| Elevator ride | `Ride` (internal to `routing`) | One trip in an elevator between two of its stops, possibly passing others; the router's graph has one per pair of stops, so the wait is paid once |
| Door penalty | `route_profile.door_penalty_s`, `route_profile.manual_door_penalty_s` | Extra seconds a profile adds for passing an automatic or a manual door |
| Graph | `Graph` | The router's in-memory walking graph of one building, built once per published plan from its snapshot; holds every edge, and profiles and closures filter edges per search |
| Graph error | `GraphError` | Why a snapshot cannot become a graph: `UnknownNode`, `UnknownLevel` or `VerticalEdgeWithoutConnector` |
| Route request | `RouteRequest` | One question to the router: start nodes, goal nodes, route profile, closures and the moment `at` (UTC) the route is walked |
| Goal nodes | `RouteRequest.goals`, from `goals_for_item` | The `rack_access` nodes of the racks that hold an item at `at` (`racks_for_item`); copies in several racks share one goal set |
| Start nodes | `RouteRequest.starts`, from `starts_for_rack` on manual entry | The QR node, or the access nodes of the rack whose floor and code the visitor typed |
| Start error | `StartError` | Why a manual entry gives no start: `UnknownRack` when no active rack has that code on that floor |
| Route | `Route` | A path the router found: `nodes` and `edges` in walking order, and its total cost `cost_s` in seconds |
| Route result | `RouteResult` | Outcome of a search: `Found` with a route; `Blocked` when the profile allows no route, with a `fallback` route that ignores the profile's exclusions and the `blocking` edges on it; `Closed` when only a route through active closures (`closure` rows) exists, with those `closures` and no route; or `Unreachable`, also when only an edge with `status = closed` is in the way |
| Direction step | `DirectionStep` (in `core`), from `directions` | One instruction of the directions: `Walk` (merged straight segments, distance and landmarks passed), `Turn` (slight, plain or sharp left or right, by the signed turn angle), `ChangeLevel` (stairs, elevator or ramp to a level) or `Arrive` (the racks at the goal node, each an `ArrivalRack`); not the `step` edge kind |
| Turn direction | `TurnDirection` | The class of a `Turn`: `SlightLeft`, `Left`, `SharpLeft`, `SlightRight`, `Right` or `SharpRight`, by the absolute turn angle against the thresholds in [routing](routing.md#from-node-sequence-to-directions) |
| Arrival rack | `ArrivalRack` | A rack in the `Arrive` step: the `rack`, its `code` and `side`: the `label` of its `rack_access` row at the goal node (*"north"*), empty when it has none |
| Landmark | `Landmark` | A node on the route with a `label` or a QR code that is not retired; named in a direction step so the visitor can check the way |
| Directions error | `DirectionsError` | Why a route gives no directions: `UnknownNode`, `UnknownLevel`, `UnknownEdge` or `NotVerticalEdge` (a level-changing edge that is not stairs, elevator or ramp) |
| Profile fallback | — | The router's second search ([routing](routing.md#when-no-accessible-route-exists)): ignores the profile's exclusions, active closures still apply; a path gives `Blocked` |
| Closure fallback | — | The router's third search ([routing](routing.md#when-no-accessible-route-exists)): ignores the profile's exclusions and the active closures, `status = closed` still applies; a path gives `Closed` |
| Closure | `closure` | Temporarily unusable edges or zones (works, exhibition) |
| Closed edge | `closure_edge` | One edge that a closure blocks |
| Retired QR code | `qr_code` with `retired_at` | A code that was unassigned or whose node was deleted; kept, and never changed again, so it is never reused |
| Draft, plan version | `plan_revision`, `plan_version` | Unpublished change to the floor plan (the plan tables are the draft), and the number of the published version, whose plan is stored as JSON in `plan_revision.plan` ([ADR 0010](adr/0010-published-plan-and-snapshot-etag.md)) |
| Snapshot | `Snapshot` | JSON of one building: floor plan, graph, catalogue and route profiles; the format of the API, the PWA and the fixtures |
| Key | `Key<T>` | Opaque text that identifies an object within one snapshot; not a code people see (see [architecture](architecture.md#snapshot-format)) |
| Fixture | `fixtures/*.json` | A hand-made test building in the snapshot format |
| Coarse navigation | — | Location as a hierarchy (Floor 2 › Aisle K › Rack K01), without the graph |
| 2.5D | — | Stack of 2D floors with vertical edges between them, instead of a full 3D model |
| PWA | — | Progressive Web App: a web app that can be installed and works offline |
| OPFS | — | Origin Private File System: persistent file storage in the browser |
| IMDF | — | Indoor Mapping Data Format, OGC Community Standard for indoor maps |
