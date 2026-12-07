//! Opening the SQLite database and bringing its schema up to date.
//!
//! The migrations in `crates/server/migrations/` are compiled into the binary,
//! so every start runs the ones that are still missing.

use std::env::{self, VarError};
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use sqlx::SqlitePool;
use sqlx::migrate::{MigrateError, Migrator};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};

/// Database used when `DATABASE_URL` is not set.
pub const DEFAULT_DATABASE_URL: &str = "sqlite:data/fmx.sqlite";

/// The migrations of the schema, embedded at compile time.
static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Connections in the pool for a database file.
const MAX_CONNECTIONS: u32 = 5;

/// Connections in the pool for an in-memory database.
///
/// Every connection to `sqlite::memory:` opens its own, empty database, so
/// the pool may have only one.
const MAX_CONNECTIONS_IN_MEMORY: u32 = 1;

/// Errors that can occur while opening the database.
#[derive(Debug, thiserror::Error)]
pub enum DatabaseError {
    /// The database URL could not be parsed.
    #[error("invalid database url {url:?}")]
    InvalidUrl {
        /// The URL as it was given.
        url: String,
        /// The parse error.
        #[source]
        source: sqlx::Error,
    },
    /// The folder for the database file could not be created.
    #[error("cannot create folder {}", path.display())]
    CreateFolder {
        /// The folder that could not be created.
        path: PathBuf,
        /// The file-system error.
        #[source]
        source: io::Error,
    },
    /// The database could not be opened.
    #[error("cannot open the database")]
    Connect(#[source] sqlx::Error),
    /// A migration failed.
    #[error("cannot migrate the database")]
    Migrate(#[from] MigrateError),
}

/// Opens the database at `url` and runs the migrations that are still missing.
///
/// The database file and its folder are created when they do not exist yet.
/// Every connection has foreign keys enforced and uses WAL mode.
///
/// # Arguments
///
/// * `url` - A SQLite URL such as `sqlite:data/fmx.sqlite`, or
///   `sqlite::memory:` for a database that only lives in memory.
///
/// # Returns
///
/// A connection pool on the migrated database.
///
/// # Errors
///
/// * [`DatabaseError::InvalidUrl`] if `url` is not a valid SQLite URL.
/// * [`DatabaseError::CreateFolder`] if the folder of the file cannot be created.
/// * [`DatabaseError::Connect`] if the database cannot be opened.
/// * [`DatabaseError::Migrate`] if a migration fails.
///
/// # Postconditions
///
/// * The schema contains every migration in `crates/server/migrations/`.
pub async fn connect(url: &str) -> Result<SqlitePool, DatabaseError> {
    let options = SqliteConnectOptions::from_str(url)
        .map_err(|source| DatabaseError::InvalidUrl {
            url: url.to_owned(),
            source,
        })?
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal);

    create_parent_folder(options.get_filename())?;

    let max_connections = if is_in_memory(url) {
        MAX_CONNECTIONS_IN_MEMORY
    } else {
        MAX_CONNECTIONS
    };
    let pool = SqlitePoolOptions::new()
        .max_connections(max_connections)
        .connect_with(options)
        .await
        .map_err(DatabaseError::Connect)?;

    // A migration with `-- no-transaction` (such as
    // `20261205130000_rack_code_nocase.sql`) switches foreign keys off and
    // opens its own transaction. If it fails, its connection is left inside
    // that transaction with foreign keys off, so the pool must not be reused:
    // it is dropped with the error here, which rolls the transaction back, and
    // the server and `seed` exit on it. This note lives here and not in the
    // migration, because sqlx checksums each migration file and an edited,
    // already applied file no longer matches.
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// Returns the database URL from `DATABASE_URL`, or the default.
///
/// # Returns
///
/// The value of `DATABASE_URL`, or [`DEFAULT_DATABASE_URL`] when it is not
/// set.
///
/// # Errors
///
/// * [`VarError::NotUnicode`] if `DATABASE_URL` is set but is not valid
///   Unicode, so a broken value is reported instead of silently replaced by
///   the default.
pub fn url_from_env() -> Result<String, VarError> {
    match env::var("DATABASE_URL") {
        Err(VarError::NotPresent) => Ok(DEFAULT_DATABASE_URL.to_owned()),
        other => other,
    }
}

/// Creates the folder that will hold the database file, if it is missing.
///
/// # Arguments
///
/// * `file` - The path of the database file. A bare file name needs no folder.
///
/// # Errors
///
/// * [`DatabaseError::CreateFolder`] if the folder cannot be created.
fn create_parent_folder(file: &Path) -> Result<(), DatabaseError> {
    let Some(folder) = file
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
    else {
        return Ok(());
    };
    std::fs::create_dir_all(folder).map_err(|source| DatabaseError::CreateFolder {
        path: folder.to_path_buf(),
        source,
    })
}

/// Returns whether the URL points to a database that only lives in memory.
///
/// # Arguments
///
/// * `url` - A SQLite URL.
///
/// # Returns
///
/// `true` for `sqlite::memory:` and URLs with `mode=memory`.
fn is_in_memory(url: &str) -> bool {
    url.contains(":memory:") || url.contains("mode=memory")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A valid UTC timestamp for the tests.
    const START: &str = "2026-12-01T09:00:00Z";
    /// A valid UTC timestamp after [`START`].
    const END: &str = "2026-12-24T18:00:00Z";

    /// Opens a fresh, migrated database in memory with one tenant (ID 1).
    ///
    /// # Returns
    ///
    /// A pool with one connection to the new database.
    async fn memory_database() -> SqlitePool {
        let pool = connect("sqlite::memory:").await.unwrap();
        sqlx::query("INSERT INTO tenant (id, name) VALUES (1, 'Test library')")
            .execute(&pool)
            .await
            .unwrap();
        pool
    }

    /// An empty folder for one test that is removed again when the test ends.
    struct TemporaryFolder {
        /// The path of the folder.
        path: PathBuf,
    }

    impl TemporaryFolder {
        /// Creates an empty folder in the system's temporary folder.
        ///
        /// # Arguments
        ///
        /// * `test_name` - The name of the test, which keeps folders apart.
        ///
        /// # Returns
        ///
        /// The folder; it exists and is empty.
        fn new(test_name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("fmx-{}-{test_name}", std::process::id()));
            if path.exists() {
                std::fs::remove_dir_all(&path).unwrap();
            }
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }
    }

    impl Drop for TemporaryFolder {
        /// Removes the folder, also when the test failed.
        ///
        /// # Panics
        ///
        /// Panics if the folder cannot be removed after a passing test. After a
        /// failing test it does not panic again, because a second panic would
        /// abort the test run; the next run clears the folder instead.
        fn drop(&mut self) {
            match std::fs::remove_dir_all(&self.path) {
                Ok(()) => {}
                Err(_) if std::thread::panicking() => {}
                Err(error) => panic!("cannot remove {}: {error}", self.path.display()),
            }
        }
    }

    /// Returns whether a query was stopped by a trigger with the given message.
    ///
    /// # Arguments
    ///
    /// * `result` - The result of a query.
    /// * `message` - Part of the message the trigger raises.
    ///
    /// # Returns
    ///
    /// `true` if the query failed with that message.
    fn is_refused_by_trigger<T>(result: &Result<T, sqlx::Error>, message: &str) -> bool {
        match result {
            Err(sqlx::Error::Database(error)) => error.message().contains(message),
            _ => false,
        }
    }

    /// Adds a QR code in building 1, assigned to a node.
    ///
    /// # Arguments
    ///
    /// * `pool` - The database.
    /// * `code` - The code on the sticker.
    /// * `node_id` - The node the code points to.
    async fn insert_qr_code(pool: &SqlitePool, code: &str, node_id: i64) {
        sqlx::query("INSERT INTO qr_code (code, building_id, node_id) VALUES (?, 1, ?)")
            .bind(code)
            .bind(node_id)
            .execute(pool)
            .await
            .unwrap();
    }

    /// Adds building 1 to tenant 1, with levels at the given ordinals.
    ///
    /// # Arguments
    ///
    /// * `pool` - The database.
    /// * `ordinals` - The ordinal of every level to add.
    ///
    /// # Returns
    ///
    /// The ID of the first level.
    async fn insert_building(pool: &SqlitePool, ordinals: &[f64]) -> i64 {
        sqlx::query(
            "INSERT INTO building (id, tenant_id, name, timezone) \
             VALUES (1, 1, 'Library', 'Europe/Brussels')",
        )
        .execute(pool)
        .await
        .unwrap();
        let mut first_level_id = None;
        for ordinal in ordinals {
            let id = insert_level(pool, *ordinal).await.unwrap();
            first_level_id.get_or_insert(id);
        }
        first_level_id.unwrap()
    }

    /// Adds a level with the given ordinal to building 1.
    ///
    /// # Arguments
    ///
    /// * `pool` - The database.
    /// * `ordinal` - The ordinal of the new level.
    ///
    /// # Returns
    ///
    /// The ID of the new level.
    ///
    /// # Errors
    ///
    /// * [`sqlx::Error::Database`] if the schema rejects the level.
    async fn insert_level(pool: &SqlitePool, ordinal: f64) -> Result<i64, sqlx::Error> {
        let result = sqlx::query(
            "INSERT INTO level (building_id, ordinal, name, elevation_m, outline) \
             VALUES (1, ?, 'Floor', 0, '[]')",
        )
        .bind(ordinal)
        .execute(pool)
        .await?;
        Ok(result.last_insert_rowid())
    }

    /// Adds two junction nodes on a level.
    ///
    /// # Arguments
    ///
    /// * `pool` - The database.
    /// * `level_id` - The level of both nodes.
    ///
    /// # Returns
    ///
    /// The IDs of the two nodes.
    async fn insert_two_nodes(pool: &SqlitePool, level_id: i64) -> (i64, i64) {
        let mut ids = Vec::new();
        for x in [0.0, 5.0] {
            let result =
                sqlx::query("INSERT INTO node (level_id, x, y, kind) VALUES (?, ?, 0, 'junction')")
                    .bind(level_id)
                    .bind(x)
                    .execute(pool)
                    .await
                    .unwrap();
            ids.push(result.last_insert_rowid());
        }
        (ids[0], ids[1])
    }

    /// Adds an edge between two nodes.
    ///
    /// # Arguments
    ///
    /// * `pool` - The database.
    /// * `nodes` - The start and end node.
    /// * `kind` - The edge kind.
    /// * `step_count` - The number of steps.
    /// * `cost_factor` - The cost factor.
    ///
    /// # Errors
    ///
    /// * [`sqlx::Error::Database`] if the schema rejects the edge.
    async fn insert_edge(
        pool: &SqlitePool,
        nodes: (i64, i64),
        kind: &str,
        step_count: i64,
        cost_factor: f64,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO edge (from_node, to_node, kind, length_m, width_m, step_count, \
             cost_factor) VALUES (?, ?, ?, 5, 1.5, ?, ?)",
        )
        .bind(nodes.0)
        .bind(nodes.1)
        .bind(kind)
        .bind(step_count)
        .bind(cost_factor)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// Returns whether an error is a broken `CHECK`, `UNIQUE` or foreign key.
    ///
    /// # Arguments
    ///
    /// * `result` - The result of a query.
    ///
    /// # Returns
    ///
    /// `true` if the query failed on a constraint of the schema.
    fn is_constraint_violation<T>(result: &Result<T, sqlx::Error>) -> bool {
        match result {
            Err(sqlx::Error::Database(error)) => error.message().contains("constraint failed"),
            _ => false,
        }
    }

    /// Checks that a URL with an unknown option is reported as invalid.
    #[tokio::test]
    async fn connect_rejects_invalid_url() {
        let url = "sqlite:fmx.sqlite?mode=unknown";

        let result = connect(url).await;

        assert!(matches!(result, Err(DatabaseError::InvalidUrl { .. })));
    }

    /// Checks that a missing folder for the database file is created.
    #[tokio::test]
    async fn connect_creates_missing_folder() {
        let folder = TemporaryFolder::new("creates-folder");
        let file = folder.path.join("nested").join("fmx.sqlite");

        let pool = connect(&format!("sqlite:{}", file.display()))
            .await
            .unwrap();

        pool.close().await;
        assert!(file.exists());
    }

    /// Checks that a folder that cannot be created gives `CreateFolder`.
    #[tokio::test]
    async fn connect_reports_folder_that_cannot_be_created() {
        let folder = TemporaryFolder::new("blocked-folder");
        // A file where the folder should be makes `create_dir_all` fail.
        let blocking_file = folder.path.join("data");
        std::fs::write(&blocking_file, "").unwrap();
        let url = format!("sqlite:{}", blocking_file.join("fmx.sqlite").display());

        let result = connect(&url).await;

        assert!(matches!(result, Err(DatabaseError::CreateFolder { .. })));
    }

    /// Checks that a bare file name needs no folder and is accepted.
    #[test]
    fn create_parent_folder_accepts_bare_file_name() {
        let file = Path::new("fmx.sqlite");

        let result = create_parent_folder(file);

        assert!(result.is_ok());
    }

    /// Checks that both ways to ask for an in-memory database are recognised.
    #[test]
    fn is_in_memory_accepts_memory_urls() {
        let memory_urls = ["sqlite::memory:", "sqlite:test?mode=memory"];

        let results: Vec<bool> = memory_urls.iter().map(|url| is_in_memory(url)).collect();

        assert_eq!(results, [true, true]);
    }

    /// Checks that a database file is not mistaken for an in-memory database.
    #[test]
    fn is_in_memory_rejects_file_url() {
        let file_url = "sqlite:data/fmx.sqlite";

        let result = is_in_memory(file_url);

        assert!(!result);
    }

    /// Checks that the migrations leave a fresh database without tenants.
    ///
    /// The demo tenant and its route profiles come from `seed`, not from a
    /// migration, so a production database starts empty.
    #[tokio::test]
    async fn connect_creates_empty_schema() {
        let pool = connect("sqlite::memory:").await.unwrap();

        let tenants: i64 = sqlx::query_scalar("SELECT count(*) FROM tenant")
            .fetch_one(&pool)
            .await
            .unwrap();

        assert_eq!(tenants, 0);
    }

    /// Checks that a mezzanine at 3.5 fits between floors 3 and 4.
    #[tokio::test]
    async fn level_accepts_decimal_ordinal() {
        let pool = memory_database().await;
        insert_building(&pool, &[3.0, 4.0]).await;

        let result = insert_level(&pool, 3.5).await;

        assert!(result.is_ok());
    }

    /// Checks that a building cannot have a second floor 4.
    #[tokio::test]
    async fn level_rejects_duplicate_ordinal() {
        let pool = memory_database().await;
        insert_building(&pool, &[4.0]).await;

        let result = insert_level(&pool, 4.0).await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that two racks on one level cannot share a code.
    #[tokio::test]
    async fn rack_rejects_duplicate_code_on_level() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        let insert_rack = "INSERT INTO rack (level_id, code, kind, x, y, width_m, depth_m) \
                           VALUES (?, 'K01', 'rack', 0, 0, 1, 0.3)";
        sqlx::query(insert_rack)
            .bind(level_id)
            .execute(&pool)
            .await
            .unwrap();

        let result = sqlx::query(insert_rack).bind(level_id).execute(&pool).await;

        assert!(is_constraint_violation(&result));
    }

    /// Adds a rack with the given code on a level.
    ///
    /// # Arguments
    ///
    /// * `pool` - The database.
    /// * `level_id` - The level of the rack.
    /// * `code` - The rack code.
    ///
    /// # Errors
    ///
    /// * [`sqlx::Error::Database`] if the schema rejects the rack.
    async fn insert_rack(pool: &SqlitePool, level_id: i64, code: &str) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO rack (level_id, code, kind, x, y, width_m, depth_m) \
             VALUES (?, ?, 'rack', 0, 0, 1, 0.3)",
        )
        .bind(level_id)
        .bind(code)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// Checks that two racks on one level cannot have codes that differ only
    /// in ASCII case, so a code typed in any case finds one rack.
    #[tokio::test]
    async fn rack_rejects_code_on_level_in_other_case() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        insert_rack(&pool, level_id, "K01").await.unwrap();

