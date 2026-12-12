-- The operation journal (ADR-0020): every Print, Reject and Undo, and each
-- file step it takes, recorded before the step happens, so an operation
-- interrupted by a crash can be finished or rolled back at startup.

CREATE TABLE operation (
    id          INTEGER PRIMARY KEY,
    kind        TEXT NOT NULL CHECK (kind IN ('reject', 'print', 'undo')),
    state       TEXT NOT NULL
                CHECK (state IN ('running', 'committed', 'failed', 'attention', 'undone')),
    -- For an undo: the operation it reverses.
    undoes      INTEGER REFERENCES operation (id),
    -- No foreign key: the photo row is removed when the operation commits,
    -- and photos live in the folder's own catalog.
    photo_id    INTEGER,
    photo_name  TEXT NOT NULL,
    copies      INTEGER CHECK (copies BETWEEN 1 AND 99),
    error       TEXT,
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX operation_open ON operation (state) WHERE state IN ('running', 'attention');

CREATE TABLE operation_file (
    operation_id INTEGER NOT NULL REFERENCES operation (id) ON DELETE CASCADE,
    seq          INTEGER NOT NULL,
    action       TEXT NOT NULL CHECK (action IN ('move', 'copy', 'remove')),
    src          TEXT NOT NULL,
    -- Where a copy is written before it is renamed to `dst`.
    temp         TEXT,
    dst          TEXT CHECK (action = 'remove' OR dst IS NOT NULL),
    -- BLAKE3 of the file's contents when planned.
    hash         BLOB NOT NULL CHECK (length(hash) = 32),
    size         INTEGER NOT NULL,
    state        TEXT NOT NULL
                 CHECK (state IN ('planned', 'staged', 'placed', 'done', 'skipped')),
    PRIMARY KEY (operation_id, seq)
) WITHOUT ROWID;

CREATE INDEX operation_file_dst ON operation_file (dst);
