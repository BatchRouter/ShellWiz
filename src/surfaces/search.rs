//! The search box, and which apps, windows and files Start lists for it.
use super::*;
use crate::mark::Place;
use eframe::egui::Context;
use std::collections::HashMap;
use wiz_ui::motion::{self, Speed};

/// The heading over the body while something is searched for.
pub(super) const RESULTS: &str = "Search results";

/// Which result the person chose. Rows are known by their entry, so that the
/// mark stays on it when the results change.
#[derive(Clone, Copy, Default)]
struct Mark {
    chosen: Option<Id>,
    /// Whether a row had the mark in the last frame.
    marked: bool,
    /// The chosen row may have left the sight.
    follow: bool,
}

fn mark_id() -> Id {
    Id::new("marked result")
}

fn mark(ctx: &Context) -> Mark {
    ctx.data(|data| data.get_temp(mark_id()))
        .unwrap_or_default()
}

/// Called with every result as it is drawn at `area`. Whether to bring it into
/// sight.
pub(super) fn drawn(ui: &Ui, key: Id, area: Rect, marked: bool, by_keys: bool) -> bool {
    let mut mark = mark(ui.ctx());
    mark.marked |= marked;
    // Rows that glide under a pointer that rests are not pointed at.
    let moved = |event: &egui::Event| matches!(event, egui::Event::PointerMoved(_));
    let pointed =
        ui.input(|input| input.events.iter().any(moved)) && ui.rect_contains_pointer(area);
    if pointed || (marked && by_keys) {
        if mark.chosen != Some(key) && !marked {
            ui.ctx().request_repaint();
        }
        mark.chosen = Some(key);
    }
    let follow = marked && std::mem::take(&mut mark.follow);
    ui.data_mut(|data| data.insert_temp(mark_id(), mark));
    follow
}

#[derive(Clone, Default)]
struct Rows {
    pass: u64,
    /// The rows of the last frame and of this one, each with the number of its
    /// arrival, so that one that returns does not come from where it was.
    before: HashMap<Id, u32>,
    now: HashMap<Id, u32>,
    arrivals: u32,
}

