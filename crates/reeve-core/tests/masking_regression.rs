//! What the masker lets reach the model provider. Every check here uses
//! public API only, and each failure starts its message with
//! `MASKING-REGRESSION:`.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use reeve_core::agent::{Agent, ApprovalRequest, Approver, Decision};
use reeve_core::config::Config;
use reeve_core::llm::{AssistantToolCall, CompletionRequest, Message, ReplayProvider, StreamDelta};
use reeve_core::privacy::{Level, Masker};

fn masker() -> Masker {
    Masker::with(Level::Standard, Some("zypher".into()), None, &[])
}

/// Fail with the line a CI log is searched for, and what's around the
/// secret where it showed.
fn check(what: &str, secret: &str, sent: &str) {
    let Some(at) = sent.find(secret) else {
        return;
    };
    let near = |i: usize| {
        (0..=i)
            .rev()
            .find(|&j| sent.is_char_boundary(j))
            .unwrap_or(0)
    };
    let from = near(at.saturating_sub(120));
    let to = near((at + secret.len() + 120).min(sent.len()));
    panic!(
        "MASKING-REGRESSION: {what}: `{secret}` reaches the provider in: …{}…",
        &sent[from..to]
    );
}

/// A secret found by its context (`DB_PASSWORD=x`) is masked when it
/// turns up again without it: a file it was written into, read back.
#[test]
fn a_known_secret_stays_masked_without_its_context() {
    let pw = "Kq7wZ2mXb9TrLp";
    let mut m = masker();
    let first = m.mask(&format!("my DB_PASSWORD={pw}"));
    check("the assignment itself", pw, &first);
    for later in [
        pw.to_string(),
        format!("     1\t{pw}\n"),
        format!("+{pw}\n-old"),
    ] {
        check("the value without its context", pw, &m.mask(&later));
    }
}

/// A call the model wrote with a placeholder, restored to run, and sent
/// again as part of the transcript, is masked again.
#[test]
fn a_restored_call_sent_again_is_masked() {
    let pw = "Kq7wZ2mXb9TrLp";
    let mut m = masker();
    let shown = m.mask(&format!("DB_PASSWORD={pw}"));
    let placeholder = shown.trim_start_matches("DB_PASSWORD=").to_string();
    let call = AssistantToolCall {
        id: "c1".into(),
        name: "fs_write".into(),
        arguments: serde_json::json!({"path": "~/pw.txt", "content": placeholder}).to_string(),
    };
    let run = m
        .restore_call(&call)
        .unwrap_or_else(|e| panic!("MASKING-REGRESSION: the call was refused: {e}"));
    let mut req = CompletionRequest {
        model: "m".into(),
        system: None,
        messages: vec![
            Message {
                tool_calls: Some(vec![AssistantToolCall {
                    arguments: run,
                    ..call
                }]),
                ..Message::new("assistant", "")
            },
            Message {
                tool_call_id: Some("c1".into()),
                ..Message::new("tool", format!("     1\t{pw}\n"))
            },
        ],
        tools: vec![],
        max_tokens: None,
        reasoning: None,
        route: None,
    };
    m.mask_request(&mut req);
    check("the transcript sent again", pw, &format!("{req:?}"));
}

