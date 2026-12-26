//! All that is listed, in the order in which it is numbered.
use super::super::*;
use super::state::Found;
use super::{Group, GroupLayout, KEPT, MenuItem};
use crate::learned::rules::Rules;
use crate::model::folders::Cell;

pub(in crate::surfaces) fn results<'a>(
    data: &View<'a>,
    all: bool,
    query: &str,
    files_current: bool,
    scope: Scope,
    found: &'a Found,
) -> Vec<Group<'a>> {
    if let Some(folder) = &found.open {
        return vec![Group {
            label: super::IN_FOLDER,
            layout: GroupLayout::Tiles,
            items: folder.apps.iter().map(MenuItem::Entry).collect(),
        }];
    }
    let mut groups = if found.only {
        Vec::new()
    } else {
        menu_groups(data, all, query, files_current, scope)
    };
    if let Some(cells) = &found.cells
        && let Some(pinned) = groups.iter_mut().find(|group| group.label == "Pinned")
    {
        pinned.items = cells
            .iter()
            .map(|cell| match cell {
                Cell::Pin(at) => MenuItem::Entry(&data.pins[*at]),
                Cell::Folder { folder, .. } => MenuItem::Folder(&found.folders[*folder]),
            })
            .collect();
    }
    if query.is_empty() && !found.only && size::of(data.appearance) == StartSize::Compact {
        groups.retain(|group| group.label == "Pinned");
    }
    if query.is_empty() && !found.recent.is_empty() {
        let group = Group {
            label: "Recent",
            layout: GroupLayout::Places,
            items: found.recent.iter().map(MenuItem::Recent).collect(),
        };
        groups.insert(1.min(groups.len()), group);
    }
    if data.appearance.learn_from_use {
        put_first(&mut groups, query, &crate::learned::known(query));
    }
    let learned = data.appearance.learn_from_use && !crate::learned::known(query).is_empty();
    let before = if learned || by_name(&groups, query) {
        let actions = |group: &Group<'_>| group.label == "Settings and actions";
        groups.iter().position(actions).unwrap_or(groups.len())
    } else {
        0
    };
    for (at, (label, rows)) in found.extras.iter().enumerate() {
        let group = Group {
            label,
            layout: GroupLayout::Rows,
            items: rows.iter().map(MenuItem::Extra).collect(),
        };
        // Quick actions stand with the other actions.
        let place = match *label {
            "Quick actions" => before + at,
            // These come after everything that was found.
            super::content::FASTER | super::content::INSIDE => groups.len(),
            _ => at,
        };
        groups.insert(place.min(groups.len()), group);
    }
    if !query.is_empty() && !found.only {
        apply_rules(&mut groups, &found.rules);
    }
    if !found.answers.is_empty() {
        let items = found.answers.iter().map(|answer| MenuItem::Answer(answer));
        groups.insert(
            usize::from(groups.first().is_some_and(|group| group.label == KEPT)),
            Group {
                label: "Result",
                layout: GroupLayout::Rows,
                items: items.collect(),
            },
        );
    }
    groups
}

/// Whether what is on top has the query in its name. An app that only mentions
/// the word somewhere does not stand before an action that is called so.
fn by_name(groups: &[Group<'_>], query: &str) -> bool {
    let query = query.trim().to_lowercase();
    let first = groups.first().and_then(|group| group.items.first());
    first.is_some_and(|item| name(*item).to_lowercase().contains(&query))
}

fn name<'a>(item: MenuItem<'a>) -> &'a str {
    match item {
        MenuItem::Entry(entry) => &entry.label,
        MenuItem::Command(command) => command.title,
        MenuItem::Page(page) => page.title,
        MenuItem::Choice(choice) => choice.place.title,
        _ => "",
    }
}

/// Takes out what lies in a left-out folder, and brings what is kept to the
/// top, in the order in which it was kept.
pub(in crate::surfaces) fn apply_rules(groups: &mut Vec<Group<'_>>, rules: &Rules) {
    for group in groups.iter_mut() {
        group.items.retain(|item| {
            !matches!(item, MenuItem::Entry(entry)
                if entry.kind != Kind::App && rules.hides(&entry.path))
        });
    }
    let mut kept = Vec::new();
    for wanted in &rules.kept {
        let is = |item: &MenuItem<'_>| {
            let key = item
                .action(false)
                .and_then(|does| crate::learned::key(&does));
            key.is_some_and(|key| key == wanted.key)
        };
        let found = groups.iter_mut().find_map(|group| {
            let at = group.items.iter().position(is)?;
            Some(group.items.remove(at))
        });
        kept.extend(found);
    }
    groups.retain(|group| !group.items.is_empty());
    if !kept.is_empty() {
        let group = Group {
            label: KEPT,
            layout: GroupLayout::Rows,
            items: kept,
        };
        groups.insert(0, group);
    }
}

