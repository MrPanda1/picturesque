//! Schema migrations, embedded in the binary and applied at startup.
//!
//! `PRAGMA user_version` records how many migrations have run. Migrations
//! are append-only: never edit one that has been merged; add a new one.

use rusqlite::Connection;

/// Ordered migrations; index + 1 is the schema version.
const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_photos", include_str!("migrations/0001_photos.sql")),
    (
        "0002_settings",
        include_str!("migrations/0002_settings.sql"),
    ),
    ("0003_imports", include_str!("migrations/0003_imports.sql")),
    (
        "0004_decisions",
        include_str!("migrations/0004_decisions.sql"),
    ),
    (
        "0005_sidecars",
        include_str!("migrations/0005_sidecars.sql"),
    ),
    (
        "0006_analysis",
        include_str!("migrations/0006_analysis.sql"),
    ),
    ("0007_series", include_str!("migrations/0007_series.sql")),
    (
        "0008_series_ranking",
        include_str!("migrations/0008_series_ranking.sql"),
    ),
    (
        "0009_photo_score",
        include_str!("migrations/0009_photo_score.sql"),
    ),
    (
        "0010_photo_signals",
        include_str!("migrations/0010_photo_signals.sql"),
    ),
    (
        "0011_reject_moves",
        include_str!("migrations/0011_reject_moves.sql"),
    ),
    (
        "0012_import_pipeline",
        include_str!("migrations/0012_import_pipeline.sql"),
    ),
    (
        "0013_pipeline_only",
        include_str!("migrations/0013_pipeline_only.sql"),
    ),
    (
        "0014_auto_pick",
        include_str!("migrations/0014_auto_pick.sql"),
    ),
    (
        "0015_analysis_stale",
        include_str!("migrations/0015_analysis_stale.sql"),
    ),
    (
        "0016_auto_label",
        include_str!("migrations/0016_auto_label.sql"),
    ),
    ("0017_copies", include_str!("migrations/0017_copies.sql")),
    (
        "0018_photo_critique_score",
        include_str!("migrations/0018_photo_critique_score.sql"),
    ),
    (
        "0019_delete_originals",
        include_str!("migrations/0019_delete_originals.sql"),
    ),
    (
        "0020_delete_originals_mode",
        include_str!("migrations/0020_delete_originals_mode.sql"),
    ),
    (
        "0021_operations",
        include_str!("migrations/0021_operations.sql"),
    ),
    (
        "0022_photo_id_mark",
        include_str!("migrations/0022_photo_id_mark.sql"),
    ),
    (
        "0023_operation_file_names",
        include_str!("migrations/0023_operation_file_names.sql"),
    ),
    (
        "0024_operation_batch",
        include_str!("migrations/0024_operation_batch.sql"),
    ),
];

/// Schema version after all migrations have run.
pub const LATEST_VERSION: i64 = MIGRATIONS.len() as i64;

/// Brings the database up to [`LATEST_VERSION`], one transaction per
/// migration. Fails if the database is newer than this build.
pub fn migrate(conn: &mut Connection) -> Result<(), String> {
    let current: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|e| format!("read schema version: {e}"))?;
    if current > LATEST_VERSION {
        return Err(format!(
            "catalog schema version {current} is newer than this version of Picturesque supports ({LATEST_VERSION})"
        ));
    }
    for (index, (name, sql)) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let version = index as i64 + 1;
        let tx = conn
            .transaction()
            .map_err(|e| format!("begin migration {name}: {e}"))?;
        tx.execute_batch(sql)
            .map_err(|e| format!("migration {name}: {e}"))?;
        tx.pragma_update(None, "user_version", version)
            .map_err(|e| format!("record migration {name}: {e}"))?;
        tx.commit()
            .map_err(|e| format!("commit migration {name}: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 0/1 flag of 0019 becomes 'never' / 'ask'; no choice stays none.
    #[test]
    fn the_folder_flag_becomes_a_named_choice() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, (_, sql)) in MIGRATIONS.iter().enumerate().take(19) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as i64 + 1)
                .unwrap();
        }
        for (path, flag) in [("/a", Some(0)), ("/b", Some(1)), ("/c", None)] {
            conn.execute(
                "INSERT INTO import_source (path, delete_originals) VALUES (?1, ?2)",
                rusqlite::params![path, flag],
            )
            .unwrap();
        }

        migrate(&mut conn).unwrap();

        let choices: Vec<Option<String>> = conn
            .prepare("SELECT delete_originals FROM import_source ORDER BY path")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            choices,
            [Some("never".to_string()), Some("ask".to_string()), None]
        );
        assert!(
            conn.execute(
                "UPDATE import_source SET delete_originals = 'sometimes'",
                []
            )
            .is_err()
        );
    }

    /// 0022 starts the id mark at the highest photo id of a catalog that
    /// already has photos, so ids removed before the upgrade are not
    /// given again either.
    #[test]
    fn the_id_mark_starts_at_the_highest_photo() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, (_, sql)) in MIGRATIONS.iter().enumerate().take(21) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as i64 + 1)
                .unwrap();
        }
        conn.execute_batch("INSERT INTO photo (id) VALUES (3), (7)")
            .unwrap();

        migrate(&mut conn).unwrap();

        let mark: i64 = conn
            .query_row("SELECT last_id FROM photo_id_mark", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mark, 7);
        // Any insert moves the mark, also one that names its id.
        conn.execute_batch("INSERT INTO photo (id) VALUES (9); DELETE FROM photo WHERE id = 9")
            .unwrap();
        let mark: i64 = conn
            .query_row("SELECT last_id FROM photo_id_mark", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mark, 9);
    }

    /// 0023: the name checks of `dst_used` use an index on both
    /// platforms' comparisons, never a scan of `operation_file`.
    #[test]
    fn journaled_name_checks_use_an_index() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        for query in [
            "SELECT 1 FROM operation_file WHERE dst = ?1 COLLATE NOCASE",
            "SELECT 1 FROM operation_file WHERE temp = ?1 COLLATE NOCASE",
            "SELECT 1 FROM operation_file WHERE dst = ?1",
            "SELECT 1 FROM operation_file WHERE temp = ?1",
        ] {
            let plan: Vec<String> = conn
                .prepare(&format!("EXPLAIN QUERY PLAN {query}"))
                .unwrap()
                .query_map(["x"], |r| r.get::<_, String>(3))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            assert!(
                plan.iter()
                    .any(|d| d.contains("USING") && d.contains("INDEX")),
                "{query}: {plan:?}"
            );
        }
    }
}
