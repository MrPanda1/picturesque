//! Startup recovery after a crash at every write of a Reject, a Print and
//! their Undo, and after a second crash at every write of the recovery
//! itself: every operation ends closed or waiting for the operator, no
//! file is lost or left partial, and Print never holds more copies than
//! were asked for, through finishing or cancelling too.

use super::print::{print, print_station};
use super::*;
use crate::ports::journal::{FileAction, OperationKind};
use crate::routing::{PARTIAL, partial};

/// One action to interrupt: its photo, how many copies a print asks for
/// (0 for none), and what runs before it.
struct Case {
    name: &'static str,
    cross_volume: bool,
    photo: &'static str,
    copies: u32,
    undo_it: bool,
}

/// Review with output folders, the destination on its own volume when
/// `cross_volume`.
fn fs_for(cross_volume: bool) -> MemFs {
    let fs = review();
    if cross_volume {
        fs.volume("/reject").volume("/completed")
    } else {
        fs
    }
}

/// A restart: a new `Api` over the same files and journal recovers.
pub(super) fn restart(world: &TestWorld) -> Api {
    let api = Api::new(world.context()).unwrap();
    api.recover();
    api
}

fn printed(world: &TestWorld) -> usize {
    files(world, "/print").len()
}

fn holds(world: &TestWorld, p: &Path, bytes: &[u8]) -> bool {
    at(world, p).as_deref() == Some(bytes)
}

/// Runs the case's action with a crash after `n` writes, recovery with a
/// crash after `m`, then recovery again; checks the result, then finishes
/// (`m` even) or cancels a print left waiting. Returns the writes the
/// action and the first recovery took.
fn run(case: &Case, n: usize, m: usize) -> (usize, usize) {
    let what = format!("{}, crash after {n}, then after {m}", case.name);
    let (world, api) = print_station(fs_for(case.cross_volume));
    let photo = id(&world, case.photo);
    let act = |api: &Api| {
        if case.copies > 0 {
            print(api, photo, case.copies).map(drop)
        } else {
            reject(api, photo).map(drop)
        }
    };
    if case.undo_it {
        act(&api).unwrap();
    }
    let original = world.fs.snapshot();
    let skip = operations(&world).len();
    world.fs.crash.after(n);
    let _ = if case.undo_it {
        undo(&api).map(drop)
    } else {
        act(&api)
    };
    let writes = world.fs.crash.restart();
    // Never more copies than asked for, at any point.
    let cap = case.copies.max(1) as usize;
    let mut most = printed(&world);
    world.fs.crash.after(m);
    restart(&world);
    let recovery = world.fs.crash.restart();
    most = most.max(printed(&world));
    let api = restart(&world);
    most = most.max(printed(&world));
    assert!(most <= cap, "{what}: {most} copies in Print");
    assert!(
        world
            .catalog
            .open_operations()
            .unwrap()
            .iter()
            .all(|o| o.state == OperationState::Attention),
        "{what}: still running"
    );
    let leftover: Vec<_> = world
        .fs
        .snapshot()
        .into_keys()
        .filter(|p| p.to_string_lossy().ends_with(PARTIAL))
        .collect();
    assert!(leftover.is_empty(), "{what}: {leftover:?}");
    let Some(op) = operations(&world).into_iter().nth(skip) else {
        return (writes, recovery);
    };
    // Every original is complete in exactly one place.
    let moves: Vec<_> = op
        .files
        .iter()
        .filter(|f| f.action == FileAction::Move)
        .collect();
    let mut at_dst = 0;
    for f in &moves {
        let bytes = &original[&f.src];
        let (src, dst) = (
            holds(&world, &f.src, bytes),
            holds(&world, f.dst.as_ref().unwrap(), bytes),
        );
        assert!(
            src != dst,
            "{what}: {} at src {src}, dst {dst}",
            f.src.display()
        );
        at_dst += usize::from(dst);
        assert!(!world.fs.exists(&partial(&f.src)), "{what}");
    }
    let moved = at_dst == moves.len();
    assert!(moved || at_dst == 0, "{what}: the photo was split");
    let staged = files(&world, "/staging").len();
    match (op.kind, op.state) {
        (_, OperationState::Committed) => assert!(moved, "{what}"),
        (OperationKind::Print, OperationState::Attention) => {
            assert!(!moved && printed(&world) >= 1, "{what}");
        }
        (OperationKind::Print, OperationState::Failed) => {
            assert_eq!((printed(&world), staged), (0, 0), "{what}");
        }
        (_, OperationState::Failed) => assert!(!moved, "{what}"),
        (kind, state) => panic!("{what}: {kind:?} ended {state:?}"),
    }
    if op.kind == OperationKind::Undo {
        let target = operations(&world)[skip - 1].state;
        let undone = op.state == OperationState::Committed;
        assert_eq!(target == OperationState::Undone, undone, "{what}");
        if case.copies > 0 {
            // Its copies go only once the original is back in Review.
            assert_eq!(printed(&world), if undone { 0 } else { cap }, "{what}");
        }
    }
    // The catalog follows the files at the next scan.
    api.run_imports();
    let review = Path::new("/review").join(case.photo);
    assert_eq!(
        super::catalogued(&world).contains(&case.photo.to_owned()),
        world.fs.exists(&review),
        "{what}"
    );
    if op.kind == OperationKind::Print && op.state == OperationState::Attention {
        let action = if m.is_multiple_of(2) {
            "finish"
        } else {
            "cancel"
        };
        api.call(
            "resolve_operation",
            json!({ "operation": op.id, "action": action }),
        )
        .unwrap_or_else(|e| panic!("{what}: {action}: {}", e.message));
        let (expect, state) = if action == "finish" {
            (cap, OperationState::Committed)
        } else {
            (0, OperationState::Failed)
        };
        assert_eq!(printed(&world), expect, "{what}: {action}");
        assert_eq!(operations(&world)[skip].state, state, "{what}");
        assert!(files(&world, "/staging").is_empty(), "{what}: {action}");
    }
    (writes, recovery)
}

#[test]
fn recovery_after_a_crash_at_any_write_converges() {
    let cases = [
        ("reject", "IMG_2.CR3", 0, false),
        ("undo reject", "IMG_2.CR3", 0, true),
        ("print 1", "IMG_1.JPG", 1, false),
        ("print 3", "IMG_2.CR3", 3, false),
        ("undo print", "IMG_2.CR3", 3, true),
    ];
    for cross_volume in [false, true] {
        for (name, photo, copies, undo_it) in cases {
            let case = Case {
                name,
                cross_volume,
                photo,
                copies,
                undo_it,
            };
            let mut n = 0;
            loop {
                let mut m = 0;
                let writes = loop {
                    let (writes, recovery) = run(&case, n, m);
                    if recovery <= m {
                        break writes;
                    }
                    m += 1;
                };
                if writes <= n {
                    break;
                }
                n += 1;
            }
            assert!(n > 5, "{name}: {n} writes");
        }
    }
}
