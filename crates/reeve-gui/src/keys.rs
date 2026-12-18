//! The keyboard-shortcuts sheet's table: reeve-app's, the one the TUI's
//! `/help` draws, with the window's keys.

/// The window's keys and commands, for its `?` sheet.
#[tauri::command]
pub fn keys() -> serde_json::Value {
    reeve_app::help::gui_json()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// The page tests' copy of the table (`ui-tests/keys.js`) is the
    /// window's, so they test the sheet it really gets. After a change to
    /// the table, write it again with `REEVE_BLESS=1 cargo test -p
    /// reeve-gui keys` and read the diff.
    #[test]
    fn the_page_tests_have_the_real_table() {
        let want = format!(
            "// Written by `REEVE_BLESS=1 cargo test -p reeve-gui keys` (src/keys.rs):\n// the table the window's `keys` command returns.\nconst KEYS = {};\n",
            serde_json::to_string_pretty(&super::keys()).unwrap()
        );
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui-tests/keys.js");
        if std::env::var_os("REEVE_BLESS").is_some_and(|v| !v.is_empty()) {
            std::fs::write(&path, &want).unwrap();
            return;
        }
        let got = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            got == want,
            "{} is out of date: REEVE_BLESS=1 cargo test -p reeve-gui keys",
            path.display()
        );
    }
}
