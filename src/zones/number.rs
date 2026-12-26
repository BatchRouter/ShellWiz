//! A number of one or two digits at the start of a text. The window manager
//! reads time zones too, and needs it for them.

pub fn number(text: &str) -> Option<(i64, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (digits, rest) = text.split_at(end);
    (digits.len() <= 2)
        .then(|| digits.parse().ok())?
        .map(|number| (number, rest))
}
