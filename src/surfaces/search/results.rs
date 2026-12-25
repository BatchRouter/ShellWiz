//! All that is listed, in the order in which it is numbered.
use super::super::*;
use super::state::Found;
use super::{Group, GroupLayout, MenuItem};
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
    let before = groups
        .iter()
        .position(|group| group.label == "Settings and actions")
        .unwrap_or(groups.len());
    for (at, (label, rows)) in found.extras.iter().enumerate() {
        let group = Group {
            label,
            layout: GroupLayout::Rows,
            items: rows.iter().map(MenuItem::Extra).collect(),
        };
        // Quick actions stand with the other actions.
        let place = if *label == "Quick actions" {
            before + at
        } else {
            at
        };
        groups.insert(place.min(groups.len()), group);
    }
    if !found.answers.is_empty() {
        let items = found.answers.iter().map(|answer| MenuItem::Answer(answer));
        groups.insert(
            0,
            Group {
                label: "Result",
                layout: GroupLayout::Rows,
                items: items.collect(),
            },
        );
    }
    groups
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
}