        let result = insert_rack(&pool, level_id, "k01").await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that a rack code with whitespace, inside or around it, is
    /// rejected, so a typed code without whitespace finds the rack.
    #[tokio::test]
    async fn rack_rejects_code_with_whitespace() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        let mut results = Vec::new();

        for code in ["K 01", " K01", "K01 ", "K\t01"] {
            let result = insert_rack(&pool, level_id, code).await;
            results.push(is_constraint_violation(&result));
        }

        assert_eq!(results, [true, true, true, true]);
    }

    /// The version of the migration that rebuilds `rack` for case-insensitive
    /// codes (`20261205130000_rack_code_nocase.sql`).
    const RACK_CODE_NOCASE_VERSION: i64 = 20_261_205_130_000;

    /// Opens a database with only the migrations before a version, and one
    /// tenant (ID 1), so a test can add data an old schema allowed.
    ///
    /// # Arguments
    ///
    /// * `url` - A SQLite URL; a missing file is created.
    /// * `version` - The first migration version that is left out.
    ///
    /// # Returns
    ///
    /// A pool with one connection, with foreign keys on like [`connect`].
    async fn database_before(url: &str, version: i64) -> SqlitePool {
        let options = SqliteConnectOptions::from_str(url)
            .unwrap()
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(MAX_CONNECTIONS_IN_MEMORY)
            .connect_with(options)
            .await
            .unwrap();
        let earlier = MIGRATOR
            .iter()
            .filter(|migration| migration.version < version)
            .cloned()
            .collect();
        Migrator::with_migrations(earlier).run(&pool).await.unwrap();
        sqlx::query("INSERT INTO tenant (id, name) VALUES (1, 'Test library')")
            .execute(&pool)
            .await
            .unwrap();
        pool
    }

    /// Opens a database in memory with only the migrations before a version,
    /// and one tenant (ID 1).
    ///
    /// # Arguments
    ///
    /// * `version` - The first migration version that is left out.
    ///
    /// # Returns
    ///
    /// A pool with one connection, with foreign keys on like [`connect`].
    async fn memory_database_before(version: i64) -> SqlitePool {
        database_before("sqlite::memory:", version).await
    }

    /// Checks that the rack rebuild keeps a rack and the rows that refer to
    /// it: rack 7 in aisle 3, with access point 11 and placement 13, keep
    /// their IDs, no reference breaks, and foreign keys are on again.
    #[tokio::test]
    async fn rack_code_nocase_migration_keeps_data() {
        let pool = memory_database_before(RACK_CODE_NOCASE_VERSION).await;
        let level_id = insert_building(&pool, &[0.0]).await;
        let (node_id, _) = insert_two_nodes(&pool, level_id).await;
        sqlx::query("INSERT INTO aisle (id, level_id, code, width_m) VALUES (3, ?, 'K', 1.2)")
            .bind(level_id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO rack (id, level_id, aisle_id, code, kind, x, y, width_m, depth_m) \
             VALUES (7, ?, 3, 'K01', 'rack', 0, 0, 1, 0.3)",
        )
        .bind(level_id)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO rack_access (id, rack_id, node_id) VALUES (11, 7, ?)")
            .bind(node_id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO item (id, tenant_id, type, title) VALUES (1, 1, 'book', 'Dune')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO placement (id, item_id, rack_id) VALUES (13, 1, 7)")
            .execute(&pool)
            .await
            .unwrap();

        MIGRATOR.run(&pool).await.unwrap();

        let rack: (i64, Option<i64>, String) =
            sqlx::query_as("SELECT id, aisle_id, code FROM rack")
                .fetch_one(&pool)
                .await
                .unwrap();
        let access: (i64, i64) = sqlx::query_as("SELECT id, rack_id FROM rack_access")
            .fetch_one(&pool)
            .await
            .unwrap();
        let placement: (i64, i64) = sqlx::query_as("SELECT id, rack_id FROM placement")
            .fetch_one(&pool)
            .await
            .unwrap();
        let broken_references: i64 =
            sqlx::query_scalar("SELECT count(*) FROM pragma_foreign_key_check")
                .fetch_one(&pool)
                .await
                .unwrap();
        let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rack, (7, Some(3), "K01".to_owned()));
        assert_eq!(access, (11, 7));
        assert_eq!(placement, (13, 7));
        assert_eq!(broken_references, 0);
        assert_eq!(foreign_keys, 1);
    }

    /// Checks that the rack rebuild fails on codes that differ only in ASCII
    /// case on one level and changes nothing: after the connection closes,
    /// a new connection to the file still finds both racks, `K01` and `k01`,
    /// in the old `rack` table (table-level `UNIQUE (level_id, code)`, no
    /// `rack_level_id_code` index).
    #[tokio::test]
    async fn rack_code_nocase_migration_rejects_case_duplicate() {
        let folder = TemporaryFolder::new("rack-code-nocase-duplicate");
        let url = format!("sqlite:{}", folder.path.join("fmx.sqlite").display());
        let pool = database_before(&url, RACK_CODE_NOCASE_VERSION).await;
        let level_id = insert_building(&pool, &[0.0]).await;
        insert_rack(&pool, level_id, "K01").await.unwrap();
        insert_rack(&pool, level_id, "k01").await.unwrap();

        let result = MIGRATOR.run(&pool).await;
        pool.close().await;

        let reopened = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(SqliteConnectOptions::from_str(&url).unwrap())
            .await
            .unwrap();
        let codes: Vec<String> = sqlx::query_scalar("SELECT code FROM rack ORDER BY code")
            .fetch_all(&reopened)
            .await
            .unwrap();
        let rack_table: String = sqlx::query_scalar(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'rack'",
        )
        .fetch_one(&reopened)
        .await
        .unwrap();
        let nocase_indexes: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM sqlite_master WHERE name = 'rack_level_id_code'",
        )
        .fetch_one(&reopened)
        .await
        .unwrap();
        reopened.close().await;
        assert!(result.is_err());
        assert_eq!(codes, ["K01", "k01"]);
        assert!(
            rack_table.contains("UNIQUE (level_id, code)"),
            "{rack_table}"
        );
        assert_eq!(nocase_indexes, 0);
    }

    /// Checks that stairs without steps are rejected, so they are never step-free.
    #[tokio::test]
    async fn edge_rejects_stairs_without_steps() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        let nodes = insert_two_nodes(&pool, level_id).await;

        let result = insert_edge(&pool, nodes, "stairs", 0, 1.0).await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that stairs with steps are accepted.
    #[tokio::test]
    async fn edge_accepts_stairs_with_steps() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        let nodes = insert_two_nodes(&pool, level_id).await;

        let result = insert_edge(&pool, nodes, "stairs", 18, 1.0).await;

        assert!(result.is_ok());
    }

    /// Checks that a corridor cannot hide steps; they need their own step edge.
    #[tokio::test]
    async fn edge_rejects_corridor_with_steps() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        let nodes = insert_two_nodes(&pool, level_id).await;

        let result = insert_edge(&pool, nodes, "corridor", 1, 1.0).await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that a cost factor below 1 is rejected, so the heuristic stays valid.
    #[tokio::test]
    async fn edge_rejects_cost_factor_below_one() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        let nodes = insert_two_nodes(&pool, level_id).await;

        let result = insert_edge(&pool, nodes, "corridor", 0, 0.5).await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that foreign keys are enforced on every connection.
    #[tokio::test]
    async fn node_rejects_unknown_level() {
        let pool = memory_database().await;

        let result =
            sqlx::query("INSERT INTO node (level_id, x, y, kind) VALUES (99, 0, 0, 'junction')")
                .execute(&pool)
                .await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that a connector node must say which connector it belongs to.
    #[tokio::test]
    async fn node_rejects_connector_without_connector_id() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;

        let result =
            sqlx::query("INSERT INTO node (level_id, x, y, kind) VALUES (?, 0, 0, 'connector')")
                .bind(level_id)
                .execute(&pool)
                .await;

        assert!(is_constraint_violation(&result));
    }

    /// Adds a vertical connector to building 1.
    ///
    /// # Arguments
    ///
    /// * `pool` - The database.
    /// * `kind` - The connector kind.
    /// * `time_per_m_s` - The time per metre of height difference, if any.
    /// * `wait_time_s` - The waiting time, if any.
    ///
    /// # Errors
    ///
    /// * [`sqlx::Error::Database`] if the schema rejects the connector.
    async fn insert_connector(
        pool: &SqlitePool,
        kind: &str,
        time_per_m_s: Option<f64>,
        wait_time_s: Option<f64>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO vertical_connector (building_id, kind, name, time_per_m_s, wait_time_s) \
             VALUES (1, ?, 'Connector', ?, ?)",
        )
        .bind(kind)
        .bind(time_per_m_s)
        .bind(wait_time_s)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// Checks that stairs need a time per metre and an elevator a waiting time.
    #[tokio::test]
    async fn vertical_connector_rejects_missing_times() {
        let pool = memory_database().await;
        insert_building(&pool, &[0.0]).await;

        let stairs_without_time = insert_connector(&pool, "stairs", None, None).await;
        let elevator_without_wait = insert_connector(&pool, "elevator", Some(2.3), None).await;

        assert!(is_constraint_violation(&stairs_without_time));
        assert!(is_constraint_violation(&elevator_without_wait));
    }

    /// Checks that an elevator needs a time per metre, not only a waiting time.
    #[tokio::test]
    async fn vertical_connector_rejects_elevator_without_time_per_metre() {
        let pool = memory_database().await;
        insert_building(&pool, &[0.0]).await;

        let result = insert_connector(&pool, "elevator", None, Some(20.0)).await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that stairs, an elevator and a ramp with the right times are stored.
    #[tokio::test]
    async fn vertical_connector_accepts_times_per_kind() {
        let pool = memory_database().await;
        insert_building(&pool, &[0.0]).await;

        let stairs = insert_connector(&pool, "stairs", Some(4.3), None).await;
        let elevator = insert_connector(&pool, "elevator", Some(2.3), Some(20.0)).await;
        let ramp = insert_connector(&pool, "ramp", None, None).await;

        assert!(stairs.is_ok(), "{stairs:?}");
        assert!(elevator.is_ok(), "{elevator:?}");
        assert!(ramp.is_ok(), "{ramp:?}");
    }

    /// Checks that a time per metre of 0 or below is rejected.
    #[tokio::test]
    async fn vertical_connector_rejects_time_per_metre_not_above_zero() {
        let pool = memory_database().await;
        insert_building(&pool, &[0.0]).await;

        let zero = insert_connector(&pool, "stairs", Some(0.0), None).await;
        let negative = insert_connector(&pool, "elevator", Some(-2.3), Some(20.0)).await;

        assert!(is_constraint_violation(&zero));
        assert!(is_constraint_violation(&negative));
    }

    /// Checks that a ramp with a time per metre is rejected.
    #[tokio::test]
    async fn vertical_connector_rejects_time_per_metre_on_ramp() {
        let pool = memory_database().await;
        insert_building(&pool, &[0.0]).await;

        let result = insert_connector(&pool, "ramp", Some(4.3), None).await;

        assert!(is_constraint_violation(&result));
    }

    /// Adds a route profile to tenant 1 with the given door penalties.
    ///
    /// # Arguments
    ///
    /// * `pool` - The database.
    /// * `name` - The name of the profile.
    /// * `door_penalty_s` - The penalty for an automatic door, if any.
    /// * `manual_door_penalty_s` - The penalty for a manual door, if any.
    ///
    /// # Errors
    ///
    /// * [`sqlx::Error::Database`] if the schema rejects the profile.
    async fn insert_route_profile(
        pool: &SqlitePool,
        name: &str,
        door_penalty_s: Option<f64>,
        manual_door_penalty_s: Option<f64>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO route_profile (tenant_id, name, allow_steps, allow_stairs, \
             elevator_penalty_s, door_penalty_s, manual_door_penalty_s, walking_speed_m_s) \
             VALUES (1, ?, 1, 1, 0, ?, ?, 1.3)",
        )
        .bind(name)
        .bind(door_penalty_s)
        .bind(manual_door_penalty_s)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// Checks that door penalties of 0 and above are stored as given.
    #[tokio::test]
    async fn route_profile_accepts_door_penalties() {
        let pool = memory_database().await;
        insert_route_profile(&pool, "wheelchair", Some(2.0), Some(15.0))
            .await
            .unwrap();
        insert_route_profile(&pool, "free", Some(0.0), Some(0.0))
            .await
            .unwrap();

        let penalties: Vec<(String, f64, f64)> = sqlx::query_as(
            "SELECT name, door_penalty_s, manual_door_penalty_s FROM route_profile ORDER BY name",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            penalties,
            [
                ("free".to_owned(), 0.0, 0.0),
                ("wheelchair".to_owned(), 2.0, 15.0)
            ]
        );
    }

    /// Checks that a negative penalty for an automatic door is rejected.
    #[tokio::test]
    async fn route_profile_rejects_negative_door_penalty() {
        let pool = memory_database().await;

        let result = insert_route_profile(&pool, "default", Some(-2.0), Some(4.0)).await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that a negative penalty for a manual door is rejected.
    #[tokio::test]
    async fn route_profile_rejects_negative_manual_door_penalty() {
        let pool = memory_database().await;

        let result = insert_route_profile(&pool, "default", Some(2.0), Some(-4.0)).await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that a door penalty cannot be NULL: every profile has both penalties.
    #[tokio::test]
    async fn route_profile_rejects_missing_door_penalty() {
        let pool = memory_database().await;

        let automatic = insert_route_profile(&pool, "default", None, Some(4.0)).await;
        let manual = insert_route_profile(&pool, "step_free", Some(2.0), None).await;

        assert!(is_constraint_violation(&automatic));
        assert!(is_constraint_violation(&manual));
    }

    /// Checks that deleting a building removes its elevator and the elevator's stops.
    #[tokio::test]
    async fn building_delete_removes_connector_nodes() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        sqlx::query(
            "INSERT INTO vertical_connector (id, building_id, kind, name, time_per_m_s, \
             wait_time_s) VALUES (1, 1, 'elevator', 'Lift', 2.3, 20)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO node (level_id, x, y, kind, connector_id) \
             VALUES (?, 0, 0, 'connector', 1)",
        )
        .bind(level_id)
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query("DELETE FROM building WHERE id = 1")
            .execute(&pool)
            .await
            .unwrap();

        let nodes: i64 = sqlx::query_scalar("SELECT count(*) FROM node")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(nodes, 0);
    }

    /// Checks that deleting a level keeps its QR codes, retired, so they are never reused.
    #[tokio::test]
    async fn level_delete_retires_qr_code() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        let (node_id, _) = insert_two_nodes(&pool, level_id).await;
        insert_qr_code(&pool, "x7k2", node_id).await;

        sqlx::query("DELETE FROM level WHERE id = ?")
            .bind(level_id)
            .execute(&pool)
            .await
            .unwrap();

        let (node_id, retired_at): (Option<i64>, Option<String>) =
            sqlx::query_as("SELECT node_id, retired_at FROM qr_code WHERE code = 'x7k2'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(node_id, None);
        assert!(retired_at.is_some());
    }

    /// Checks that a retired QR code cannot point to a node again.
    #[tokio::test]
    async fn qr_code_rejects_retired_code_with_node() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        let (node_id, _) = insert_two_nodes(&pool, level_id).await;

        let result = sqlx::query(
            "INSERT INTO qr_code (code, building_id, node_id, retired_at) \
             VALUES ('x7k2', 1, ?, ?)",
        )
        .bind(node_id)
        .bind(START)
        .execute(&pool)
        .await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that unassigning a code by hand retires it as well.
    #[tokio::test]
    async fn qr_code_unassign_retires_code() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        let (node_id, _) = insert_two_nodes(&pool, level_id).await;
        insert_qr_code(&pool, "x7k2", node_id).await;

        sqlx::query("UPDATE qr_code SET node_id = NULL WHERE code = 'x7k2'")
            .execute(&pool)
            .await
            .unwrap();

        let retired_at: Option<String> =
            sqlx::query_scalar("SELECT retired_at FROM qr_code WHERE code = 'x7k2'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(retired_at.is_some());
    }

    /// Checks that a retired code cannot be brought back into use.
    #[tokio::test]
    async fn qr_code_rejects_reassigning_retired_code() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        let (first_node_id, second_node_id) = insert_two_nodes(&pool, level_id).await;
        insert_qr_code(&pool, "x7k2", first_node_id).await;
        sqlx::query("DELETE FROM node WHERE id = ?")
            .bind(first_node_id)
            .execute(&pool)
            .await
            .unwrap();

        let result =
            sqlx::query("UPDATE qr_code SET node_id = ?, retired_at = NULL WHERE code = 'x7k2'")
                .bind(second_node_id)
                .execute(&pool)
                .await;

        assert!(is_refused_by_trigger(
            &result,
            "retired QR code cannot be changed"
        ));
    }

    /// Checks that a code cannot be deleted on its own, so it can never be inserted again.
    #[tokio::test]
    async fn qr_code_rejects_delete() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        let (node_id, _) = insert_two_nodes(&pool, level_id).await;
        insert_qr_code(&pool, "x7k2", node_id).await;

        let result = sqlx::query("DELETE FROM qr_code WHERE code = 'x7k2'")
            .execute(&pool)
            .await;

        assert!(is_refused_by_trigger(&result, "QR code is never deleted"));
    }

    /// Checks that deleting a building takes its QR codes with it.
    #[tokio::test]
    async fn building_delete_removes_qr_codes() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        let (node_id, _) = insert_two_nodes(&pool, level_id).await;
        insert_qr_code(&pool, "x7k2", node_id).await;

        sqlx::query("DELETE FROM building WHERE id = 1")
            .execute(&pool)
            .await
            .unwrap();

        let codes: i64 = sqlx::query_scalar("SELECT count(*) FROM qr_code")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(codes, 0);
    }

    /// Checks that a change to a placement refreshes its `updated_at`.
    #[tokio::test]
    async fn placement_update_refreshes_updated_at() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        sqlx::query(
            "INSERT INTO rack (id, level_id, code, kind, x, y, width_m, depth_m) \
             VALUES (1, ?, 'K01', 'rack', 0, 0, 1, 0.3)",
        )
        .bind(level_id)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO item (id, tenant_id, type, title) VALUES (1, 1, 'book', 'Dune')")
            .execute(&pool)
            .await
            .unwrap();
        let old_time = "2000-01-01T00:00:00Z";
        sqlx::query("INSERT INTO placement (id, item_id, rack_id, updated_at) VALUES (1, 1, 1, ?)")
            .bind(old_time)
            .execute(&pool)
            .await
            .unwrap();

        sqlx::query("UPDATE placement SET copies = 2 WHERE id = 1")
            .execute(&pool)
            .await
            .unwrap();

        let updated_at: String =
            sqlx::query_scalar("SELECT updated_at FROM placement WHERE id = 1")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(updated_at.as_str() > old_time);
    }

    /// Checks that a published plan revision must say when it was published.
    #[tokio::test]
    async fn plan_revision_rejects_published_without_time() {
        let pool = memory_database().await;
        insert_building(&pool, &[0.0]).await;

        let result = sqlx::query(
            "INSERT INTO plan_revision (building_id, version, status, author) \
             VALUES (1, 1, 'published', 'Michael')",
        )
        .execute(&pool)
        .await;

        assert!(is_constraint_violation(&result));
    }

    /// Adds a plan revision to building 1.
    ///
    /// # Arguments
    ///
    /// * `pool` - The database.
    /// * `status` - `draft` or `published`; a published revision gets a
    ///   `published_at`, a draft none.
    /// * `plan` - The value of the `plan` column.
    ///
    /// # Returns
    ///
    /// The result of the insert.
    async fn insert_plan_revision(
        pool: &SqlitePool,
        status: &str,
        plan: Option<&str>,
    ) -> Result<sqlx::sqlite::SqliteQueryResult, sqlx::Error> {
        let published_at = (status == "published").then_some(START);
        sqlx::query(
            "INSERT INTO plan_revision (building_id, version, status, author, published_at, plan) \
             VALUES (1, 1, ?, 'Michael', ?, ?)",
        )
        .bind(status)
        .bind(published_at)
        .bind(plan)
        .execute(pool)
        .await
    }

    /// Checks that a published revision with its plan as JSON is accepted (ADR 0010).
    #[tokio::test]
    async fn plan_revision_accepts_published_with_plan() {
        let pool = memory_database().await;
        insert_building(&pool, &[0.0]).await;

        let result = insert_plan_revision(&pool, "published", Some("{}")).await;

        assert!(result.is_ok(), "{result:?}");
    }

    /// Checks that a published revision must hold its plan (ADR 0010).
    #[tokio::test]
    async fn plan_revision_rejects_published_without_plan() {
        let pool = memory_database().await;
        insert_building(&pool, &[0.0]).await;

        let result = insert_plan_revision(&pool, "published", None).await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that a draft has no published plan: the plan tables are the draft (ADR 0010).
    #[tokio::test]
    async fn plan_revision_rejects_draft_with_plan() {
        let pool = memory_database().await;
        insert_building(&pool, &[0.0]).await;

        let result = insert_plan_revision(&pool, "draft", Some("{}")).await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that a plan that is not valid JSON is rejected.
    #[tokio::test]
    async fn plan_revision_rejects_plan_that_is_not_json() {
        let pool = memory_database().await;
        insert_building(&pool, &[0.0]).await;

        let result = insert_plan_revision(&pool, "published", Some("{not json")).await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that a time without the UTC `Z` suffix is rejected.
    #[tokio::test]
    async fn closure_rejects_time_without_utc_suffix() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;

        let result = sqlx::query(
            "INSERT INTO closure (level_id, reason, valid_from, valid_to) \
             VALUES (?, 'works', '2026-12-01 09:00:00', ?)",
        )
        .bind(level_id)
        .bind(END)
        .execute(&pool)
        .await;

        assert!(is_constraint_violation(&result));
    }

    /// Adds a closure on a level that starts at the given time and ends in 2099.
    ///
    /// # Arguments
    ///
    /// * `pool` - The database.
    /// * `level_id` - The level of the closure.
    /// * `valid_from` - The start time, as it would be sent to the database.
    ///
    /// # Errors
    ///
    /// * [`sqlx::Error::Database`] if the schema rejects the start time.
    async fn insert_closure_from(
        pool: &SqlitePool,
        level_id: i64,
        valid_from: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO closure (level_id, reason, valid_from, valid_to) \
             VALUES (?, 'works', ?, '2099-12-31T23:59:59Z')",
        )
        .bind(level_id)
        .bind(valid_from)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// Checks that a date that does not exist is rejected, not shifted to March.
    #[tokio::test]
    async fn closure_rejects_impossible_date() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;

        let result = insert_closure_from(&pool, level_id, "2026-02-31T12:00:00Z").await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that a time of day that does not exist is rejected.
    #[tokio::test]
    async fn closure_rejects_impossible_time() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;

        let result = insert_closure_from(&pool, level_id, "2026-11-29T29:59:59Z").await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that a time with an offset is rejected; only UTC with `Z` is stored.
    #[tokio::test]
    async fn closure_rejects_time_with_offset() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;

        let result = insert_closure_from(&pool, level_id, "2026-11-29T14:00:00+01:00").await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that 29 February is accepted in a leap year.
    #[tokio::test]
    async fn closure_accepts_leap_day() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;

        let result = insert_closure_from(&pool, level_id, "2028-02-29T09:00:00Z").await;

        assert!(result.is_ok());
    }

    /// Checks that a closure cannot end before it starts.
    #[tokio::test]
    async fn closure_rejects_end_before_start() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;

        let result = sqlx::query(
            "INSERT INTO closure (level_id, reason, valid_from, valid_to) \
             VALUES (?, 'works', ?, ?)",
        )
        .bind(level_id)
        .bind(END)
        .bind(START)
        .execute(&pool)
        .await;

        assert!(is_constraint_violation(&result));
    }

    /// Checks that deleting an edge also removes it from the closures that block it.
    #[tokio::test]
    async fn edge_delete_removes_closure_edge() {
        let pool = memory_database().await;
        let level_id = insert_building(&pool, &[0.0]).await;
        let nodes = insert_two_nodes(&pool, level_id).await;
        insert_edge(&pool, nodes, "corridor", 0, 1.0).await.unwrap();
        sqlx::query(
            "INSERT INTO closure (id, level_id, reason, valid_from, valid_to) \
             VALUES (1, ?, 'works', ?, ?)",
        )
        .bind(level_id)
        .bind(START)
        .bind(END)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO closure_edge (closure_id, edge_id) SELECT 1, id FROM edge")
            .execute(&pool)
            .await
            .unwrap();

        sqlx::query("DELETE FROM edge")
            .execute(&pool)
            .await
            .unwrap();

        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM closure_edge")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 0);
    }
}
