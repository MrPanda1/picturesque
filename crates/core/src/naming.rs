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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_stem_adds_a_counter() {
        let taken = ["IMG_1", "IMG_1 (2)"];

        assert_eq!(unique_stem("IMG_2", |s| taken.contains(&s)), "IMG_2");
        assert_eq!(unique_stem("IMG_1", |s| taken.contains(&s)), "IMG_1 (3)");
    }
}
