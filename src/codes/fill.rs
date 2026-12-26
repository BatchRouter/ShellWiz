//! What a code becomes, with the words in braces filled in. The window manager
//! builds this file too.

/// The most that a code can become, so that typing it stays quick.
pub const LONGEST: usize = 2000;

/// What is filled in.
pub struct With<'a> {
    /// Seconds since 1970 on the clock of this place.
    pub now: i64,
    pub clipboard: &'a str,
}

pub fn needs_clipboard(text: &str) -> bool {
    text.contains("{clipboard}")
}

/// The text to type, and how many characters are after the cursor.
pub fn fill(text: &str, with: &With) -> (String, usize) {
    let day = with.now.div_euclid(crate::civil::DAY);
    let of_day = with.now.rem_euclid(crate::civil::DAY);
    let (year, month, of_month) = crate::civil::date(day);
    let mut out = String::new();
    let mut cursor = None;
    let mut left = text;
    while let Some(at) = left.find('{') {
        out.push_str(&left[..at]);
        left = &left[at..];
        let after = |word: &str| left.strip_prefix(word);
        left = if let Some(rest) = after("{date}") {
            out.push_str(&format!("{year:04}-{month:02}-{of_month:02}"));
            rest
        } else if let Some(rest) = after("{time}") {
            let minutes = of_day / 60;
            out.push_str(&format!("{:02}:{:02}", minutes / 60, minutes % 60));
            rest
        } else if let Some(rest) = after("{clipboard}") {
            out.push_str(&clean(with.clipboard));
            rest
        } else if let Some(rest) = after("{cursor}") {
            // The first one counts.
            cursor = cursor.or(Some(out.len()));
            rest
        } else {
            out.push('{');
            &left[1..]
        };
    }
    out.push_str(left);
    if let Some((end, _)) = out.char_indices().nth(LONGEST) {
        out.truncate(end);
    }
    let back = cursor
        .and_then(|at| out.get(at..))
        .map_or(0, |rest| rest.chars().count());
    (out, back)
}

/// Keys such as Escape must not come out of the clipboard.
fn clean(text: &str) -> String {
    let kept = text
        .chars()
        .filter(|one| !one.is_control() || matches!(one, '\n' | '\t'));
    kept.take(LONGEST).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(text: &str, clipboard: &str) -> (String, usize) {
        // 2026-12-26 14:05:09
        let now = crate::civil::days(2026, 12, 26) * crate::civil::DAY + 14 * 3600 + 5 * 60 + 9;
        fill(text, &With { now, clipboard })
    }

    #[test]
    fn words_in_braces_are_filled_in() {
        assert_eq!(filled("{date} {time}", "").0, "2026-12-26 14:05");
        assert_eq!(filled("<{clipboard}>", "a\r\n\u{1b}b").0, "<a\nb>");
        assert_eq!(filled("{x} { {date", "").0, "{x} { {date");
    }

    #[test]
    fn the_clipboard_is_not_filled_in_a_second_time() {
        assert_eq!(
            filled("{clipboard}", "{date}{cursor}"),
            ("{date}{cursor}".into(), 0)
        );
    }

    #[test]
    fn the_cursor_is_counted_from_the_end_in_characters() {
        assert_eq!(filled("Hej {cursor}!\nÅ", ""), ("Hej !\nÅ".into(), 3));
        assert_eq!(filled("a{cursor}b{cursor}c", ""), ("abc".into(), 2));
        assert_eq!(filled("abc", "").1, 0);
    }

    #[test]
    fn a_long_text_is_cut() {
        let long = "å".repeat(LONGEST);
        let (out, back) = filled("{clipboard}{clipboard}{cursor}", &long);
        assert_eq!((out.chars().count(), back), (LONGEST, 0));
    }
}
