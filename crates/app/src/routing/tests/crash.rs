//! Power loss at every write of a Reject and of its Undo: no file is lost,
//! no partial file has a final name, and the journal never claims more
//! than the files show. Recovery at startup works from this state.

use std::collections::BTreeMap;

use super::*;
use crate::ports::journal::FileStep;
use crate::testing::fake_hash;

/// Asserts what must hold after a crash, whatever the moment. `original`
/// maps each file's journaled source to its bytes.
fn consistent(world: &TestWorld, case: &str, skip: usize, original: &BTreeMap<PathBuf, Vec<u8>>) {
    let Some(op) = operations(world).into_iter().nth(skip) else {
        // It stopped before the operation was journaled.
        return;
    };
    assert_ne!(
        op.state,
        OperationState::Failed,
        "{case}: a crash cannot roll back"
    );
    for f in &op.files {
        let FileStep { src, dst, temp, .. } = f;
        let (dst, temp) = (dst.as_ref().unwrap(), temp.as_ref().unwrap());
        let bytes = &original[src];
        let full = |p: &Path| at(world, p).as_ref() == Some(bytes);
        // Nothing lost: the file is complete at its source or destination.
        assert!(full(src) || full(dst), "{case}: {} lost", src.display());
        // A final name never holds a partial file.
        for p in [src, dst] {
            if let Some(b) = at(world, p) {
                assert_eq!(&b, bytes, "{case}: {} is partial", p.display());
            }
        }
        // The journal is never ahead of the files.
        match f.state {
            FileState::Planned | FileState::Skipped => {}
            FileState::Staged => assert!(full(temp) || full(dst), "{case}: staged"),
            FileState::Placed => assert!(full(dst), "{case}: placed"),
            FileState::Done => assert!(full(dst) && !world.fs.exists(src), "{case}: done"),
        }
        assert_eq!(f.hash, fake_hash(bytes), "{case}");
    }
    if op.state == OperationState::Committed {
        assert!(
            op.files.iter().all(|f| f.state == FileState::Done),
            "{case}"
        );
    }
}

/// Runs `action` with a crash after every possible number of writes, on a
/// fresh station each time, and checks what is left. Returns how many
/// writes the action takes without a crash.
fn crash_everywhere(
    case: &str,
    fs: fn() -> MemFs,
    prepare: fn(&TestWorld, &Api),
    action: fn(&TestWorld, &Api),
) -> usize {
    for n in 0.. {
        let (world, api) = station(fs());
        prepare(&world, &api);
        let original: BTreeMap<PathBuf, Vec<u8>> = world.fs.snapshot().into_iter().collect();
        let ops_before = operations(&world).len();
        world.fs.crash.after(n);
        action(&world, &api);
        let writes = world.fs.crash.restart();
        let case = format!("{case}, crash after {n} writes");
        // Map each journaled source to its bytes before the action.
        let sources: BTreeMap<PathBuf, Vec<u8>> = operations(&world)
            .iter()
            .skip(ops_before)
            .flat_map(|o| o.files.iter())
            .map(|f| (f.src.clone(), original[&f.src].clone()))
            .collect();
        consistent(&world, &case, ops_before, &sources);
        // Nothing else changed: other photos, other folders.
        let after = world.fs.snapshot();
        for (p, b) in &original {
            if !sources.contains_key(p) {
                assert_eq!(after.get(p), Some(b), "{case}: {} changed", p.display());
            }
        }
        if writes <= n {
            // It finished without hitting the crash.
            assert_eq!(
                operations(&world).last().unwrap().state,
                OperationState::Committed
            );
            return n;
        }
    }
    unreachable!()
}

fn same_volume() -> MemFs {
    review()
}

fn across_volumes() -> MemFs {
    review().volume("/reject")
}

fn reject_pair(world: &TestWorld, api: &Api) {
    let _ = reject(api, id(world, "IMG_2.CR3"));
}

fn rejected_pair(world: &TestWorld, api: &Api) {
    reject_pair(world, api);
    assert_eq!(operations(world)[0].state, OperationState::Committed);
}

fn undo_it(_: &TestWorld, api: &Api) {
    let _ = undo(api);
}

#[test]
fn a_crash_at_any_write_loses_nothing() {
    let none: fn(&TestWorld, &Api) = |_, _| {};
    for (case, fs, prepare, action, writes) in [
        // begin, 3 × (rename + done), forget/remove, commit.
        (
            "reject",
            same_volume as fn() -> MemFs,
            none,
            reject_pair as fn(&TestWorld, &Api),
            9,
        ),
        // begin, 3 × (rename refused, copy, staged, rename, placed,
        // remove, done), forget/remove, commit.
        (
            "reject across volumes",
            across_volumes,
            none,
            reject_pair,
            24,
        ),
        // As for reject, without a catalog row to remove.
        ("undo", same_volume, rejected_pair, undo_it, 8),
        (
            "undo across volumes",
            across_volumes,
            rejected_pair,
            undo_it,
            23,
        ),
    ] {
        assert_eq!(
            crash_everywhere(case, fs, prepare, action),
            writes,
            "{case}"
        );
    }
}
