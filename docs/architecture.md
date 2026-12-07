# Architecture

## Overview

Store the building in an ordinary relational database (SQLite) as node and edge tables, load the graph into memory and find routes with A\* in application code. A separate graph database is not needed: a library has at most a few thousand nodes, and A\* finishes on that in under a millisecond.

The router is a single Rust crate that runs on the server and, compiled to WebAssembly, also offline in the browser.

```mermaid
flowchart LR
    subgraph Browser["Browser (SvelteKit PWA)"]
        V[Visitor app<br/>map + route]
        E[Admin interface<br/>SVG editor + forms]
        W[Web Worker<br/>routing.wasm]
        C[(IndexedDB / OPFS<br/>snapshot + catalogue)]
        V --> W
        W --> C
        V --> C
    end

    subgraph Server["Server (Rust, Axum)"]
        API[HTTP API]
        R[routing crate<br/>graph in memory]
        DB[(SQLite<br/>one database, scoped per tenant)]
        API --> R
        API --> DB
        R -. builds from published plan .-> DB
    end

    QR[[QR code<br/>https://…/q/code]] --> V
    V -- route, search, snapshot --> API
    E -- draft, publish --> API
```

## Components

### Cargo workspace

| Crate | Responsibility | Depends on |
| --- | --- | --- |
| `core` | Domain types: building, level, rack, node, edge, profile; `serde` serialisation of the snapshot | — |
| `routing` | A\*, route profiles, closures, directions | `core` |
| `server` | Axum API, `sqlx` and migrations, authentication, snapshots, validation on publish | `core`, `routing` |
| `wasm` | Thin `wasm-bindgen` layer around `routing` for the PWA | `core`, `routing` |

**Rule:** `core` and `routing` contain no database, network or file-system code. That keeps them compilable to WebAssembly and keeps the bundle small. `ts-rs` generates TypeScript types from the Rust types, so the frontend does not maintain its own copy.

### Frontend

One SvelteKit app with two parts:

- **Visitor app (PWA):** opens on the start node of a scanned QR code (or lets the visitor enter the floor and rack code manually), searches an item, shows the route on the SVG map and gives step-by-step directions. Works offline.
- **Admin interface:** floor-plan editor, catalogue management, closures and exhibitions, users and roles per tenant. Requires a connection.

In the browser the router runs in a Web Worker, so the interface does not block.

### API

