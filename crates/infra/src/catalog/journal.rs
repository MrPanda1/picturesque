//! The operation journal on SQLite (migration 0021, ADR-0020).

use std::path::Path;

use picturesque_app::ports::catalog::CatalogError;
use picturesque_app::ports::journal::{
    FileAction, FileState, FileStep, NewOperation, Operation, OperationJournal, OperationKind,
    OperationState, StepCount,
};
use picturesque_core::hash::ContentHash;
use picturesque_core::photo::PhotoId;
use rusqlite::{Connection, OptionalExtension, Row, params};

use super::{SqliteCatalog, storage};

const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%SZ', 'now')";
const OP_COLUMNS: &str =
    "id, kind, state, undoes, photo_id, photo_name, copies, error, created_at, updated_at, batch";

fn text(path: &Path) -> Result<&str, CatalogError> {
    path.to_str()
        .ok_or_else(|| storage(format!("path is not valid UTF-8: {}", path.display())))
}

fn bad(column: usize, what: &str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        column,
        rusqlite::types::Type::Text,
        format!("unknown {what}").into(),
    )
}

fn operation(row: &Row<'_>) -> rusqlite::Result<Operation> {
    let kind: String = row.get(1)?;
    let state: String = row.get(2)?;
    Ok(Operation {
        id: row.get(0)?,
        kind: OperationKind::from_name(&kind).ok_or_else(|| bad(1, "kind"))?,
        state: OperationState::from_name(&state).ok_or_else(|| bad(2, "state"))?,
        undoes: row.get(3)?,
        photo_id: row.get::<_, Option<i64>>(4)?.map(PhotoId),
        photo_name: row.get(5)?,
        copies: row.get(6)?,
        error: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
        batch: row.get(10)?,
        files: Vec::new(),
    })
}

fn file(row: &Row<'_>) -> rusqlite::Result<FileStep> {
    let action: String = row.get(1)?;
    let state: String = row.get(7)?;
    let hash: Vec<u8> = row.get(5)?;
    let hash: [u8; 32] = hash.try_into().map_err(|_| bad(5, "hash"))?;
    Ok(FileStep {
        seq: row.get(0)?,
        action: FileAction::from_name(&action).ok_or_else(|| bad(1, "action"))?,
        src: row.get::<_, String>(2)?.into(),
        temp: row.get::<_, Option<String>>(3)?.map(Into::into),
        dst: row.get::<_, Option<String>>(4)?.map(Into::into),
        hash: ContentHash::from_bytes(hash),
        size: row.get::<_, i64>(6)? as u64,
        state: FileState::from_name(&state).ok_or_else(|| bad(7, "file state"))?,
    })
}

fn load(conn: &Connection, mut op: Operation) -> Result<Operation, CatalogError> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT seq, action, src, temp, dst, hash, size, state FROM operation_file
             WHERE operation_id = ?1 ORDER BY seq",
        )
        .map_err(storage)?;
    op.files = stmt
        .query_map([op.id], file)
        .map_err(storage)?
        .collect::<Result<_, _>>()
        .map_err(storage)?;
    Ok(op)
}

fn select(conn: &Connection, filter: &str) -> Result<Vec<Operation>, CatalogError> {
    let ops: Vec<Operation> = conn
        .prepare(&format!("SELECT {OP_COLUMNS} FROM operation {filter}"))
        .map_err(storage)?
        .query_map([], operation)
        .map_err(storage)?
        .collect::<Result<_, _>>()
        .map_err(storage)?;
    ops.into_iter().map(|op| load(conn, op)).collect()
}

