//! Collision-free file names: no action ever overwrites an existing file.

/// The first of `stem`, `stem (2)`, `stem (3)`, … for which `taken`
/// returns false. Callers check every file of the photo, so a RAW+JPEG
/// pair keeps matching names.
pub fn unique_stem(stem: &str, mut taken: impl FnMut(&str) -> bool) -> String {
    if !taken(stem) {
        return stem.to_owned();
    }
    (2u32..)
        .map(|n| format!("{stem} ({n})"))
        .find(|candidate| !taken(candidate))
        .expect("an unused name exists")
}

/// Names for `n` print copies of `<stem><ext>`: `<stem>_001<ext>`,
/// `<stem>_002<ext>`, … (three digits, more past 999), numbered from the
/// lowest `k` for which `k` to `k + n - 1` are all free, so copies of one
/// print are consecutive and continue after names already `taken`. `ext`
/// includes its dot and keeps its case.
pub fn print_names(stem: &str, ext: &str, n: usize, taken: impl Fn(&str) -> bool) -> Vec<String> {
    let name = |k: usize| format!("{stem}_{k:03}{ext}");
    let mut k = 1;
    loop {
        match (k..k + n).find(|&i| taken(&name(i))) {
            None => return (k..k + n).map(name).collect(),
            Some(used) => k = used + 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_names_are_numbered_after_names_in_use() {
        for (taken, n, expected) in [
            (&[][..], 1, &["IMG_1_001.JPG"][..]),
            (&[], 3, &["IMG_1_001.JPG", "IMG_1_002.JPG", "IMG_1_003.JPG"]),
            (&["IMG_1_001.JPG", "IMG_1_002.JPG"], 1, &["IMG_1_003.JPG"]),
            // A gap too small for every copy is skipped.
            (&["IMG_1_002.JPG"], 2, &["IMG_1_003.JPG", "IMG_1_004.JPG"]),
            (&["IMG_1_002.JPG"], 1, &["IMG_1_001.JPG"]),
        ] {
            assert_eq!(
                print_names("IMG_1", ".JPG", n, |s| taken.contains(&s)),
                expected,
                "{taken:?} {n}"
            );
        }
    }

    #[test]
    fn print_names_keep_the_extension_case_and_grow_past_999() {
        assert_eq!(print_names("a", ".jpeg", 1, |_| false), ["a_001.jpeg"]);
        let number = |s: &str| {
            s.strip_prefix("a_")?
                .strip_suffix(".jpg")?
                .parse::<u32>()
                .ok()
        };
        let taken = |s: &str| number(s).is_some_and(|k| k < 1000);
        assert_eq!(
            print_names("a", ".jpg", 2, taken),
            ["a_1000.jpg", "a_1001.jpg"]
        );
    }

    #[test]
    fn unique_stem_adds_a_counter() {
        let taken = ["IMG_1", "IMG_1 (2)"];

        assert_eq!(unique_stem("IMG_2", |s| taken.contains(&s)), "IMG_2");
        assert_eq!(unique_stem("IMG_1", |s| taken.contains(&s)), "IMG_1 (3)");
    }
}