/// An assigned value is masked whole, symbols and spaces included.
#[test]
fn assigned_values_are_masked_whole() {
    for (text, rest) in [
        (r#""password": "Kx9#mP2$vL8@qR5!""#, "Kx9#mP2$vL8@qR5!"),
        ("DB_PASSWORD=Xk3J9qPz;7LmN2vR4tKw8", "7LmN2vR4tKw8"),
        ("password: hunter#2isMyPass", "2isMyPass"),
        (
            r#"PASSWORD="correct horse battery staple""#,
            "horse battery staple",
        ),
        (r#"token = "Xk3J9qPz 7LmN2vR4tKw8""#, "7LmN2vR4tKw8"),
    ] {
        check("part of an assigned value", rest, &masker().mask(text));
    }
}

/// A bare value with `<` or `>` in it, and a quoted one with an escaped
/// quote, are masked whole; the escaped one is known later as it reads.
#[test]
fn values_with_angle_brackets_and_escaped_quotes_are_masked_whole() {
    for (text, rest) in [
        ("DB_PASSWORD=Kq7wZ2<mXb9TrLp", "mXb9TrLp"),
        ("DB_PASSWORD=Kq7wZ2>mXb9TrLp", "mXb9TrLp"),
        (r#"{"password":"Kq7wZ2\"mXb9TrLp"}"#, "mXb9TrLp"),
        (r"PASSWORD='Kq7wZ2\'mXb9TrLp'", "mXb9TrLp"),
        ("wpa_passphrase HomeNet Kq7wZ2<mXb9TrLp", "mXb9TrLp"),
        ("https://me:Kq7wZ2<mXb9TrLp@db.example.org/", "mXb9TrLp"),
    ] {
        let mut m = masker();
        let out = m.mask(text);
        check("part of an assigned value", rest, &out);
        check("its first part", "Kq7wZ2", &out);
        if m.unmask(&out, true) != text {
            panic!("MASKING-REGRESSION: `{text}` doesn't restore whole from `{out}`");
        }
    }
    let mut m = masker();
    m.mask(r#"{"password":"Kq7wZ2\"mXb9TrLp"}"#);
    check(
        "an escaped value read later as it reads",
        "Kq7wZ2\"mXb9TrLp",
        &m.mask("     1\tKq7wZ2\"mXb9TrLp\n"),
    );
}

/// A short password found by its context (`.netrc`, `.pgpass`) is masked
/// when it turns up again on its own.
#[test]
fn a_short_known_secret_stays_masked_without_its_context() {
    for (first, pw) in [
        ("machine example.org login me password pw42", "pw42"),
        ("db.example.org:5432:app:me:pw4x2", "pw4x2"),
        ("https://me:pw4@db.example.org/", "pw4"),
    ] {
        let mut m = masker();
        check("the credential itself", pw, &m.mask(first));
        for later in [
            pw.to_string(),
            format!("     1\t{pw}\n"),
            format!("is ({pw})."),
        ] {
            check("a short value without its context", pw, &m.mask(&later));
        }
        // Inside a longer word it's a different word.
        let word = format!("x{pw}y");
        let out = m.mask(&word);
        if out != word {
            panic!("MASKING-REGRESSION: `{word}` was masked inside a word: `{out}`");
        }
    }
}

/// A `.pgpass` password is the whole rest of its line, a passphrase with
/// spaces too.
#[test]
fn a_pgpass_passphrase_with_spaces_is_masked_whole() {
    for text in [
        "db.example.com:5432:app:me:correct horse battery",
        "    3  db.example.com:5432:app:me:correct horse battery  \n",
        "db.example.com:5432:app:me:correct\thorse battery\r\n",
    ] {
        let mut m = masker();
        let out = m.mask(text);
        check("a pgpass passphrase", "horse battery", &out);
        check("a pgpass passphrase", "battery", &out);
        if m.unmask(&out, true) != text {
            panic!("MASKING-REGRESSION: `{text:?}` doesn't restore whole from `{out:?}`");
        }
    }
}

/// Mask `text` in a fresh session; fail if `rest` shows, or if the
/// masked text doesn't restore to it.
fn masked_whole(what: &str, text: &str, rest: &str) {
    let mut m = masker();
    let out = m.mask(text);
    check(what, rest, &out);
    if m.unmask(&out, true) != text {
        panic!("MASKING-REGRESSION: `{text:?}` doesn't restore whole from `{out:?}`");
    }
}

/// A `.pgpass` line whose names are hex letters (`db`, `dead`, `cafe`)
/// and whose password is hex (`openssl rand -hex`) isn't an IPv6 address.
#[test]
fn a_hex_pgpass_line_is_masked() {
    for text in [
        "db:5432:dead:beef:0123456789abcdef0123",
        "cafe:5432:abc:dba:0123456789abcdef",
        "     4\tdb:5432:dead:beef:0123456789abcdef0123",
    ] {
        masked_whole("a hex pgpass password", text, "0123456789abcdef");
    }
}

/// JSON inside a JSON string (`kubectl`'s last applied configuration):
/// the escaped key and the escaped value are read one level down.
#[test]
fn json_inside_a_json_string_is_masked() {
    for text in [
        r#"{"cfg":"{\"password\":\"Kq7wZ2mXb9TrLp\"}"}"#,
        r#"kubectl.kubernetes.io/last-applied-configuration: {"stringData":{\"DB_PASSWORD\":\"Kq7wZ2mXb9TrLp\"}}"#,
        r#"{"cfg":"{\"password\":\"Kq7wZ2\\\"mXb9TrLp\"}"}"#,
        r#"{"a":"{\"b\":\"{\\\"token\\\":\\\"Kq7wZ2mXb9TrLp\\\"}\"}"}"#,
    ] {
        masked_whole("a value inside a JSON string", text, "mXb9TrLp");
    }
}

/// A quote early in a bare value, a quote before `>`, a non-breaking
/// space, a newline inside a closed quoted value: the value is masked
/// whole.
#[test]
fn values_with_early_quotes_and_odd_whitespace_are_masked_whole() {
    for (text, rest) in [
        ("PASSWORD=Kq7\"wZ2mXb9TrLp", "wZ2mXb9TrLp"),
        ("PASSWORD=ab'cdefghij", "cdefghij"),
        ("PASSWORD=it's-Kq7wZ2mXb9", "Kq7wZ2mXb9"),
        ("wpa_passphrase home Kq7\"wZ2mXb9TrLp", "wZ2mXb9TrLp"),
        ("PASSWORD=Kq7wZ2\"><mXb9TrLp", "mXb9TrLp"),
        ("PASSWORD=Kq7wZ2\u{a0}mXb9TrLp", "mXb9TrLp"),
        ("PASSWORD=\"Kq7wZ2\nmXb9TrLp\"", "mXb9TrLp"),
        ("PASSWORD=<<!!>>##", "<<!!>>##"),
        ("'password' => 'Kq7wZ2mXb9',", "Kq7wZ2mXb9"),
        ("PASSWORD=$ecretKq7wZ2", "ecretKq7wZ2"),
        ("PASSWORD={Kq7wZ2mXb9}", "Kq7wZ2mXb9"),
        ("PASSWORD=%Kq7wZ2mXb9", "Kq7wZ2mXb9"),
    ] {
        masked_whole("part of an assigned value", text, rest);
    }
}

/// `.netrc` with CRLF line ends, `login me password x` on a line of its
/// own, and a quoted passphrase.
#[test]
fn netrc_layouts_are_masked() {
    for (text, rest) in [
        (
            "machine h\r\n  login me\r\n  password Kq7wZ2mXb9\r\n",
            "Kq7wZ2mXb9",
        ),
        (
            "machine example.org\n    login me password Kq7wZ2mXb9\n",
            "Kq7wZ2mXb9",
        ),
        (
            "machine h login me password \"correct horse battery\"\n",
            "horse battery",
        ),
    ] {
        masked_whole("a netrc password", text, rest);
    }
}

/// A URL password holding a `/` or an `@` that wasn't percent-encoded
/// runs to the `@` before the host.
#[test]
fn url_passwords_with_slashes_and_ats_are_masked_whole() {
    for (text, rest) in [
        ("redis://u:p@ss/w0rdKq7@host:6379", "w0rdKq7"),
        ("postgres://u:ab/cdKq7wZ2@host/db", "cdKq7wZ2"),
        ("https://me:Kq7wZ2mXb9@<ip1>/", "Kq7wZ2mXb9"),
    ] {
        masked_whole("part of a URL password", text, rest);
    }
}

/// A known secret that turns up again escaped, as JSON or a shell string
/// writes it, is still that secret.
#[test]
fn a_known_secret_is_masked_when_it_turns_up_escaped() {
    for (first, later, rest) in [
        (
            "DB_PASSWORD=Kq7wZ2\"mXb9TrLp\n",
            r#"{"dsn":"host=db user=app pw Kq7wZ2\"mXb9TrLp"}"#,
            "mXb9TrLp",
        ),
        (
            r"PASSWORD=Kq7wZ2\mXb9TrLp",
            r#"{"v":"Kq7wZ2\\mXb9TrLp"}"#,
            "mXb9TrLp",
        ),
    ] {
        let mut m = masker();
        check("the secret itself", rest, &m.mask(first));
        let out = m.mask(later);
        check("the secret escaped, later", rest, &out);
        if m.unmask(&out, true) != later {
            panic!("MASKING-REGRESSION: `{later}` doesn't restore whole from `{out}`");
        }
    }
}

/// A single-quoted value with a shell's `'\''` or YAML's `''` in it runs
/// on past that quote; `wpa_passphrase` counts its 8-character minimum
/// over the whole quoted word.
#[test]
fn single_quoted_values_with_joined_quotes_are_masked_whole() {
    for text in [
        r"export DB_PASSWORD='Kq7wZ2'\''mXb9TrLp'",
        r"psk='Kq7wZ2'\''mXb9TrLp'",
        "password: 'Kq7wZ2''mXb9TrLp'",
        r"wpa_passphrase MyNet 'Kq7wZ2'\''mXb9TrLp'",
    ] {
        masked_whole("part of a single-quoted value", text, "mXb9TrLp");
        let mut m = masker();
        check("its first part", "Kq7wZ2", &m.mask(text));
        check(
            "the value as it reads, later",
            "mXb9TrLp",
            &m.mask("     1\tKq7wZ2'mXb9TrLp\n"),
        );
    }
    // In a shell's single quotes a backslash is a character of its own.
    let mut m = masker();
    let text = r"export DB_PASSWORD='Kq7wZ2mXb9TrLp\' && run";
    let out = m.mask(text);
    check("a value ending in a backslash", "mXb9TrLp", &out);
    if !out.ends_with("' && run") {
        panic!("MASKING-REGRESSION: `{text}` masked past its closing quote: `{out}`");
    }
    check(
        "a value ending in a backslash, later",
        "mXb9TrLp",
        &m.mask("Kq7wZ2mXb9TrLp\\ again"),
    );
}

/// A bare value ends only at whitespace: a quote inside it before `/`,
/// `,`, `)` or `;` doesn't end it.
#[test]
fn a_bare_value_runs_past_a_quote_inside_it() {
    for text in [
        "DB_PASSWORD=Kq7wZ2'/mXb9TrLp",
        "  password: Kq7wZ2\",mXb9TrLp",
        "API_KEY=Kq7wZ2\")mXb9TrLp",
        "psk=Kq7wZ2'];mXb9TrLp",
        "wpa_passphrase MyNet Kq7wZ2\",mXb9TrLp",
    ] {
        masked_whole("part of a bare value", text, "mXb9TrLp");
    }
}

/// A URL password with a `#` or `?` in it that wasn't percent-encoded.
#[test]
fn url_passwords_with_hashes_and_question_marks_are_masked_whole() {
    for text in [
        "postgres://me:Kq7wZ2#mXb9TrLp@db.example.com/app",
        "postgres://me:Kq7wZ2?mXb9TrLp@db.example.com/app",
        "postgres://me:23?;K52#mXb9@db.example.com/app",
        "redis://me:Kq7wZ2mXb9TrLp#@db.example.com/",
    ] {
        let mut m = masker();
        let out = m.mask(text);
        check("part of a URL password", "Kq7wZ2", &out);
        check("part of a URL password", "mXb9", &out);
        if m.unmask(&out, true) != text {
            panic!("MASKING-REGRESSION: `{text}` doesn't restore whole from `{out}`");
        }
    }
}

/// A registered secret is masked without its context however short or
/// long: a single-case word as a whole token, two characters with a
/// letter and a digit, and one over 256 bytes.
#[test]
fn short_single_case_and_long_known_secrets_stay_masked() {
    let long = format!("Kq7wZ2{}", "mXb9TrLp".repeat(40));
    for (first, pw) in [
        (
            "machine h.example login me password qzvk".to_string(),
            "qzvk",
        ),
        ("https://me:hjkqz@example.org/".to_string(), "hjkqz"),
        ("https://me:Z9@example.org/".to_string(), "Z9"),
        (format!("DB_PASSWORD={long}"), long.as_str()),
    ] {
        let mut m = masker();
        check("the credential itself", pw, &m.mask(&first));
        for later in [format!("echo {pw}"), format!("pin {pw}\n"), pw.to_string()] {
            check("a known secret without its context", pw, &m.mask(&later));
        }
    }
    // Part of the long one is still part of it.
    let mut m = masker();
    m.mask(&format!("DB_PASSWORD={long}"));
    check(
        "the start of a long known secret",
        "mXb9TrLpmXb9TrLp",
        &m.mask(&format!("x {} y", &long[..120])),
    );
}

/// A long, unpatterned secret of `n` letters and digits.
fn long_secret(n: usize) -> String {
    const ABC: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            ABC[(x % ABC.len() as u64) as usize] as char
        })
        .collect()
}

/// Fail if any run of six characters of `secret` is in `sent`.
fn no_part_of(what: &str, secret: &str, sent: &str) {
    for i in 0..=secret.len() - 6 {
        check(what, &secret[i..i + 6], sent);
    }
}

/// A secret over 256 bytes, read back cut short: a capped read keeps the
/// head and the tail of long output with a marker between, and a search
/// shows a start or end of it. None of it is sent.
#[test]
fn a_long_known_secret_cut_short_stays_masked() {
    for n in [300, 1000] {
        let v = long_secret(n);
        let mut m = masker();
        check(
            "the credential itself",
            &v[..6],
            &m.mask(&format!("DB_PASSWORD={v}")),
        );
        let cut = "\n… [40 lines omitted] …\n";
        for (what, text) in [
            (
                "its head",
                format!("{}{cut}tail of the output\n", &v[..100]),
            ),
            (
                "its tail",
                format!("head of the output{cut}{}", &v[n - 100..]),
            ),
            (
                "its head and tail",
                format!("{}{cut}{}\n", &v[..100], &v[n - 100..]),
            ),
        ] {
            let out = m.mask(&text);
            no_part_of(&format!("{n} bytes, {what}"), &v, &out);
            if m.unmask(&out, true) != text {
                panic!("MASKING-REGRESSION: `{text}` doesn't restore whole from `{out}`");
            }
        }
        for k in [10, 40] {
            for (what, piece) in [("start", &v[..k]), ("end", &v[n - k..])] {
                let out = m.mask(&format!("match: {piece}\n"));
                no_part_of(&format!("a {what} of {k} of {n} bytes"), &v, &out);
            }
        }
    }
}

/// A secret first seen escaped is masked when it turns up as it reads,
/// and one first seen plain when it turns up escaped twice.
#[test]
fn decoded_and_twice_escaped_spellings_stay_masked() {
    for (first, later) in [
        (r#"{"password":"Kq7wZ2\/mXb9TrLp"}"#, "Kq7wZ2/mXb9TrLp"),
        (r#"{"password":"Kq7wZ2\tmXb9TrLp"}"#, "Kq7wZ2\tmXb9TrLp"),
        (r#"{"password":"Kq7wZ2AmXb9TrLp"}"#, "Kq7wZ2AmXb9TrLp"),
        (
            r"db.example.com:5432:app:me:Kq7wZ2\:mXb9TrLp",
            "Kq7wZ2:mXb9TrLp",
        ),
        (
            r#"export DB_PASSWORD="Kq7wZ2\$mXb9TrLp""#,
            "Kq7wZ2$mXb9TrLp",
        ),
        (
            "postgres://me:Kq7wZ2%40mXb9TrLp@db.example.com/app",
            "Kq7wZ2@mXb9TrLp",
        ),
        (
            "machine h login me password Kq7wZ2\\\"mXb9TrLp",
            r#"{"a":"{\"v\":\"Kq7wZ2\\\\\\\"mXb9TrLp\"}"}"#,
        ),
    ] {
        let mut m = masker();
        check("the secret itself", "mXb9TrLp", &m.mask(first));
        check("another spelling of it, later", "mXb9TrLp", &m.mask(later));
    }
}

/// Two known secrets that overlap in the text are masked together.
#[test]
fn overlapping_known_secrets_are_masked_together() {
    let mut m = masker();
    m.mask("DB_PASSWORD=Kq7wZ2mXb9");
    m.mask("API_TOKEN=mXb9TrLp77");
    let text = "x Kq7wZ2mXb9TrLp77 y";
    let out = m.mask(text);
    check("the second of two overlapping secrets", "TrLp77", &out);
    check("the first of two overlapping secrets", "Kq7wZ2", &out);
    if m.unmask(&out, true) != text {
        panic!("MASKING-REGRESSION: `{text}` doesn't restore whole from `{out}`");
    }
}

/// JSON nested three and four levels deep, an escaped quote in the value;
/// a quoted value that spans lines past 256 characters.
#[test]
fn deeply_nested_and_long_quoted_values_are_masked_whole() {
    let mut text = serde_json::json!({"password": "Kq7wZ2\"mXb9TrLp"}).to_string();
    for key in ["a", "b", "c"] {
        text = serde_json::json!({ key: text }).to_string();
        masked_whole("a value nested in JSON strings", &text, "mXb9TrLp");
    }
    let long = format!(
        "{{\"password\":\"Kq7wZ2\\\"{}\nmXb9TrLp\"}}",
        "a".repeat(260)
    );
    masked_whole("a quoted value across lines", &long, "mXb9TrLp");
}

/// A password glued to a redirect (`KEY=x>>.env`) is known on its own
/// afterwards, not only with the redirect.
#[test]
fn a_value_before_a_redirect_is_known_on_its_own() {
    for first in [
        "echo PASSWORD=Kq7wZ2mXb9TrLp>>.env",
        "TOKEN=Kq7wZ2mXb9TrLp>file",
        "<a href=\"/reset?token=Kq7wZ2mXb9TrLp\">Reset</a>",
    ] {
        let mut m = masker();
        check("the value", "Kq7wZ2mXb9TrLp", &m.mask(first));
        check(
            "the value alone, later",
            "Kq7wZ2mXb9TrLp",
            &m.mask("cat .env says: Kq7wZ2mXb9TrLp"),
        );
    }
}

/// Credential files whose passwords aren't random.
#[test]
fn credential_files_are_masked() {
    let pw = "Ab3dE6gH9jK2mN";
    for text in [
        format!("psk={pw}"),
        format!("wpa_psk={pw}"),
        format!("wep-key0={pw}"),
        format!("pass = {pw}"),
        format!("smb_pass={pw}"),
        format!("machine example.org login me password {pw}"),
        format!("machine example.org\n  login me\n  password {pw}\n"),
        format!("db.example.org:5432:app:me:{pw}"),
        format!("wpa_passphrase HomeNet {pw}"),
    ] {
        check("a credential file's password", pw, &masker().mask(&text));
    }
    // What sits near them and isn't a password stays readable.
    for keep in [
        "password    include       system-auth",
        "PASS_MAX_DAYS   99999",
        "bypass=hunter2hunter2",
        "sudo passwd alice",
        "psk=${WIFI_PSK}",
    ] {
        let mut m = masker();
        assert_eq!(m.mask(keep), keep, "{keep}");
    }
}

/// Text that must come back as it was, with no secret left known after
/// it.
fn readable(m: &mut Masker, what: &str, text: &str) {
    let out = m.mask(text);
    assert!(
        out == text,
        "MASKING-REGRESSION: {what}: `{text}` is masked as `{out}`"
    );
}

/// libpq's Unix-socket URLs: an empty host, or a percent-encoded path.
#[test]
fn socket_url_passwords_are_masked() {
    let pw = "Kq7wZ2mXb9";
    for text in [
        format!("postgresql://me:{pw}@/mydb?host=/var/run/postgresql"),
        format!("postgresql://me:{pw}@%2Fvar%2Frun%2Fpostgresql/mydb"),
    ] {
        check("a socket URL's password", pw, &masker().mask(&text));
    }
}

/// A known secret with spaces that turns up again after a name whose
/// rule reads only its first word is masked whole.
#[test]
fn a_known_secret_with_spaces_is_not_split_by_a_rule() {
    for (first, pw) in [
        ("PASSWORD=\"correct horse battery\"", "horse battery"),
        ("PASSWORD=\"Kq7wZ2 mXb9TrLp\"", "mXb9TrLp"),
    ] {
        let mut m = masker();
        m.mask(first);
        let whole = first.split('"').nth(1).unwrap();
        for later in [
            format!("echo password={whole}"),
            format!("set token={whole} now"),
            format!("log: db:5432:app:me:{whole} (bad)"),
            format!("machine h login me password {whole}"),
        ] {
            check("a known secret's tail", pw, &m.mask(&later));
        }
    }
}

/// A Rust or TypeScript field's type, written with a space after a comma
/// as rustfmt and prettier write it, isn't a value, and its name isn't a
/// secret afterwards.
#[test]
fn field_types_with_spaces_are_not_secrets() {
    let mut m = masker();
    for text in [
        "    password: HashMap<String, Vec<u8>>,",
        "    secret: BTreeMap<String, u32>,",
        "    token: Result<Token, Error>,",
        "  api_key: Record<string, string>;",
        "    password: Box<dyn Error + Send>,",
        "let m: HashMap<u8,u8> = HashMap::new();",
        "use std::collections::BTreeMap;",
        "fn f() -> Result<(), Box<dyn Error>> { Ok(()) }",
    ] {
        readable(&mut m, "a field's type", text);
    }
    assert!(
        m.entries()
            .iter()
            .all(|e| !e.placeholder.starts_with("<secret")),
        "MASKING-REGRESSION: a type is kept as a secret: {:?}",
        m.entries()
    );
}

/// A placeholder in documentation (`API_KEY=<your-api-key>`) isn't a
/// secret, and later text holding it (an XML `<password>` tag) stays
/// readable. A value in angle brackets is still one.
#[test]
fn documentation_placeholders_are_not_secrets() {
    let mut m = masker();
    for text in [
        "export API_KEY=<your-api-key>",
        "DB_PASSWORD=<password>",
        "TOKEN=<token>",
        "API_KEY=<...>",
        "machine h login me password <password>",
    ] {
        readable(&mut m, "a documentation placeholder", text);
    }
    // Quoted, it's masked there, but not looked for anywhere else.
    m.mask("\"api_key\": \"<token>\"");
    for text in [
        "echo 'replace <your-api-key> with yours'",
        "<password>hunter</password>",
        "sed -i 's/<password>.*<\\/password>/x/' cfg.xml",
        "<token>abc</token>",
    ] {
        readable(&mut m, "text after a documentation placeholder", text);
    }
    let pw = "Kq7wZ2mXb9";
    check(
        "a value in angle brackets",
        pw,
        &masker().mask(&format!("DB_PASSWORD=<{pw}>")),
    );
}

/// A URL password that repeats its user name (a service's default,
/// `nginx:nginx`) is masked in the URL, not wherever the name is.
#[test]
fn a_password_that_repeats_its_user_is_masked_only_in_place() {
    let mut m = masker();
    let out = m.mask("http://nginx:nginx@db.example.com/");
    assert!(
        out.starts_with("http://nginx:<secret"),
        "MASKING-REGRESSION: the URL's password: {out}"
    );
    readable(&mut m, "a service's name", "systemctl status nginx");
}

/// One long line of many assignments is masked in time linear in its
/// length: each value's line isn't read again from its start.
#[test]
fn a_long_line_of_assignments_is_masked_promptly() {
    let t = std::time::Instant::now();
    let text = "PASS=${HOME} ".repeat(160_000);
    readable(&mut masker(), "references on one line", &text);
    let text: String = (0..100_000)
        .map(|i| format!("PASSWORD=Kq{i:07}x "))
        .collect();
    let out = masker().mask(&text);
    check("one of many values on a line", "Kq0099999x", &out);
    let took = t.elapsed();
    // About 7 s in a debug build here, 20 s on a busy CI runner; a
    // quadratic slip takes many minutes.
    assert!(
        took < std::time::Duration::from_secs(60),
        "MASKING-REGRESSION: a long line took {took:?}"
    );
}

/// A URL password read up to a later `@` (a ref, `@main`; a version,
/// `@v1.2.3`; an address in the path) is still known on its own, up to
/// its first `@`, when it turns up alone.
#[test]
fn a_url_password_before_a_later_at_is_known_on_its_own() {
    let pw = "Kq7wZ2mXb9";
    for first in [
        format!("pip install git+https://me:{pw}@github.com/org/repo.git@main"),
        format!("go get https://me:{pw}@git.example.com/mod@v1.2.3"),
        format!("https://me:{pw}@host.example.com/users/bob@example.com"),
        format!("https://me:{pw}@host/img@sha256:abc"),
        format!("https://me:{pw}@host/a@/b"),
        format!("https://me:{pw}@host/a@%2Fb"),
    ] {
        let mut m = masker();
        check("a URL's password", pw, &m.mask(&first));
        check("a URL's password later on its own", pw, &m.mask(pw));
        check(
            "a URL's password later in a command",
            pw,
            &m.mask(&format!("echo {pw}")),
        );
    }
}

/// A URL password that repeats its user name is masked everywhere unless
/// it is only letters (a service's default, `nginx:nginx`); and one an
/// assignment gives later is looked for everywhere from then on.
#[test]
fn a_url_password_that_repeats_its_user_is_still_known() {
    let pw = "Kq7wZ2mXb9";
    let mut m = masker();
    let out = m.mask(&format!("https://{pw}:{pw}@db.example.com/x"));
    check("a URL's user that is its password", pw, &out);
    check("that password later", pw, &m.mask(&format!("echo {pw}")));

    let mut m2 = masker();
    m2.mask("http://webapp:webapp@db.example.com/");
    readable(&mut m2, "a service's name", "systemctl status webapp");
    m2.mask("DB_PASSWORD=webapp");
    check(
        "a password an assignment gave",
        "webapp",
        &m2.mask("echo webapp"),
    );
}

/// A colon-style value shaped like a generic type but with a digit, a
/// symbol or two plain words in its parameters (`Dragon<Fire9>`) is a
/// value, masked whole.
#[test]
fn a_value_shaped_like_a_type_is_masked() {
    for (text, pw) in [
        ("password: Dragon<Fire9>", "Fire9"),
        ("password: Tiger<Li!ly>,", "Li!ly"),
        ("password: Kq7wZ2<mXb9>", "Kq7wZ2"),
        ("password: Correct<horse battery>", "Correct"),
    ] {
        check("a type-shaped value", pw, &masker().mask(text));
    }
}

/// A password after a field's `:` shaped like a type that isn't one of
/// the usual ones (`Dragon<Fire>`, every part a plain name) is masked
/// where it is, as v0.16.0 masked it.
#[test]
fn a_password_shaped_like_an_unusual_type_is_masked_in_place() {
    for (text, pw) in [
        ("password: Dragon<Fire>", "Dragon"),
        ("password: Tiger<Lily>,", "Tiger"),
        ("DB_PASSWORD: Dragon<Fire>", "Dragon"),
        ("env:\n  DB_PASSWORD: Correct<Horse>\n  USER: me", "Correct"),
        ("password: Monkey<Banana> # set by ops", "Monkey"),
        ("secret: Summer<Sun&Fun>", "Summer"),
        ("  password: Hunter<Two>,", "Hunter"),
        ("db_password: Winter<Is,Coming>", "Winter"),
        ("password: Dragon<Fire+Ice>", "Dragon"),
        ("password: Dragon<dyn Fire>", "Dragon"),
        ("password: Dragon<'a>", "Dragon"),
        ("password: Dragon<fire,", "Dragon"),
        ("password: DragonFire<Ice>", "DragonFire"),
    ] {
        check("a type-shaped password", pw, &masker().mask(text));
    }
}

/// A generic type after a field's `:` is never a secret in later text.
/// The usual ones (`Option`, `LazyLock`, `Box`) are left as they are;
/// any other (`Protected<Bytes>`) may be masked where it is, as v0.16.0
/// masked it.
#[test]
fn generic_field_types_are_not_secrets() {
    let mut m = masker();
    for text in [
        "static TOKEN: LazyLock<Regex> = LazyLock::new(|| {",
        "static EMAIL: LazyLock<Regex> = LazyLock::new(|| {",
        "  token: BehaviorSubject<User>;",
        "  secret: Nullable<Buffer>;",
        "  password: FormControl<string | null>;",
        "    token: Lazy<Regex>,",
        "    token: Option<&'static str>,",
        "    secret: Box<dyn Fn(u8) -> u8 + Send>,",
    ] {
        readable(&mut m, "a generic field type", text);
    }
    // An unusual generic after a secret's name (`Protected<Bytes>`) can't
    // be told from a password such as `Dragon<Fire>`, so it is masked and
    // its name looked for later: the safe mistake, which b23e2c2 made too.
    // The usual names stay readable.
    for text in ["    secret: Protected<Bytes>,", "  token: Signal<Token>;"] {
        m.mask(text);
    }
    readable(
        &mut m,
        "a usual type's name later",
        "Lazy FormControl Option Box",
    );
}

/// A URL whose port and path were read as a password up to a later `@`
/// (`localhost:4873/@scope/pkg@1.2.3`) doesn't make the port and path a
/// secret in later URLs.
#[test]
fn a_url_port_and_path_is_not_a_known_secret() {
    let mut m = masker();
    m.mask("npm view http://localhost:4873/@myorg/pkg@1.2.3");
    readable(&mut m, "a later URL", "curl http://localhost:4873/-/ping");
    m.mask("curl http://localhost:8080/@types/node@18");
    readable(&mut m, "a later URL", "http://localhost:8080/");
}

/// A bare value with a single `>` before a file name in a command
/// (`export DB_PASSWORD=Kq7wZ2>mXb9.Tr`) is masked whole: only `>>`, an
/// attribute's quote or a path makes what follows a redirect's.
#[test]
fn a_bare_value_before_a_single_angle_and_a_file_name_is_masked_whole() {
    for (text, tail) in [
        ("export DB_PASSWORD=Kq7wZ2>mXb9.Tr", "mXb9.Tr"),
        ("echo DB_PASSWORD=Kq7wZ2>mXb9.Tr", "mXb9.Tr"),
        ("export API_KEY=Kq7wZ2mX>AAd.m", "AAd.m"),
        ("export SECRET_TOKEN=5KQsQPXZzL<a>S.UZ7", "S.UZ7"),
    ] {
        check("a value's tail after `>`", tail, &masker().mask(text));
    }
}

/// An all-digit URL password read up to a later `@` is known on its own
/// up to its first `@`, as one without a later `@` is.
#[test]
fn an_all_digit_url_password_before_a_later_at_is_known_on_its_own() {
    let pw = "48213907";
    let mut m = masker();
    check(
        "a URL's password",
        pw,
        &m.mask(&format!("https://me:{pw}@host/a@b")),
    );
    check("a URL's password later on its own", pw, &m.mask(pw));
    let mut m = masker();
    m.mask("https://me:redacted@host/x@main");
    check(
        "a URL's password later on its own",
        "redacted",
        &m.mask("redacted"),
    );
}

/// A one-word service name given as a password (`me:nginx@`) is still
/// a credential: masked there and, as a whole word, later. One that
/// repeats the URL's user name (`nginx:nginx@`) is masked only in place,
/// since the name beside it already says it.
#[test]
fn a_service_name_password_is_a_credential() {
    let mut m = masker();
    let out = m.mask("http://me:nginx@db.example.com/");
    check("a URL's password", "nginx@", &out);
    check(
        "the password later",
        "nginx",
        &m.mask("systemctl status nginx"),
    );
    let mut m = masker();
    m.mask("http://nginx:nginx@db.example.com/");
    readable(&mut m, "a service's name", "systemctl status nginx");
}

/// A bare value full of attribute quotes and `>`s, or of redirects, is
/// masked in time linear in its length.
#[test]
fn a_long_bare_word_of_quotes_and_redirects_is_masked_promptly() {
    let n = 400_000;
    let t = std::time::Instant::now();
    for text in [
        format!("<a href=\"x PASSWORD=ab{}", "\">".repeat(n / 2)),
        format!("<a href='x PASSWORD=ab{}", "'>".repeat(n / 2)),
        format!("echo PASSWORD=a{}", ">a".repeat(n / 2)),
        format!("echo PASSWORD=ab{}", ">ab/".repeat(n / 4)),
    ] {
        masker().mask(&text);
    }
    let took = t.elapsed();
    assert!(
        took < std::time::Duration::from_secs(30),
        "MASKING-REGRESSION: long bare words took {took:?}"
    );
}

struct Yes;

#[async_trait]
impl Approver for Yes {
    async fn decide(&self, _req: ApprovalRequest) -> Decision {
        Decision::Approve
    }
}

fn call(id: &str, name: &str, args: serde_json::Value) -> Vec<StreamDelta> {
    vec![
        StreamDelta::ToolCall {
            id: id.into(),
            name: name.into(),
            arguments: args.to_string(),
        },
        StreamDelta::Done,
    ]
}

/// End to end: the owner gives a password by its name, the model writes
/// its placeholder into a file and reads the file back. No request the
/// provider gets holds the password, and the file holds the real value.
#[tokio::test]
async fn a_secret_written_into_a_file_and_read_back_never_reaches_the_provider() {
    let pw = "Kq7wZ2mXb9TrLp";
    let home = tempfile::tempdir().unwrap();
    let replay = ReplayProvider::scripted(vec![
        call(
            "c1",
            "fs_write",
            serde_json::json!({"path": "~/pw.txt", "content": "<secret1>\n", "reason": "keep it"}),
        ),
        call("c2", "fs_read", serde_json::json!({"path": "~/pw.txt"})),
        vec![StreamDelta::Text("done".into()), StreamDelta::Done],
    ]);
    let seen = replay.requests();
    let mut a = Agent::new(
        Box::new(replay),
        Config::default(),
        home.path().join(".reeve"),
        "openrouter".into(),
        "m".into(),
        "",
    )
    .unwrap();
    let t = a.tools_mut();
    t.paths.home = home.path().canonicalize().unwrap();
    t.paths.reeve_home = t.paths.home.join(".reeve");
    t.paths.cwd = t.paths.home.clone();
    a.set_approver(Arc::new(Yes));
    let events = Mutex::new(Vec::new());
    a.turn(format!("my DB_PASSWORD={pw}, keep it in ~/pw.txt"), &|e| {
        events.lock().unwrap().push(e)
    })
    .await;
    assert_eq!(
        std::fs::read_to_string(home.path().join("pw.txt")).ok(),
        Some(format!("{pw}\n")),
        "the file gets the real value; events: {:?}",
        events.lock().unwrap()
    );
    let sent = seen.lock().unwrap();
    assert_eq!(sent.len(), 3, "three requests");
    for (i, req) in sent.iter().enumerate() {
        check(&format!("request {}", i + 1), pw, &format!("{req:?}"));
    }
}

/// A capitalised word with an HTML tag after a field's `:` reads like a
/// type, but it can be a password: once masked, it stays masked when it
/// comes back on its own.
#[test]
fn a_password_followed_by_a_tag_stays_known() {
    for (first, later) in [
        ("Password: Swordfishes<br>", "the password is Swordfishes"),
        ("Wi-Fi password: Sunflowers<br>", "Sunflowers"),
        ("DB_PASSWORD: Abcdefghij<Klm>", "Abcdefghij"),
    ] {
        let mut m = masker();
        let a = m.mask(first);
        let b = m.mask(later);
        let word = later.rsplit(' ').next().unwrap();
        if a.contains(word) || b.contains(word) {
            panic!("MASKING-REGRESSION: {word:?} sent: {a:?} then {b:?}");
        }
    }
}

/// A dictionary or default password registered by a rule is looked for
/// again, as a whole token: written to a file and read back, it stays
/// masked.
#[test]
fn a_dictionary_password_stays_known() {
    for (first, later, word) in [
        (
            "machine example.org login me password hunter2",
            "hunter2",
            "hunter2",
        ),
        (
            "DB_PASSWORD=password123",
            "cat ~/pw.txt\npassword123",
            "password123",
        ),
        (
            "https://admin:nginx@db.example.org/",
            "the password is nginx.",
            "nginx",
        ),
    ] {
        let mut m = masker();
        let a = m.mask(first);
        let b = m.mask(later);
        if a.contains(word) || b.contains(word) {
            panic!("MASKING-REGRESSION: {word:?} sent: {a:?} then {b:?}");
        }
    }
}

/// A bare password holding something shaped like a closing tag or a
/// redirect is masked whole.
#[test]
fn a_bare_password_shaped_like_markup_is_masked_whole() {
    for (text, tail) in [
        ("DB_PASSWORD=Kq7wZ2</mXb9TrLp>", "mXb9TrLp"),
        ("export DB_PASSWORD=Kq7wZ2</b>mXb9TrLp", "mXb9TrLp"),
        ("echo API_KEY=Kq7wZ2mX>out.json", "out.json"),
    ] {
        let out = masker().mask(text);
        if out.contains(tail) || out.contains("Kq7wZ2") {
            panic!(
                "MASKING-REGRESSION: part of a bare value: `{tail}` reaches the provider in: …{out}…"
            );
        }
    }
}

/// What a masked line gives for its value: the text after `prefix`.
fn placeholder_after(out: &str, prefix: &str) -> String {
    out.strip_prefix(prefix)
        .unwrap_or_else(|| panic!("MASKING-REGRESSION: `{out}` doesn't start with `{prefix}`"))
        .trim_end()
        .to_string()
}

/// The model writes a placeholder into a file; the file is read back.
fn write_then_read_back(m: &mut Masker, placeholder: &str, read: &str) -> String {
    let call = AssistantToolCall {
        id: "w1".into(),
        name: "fs_write".into(),
        arguments: serde_json::json!({"path": "~/pw.txt", "content": placeholder}).to_string(),
    };
    m.restore_call(&call)
        .unwrap_or_else(|e| panic!("MASKING-REGRESSION: the write was refused: {e}"));
    m.mask(read)
}

/// A `.pgpass` passphrase with spaces is a credential the rule accepted:
/// written to a file and read back with no context, it stays masked.
#[test]
fn a_pgpass_passphrase_with_spaces_stays_known() {
    let pw = "correct horse battery";
    let mut m = masker();
    let line = format!("db.example.com:5432:app:me:{pw}");
    let out = m.mask(&line);
    check("the .pgpass line", pw, &out);
    let p = placeholder_after(&out, "db.example.com:5432:app:me:");
    let back = write_then_read_back(&mut m, &p, &format!("     1\t{pw}\n"));
    check("a .pgpass passphrase read back", pw, &back);
    check("part of a .pgpass passphrase read back", "horse", &back);
}

/// A secret that holds placeholder-shaped text literally (`<secret1>`)
/// is masked whole when it turns up alone, and restores as written.
#[test]
fn a_secret_holding_placeholder_text_stays_known() {
    let pw = "Kq7w<secret1>mXb9";
    let mut m = masker();
    let out = m.mask(&format!("DB_PASSWORD={pw}"));
    check("the assignment", "Kq7w", &out);
    let p = placeholder_after(&out, "DB_PASSWORD=");
    let back = write_then_read_back(&mut m, &p, &format!("     1\t{pw}\n"));
    check("its start read back", "Kq7w", &back);
    check("its end read back", "mXb9", &back);
    if m.unmask(&back, true) != format!("     1\t{pw}\n") {
        panic!("MASKING-REGRESSION: `{back}` doesn't restore to the line read");
    }
}

/// Two long secrets that start with the same 64 bytes: the newer one,
/// read back alone, is masked whole, not only the part they share.
#[test]
fn long_secrets_sharing_a_prefix_are_masked_whole() {
    let common = &"Kq7wZ2mXb9TrLp".repeat(5)[..64];
    let older = format!("{common}{}", "A1b2C3d4".repeat(30));
    let newer = format!("{common}{}", "Zz9Yy8Xx".repeat(30));
    let mut m = masker();
    check(
        "the older one",
        &older[64..],
        &m.mask(&format!("DB_PASSWORD={older}")),
    );
    let out = m.mask(&format!("API_TOKEN={newer}"));
    check("the newer one", "Zz9Yy8Xx", &out);
    let p = placeholder_after(&out, "API_TOKEN=");
    let line = format!("     1\t{newer}\n");
    let back = write_then_read_back(&mut m, &p, &line);
    check("the newer one's own part read back", "Zz9Yy8Xx", &back);
    check("the shared part read back", common, &back);
    if m.unmask(&back, true) != line {
        panic!("MASKING-REGRESSION: `{back}` doesn't restore to the line read");
    }
}

/// Two known secrets that overlap (`Kq7wZ2mXb9`, `mXb9TrLp77`) are both
/// masked where they run together, however many matches came before.
#[test]
fn overlapping_known_secrets_are_both_masked() {
    let both = "Kq7wZ2mXb9TrLp77";
    let filler = "Kq7wZ2mXb9 ".repeat(20_000);
    let t = std::time::Instant::now();
    for text in [
        both.to_string(),
        format!("{both}\n{filler}"),
        format!("{filler}\n{both}\n"),
        format!("{filler}\n{both}\n{filler}"),
    ] {
        // Each with a masker that knows only the two.
        let mut m = masker();
        m.mask("DB_PASSWORD=Kq7wZ2mXb9\nAPI_TOKEN=mXb9TrLp77\n");
        let out = m.mask(&text);
        check("the first of two overlapping secrets", "Kq7wZ2", &out);
        check("the second of two overlapping secrets", "TrLp77", &out);
        if m.unmask(&out, true) != text {
            panic!("MASKING-REGRESSION: overlapping secrets don't restore as written");
        }
    }
    let took = t.elapsed();
    assert!(
        took < std::time::Duration::from_secs(30),
        "MASKING-REGRESSION: overlapping secrets took {took:?}"
    );
}

/// A text built of many nested known secrets (`a1a1a1`, `a1a1a1a1`, …)
/// holds more matches than are checked: it is held back, promptly, and no
/// part of a secret is sent.
#[test]
fn too_many_nested_secrets_fail_closed() {
    let mut m = masker();
    let defs: String = (3..203)
        .map(|n| format!("PASSWORD={}\n", "a1".repeat(n)))
        .collect();
    m.mask(&defs);
    let t = std::time::Instant::now();
    for text in [
        "a1".repeat(200_000),
        format!("start {} end", "a1".repeat(200_000)),
        format!("{} {}", "a1a1a1 ".repeat(40_000), "a1".repeat(100_000)),
    ] {
        let out = m.mask(&text);
        check("nested secrets", "a1a1a1", &out);
    }
    let took = t.elapsed();
    assert!(
        took < std::time::Duration::from_secs(30),
        "MASKING-REGRESSION: nested secrets took {took:?}"
    );
}

/// A 2 MB read with 40,000 occurrences of 4,000 known secrets is masked
/// in time linear in its length.
#[test]
fn many_known_secrets_in_a_large_read_are_masked_promptly() {
    let mut m = masker();
    let defs: String = (0..4_000)
        .map(|k| format!("TOKEN_{k}=Zq{k:07}xYw\n"))
        .collect();
    m.mask(&defs);
    let mut text = String::with_capacity(2_100_000);
    for i in 0..40_000 {
        text.push_str("lorem ipsum dolor sit amet, consectetur adipiscing elit ");
        text.push_str(&format!("Zq{:07}xYw\n", (i * 7) % 4_000));
    }
    let t = std::time::Instant::now();
    let out = m.mask(&text);
    let took = t.elapsed();
    check("one of many known secrets", "xYw", &out);
    assert!(
        took < std::time::Duration::from_secs(30),
        "MASKING-REGRESSION: a large read took {took:?}"
    );
}

/// A `.netrc` password whose quote never closes (a cut or malformed file)
/// is masked to the end of its line, in each layout.
#[test]
fn an_unclosed_quoted_netrc_password_is_masked_to_the_line_end() {
    for text in [
        "machine h login me password \"correct horse battery",
        "machine h\n  login me password \"correct horse battery\n",
        "password \"correct horse battery\r\n",
        "machine h login me password \"ab cd",
    ] {
        let out = masker().mask(text);
        for word in ["correct", "horse", "battery", "ab cd"] {
            if out.contains(word) {
                panic!(
                    "MASKING-REGRESSION: an unclosed netrc password: `{word}` reaches the provider in: …{out}…"
                );
            }
        }
    }
}

/// A URL's password is masked whatever its host starts with: `_db`,
/// `-x`, `.x`, `~u`, a non-ASCII name.
#[test]
fn a_url_password_is_masked_before_any_host() {
    for host in ["_db/internal", "-svc", ".local", "~user", "dß.example/x"] {
        let text = format!("postgres://me:Kq7wZ2mXb9@{host}");
        let mut m = masker();
        let out = m.mask(&text);
        let later = m.mask("Kq7wZ2mXb9");
        if out.contains("Kq7wZ2mXb9") || later.contains("Kq7wZ2mXb9") {
            panic!(
                "MASKING-REGRESSION: a URL password before `@{host}` reaches the provider in: …{out}… then …{later}…"
            );
        }
    }
}

/// A private key written to a file and read back in part, a line at a
/// time with its number (fs_read with an offset) or a diff's `+`, without
/// its BEGIN and END lines, stays masked.
#[test]
fn a_multiline_private_key_read_back_by_lines_stays_masked() {
    let body = [
        "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW",
        "QyNTUxOQAAACBkZXZvbnRoZXJlYW5ka2V5bWF0ZXJpYWxmb3JhdGVzdAAAAJgAAAAAAAAA",
        "AAtzc2gtZWQyNTUxOQAAACBkZXZvbnRoZXJlYW5ka2V5bWF0ZXJpYWxmb3JhdGVzdAAAAE",
    ];
    let key = format!(
        "-----BEGIN OPENSSH PRIVATE KEY-----\n{}\n-----END OPENSSH PRIVATE KEY-----",
        body.join("\n")
    );
    let mut m = masker();
    let out = m.mask(&format!("cat ~/.ssh/id_ed25519\n{key}\n"));
    for line in body {
        check("the key", line, &out);
    }
    let p = placeholder_after(&out, "cat ~/.ssh/id_ed25519\n");
    let numbered: String = body
        .iter()
        .enumerate()
        .map(|(i, l)| format!("{:>6}\t{l}\n", i + 2))
        .collect();
    let back = write_then_read_back(&mut m, &p, &numbered);
    let diff: String = body.iter().map(|l| format!("+{l}\n")).collect();
    let diff = m.mask(&diff);
    for line in body {
        check("a key line read back with its number", line, &back);
        check("a key line in a diff", line, &diff);
    }
}

/// A credential file's password is masked by its place, short or all
/// digits, and is known afterwards.
#[test]
fn short_and_numeric_credential_file_passwords_are_masked() {
    for (text, pw) in [
        ("machine h login me password abc", "abc"),
        ("machine h login me password 123456", "123456"),
        ("machine h\n  login me password 4821\n", "4821"),
        ("password 7a\n", "7a"),
        ("db.example.org:5432:app:me:abc", "abc"),
        ("db.example.org:5432:app:me:48213907", "48213907"),
    ] {
        let mut m = masker();
        let out = m.mask(text);
        let later = m.mask(&format!("it was {pw} then"));
        if out.contains(&format!(" {pw}")) || out.contains(&format!(":{pw}")) || later.contains(pw)
        {
            panic!(
                "MASKING-REGRESSION: a credential file's password `{pw}` reaches the provider in: …{out}… then …{later}…"
            );
        }
    }
}

/// A secret masked only by its context until a later rule in the same
/// text shows it is a password: an earlier bare copy is masked too.
#[test]
fn a_released_secret_is_masked_earlier_in_the_same_text() {
    let mut m = masker();
    m.mask("http://webapp:webapp@host/");
    let out = m.mask("webapp DB_PASSWORD=webapp");
    if out.contains("webapp") {
        panic!("MASKING-REGRESSION: a released secret reaches the provider in: …{out}…");
    }
}

/// A `.netrc` password line with a `# comment` after the password, bare or
/// quoted, is masked; a PAM line with more words still isn't one.
#[test]
fn a_netrc_password_before_a_comment_is_masked() {
    for (text, pw) in [
        (
            "machine h\n  login me\n  password Kq7wZ2mXb9 # rotate soon\n",
            "Kq7wZ2mXb9",
        ),
        (
            "machine h\n  login me\n  password \"two words\" # rotate\n",
            "two words",
        ),
    ] {
        let mut m = masker();
        let out = m.mask(text);
        let later = m.mask(pw);
        if out.contains(pw) || later.contains(pw) {
            panic!(
                "MASKING-REGRESSION: a .netrc password before a comment reaches the provider in: …{out}… then …{later}…"
            );
        }
    }
    let pam = "password   required   pam_unix.so sha512\n";
    if masker().mask(pam) != pam {
        panic!("MASKING-REGRESSION: a PAM line is masked as a .netrc password");
    }
}

/// A `.pgpass` line whose user is a number, with a passphrase.
#[test]
fn a_pgpass_line_with_a_numeric_user_is_masked() {
    let pw = "correct horse battery";
    let mut m = masker();
    let out = m.mask(&format!("db.example.org:5432:app:123:{pw}"));
    let later = m.mask(&format!("     1\t{pw}"));
    if out.contains("horse") || later.contains("horse") {
        panic!(
            "MASKING-REGRESSION: a .pgpass passphrase reaches the provider in: …{out}… then …{later}…"
        );
    }
}

/// A `.pgpass` host with escaped colons (`\:\:1`, IPv6) is a host.
#[test]
fn a_pgpass_line_with_an_escaped_host_is_masked() {
    for text in [
        r"\:\:1:5432:app:me:Kq7wZ2mXb9TrLp",
        r"fe80\:\:1:*:app:me:Kq7wZ2mXb9TrLp",
        r"   3	\:\:1:5432:app:me:Kq7wZ2mXb9TrLp",
    ] {
        let out = masker().mask(text);
        if out.contains("Kq7wZ2mXb9TrLp") {
            panic!(
                "MASKING-REGRESSION: a .pgpass password after an escaped host reaches the provider in: …{out}…"
            );
        }
    }
}

/// A URL password that ends in `/` is masked; a port before a scoped path
/// isn't a password.
#[test]
fn a_url_password_ending_in_a_slash_is_masked() {
    let mut m = masker();
    let out = m.mask("https://me:Kq7wZ2mXb9/@db.example/");
    let later = m.mask("Kq7wZ2mXb9/");
    if out.contains("Kq7wZ2mXb9") || later.contains("Kq7wZ2mXb9") {
        panic!(
            "MASKING-REGRESSION: a URL password ending in `/` reaches the provider in: …{out}… then …{later}…"
        );
    }
}

/// `.pgpass` and `.netrc` lines in a diff (`+`, `-`), on a fresh masker.
#[test]
fn credential_lines_in_a_diff_are_masked() {
    for text in [
        "+db.example.org:5432:app:me:Ab3dE6gH9jK2mN",
        "-db.example.org:5432:app:me:Ab3dE6gH9jK2mN",
        "@@ -1 +1 @@\n-db.example.org:5432:app:me:Ab3dE6gH9jK2mN\n+db.example.org:5432:app:me:Zz9Yy8Xx7Ww6\n",
        "+  password Ab3dE6gH9jK2mN",
        "-login me password Ab3dE6gH9jK2mN",
    ] {
        let out = masker().mask(text);
        for pw in ["Ab3dE6gH9jK2mN", "Zz9Yy8Xx7Ww6"] {
            if out.contains(pw) {
                panic!(
                    "MASKING-REGRESSION: a credential line in a diff reaches the provider in: …{out}…"
                );
            }
        }
    }
}

/// A read cut short shows a known secret's start or its end: each is
/// masked.
#[test]
fn a_known_secret_cut_short_is_masked() {
    for cut in ["Kq7wZ2mXb9…", "…mXb9TrLp77xx", "Kq7wZ2", "TrLp77xx"] {
        let mut m = masker();
        m.mask("DB_PASSWORD=Kq7wZ2mXb9TrLp77xx");
        let out = m.mask(&format!("line 3: {cut} (cut)"));
        let bare = cut.trim_matches('…');
        if out.contains(bare) {
            panic!("MASKING-REGRESSION: part of a known secret reaches the provider in: …{out}…");
        }
    }
}

/// Past 9,999 secrets a placeholder has five digits: it still restores
/// into a file and is still refused in a command.
#[test]
fn placeholders_past_ten_thousand_restore_and_are_refused() {
    let mut m = masker();
    let text: String = (0..10_001)
        .map(|i| format!("PASSWORD=Kq7w{i:05}xZ\n"))
        .collect();
    let out = m.mask(&text);
    let last = out
        .lines()
        .last()
        .unwrap_or("")
        .trim_start_matches("PASSWORD=")
        .to_string();
    if !last.starts_with("<secret1") || last.len() < "<secret10000>".len() {
        panic!("MASKING-REGRESSION: expected a five-digit placeholder, got `{last}`");
    }
    let write = AssistantToolCall {
        id: "w".into(),
        name: "fs_write".into(),
        arguments: serde_json::json!({"path": "~/x", "content": last}).to_string(),
    };
    let restored = m.restore_call(&write).unwrap_or_default();
    if !restored.contains("Kq7w10000xZ") {
        panic!("MASKING-REGRESSION: `{last}` didn't restore: {restored}");
    }
    let shell = AssistantToolCall {
        id: "s".into(),
        name: "shell".into(),
        arguments: serde_json::json!({"command": format!("echo {last}")}).to_string(),
    };
    if m.restore_call(&shell).is_ok() {
        panic!("MASKING-REGRESSION: `{last}` in a command was not refused");
    }
}

/// A `.pgpass` password may start with spaces or a tab: it's masked
/// there, and later on its own.
#[test]
fn a_pgpass_password_with_leading_whitespace_is_masked() {
    for (line, pw) in [
        (
            "db.example.org:5432:app:me: correct horse battery",
            "correct horse battery",
        ),
        (
            "db.example.org:5432:app:me:\tKq7wZ2mXb9TrLp\r",
            "Kq7wZ2mXb9TrLp",
        ),
        (
            "db.example.org:5432:app:me:   Ab3dE6gH9jK2mN",
            "Ab3dE6gH9jK2mN",
        ),
    ] {
        let mut m = masker();
        let out = m.mask(line);
        let later = m.mask(&format!("     1\t{pw}\n"));
        if out.contains(pw)
            || later.contains(pw)
            || out.contains("horse")
            || later.contains("horse")
        {
            panic!(
                "MASKING-REGRESSION: a .pgpass password after leading whitespace reaches the provider in: …{out}… then …{later}…"
            );
        }
    }
}

/// A short `.pgpass` password after a leading space or tab stays known
/// on its own: at a line's start, and beside punctuation.
#[test]
fn a_short_pgpass_password_after_leading_whitespace_stays_known() {
    for (line, pw) in [
        ("db.example.org:5432:app:me: abc", "abc"),
        ("db.example.org:5432:app:me:\tpw42", "pw42"),
    ] {
        let mut m = masker();
        let first = m.mask(line);
        for later in [
            pw.to_string(),
            format!("({pw})"),
            format!("\"{pw}\","),
            format!("{pw}\n"),
        ] {
            let out = m.mask(&later);
            if first.contains(pw) || out.contains(pw) {
                panic!(
                    "MASKING-REGRESSION: a short .pgpass password reaches the provider in: …{first}… then …{out}…"
                );
            }
        }
    }
}

/// A short `.pgpass` password with an escaped `:` or `\` after a leading
/// space stays known in its unescaped spelling too.
#[test]
fn a_short_escaped_pgpass_password_after_leading_whitespace_stays_known() {
    for (line, plain) in [
        (r"db.example.org:5432:app:me: a\:b", "a:b"),
        (r"db.example.org:5432:app:me:	x\\y", r"x\y"),
    ] {
        let mut m = masker();
        let first = m.mask(line);
        for later in [
            plain.to_string(),
            format!("({plain})"),
            format!("{plain}\n"),
        ] {
            let out = m.mask(&later);
            if out.contains(plain) {
                panic!(
                    "MASKING-REGRESSION: an escaped .pgpass password reaches the provider unescaped in: …{first}… then …{out}…"
                );
            }
        }
    }
}

/// A real `.pgpass` file read (whole, numbered as fs_read or `cat -n` or
/// `grep -n` shows it, with comments and blank lines) keeps every
/// password known: a later read with no context, and a call quoting it,
/// never carry it. Lines shaped like `grep -n` output (a file and a line
/// number before the fields) aren't known secrets, but no real host is
/// taken for one: a domain ending like a file's (`.rs`, `.sh`), a socket
/// directory, `localhost`, `*`.
#[test]
fn a_real_pgpass_read_keeps_every_password_known() {
    let file = "# ~/.pgpass\n\
                \n\
                db.example.com:5432:app:me:correct horse battery\n\
                localhost:*:*:postgres: Ab3dE6gH9jK2mN\n\
                # staging\n\
                /var/run/postgresql:5432:stage:me:pw42\n\
                *:*:*:backup:\tlong pass phrase here\n\
                db.example.rs:6432:app:me:a\\:b c\n\
                codevault.sh:5432:app:me:abc\n";
    let pws = [
        "correct horse battery",
        "Ab3dE6gH9jK2mN",
        "pw42",
        "long pass phrase here",
        "a:b c",
        "abc",
    ];
    let numbered_fs: String = file
        .lines()
        .enumerate()
        .map(|(i, l)| format!("{:>6}\t{l}\n", i + 1))
        .collect();
    let numbered_cat: String = file
        .lines()
        .enumerate()
        .map(|(i, l)| format!("{:>6}  {l}\n", i + 1))
        .collect();
    let numbered_grep: String = file
        .lines()
        .enumerate()
        .map(|(i, l)| format!("{}:{l}\n", i + 1))
        .collect();
    for read in [file.to_string(), numbered_fs, numbered_cat, numbered_grep] {
        let mut m = masker();
        let out = m.mask(&read);
        for pw in pws {
            check("a .pgpass file read", pw, &out);
        }
        for pw in pws {
            for later in [
                pw.to_string(),
                format!("     1\t{pw}\n"),
                format!("login failed for ({pw})"),
            ] {
                let shown = m.mask(&later);
                check("a .pgpass password read later", pw, &shown);
                let call = AssistantToolCall {
                    id: "c1".into(),
                    name: "shell".into(),
                    arguments: serde_json::json!({ "command": format!("echo '{shown}'") })
                        .to_string(),
                };
                if m.restore_call(&call).is_ok() {
                    panic!(
                        "MASKING-REGRESSION: a call quoting a .pgpass password isn't refused: {shown} (from …{out}…)"
                    );
                }
            }
        }
    }
}

/// A password a grep or log line showed first (masked there only in
/// place) and a real `.pgpass` line showed after is known in every
/// spelling the real line registers: unescaped (`a\:b` read back as
/// `a:b`), percent-decoded (`%40` as `@`), and trimmed of the spaces
/// before it, not only as the line wrote it.
#[test]
fn a_pgpass_password_seen_first_on_a_grep_line_is_known_in_every_spelling() {
    for (grep, real, spelled) in [
        (
            r"notes.txt:3:TODO:fix: a\:bQw9",
            r"db:5432:app:me: a\:bQw9",
            "a:bQw9",
        ),
        (
            r"notes.txt:3:TODO:fix:Kq7\:wZ2mX",
            r"db.example.com:5432:app:me:Kq7\:wZ2mX",
            "Kq7:wZ2mX",
        ),
        (
            r"notes.txt:3:TODO:fix: Kq7\:wZ2mX",
            r"db.example.com:5432:app:me: Kq7\:wZ2mX",
            "Kq7:wZ2mX",
        ),
        (
            "notes.txt:3:TODO:fix:Kq7%40wZ2mX",
            "db.example.com:5432:app:me:Kq7%40wZ2mX",
            "Kq7@wZ2mX",
        ),
    ] {
        let mut m = masker();
        m.mask(grep);
        let out = m.mask(real);
        check("a .pgpass line after a grep line", spelled, &out);
        for later in [
            spelled.to_string(),
            format!("({spelled})"),
            format!("     1\t{spelled}\n"),
        ] {
            let shown = m.mask(&later);
            check(
                "a .pgpass password first seen on a grep line, read later",
                spelled,
                &shown,
            );
            let call = AssistantToolCall {
                id: "c1".into(),
                name: "shell".into(),
                arguments: serde_json::json!({ "command": format!("echo '{shown}'") }).to_string(),
            };
            if m.restore_call(&call).is_ok() {
                panic!(
                    "MASKING-REGRESSION: a call quoting a .pgpass password first seen on a grep line isn't refused: {shown} (after {grep:?}, {real:?})"
                );
            }
        }
    }
}

/// A real `.pgpass` host or database that only looks like a grep or log
/// line's in one field keeps its password known: an internal DNS name
/// whose last label has a digit or a hyphen (`pg.k8s`, `db.dc1`,
/// `db.prod-eu`, `postgres.node-1`, `pg-2.k3s`), a name a log file has
/// too (`syslog`), a date suffix, a file-like extension (`pg.old`), an
/// address with a leading zero, a socket directory under a log
/// directory, and a database called `LOG`. Read alone, numbered, or as
/// one line of several.
#[test]
fn a_pgpass_host_that_looks_like_a_file_keeps_its_password_known() {
    for (line, pw) in [
        ("pg.k8s:5432:app:me:Kq7wZ2mX", "Kq7wZ2mX"),
        ("db.dc1:5432:app:me:Kq7wZ2mX", "Kq7wZ2mX"),
        ("db.prod-eu:5432:app:me:Kq7wZ2mX", "Kq7wZ2mX"),
        ("pg-2.k3s:5432:app:me:Zz9yY8xX", "Zz9yY8xX"),
        (
            "postgres.node-1:*:*:me:correct horse battery",
            "correct horse battery",
        ),
        ("syslog:5432:rsyslog:rsyslog:Kq7wZ2mX", "Kq7wZ2mX"),
        ("restore-20261214:5432:app:me:Kq7wZ2mX", "Kq7wZ2mX"),
        ("pg.old:5432:app:me:Kq7wZ2mX", "Kq7wZ2mX"),
        ("10.0.0.05:5432:app:me:Kq7wZ2mX", "Kq7wZ2mX"),
        ("/var/log/postgresql:5432:app:me:Kq7wZ2mX", "Kq7wZ2mX"),
        ("db:5432:LOG:me:Kq7wZ2mX", "Kq7wZ2mX"),
        ("app.log:5432:app:me:Kq7wZ2mX", "Kq7wZ2mX"),
    ] {
        for read in [
            line.to_string(),
            format!("{line}\n"),
            format!("     1\t{line}\n"),
            format!("pg.local:5432:app:me:Ab3dE6gH\n{line}\n"),
        ] {
            let mut m = masker();
            let out = m.mask(&read);
            check("a .pgpass line with a file-like host", pw, &out);
            for later in [
                format!("echo {pw} | psql\n"),
                format!("     1\t{pw}\n"),
                format!("login failed for ({pw})"),
            ] {
                let shown = m.mask(&later);
                check(
                    &format!("a .pgpass password read later (after {line:?})"),
                    pw,
                    &shown,
                );
                let call = AssistantToolCall {
                    id: "c1".into(),
                    name: "shell".into(),
                    arguments: serde_json::json!({ "command": format!("echo '{shown}'") })
                        .to_string(),
                };
                if m.restore_call(&call).is_ok() {
                    panic!(
                        "MASKING-REGRESSION: a call quoting a .pgpass password isn't refused: {shown} (after {line:?})"
                    );
                }
            }
        }
    }
}

/// A real `.pgpass` line is never taken for a grep or log line, however
/// many of a listing's signs it shows together: a host ending in a
/// country's domain that is also a file extension (`db.firma.pl`,
/// `x.rs`) or named like a file (`pg.old`, `db.conf`, `app.log`), a
/// socket directory under `/usr/`, a port under 1024 (`443`) or `*`, and
/// a database called like a log level (`LOG`, `INFO`, `TODO`). Read
/// alone, numbered, or as one line of several.
#[test]
fn a_real_pgpass_line_with_a_listings_signs_keeps_its_password_known() {
    for line in [
        "db.firma.pl:443:app:me:Kq7wZ2mX",
        "pg.example.sh:443:app:me:Kq7wZ2mX",
        "x.md:443:app:me:Kq7wZ2mX",
        "x.rs:443:app:me:Kq7wZ2mX",
        "x.so:443:app:me:Kq7wZ2mX",
        "db.example.com:443:LOG:me:Kq7wZ2mX",
        "db.example.com:443:10:30:Kq7wZ2mX",
        "pg.old:443:app:me:Kq7wZ2mX",
        "/usr/local/var/postgres:443:app:me:Kq7wZ2mX",
        "pg.old:5432:LOG:me:Kq7wZ2mX",
        "db.bak:*:INFO:me:Kq7wZ2mX",
        "app.log:5432:LOG:me:Kq7wZ2mX",
        "db.conf:5432:INFO:me:Kq7wZ2mX",
        "pg.env:5432:LOG:me:Kq7wZ2mX",
        "/usr/local/var/postgres:5432:LOG:me:Kq7wZ2mX",
        "db.tmp:*:LOG:me:Kq7wZ2mX",
        "db.example.com:5432:TODO:me:Kq7wZ2mX",
        "pg.old:443:LOG:me:Kq7wZ2mX",
        "db.firma.pl:443:INFO:me: correct horse battery",
    ] {
        let pw = line.rsplit(':').next().unwrap().trim_start();
        for read in [
            line.to_string(),
            format!("{line}\n"),
            format!("     1\t{line}\n"),
            format!("pg.local:5432:app:me:Ab3dE6gH\n{line}\n"),
        ] {
            let mut m = masker();
            let out = m.mask(&read);
            check("a .pgpass line with a listing's signs", pw, &out);
            for later in [
                format!("echo {pw} | psql\n"),
                format!("     1\t{pw}\n"),
                format!("login failed for ({pw})"),
            ] {
                let shown = m.mask(&later);
                check(
                    &format!("a .pgpass password read later (after {line:?})"),
                    pw,
                    &shown,
                );
                let call = AssistantToolCall {
                    id: "c1".into(),
                    name: "shell".into(),
                    arguments: serde_json::json!({ "command": format!("echo '{shown}'") })
                        .to_string(),
                };
                if m.restore_call(&call).is_ok() {
                    panic!(
                        "MASKING-REGRESSION: a call quoting a .pgpass password isn't refused: {shown} (after {line:?})"
                    );
                }
            }
        }
    }
}

/// A real `.pgpass` line with something glued in front of its host keeps
/// its password known: quoted in a shell command or a YAML or Ansible
/// value, set as a variable, its socket directory's first `/` escaped,
/// or shown as a context line by `grep -C` or ripgrep (`3-…`, `file-…`,
/// `file-3-…`). Read alone, numbered, or as one line of several.
#[test]
fn a_pgpass_line_with_a_prefix_glued_to_its_host_keeps_its_password_known() {
    let pw = "Kq7wZ2mXb9";
    for line in [
        "echo '/run/postgresql:5432:app:me:Kq7wZ2mXb9' >> ~/.pgpass",
        "echo \"/var/run/postgresql:5432:*:postgres:Kq7wZ2mXb9\" > ~/.pgpass",
        "    line: \"/var/run/postgresql:5432:*:postgres:Kq7wZ2mXb9\"",
        "  - '/run/postgresql:5432:app:me:Kq7wZ2mXb9'",
        "export PGLINE=/run/postgresql:5432:app:me:Kq7wZ2mXb9",
        "\\/run/postgresql:5432:app:me:Kq7wZ2mXb9",
        "echo '/usr/local/var/postgres:443:app:me:Kq7wZ2mXb9' >> ~/.pgpass",
        "export PGLINE=/tmp:*:*:me:Kq7wZ2mXb9",
        "3-/run/postgresql:5432:app:me:Kq7wZ2mXb9",
        "12-/var/run/postgresql:*:*:postgres:Kq7wZ2mXb9",
        ".pgpass-3-db.example.com:5432:app:me:Kq7wZ2mXb9",
        ".pgpass-db.example.com:5432:app:me:Kq7wZ2mXb9",
        "config/pgpass-db.example.com:5432:app:me:Kq7wZ2mXb9",
        "config/pgpass-3-/run/postgresql:6432:app:me:Kq7wZ2mXb9",
        // A real line shown from inside its host: a hard-wrapped
        // capture, a read that starts mid-line.
        ".example.com:5432:app:me:Kq7wZ2mXb9",
        ".internal:5432:app:me:Kq7wZ2mXb9",
        "run/postgresql:5432:app:me:Kq7wZ2mXb9",
        "home/alice/.local/pg:5432:app:me:Kq7wZ2mXb9",
        "tgresql/sockets/main/run:*:*:postgres:Kq7wZ2mXb9",
    ] {
        for read in [
            line.to_string(),
            format!("{line}\n"),
            format!("pg.local:5432:app:me:Ab3dE6gH\n{line}\n"),
        ] {
            let mut m = masker();
            let out = m.mask(&read);
            check("a .pgpass line with a prefix on its host", pw, &out);
            for later in [
                pw.to_string(),
                format!("error: {pw} (again)"),
                format!("     1\t{pw}\n"),
            ] {
                let shown = m.mask(&later);
                check(
                    &format!("a .pgpass password read later (after {line:?})"),
                    pw,
                    &shown,
                );
                let call = AssistantToolCall {
                    id: "c1".into(),
                    name: "shell".into(),
                    arguments: serde_json::json!({ "command": format!("echo '{shown}'") })
                        .to_string(),
                };
                if m.restore_call(&call).is_ok() {
                    panic!(
                        "MASKING-REGRESSION: a call quoting a .pgpass password isn't refused: {shown} (after {line:?})"
                    );
                }
            }
        }
    }
}
