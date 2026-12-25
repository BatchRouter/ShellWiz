//! What each source of results finds: settings, actions, apps and places.
use super::super::*;
use super::{Group, GroupLayout, MatchRank, MenuItem, SearchQuery};
use crate::mark::Place;

/// Pages, single options and commands. A page that is asked for by its name
/// also shows what can be chosen there.
pub(in crate::surfaces) fn settings_and_actions<'a>(
    query: &SearchQuery,
    choices: &'static [Choice],
    most: usize,
) -> Vec<MenuItem<'a>> {
    if query.compact.len() < 2 {
        return Vec::new();
    }
    let commands = crate::commands::ALL
        .iter()
        .filter(|command| !command.words.is_empty())
        .map(|command| (command.title, command.words, MenuItem::Command(command)));
    // The first page is what the "Settings" command opens.
    let pages = crate::pages::ALL
        .iter()
        .skip(1)
        // One without its device is not in the sidebar either.
        .filter(|page| crate::pages::present(page.id))
        .map(|page| (page.title, page.words, MenuItem::Page(page)));
    let mut found: Vec<_> = commands
        .chain(pages)
        .filter_map(|(title, words, item)| Some((query.rank_words(title, words)?, item)))
        .collect();
    found.extend(choices.iter().filter_map(|choice| {
        let Place { card, title } = choice.place;
        let near = format!("{title} {card}");
        let words = format!("{near} {}", choice.page.title);
        // Its card alone would bring everything that is on it.
        if !query.touches(title) {
            return None;
        }
        let rank = query.rank_words(title, &near).or_else(|| {
            let found = query.rank_words(title, &words);
            found.map(|_| MatchRank::Initials)
        })?;
        Some((rank, MenuItem::Choice(choice)))
    }));
    found.sort_by_key(|(rank, _)| *rank);
    // Guess at typing mistakes only when nothing fits as it is written.
    let guess = found
        .first()
        .is_some_and(|(rank, _)| *rank == MatchRank::Typo);
    let mut found: Vec<_> = found
        .into_iter()
        .filter(|(rank, _)| guess || *rank != MatchRank::Typo)
        .map(|(_, item)| item)
        .collect();
    let named = found.iter().find_map(|item| match item {
        MenuItem::Page(page) => {
            let rank = query.rank(page.title, false)?;
            (rank <= MatchRank::WordPrefix).then_some(*page)
        }
        _ => None,
    });
    if let Some(page) = named {
        let listed = |choice: &Choice, found: &[MenuItem<'_>]| {
            found
                .iter()
                .any(|item| matches!(item, MenuItem::Choice(other) if other.place == choice.place))
        };
        for choice in choices.iter().filter(|choice| choice.page.id == page.id) {
            if found.len() >= most {
                break;
            }
            if !listed(choice, &found) {
                found.push(MenuItem::Choice(choice));
            }
        }
    }
    found.truncate(most);
    found
}

pub(in crate::surfaces) fn group<'a>(
    label: &'static str,
    layout: GroupLayout,
    entries: &'a [Entry],
) -> Group<'a> {
    Group {
        label,
        layout,
        items: entries.iter().map(MenuItem::Entry).collect(),
    }
}

pub(in crate::surfaces) fn matching<'a>(
    label: &'static str,
    entries: &'a [Entry],
    pins: &[Entry],
    query: &SearchQuery,
) -> Group<'a> {
    let mut scored: Vec<_> = entries
        .iter()
        .filter_map(|entry| {
            let app = entry.kind == Kind::App;
            let name_rank = query.rank(&entry.label, app);
            let stem_rank = entry
                .path
                .file_stem()
                .filter(|_| app)
                .and_then(|stem| query.rank(&stem.to_string_lossy(), true));
            // Users coming from the Windows shell often search for Explorer.
            let aliases = if app
                && (filewiz_named(&entry.label)
                    || entry
                        .path
                        .file_name()
                        .is_some_and(|s| s.eq_ignore_ascii_case("explorer.exe")))
            {
                &["Files", "File Explorer", "Windows Explorer", "explorer.exe"][..]
            } else {
                &[]
            };
            let rank = name_rank
                .into_iter()
                .chain(stem_rank)
                .chain(aliases.iter().filter_map(|name| query.rank(name, false)))
                .min()?;
            let pin_order = pins
                .iter()
                .position(|pin| pin.path == entry.path)
                .unwrap_or(usize::MAX);
            Some(((rank, pin_order), MenuItem::Entry(entry)))
        })
        .collect();
    scored.sort_by_key(|(rank, _)| *rank);
    Group {
        label,
        layout: GroupLayout::Rows,
        items: scored.into_iter().map(|(_, item)| item).collect(),
    }
}
