# Data model

## Three layers, one link

The model has three layers that can each be edited independently:

| Layer | What | Used by |
| --- | --- | --- |
| **Geometry** | Outline, walls, zones, shape and position of racks | The editor and the map |
| **Location hierarchy** | Building › level › aisle › rack › item | The catalogue and coarse navigation |
| **Graph** | Nodes and edges with physical properties | The router |

```mermaid
flowchart LR
    subgraph Geometry
        W[wall]
        Z[zone]
        LO[level.outline]
    end
    subgraph Location
        B[building] --> L[level] --> AI[aisle] --> RK[rack]
        I[item] --> PL[placement] --> RK
    end
    subgraph Graph
        N[node]
        E[edge]
        VC[vertical_connector]
        QR[qr_code]
    end
    RK --> RA[rack_access] --> N
    QR --> N
    E --> N
    N -.-> VC
    Geometry -. same x,y per building .- Graph
```

Only `rack_access.node_id` and `qr_code.node_id` link content to the graph. Geometry touches the graph only through coordinates. So you can move a book without touching the graph, and redraw an aisle without touching the catalogue.

The middle layer is also **coarse navigation**: without the graph you already know *Floor 2 › Aisle K › Rack K01*.

## Tables

### Organisation

| Table | Key fields | Purpose |
| --- | --- | --- |
| `tenant` | id, name, settings | Each organisation sees only its own buildings |
| `building` | id, tenant_id, name, timezone, plan_version | Unit of publishing and of the offline snapshot; `timezone` is an IANA name such as `Europe/Brussels` |
| `level` | id, building_id, ordinal (decimal), name, elevation_m, outline (JSON) | Floor; `UNIQUE(building_id, ordinal)` |

### Geometry

