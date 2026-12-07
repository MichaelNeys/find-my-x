# Roadmap

Build the router on test data first, then the editor: that shows early whether the data model holds up, and the editor is the largest piece of work.

## Phases

### Phase 0: Development environment

- [x] Cargo workspace with `core`, `routing`, `server`, `wasm`
- [x] SvelteKit project with Tailwind
- [x] `compose.yaml` and Dockerfiles for backend, frontend and wasm build
- [x] GitHub Actions CI workflow (see [development](development.md#continuous-integration))

*Done when:* `docker compose up` starts an empty API and an empty frontend.

### Phase 1: Data model and test building

- [x] Schema and migrations
- [x] Small hand-made test building as a fixture (`fixtures/test-building.json`): 3 floors, a 3.5 mezzanine, stairs and an elevator
- [x] `seed` binary that loads a fixture into the database

*Done when:* the schema enforces the constraints (unique ordinal, stairs never wheelchair accessible).

### Phase 2: Router as a standalone library

- [x] A\* with route profiles and multiple goals
- [x] Closures and temporary placements
- [x] Directions
- [x] Unit tests on the test building

*Done when:* a wheelchair route to 3.5 has no accessible route (`Blocked`, the fallback over the stairs) without an elevator stop or ramp and succeeds with either, and a step in a corridor blocks the wheelchair profile.

### Phase 3: API and snapshot

- [x] Endpoints for building, levels, item search, route and versioned snapshot
- [x] Published plan as JSON in `plan_revision`, snapshot ETag over the whole body; `seed` publishes the fixture ([ADR 0010](adr/0010-published-plan-and-snapshot-etag.md))

*Done when:* a QR code + item ID, and a floor + rack code + item ID, both yield a complete route.

### Phase 4: Visitor app (PWA)

- [ ] Open QR link, search item, route on the SVG map, step by step
- [ ] Manual start position: pick a floor and enter a rack code
- [ ] Offline with snapshot and `routing.wasm`

*Done when:* the route works in airplane mode.

### Phase 5: Editor, part 1

- [ ] Create floors, outline and walls (including arcs)
- [ ] Place and rotate racks, head racks and tables
- [ ] Aisle generator and automatic access points

### Phase 6: Editor, part 2

- [ ] Nodes and edges, linking stairs and elevators
- [ ] Validation layer per profile
- [ ] Warn when an active table leaves less than the minimum width
- [ ] Draft/publish
- [ ] Print QR sheets

### Phase 7: Management for non-technical users

- [ ] Enter items manually (title, author, optional ISBN, rack) and move them
- [ ] Closures and exhibitions with a time window
- [ ] Flag the edges a closure polygon intersects when the closure is saved
- [ ] Roles per tenant

### Phase 8: Make it generic and demonstrate

- [ ] Tenant labels (rack/shelving unit/display case)
- [ ] Second demo environment: large warehouse generated with the `generate` binary
- [ ] Optional: IMDF export
- [ ] Optional: multilingual UI (e.g. English + Dutch), with a language switcher and translated route directions

## Decisions made

| Question | Decision |
| --- | --- |
| Where does the catalogue come from? | Manual entry through a form in the admin interface (title, author, optional ISBN, rack). No integration with an external library system. |
| How big is the catalogue? | Very large libraries and warehouses with many items must also work. See [scaling](changes-and-scaling.md#scaling). |
| Positioning? | QR code scan, or manual entry of floor + rack code as a fallback. Bluetooth and Wi-Fi positioning are out of scope. |
| Shelf within a rack? | Not modelled. A book is located down to the rack. |
| Backend language? | Rust. See [ADR 0003](adr/0003-rust-backend-wasm-router.md). |
| Development environment? | Docker containers. See [development](development.md). |
| Language? | English for documentation, code and UI. Multiple UI languages are an optional extension (phase 8). |
| Admissible heuristic across floors? | No height term: $h(n) = \min_g d_{xy}(n, g) / v_{max}$, and stairs and elevators cost at least their walking time. `length_m` stays planar, also for cross-level ramps. See [routing](routing.md#heuristic-across-floors) and [ADR 0008](adr/0008-router-cost-model.md). |
| Elevator, stairs and door costs? | Vertical cost from the height difference (`time_per_m_s`, replacing `level_time_s`); an elevator's wait and penalty paid once per ride; door penalties `door_penalty_s` and `manual_door_penalty_s` in `route_profile`. See [routing](routing.md#cost-function) and [ADR 0008](adr/0008-router-cost-model.md). |
| Time in the router? | Half-open time windows; closures passed with each route request, not stored in the graph; a new result `Closed` when only a route through active closures exists; active temporary placements replace the permanent ones; a temporary table does not narrow edges in the router (the editor warns, phase 5). See [routing](routing.md#closures-and-temporary-obstacles) and [ADR 0009](adr/0009-time-in-the-router.md). |
| Published version of a plan? | The published plan is stored as snapshot JSON in `plan_revision`; the plan tables are the draft. The snapshot ETag is a hash of the whole served body, so closures, QR codes and placements are never served stale. See [ADR 0010](adr/0010-published-plan-and-snapshot-etag.md). |

## Open questions

- [ ] **Authentication.** Own user management with sessions, or an external identity provider? To decide before phase 7.
- [ ] **Demo hosting.** Where does the demo run for the defence (own server, university infrastructure, cloud)?
- [ ] **Delta sync of the catalogue.** [Architecture](architecture.md#offline-operation) syncs a large catalogue with deltas via `updated_at`, but only `placement` has that column so far. Changes to `item` and deleted rows (including placements removed with their rack) never reach a client, and one-second resolution can miss changes in the same second. Options: `updated_at` on `item` too, a table of deleted rows (tombstones) or soft deletes, and `>=` with deduplication or a finer time. To decide in phase 4, before the PWA syncs.
- [ ] **Reused database IDs in the published plan.** Keys in the published plan JSON are database IDs, and SQLite can reuse the ID of the highest deleted row, so a rack or node created in the draft could take the key of a published one that was deleted, and volatile rows would attach to the wrong object ([ADR 0010](adr/0010-published-plan-and-snapshot-etag.md)). Options: `AUTOINCREMENT` on the plan tables (a migration), or plan objects are never deleted while a published plan refers to them. To decide before the editor of phase 5 deletes plan rows.
- [ ] **Draft deletes and volatile rows.** Deleting a rack, node or edge in the draft deletes its placements, retires its QR codes and drops it from its closures at once, while the published plan still has it ([ADR 0010](adr/0010-published-plan-and-snapshot-etag.md)). Options: the editor only marks the row as deleted and the publish removes it, the editor refuses the delete until the volatile rows are moved, or accept it with a warning. To decide before the draft/publish of phase 6.
- [ ] **Owner of the JSON form of route and search results.** The JSON form of the route result (`RouteResponse` and `RouteJson`, tagged by `kind`) and of the item search result (`ItemRacks`) is defined only in `server` ([API](architecture.md#api)); the `wasm` crate must give the PWA the same shape. Options: move these types into `core` next to `DirectionStep` (with `ts-rs`), or derive `Serialize` on `routing::Route` and `RouteResult` (adds `serde` to `routing`, needs approval and an update to [ADR 0003](adr/0003-rust-backend-wasm-router.md)). To decide at the start of phase 4.

## Risks

| Risk | Consequence | Mitigation |
| --- | --- | --- |
| The editor is the largest work package | Phases 5–6 overrun | Start with the aisle generator; it covers most of a library with few clicks. Phase 4 also works with a seeded building. |
| A floor drawn with a different origin | Heuristic breaks, elevator appears in two places | The editor draws every new floor on top of the floor below |
| Browser storage is evicted | No map offline | The PWA detects an empty or stale snapshot and fetches it again |
| WebAssembly bundle grows large | Slow first load | Keep `routing` free of I/O dependencies; check bundle size on every build |
| Limited time | Not all phases finished | Phases 1–4 form a working minimum; 5–8 are incremental and each can be demonstrated on its own |