impl OperationJournal for SqliteCatalog {
    fn begin(&self, op: &NewOperation) -> Result<i64, CatalogError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(storage)?;
        tx.execute(
            "INSERT INTO operation (kind, state, undoes, photo_id, photo_name, copies, batch)
             VALUES (?1, 'running', ?2, ?3, ?4, ?5, ?6)",
            params![
                op.kind.as_str(),
                op.undoes,
                op.photo_id.map(|p| p.0),
                op.photo_name,
                op.copies,
                op.batch
            ],
        )
        .map_err(storage)?;
        let id = tx.last_insert_rowid();
        for f in &op.files {
            tx.execute(
                "INSERT INTO operation_file
                 (operation_id, seq, action, src, temp, dst, hash, size, state)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'planned')",
                params![
                    id,
                    f.seq,
                    f.action.as_str(),
                    text(&f.src)?,
                    f.temp.as_deref().map(text).transpose()?,
                    f.dst.as_deref().map(text).transpose()?,
                    &f.hash.as_bytes()[..],
                    f.size as i64,
                ],
            )
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)?;
        Ok(id)
    }

    fn set_file(&self, op: i64, seq: u32, state: FileState) -> Result<(), CatalogError> {
        let conn = self.conn();
        let changed = conn
            .execute(
                "UPDATE operation_file SET state = ?3 WHERE operation_id = ?1 AND seq = ?2",
                params![op, seq, state.as_str()],
            )
            .map_err(storage)?;
        if changed != 1 {
            return Err(storage(format!("operation {op} has no file {seq}")));
        }
        conn.execute(
            &format!("UPDATE operation SET updated_at = {NOW} WHERE id = ?1"),
            [op],
        )
        .map_err(storage)?;
        Ok(())
    }

    fn set_state(
        &self,
        op: i64,
        state: OperationState,
        error: Option<&str>,
    ) -> Result<(), CatalogError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(storage)?;
        let changed = tx
            .execute(
                &format!(
                    "UPDATE operation SET state = ?2, error = ?3, updated_at = {NOW} WHERE id = ?1"
                ),
                params![op, state.as_str(), error],
            )
            .map_err(storage)?;
        if changed != 1 {
            return Err(storage(format!("there is no operation {op}")));
        }
        if state == OperationState::Committed {
            tx.execute(
                &format!(
                    "UPDATE operation SET state = 'undone', updated_at = {NOW}
                     WHERE id = (SELECT undoes FROM operation WHERE id = ?1 AND kind = 'undo')"
                ),
                [op],
            )
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)
    }

    fn operation(&self, id: i64) -> Result<Option<Operation>, CatalogError> {
        let conn = self.conn();
        let op = conn
            .query_row(
                &format!("SELECT {OP_COLUMNS} FROM operation WHERE id = ?1"),
                [id],
                operation,
            )
            .optional()
            .map_err(storage)?;
        op.map(|op| load(&conn, op)).transpose()
    }

    fn open_operations(&self) -> Result<Vec<Operation>, CatalogError> {
        select(
            &self.conn(),
            "WHERE state IN ('running', 'attention') ORDER BY id",
        )
    }

    fn last_undoable(&self) -> Result<Option<Operation>, CatalogError> {
        Ok(select(
            &self.conn(),
            "WHERE state = 'committed' AND kind IN ('reject', 'print') ORDER BY id DESC LIMIT 1",
        )?
        .pop())
    }

    fn step_counts(&self) -> Result<Vec<StepCount>, CatalogError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare_cached(
                "SELECT o.kind, f.action, f.state, COUNT(*) FROM operation o
                 JOIN operation_file f ON f.operation_id = o.id
                 GROUP BY o.kind, f.action, f.state",
            )
            .map_err(storage)?;
        let rows = stmt
            .query_map([], |r| {
                let (kind, action, state): (String, String, String) =
                    (r.get(0)?, r.get(1)?, r.get(2)?);
                Ok(StepCount {
                    kind: OperationKind::from_name(&kind).ok_or_else(|| bad(0, "kind"))?,
                    action: FileAction::from_name(&action).ok_or_else(|| bad(1, "action"))?,
                    state: FileState::from_name(&state).ok_or_else(|| bad(2, "file state"))?,
                    count: r.get::<_, i64>(3)? as u64,
                })
            })
            .map_err(storage)?;
        rows.collect::<Result<_, _>>().map_err(storage)
    }

    fn committed_prints(
        &self,
        since: &str,
        before_id: Option<i64>,
        limit: usize,
    ) -> Result<Vec<Operation>, CatalogError> {
        let conn = self.conn();
        // Newest first along the rowid, stopping at the first operation
        // older than `since` (ids grow with time): no index needed, and
        // older rows are never read.
        let mut stmt = conn
            .prepare_cached(&format!(
                "SELECT {OP_COLUMNS} FROM operation WHERE (?1 IS NULL OR id < ?1)
                 ORDER BY id DESC"
            ))
            .map_err(storage)?;
        let mut ops: Vec<Operation> = Vec::new();
        for op in stmt.query_map([before_id], operation).map_err(storage)? {
            let op = op.map_err(storage)?;
            if ops.len() >= limit || op.created_at.as_str() < since {
                break;
            }
            if op.state == OperationState::Committed && op.kind == OperationKind::Print {
                ops.push(op);
            }
        }
        if ops.is_empty() {
            return Ok(ops);
        }
        // Every listed operation's files in one query; ids are integers,
        // so they go into the text as is.
        let ids: Vec<String> = ops.iter().map(|o| o.id.to_string()).collect();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT seq, action, src, temp, dst, hash, size, state, operation_id
                 FROM operation_file WHERE operation_id IN ({}) ORDER BY operation_id, seq",
                ids.join(",")
            ))
            .map_err(storage)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(8)?, file(r)?)))
            .map_err(storage)?;
        for row in rows {
            let (id, f) = row.map_err(storage)?;
            // `ops` is newest first.
            if let Ok(i) = ops.binary_search_by(|o| id.cmp(&o.id)) {
                ops[i].files.push(f);
            }
        }
        Ok(ops)
    }

    fn dst_used(&self, path: &Path) -> Result<bool, CatalogError> {
        let path = text(path)?;
        // Windows paths do not differ by case (ASCII folding, as in the
        // names this app generates).
        let query = if cfg!(windows) {
            "SELECT EXISTS (SELECT 1 FROM operation_file WHERE dst = ?1 COLLATE NOCASE)
                 OR EXISTS (SELECT 1 FROM operation_file WHERE temp = ?1 COLLATE NOCASE)"
        } else {
            "SELECT EXISTS (SELECT 1 FROM operation_file WHERE dst = ?1)
                 OR EXISTS (SELECT 1 FROM operation_file WHERE temp = ?1)"
        };
        self.conn()
            .query_row(query, [path], |r| r.get(0))
            .map_err(storage)
    }
}
