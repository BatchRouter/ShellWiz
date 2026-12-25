//! How large the icons are, in what order they come and which files share a
//! stack.

use super::*;

/// The kinds that files are stacked by.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Pile {
    Pictures,
    Videos,
    Music,
    Documents,
    Archives,
    Other,
}

impl Pile {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pictures => "Pictures",
            Self::Videos => "Videos",
            Self::Music => "Music",
            Self::Documents => "Documents",
            Self::Archives => "Archives",
            Self::Other => "Other files",
        }
    }

    fn of_type(mime: &str) -> Self {
        let has = |words: &[&str]| words.iter().any(|word| mime.contains(word));
        match mime.split('/').next().unwrap_or_default() {
            "image" => Self::Pictures,
            "video" => Self::Videos,
            "audio" => Self::Music,
            "text" => Self::Documents,
            _ if has(&["pdf", "document", "msword", "ms-excel", "ms-powerpoint"]) => {
                Self::Documents
            }
            _ if has(&["zip", "-tar", "compressed", "archive", "-rar", "debian"]) => Self::Archives,
            _ => Self::Other,
        }
    }

    /// Folders, starters and what is not a file of the desktop stay alone.
    fn of(item: &Item) -> Option<Self> {
        (item.origin == Origin::Desktop && item.entry.kind == Kind::File)
            .then(|| Self::of_type(&item.mime))
    }
}

/// The room of one icon and the edge of its picture.
pub(super) fn measures(size: IconSize) -> (Vec2, f32) {
    match size {
        IconSize::Small => (vec2(88., 84.), 32.),
        IconSize::Normal => (vec2(106., 104.), 48.),
        IconSize::Large => (vec2(128., 132.), 72.),
    }
}

/// Whether the desktop places the icons itself.
pub(super) fn kept(look: &Appearance) -> bool {
    look.icon_stacks || look.icon_sort != IconSort::ByHand
}

/// The icons as they are shown, from what lies on the desktop.
pub(super) fn listed(all: &[Item], look: &Appearance, open: &HashSet<Pile>) -> Vec<Item> {
    if !kept(look) {
        return all.to_vec();
    }
    let (mut files, mut shown): (Vec<_>, Vec<_>) = all
        .iter()
        .cloned()
        .partition(|item| item.origin == Origin::Desktop);
    sort(&mut files, look.icon_sort);
    if !look.icon_stacks {
        shown.append(&mut files);
        return shown;
    }
    let mut piles: Vec<(Pile, Vec<Item>)> = Vec::new();
    for item in files {
        match Pile::of(&item) {
            Some(pile) => match piles.iter_mut().find(|(known, _)| *known == pile) {
                Some((_, held)) => held.push(item),
                None => piles.push((pile, vec![item])),
            },
            None => shown.push(item),
        }
    }
    piles.sort_by_key(|(pile, _)| *pile);
    for (pile, mut held) in piles {
        // One file alone needs no stack.
        if held.len() > 1 {
            shown.push(stack(pile, &held));
            if !open.contains(&pile) {
                continue;
            }
        }
        shown.append(&mut held);
    }
    shown
}

fn sort(files: &mut [Item], by: IconSort) {
    let name = |item: &Item| item.entry.label.to_lowercase();
    let alone = |item: &Item| item.entry.kind != Kind::Folder;
    match by {
        IconSort::ByHand | IconSort::Name => {
            files.sort_by_cached_key(|item| (alone(item), name(item)));
        }
        IconSort::Kind => files.sort_by_cached_key(|item| {
            let ending = item.entry.path.extension().unwrap_or_default();
            (
                alone(item),
                Pile::of(item),
                ending.to_ascii_lowercase(),
                name(item),
            )
        }),
        IconSort::Changed => {
            files.sort_by_cached_key(|item| (std::cmp::Reverse(item.changed), name(item)));
        }
        IconSort::Size => {
            files.sort_by_cached_key(|item| (alone(item), std::cmp::Reverse(item.size), name(item)))
        }
    }
}

/// The icon that stands for several files. It looks like the first of them.
fn stack(pile: Pile, held: &[Item]) -> Item {
    Item {
        entry: Entry {
            label: format!("{} ({})", pile.name(), held.len()),
            path: pile.name().into(),
            kind: Kind::File,
        },
        origin: Origin::Stack(pile),
        mime: held[0].mime.clone(),
        icon: held[0].icon.clone(),
        thumbnail: held[0].thumbnail,
        trusted: true,
        size: 0,
        changed: None,
    }
}

impl Icons {
    /// The choices in use: what was just picked here counts until the saved
    /// settings have caught up.
    pub(super) fn look(&mut self, model: &Model) -> Appearance {
        let saved = model.appearance;
        let picks = |look: Appearance| (look.icon_size, look.icon_sort, look.icon_stacks);
        self.picked
            .take_if(|(before, _)| picks(saved) != picks(*before));
        self.picked.map_or(saved, |(_, picked)| picked)
    }

    pub(super) fn pick(&mut self, ui: &Ui, model: &Model, look: Appearance) {
        self.picked = Some((model.appearance, look));
        ui.ctx().request_repaint();
        if let Err(error) = native::save_view(model, look) {
            crate::log(&format!("Choices of the desktop icons: {error}"));
            self.tell("The choice could not be saved.");
        }
    }

