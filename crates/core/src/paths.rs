//! How two folder paths relate, compared lexically (no file-system access).

use std::path::{Component, Path, Prefix};

/// Where folder `a` lies relative to folder `b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    /// The same folder.
    Same,
    /// `a` is inside `b`.
    Inside,
    /// `a` contains `b`.
    Contains,
    /// Neither is inside the other.
    Apart,
}

/// How `a` relates to `b` after normalising both: trailing separators and
/// `.` are dropped, `..` removes the previous part, `C:` and `\\?\C:` are
/// the same drive. With `ignore_case` (Windows), letters are compared
/// without case. Links are not followed.
pub fn relation(a: &Path, b: &Path, ignore_case: bool) -> Relation {
    let (a, b) = (parts(a, ignore_case), parts(b, ignore_case));
    if a == b {
        Relation::Same
    } else if a.starts_with(&b) {
        Relation::Inside
    } else if b.starts_with(&a) {
        Relation::Contains
    } else {
        Relation::Apart
    }
}

fn parts(path: &Path, ignore_case: bool) -> Vec<String> {
    let fold = |s: &str| {
        if ignore_case {
            s.to_lowercase()
        } else {
            s.to_owned()
        }
    };
    let mut out: Vec<String> = Vec::new();
    // Parts that `..` cannot remove: the drive and the root.
    let mut fixed = 0;
    for component in path.components() {
        match component {
            Component::Prefix(p) => {
                out.push(match p.kind() {
                    Prefix::Disk(d) | Prefix::VerbatimDisk(d) => {
                        format!("{}:", char::from(d).to_ascii_lowercase())
                    }
                    _ => fold(&p.as_os_str().to_string_lossy()),
                });
                fixed = out.len();
            }
            Component::RootDir => {
                out.push("/".into());
                fixed = out.len();
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if out.len() > fixed {
                    out.pop();
                } else if fixed == 0 {
                    out.push("..".into());
                }
            }
            Component::Normal(name) => out.push(fold(&name.to_string_lossy())),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::Relation::*;
    use super::*;

    #[test]
    fn relates_folders() {
        for (a, b, ignore_case, expected) in [
            ("/shoot", "/shoot", false, Same),
            ("/shoot/", "/shoot", false, Same),
            ("/shoot/./a/..", "/shoot", false, Same),
            ("/shoot/print", "/shoot", false, Inside),
            ("/shoot", "/shoot/print", false, Contains),
            ("/shoot", "/shooting", false, Apart),
            ("/print", "/reject", false, Apart),
            ("/Shoot", "/shoot", false, Apart),
            ("/Shoot", "/shoot", true, Same),
            ("/Shoot/Print", "/shoot", true, Inside),
            ("/../shoot", "/shoot", false, Same),
        ] {
            assert_eq!(
                relation(Path::new(a), Path::new(b), ignore_case),
                expected,
                "{a} vs {b}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn relates_windows_folders() {
        for (a, b, expected) in [
            (r"C:\Review", r"c:\review\", Same),
            (r"C:\Review", r"C:/Review", Same),
            (r"\\?\C:\Review", r"C:\Review", Same),
            (r"C:\Review\Print", r"C:\REVIEW", Inside),
            (r"C:\Review\..\Print", r"C:\Print", Same),
            (r"C:\Review", r"D:\Review", Apart),
            (r"C:\", r"C:\Review", Contains),
            (r"\\server\share\Print", r"\\SERVER\share\print", Same),
        ] {
            assert_eq!(
                relation(Path::new(a), Path::new(b), true),
                expected,
                "{a} vs {b}"
            );
        }
    }
}
