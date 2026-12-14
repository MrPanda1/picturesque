//! The operation journal on SQLite.

use std::path::{Path, PathBuf};

use picturesque_app::ports::journal::{
    FileAction, FileState, FileStep, NewOperation, OperationJournal, OperationKind, OperationState,
};
use picturesque_core::hash::ContentHash;
use picturesque_core::photo::PhotoId;
use picturesque_infra::catalog::SqliteCatalog;

fn step(seq: u32, src: &str, dst: &str, temp: Option<&str>) -> FileStep {
    FileStep {
        seq,
        action: FileAction::Move,
        src: src.into(),
        temp: temp.map(PathBuf::from),
        dst: Some(dst.into()),
        hash: ContentHash::from_bytes([seq as u8 + 1; 32]),
        size: 100 + u64::from(seq),
        state: FileState::Planned,
    }
}

fn reject(name: &str, files: Vec<FileStep>) -> NewOperation {
    NewOperation {
        kind: OperationKind::Reject,
        undoes: None,
        photo_id: Some(PhotoId(7)),
        photo_name: name.into(),
        copies: None,
        batch: None,
        files,
    }
}

#[test]
fn records_an_operation_and_its_steps() {
    let j = SqliteCatalog::open_in_memory().unwrap();
    let files = vec![
        step(
            0,
            "/r/a.CR3",
            "/x/a.CR3",
            Some("/x/a.CR3.picturesque-partial"),
        ),
        step(1, "/r/a.JPG", "/x/a.JPG", None),
    ];
    let id = j.begin(&reject("a.CR3", files.clone())).unwrap();

    let op = j.operation(id).unwrap().unwrap();
    assert_eq!(
        (op.kind, op.state, op.photo_id, op.photo_name.as_str()),
        (
            OperationKind::Reject,
            OperationState::Running,
            Some(PhotoId(7)),
            "a.CR3"
        )
    );
    assert_eq!(op.files, files);
    assert!(op.created_at.ends_with('Z'), "{}", op.created_at);

    j.set_file(id, 1, FileState::Placed).unwrap();
    j.set_state(id, OperationState::Failed, Some("disk full"))
        .unwrap();
    let op = j.operation(id).unwrap().unwrap();
    assert_eq!(op.files[1].state, FileState::Placed);
    assert_eq!(op.files[0].state, FileState::Planned);
    assert_eq!(
        (op.state, op.error.as_deref()),
        (OperationState::Failed, Some("disk full"))
    );
    assert!(j.set_file(id, 9, FileState::Done).is_err());
    assert!(j.operation(99).unwrap().is_none());
}

#[test]
fn open_operations_are_running_or_need_attention() {
    let j = SqliteCatalog::open_in_memory().unwrap();
    let ids: Vec<i64> = (0..4)
        .map(|i| j.begin(&reject(&format!("{i}.JPG"), vec![])).unwrap())
        .collect();
    j.set_state(ids[0], OperationState::Committed, None)
        .unwrap();
    j.set_state(ids[1], OperationState::Attention, Some("where"))
        .unwrap();
    j.set_state(ids[3], OperationState::Failed, None).unwrap();

    let open: Vec<i64> = j.open_operations().unwrap().iter().map(|o| o.id).collect();

    assert_eq!(open, [ids[1], ids[2]]);
}

#[test]
fn last_undoable_walks_back_through_committed_operations() {
    let j = SqliteCatalog::open_in_memory().unwrap();
    assert!(j.last_undoable().unwrap().is_none());
    let a = j.begin(&reject("a.JPG", vec![])).unwrap();
    let b = j.begin(&reject("b.JPG", vec![])).unwrap();
    let failed = j.begin(&reject("c.JPG", vec![])).unwrap();
    for id in [a, b] {
        j.set_state(id, OperationState::Committed, None).unwrap();
    }
    j.set_state(failed, OperationState::Failed, None).unwrap();
    assert_eq!(j.last_undoable().unwrap().unwrap().id, b);

    // A committed undo marks its target undone; the one before is next.
    let undo = j
        .begin(&NewOperation {
            kind: OperationKind::Undo,
            undoes: Some(b),
            ..reject("b.JPG", vec![])
        })
        .unwrap();
    assert_eq!(j.last_undoable().unwrap().unwrap().id, b);
    j.set_state(undo, OperationState::Committed, None).unwrap();

    assert_eq!(
        j.operation(b).unwrap().unwrap().state,
        OperationState::Undone
    );
    assert_eq!(j.last_undoable().unwrap().unwrap().id, a);
}

