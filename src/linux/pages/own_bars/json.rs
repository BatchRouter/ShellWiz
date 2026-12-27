//! Changes one value in a settings file and leaves every other byte alone.
//! Editors allow comments and a comma at the end in theirs.
use std::ops::Range;

enum Spot {
    /// The value, and all of it from the quote before the name.
    Value(Range<usize>, Range<usize>),
    /// The innermost object that is there: the place after its `{`, whether it
    /// is empty, and how many of the names led to it.
    Missing(usize, bool, usize),
}

struct Scan<'a> {
    text: &'a [u8],
    at: usize,
}

impl Scan<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    /// Goes past `end`, or stops at the end of the text.
    fn past(&mut self, end: &[u8]) {
        let rest = &self.text[self.at..];
        let found = rest.windows(end.len()).position(|part| part == end);
        self.at += found.map_or(rest.len(), |found| found + end.len());
    }

    fn space(&mut self) {
        while let Some(byte) = self.peek() {
            let rest = &self.text[self.at..];
            if byte.is_ascii_whitespace() {
                self.at += 1;
            } else if rest.starts_with(b"//") {
                self.past(b"\n");
            } else if rest.starts_with(b"/*") {
                self.at += 2;
                self.past(b"*/");
            } else {
                return;
            }
        }
    }

    /// From one quote to the other.
    fn string(&mut self) -> Option<Range<usize>> {
        self.at += 1;
        let start = self.at;
        loop {
            match self.peek()? {
                b'"' => break,
                b'\\' => self.at += 2,
                _ => self.at += 1,
            }
        }
        self.at += 1;
        Some(start..self.at - 1)
    }

    fn value(&mut self) -> Option<Range<usize>> {
        let start = self.at;
        let mut depth = 0_usize;
        loop {
            match self.peek()? {
                b'"' => {
                    self.string()?;
                }
                b'{' | b'[' => {
                    depth += 1;
                    self.at += 1;
                }
                b'}' | b']' => {
                    depth = depth.checked_sub(1)?;
                    self.at += 1;
                }
                b',' | b':' if depth > 0 => self.at += 1,
                b',' | b':' => return None,
                _ => {
                    let plain =
                        |byte: &u8| !byte.is_ascii_whitespace() && !b"{}[],:\"/".contains(byte);
                    let length = self.text[self.at..]
                        .iter()
                        .take_while(|byte| plain(byte))
                        .count();
                    if length == 0 {
                        return None;
                    }
                    self.at += length;
                }
            }
            if depth == 0 {
                return Some(start..self.at);
            }
            self.space();
        }
    }

    /// The last one wins when a name is there twice, as in the apps.
    fn find(&mut self, path: &[&str], level: usize) -> Option<Spot> {
        self.space();
        if self.peek()? != b'{' {
            return None;
        }
        self.at += 1;
        let start = self.at;
        let (mut empty, mut found) = (true, None);
        loop {
            self.space();
            match self.peek()? {
                b'}' => break,
                b',' if !empty => {
                    self.at += 1;
                    continue;
                }
                b'"' => {}
                _ => return None,
            }
            empty = false;
            let all = self.at;
            let name = self.string()?;
            self.space();
            if self.peek()? != b':' {
                return None;
            }
            self.at += 1;
            self.space();
            let value = self.value()?;
            if &self.text[name] == path[level].as_bytes() {
                found = Some((value.clone(), all..value.end));
            }
        }
        match found {
            None => Some(Spot::Missing(start, empty, level)),
            Some((value, all)) if level + 1 == path.len() => Some(Spot::Value(value, all)),
            Some((value, _)) => {
                self.at = value.start;
                self.find(path, level + 1)
            }
        }
    }
}

fn find(text: &str, path: &[&str]) -> Option<Spot> {
    let mut scan = Scan {
        text: text.as_bytes(),
        at: 0,
    };
    scan.find(path, 0)
}

/// `Ok(None)` when it is not set, `Err` when the text cannot be understood.
pub fn get<'a>(text: &'a str, path: &[&str]) -> Result<Option<&'a str>, ()> {
    match find(text, path).ok_or(())? {
        Spot::Value(at, _) => Ok(text.get(at)),
        Spot::Missing(..) => Ok(None),
    }
}

/// The text with `value` at `path`. A new value goes on a line of its own when
/// there is an `indent`.
pub fn set(text: &str, path: &[&str], value: &str, indent: Option<&str>) -> Option<String> {
    let (at, new) = match find(text, path)? {
        Spot::Value(at, _) => (at, value.to_owned()),
        Spot::Missing(at, empty, level) => {
            let mut new = format!("\"{}\":", path[path.len() - 1]);
            if indent.is_some() {
                new.push(' ');
            }
            new += value;
            for name in path[level..path.len() - 1].iter().rev() {
                new = format!("\"{name}\":{{{new}}}");
            }
            if !empty {
                new.push(',');
            }
            if let Some(indent) = indent {
                new = format!("\n{indent}{new}");
                if empty {
                    new.push('\n');
                }
            }
            (at..at, new)
        }
    };
    let mut text = text.to_owned();
    text.replace_range(at, &new);
    (get(&text, path) == Ok(Some(value))).then_some(text)
}

