//! Helpers shared by the `seed` integration tests: a fresh database, the test
//! building and variants of it, row counts and temporary files.

use std::path::PathBuf;
use std::{env, fs, process};

use sqlx::{AssertSqlSafe, SqlitePool};

use core_types::{Edge, Key, Level, Snapshot};
use server::database;

/// The hand-made test building, embedded at compile time.
pub const TEST_BUILDING: &str = include_str!("../../../../fixtures/test-building.json");

/// Every table of the schema that holds data, in the order of the migration.
///
/// `plan_revision` is included because `seed` writes exactly one published
/// revision (ADR 0010).
pub const DATA_TABLES: [&str; 18] = [
    "tenant",
    "building",
    "level",
    "wall",
    "zone",
    "aisle",
    "rack",
    "rack_access",
    "vertical_connector",
    "node",
    "edge",
    "qr_code",
    "item",
    "placement",
    "route_profile",
    "closure",
    "closure_edge",
    "plan_revision",
];

/// A file in the system's temporary folder that is removed when the test ends.
pub struct TemporaryFile {
    /// The path of the file.
    pub path: PathBuf,
}

impl TemporaryFile {
    /// Writes a new file in the system's temporary folder.
    ///
    /// # Arguments
    ///
    /// * `test_name` - The name of the test, which keeps files apart.
    /// * `contents` - The text to write.
    ///
    /// # Returns
    ///
    /// The file; it exists and holds `contents`.
    pub fn new(test_name: &str, contents: &str) -> Self {
        let path = temporary_path(test_name);
        fs::write(&path, contents).unwrap();
        Self { path }
    }
}

impl Drop for TemporaryFile {
    /// Removes the file, also when the test failed.
    ///
    /// # Panics
    ///
    /// Panics if the file cannot be removed after a passing test. After a
    /// failing test it does not panic again, because a second panic would
    /// abort the test run.
    fn drop(&mut self) {
        match fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(_) if std::thread::panicking() => {}
            Err(error) => panic!("cannot remove {}: {error}", self.path.display()),
        }
    }
}

/// Returns a path in the system's temporary folder that is unique per test.
///
/// # Arguments
///
/// * `test_name` - The name of the test.
///
/// # Returns
///
/// The path; nothing is created there.
pub fn temporary_path(test_name: &str) -> PathBuf {
    env::temp_dir().join(format!("fmx-seed-{}-{test_name}.json", process::id()))
}

/// Opens a fresh, migrated database in memory, without any tenant.
///
/// # Returns
///
/// A pool with one connection to the new database.
pub async fn fresh_database() -> SqlitePool {
    database::connect("sqlite::memory:").await.unwrap()
}

/// Reads the test building.
///
/// # Returns
///
/// The snapshot of the test building.
pub fn test_building() -> Snapshot {
    Snapshot::from_json(TEST_BUILDING).unwrap()
}

/// Returns the level of a snapshot with the given key.
///
/// # Arguments
///
/// * `snapshot` - The snapshot that holds the level.
/// * `key` - The key of the level.
///
/// # Returns
///
/// The level.
///
/// # Panics
///
/// Panics if the snapshot has no level with that key.
pub fn level<'a>(snapshot: &'a Snapshot, key: &str) -> &'a Level {
    snapshot
        .levels
        .iter()
        .find(|level| level.key.as_str() == key)
        .unwrap()
}

/// Returns the edge of a snapshot with the given key.
///
/// # Arguments
///
/// * `snapshot` - The snapshot that holds the edge.
/// * `key` - The key of the edge.
///
/// # Returns
///
/// The edge.
///
/// # Panics
///
/// Panics if the snapshot has no edge with that key.
pub fn edge<'a>(snapshot: &'a Snapshot, key: &str) -> &'a Edge {
    snapshot
        .edges
        .iter()
        .find(|edge| edge.key.as_str() == key)
        .unwrap()
}

/// Returns the edge of a snapshot with the given key, to change it.
///
/// # Arguments
///
/// * `snapshot` - The snapshot that holds the edge.
/// * `key` - The key of the edge.
///
/// # Returns
///
/// The edge.
///
/// # Panics
///
/// Panics if the snapshot has no edge with that key.
pub fn edge_mut<'a>(snapshot: &'a mut Snapshot, key: &str) -> &'a mut Edge {
    snapshot
        .edges
        .iter_mut()
        .find(|edge| edge.key.as_str() == key)
        .unwrap()
}

/// Builds the test building with a second floor 4, which `validate` would
/// reject but `seed_snapshot` does not check.
///
/// # Returns
///
/// The snapshot, with a copy of `floor-4` under the key `floor-4-copy`.
pub fn test_building_with_second_floor_4() -> Snapshot {
    let mut snapshot = test_building();
    let mut copy = level(&snapshot, "floor-4").clone();
    copy.key = Key::new("floor-4-copy");
    snapshot.levels.push(copy);
    snapshot
}

/// Builds the test building with stairs without steps, which `validate`
/// would reject but `seed_snapshot` does not check.
///
/// # Returns
///
/// The snapshot, with `step_count = 0` on the stairs `stairs-2-3`.
pub fn test_building_with_stairs_without_steps() -> Snapshot {
    let mut snapshot = test_building();
    edge_mut(&mut snapshot, "stairs-2-3").step_count = 0;
    snapshot
}

/// Counts the rows of a table.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `table` - The name of the table; one of [`DATA_TABLES`].
///
/// # Returns
///
/// The number of rows.
pub async fn count(pool: &SqlitePool, table: &str) -> i64 {
    // The table name is one of the constants above, never outside input.
    sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Counts the rows of every table that holds data.
///
/// # Arguments
///
/// * `pool` - The database.
///
/// # Returns
///
/// The table names with their number of rows, in the order of [`DATA_TABLES`].
pub async fn count_rows(pool: &SqlitePool) -> Vec<(&'static str, i64)> {
    let mut counts = Vec::new();
    for table in DATA_TABLES {
        counts.push((table, count(pool, table).await));
    }
    counts
}
