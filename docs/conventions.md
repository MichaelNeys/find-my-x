# Conventions

This document defines the code and project conventions for the whole repository: the Rust workspace in [`crates/`](../crates/) (`fmx-core`, `fmx-routing`, `fmx-server`, `fmx-wasm`) and the SvelteKit app in [`frontend/`](../frontend/).

The Rust conventions follow the most widely used Rust standards: the [Rust Style Guide](https://doc.rust-lang.org/style-guide/) (`rustfmt`), the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/) (naming, docs), [RFC 430](https://rust-lang.github.io/rfcs/0430-finalizing-naming-conventions.html) (naming) and [RFC 1574](https://rust-lang.github.io/rfcs/1574-more-api-documentation-conventions.html) (doc sections). The frontend follows the defaults of SvelteKit, Prettier and ESLint as configured in [`frontend/`](../frontend/).

Where this document is stricter than those standards (for example: contracts on **every** Rust function), this document wins.

The key words **MUST**, **MUST NOT**, **SHOULD** and **MAY** are used as in [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119): MUST is a hard rule, SHOULD is the default unless there is a good, documented reason.

## Contents

- [1. General rules](#1-general-rules)
- [2. Function contracts](#2-function-contracts)
- [3. Naming](#3-naming)
- [4. Formatting and layout](#4-formatting-and-layout)
- [5. Comments](#5-comments)
- [6. Types](#6-types)
- [7. Structs and traits](#7-structs-and-traits)
- [8. Error handling](#8-error-handling)
- [9. Logging](#9-logging)
- [10. Imports and modules](#10-imports-and-modules)
- [11. Tests](#11-tests)
- [12. Files and folders](#12-files-and-folders)
- [13. Frontend (SvelteKit)](#13-frontend-sveltekit)
- [14. Git](#14-git)
- [15. Documentation (Markdown)](#15-documentation-markdown)
- [16. Tooling and enforcement](#16-tooling-and-enforcement)
- [17. Checklist before a pull request](#17-checklist-before-a-pull-request)

---

## 1. General rules

- All code, identifiers, comments, doc comments, commit messages and documentation are written in **English**.
- **The glossary is the vocabulary.** Names of concepts come from the "Schema/code" column of the [glossary](glossary.md) and the tables in the [data model](data-model.md), and are the same in every crate, in the database and in the frontend: `Level`, `Rack`, `RackAccess`, `Node`, `Edge`, `RouteProfile`, `Placement`, ... A concept MUST NOT have two names (`Level` in one place and `Floor` or `Storey` in another).
- **Generic names in code, library terms only in the UI** ([ADR 0006](adr/0006-generic-schema-tenant-labels.md)). Code says `item` and `rack`, never `book` or `shelf`; "book" only appears in UI messages.
- **Readable over clever.** Code is read far more often than written. Prefer the obvious solution.
- **One responsibility per function, struct and module.** If a function needs "and" in its summary line, split it.
- **No magic values.** Numbers and strings with a meaning get a named constant (`const MAX_TABLE_ACCESS_POINTS: usize = 4;`, not `4`). Values that an organisation can configure (profile thresholds, penalties, walking speed) are data in the database, not constants in code ([data model](data-model.md#accessibility)).
- **No dead code.** Do not commit commented-out code or unused functions. Git remembers old versions.
- **Leave the formatter in charge.** Formatting discussions are settled by `rustfmt` and Prettier (see [section 16](#16-tooling-and-enforcement)).
- **`core` and `routing` stay pure.** They MUST NOT depend on database, network, file-system or async code, so they keep compiling to WebAssembly ([ADR 0003](adr/0003-rust-backend-wasm-router.md)).

---

## 2. Function contracts

### 2.1 Rules

1. **Every Rust function and method MUST have a contract** in the form of a `///` doc comment. This includes private functions, helpers, `new`, trait implementations, Axum handlers, test functions and `main`.
   - Exception: closures.
   - Trait implementations whose behaviour is fully described by the trait (`impl Display`, `impl From<...>`, `impl PartialEq`) MAY use only a summary line.
2. **The contract describes _what_, not _how_.** It tells the caller what they must provide, what they get back and what can go wrong. Implementation details belong in comments inside the function.
3. **The contract is part of the code.** When the behaviour changes, the contract MUST be updated in the same commit. A wrong contract is worse than none.
4. **Sections are written in a fixed order** (see the table below). A section that does not apply is left out, except for the ones marked _required_.
5. **The summary line**
   - is one line, at most ~80 characters, and ends with a period;
   - uses the third person, descriptive form: "Finds the fastest route to the item." / "Returns the walking cost in seconds.", not "Find the route" or "This function finds...";
   - is followed by a blank line if more sections follow.
6. **Units are always stated** for physical quantities and time (`m`, `s`, `ms`, `degrees`, `%`), unless the unit is already in the name (`width_m`, `cost_s`).
7. **Preconditions and postconditions** are written as a bullet list of checkable statements.
   - **Preconditions** are what the caller must guarantee. Breaking one is a bug in the caller.
   - **Postconditions** are what the function guarantees after it returns normally: the return value, changed state, written rows, published snapshots, ...
   - Leave them out if they say nothing more than the arguments and return sections already do.
8. **Every error that a caller can get MUST be documented** in `# Errors`, and every way a function can panic MUST be documented in `# Panics`.

Exported TypeScript functions in `frontend/src/lib/` get a shorter JSDoc contract, see [section 13](#13-frontend-sveltekit).

#### Section order

| #  | Section            | When                                                          |
| -- | ------------------ | ------------------------------------------------------------- |
| 1  | Summary line       | **Required**, always                                          |
| 2  | Description        | When the summary is not enough                                |
| 3  | `# Arguments`      | **Required** when the function has parameters (except `self`) |
| 4  | `# Returns`        | **Required** when the function returns something (not `()`)   |
| 5  | `# Errors`         | **Required** when it returns `Result`                         |
| 6  | `# Panics`         | **Required** when it can panic                                |
| 7  | `# Safety`         | **Required** for every `unsafe fn`                            |
| 8  | `# Preconditions`  | When the caller must guarantee something                      |
| 9  | `# Postconditions` | When the function changes state or has side effects           |
| 10 | `# Examples`       | SHOULD for public API that is not obvious                     |

### 2.2 Layout

Doc comments use `///` for items and `//!` for files/modules, written in Markdown as rustdoc expects. Every file starts with a `//!` comment that says what the module is for.

- Sections are Markdown headings at level 1: `# Arguments`, `# Errors`, ...
- Arguments and code are written between single backticks: `` `level_id` ``.
- `# Arguments` lists every parameter as `` * `name` - description. ``
- `# Errors` lists every error variant that can be returned and when.
- `# Examples` contains a code block that compiles and runs as a doc test (`cargo test` runs it). Use `no_run` if it needs a database or network, and `ignore` only as a last resort.

The templates below show the layout of a contract. They use the router interface from [routing](routing.md#crate-interface) and are not meant to compile on their own; in the code, every `# Examples` block MUST compile.

Full template:

```rust
/// Finds the cheapest route from the start nodes to any of the goal nodes.
///
/// The goals are the access points of every rack that holds the item; the
/// route ends at the goal with the lowest total cost. Edges with
/// `status = closed` or covered by a closure that is active at `request.at`
/// are skipped.
///
/// # Arguments
///
/// * `graph` - The walking graph of the published plan version.
/// * `request` - The start and goal nodes, the route profile, the closures
///   and the moment the route is walked.
///
/// # Returns
///
/// * [`RouteResult::Found`] with the cheapest route under the profile.
/// * [`RouteResult::Blocked`] with a route that ignores the profile, and the
///   edges that block it, when only such a route exists.
/// * [`RouteResult::Closed`] with the active closures in the way, when only a
///   route through them exists.
/// * [`RouteResult::Unreachable`] when no goal can be reached at all.
///
/// # Panics
///
/// Never panics; unknown nodes give [`RouteResult::Unreachable`].
///
/// # Preconditions
///
/// * `request.starts` and `request.goals` are not empty.
///
/// # Postconditions
///
/// * `graph` is not changed.
/// * A returned route starts at one of `request.starts` and ends at one of
///   `request.goals`.
///
/// # Examples
///
/// ```no_run
/// let result = find_route(&graph, &request);
/// ```
pub fn find_route(graph: &Graph, request: &RouteRequest) -> RouteResult {
```

Minimal contract:

```rust
/// Returns whether the closure is in force at the given time.
///
/// # Arguments
///
/// * `at` - The moment to check, in UTC.
///
/// # Returns
///
/// `true` from `valid_from` up to `valid_to`, `false` otherwise.
pub fn is_active(&self, at: Timestamp) -> bool {
```

**Structs, enums and traits** get a doc comment with a summary. **Every field and every enum variant** gets its own `///` line, stating the unit where relevant. The example is an excerpt of `edge` from the [data model](data-model.md):

```rust
/// A connection between two nodes in the walking graph.
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    /// Unique ID of the edge.
    pub id: EdgeId,
    /// The node the edge starts at.
    pub from_node: NodeId,
    /// The node the edge ends at.
    pub to_node: NodeId,
    /// What kind of connection this is (corridor, step, stairs, ramp, elevator).
    pub kind: EdgeKind,
    /// Walking length in metres, computed from the node coordinates.
    pub length_m: f64,
    /// Number of steps; `0` unless `kind` is `step` or `stairs`.
    pub step_count: u32,
    // ... the other columns of `edge`: width_m, slope_pct, door_type, one_way, ...
}
```

**Trait methods** document the contract in the trait. Implementations only need a summary line unless they add behaviour (for example an extra error case).

---

## 3. Naming

### 3.1 General naming rules

- Names are **descriptive English words**. Avoid abbreviations unless they are better known than the full word (`id`, `api`, `json`, `url`, `qr`, `max`, `min`).
  - Good: `rack_access`, `route_profile`, `step_count`
  - Bad: `ra`, `rp`, `cnt`, `tmp`, `data2`
- Single-letter names are only allowed for loop counters (`i`, `j`) in short loops, coordinates (`x`, `y`) and generic type parameters (`T`).
- **Booleans** read as a yes/no question: `is_active`, `has_elevator`, `can_use_stairs`. Avoid negations (`is_not_valid`). Fields that mirror a data-model column keep the column name (`allow_stairs`, `one_way`): the [data model](data-model.md) names win.
- **Functions are verbs** (`find_route`, `publish_plan`, `load_snapshot`); **types and variables are nouns** (`RouteProfile`, `placement`).
- **Collections are plural**: `edges`, `placements`. A single item is singular: `edge`.
- **Units go in the name** when the type does not carry them, as in the [data model](data-model.md): `width_m`, `elevation_m`, `rotation_deg`, `slope_pct`, `cost_s`, `timeout_ms`. Coordinates `x` and `y` are always metres from the building origin and need no suffix.
- **Same concept, same name** in every crate, in SQL and in the frontend (see [section 1](#1-general-rules)).
- **Acronyms are written as one word** in type names: `QrCode`, `ApiError` (RFC 430).
- Do not use names that shadow standard types or prelude items (`Result`, `Option`, `Box`, `Vec`, `String`).

### 3.2 Rust names (RFC 430, API Guidelines)

| Kind                         | Style                                       | Example                                |
| ---------------------------- | ------------------------------------------- | -------------------------------------- |
| Crate                        | `fmx-` + `kebab-case` in Cargo, `snake_case` in code | `fmx-routing` / `routing`     |
| Module (file)                | `snake_case`                                | `route_profile.rs`, `snapshot.rs`      |
| Struct / enum / trait        | `PascalCase`                                | `RackAccess`, `RouteResult`, `SnapshotError` |
| Enum variant                 | `PascalCase`                                | `EdgeKind::Elevator`                   |
| Function / method            | `snake_case`                                | `find_route`, `access_points`          |
| Variable / parameter / field | `snake_case`                                | `level_id`, `step_count`               |
| Constant / static            | `UPPER_SNAKE_CASE`                          | `MAX_TABLE_ACCESS_POINTS`              |
| Type parameter               | `PascalCase`, short                         | `T`, `K: Ord`                          |
| Lifetime                     | short lowercase                             | `'a`, `'graph`                         |
| Macro                        | `snake_case!`                               | `node_ids!`                            |
| Feature flag                 | `kebab-case`                                | (none yet)                             |
| Binary                       | `kebab-case`                                | `server`, `seed`; planned: `generate`  |
| Unused variable              | leading `_`                                 | `_guard`                               |
| Test module                  | `tests`                                     | `#[cfg(test)] mod tests`               |
| Test function                | `<unit>_<behaviour>`                        | `find_route_avoids_stairs_for_wheelchair` |

Method naming conventions from the API Guidelines:

| Prefix / name        | Meaning                                      | Example                             |
| -------------------- | -------------------------------------------- | ----------------------------------- |
| `new`                | Main constructor                             | `Graph::new()`                      |
| `with_<x>`           | Constructor or builder with an extra setting | `Graph::with_capacity(...)`         |
| `from_<x>`           | Conversion constructor                       | `Graph::from_snapshot(...)`         |
| `as_<x>`             | Cheap borrowed view, no allocation           | `as_str()`                          |
| `to_<x>`             | Expensive conversion, new value              | `to_snapshot()`                     |
| `into_<x>`           | Conversion that consumes `self`              | `into_inner()`                      |
| `is_<x>` / `has_<x>` | Returns `bool`                               | `is_active()`, `has_elevator()`     |
| `try_<x>`            | Fallible version of `<x>`, returns `Result`  | `try_publish()`                     |
| Getter               | **No** `get_` prefix                         | `level()`, not `get_level()`        |
| Setter               | `set_<x>`                                    | `set_status(...)`                   |
| Mutable getter       | `<x>_mut`                                    | `edges_mut()`                       |
| Iterators            | `iter`, `iter_mut`, `into_iter`              | `edges.iter()`                      |

Error types end in `Error` (`SnapshotError`, `ApiError`); their variants do not repeat it (`SnapshotError::UnknownNode`, not `SnapshotError::UnknownNodeError`).

### 3.3 Names outside the code

| Kind                       | Style                              | Example                                     |
| -------------------------- | ---------------------------------- | ------------------------------------------- |
| Markdown doc               | `kebab-case.md`                    | `data-model.md`, `conventions.md`           |
| ADR                        | `<nnnn>-<title>.md`                | `0003-rust-backend-wasm-router.md`          |
| Fixture                    | `kebab-case.json`                  | `test-building.json`, `mezzanine-stairs-only.json` |
| SQL table                  | `snake_case`, singular             | `rack_access`, `route_profile`              |
| SQL column                 | `snake_case`, with unit            | `level_id`, `width_m`, `valid_from`         |
| Migration                  | `sqlx` default: `<timestamp>_<description>.sql` | `20261201120000_create_level.sql` |
| JSON fields (API, snapshot)| `snake_case`, same as the column   | `"step_count": 2`                           |
| Enum values in SQL/JSON    | `snake_case`                       | `"head_rack"`, `"display_case"`             |
| API path                   | `/api/` + lowercase; resources are plural nouns, a computed result is a singular noun after its resource | `/api/buildings/{id}/snapshot`, `/api/buildings/{id}/route` |
| PWA route                  | lowercase, short (not under `/api/`) | `/q/{code}`                               |
| Environment variable       | `UPPER_SNAKE_CASE`, `FMX_` prefix for our own settings; standard names stay as they are | `FMX_<SETTING>` (none yet), `PORT`, `RUST_LOG`, `DATABASE_URL` |
| Git branch                 | see [14.1](#141-branches)          | `feature/phase-2/router-implementation`     |

---

## 4. Formatting and layout

Formatting is done by `rustfmt` and Prettier, not by hand. Code that is not formatted does not get merged. Rust rules are below; frontend rules are in [section 13](#13-frontend-sveltekit).

| Rule            | Value                                    |
| --------------- | ---------------------------------------- |
| Indentation     | 4 spaces, no tabs                        |
| Max line length | 100 characters (code, comments and docs) |
| Quotes          | Double quotes `"`                        |
| Trailing commas | Yes (rustfmt default)                    |
| Blank lines     | 1 between items                          |
| File end        | Exactly one newline                      |
| Encoding        | UTF-8                                    |
| Line endings    | LF                                       |

### 4.1 Order inside a file

1. File doc comment (`//!`)
2. Crate/module attributes (`#![warn(...)]`)
3. `mod` declarations
4. `use` statements ([section 10](#10-imports-and-modules))
5. Constants and statics
6. Types (structs, enums, traits), each followed by its `impl` blocks
7. Free functions
8. `#[cfg(test)] mod tests` at the bottom

Order inside an `impl` block: constructors (`new`, `with_*`, `from_*`), getters, public methods, private methods. Trait `impl`s come after the inherent `impl`.

### 4.2 Size

- A function SHOULD fit on one screen (about 40 lines without the contract). Longer functions are split into well-named helpers.
- A function SHOULD have at most 5 parameters. Group related ones in a struct (`Point { level_id, x, y }` instead of three loose values).
- Nesting SHOULD be at most 3 levels deep. Use early returns (`return`, `?`, `continue`) instead of deep `if`/`else`.
- A file SHOULD stay under about 500 lines. Larger files are split into modules.

---

## 5. Comments

- **Contracts say what, comments say why.** Do not repeat in a comment what the code already says clearly.

  ```rust
  // Bad: divide the distance by the speed.
  let heuristic_s = distance_m / max_walking_speed_m_s;

  // Good: dividing by the highest walking speed of any profile means the
  // heuristic never overestimates, so A* still finds the cheapest route.
  let heuristic_s = distance_m / max_walking_speed_m_s;
  ```

- Comments are full English sentences with a capital letter and a period, on their own line above the code they explain.
- Inline comments (after code on the same line) are only for very short notes.
- Use `//` for normal comments, never `/* */` blocks. `///` and `//!` are only for documentation.
- **TODOs** have a fixed form and, when there is one, a GitHub issue:

  ```rust
  // TODO: cache the snapshot body and ETag per building if measurements demand it (#42).
  ```

  Other allowed tags: `FIXME:` for known bugs, `NOTE:` for important context.
- References to design documents use a relative link or the ADR number: `// See ADR 0002: geometry is not used for routing.`

---

## 6. Types

- Make invalid states unrepresentable: use `enum`s and `Option` instead of flags and magic values (`EdgeKind::Stairs`, not `kind: u8`).
- Use `Option<T>` for "may be missing" (`aisle_id` of a free-standing table, `valid_to` of a permanent placement), never sentinel values like `-1`, `0` or `""`.
- An outcome that is a normal part of the domain is an enum variant, not an error: "no accessible route" is `RouteResult::Blocked`, not an `Err`.
- Derive common traits where they make sense, in this order: `Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default`, then `Serialize, Deserialize`. Every public type implements `Debug`.
- Prefer borrowing (`&str`, `&[T]`) in parameters over owned types (`String`, `Vec<T>`) unless the function needs ownership.
- Use the **newtype pattern** for IDs and other values of the same primitive type that are easy to mix up (`struct NodeId(i64)`, `struct LevelId(i64)`), so a rack ID can never be passed where a node ID is expected.
- Floor ordinals are decimal (`3.5` for a mezzanine); never compare them with `==` on a raw `f64`. Wrap them in a type with a defined ordering and equality.
- Use `std::path::Path`/`PathBuf` for paths, never `&str`/`String`.
- Points in time are stored and exchanged in UTC, as ISO 8601 text (`2026-11-29T14:00:00Z`); they are converted to local time, with the building's timezone, only in the UI ([data model](data-model.md#time)). Durations use `std::time::Duration`, or a name with a unit (`cost_s`) for routing costs.
- **`core` and `routing` never read the clock.** The caller passes the moment as an argument (`at: Timestamp`, as in `RouteRequest`). This keeps them testable, and `std::time::SystemTime::now()` panics on `wasm32-unknown-unknown`.
- `unsafe` is not allowed, unless it is unavoidable, documented with `# Safety` and a `// SAFETY:` comment at the `unsafe` block, and the reason is recorded in the pull request.

---

## 7. Structs and traits

Rust has no classes and no inheritance; structs, `impl` blocks and traits are used instead. This section fixes **one** way to write them, so the code stays easy to trace back to the [data model](data-model.md) and the [architecture](architecture.md).

### 7.1 Rules

- **Every table in the data model and every concept in the glossary that the code uses MUST have a type with the same name** (`rack_access` → `RackAccess`, `route_profile` → `RouteProfile`). A new concept that the code needs SHOULD be added to the glossary.
- **Encapsulation:** fields are private and are read and changed through methods when the type has rules to protect (a `Graph` whose edges must point to existing nodes). Plain value types without rules (`Point`, `Edge` as read from a snapshot) MAY have `pub` fields.
- **No inheritance tricks:** do not imitate inheritance with `Deref`, macros or a "base struct" that is copied into every type. Shared behaviour goes into a trait (default methods); shared data goes into a struct that is used as a field (composition).
- **One concrete type until there is a second implementation.** The router works on one in-memory `Graph`, built from the snapshot on the server and in the PWA alike ([ADR 0004](adr/0004-offline-snapshot.md)). Introduce a trait only when a second real implementation appears, and record it in the design document it belongs to ([routing](routing.md) for the graph).
- **Static dispatch by default:** when a trait is used, prefer generics (`fn shortest<T: Ord>(items: &[T])`). Use `Box<dyn Trait>` only when the concrete type is chosen at runtime.
- **Free functions** are only for small helpers that belong to no type, and for Axum handlers. If a free function mainly works on one type, make it a method of that type.
- **Axum handlers stay thin:** they parse the request, call a method on a domain or service type, and turn the result into a response. Business rules do not live in handlers.

### 7.2 Example

A `Graph` has rules to protect (every edge points to existing nodes), so its fields are private and it is built and read through methods:

```rust
/// The walking graph of one published plan version, held in memory.
pub struct Graph {
    /// The nodes, by ID.
    nodes: HashMap<NodeId, Node>,
    /// The outgoing edges of every node.
    edges_from: HashMap<NodeId, Vec<Edge>>,
}

impl Graph {
    /// Builds the graph from a published snapshot.
    ///
    /// # Arguments
    ///
    /// * `snapshot` - The snapshot of one building.
    ///
    /// # Returns
    ///
    /// The graph with every node and edge of the snapshot.
    ///
    /// # Errors
    ///
    /// * [`SnapshotError::UnknownNode`] if an edge points to a node that is
    ///   not in the snapshot.
    pub fn from_snapshot(snapshot: &Snapshot) -> Result<Self, SnapshotError> {
        // ...
    }

    /// Returns the edges that start at a node.
    ///
    /// # Arguments
    ///
    /// * `node` - The node to look up.
    ///
    /// # Returns
    ///
    /// The outgoing edges; empty when `node` has none or does not exist.
    pub fn edges_from(&self, node: NodeId) -> &[Edge] {
        // ...
    }
}
```

---

## 8. Error handling

- Functions that can fail return `Result<T, E>`. Use the `?` operator to pass errors up.
- Each module or crate defines its own error enum (`SnapshotError`, `ApiError`) that implements `std::error::Error` and `Display`, using the `thiserror` crate.
- In binaries (`server`, `seed`, and the planned `generate`), errors at the top level MAY be collected with `anyhow`; library crates (`core`, `routing`) and module APIs MUST use concrete error types.
- **The server turns errors into HTTP responses.** It has one error type that implements Axum's `IntoResponse` and maps each case to a status code (`404` for an unknown building, `422` for an invalid plan, `500` for a database failure). Internal details (SQL errors, file paths) are logged, never sent to the client.
- **In `wasm`,** errors cross the boundary as a `JsError` with a readable message; the PWA shows a message key, not the raw text.
- Handle errors at the level where you can do something useful with them. Do not discard a `Result` with `let _ =` or `.ok()` only to ignore it.
- Error messages include the relevant value: `"unknown rack {code:?} on level {level_id}"`.
- **No panics in normal operation.** A bad request or a broken fixture must give an error, not crash the server or the Web Worker.
  - `unwrap()` and `expect()` are not allowed in non-test code, unless the value can logically never fail. In that case use `expect("reason why this cannot fail")`, never `unwrap()`.
  - No indexing that can go out of bounds on data from outside (requests, the database, snapshots, fixtures); use `.get()`.
  - `panic!`, `todo!` and `unimplemented!` are not allowed on `main`.
- `assert!` is only for tests and internal invariants, never for validating user input, requests or files.
- Error messages start with a lowercase letter and have no trailing period (Rust convention): `"edge 42 points to unknown node 7"`.

---

## 9. Logging

- The server and the binaries use the `tracing` crate, set up with `tracing-subscriber` and filtered with `RUST_LOG`. **No `println!`/`eprintln!` for diagnostics**; they are only for real program output (for example the planned `generate` binary writing JSON to stdout).
- `core` and `routing` do not log; they return results and errors, and the caller decides what to log.
- Use the levels consistently:

  | Level   | Use for                                     | Example                                  |
  | ------- | ------------------------------------------- | ---------------------------------------- |
  | `error` | Something failed and needs attention        | Database cannot be opened                |
  | `warn`  | Something unexpected, the program continues | Request for an unknown QR code           |
  | `info`  | Important normal events                     | Server started, plan version published   |
  | `debug` | Details for developers                      | Number of nodes expanded by A\*          |

- Log messages use format arguments or fields: `info!(building_id, version, "published plan")`.
- Never log secrets or personal data.
- In the frontend, `console.log` is not committed; use `console.error` only for errors that are also shown to the user.

---

## 10. Imports and modules

- `use` statements are grouped in this order, separated by a blank line (`rustfmt` sorts within groups):
  1. `std`, `core`, `alloc`
  2. External crates
  3. Our own crates (`core_types::...`, `routing::...`)
  4. Current crate (`crate::...`, `super::...`)
- `fmx-core` is imported as `core_types`, because `core` is Rust's built-in library ([development](development.md#crate-names)).
- No glob imports (`use foo::*`), except `use super::*` in test modules and preludes (`wasm_bindgen::prelude::*`).
- Import types directly (`use core_types::edge::Edge`); import the parent module for functions (`use std::fs; fs::read(...)`).
- Visibility is as small as possible: private by default, `pub(crate)` for crate-internal use, `pub` only for the real API.
- **Crate dependencies only go one way:** `routing -> core`, `server -> core, routing`, `wasm -> core, routing`. Types shared by the server and the PWA live in `core`, never copied.

---

## 11. Tests

- Every new feature or bug fix comes with tests. A bug fix gets a test that fails without the fix; a router bug always does.
- Tests follow the **Arrange – Act – Assert** structure, with a blank line between the three parts.
- One behaviour per test. The test name says the unit and the expected behaviour (see [3.2](#32-rust-names-rfc-430-api-guidelines)).
- Tests have a contract too ([2.1](#21-rules)): a summary line that states what is checked. Arguments, returns and errors are not needed.
- `unwrap()` and `expect()` are allowed in tests; the test module allows them with `#[allow(clippy::unwrap_used)]` ([section 16](#16-tooling-and-enforcement)).
- Tests do not depend on each other, on the order in which they run or on the network. Server tests use an in-memory SQLite database or a temporary file, never `data/`.
- Unit tests live in a `#[cfg(test)] mod tests` at the bottom of the file; integration tests live in the crate's `tests/` folder.
- Router tests run without a database. A unit test of a single rule MAY build a small snapshot or graph in the test code. A whole-building case reads the buildings in [`fixtures/`](../fixtures/) directly, or a variant of one changed in memory ([development](development.md#test-data)).
- `proptest` regression files (`crates/routing/tests/*.proptest-regressions`) are committed.

```rust
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Checks that the wheelchair profile never routes over stairs.
    #[test]
    fn find_route_avoids_stairs_for_wheelchair() {
        let fixture = Fixture::load("test-building.json").unwrap();
        let request = fixture.route_request("entrance", "K01", "wheelchair");

        let result = find_route(fixture.graph(), &request);

        let RouteResult::Found(route) = result else {
            panic!("expected a route, got {result:?}");
        };
        assert!(route.edges().iter().all(|edge| edge.kind != EdgeKind::Stairs));
    }
}
```

The route profile comes from the fixture, like the rest of the building, so tests use the same thresholds as the seeded database.

---

## 12. Files and folders

- One main type per file, named after the file (`route_profile.rs` → `RouteProfile`, `snapshot.rs` → `Snapshot`). Small helper types that only serve that type MAY live in the same file.
- The workspace has four crates in [`crates/`](../crates/): `core`, `routing`, `server` (a library target `server` with the modules `database` and `seed`, the binaries `server` and `seed`, and later `generate`) and `wasm`. They are members of one Cargo workspace at the repository root, with one `Cargo.lock`. Shared dependency versions go in `[workspace.dependencies]`.
- `cargo` commands are run at the repository root, inside the development container (`docker compose run --rm backend cargo ...`, see [development](development.md#common-commands)).
- SQL migrations live in `crates/server/migrations/`; the `.sqlx/` query cache is committed ([development](development.md#continuous-integration)).
- Folders are named in `snake_case` (Rust modules) or `kebab-case` (crates, docs, fixtures, frontend routes).
- Generated files (`target/`, `data/`, `fixtures/generated/`, `frontend/src/lib/wasm/`, `frontend/src/lib/paraglide/`) are in `.gitignore` and never committed.

---

## 13. Frontend (SvelteKit)

### 13.1 Formatting and linting

Prettier ([`frontend/prettier.config.js`](../frontend/prettier.config.js)) and ESLint ([`frontend/eslint.config.js`](../frontend/eslint.config.js)) are in charge:

| Rule            | Value                                                |
| --------------- | ---------------------------------------------------- |
| Indentation     | Tabs                                                 |
| Max line length | 100 characters                                       |
| Quotes          | Single quotes `'`                                    |
| Trailing commas | None                                                 |
| Tailwind classes| Sorted by `prettier-plugin-tailwindcss`              |

### 13.2 Rules

- **TypeScript everywhere**, in strict mode. Every `<script>` block uses `lang="ts"`. No `any`; use `unknown` and narrow it.
- **Svelte 5 runes** (`$state`, `$derived`, `$props`, `$effect`); no legacy `export let` or `$:`.
- **No hard-coded UI text.** Every string the user sees comes from a Paraglide message in [`frontend/messages/`](../frontend/messages/) (`m.app_title()`). Message keys are `snake_case` and grouped by screen with a prefix (`route_step_turn_left`, `admin_rack_code_label`).
- **Library terms only here.** Messages may say "book" and "shelf"; variables and types use the generic names from the glossary (`item`, `rack`).
- Shared code lives in `src/lib/` and is imported through the `#lib` alias (`import { m } from '#lib/paraglide/messages.js'`).
- **API and snapshot types are generated** by `ts-rs` from the Rust types in `core` ([ADR 0003](adr/0003-rust-backend-wasm-router.md)). They are never written or edited by hand, and they keep the `snake_case` field names of the JSON.
- The router runs in a Web Worker through the `wasm` package; components do not call it directly.
- Styling uses Tailwind classes; a `<style>` block only for what Tailwind cannot express (for example SVG details).

### 13.3 Names

| Kind                   | Style                         | Example                          |
| ---------------------- | ----------------------------- | -------------------------------- |
| Component              | `PascalCase.svelte`           | `FloorMap.svelte`, `RouteSteps.svelte` |
| Route folder           | `kebab-case` (SvelteKit)      | `src/routes/admin/route-profiles/` |
| Module (`.ts`)         | `kebab-case.ts`               | `snapshot-store.ts`              |
| Variable / function    | `camelCase`                   | `currentLevel`, `loadSnapshot`   |
| Type / interface       | `PascalCase`                  | `RouteStep`, `Snapshot`          |
| Constant               | `UPPER_SNAKE_CASE`            | `SNAPSHOT_DB_NAME`               |
| Test file              | next to the code, `.test.ts`  | `snapshot-store.test.ts`         |

### 13.4 Contracts and tests

- Exported functions in `src/lib/` get a JSDoc comment with a summary line in the same style as [2.1](#21-rules), plus `@param`, `@returns` and `@throws` where they apply.
- Logic that is not markup (snapshot storage, route formatting, API calls) lives in `.ts` modules and gets Vitest tests (`npm test`).

---

## 14. Git

### 14.1 Branches

- `main` is always working and is only changed through pull requests.
- Branch names have the form `<type>/<context>/<short-description>`, every segment in `kebab-case`:
  - `<type>`: one of the prefixes in the table below.
  - `<context>`: the [roadmap](roadmap.md) phase (`phase-1`, `phase-2`, ...) when the work belongs to one; otherwise a short name for the area the work touches (`documentation`, `ci`, `frontend`, `docker`, ...); for `docs/` branches the area the documentation is about (`routing`, `data-model`, `conventions`, ...), never `documentation`, because the type already says so.
  - `<short-description>`: a few words on what the branch does.

  | Type        | Use                             | Example                                      |
  | ----------- | ------------------------------- | -------------------------------------------- |
  | `feature/`  | New functionality               | `feature/phase-2/router-implementation`      |
  | `fix/`      | Bug fix                         | `fix/phase-1/mezzanine-ordinal`              |
  | `docs/`     | Documentation only              | `docs/routing/heuristic`                     |
  | `refactor/` | Restructuring, no new behaviour | `refactor/routing/graph-loading`             |
  | `test/`     | Tests only                      | `test/phase-2/router-fixtures`               |
  | `chore/`    | Build, dependencies, CI, config | `chore/documentation/branch-name-convention` |

### 14.2 Commits

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/):

```
<type>(<scope>): <summary>

<optional body: what and why, wrapped at 72 characters>

<optional footer: Refs #12>
```

- **type**: `feat`, `fix`, `docs`, `refactor`, `test`, `chore` (build, dependencies, config), `ci`, `style` (formatting only).
- **scope** (optional): the part of the system: `core`, `routing`, `server`, `wasm`, `frontend`, `docker`, `ci`, `docs`.
- **summary**: imperative mood ("add", not "added" or "adds"), lowercase, no period, at most 72 characters.

Examples:

```
feat(routing): add wheelchair route profile
fix(frontend): keep the map centred after a level change
chore(docker): cache the cargo registry per service
docs: add code conventions
```

- One logical change per commit. Formatting changes go in their own `style` commit.

### 14.3 Pull requests

- Every change to `main` goes through a pull request, so CI runs on it first.
- The title follows the commit format. The description says what changed, why and how it was tested, and links the roadmap phase or issue.
- Before merging, go through the [checklist](#17-checklist-before-a-pull-request) yourself.
- All CI checks (format, lint, type check, tests, build) must pass before merging.

---

## 15. Documentation (Markdown)

- Docs live in [`docs/`](.) and are written in Markdown, in English.
- Every new document is linked from the documentation table in the [README](../README.md).
- One `#` title per document, matching the file name. Sections use `##`, sub-sections `###`.
- Use relative links between documents (`[data model](data-model.md)`).
- Diagrams are written as code (Mermaid) inside the Markdown file, so GitHub renders them.
- Architecture decisions are recorded as ADRs in [`docs/adr/`](adr/README.md), using the template in that README. A material design change gets an ADR, and the documents it affects are updated in the same pull request.
- Use of AI is recorded in [`ai-usage.md`](ai-usage.md), in the table of the current phase.

---

## 16. Tooling and enforcement

These tools enforce most of the conventions above. Run them before every commit (inside the containers, see [development](development.md#common-commands)); CI runs them on every pull request.

| Check            | Command / lint                                                                    |
| ---------------- | --------------------------------------------------------------------------------- |
| Rust formatting  | `cargo fmt --all`                                                                 |
| Rust linting     | `cargo clippy --workspace --all-targets -- -D warnings`                           |
| Rust tests       | `cargo test --workspace` (includes doc tests)                                     |
| WebAssembly      | `wasm-pack build crates/wasm --target web`                                        |
| Docs / contracts | `missing_docs`, `clippy::missing_docs_in_private_items`, `clippy::missing_errors_doc`, `clippy::missing_panics_doc` |
| Frontend format and lint | `npm run lint` (fix with `npm run format`)                                |
| Frontend types   | `npm run check`                                                                   |
| Frontend tests   | `npm test`                                                                        |

Every crate root (`lib.rs` / `main.rs`) MUST start with these lints, after the file doc comment:

```rust
#![warn(missing_docs)]
#![warn(clippy::missing_docs_in_private_items)]
#![warn(clippy::missing_errors_doc)]
#![warn(clippy::missing_panics_doc)]
#![warn(clippy::unwrap_used)]
#![deny(unsafe_code)]
```

Because CI runs `clippy` with `-D warnings`, these warnings fail the build. Test modules allow `unwrap()` with `#[allow(clippy::unwrap_used)]` on `mod tests`.

And a `rustfmt.toml` at the repository root. `max_width = 100` is the `rustfmt` default, but stating it keeps the limit visible:

```toml
edition = "2024"
max_width = 100
```

**What tools cannot check** (and you must, before merging): correct units, whether preconditions/postconditions are complete, whether the contract still matches the code, and whether names match the glossary.

---

## 17. Checklist before a pull request

- [ ] Every Rust function has a contract with all required sections, in the right order.
- [ ] Every error is documented in `# Errors`, every panic in `# Panics`.
- [ ] Units are in the names or in the contract.
- [ ] Names follow [section 3](#3-naming) and use the glossary vocabulary; no library terms outside UI messages.
- [ ] `core` and `routing` have no I/O, database or async dependencies.
- [ ] No `println!` or `console.log` for diagnostics, no commented-out code.
- [ ] No `unwrap()` outside tests.
- [ ] No hard-coded UI text; new strings are Paraglide messages.
- [ ] `cargo fmt`, `cargo clippy`, `cargo test`, `npm run lint`, `npm run check` and `npm test` pass.
- [ ] Tests added for the new behaviour or the bug fix.
- [ ] Docs, ADRs and the README updated if the behaviour or structure changed.
- [ ] AI usage is logged in [`ai-usage.md`](ai-usage.md).
- [ ] Commit messages follow Conventional Commits.