/// The text without the value at `path`, and without its name and comma.
pub fn remove(text: &str, path: &[&str]) -> Option<String> {
    let mut text = text.to_owned();
    while let Spot::Value(_, all) = find(&text, path)? {
        let mut after = Scan {
            text: text.as_bytes(),
            at: all.end,
        };
        after.space();
        let before = text[..all.start].trim_end();
        let comma = after.peek() == Some(b',');
        let end = if comma { after.at + 1 } else { all.end };
        let start = if !comma && before.ends_with(',') {
            before.len() - 1
        } else if text[end..].starts_with('\n') {
            before.len()
        } else {
            all.start
        };
        // A comment in between belongs to someone.
        if text[start..end].contains('/') {
            return None;
        }
        text.replace_range(start..end, "");
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: &[&str] = &["browser", "custom_chrome_frame"];
    const STYLE: &[&str] = &["window.titleBarStyle"];

    #[test]
    fn only_the_one_value_changes() {
        let text = r#"{"a":{"custom_chrome_frame":1},"browser":{"x":[1,{"y":"}"}],"custom_chrome_frame":true,"z":-1.50e3},"b":"\"{"}"#;
        assert_eq!(get(text, FRAME), Ok(Some("true")));
        assert_eq!(
            set(text, FRAME, "false", None).unwrap(),
            text.replace("frame\":true", "frame\":false")
        );
    }

    #[test]
    fn a_missing_value_is_added_where_it_belongs() {
        for (before, after) in [
            ("{}", r#"{"browser":{"custom_chrome_frame":false}}"#),
            (
                r#"{"a":1}"#,
                r#"{"browser":{"custom_chrome_frame":false},"a":1}"#,
            ),
            (
                r#"{"browser":{}}"#,
                r#"{"browser":{"custom_chrome_frame":false}}"#,
            ),
            (
                r#"{"browser":{"x":2},"a":1}"#,
                r#"{"browser":{"custom_chrome_frame":false,"x":2},"a":1}"#,
            ),
        ] {
            assert_eq!(get(before, FRAME), Ok(None));
            let new = set(before, FRAME, "false", None).unwrap();
            assert_eq!(new, after);
            serde_json::from_str::<serde_json::Value>(&new).unwrap();
        }
    }

    #[test]
    fn comments_and_a_comma_at_the_end_stay() {
        let text = "// mine\n{ /* \"window.titleBarStyle\": 1 */\n    \"a\": \"//\", // no }\n    \"b\": [1, 2,],\n}\n";
        assert_eq!(get(text, STYLE), Ok(None));
        let new = set(text, STYLE, "\"native\"", Some("    ")).unwrap();
        assert_eq!(
            new,
            text.replacen('{', "{\n    \"window.titleBarStyle\": \"native\",", 1)
        );
        let back = set(&new, STYLE, "\"custom\"", Some("    ")).unwrap();
        assert_eq!(back, new.replace("native", "custom"));
        assert_eq!(
            set("{}", STYLE, "\"native\"", Some("    ")).unwrap(),
            "{\n    \"window.titleBarStyle\": \"native\"\n}"
        );
    }

    #[test]
    fn a_removed_value_leaves_the_rest() {
        for (before, after) in [
            (
                r#"{"browser":{"custom_chrome_frame":false}}"#,
                r#"{"browser":{}}"#,
            ),
            (
                r#"{"browser":{"custom_chrome_frame":false,"x":2},"a":1}"#,
                r#"{"browser":{"x":2},"a":1}"#,
            ),
            (
                r#"{"browser":{"x":2,"custom_chrome_frame":false},"a":1}"#,
                r#"{"browser":{"x":2},"a":1}"#,
            ),
            (r#"{"a":1}"#, r#"{"a":1}"#),
        ] {
            assert_eq!(remove(before, FRAME).unwrap(), after);
        }
        let text = "{\n    // mine\n    \"a\": 1,\n}\n";
        let new = set(text, STYLE, "\"native\"", Some("    ")).unwrap();
        assert_eq!(remove(&new, STYLE).unwrap(), text);
        let twice = r#"{"window.titleBarStyle":"native","window.titleBarStyle":"custom"}"#;
        assert_eq!(remove(twice, STYLE).unwrap(), "{}");
        let after = "{ // mine\n\"window.titleBarStyle\": \"native\", \"a\": 1}";
        assert_eq!(remove(after, STYLE).unwrap(), "{ // mine\n \"a\": 1}");
        let last = "{ // mine\n\"window.titleBarStyle\": \"native\"}";
        assert_eq!(remove(last, STYLE).unwrap(), "{ // mine\n}");
        let commented = "{\"window.titleBarStyle\": \"native\" /* why */, \"a\": 1}";
        assert_eq!(remove(commented, STYLE), None);
    }

    #[test]
    fn the_last_of_two_counts() {
        let text = r#"{"window.titleBarStyle":"native","window.titleBarStyle":"custom"}"#;
        assert_eq!(get(text, STYLE), Ok(Some("\"custom\"")));
    }

    #[test]
    fn what_cannot_be_understood_is_left_alone() {
        for text in [
            "",
            "[]",
            "{",
            "{\"a\"}",
            "{\"a\":}",
            "{\"a\":1",
            "{\"browser\":1}",
            "{\"a\":\"\\",
            "{\"a\":/",
            "{,}",
        ] {
            assert!(set(text, FRAME, "false", None).is_none(), "{text}");
        }
    }
}