/// Where to draw a result whose place is `top`, counted from the top of the
/// list, and how much of it has come in.
pub(super) fn glide(ctx: &Context, key: Id, top: f32) -> (f32, f32) {
    let pass = ctx.cumulative_pass_nr();
    let id = Id::new("result rows");
    let arrival = ctx.data_mut(|data| {
        let rows = data.get_temp_mut_or_default::<Rows>(id);
        if rows.pass != pass {
            let now = std::mem::take(&mut rows.now);
            rows.before = if rows.pass + 1 == pass {
                now
            } else {
                HashMap::new()
            };
            rows.pass = pass;
        }
        let known = rows.before.get(&key).copied();
        let arrival = known.unwrap_or_else(|| {
            rows.arrivals += 1;
            rows.arrivals
        });
        rows.now.insert(key, arrival);
        (arrival, known.is_none(), rows.before.is_empty())
    });
    let (arrival, new, first) = arrival;
    let id = ("result row", arrival);
    if new {
        // The first results do not move in.
        motion::enter(ctx, id, first);
    }
    let place = motion::number(ctx, id, top, Speed::Panel);
    (place, motion::enter(ctx, id, true))
}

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
        let mut keys = if focused {
            ui.input_mut(|input| {
                let up = input.count_and_consume_key(Modifiers::NONE, Key::ArrowUp) as isize;
                let down = input.count_and_consume_key(Modifiers::NONE, Key::ArrowDown) as isize;
                let pin = input.consume_key(Modifiers::CTRL, Key::Enter);
                let launch = input.consume_key(Modifiers::NONE, Key::Enter);
                SearchKeys {
                    move_by: down - up,
                    launch,
                    pin,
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
            let line = if focused {
                colors().accent
            } else {
                colors().line
            };
            panel(ui.painter(), rect, 22.0, colors().bg, line);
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
        let clear = at(clear_at, rect.center().y - 14.0, 27.0, 28.0);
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
        let found = mark
            .chosen
            .and_then(|key| self.listed(data, changed).position(|other| other == key));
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
    fn listed(&self, data: &View<'_>, changed: bool) -> impl Iterator<Item = Id> + use<> {
        let query = self.query.trim();
        let mut answers = Vec::new();
        if self.scope == Scope::All {
            answers = crate::zones::answers(query, data.appearance.clock_12h);
            if answers.is_empty() {
                answers.extend(crate::calculator::answer(query));
            }
        }
        let groups = menu_groups(data, self.all_apps, query, !changed, self.scope);
        let answers = answers
            .iter()
            .map(|answer| MenuItem::Answer(answer).key("Result"));
        let rows = groups
            .iter()
            .flat_map(|group| group.items.iter().map(|item| item.key(group.label)));
        answers.chain(rows).collect::<Vec<_>>().into_iter()
    }
}

#[derive(Default)]
pub(super) struct SearchKeys {
    pub(super) move_by: isize,
    pub(super) launch: bool,
    pub(super) pin: bool,
    pub(super) changed: bool,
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
    Task(&'a Task),
    /// The result of a sum or a conversion.
    Answer(&'a str),
    Command(&'static Command),
    /// A page of the settings.
    Page(&'static Page),
    /// An option on such a page.
    Choice(&'static Choice),
}

impl MenuItem<'_> {
    /// What tells a result from the others, wherever it stands.
    pub(super) fn key(self, group: &str) -> Id {
        let id = Id::new(group);
        match self {
            Self::Entry(entry) => id.with((&entry.path, &entry.label)),
            Self::Task(task) => id.with(("window", task.id, task.pid)),
            Self::Answer(answer) => id.with(("answer", answer)),
            Self::Command(command) => id.with(("command", command.id)),
            Self::Page(page) => id.with(("page", page.id)),
            Self::Choice(choice) => {
                let place = choice.place;
                id.with((choice.page.id, place.card, place.title))
            }
        }
    }

    pub(super) fn action(self, pin: bool) -> Option<Action> {
        match (self, pin) {
            (Self::Entry(entry), false) => Some(Action::Launch(entry.clone())),
            (Self::Entry(entry), true) => Some(Action::Pin(entry.clone())),
            (Self::Task(task), false) => Some(Action::Task(task.id)),
            (Self::Answer(answer), false) => Some(Action::Copy(answer.to_owned())),
            (Self::Command(command), false) => Some(command.action.clone()),
            (Self::Page(page), false) => Some(Action::SettingsPage(page.id)),
            (Self::Choice(choice), false) => {
                Some(Action::SettingsOption(choice.page.id, choice.place))
            }
            (_, true) => None,
        }
    }

    /// Whether typing and Enter are not enough to choose this.
    pub(super) fn needs_a_choice(self) -> bool {
        matches!(self, Self::Command(command) if command.ends_session())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum GroupLayout {
    Tiles,
    Places,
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

/// Pages, single options and commands. A page that is asked for by its name
/// also shows what can be chosen there.
pub(super) fn settings_and_actions<'a>(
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

fn group<'a>(label: &'static str, layout: GroupLayout, entries: &'a [Entry]) -> Group<'a> {
    Group {
        label,
        layout,
        items: entries.iter().map(MenuItem::Entry).collect(),
    }
}

pub(super) fn matching<'a>(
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum MatchRank {
    Exact,
    Prefix,
    WordPrefix,
    Contains,
    Initials,
    Typo,
}

pub(super) struct SearchQuery {
    text: String,
    terms: Vec<String>,
    compact: Vec<char>,
}

impl SearchQuery {
    pub(super) fn new(query: &str) -> Self {
        let text = query.to_lowercase();
        let terms: Vec<String> = text
            .split_whitespace()
            .map(|term| {
                term.chars()
                    .filter(|character| character.is_alphanumeric())
                    .collect()
            })
            .filter(|term: &String| !term.is_empty())
            .collect();
        let compact = terms.iter().flat_map(|term| term.chars()).collect();
        Self {
            text,
            terms,
            compact,
        }
    }

    /// Whether a title has one of the words, or could be meant by them.
    fn touches(&self, title: &str) -> bool {
        self.rank(title, true).is_some()
            || search_words(title).iter().any(|word| {
                let starts = |term: &String| word.starts_with(term);
                self.terms.iter().any(starts)
            })
    }

    /// How well a title fits, or else other words for the same thing.
    fn rank_words(&self, title: &str, words: &str) -> Option<MatchRank> {
        self.rank(title, true).or_else(|| {
            let words = words.to_lowercase();
            self.text
                .split_whitespace()
                .all(|term| words.split_whitespace().any(|word| word.starts_with(term)))
                .then_some(MatchRank::Contains)
        })
    }

    pub(super) fn rank(&self, label: &str, fuzzy: bool) -> Option<MatchRank> {
        let lowered = label.to_lowercase();
        if lowered == self.text {
            return Some(MatchRank::Exact);
        }
        if lowered.starts_with(&self.text) {
            return Some(MatchRank::Prefix);
        }
        let words = search_words(label);
        if !self.compact.is_empty()
            && self
                .compact
                .iter()
                .copied()
                .eq(words.iter().flat_map(|word| word.chars()))
        {
            return Some(MatchRank::Exact);
        }
        if self.terms.len() == 1 && words.iter().any(|word| word.starts_with(&self.terms[0])) {
            return Some(MatchRank::WordPrefix);
        }
        if self
            .text
            .split_whitespace()
            .all(|word| lowered.contains(word))
        {
            return Some(MatchRank::Contains);
        }
        if !self.terms.is_empty() && ordered_terms(&self.terms, &words) {
            return Some(MatchRank::Initials);
        }
        if fuzzy && self.compact.len() >= 4 {
            let full_name: Vec<char> = words.iter().flat_map(|word| word.chars()).collect();
            let candidates = lowered.split(|character: char| !character.is_alphanumeric());
            if one_edit(&self.compact, &full_name)
                || candidates
                    .filter(|word| !word.is_empty())
                    .any(|word| one_edit(&self.compact, &word.chars().collect::<Vec<_>>()))
            {
                return Some(MatchRank::Typo);
            }
        }
        None
    }
}

fn search_words(label: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut word = String::new();
    let mut previous_lowercase = false;
    for character in label.chars() {
        if (!character.is_alphanumeric() || (character.is_uppercase() && previous_lowercase))
            && !word.is_empty()
        {
            parts.push(std::mem::take(&mut word));
        }
        if character.is_alphanumeric() {
            word.extend(character.to_lowercase());
        }
        previous_lowercase = character.is_lowercase() || character.is_numeric();
    }
    if !word.is_empty() {
        parts.push(word);
    }
    parts
}

fn ordered_terms(terms: &[String], words: &[String]) -> bool {
    let mut after = 0;
    for term in terms {
        let Some(next) = (after..words.len()).find_map(|start| {
            if words[start].starts_with(term) {
                return Some(start + 1);
            }
            let count = term.chars().count();
            let initials = words.get(start..start + count)?;
            (count > 1
                && initials
                    .iter()
                    .zip(term.chars())
                    .all(|(word, initial)| word.starts_with(initial)))
            .then_some(start + count)
        }) else {
            return false;
        };
        after = next;
    }
    true
}

fn one_edit(a: &[char], b: &[char]) -> bool {
    if a.len().min(b.len()) < 4 || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let first = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    match a.len().cmp(&b.len()) {
        std::cmp::Ordering::Less => a[first..] == b[first + 1..],
        std::cmp::Ordering::Greater => a[first + 1..] == b[first..],
        std::cmp::Ordering::Equal => {
            first == a.len()
                || a[first + 1..] == b[first + 1..]
                || (first + 1 < a.len()
                    && a[first] == b[first + 1]
                    && a[first + 1] == b[first]
                    && a[first + 2..] == b[first + 2..])
        }
    }
}
