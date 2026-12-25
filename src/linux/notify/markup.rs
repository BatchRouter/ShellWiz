//! The little markup that a body may carry, taken out.

/// Longer results are cut anyway, so reading stops early.
const MOST: usize = 4000;
const MAX_TAG: usize = 4096;

/// The allowed body markup as plain text. Anything else stays as written.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if out.len() > MOST {
            break;
        }
        if c == '<'
            // A tag is short. Looking further each time is slow in a huge body.
            && let Some(end) = rest.bytes().take(MAX_TAG).position(|byte| byte == b'>')
            && let Some(replacement) = tag(&rest[1..end])
        {
            out.push_str(&replacement);
            rest = &rest[end + 1..];
        } else if c == '&'
            && let Some((value, length)) = entity(rest)
        {
            out.push(value);
            rest = &rest[length..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// What a known tag is replaced with. None when it is not markup.
fn tag(inner: &str) -> Option<String> {
    let name = inner
        .trim_start_matches('/')
        .split([' ', '\n', '/'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match name.as_str() {
        "b" | "i" | "u" | "a" => Some(String::new()),
        "br" => Some("\n".into()),
        "img" => Some(
            inner
                .split_once("alt=\"")
                .and_then(|(_, rest)| rest.split_once('"'))
                .map(|(alt, _)| alt.to_owned())
                .unwrap_or_default(),
        ),
        _ => None,
    }
}

fn entity(text: &str) -> Option<(char, usize)> {
    let end = text.bytes().take(12).position(|b| b == b';')?;
    let value = match &text[1..end] {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        number => {
            let digits = number.strip_prefix('#')?;
            let code = match digits.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => digits.parse(),
            };
            char::from_u32(code.ok()?).filter(|c| !c.is_control() || *c == '\n')?
        }
    };
    Some((value, end + 1))
}
