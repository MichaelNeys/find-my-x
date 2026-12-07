//! Loading a building from a fixture into the database, for the demo tenant.
//!
//! A fixture is a [`Snapshot`] in JSON (`docs/development.md`, "Test data").
//! Its objects refer to each other by key; loading it maps every key to the
//! database ID of the new row (`docs/architecture.md`, "Snapshot format").

mod content;
mod floor_plan;
mod graph;
mod ids;
mod organisation;
mod publish;

use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::Serialize;
use sqlx::SqlitePool;

use core_types::{Snapshot, SnapshotError};

use self::ids::Ids;

/// Name of the tenant that owns every seeded building.
pub const DEMO_TENANT_NAME: &str = "Demo library";

/// Errors that can occur while loading a fixture into the database.
#[derive(Debug, thiserror::Error)]
pub enum SeedError {
    /// The fixture file could not be read.
    #[error("cannot read {}", path.display())]
    Read {
        /// The file that could not be read.
        path: PathBuf,
        /// The file-system error.
        #[source]
        source: io::Error,
    },
    /// The fixture is not a valid snapshot.
    #[error("invalid fixture: {0}")]
    Snapshot(#[from] SnapshotError),
    /// The demo tenant already has a building with this name.
    #[error("building {name:?} already exists in the demo tenant")]
    BuildingExists {
        /// The name of the building.
        name: String,
    },
    /// One object of the snapshot cannot be stored because of its keys: a
    /// key it refers to does not resolve, or another object has its key.
    /// The database was not asked; the fixture is wrong.
    #[error("{owner}: {reason}")]
    Unresolved {
        /// The object with the bad key, named as in [`SeedError::Rejected`].
        owner: String,
        /// What is wrong, such as `refers to unknown node "nowhere"`.
        reason: String,
    },
    /// The database refused one object of the snapshot. The source is always
    /// the error the database returned, never one made up by `seed`.
    #[error("the database rejected {owner}")]
    Rejected {
        /// The object that was refused: its kind and its quoted key
        /// (`{kind} {key:?}`), such as `level "floor-4-copy"` or
        /// `edge "stairs-2-3"`; for objects without a key, its kind and
        /// position in the snapshot, such as `wall 0`.
        owner: String,
        /// The error of the database, such as a broken `CHECK` or `UNIQUE`.
        #[source]
        source: sqlx::Error,
    },
    /// Any other database failure, such as a lost connection.
    #[error("database error")]
    Database(#[source] sqlx::Error),
}

/// Loads one building into the database, for the demo tenant.
///
/// Every object of the snapshot becomes one row (a closure also gets one
/// `closure_edge` row per edge it blocks); every key is replaced by the
/// database ID of the row it refers to, and `edge.length_m` is computed with
/// [`Snapshot::edge_length_m`].
///
/// # Arguments
///
/// * `pool` - The migrated database.
/// * `snapshot` - The building to load.
///
/// # Returns
///
/// The database ID of the new building.
///
/// # Errors
///
/// * [`SeedError::BuildingExists`] if the demo tenant already has a building
///   with the name of `snapshot.building`.
/// * [`SeedError::Unresolved`] if a key of the snapshot does not resolve or
///   two objects of one kind share a key, naming the object.
/// * [`SeedError::Rejected`] if the schema refuses an object of the snapshot,
///   naming that object; also for the published revision, naming the
///   building, such as for a `plan_version` of 0.
/// * [`SeedError::Snapshot`] if the published plan breaks a rule of
///   [`Snapshot::validate`].
/// * [`SeedError::Database`] if the database fails for another reason.
///
/// # Preconditions
///
/// * `pool` points to a database with every migration applied
///   ([`crate::database::connect`]).
/// * `snapshot` does not have to be checked: this function does not call
///   [`Snapshot::validate`] on it, so the schema is the last line of defence;
///   only the published plan built from the stored rows is validated. A key
///   that does not resolve is reported as [`SeedError::Unresolved`].
///
/// # Postconditions
///
/// * On success, in one transaction:
///   * the tenant [`DEMO_TENANT_NAME`] exists; it is created when missing and
///     reused when present;
///   * every route profile of the snapshot exists for that tenant; a profile
///     whose name the tenant already has is kept as it is, not duplicated or
///     overwritten;
///   * the building and every object of the snapshot are stored, the building
///     and the items owned by the demo tenant;
///   * the building keeps the `plan_version` of the snapshot;
///   * the building has one `plan_revision`: `status = published`, `version`
///     the `plan_version` of the snapshot, `author` `seed`, and `plan` the
///     plan part of the stored building as a [`Snapshot`] in JSON, with
///     database IDs as keys and empty `qr_codes`, `items`, `placements` and
///     `closures` (ADR 0010).
/// * On error, the database is unchanged: not even the tenant is created.
pub async fn seed_snapshot(pool: &SqlitePool, snapshot: &Snapshot) -> Result<i64, SeedError> {
    // Every row goes through this transaction; returning early drops it, which
    // rolls back everything written so far.
    let mut transaction = pool.begin().await.map_err(SeedError::Database)?;

    let tenant_id = organisation::find_or_create_demo_tenant(&mut transaction).await?;
    let building_id =
        organisation::insert_building(&mut transaction, tenant_id, &snapshot.building).await?;
    let mut ids = Ids::new();
    floor_plan::insert_floor_plan(&mut transaction, building_id, snapshot, &mut ids).await?;
    graph::insert_graph(&mut transaction, building_id, snapshot, &mut ids).await?;
    content::insert_content(&mut transaction, tenant_id, building_id, snapshot, &mut ids).await?;
    organisation::insert_route_profiles(&mut transaction, tenant_id, &snapshot.route_profiles)
        .await?;
    publish::insert_published_plan(&mut transaction, tenant_id, building_id, snapshot, &ids)
        .await?;

    transaction.commit().await.map_err(SeedError::Database)?;
    Ok(building_id)
}

/// Reads a fixture file and loads its building into the database.
///
/// # Arguments
///
/// * `pool` - The migrated database.
/// * `path` - The fixture, a snapshot in JSON such as
///   `fixtures/test-building.json`.
///
/// # Returns
///
/// The database ID of the new building.
///
/// # Errors
///
/// * [`SeedError::Read`] if the file cannot be read.
/// * [`SeedError::Snapshot`] if the file is not a valid snapshot, as decided
///   by [`Snapshot::from_json`].
/// * Any error of [`seed_snapshot`].
///
/// # Preconditions
///
/// * `pool` points to a database with every migration applied.
///
/// # Postconditions
///
/// * As for [`seed_snapshot`]; on any error the database is unchanged.
pub async fn seed_file(pool: &SqlitePool, path: &Path) -> Result<i64, SeedError> {
    let json = fs::read_to_string(path).map_err(|source| SeedError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let snapshot = Snapshot::from_json(&json)?;
    seed_snapshot(pool, &snapshot).await
}

/// Turns the error of an insert into the error of the seed.
///
/// # Arguments
///
/// * `owner` - The object that was inserted: its kind and quoted key, such as
///   `level "floor-2"`.
/// * `source` - The error of the insert.
///
/// # Returns
///
/// [`SeedError::Rejected`] naming `owner` when the database refused the row,
/// [`SeedError::Database`] for any other failure.
fn rejected(owner: String, source: sqlx::Error) -> SeedError {
    match source {
        sqlx::Error::Database(_) => SeedError::Rejected { owner, source },
        other => SeedError::Database(other),
    }
}

/// Writes a value as JSON text, for a JSON column such as `level.outline`.
///
/// # Arguments
///
/// * `value` - The value, such as the points of an outline.
///
/// # Returns
///
/// The JSON text.
///
/// # Panics
///
/// Never panics for the snapshot types it is used with: points, vertices and
/// maps of JSON values always serialize.
fn to_json<T: Serialize + ?Sized>(value: &T) -> String {
    serde_json::to_string(value).expect("snapshot values always serialize to JSON")
}

/// Returns the text of an enum value, for an enum column such as `edge.kind`.
///
/// The `snake_case` values of the schema are the serde names of the enums of
/// `core`, so they are taken from there instead of being listed twice.
///
/// # Arguments
///
/// * `value` - A value of an enum of `core`, such as `EdgeKind::Corridor`.
///
/// # Returns
///
/// The text, such as `corridor`; for a value that is not a plain enum value,
/// its JSON, which the `CHECK` of the column then refuses.
///
/// # Panics
///
/// Never panics for the enums of `core` it is used with: a unit enum value
/// always serializes.
fn to_text<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value).expect("an enum value of core always serializes") {
        serde_json::Value::String(text) => text,
        other => other.to_string(),
    }
}
