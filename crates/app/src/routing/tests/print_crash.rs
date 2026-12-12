//! Power loss at every write of a Print and of its Undo: the printer never
//! sees more than the copies asked for or a partial file, and the
//! original is complete in Review or in Completed.

use super::print::{print, print_station};
use super::*;

/// Prints 3 copies of the pair, or undoes that print, with a crash after
/// every possible number of writes. Returns the writes it takes.
fn crash_everywhere(case: &str, cross_volume: bool, undo_it: bool) -> usize {
    let originals = [
        ("IMG_2.CR3", &b"raw two"[..]),
        ("IMG_2.JPG", b"\xFF\xD8jpeg two\xFF\xD9"),
        ("IMG_2.CR3.xmp", b"xmp two"),
    ];
    for n in 0.. {
        let fs = if cross_volume {
            review().volume("/completed")
        } else {
            review()
        };
        let (world, api) = print_station(fs);
        let photo = id(&world, "IMG_2.CR3");
        if undo_it {
            print(&api, photo, 3).unwrap();
        }
        world.fs.crash.after(n);
        let _ = if undo_it {
            undo(&api)
        } else {
            print(&api, photo, 3)
        };
        let writes = world.fs.crash.restart();
        let case = format!("{case}, crash after {n} writes");
        let printed = files(&world, "/print");
        assert!(printed.len() <= 3, "{case}: {printed:?}");
        for name in &printed {
            assert!(name.starts_with("IMG_2_00"), "{case}: {name}");
            assert_eq!(
                at(&world, &Path::new("/print").join(name)).unwrap(),
                b"\xFF\xD8jpeg two\xFF\xD9",
                "{case}: {name} is partial"
            );
        }
        for (name, bytes) in originals {
            let full = |dir: &str| at(&world, &Path::new(dir).join(name)).as_deref() == Some(bytes);
            assert!(full("/review") || full("/completed"), "{case}: {name} lost");
            // A final name never holds a partial file.
            for dir in ["/review", "/completed"] {
                if let Some(b) = at(&world, &Path::new(dir).join(name)) {
                    assert_eq!(b, bytes, "{case}: {dir}/{name} is partial");
                }
            }
        }
        // The original leaves Review only once every copy is in Print.
        if !undo_it && !world.fs.exists(Path::new("/review/IMG_2.JPG")) {
            assert_eq!(printed.len(), 3, "{case}");
        }
        // A crash cannot roll back: an interrupted operation stays open.
        if let Some(op) = operations(&world).last()
            && writes > n
        {
            assert_ne!(op.state, OperationState::Failed, "{case}");
        }
        if writes <= n {
            let last = operations(&world).last().unwrap().state;
            assert_eq!(last, OperationState::Committed, "{case}");
            assert_eq!(printed.len(), if undo_it { 0 } else { 3 }, "{case}");
            return n;
        }
    }
    unreachable!()
}

#[test]
fn a_crash_at_any_write_of_a_print_or_its_undo_loses_nothing() {
    for (case, cross_volume, undo_it, writes) in [
        // begin, 3 × (copy, staged), 3 × (rename, done), 3 × (rename,
        // done), forget/remove, commit.
        ("print", false, false, 21),
        // As above, each move to Completed a copy, check and delete.
        ("print across volumes", true, false, 36),
        // begin, 3 × (rename, done), 3 × (remove, done), commit.
        ("undo print", false, true, 14),
        ("undo print across volumes", true, true, 29),
    ] {
        assert_eq!(
            crash_everywhere(case, cross_volume, undo_it),
            writes,
            "{case}"
        );
    }
}
