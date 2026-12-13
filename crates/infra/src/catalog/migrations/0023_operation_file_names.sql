-- Case-insensitive indexes for the names journaled steps write to
-- (maintainer-approved, 2026-12-12). Before a print or reprint picks a
-- name, `dst_used` asks whether any step ever wrote to it, as `dst` or
-- `temp`. On Windows that compares with COLLATE NOCASE, which the binary
-- `operation_file_dst` index cannot serve, and `temp` had no index, so
-- each candidate name scanned the whole (never pruned) table.

CREATE INDEX operation_file_dst_nocase ON operation_file (dst COLLATE NOCASE);
CREATE INDEX operation_file_temp ON operation_file (temp);
CREATE INDEX operation_file_temp_nocase ON operation_file (temp COLLATE NOCASE);