The visitor endpoints of `server` (phase 3). `{id}` is the database ID of the building. Every endpoint reads the latest published plan ([ADR 0010](adr/0010-published-plan-and-snapshot-etag.md)); keys in requests and responses are database IDs as text ([snapshot format](#snapshot-format)).

| Endpoint | Response |
| --- | --- |
| `GET /api/buildings/{id}` | The snapshot's `Building`: `key`, `name`, `timezone`, `plan_version` |
| `GET /api/buildings/{id}/levels` | `[{ordinal, name}]`, ascending `ordinal` |
| `GET /api/buildings/{id}/items?q=<text>` | `[{item, racks}]`: the tenant's items whose title or `meta.author` contains `q`, ignoring case, each with the racks that hold it at the time of the request (`racks_for_item`) |
| `GET /api/buildings/{id}/snapshot` | The snapshot JSON with an `ETag` (a hash of the body); `304` when `If-None-Match` matches |
| `GET /api/buildings/{id}/route` | The route result, tagged by `kind` (below) |

The route request takes its start as `qr=<code>` or as `level=<ordinal>&rack=<code>`, plus `item=<database ID>`, `profile=<name>` and an optional `at=<UTC time>` (default: now). The result follows `RouteResult` ([routing](routing.md#crate-interface)):

| `kind` | Fields |
| --- | --- |
| `found` | `route` (`nodes`, `edges`, `cost_s`) and `directions` (the `DirectionStep`s) |
| `blocked` | `fallback` (a route) and `blocking` (edge keys) |
| `closed` | `closures` (closure keys) |
| `unreachable` | none |

This JSON form of the route result is provisional: which crate owns it is an [open question](roadmap.md#open-questions) for phase 4.

**Errors.** An error has the body `{"error": "<message>"}`.

| Status | When |
| --- | --- |
| `404` | Unknown or never-published building; unknown QR code (also logged at `warn`), level, rack, item or route profile |
| `422` | Malformed request: the start is not exactly one of `qr` or `level` + `rack`, `level` is not a number, `item` or `profile` is missing, `at` is not a valid time, `q` is missing |
| `400` | A non-numeric `{id}` (Axum's default response) |
| `500` | Any other failure; the body has no internal details |

## Data flow

### Requesting a route

```mermaid
sequenceDiagram
    actor B as Visitor
    participant P as PWA
    participant W as routing.wasm
    participant S as Server

    B->>P: scans QR (https://…/q/K-2)
    P->>S: GET /api/buildings/{id}/snapshot (If-None-Match: ETag)
    alt changed
        S-->>P: 200 snapshot (JSON) + new ETag
    else unchanged or offline
        S-->>P: 304 / no response → local snapshot
    end
    opt manual entry instead of a QR code
        P->>W: starts_for_rack(snapshot, level, code, at)
        W-->>P: start nodes (or StartError)
    end
    B->>P: searches a book
    P->>W: goals_for_item(snapshot, item, at)
    W-->>P: goal nodes (access nodes of the active racks)
    P->>W: route(starts, goals, profile, closures, at)
    alt Found
        W-->>P: route (node sequence)
        P->>W: directions(snapshot, route, at)
        W-->>P: steps
        P-->>B: route on the map, step by step
    else Blocked
        W-->>P: fallback route + blocking edges
        P-->>B: no route for this profile, and where
    else Closed
        W-->>P: active closures on the way
        P-->>B: closed, with the reason and until when
    else Unreachable
        W-->>P: no path
        P-->>B: not reachable
    end
```

When online, the server can also compute the route itself (`/api/buildings/{id}/route` endpoint, phase 3) with exactly the same code, and returns the `directions` steps with it, so both clients get the same steps from the same code; useful for tests and for clients without WebAssembly. The server keeps one `Graph` per building, built from the published plan on the first route request and rebuilt when the snapshot has a new `plan_version`; closures, placements and QR codes are read per request ([ADR 0010](adr/0010-published-plan-and-snapshot-etag.md)).

### Publishing a floor plan

1. The administrator works in a **draft** (`plan_revision.status = draft`).
2. On **Publish**, the server validates per route profile that every rack is reachable.
3. On success: the server stores the plan part of the snapshot as JSON in a new published `plan_revision` (`plan`), sets `building.plan_version + 1`, and the snapshot gets a new ETag. The server router builds the new graph from that JSON (milliseconds) on the next route request, because its cached graph has the old `plan_version`.
4. Clients fetch the new snapshot on their next request.

The plan tables are the draft: the API and the server router only read the latest published `plan` ([ADR 0010](adr/0010-published-plan-and-snapshot-etag.md)). See [changes-and-scaling.md](changes-and-scaling.md) for the three kinds of change.

## Offline operation

Offline operation does not depend on the server database. The PWA receives a **snapshot** per building (floor plan, graph, route profiles, closures, QR codes and, for a small catalogue, the items and placements, as JSON with a version number) and computes routes itself. The server assembles it per request from the latest published plan and the current closures, QR codes, items and placements, leaving out rows that refer to plan objects the published plan does not have. Its ETag is a hash of the whole body, so a publish and a change to that content both change it ([ADR 0010](adr/0010-published-plan-and-snapshot-etag.md)).

| What | Browser storage | Synchronisation |
| --- | --- | --- |
| Graph + floor plan | IndexedDB | The whole snapshot is re-downloaded when its ETag changes |
| Closures, QR codes | IndexedDB, inside the snapshot | Along with the snapshot |
| Catalogue (small) | IndexedDB, inside the snapshot | Along with the snapshot |
| Catalogue (large) | SQLite-WASM with FTS5 in OPFS (`opfs-sahpool`, no COOP/COEP headers needed) | Full download first, then deltas via `updated_at` |

Browser storage can be evicted when space runs low or after long inactivity. The PWA must always detect an empty or stale snapshot and fetch it again.

### Snapshot format

The snapshot is one JSON document per building, defined by the `Snapshot` type in `core` (`crates/core/src/snapshot.rs`). The same format is used three ways: the server publishes it, the PWA routes on it offline, and the hand-made test buildings in `fixtures/` are written in it ([development: test data](development.md#test-data)).

**Keys.** Objects in a snapshot refer to each other by a **key**: an opaque text that is unique per kind within one snapshot. An edge names its two nodes, an access point its rack and node, a placement its item and rack.

- In a hand-made fixture, keys are readable (`"f3-k-near"`), so a test building can be written and reviewed by hand. A typo is caught when the snapshot is loaded ("edge f2-lobby-lift refers to unknown node ...") instead of silently connecting the wrong nodes.
- In a snapshot the server builds from the database, the key is the database ID as text (`"47"`).
- `seed` keeps track of which key became which database ID while it loads a fixture.
- The router turns keys into its own dense numbers when it builds the graph; A\* never works with text.
- Wherever the PWA talks to the server about an object (a route request, a QR code), it uses the same key.

A key is not a code people see. A rack's code (`K01`) is a separate field: it is only unique per level and can change when an aisle is renumbered, so it cannot serve as a key. In Rust a key is a `Key<T>`, so a `Key<Rack>` cannot be passed where a `Key<Node>` is expected.

**Naming.** A reference is named after its column without `_id`: `level`, `aisle`, `rack`, `node`, `connector`, `item`. `from_node` and `to_node` keep their schema names. Objects that nothing refers to have no key: walls, zones, access points and placements. A QR code is identified by its `code`, and a route profile by its `name`.

**How it differs from the database.**

- No database IDs: keys take their place. No `tenant_id` or `building_id` on child rows: everything in a snapshot belongs to its one building.
- `closure_edge` is folded into the closure: `Closure.edges` lists the keys of the edges it blocks.
- `rack.group` is a plain number (`group_id` in the database), not a key: it only links two halves of one physical unit.
- Left out: the walking length `length_m` (`Snapshot::edge_length_m` computes it from the (x, y) of the two nodes, for every edge including cross-level ramps; `seed` writes it to the database, [data model](data-model.md#design-rules); stairs and elevators can carry a `length_override_m`), `qr_code.printed_at`, `placement.updated_at` and `plan_revision`, which only matter on the server.
- `items` and `placements` may be empty: a large catalogue is synced separately ([scaling](changes-and-scaling.md#scaling)).
- Times are UTC in the same format as the database (`2026-11-29T14:00:00Z`).

**Checks on load.** `Snapshot::from_json` is the only constructor that checks a snapshot. It rejects unknown fields (so a misspelt field is an error, not ignored), impossible times and ordinals that are not numbers. Then `Snapshot::validate` checks the rules of the database schema again: unique keys, references that resolve, unique ordinals, rack and aisle codes unique per level, and the rules within one object (a step has steps, a cost factor is at least 1, see [data model](data-model.md#constraints-in-the-schema)). So the router tests, which read fixtures without a database, rely on the same rules as `seed`. The fields of `Snapshot` are public, because tests change a copy to build a variant; code that builds or changes a snapshot must call `validate` before it relies on it. Rules about the graph as a whole (reachability, the rules across rows) belong to the validation on publish ([routing](routing.md#validation-on-publish)).

## Technology choices

| Component | Choice | Why |
| --- | --- | --- |
| Backend | Rust + Axum (Tokio) | One implementation of the router for server and browser. See [ADR 0003](adr/0003-rust-backend-wasm-router.md). |
| Database access | `sqlx` with migrations | Queries are checked against the schema at compile time |
| Server database | SQLite (WAL mode) | One file, transactions, foreign keys; moving to PostgreSQL (+ PostGIS) later is possible through `sqlx`. See [ADR 0001](adr/0001-sqlite-graph-storage.md). |
| Router | Own crate `routing` (A\* hand-written, no graph library) | No I/O, so it also works as WebAssembly |
| Browser build | `wasm-bindgen` + `wasm-pack`, in a Web Worker | Offline routes with exactly the same code |
| Shared types | `serde` + `ts-rs` | No duplicate maintenance of data structures |
| Frontend | SvelteKit + Tailwind CSS | Reactive SVG editor, built-in service-worker support |
| Drawing | SVG via Svelte components | Every rack is a DOM element with its own interaction. See [ADR 0005](adr/0005-svg-floor-plan.md). |
| QR codes | URL in the code (`https://…/q/{code}`) | The regular camera opens the PWA directly on the right start node |
| Development | Docker Compose | Reproducible environment. See [development.md](development.md). |

### Rejected alternatives

- **Django:** faster for admin screens, but the router would exist twice (Python on the server, TypeScript offline).
- **Go:** gets neither advantage fully (no built-in admin, less smooth WebAssembly story).
- **Graph database (Neo4j, Kuzu):** see [ADR 0001](adr/0001-sqlite-graph-storage.md).
- **DuckDB:** an analytical (columnar) database, not built for the many small writes of an editor. At most for statistics.
- **HTML5 canvas:** only pays off with tens of thousands of objects per floor.

## Multi-tenancy

- Every organisation is a `tenant` and only sees its own buildings.
- One SQLite database for all tenants; every row belongs to a tenant, directly (`tenant_id`) or through its building ([ADR 0007](adr/0007-one-database-for-all-tenants.md)).
- Roles per tenant (phase 7): for example administrator (publishes floor plans), staff (books and closures) and viewer.
- Labels per tenant: the UI shows "rack", "shelving unit" or "display case" depending on the organisation; the schema stays `rack`.
- Language: the UI is in English. All UI text, including route directions, goes through message keys from the start (no hard-coded strings), so per-tenant labels are just overrides of those keys and adding a second language later is a matter of adding a translation file.

## Security considerations

- Visitor endpoints (snapshot, search, route) are public per building; admin endpoints require authentication and a role within the tenant.
- Every query is scoped to a tenant. With one shared database this is not automatic: every query MUST filter on the tenant, and tests check that one tenant never sees another's data.
- QR codes contain only a non-guessable code, never internal IDs. A code is never reused.