/// Moves what was chosen most for this word to the top. An exact name still
/// wins over one that only has the word in it.
pub(in crate::surfaces) fn put_first(
    groups: &mut Vec<Group<'_>>,
    query: &str,
    known: &[(String, f64)],
) {
    if known.is_empty() {
        return;
    }
    let weight = |item: MenuItem<'_>| {
        let key = crate::learned::key(&item.action(false)?)?;
        Some(known.iter().find(|(other, _)| *other == key)?.1)
    };
    let best = groups
        .iter()
        .enumerate()
        .flat_map(|(group, found)| {
            let items = found.items.iter().enumerate();
            items.filter_map(move |(at, &item)| Some((weight(item)?, group, at)))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0));
    let Some((_, group, at)) = best else { return };
    let exact = |item: MenuItem<'_>| name(item).to_lowercase() == query.trim().to_lowercase();
    let mut all = groups.iter().flat_map(|group| &group.items);
    if !exact(groups[group].items[at]) && all.any(|&item| exact(item)) {
        return;
    }
    let item = groups[group].items.remove(at);
    groups[group].items.insert(0, item);
    let first = groups.remove(group);
    groups.insert(0, first);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str) -> Entry {
        Entry {
            label: name.into(),
            path: format!("/made-up/{name}").into(),
            kind: Kind::App,
        }
    }

    fn order(typed: &str, chosen: &[(&str, f64)]) -> Vec<String> {
        let apps = [entry("Terminal"), entry("Text Editor")];
        let files = [entry("te"), entry("test notes")];
        let group = |label, entries: &'static str| Group {
            label,
            layout: GroupLayout::Rows,
            items: match entries {
                "apps" => apps.iter().map(MenuItem::Entry).collect(),
                _ => files[usize::from(typed != "te")..]
                    .iter()
                    .map(MenuItem::Entry)
                    .collect(),
            },
        };
        let mut groups = vec![group("Apps", "apps"), group("Files and folders", "files")];
        let known: Vec<_> = chosen
            .iter()
            .map(|(name, weight)| (format!("/made-up/{name}"), *weight))
            .collect();
        put_first(&mut groups, typed, &known);
        groups
            .iter()
            .flat_map(|group| &group.items)
            .map(|&item| name(item).to_owned())
            .collect()
    }

    #[test]
    fn kept_results_lead_and_left_out_folders_are_gone() {
        let file = |path: &str| Entry {
            label: path.into(),
            path: path.into(),
            kind: Kind::File,
        };
        let apps = [entry("Terminal"), entry("Text Editor")];
        let files = [file("/a/foo/x"), file("/a/foobar/y"), file("/a/z")];
        let group = |label, list: &'static str| Group {
            label,
            layout: GroupLayout::Rows,
            items: match list {
                "apps" => apps.iter().map(MenuItem::Entry).collect(),
                _ => files.iter().map(MenuItem::Entry).collect(),
            },
        };
        let mut groups = vec![group("Apps", "apps"), group("Files and folders", "files")];
        let kept = |key: &str| crate::learned::rules::Kept {
            key: key.into(),
            name: key.into(),
        };
        let rules = Rules {
            no_offer: false,
            left_out: vec!["/a/foo".into()],
            // One of them is not found this time, and one is left out.
            kept: ["/a/z", "/gone", "/a/foo/x", "/made-up/Text Editor"]
                .map(kept)
                .into(),
        };
        apply_rules(&mut groups, &rules);
        let found: Vec<_> = groups
            .iter()
            .map(|group| {
                let names: Vec<_> = group.items.iter().map(|&item| name(item)).collect();
                (group.label, names)
            })
            .collect();
        assert_eq!(
            found,
            [
                (KEPT, vec!["/a/z", "Text Editor"]),
                ("Apps", vec!["Terminal"]),
                ("Files and folders", vec!["/a/foobar/y"]),
            ]
        );
    }

    #[test]
    fn what_was_chosen_most_comes_first() {
        assert_eq!(order("tes", &[]), ["Terminal", "Text Editor", "test notes"]);
        let chosen = [("Text Editor", 1.0), ("test notes", 2.5)];
        assert_eq!(
            order("tes", &chosen),
            ["test notes", "Terminal", "Text Editor"]
        );
    }

    #[test]
    fn an_exact_name_wins_over_a_learned_one() {
        let kept = order("te", &[("Text Editor", 9.0)]);
        assert_eq!(kept, ["Terminal", "Text Editor", "te", "test notes"]);
        let exact = order("te", &[("te", 1.0)]);
        assert_eq!(exact[0], "te");
    }

    #[test]
    fn an_app_that_only_mentions_the_word_is_not_there_by_name() {
        let apps = [entry("Login Window")];
        let group = Group {
            label: "Apps",
            layout: GroupLayout::Rows,
            items: apps.iter().map(MenuItem::Entry).collect(),
        };
        let groups = [group];
        assert!(by_name(&groups, " Window") && !by_name(&groups, "light"));
        assert!(!by_name(&[], "light"));
    }
}
