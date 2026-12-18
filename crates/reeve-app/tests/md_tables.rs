//! The shared Markdown table fixtures against reeve-app's parser. The
//! window's page runs the same file against its own parser
//! (crates/reeve-gui/ui-tests/helpers.test.js), so the two can't drift.

use reeve_app::markdown::{cells, table};
use serde_json::Value;

fn fixtures() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/md_tables.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn rows_split_as_the_fixtures_say() {
    let f = fixtures();
    for case in f["cells"].as_array().unwrap() {
        let line = case["line"].as_str().unwrap();
        assert_eq!(cells(line), strings(&case["cells"]), "{line:?}");
    }
}

#[test]
fn tables_parse_as_the_fixtures_say() {
    let f = fixtures();
    let cases = f["tables"].as_array().unwrap();
    assert!(cases.len() >= 10);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let md = case["markdown"].as_str().unwrap();
        let lines: Vec<&str> = md.split('\n').collect();
        let got = table(&lines, 0);
        let want = &case["table"];
        if want.is_null() {
            assert!(got.is_none(), "{name}: {got:?}");
            continue;
        }
        let (t, next) = got.unwrap_or_else(|| panic!("{name}: no table"));
        assert_eq!(t.head, strings(&want["head"]), "{name}");
        let align: Vec<Option<&str>> = t.align.iter().map(|a| a.name()).collect();
        let want_align: Vec<Option<&str>> = want["align"]
            .as_array()
            .unwrap()
            .iter()
            .map(Value::as_str)
            .collect();
        assert_eq!(align, want_align, "{name}");
        let rows: Vec<Vec<String>> = want["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(strings)
            .collect();
        assert_eq!(t.rows, rows, "{name}");
        let numeric: Vec<bool> = (0..t.head.len()).map(|c| t.numeric(c)).collect();
        let want_numeric: Vec<bool> = want["numeric"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b.as_bool().unwrap())
            .collect();
        assert_eq!(numeric, want_numeric, "{name}");
        assert_eq!(next as u64, case["next"].as_u64().unwrap(), "{name}");
    }
}