#[test]
fn dst_used_covers_destinations_and_temporary_copies() {
    let j = SqliteCatalog::open_in_memory().unwrap();
    j.begin(&reject(
        "a.JPG",
        vec![step(
            0,
            "/r/a.JPG",
            "/x/a.JPG",
            Some("/x/a.JPG.picturesque-partial"),
        )],
    ))
    .unwrap();

    for (path, used) in [
        ("/x/a.JPG", true),
        ("/x/a.JPG.picturesque-partial", true),
        ("/r/a.JPG", false),
        ("/x/b.JPG", false),
        // Windows paths do not differ by case.
        ("/X/A.jpg", cfg!(windows)),
        ("/x/A.JPG.PICTURESQUE-PARTIAL", cfg!(windows)),
    ] {
        assert_eq!(j.dst_used(Path::new(path)).unwrap(), used, "{path}");
    }
}

#[test]
fn the_schema_refuses_inconsistent_rows() {
    let j = SqliteCatalog::open_in_memory().unwrap();
    let mut no_dst = step(0, "/r/a.JPG", "/x/a.JPG", None);
    no_dst.dst = None;

    assert!(j.begin(&reject("a.JPG", vec![no_dst.clone()])).is_err());
    // Nothing of the refused operation was kept.
    assert!(j.operation(1).unwrap().is_none());
    no_dst.action = FileAction::Remove;
    assert!(j.begin(&reject("a.JPG", vec![no_dst])).is_ok());
    assert!(
        j.begin(&NewOperation {
            copies: Some(100),
            ..reject("a.JPG", vec![])
        })
        .is_err()
    );
}

#[test]
fn committed_prints_are_newest_first_since_a_time() {
    let j = SqliteCatalog::open_in_memory().unwrap();
    let print = |name: &str| NewOperation {
        kind: OperationKind::Print,
        copies: Some(1),
        batch: None,
        ..reject(name, vec![])
    };
    let ids: Vec<i64> = ["a", "b", "c", "d"]
        .iter()
        .map(|n| j.begin(&print(n)).unwrap())
        .collect();
    let rejected = j.begin(&reject("r", vec![])).unwrap();
    for id in [ids[0], ids[1], ids[3], rejected] {
        j.set_state(id, OperationState::Committed, None).unwrap();
    }
    j.set_state(ids[3], OperationState::Undone, None).unwrap();
    let listed = |since: &str, before: Option<i64>, limit: usize| -> Vec<i64> {
        j.committed_prints(since, before, limit)
            .unwrap()
            .iter()
            .map(|o| o.id)
            .collect()
    };

    // Not the running print, the undone one or the reject.
    assert_eq!(listed("", None, 10), [ids[1], ids[0]]);
    assert_eq!(listed("", None, 1), [ids[1]]);
    assert_eq!(listed("", Some(ids[1]), 10), [ids[0]]);
    assert_eq!(listed("9999-01-01T00:00:00Z", None, 10), Vec::<i64>::new());
    assert_eq!(listed("2000-01-01T00:00:00Z", None, 10).len(), 2);
}

#[test]
fn committed_prints_load_each_operations_own_files() {
    let j = SqliteCatalog::open_in_memory().unwrap();
    let step = |seq: u32, src: &str| FileStep {
        seq,
        action: FileAction::Copy,
        src: src.into(),
        temp: None,
        dst: Some(format!("/print/{seq}{src}").into()),
        hash: ContentHash::from_bytes([seq as u8; 32]),
        size: 1,
        state: FileState::Planned,
    };
    let ids: Vec<i64> = [vec![step(0, "a"), step(1, "a")], vec![step(0, "b")], vec![]]
        .into_iter()
        .map(|files| {
            let id = j
                .begin(&NewOperation {
                    kind: OperationKind::Print,
                    copies: Some(1),
                    batch: None,
                    files,
                    ..reject("x", vec![])
                })
                .unwrap();
            j.set_state(id, OperationState::Committed, None).unwrap();
            id
        })
        .collect();

    let listed = j.committed_prints("", None, 10).unwrap();

    let got: Vec<(i64, Vec<(u32, String)>)> = listed
        .iter()
        .map(|o| {
            let files = o
                .files
                .iter()
                .map(|f| (f.seq, f.src.to_string_lossy().into_owned()))
                .collect();
            (o.id, files)
        })
        .collect();
    assert_eq!(
        got,
        [
            (ids[2], vec![]),
            (ids[1], vec![(0, "b".into())]),
            (ids[0], vec![(0, "a".into()), (1, "a".into())]),
        ]
    );
}

#[test]
fn a_reject_keeps_the_print_it_belongs_to() {
    let j = SqliteCatalog::open_in_memory().unwrap();
    let print = j.begin(&reject("p.JPG", vec![])).unwrap();
    let rest = j
        .begin(&NewOperation {
            batch: Some(print),
            ..reject("r.JPG", vec![])
        })
        .unwrap();

    assert_eq!(j.operation(print).unwrap().unwrap().batch, None);
    assert_eq!(j.operation(rest).unwrap().unwrap().batch, Some(print));
}