    /// The View and Sort parts of the desktop's own menu.
    pub(super) fn view_menu(&self, ui: &mut Ui) -> Option<Appearance> {
        let look = self.look;
        let mut chosen = None;
        let mut one = |ui: &mut Ui, picked: bool, label: &str, change: Appearance| {
            if crate::sketch::choice(ui, &change, picked, label, 96.) {
                chosen = Some(change);
                ui.close();
            }
        };
        ui.menu_button("View", |ui| {
            ui.horizontal(|ui| {
                for (icon_size, label) in [
                    (IconSize::Small, "Small icons"),
                    (IconSize::Normal, "Normal icons"),
                    (IconSize::Large, "Large icons"),
                ] {
                    let change = Appearance { icon_size, ..look };
                    one(ui, look.icon_size == icon_size, label, change);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                for (icon_stacks, label) in [(false, "Every file"), (true, "Stack by kind")] {
                    let change = Appearance {
                        icon_stacks,
                        ..look
                    };
                    one(ui, look.icon_stacks == icon_stacks, label, change);
                }
            });
        });
        ui.menu_button("Sort", |ui| {
            ui.horizontal(|ui| {
                for (icon_sort, label) in [
                    (IconSort::ByHand, "By hand"),
                    (IconSort::Name, "Name"),
                    (IconSort::Kind, "Kind"),
                    (IconSort::Changed, "Date changed"),
                    (IconSort::Size, "Size"),
                ] {
                    let change = Appearance {
                        icon_sort,
                        icon_stacks: look.icon_stacks && icon_sort != IconSort::ByHand,
                        ..look
                    };
                    let picked = look.icon_sort == icon_sort
                        && !(look.icon_stacks && icon_sort == IconSort::ByHand);
                    one(ui, picked, label, change);
                }
            });
        });
        chosen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, mime: &str, size: u64, age: u64) -> Item {
        let kind = if mime == "inode/directory" {
            Kind::Folder
        } else {
            Kind::File
        };
        Item {
            entry: Entry {
                label: name.into(),
                path: Path::new("/d").join(name),
                kind,
            },
            origin: Origin::Desktop,
            trusted: true,
            mime: mime.into(),
            icon: None,
            thumbnail: false,
            size,
            changed: Some(std::time::UNIX_EPOCH + Duration::from_secs(1_000 - age)),
        }
    }

    fn names(items: &[Item]) -> Vec<&str> {
        items.iter().map(|item| item.entry.label.as_str()).collect()
    }

    fn all() -> Vec<Item> {
        vec![
            file("dir", "inode/directory", 0, 3),
            file("B.png", "image/png", 5, 1),
            file("a.txt", "text/plain", 9, 2),
            file("c.png", "image/png", 7, 4),
        ]
    }

    #[test]
    fn each_order_keeps_what_it_says() {
        let order = |icon_sort| {
            let look = Appearance {
                icon_sort,
                ..Appearance::default()
            };
            listed(&all(), &look, &HashSet::new())
        };
        assert_eq!(names(&order(IconSort::ByHand)), names(&all()));
        assert_eq!(
            names(&order(IconSort::Name)),
            ["dir", "a.txt", "B.png", "c.png"]
        );
        assert_eq!(
            names(&order(IconSort::Kind)),
            ["dir", "B.png", "c.png", "a.txt"]
        );
        assert_eq!(
            names(&order(IconSort::Changed)),
            ["B.png", "a.txt", "dir", "c.png"]
        );
        assert_eq!(
            names(&order(IconSort::Size)),
            ["dir", "a.txt", "c.png", "B.png"]
        );
    }

    #[test]
    fn a_stack_opens_to_its_files_and_closes_again() {
        let look = Appearance {
            icon_stacks: true,
            ..Appearance::default()
        };
        let closed = listed(&all(), &look, &HashSet::new());
        assert_eq!(names(&closed), ["dir", "Pictures (2)", "a.txt"]);
        assert_eq!(closed[1].key(), "stack:Pictures");
        let open = HashSet::from([Pile::Pictures]);
        assert_eq!(
            names(&listed(&all(), &look, &open)),
            ["dir", "Pictures (2)", "B.png", "c.png", "a.txt"]
        );
    }

    #[test]
    fn types_go_into_their_stacks() {
        for (mime, pile) in [
            ("video/mp4", Pile::Videos),
            ("audio/flac", Pile::Music),
            ("application/pdf", Pile::Documents),
            ("application/vnd.oasis.opendocument.text", Pile::Documents),
            ("application/zip", Pile::Archives),
            ("application/x-compressed-tar", Pile::Archives),
            ("application/octet-stream", Pile::Other),
            ("", Pile::Other),
        ] {
            assert_eq!(Pile::of_type(mime), pile, "{mime}");
        }
    }

    #[test]
    fn larger_icons_need_more_room() {
        let [small, normal, large] =
            [IconSize::Small, IconSize::Normal, IconSize::Large].map(measures);
        assert!(small.0.x < normal.0.x && normal.0.x < large.0.x);
        assert!(small.1 < normal.1 && normal.1 < large.1);
    }
}
