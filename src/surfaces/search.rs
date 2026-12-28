//! The search box, and which apps, windows and files Start lists for it.
use super::*;
use eframe::egui::Context;

mod command_line;
mod content;
mod contexts;
mod extra;
pub(super) use extra::{Extra, extra_button};
#[cfg_attr(target_os = "linux", path = "../linux/search.rs")]
#[cfg_attr(not(target_os = "linux"), path = "search/other.rs")]
mod native;
mod pinned;
mod programs;
#[cfg(target_os = "linux")]
pub(crate) use programs::part_of_the_system;
mod quick;
mod recent;
pub(super) use recent::Recent;
#[cfg(target_os = "linux")]
pub(crate) use recent::forget as forget_recent;
mod results;
pub(super) use results::results;
mod marks;
mod state;
pub(super) use marks::{drawn, glide};
use marks::{mark, mark_id};
pub(super) use state::{FolderTile, Shows, State};
mod rank;
pub(super) use rank::{MatchRank, SearchQuery};
mod sources;
use sources::group;
pub(super) use sources::{matching, settings_and_actions};

/// Whether nothing was found and only the offers of the search are listed.
pub(super) fn only_offers(groups: &[Group<'_>]) -> bool {
    let offer = |group: &Group<'_>| [content::FASTER, content::INSIDE].contains(&group.label);
    !groups.is_empty() && groups.iter().all(offer)
}

/// Such a query is not searched among the file names.
pub(super) fn searches_inside(query: &str) -> bool {
    content::asked(query).is_some()
}

/// The heading over the body while something is searched for.
pub(super) const RESULTS: &str = "Search results";
/// Results that somebody keeps at the top.
pub(super) const KEPT: &str = "Kept at the top";
/// The apps of an open folder.
pub(super) const IN_FOLDER: &str = "In the folder";

impl Surfaces {
    /// The search box. In the launcher it is as wide as the panel, with a line
    /// below instead of a frame.
    pub(super) fn search(
        &mut self,
        ui: &mut Ui,
        data: &View<'_>,
        rect: Rect,
        launcher: bool,
    ) -> SearchKeys {
        let id = ui.make_persistent_id("launcher_search");
        if std::mem::take(&mut self.focus_search) {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        let focused = ui.memory(|memory| memory.has_focus(id));
        let at_end = cursor_at_end(ui, id, &self.query);
        let mut keys = if focused && self.work.file_menu.is_none() {
            ui.input_mut(|input| {
                let up = input.count_and_consume_key(Modifiers::NONE, Key::ArrowUp) as isize;
                let down = input.count_and_consume_key(Modifiers::NONE, Key::ArrowDown) as isize;
                let pin = input.consume_key(Modifiers::CTRL, Key::Enter);
                let launch = input.consume_key(Modifiers::NONE, Key::Enter);
                let actions = input.consume_key(Modifiers::SHIFT, Key::F10)
                    || (at_end && input.consume_key(Modifiers::NONE, Key::ArrowRight));
                SearchKeys {
                    move_by: down - up,
                    launch,
                    pin,
                    actions,
                    changed: false,
                }
            })
        } else {
            SearchKeys::default()
        };
        if launcher {
            let line = Stroke::new(1.0_f32, colors().line);
            ui.painter()
                .hline(rect.shrink(1.0).x_range(), rect.bottom(), line);
        } else {
            panel(ui.painter(), rect, RADIUS, colors().bg, colors().line);
        }
        let (icon_at, icon_size, text_at, text_size) = if launcher {
            (30.0, 22.0, 54.0, 19.0)
        } else {
            (22.0, 18.0, 41.0, 14.0)
        };
        icon(
            ui.painter(),
            pos2(rect.left() + icon_at, rect.center().y),
            icon_size,
            Icon::Search,
            if focused {
                colors().accent
            } else {
                colors().muted
            },
        );

        let taken = match (self.query.is_empty(), launcher) {
            (true, _) => 12.0,
            (false, true) => 48.0,
            (false, false) => 38.0,
        };
        let right = rect.right() - taken;
        let edit_rect = Rect::from_min_max(
            pos2(rect.left() + text_at, rect.top() + 2.0),
            pos2(right, rect.bottom() - 2.0),
        );
        let font = fonts::font(ui.ctx(), text_size, fonts::REGULAR);
        let hint = if data.file_search {
            "Search apps, settings and files"
        } else {
            "Search apps, settings and places"
        };
        let response = ui.place(
            edit_rect,
            egui::TextEdit::singleline(&mut self.query)
                .interactive(self.work.file_menu.is_none())
                .id(id)
                .font(font)
                .text_color(colors().text)
                .hint_text(egui::RichText::new(hint).color(colors().muted))
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .vertical_align(Align::Center)
                .desired_width(edit_rect.width())
                .min_size(edit_rect.size())
                .return_key(None),
        );
        let clear_at = rect.right() - if launcher { 44.0 } else { 34.0 };
        let high = size::hit(data.appearance, 28.0);
        let clear = at(
            clear_at + 27.0 - high,
            rect.center().y - high / 2.0,
            high,
            high,
        );
        let cleared = !self.query.is_empty()
            && icon_control(
                ui,
                clear,
                "clear_search",
                "Clear search",
                Icon::Close,
                colors().muted,
            )
            .clicked();
        if cleared {
            self.query.clear();
            response.request_focus();
        }
        keys.changed = response.changed() || cleared;
        if keys.changed {
            crate::rainbow::hear(ui.ctx(), &self.query);
        }
        self.keep_mark(ui.ctx(), data, keys.changed);
        keys
    }

    /// Moves the mark to where the chosen result is now. Without a choice the
    /// best result has it.
    pub(super) fn keep_mark(&mut self, ctx: &Context, data: &View<'_>, changed: bool) {
        let mut mark = mark(ctx);
        // Somebody else took the mark away, so the choice is gone too.
        if (self.selected.is_none() && mark.marked) || self.query.trim().is_empty() {
            mark.chosen = None;
        }
        mark.marked = false;
        let found = mark.chosen.and_then(|key| {
            let listed = self.listed(ctx, data, changed);
            listed.iter().position(|&other| other == key)
        });
        if found.is_some() {
            self.selected = found;
            mark.follow |= changed;
        } else {
            mark.chosen = None;
            if changed {
                self.selected = None;
                self.reset_scroll = true;
            }
        }
        ctx.data_mut(|data| data.insert_temp(mark_id(), mark));
    }

    /// The results in the order in which `menu` numbers them.
    fn listed(&mut self, ctx: &Context, data: &View<'_>, changed: bool) -> Vec<Id> {
        let found = self.found(ctx, data);
        let query = self.query.trim();
        let groups = results(data, self.all_apps, query, !changed, self.scope, &found);
        groups
            .iter()
            .flat_map(|group| group.items.iter().map(|item| item.key(group.label)))
            .collect()
    }
}

#[derive(Default)]
pub(super) struct SearchKeys {
    pub(super) move_by: isize,
    pub(super) launch: bool,
    pub(super) pin: bool,
    /// Asks what can be done with the chosen result.
    pub(super) actions: bool,
    pub(super) changed: bool,
}

/// Whether the text cursor cannot go further right.
fn cursor_at_end(ui: &Ui, id: Id, text: &str) -> bool {
    let end = text.chars().count();
    let state = egui::TextEdit::load_state(ui.ctx(), id);
    let range = state.and_then(|state| state.cursor.char_range());
    end > 0 && range.is_some_and(|range| range.primary.index == end && range.secondary.index == end)
}

pub(super) fn move_selection(
    selected: Option<usize>,
    count: usize,
    delta: isize,
    preselect: bool,
) -> Option<usize> {
    if count == 0 || (selected.is_none() && delta == 0 && !preselect) {
        return None;
    }
    let start = selected.map_or(if delta > 0 { -1 } else { 0 }, |index| {
        index.min(count - 1) as isize
    });
    Some((start + delta).rem_euclid(count as isize) as usize)
}

#[derive(Clone, Copy)]
pub(super) enum MenuItem<'a> {
    Entry(&'a Entry),
    /// What was installed or used lately.
    Recent(&'a Recent),
    /// Pinned apps that are shown together.
    Folder(&'a FolderTile),
    Task(&'a Task),
    /// The result of a sum or a conversion.
    Answer(&'a str),
    Command(&'static Command),
    /// A page of the settings.
    Page(&'static Page),
    /// An option on such a page.
    Choice(&'static Choice),
    /// A row of the search itself. It is not an action of the shell.
    Extra(&'a Extra),
}

impl MenuItem<'_> {
    /// What tells a result from the others, wherever it stands.
    pub(super) fn key(self, group: &str) -> Id {
        let id = Id::new(group);
        match self {
            Self::Entry(entry) => id.with((&entry.path, &entry.label)),
            Self::Recent(recent) => id.with(("recent", &recent.entry.path)),
            Self::Folder(folder) => id.with(("folder", &folder.apps[0].path)),
            Self::Task(task) => id.with(("window", task.id, task.pid)),
            Self::Answer(answer) => id.with(("answer", answer)),
            Self::Command(command) => id.with(("command", command.id)),
            Self::Page(page) => id.with(("page", page.id)),
            Self::Choice(choice) => {
                let place = choice.place;
                id.with((choice.page.id, place.card, place.title))
            }
            Self::Extra(extra) => id.with(("extra", &extra.title, &extra.detail)),
        }
    }

    /// What can be done with it besides opening it.
    pub(super) fn about(self) -> Option<Shows> {
        if let Self::Entry(entry) = self {
            return Some(Shows::Actions(entry.clone()));
        }
        if let Self::Extra(extra) = self
            && let extra::Do::Index(offer) = &extra.does
        {
            return Some(Shows::Faster(offer.clone()));
        }
        let name = match self {
            Self::Command(command) => command.title.to_owned(),
            Self::Page(page) => page.title.to_owned(),
            Self::Choice(choice) => format!("{} · {}", choice.place.title, choice.page.title),
            _ => return None,
        };
        let action = self.action(false)?;
        crate::learned::key(&action)?;
        Some(Shows::Other { name, action })
    }

    pub(super) fn action(self, pin: bool) -> Option<Action> {
        match (self, pin) {
            (Self::Entry(entry), false) => Some(Action::Launch(entry.clone())),
            (Self::Entry(entry), true) => Some(Action::Pin(entry.clone())),
            (Self::Folder(_), _) => None,
            (Self::Recent(recent), false) => Some(Action::Launch(recent.entry.clone())),
            (Self::Recent(recent), true) => Some(Action::Pin(recent.entry.clone())),
            (Self::Task(task), false) => Some(Action::Task(task.id)),
            (Self::Answer(answer), false) => Some(Action::Copy(answer.to_owned())),
            (Self::Command(command), false) => Some(command.action.clone()),
            (Self::Page(page), false) => Some(Action::SettingsPage(page.id)),
            (Self::Choice(choice), false) => {
                Some(Action::SettingsOption(choice.page.id, choice.place))
            }
            (Self::Extra(_), _) | (_, true) => None,
        }
    }

    /// Whether typing and Enter are not enough to choose this.
    pub(super) fn needs_a_choice(self) -> bool {
        match self {
            Self::Command(command) => command.ends_session(),
            Self::Extra(extra) => extra.needs_pick,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum GroupLayout {
    Tiles,
    Places,
    /// One below the other, with little room between them.
    List,
    Rows,
}

pub(super) struct Group<'a> {
    pub(super) label: &'static str,
    pub(super) layout: GroupLayout,
    pub(super) items: Vec<MenuItem<'a>>,
}

pub(super) fn menu_groups<'a>(
    data: &View<'a>,
    all: bool,
    query: &str,
    files_current: bool,
    scope: Scope,
) -> Vec<Group<'a>> {
    let task_items = |query: Option<&SearchQuery>| {
        data.tasks
            .iter()
            .filter(|task| {
                query.is_none_or(|query| {
                    query.rank(&task.app, true).is_some()
                        || query
                            .rank(&format!("{} {}", task.app, task.title), false)
                            .is_some()
                })
            })
            .map(MenuItem::Task)
            .collect()
    };
    let mut groups = if query.is_empty() {
        if all {
            vec![group("All apps", GroupLayout::Rows, data.apps)]
        } else {
            vec![
                group("Pinned", GroupLayout::Tiles, data.pins),
                Group {
                    label: "Places",
                    layout: GroupLayout::Places,
                    items: data
                        .places
                        .iter()
                        .filter(|place| !data.pins.iter().any(|entry| entry.path == place.path))
                        .map(MenuItem::Entry)
                        .collect(),
                },
                Group {
                    label: "Open windows",
                    layout: GroupLayout::Rows,
                    items: task_items(None),
                },
            ]
        }
    } else {
        let query = SearchQuery::new(query);
        let mut groups = Vec::new();
        if scope.includes(Scope::Apps) {
            groups.push(matching("Apps", data.apps, data.pins, &query));
        }
        if scope.includes(Scope::Windows) {
            groups.push(Group {
                label: "Open windows",
                layout: GroupLayout::Rows,
                items: task_items(Some(&query)),
            });
        }
        if scope.includes(Scope::Settings) {
            // The best few, so that places and files stay in sight.
            let most = if scope == Scope::All { 6 } else { 40 };
            groups.push(Group {
                label: "Settings and actions",
                layout: GroupLayout::Rows,
                items: settings_and_actions(&query, crate::pages::choices(), most),
            });
        }
        if scope.includes(Scope::Places) {
            groups.push(matching("Places", data.places, data.pins, &query));
        }
        if scope.includes(Scope::Files) && files_current && data.file_search {
            groups.push(group("Files and folders", GroupLayout::Rows, data.files));
        }
        groups
    };
    groups.retain(|group| !group.items.is_empty() || group.layout == GroupLayout::Tiles);
    groups
}
