//! What `config.json` and `.env` are read with, and errors in words that say
//! what to do.

// ------------------------------------------------------------------ text --

/// The text of a file that people edit: Windows' Notepad may begin it with a
/// byte order mark, which JSON and `.env` do not know.
pub fn without_mark(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

pub fn read_text(path: &std::path::Path) -> std::io::Result<String> {
    let mut text = std::fs::read_to_string(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::InvalidData {
            std::io::Error::other("it is not UTF-8 text, save it as UTF-8")
        } else {
            error
        }
    })?;
    if text.starts_with('\u{feff}') {
        text.drain(..'\u{feff}'.len_utf8());
    }
    Ok(text)
}

/// A JSON error, for the usual slips with what to do. (serde_json gives the
/// place and what it expected there.)
pub fn json_problem(text: &str, error: &serde_json::Error) -> String {
    // Where reading stopped (`column` counts bytes).
    let line = text.split('\n').nth(error.line().max(1) - 1).unwrap_or("");
    let mut at = error.column().saturating_sub(1).min(line.len());
    while !line.is_char_boundary(at) {
        at -= 1;
    }
    let next = line[at..].chars().next();
    let message = error.to_string();
    let hint = if text.trim().is_empty() {
        "the file is empty"
    } else if message.starts_with("EOF while parsing a string")
        || message.starts_with("control character")
    {
        "a text does not end: a \" is missing"
    } else if message.starts_with("EOF") {
        "the file ends too early: a } or ] is missing"
    } else if message.starts_with("trailing comma") {
        "delete the comma before the } or ]"
    } else if message.starts_with("trailing characters") {
        "something stands after the last }, or there is one } too many before it"
    } else if message.starts_with("invalid escape") {
        "write a backslash twice (\\\\)"
    } else if next.is_some_and(|c| "„“”‟’‘‚«»".contains(c)) {
        "write plain quotes (\"), not typographic ones"
    } else if next == Some('\'') {
        "write double quotes (\")"
    } else if matches!(next, Some('/' | '#')) {
        "JSON has no comments, delete it"
    } else if message.starts_with("expected `,`") {
        "a comma is missing before this, often at the end of the line above"
    } else if message.starts_with("expected `:`") {
        "a colon is missing after the name"
    } else if message.starts_with("key must be a string") {
        "write the name in double quotes (\")"
    } else {
        ""
    };
    // The line itself is not shown: it may be the one with the token.
    if hint.is_empty() {
        message
    } else {
        format!("{message}: {hint}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config;
    use serde_json::Value;

    fn problem(text: &str) -> String {
        let error = serde_json::from_str::<Value>(text).unwrap_err();
        json_problem(text, &error)
    }

    #[test]
    fn a_broken_file_says_what_to_do() {
        for (text, place, hint) in [
            ("", "line 1 column 0", "the file is empty"),
            ("{ \"a\": [1, 2,] }", "line 1 column 14", "delete the comma"),
            (
                "{\n  // moje kanały\n  \"a\": 1 }",
                "line 2 column 3",
                "no comments",
            ),
            ("{ \"a\": 1 # one\n}", "line 1 column 10", "no comments"),
            ("{ 'a': 1 }", "line 1 column 3", "double quotes"),
            ("{ „a”: 1 }", "line 1 column 3", "plain quotes"),
            ("{ \"a\": “b” }", "line 1 column 8", "plain quotes"),
            ("{ a: 1 }", "line 1 column 3", "in double quotes"),
            (
                "{ \"a\": 1\n  \"b\": 2 }",
                "line 2 column 3",
                "the end of the line above",
            ),
            ("{ \"a\" 1 }", "line 1 column 7", "a colon"),
            ("{ \"a\": [1", "line 1 column 9", "ends too early"),
            ("{ \"a\": 1 } }", "line 1 column 12", "one } too many"),
            ("{ \"a\": \"b }", "line 1 column 11", "a \" is missing"),
            (
                "{ \"a\": \"b\n, \"c\": 1 }",
                "line 2 column 0",
                "a \" is missing",
            ),
            (
                "{ \"a\": \"C:\\Program\" }",
                "line 1 column 12",
                "a backslash twice",
            ),
        ] {
            let said = problem(text);
            assert!(
                said.contains(place) && said.contains(hint),
                "{text}: {said}"
            );
        }
        // The line that is wrong may be the one with the token.
        let hook = "https://discord.com/api/webhooks/123456789012345678/abcdefghijklmnopqrstuvwxyz";
        for end in [",", " x", "\\x"] {
            let said = problem(&format!("{{ \"Webhook\": \"{hook}\"{end} }}"));
            assert!(
                !said.contains("webhooks") && !said.contains("xyz"),
                "{said}"
            );
        }
    }

    #[test]
    fn a_mark_at_the_beginning_is_no_text() {
        let dir = std::env::temp_dir().join(format!("xfeeder-mark-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let read = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            read_text(&path).map_err(|error| error.to_string())
        };
        assert_eq!(read(b"\xef\xbb\xbf{}"), Ok("{}".into()));
        assert_eq!(read(b"{}"), Ok("{}".into()));
        assert!(read(b"{ \"\xbfa\" }").unwrap_err().contains("UTF-8"));
        assert!(read_text(&dir.join("none")).is_err());
        std::fs::remove_dir_all(&dir).ok();
        let env = config::parse_dotenv(
            "\u{feff}A=1\nexport B=2\r\nexport  C = \"3\"\n# D=4\nexport=5\nexported F=6",
        );
        let mut found: Vec<_> = env.iter().map(|(k, v)| format!("{k}={v}")).collect();
        found.sort();
        assert_eq!(found, ["A=1", "B=2", "C=3", "export=5"]);
    }
}
