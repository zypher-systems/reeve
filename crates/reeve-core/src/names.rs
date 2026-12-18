//! Ids that become file names (orders, skills, memory notes) are one file
//! name inside their folder, whoever passes them in. An id that isn't one
//! is refused, never rewritten: rewriting maps different ids onto one file
//! (`a/b`, `a\b` and `a_b` all became `a_b`), so acting on one would act
//! on another.

/// The longest id, in bytes: with an extension it stays well under the
/// 255-byte file-name limit.
pub const MAX: usize = 200;

/// `id` is one plain file name: not empty, at most [`MAX`] bytes, no `/`,
/// `\` or NUL, not `.` or `..` and not hidden.
pub fn is_component(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX && !id.starts_with('.') && !id.contains(['/', '\\', '\0'])
}

/// `id`, when it is one file name; otherwise why it can't be an id, in
/// words for the owner or the model.
pub fn check(id: &str) -> Result<&str, String> {
    if is_component(id) {
        return Ok(id);
    }
    let why = if id.is_empty() {
        "it's empty"
    } else if id.len() > MAX {
        "it's longer than 200 bytes"
    } else if id.starts_with('.') {
        "it starts with a dot"
    } else {
        "it has a /, \\ or NUL in it"
    };
    Err(format!(
        "{:?} can't be an id: {why}. An id is one file name, so it's refused rather than changed",
        shown(id)
    ))
}

/// `id`'s file in `dir`, with `ext` (`"md"`, `"toml"`; empty for none).
/// An id that isn't one file name is refused: never another file.
pub fn file(dir: &std::path::Path, id: &str, ext: &str) -> crate::Result<std::path::PathBuf> {
    let id = check(id).map_err(crate::Error::BadId)?;
    Ok(if ext.is_empty() {
        dir.join(id)
    } else {
        dir.join(format!("{id}.{ext}"))
    })
}

/// `id` cut to about 60 bytes on a character boundary, for messages.
fn shown(id: &str) -> String {
    const SHOW: usize = 60;
    if id.len() <= SHOW {
        return id.to_string();
    }
    let mut end = SHOW;
    while !id.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &id[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_that_isnt_one_file_name_is_refused() {
        let dir = std::path::Path::new("/home/me/.reeve/orders");
        for id in [
            "/home/me/.bashrc",
            "../../.bashrc",
            "..",
            ".",
            "",
            "a/b",
            "a\\b",
            "a\0b",
            ".hidden",
        ] {
            assert!(!is_component(id), "{id:?}");
            assert!(check(id).is_err(), "{id:?}");
            assert!(matches!(file(dir, id, "md"), Err(crate::Error::BadId(_))));
        }
        for id in ["keep-journal-small", "survey-virt", "my order 2", "a_b"] {
            assert!(is_component(id));
            assert_eq!(check(id), Ok(id));
            let p = file(dir, id, "toml").unwrap();
            assert_eq!(p.parent(), Some(dir));
            assert_eq!(
                p.file_name().unwrap().to_str(),
                Some(&*format!("{id}.toml"))
            );
        }
    }

    /// `a/b`, `a\b` and `a_b` were one file: now only `a_b` is an id.
    #[test]
    fn separators_never_alias_another_id() {
        assert_eq!(check("a_b"), Ok("a_b"));
        let e = check("a/b").unwrap_err();
        assert!(e.contains("\"a/b\"") && e.contains("refused"), "{e}");
        assert!(check("a\\b").is_err());
    }

    /// The cap is in bytes, so a multi-byte id is measured in bytes too,
    /// and the refusal cuts it on a character boundary (no panic).
    #[test]
    fn the_length_cap_is_bytes_and_messages_cut_on_a_char_boundary() {
        let ok = "é".repeat(MAX / 2); // 200 bytes, 100 chars
        assert!(is_component(&ok));
        let long = "é".repeat(MAX / 2 + 1); // 202 bytes, 101 chars
        assert!(!is_component(&long));
        let e = check(&long).unwrap_err();
        assert!(e.contains("longer than 200 bytes"), "{e}");
        let odd = format!("x{}", "é".repeat(150));
        let e = check(&odd).unwrap_err();
        assert!(e.len() < 200, "{e}");
    }
}
