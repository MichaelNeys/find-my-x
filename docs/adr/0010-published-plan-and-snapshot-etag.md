# 0010. Published plan as JSON in `plan_revision`, ETag over the whole snapshot

- Status: accepted
- Date: 2026-12-07

## Context

Issue #21 makes the server serve the versioned snapshot in phase 3. [ADR 0004](0004-offline-snapshot.md) says the server publishes a version of the plan and routes on that version only, but the schema has one set of plan tables (levels, geometry, graph), and `plan_revision` only holds metadata. Every edit to those tables would reach visitors at once, also a half-finished one.

The snapshot also carries content that changes without a publish: closures, QR codes, items and placements ([changes](../changes-and-scaling.md)). An ETag based on `plan_version` alone would serve them stale.

Two questions were open ([roadmap](../roadmap.md#open-questions)):

- where the published version of a plan lives, apart from the plan being edited;
- what the ETag of the snapshot covers.

## Decision

1. **The published plan is stored as JSON in `plan_revision`.** On publish, the server serializes the plan part of the `Snapshot` into the new column `plan_revision.plan` of the new published revision. The plan part is `building`, `levels`, `walls`, `zones`, `aisles`, `racks`, `rack_accesses`, `vertical_connectors`, `nodes`, `edges` and `route_profiles`. It is stored as a `Snapshot` in the [snapshot format](../architecture.md#snapshot-format) with the volatile lists (`qr_codes`, `items`, `placements`, `closures`) empty, so `Snapshot::from_json` reads it back. Its `building.plan_version` is the revision's `version`.
2. **The plan tables are the draft.** The API and the server router read only the `plan` of the latest published revision of a building, never the plan tables.
3. **The snapshot is assembled per request.** The server takes the published plan and adds the current closures, QR codes and, for a small catalogue, items and placements of the building.
4. **The ETag is a hash of the full served snapshot body.** The server hashes the exact JSON it sends. A request whose `If-None-Match` matches gets `304 Not Modified`. A publish and a change to closures, QR codes, items or placements all change the ETag.

Delta sync of a large catalogue stays the open question for phase 4 ([roadmap](../roadmap.md#open-questions)).

## Alternatives considered

| Option | Why not |
| --- | --- |
| A revision key on every plan table | Every query, unique constraint and foreign key of the plan tables would change, and `seed` and its tests would need rework; the published version of the plan is only ever read whole, which JSON already does |
| ETag = `plan_version`, with separate delta endpoints for closures, QR codes and placements | Needs the delta design now, which is planned for phase 4 together with the catalogue |
| ETag = `plan_version` + the latest change time of the volatile rows | Needs `updated_at` on more tables and misses deleted rows, the same gap as the open delta-sync question |

## Consequences

- **Migration.** A new migration adds `plan TEXT CHECK (json_valid(plan))` to `plan_revision`, set exactly when `status = 'published'`; no published revision exists yet, so no data has to be converted.
- **`seed` publishes.** A building without a published revision has no snapshot, so `seed` writes a published `plan_revision` with the fixture's `plan_version` as its version (1 for the test building), author `seed`, and as plan JSON the plan part of the fixture, with every key replaced by the database ID of its row, and the tenant's stored route profiles. It does not run the validation on publish of phase 6, only `Snapshot::validate`.
- **No published revision, no snapshot.** The snapshot and route endpoints answer `404 Not Found` for a building that has never been published.
- **The server builds the graph from the JSON.** The server builds a building's `Graph` from the latest published `plan` lazily, on the first route request after startup and on the first one after a publish, and caches it per building keyed by the `plan_version` of the snapshot the request already loads (one `plan_version` is one published plan). Nothing is built at startup and a publish needs no hook: it reaches visitors on the next request. Closures, placements and QR codes stay per request. The server no longer reads nodes and edges from the tables. A manual edit of the plan tables reaches visitors only through a new publish, also after a restart.
- **Volatile rows that refer to unpublished plan objects are left out** when the snapshot is assembled, because `Snapshot::validate` would reject them:
  - a placement on a rack the published plan does not have (a rack only in the draft);
  - a QR code whose node is not in the published plan;
  - a closure whose level is not in the published plan; of the other closures, only the edges in the published plan are listed (the router already skips unknown edges, [routing](../routing.md#closures-and-temporary-obstacles)).
- **The server routes on the same assembled snapshot** as the PWA gets, so both see the same data; the item search leaves out placements the same way.
- **Database IDs of plan rows must never be reused.** Keys in the published JSON are database IDs. If the draft deletes a rack and a new rack gets the same ID, a placement on the new rack would land on the published rack. How this is guaranteed is still open (see [roadmap](../roadmap.md#open-questions)).
- **Deletes in the draft reach volatile rows at once.** Deleting a rack in the draft deletes its placements (`ON DELETE CASCADE`), deleting a node retires its QR codes, and deleting an edge removes it from its closures, while the published plan still has the rack, node or edge. Until the editor of phase 6 there is no draft editing besides manual edits; how the editor handles this is still open (see [roadmap](../roadmap.md#open-questions)).
- **Temporary racks are published.** A rack, also a temporary table, reaches visitors through a publish; its time window then makes it active and inactive without one.
- **Route profiles are published per building.** A profile is tenant-wide, but a change reaches the visitors of a building with the building's next publish, so the validation on publish always ran with the profiles that are served.
- **One draft per building.** The plan tables hold one draft; discarding it (phase 6) means writing the latest published plan back into the tables with the same IDs.
- **Deterministic serialization.** The same data must give the same bytes, or the ETag changes for nothing: volatile rows in a fixed order (by database ID), the published plan in its stored order, and no map with a random order (`serde_json::Map` is sorted as long as the `preserve_order` feature is off). The ETag is computed on the uncompressed body; with compression it must be a weak ETag (`W/"..."`).
- **Cost per request.** Every snapshot request, also one that ends in `304`, assembles and hashes the whole snapshot. For a large catalogue the items and placements are not in the snapshot, so this stays small; a cache of the body and ETag per building is possible later if measurements demand it.
- The snapshot no longer changes only on a publish, so the PWA must not use `plan_version` to decide whether its local copy is current; it uses the ETag.