| Table | Key fields | Purpose |
| --- | --- | --- |
| `wall` | id, level_id, path (JSON), thickness_m, kind (exterior/interior) | Walls, including curved ones (see [editor](editor.md#storing-shapes)) |
| `zone` | id, level_id, kind, polygon (JSON), name? | Main aisle, reading room, stairwell, elevator shaft (`kind`: `main_aisle`, `room`, `stairwell`, `elevator_shaft`) |

### Location

| Table | Key fields | Purpose |
| --- | --- | --- |
| `aisle` | id, level_id, code ("K"), width_m | Aisle with racks on one or both sides; the letter in every rack code along it; basis for the aisle generator |
| `rack` | id, level_id, aisle_id?, code ("K01"), kind, group_id?, x, y, width_m, depth_m, rotation_deg, valid_from?, valid_to? | Shape, position and kind; the code never contains whitespace and is unique per level regardless of case, so floor + rack code identifies one rack; `aisle_id` is the aisle the rack is reached from, empty for standalone tables and displays; `group_id` links two back-to-back racks (in neighbouring aisles); time window for temporary displays |
| `rack_access` | id, rack_id, node_id, label? | Access points: where you stand in front of the rack; exactly one for an ordinary rack, one per free side (2–4) for a table or display |

`rack.kind` is one of: `rack`, `head_rack`, `table`, `display_case`.

### Graph

| Table | Key fields | Purpose |
| --- | --- | --- |
| `node` | id, level_id, x, y, kind, label?, connector_id? | Junction, access point, door, stair or elevator stop, entrance |
| `edge` | id, from_node, to_node, kind, length_m, length_override_m?, width_m, step_count, slope_pct, door_type?, one_way, cost_factor, status | Physical properties; accessibility is derived per profile |
| `vertical_connector` | id, building_id, kind (stairs/elevator/ramp), name, time_per_m_s?, wait_time_s? | Groups the nodes of one elevator, stairwell or ramp across levels; `time_per_m_s` is the time per metre of height difference (stairs and elevators), `wait_time_s` the average wait (elevators only) |
| `qr_code` | code (PK), building_id, node_id?, printed_at?, retired_at? | A node can have several codes. A code is never reused: when it is unassigned or its node is deleted, the row stays with `node_id` empty and `retired_at` set, so the PWA can say the code is no longer valid in that building. A printed sticker that is not assigned yet has neither a node nor `retired_at` |

`node.kind` is one of: `junction`, `entrance`, `door`, `access_point`, `connector`. A stop of a stairwell, elevator or ramp is a `connector` node with a `connector_id`; the connector says which of the three it is.

`edge.kind` is one of: `corridor`, `door`, `step`, `stairs`, `ramp`, `elevator`. `edge.door_type` (`open`, `automatic`, `manual`) is set only on `door` edges, and `edge.status` is `open` or `closed`.

### Content

| Table | Key fields | Purpose |
| --- | --- | --- |
| `item` | id, tenant_id, type, title, external_id? (e.g. ISBN), meta (JSON) | Generic: book, product, artwork |
| `placement` | id, item_id, rack_id, copies, valid_from?, valid_to?, updated_at | Where an item is; with a time window, a temporary placement that replaces the item's permanent placements while it and its rack are active; `updated_at` is kept current by the database, so clients fetch only what changed |

### Administration

| Table | Key fields | Purpose |
| --- | --- | --- |
| `route_profile` | id, tenant_id, name, allow_steps, allow_stairs, max_slope_pct?, min_width_m?, elevator_penalty_s, door_penalty_s, manual_door_penalty_s, walking_speed_m_s | Default, wheelchair, step-free; thresholds, penalties in seconds and walking speed per organisation; the three penalties default to 0 when missing (`NOT NULL DEFAULT 0` in the schema, a missing field in the snapshot JSON reads as 0) |
| `closure` | id, level_id, polygon?, reason, valid_from, valid_to | Works, temporary exhibition |
| `closure_edge` | closure_id, edge_id | The edges a closure blocks: listed by hand, or flagged from the closure's polygon when the closure is saved (phase 7) |
| `plan_revision` | id, building_id, version, status (draft/published), author, published_at?, plan? (JSON) | Version control of the floor plan; `plan` is the published plan part of the snapshot, which the API and the server router read; the plan tables are the draft ([ADR 0010](adr/0010-published-plan-and-snapshot-etag.md)) |

## Design rules

- **Units in metres, one origin per building.** All levels of a building share the same (x, y) system, so the elevator shaft has the same coordinates on floors 2 and 3. This makes the A\* heuristic usable across floors. The axes are mathematical: x points right (east), y points up (north), and a positive angle is counter-clockwise: so `rack.rotation_deg` turns a rack counter-clockwise in plan coordinates, and a positive wall `bulge` is a counter-clockwise arc (as in DXF). Left and right in [directions](routing.md#from-node-sequence-to-directions) depend on this, so the map flips SVG's downward y axis instead of mirroring the plan.
- **`length_m` is computed, not typed in.** It is always the straight-line distance in the plane (x, y) between both nodes: `Snapshot::edge_length_m` in `core` computes it, and `seed` writes it. Level elevation plays no part, also not for a cross-level ramp: at an 8.3% slope the 3D length is only about 0.35% longer ([ADR 0008](adr/0008-router-cost-model.md)). `length_override_m` is a separate stored value that only `stairs` and `elevator` edges may have ([constraints](#constraints-in-the-schema)); it does not change `length_m`. How the router turns these values into a cost is in [routing](routing.md#cost-function).
- **One database for all tenants.** Every table belongs to a tenant, directly (`tenant_id`) or through its building; every query is scoped to one tenant ([ADR 0007](adr/0007-one-database-for-all-tenants.md)).
- **Generic names in the schema, domain terms in the UI.** `rack`/`item` also cover a warehouse shelving unit or a museum display case. A tenant picks its own labels.

## Time

- **Stored in UTC.** Every point in time (`valid_from`, `valid_to`, `published_at`, `printed_at`, `retired_at`, `updated_at`) is UTC text in ISO 8601, for example `2026-11-29T14:00:00Z`. SQLite has no date type, but this format sorts and compares correctly as text, it is readable in a database browser, and `datetime('now')` and `strftime()` in SQLite also work in UTC. The schema checks every value by letting SQLite parse it and write it back in that exact format: only a real date and time in UTC, to the second, is the same afterwards. So `2026-02-31` (which SQLite would shift to 3 March) and `29:59` are rejected, and text comparison of times is always correct.
- **Each building has a timezone.** `building.timezone` is an IANA name (`Europe/Brussels`), never a fixed offset, because of daylight saving time. An administrator enters local time ("exhibition until 31 December, 18:00"), which is converted to UTC once; the UI converts back for display.
- **The router only compares.** It checks time windows against the moment it is given, in UTC, and never needs the timezone or the clock. A window is half-open: active when `valid_from <= at < valid_to`. A placement or rack may have only one bound, and the missing side is open: only `valid_from` means active from then on, only `valid_to` means active until then. With at least one bound it is temporary; with neither it is permanent and always active ([routing](routing.md#closures-and-temporary-obstacles)).

## Constraints in the schema

The schema itself rejects data that would make a route wrong, so neither the editor nor `seed` can store it:

| Rule | Constraint |
| --- | --- |
| A building has each floor only once | `UNIQUE(building_id, ordinal)` on `level` |
| Floor + rack code identifies one rack, whatever the case or whitespace a visitor types | The unique index `rack_level_id_code ON rack (level_id, code COLLATE NOCASE)`, so `K01` and `k01` cannot both exist on one level; a `CHECK` with `GLOB` rejects a `code` that contains ASCII whitespace (characters 9–13 and 32). Case means ASCII case (`COLLATE NOCASE`), as in the router; a stored code keeps the case it was entered in ([migration](../crates/server/migrations/20261205130000_rack_code_nocase.sql)) |
| Stairs are never step-free, so never wheelchair accessible | `step` and `stairs` edges have `step_count > 0`; every other kind has `step_count = 0` |
| The A\* heuristic never overestimates | `cost_factor >= 1` |
| A door edge says what kind of door it is | `door_type` is set exactly on `door` edges |
| Stairs and elevators have a cost per metre of height; only elevators have a wait | `time_per_m_s` and `wait_time_s` checked against `vertical_connector.kind` |
| A time window ends after it starts | `valid_to > valid_from` |
| Times are real UTC times | The value must equal SQLite's canonical form of itself, `strftime('%Y-%m-%dT%H:%M:%SZ', value)`; an impossible date or time (`2026-02-31`, `29:59`) or another format (an offset, fractions, no `Z`) is rejected |
| An aisle letter, a profile name, an external ID and a plan version are unique where they are looked up | `UNIQUE(level_id, code)` on `aisle`, `UNIQUE(tenant_id, name)` on `route_profile`, `UNIQUE(tenant_id, external_id)` on `item`, `UNIQUE(building_id, version)` on `plan_revision` |
| A rack has each access point once | `UNIQUE(rack_id, node_id)` on `rack_access` |
| An edge connects two different nodes | `from_node <> to_node` |
| Only stairs and elevators have a walking length of their own | `length_override_m` only on `stairs` and `elevator` edges |
| A connector's stops say which connector they belong to | `connector_id` is set exactly on `connector` nodes; they are deleted with their connector |
| A published revision says when, and what | `published_at` and `plan` are set exactly when `status = published`; `plan` is valid JSON |
| A QR code is never reused | Unassigning a code or deleting its node retires it (`retired_at`); triggers refuse any change to a retired code and any delete of a code, except together with its building |
| The timezone is an IANA name | Only the shape (`Area/City` or `UTC`) is checked in SQL; the server checks the name against the timezone database when a building is saved |
| References point to existing rows | Foreign keys, enforced on every connection |

Enum columns only accept their listed values, and tables are `STRICT`, so a value of the wrong type is rejected too.

`Snapshot::validate` in `core` checks the same uniqueness rules and rules within one object again, for snapshots and fixtures that never touch the database ([architecture: snapshot format](architecture.md#snapshot-format)).

Rules that span several rows cannot be expressed as a constraint. They are checked by the validation on publish ([routing](routing.md#validation-on-publish)), except the tenant rule for placements, which the server checks whenever it writes one, because placements change without a publish:

- a placement links an item and a rack of the **same tenant**;
- a rack's aisle is on the rack's own level;
- an access point's node is on the rack's level;
- both nodes of an edge are in the same building; a `stairs`, `elevator` or cross-level `ramp` edge connects nodes on different levels, every other edge nodes on one level;
- a `stairs` or `elevator` edge connects two connector nodes of **one** connector of the same kind, so its `time_per_m_s` and `wait_time_s` are known;
- a connector node is in the same building as its connector;
- an access point's node has `kind = access_point`;
- a QR code's node is in the code's building;
- the edges of a closure are on the closure's level.

## Floors and mezzanines

A level gets a decimal ordinal (`ordinal`), unique per building and separate from its display name. So floor 4 exists only once, while 3.5 as a mezzanine is perfectly possible.

| Field | Meaning |
| --- | --- |
| `ordinal` | Sort and uniqueness key: –1, 0, 1, 2, 3, 3.5, 4. `UNIQUE(building_id, ordinal)` rejects a second floor 4. |
| `name` | What the visitor sees: "Basement", "Ground floor", "Mezzanine 3½" |
| `elevation_m` | Height above the ground floor; gives the height difference that stairs and elevators cost, also with unequal floor heights |
| `outline` | Own outline; a mezzanine is often a small area |

**Adding in the editor.** "Floor above X" proposes the next free integer; if that already exists, the editor offers the midpoint (e.g. 3.5) or a free decimal. Do not renumber existing floors: ordinals appear on signage and in route directions.

## Vertical connections

Stairs, elevators and ramps are ordinary nodes and edges, grouped in a `vertical_connector`. The result is not a true 3D graph but a stack of 2D graphs with vertical edges between them.

- **Stairwell** with a landing: nodes on 3, 3.5 and 4, stair edges 3↔3.5 and 3.5↔4. Stairs always have steps and are never wheelchair accessible.
- **Ramp** to a half floor: a `ramp` edge between 3 and 3.5, with length and slope. If it runs next to the stairs, there are simply two parallel edges to choose from.
- **Elevator**: nodes only on the floors where it stops. If 3.5 is reachable neither by elevator nor by ramp, the mezzanine is unreachable for wheelchair users, and validation shows this.
- **Cost** of a vertical edge is a time: `time_per_m_s` times the difference in `elevation_m` for stairs, `wait_time_s` plus `time_per_m_s` times the height difference for an elevator ride (the wait is paid once per ride, not per stop passed), and `length_m` divided by the profile's `walking_speed_m_s`, times `cost_factor`, for a ramp. The administrator sets the values per connector; the full rules are in [routing](routing.md#cost-function).

## Accessibility

Wheelchair accessibility is not a checkbox but a derivation: the administrator records what is physically there (steps, slope, width, door) and the route profile decides per edge whether it is usable. A single step already makes a route unusable, so the wheelchair profile excludes such an edge entirely instead of making it more expensive.

| Situation | How modelled | Wheelchair |
| --- | --- | --- |
| Stairs between floors | `stairs` edge, step_count > 0 | Never |
| Small step(s) in a corridor | own short `step` edge between two nodes | No |
| Ramp to a half floor | `ramp` edge between nodes on both levels | Yes, if the slope is at most the profile's maximum |
| Ramp within one floor | `ramp` edge on the same level | Same |
| Elevator | `elevator` edges between the stops of one connector | Yes, only on floors where it stops |
| Narrow passage | `width_m` on the edge (effective width) | No if narrower than the minimum width; exactly the minimum is allowed |
| Door | `door_type`: open, automatic, manual | Yes; an automatic or manual door costs the profile's `door_penalty_s` or `manual_door_penalty_s` |

**A step is its own edge, not a property of a whole corridor.** Split the corridor where the step is: node before, node after, short `step` edge in between. The rest of the corridor stays usable, and a ramp next to the step is a parallel edge.

**Thresholds** (maximum slope, minimum width) and the walking speed live in `route_profile`, not in code. Defaults come from the applicable regulations (in Flanders, the regional urban planning regulation on accessibility, *gewestelijke stedenbouwkundige verordening toegankelijkheid*); each organisation can adjust them.

## Racks, head racks and tables

A rack has no fixed "side A and B" but one or more **access points**, each on a node in the aisle where you stand in front of it. That way every shape fits without a special case.

| Kind (`rack.kind`) | Example | Access points | Aisle |
| --- | --- | --- | --- |
| `rack` | K01 in aisle K, or wall rack A01 along aisle A | 1, in its aisle | Yes |
| `head_rack` | rack at the head of the block between aisles K and L, facing the main aisle | 1, on the main aisle | The main aisle, if it has a code; otherwise none |
| `table` | autumn display table in the middle of the main aisle | 1 per free side: 4 free-standing, 3 against a wall, 2 in a corner | No |
| `display_case` | free-standing display or display case | 1 per free side, as for a table | No |

**Racks are numbered per aisle.** A rack belongs to the aisle you reach it from, and its code is the aisle letter plus a number. Walking into aisle K you have K01 on your left and K26 on your right; one rack length further, K02 on the left and K25 on the right. The numbers run up one side and back down the other (U-shaped), so K13 and K14 face each other at the far end. A wall rack works the same way: the racks along the wall of aisle A are A01, A02, …

```text
        wall
  ┌──────────────────┐
  │ A01 A02 A03 …    │  ← wall racks, reached from aisle A
  │      aisle A     │
  │ A26 A25 A24 …    │
  │ K01 K02 K03 …    │  ← back to back with A26, A25, …
  │      aisle K     │
  │ K26 K25 K24 …    │
  │ L01 L02 L03 …    │  ← back to back with K26, K25, …
  │      aisle L     │
  └──────────────────┘
```

**A double-sided rack is two racks.** The two halves of a double-sided unit stand back to back and therefore face different aisles: K26 and L01 form one physical unit, but they are two racks, each with its own access point in its own aisle and its own books. Entering a book just means picking the rack code, and that code also tells the visitor which aisle to walk into. The optional `group_id` lets the editor drag the pair together. If the same books are reachable from several sides (open rack, table), it is one rack with several access points.

**One access point per free side.** An ordinary rack always stands back to back with another rack (or against a wall), so it has exactly one access point. Tables and displays are reachable from every side that is not against a wall: four in the middle of a wide aisle, three against a wall, two in a corner.

**Automatic access points.** For each free side, the editor projects the midpoint of that side onto the nearest walkable edge and splits that edge with a new node. The administrator can remove or move an access point.

**Temporary displays** get a time window (`valid_from`, `valid_to`), just like a closure:

- The table does not change the `width_m` of the edges it touches, and the router does not narrow them. The editor's validation layer (phase 6) computes the width the table leaves free and warns before the table goes live if less than the minimum width remains ([routing](routing.md#closures-and-temporary-obstacles)).
- Books on the table get a `placement` with the same time window. While it is active (and the table too), it replaces the item's permanent placements; afterwards the catalogue points back to the regular rack.
- From `valid_to` on, the table is no longer a start or a goal, automatically.

## Relation to indoor standards

GIS is essentially 2D, and indoor standards solve it the same way. **IMDF** (Apple, OGC Community Standard) describes a building as GeoJSON features: levels with an `ordinal`, units, and openings as connections. **IndoorGML** (OGC) focuses on the connectivity network for routing. The model borrows these concepts, so an IMDF export remains possible later. See [ADR 0002](adr/0002-separate-topology-and-geometry.md).
