//! All signs, their groups and what finds them.

use super::symbols;
use emojis::{Group, SkinTone};
use std::sync::LazyLock;

pub struct Entry {
    /// Without any skin tone.
    pub sign: &'static str,
    pub name: &'static str,
    /// Everything that finds it, in small letters.
    words: String,
    /// A place in `groups`.
    pub group: usize,
    /// It is drawn from the color font.
    pub emoji: bool,
}

const EMOJI_GROUPS: [(Group, &str, &str); 9] = [
    (Group::SmileysAndEmotion, "Smileys", "😀"),
    (Group::PeopleAndBody, "People", "👋"),
    (Group::AnimalsAndNature, "Animals and nature", "🐻"),
    (Group::FoodAndDrink, "Food and drink", "🍎"),
    (Group::TravelAndPlaces, "Travel and places", "🚗"),
    (Group::Activities, "Activities", "⚽"),
    (Group::Objects, "Objects", "💡"),
    (Group::Symbols, "Symbols", "❗"),
    (Group::Flags, "Flags", "🏁"),
];

/// The first group of plain signs.
pub const PLAIN: usize = EMOJI_GROUPS.len();

/// The name of each group and the sign on its tab.
pub fn groups() -> impl Iterator<Item = (&'static str, &'static str)> {
    let emoji = EMOJI_GROUPS.iter().map(|(_, name, sign)| (*name, *sign));
    emoji.chain(symbols::GROUPS.iter().map(|(name, sign, _)| (*name, *sign)))
}

pub static ALL: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let mut all = Vec::new();
    for emoji in emojis::iter() {
        let group = EMOJI_GROUPS
            .iter()
            .position(|(group, ..)| *group == emoji.group());
        let mut words = emoji.name().to_lowercase();
        for short in emoji.shortcodes() {
            words.push(' ');
            words.push_str(&short.replace('_', " "));
        }
        all.push(Entry {
            sign: emoji.as_str(),
            name: emoji.name(),
            words,
            group: group.unwrap_or(0),
            emoji: true,
        });
    }
    for (place, (group, _, signs)) in symbols::GROUPS.iter().enumerate() {
        for (sign, name) in signs.split('|').filter_map(|one| one.split_once(' ')) {
            all.push(Entry {
                sign,
                name,
                words: format!("{name} {}", group.to_lowercase()),
                group: PLAIN + place,
                emoji: false,
            });
        }
    }
    all
});

/// Every word of the query has to be there. Whole names come first, then names
/// that start like that, then what has a word that does.
pub fn search(query: &str) -> Vec<&'static Entry> {
    let query = query.trim().to_lowercase();
    let wanted: Vec<&str> = query.split_whitespace().collect();
    let starts = |entry: &Entry, word: &str| {
        let mut words = entry.words.split([' ', '-']);
        words.any(|own| own.starts_with(word))
    };
    let mut found: Vec<(u8, &Entry)> = ALL
        .iter()
        .filter(|entry| wanted.iter().all(|word| entry.words.contains(word)))
        .map(|entry| {
            let rank = if entry.name.eq_ignore_ascii_case(&query) {
                0
            } else if entry.words.starts_with(&query) {
                1
            } else if wanted.iter().all(|word| starts(entry, word)) {
                2
            } else {
                3
            };
            (rank, entry)
        })
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, entry)| entry).collect()
}

pub fn entry(sign: &str) -> Option<&'static Entry> {
    ALL.iter().find(|entry| entry.sign == sign)
}

/// The tones a person can choose from, the one without first.
pub const TONES: [SkinTone; 6] = [
    SkinTone::Default,
    SkinTone::Light,
    SkinTone::MediumLight,
    SkinTone::Medium,
    SkinTone::MediumDark,
    SkinTone::Dark,
];

pub fn has_tones(sign: &str) -> bool {
    emojis::get(sign).is_some_and(|emoji| emoji.skin_tone().is_some())
}

/// The sign in this tone, or as it is when it has none.
pub fn toned(sign: &'static str, tone: u8) -> &'static str {
    let tone = TONES.get(usize::from(tone)).copied();
    let tone = tone.unwrap_or(SkinTone::Default);
    emojis::get(sign)
        .and_then(|emoji| emoji.with_skin_tone(tone))
        .map_or(sign, emojis::Emoji::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(query: &str) -> &'static str {
        search(query).first().map_or("", |entry| entry.sign)
    }

    #[test]
    fn signs_are_found_by_their_names() {
        assert_eq!(first("euro"), "€");
        assert_eq!(first("arrow left"), "←");
        assert_eq!(first("arrow"), "←");
        assert_eq!(first("Grinning Face"), "😀");
        assert!(search("sweden").iter().any(|entry| entry.sign == "🇸🇪"));
        assert!(search("no such sign at all").is_empty());
        assert_eq!(search("").len(), ALL.len());
    }

    #[test]
    fn every_sign_is_in_a_group() {
        let count = groups().count();
        for group in 0..count {
            assert!(ALL.iter().any(|entry| entry.group == group), "{group}");
        }
        assert!(ALL.iter().all(|entry| entry.group < count));
        assert_eq!(entry("€").map(|entry| entry.emoji), Some(false));
    }

    #[test]
    fn a_tone_changes_people_and_hands_only() {
        assert_eq!(toned("👋", 3), "👋🏽");
        assert_eq!(toned("👋", 0), "👋");
        assert_eq!(toned("👋", 99), "👋");
        assert_eq!(toned("😀", 3), "😀");
        assert!(has_tones("👋") && !has_tones("😀") && !has_tones("€"));
    }
}
