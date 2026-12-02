//! Ids that become file names (orders, skills, memory notes) stay one file
//! name inside their folder, whoever passes them in.

/// `id` is one plain file name: not empty, no `/`, `\` or NUL, not `.` or
/// `..` and not hidden.
pub fn is_component(id: &str) -> bool {
    !id.is_empty() && id.len() <= 200 && !id.starts_with('.') && !id.contains(['/', '\\', '\0'])
}

/// `id` as one file name: unchanged when it is one already, otherwise with
/// separators and a leading dot replaced, so joining it to a folder never
/// leaves that folder.
pub fn component(id: &str) -> String {
    if is_component(id) {
        return id.to_string();
    }
    let mut s: String = id
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | '\0') {
                '_'
            } else {
                c
            }
        })
        .collect();
    if s.starts_with('.') || s.is_empty() {
        s.insert(0, '_');
    }
    s.chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn an_id_never_leaves_its_folder() {
        let dir = Path::new("/home/me/.reeve/orders");
        for id in [
            "/home/me/.bashrc",
            "../../.bashrc",
            "..",
            ".",
            "",
            "a/b",
            "a\\b",
            ".hidden",
        ] {
            assert!(!is_component(id), "{id:?}");
            let p = dir.join(component(id));
            assert_eq!(p.parent(), Some(dir), "{id:?} → {}", p.display());
        }
        for id in ["keep-journal-small", "survey-virt", "my order 2"] {
            assert!(is_component(id));
            assert_eq!(component(id), id);
        }
    }
}
