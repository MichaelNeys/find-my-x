-- no-transaction
-- Rack codes without case or whitespace (docs/routing.md, "Start and
-- destination"; docs/data-model.md, "Constraints in the schema").
--
-- A visitor types a rack code in any case and with any whitespace, and the
-- router compares it without whitespace and ignoring ASCII case. So a stored
-- code may not contain ASCII whitespace (space, tab, line feed, vertical tab,
-- form feed, carriage return), and two racks on one level may not have codes
-- that differ only in ASCII case. `COLLATE NOCASE` folds exactly the ASCII
-- letters, like the router; a code keeps the case it was entered in.
--
-- Why the table is rebuilt: the old rule is the table constraint
-- `UNIQUE (level_id, code)`, and SQLite cannot drop a table constraint in
-- place. The rebuild follows the procedure in SQLite's ALTER TABLE
-- documentation ("Making Other Kinds Of Table Schema Changes"): create
-- `rack_new`, copy every row with its `id`, drop `rack`, rename `rack_new`
-- to `rack`.
--
-- Why foreign keys are switched off: `rack_access` and `placement` reference
-- `rack (id) ON DELETE CASCADE`. With foreign keys on, `DROP TABLE rack`
-- deletes every rack first and so cascades to all access points and
-- placements; `defer_foreign_keys` does not stop that, it only defers the
-- check. `PRAGMA foreign_keys` cannot change inside a transaction, so this
-- migration runs without sqlx's transaction (`-- no-transaction` on the
-- first line) and opens its own around the rebuild. The rows keep their
-- `id`, so every reference still holds; `pragma_foreign_key_check` must be
-- empty before the commit, otherwise the migration fails and nothing
-- changes. Renaming `rack_new` (instead of first renaming `rack` away) keeps
-- the `REFERENCES rack` text in the other tables as it is.
--
-- If the migration fails (a code with whitespace or a case duplicate in the
-- data), the transaction is not committed and the server does not start;
-- fix those codes and start again. Existing data is kept, so development
-- databases need no reseed.

PRAGMA foreign_keys = OFF;

BEGIN;

CREATE TABLE rack_new (
    id INTEGER PRIMARY KEY,
    level_id INTEGER NOT NULL REFERENCES level (id) ON DELETE CASCADE,
    -- The aisle the rack is reached from; NULL for free-standing tables and
    -- displays.
    aisle_id INTEGER REFERENCES aisle (id) ON DELETE SET NULL,
    -- No ASCII whitespace: tab, line feed, vertical tab, form feed, carriage
    -- return and space (char 9 to 13 and 32).
    code TEXT NOT NULL CHECK (code <> '')
        CHECK (code NOT GLOB ('*[' || char(9, 10, 11, 12, 13, 32) || ']*')),
    kind TEXT NOT NULL CHECK (kind IN ('rack', 'head_rack', 'table', 'display_case')),
    -- Links the two back-to-back halves of one physical unit.
    group_id INTEGER,
    x REAL NOT NULL,
    y REAL NOT NULL,
    width_m REAL NOT NULL CHECK (width_m > 0),
    depth_m REAL NOT NULL CHECK (depth_m > 0),
    rotation_deg REAL NOT NULL DEFAULT 0 CHECK (rotation_deg >= 0 AND rotation_deg < 360),
    valid_from TEXT CHECK (valid_from IS strftime('%Y-%m-%dT%H:%M:%SZ', valid_from)),
    valid_to TEXT CHECK (valid_to IS strftime('%Y-%m-%dT%H:%M:%SZ', valid_to)),
    CHECK (valid_from IS NULL OR valid_to IS NULL OR valid_to > valid_from)
) STRICT;

INSERT INTO rack_new (
    id, level_id, aisle_id, code, kind, group_id, x, y, width_m, depth_m,
    rotation_deg, valid_from, valid_to
)
SELECT
    id, level_id, aisle_id, code, kind, group_id, x, y, width_m, depth_m,
    rotation_deg, valid_from, valid_to
FROM rack;

DROP TABLE rack;

ALTER TABLE rack_new RENAME TO rack;

-- Floor + rack code identifies one rack, whatever the ASCII case.
CREATE UNIQUE INDEX rack_level_id_code ON rack (level_id, code COLLATE NOCASE);

-- Dropped with the old table.
CREATE INDEX rack_aisle_id ON rack (aisle_id);

-- Fails the migration before the commit if a reference broke.
CREATE TEMP TABLE rack_foreign_key_errors (n INTEGER NOT NULL CHECK (n = 0)) STRICT;
INSERT INTO rack_foreign_key_errors SELECT count(*) FROM pragma_foreign_key_check;
DROP TABLE rack_foreign_key_errors;

COMMIT;

PRAGMA foreign_keys = ON;
