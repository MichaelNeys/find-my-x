# 0009. Time in the router: closures and temporary placements

- Status: accepted
- Date: 2026-12-05

## Context

Issue #12 makes the router of phase 2 take time into account: closures that are active when the route is walked, and temporary placements and racks (tables, displays) that override the permanent ones while they last. The design left several points open:

- whether `valid_to` itself still counts as inside a time window, and what a window with only one bound means;
- whether closures belong to the router's `Graph`, which is built once per published snapshot, or to each request;
- what a closure with only a polygon and no edges blocks before the editor can flag the edges it intersects;
- what the visitor is told when the only route runs through a closure: the profile fallback (`Blocked`) still applies closures, so such a route ended as `Unreachable`, without a reason;
- whether one active temporary placement replaces all permanent placements of an item or only one of them, and what happens when the temporary rack itself is not active;
- whether the router narrows the edges a temporary table touches, as the [data model](../data-model.md#racks-head-racks-and-tables) said;
- what a manual entry with an unknown rack code gives.

## Decision

1. **Half-open time windows.** A closure, placement or rack is active when `valid_from <= at < valid_to`. A placement or rack may have only one bound; the missing side is open (only `valid_from`: active from then on; only `valid_to`: active until then). With at least one bound it is temporary, also for the replace rule in point 5; with neither it is permanent and always active. `at` is UTC and passed by the caller; `routing` never reads the clock.
2. **Closures come with the request.** `RouteRequest` gets `closures: &[Closure]`; the router uses the ones active at `at` and skips every edge they list. Closures change without a publish, so they are not part of the `Graph`.
3. **A closure with only a polygon blocks nothing** until the publish step of phase 6 flags the edges its polygon intersects. *(Amended: the edges are flagged when the closure is saved, in phase 7; see [Amendments](#amendments).)*
4. **New result `RouteResult::Closed { closures }`.** After the normal search (`Found`) and the profile fallback (`Blocked`), a third search ignores the profile's exclusions and the active closures; `status = closed` still applies. A path gives `Closed` with the active closures whose edges it passes, in walking order, each once. `Closed` gives the reason, not a route. Otherwise the result is `Unreachable`.
5. **Goals from the catalogue:** `goals_for_item(snapshot, item, at)` in `routing`, a pure function on the `Snapshot`. Active temporary placements on active racks replace all permanent placements of the item; otherwise the permanent placements apply. A rack outside its own window is never a goal. Copies in several racks join one goal set; the goals are the `rack_access` nodes.
6. **A temporary table does not change edge widths in the router.** The editor (phase 5) warns before the table goes live when less than the minimum width remains. *(Amended: the warning belongs to the validation layer of phase 6; see [Amendments](#amendments).)*
7. **Start from a manual entry:** `starts_for_rack(snapshot, level, code, at)` returns the rack's access nodes. It removes all whitespace from `code` and compares case-insensitively, both in the ASCII sense only (like SQLite `COLLATE NOCASE`, so the database and the router agree); stored rack codes keep the case they were entered in, contain no whitespace and are unique per level regardless of case. An unknown code, or a temporary rack outside its window, gives `StartError::UnknownRack { level, code }`, never a panic.

The full rules are in [routing](../routing.md#closures-and-temporary-obstacles).

## Alternatives considered

| Option | Why not |
| --- | --- |
| Closed windows (`at <= valid_to`) | Two consecutive windows would overlap at the boundary moment; half-open windows tile without gaps or overlap |
| A window with only one bound counts as permanent, or as invalid | Permanent would silently ignore the bound the administrator entered; invalid would forbid an open-ended display ("from Monday on") that the schema already allows |
| Closures inside the `Graph` | The graph would have to be rebuilt for every closure change and every moment, while it is meant to be built once per published snapshot |
| A route through the closure as fallback, like `Blocked` | The visitor cannot walk through works or an exhibition; the useful answer is why, and until when |
| `Unreachable` when only a closure is in the way | The visitor gets no reason, while the router knows it |
| A temporary placement replaces only one permanent placement | Placements have no link between a temporary and a permanent one, so it is unclear which one; while the books are on the display, the regular rack is not where to send the visitor |
| The router narrows edges under an active table | Needs the table's geometry in the router (which only uses the graph, [ADR 0002](0002-separate-topology-and-geometry.md)) and a rule for how much width a table takes; the editor already knows both |

## Consequences

- `RouteRequest`, `RouteResult` and the public API of `routing` change; the WebAssembly binding, and later the API and the PWA, must handle `Closed` and `StartError`.
- A search that ends in `Unreachable` can now run three times; with a few thousand nodes this does not matter.
- Until phase 5, a temporary table in a narrow aisle does not keep a wheelchair route away from it; an administrator who needs that adds a closure for the same window. *(Amended: until phase 6.)*
- Until phase 6, a closure must list its edges to have any effect. *(Amended: until phase 7.)*

## Amendments

- 2026-12-06 (approved by Michael Neys, `/pre-pr` review of issue #12):
  - **Point 3:** closures are never published; they take effect at once ([changes](../changes-and-scaling.md)). So the edges a closure polygon intersects are flagged as its `closure_edge` rows when the closure is saved, in phase 7 ("Closures and exhibitions with a time window"), not on publish in phase 6. Until phase 7, a closure must list its edges to have any effect.
  - **Point 6:** the warning that an active temporary table leaves less than the minimum width belongs to the validation layer of phase 6, as in the [editor](../editor.md#features) and the [roadmap](../roadmap.md). Until phase 6, an administrator who needs to keep a wheelchair route away from such a table adds a closure for the same window.
- 2026-12-07 (approved by Michael Neys, phase 3 API):
  - **Point 5:** the rule now lives in `racks_for_item(snapshot, item, at)` in `routing`, which returns the racks that hold the item at `at`. `goals_for_item` returns the `rack_access` nodes of those racks, and the server's item search uses `racks_for_item` too, so both follow one rule. The rule itself is unchanged.
