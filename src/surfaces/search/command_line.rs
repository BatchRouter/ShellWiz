//! A text that starts with `>` is a program and its arguments. It is split here
//! and never given to a shell, so nothing in it has a second meaning.
use super::super::*;
use super::extra::{Do, Extra};

/// Splits at spaces. Quotes keep spaces, and a backslash takes the next
/// character as it is. On Windows it separates folders, so there it only does
/// that before a quote.
pub(in crate::surfaces) fn split(text: &str, windows: bool) -> Result<Vec<String>, &'static str> {
    const OPEN: &str = "A quote is still open.";
    let mut parts = Vec::new();
    let mut part: Option<String> = None;
    let mut quote = None;
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match (character, quote) {
            ('\\', None | Some('"')) => {
                let next = chars.peek().copied();
                let escapes = match next {
                    Some('"') => true,
                    Some('\'') => !windows && quote.is_none(),
                    Some('\\') => !windows,
                    Some(_) => !windows && quote.is_none(),
                    None if windows => false,
                    None => return Err("Something is missing after the last backslash."),
                };
                let taken = if escapes { chars.next() } else { None };
                part.get_or_insert_default().push(taken.unwrap_or('\\'));
            }
            ('"' | '\'', None) if !(windows && character == '\'') => {
                quote = Some(character);
                part.get_or_insert_default();
            }
            (_, Some(open)) if character == open => quote = None,
            (_, None) if character.is_whitespace() => parts.extend(part.take()),
            _ => part.get_or_insert_default().push(character),
        }
    }
    if quote.is_some() {
        return Err(OPEN);
    }
    parts.extend(part);
    match parts.first() {
        Some(program) if !program.is_empty() => Ok(parts),
        _ => Err("Type the name of a program after >."),
    }
}

/// The rows for what stands after the `>`.
pub(super) fn rows(text: &str) -> Vec<Extra> {
    let line = match split(text, cfg!(windows)) {
        Ok(line) => line,
        Err(wrong) => return vec![Extra::note(Icon::Code, wrong, "")],
    };
    let program = &line[0];
    let arguments = line[1..].join("  ·  ");
    let start = |title, terminal| {
        let line = line.clone();
        Extra::new(
            Icon::Code,
            title,
            arguments.clone(),
            Do::Start { line, terminal },
        )
    };
    vec![
        start(format!("Start {program}"), false),
        start(format!("Start {program} in a terminal"), true),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_split_as_it_is_written() {
        let split = |text| split(text, false).expect(text);
        assert_eq!(split("  ls  -l /tmp "), ["ls", "-l", "/tmp"]);
        assert_eq!(
            split(r#"open "my file" 'a  b' c\ d"#),
            ["open", "my file", "a  b", "c d"]
        );
        assert_eq!(
            split(r#"say "he said \"no\"" '\n' """#),
            ["say", r#"he said "no""#, r"\n", ""]
        );
        // Nothing a shell would do happens.
        assert_eq!(
            split("echo $HOME; rm * | x"),
            ["echo", "$HOME;", "rm", "*", "|", "x"]
        );
    }

    #[test]
    fn windows_keeps_its_folders() {
        let split = |text| split(text, true).expect(text);
        assert_eq!(
            split(r#""C:\My Tools\a.exe" \\server\share "a \"b\"" it's end\"#),
            [
                r"C:\My Tools\a.exe",
                r"\\server\share",
                r#"a "b""#,
                "it's",
                r"end\"
            ]
        );
    }

    #[test]
    fn wrong_input_is_said() {
        for text in [
            "",
            "   ",
            "\"",
            "say 'open",
            r#"say "a\""#,
            "end\\",
            "\"\" x",
        ] {
            assert!(split(text, false).is_err(), "{text:?}");
        }
    }
}
