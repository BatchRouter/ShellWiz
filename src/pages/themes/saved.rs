//! Looks that were saved: colors, taskbar, Start and what is behind the icons,
//! each as one thing to choose, and as a file for somebody else.
#[cfg(target_os = "linux")]
mod behind;
#[cfg(target_os = "linux")]
mod share;
mod store;

use super::Shown;
use crate::{
    art, center, looks,
    model::Model,
    sketch::{self, Ground, Part},
};
#[cfg(target_os = "linux")]
use crate::{
    center::Job,
    desktop_picture::Mode,
    pages::background::native,
    wallpapers::{self, Kind, Tint},
};
#[cfg(target_os = "linux")]
use behind::Behind;
#[cfg(target_os = "linux")]
use eframe::egui::{Color32, ColorImage, TextureHandle, TextureOptions};
use eframe::egui::{Key, Painter, Rect, Ui};
#[cfg(target_os = "linux")]
use std::{collections::HashMap, path::PathBuf};
use store::Saved;
use wiz_ui::{Button, Icon, Product, pictures, settings::settings_card};

const TITLE: &str = "Saved looks";
/// Enough pixels for a picture on a display with double density.
#[cfg(target_os = "linux")]
const THUMBNAIL: (u32, u32) = (320, 192);

/// What the last click changed, for taking it back.
enum Undo {
    Chose(Saved),
    Removed(usize, Saved),
}

#[derive(Default)]
struct Looks {
    all: Option<Vec<Saved>>,
    undo: Option<Undo>,
    /// A name while it is typed.
    draft: Option<String>,
    error: Option<String>,
    #[cfg(target_os = "linux")]
    system: System,
}

/// What takes too long for the window to wait for it.
#[cfg(target_os = "linux")]
#[derive(Default)]
struct System {
    /// What is behind the icons now.
    behind: Option<Behind>,
    read: Job<Option<Behind>>,
    /// The last time the page was drawn.
    seen: u64,
    /// A look that is saved as soon as it is known what is behind the icons.
    new: Option<Saved>,
    put: Job<Result<(), String>>,
    send: Job<Result<bool, String>>,
    open: Job<Result<Option<Saved>, String>>,
    tiles: HashMap<Tile, Option<TextureHandle>>,
    loading: Job<(Tile, Option<ColorImage>)>,
}

pub(super) fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    let mut looks = std::mem::take(shown.state::<Looks>());
    looks.show(ui, shown.model);
    *shown.state() = looks;
}

impl Looks {
    fn show(&mut self, ui: &mut Ui, m: &mut Model) {
        #[cfg(target_os = "linux")]
        self.follow(ui, m);
        let mut all = self.all.take().unwrap_or_else(store::load);
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut now = Saved::of(m, ui.ctx());
        #[cfg(target_os = "linux")]
        {
            now.behind = self.system.behind.clone();
        }
        let used = all.iter().position(|look| look.same(&now));
        let hint = "The colors, the taskbar, Start and what is behind the icons, together.";
        settings_card(ui, TITLE, Some(hint), |ui| {
            if let Some(error) = &self.error {
                center::warning(ui, error);
            }
            if !all.is_empty() {
                let named = |(at, look): (usize, &Saved)| (Some(at), look.name.clone());
                let names: Vec<_> = all.iter().enumerate().map(named).collect();
                let choices: Vec<_> = names.iter().map(|(at, name)| (*at, &**name)).collect();
                let mut chosen = used;
                let answer = pictures(ui, TITLE, &mut chosen, &choices, |painter, place, at| {
                    if let Some(look) = at.and_then(|at| all.get(at)) {
                        self.draw(painter, place, look);
                    }
                });
                crate::mark::show(ui, "", TITLE, answer.rect);
                if chosen != used
                    && let Some(look) = chosen.and_then(|at| all.get(at))
                {
                    self.undo = Some(Undo::Chose(now.clone()));
                    self.put(ui, m, look);
                }
            }
            if let Some(at) = used {
                self.used(ui, &mut all, at);
            }
            self.buttons(ui, m, &mut all, used.is_none().then_some(now));
        });
        self.all = Some(all);
    }

    fn put(&mut self, ui: &Ui, m: &mut Model, look: &Saved) {
        (self.error, self.draft) = (None, None);
        look.put(m, ui.ctx());
        #[cfg(target_os = "linux")]
        if let Some(behind) = look.behind.clone().filter(|_| look.options.own_picture) {
            self.system.put.start(ui, move || behind.put());
        }
    }

    fn save(&mut self, all: &[Saved]) {
        self.error = store::store(all).err();
    }

    /// The name of the look in use, and what can be done with it.
    fn used(&mut self, ui: &mut Ui, all: &mut Vec<Saved>, at: usize) {
        let mut remove = false;
        center::row(ui, "Name", "", |ui| {
            remove = ui.add(Button::quiet(Icon::Trash, "Remove")).clicked();
            #[cfg(target_os = "linux")]
            {
                let send = Button::quiet(Icon::Document, "Save to a file");
                let ready = !self.system.send.busy();
                if ui.add_enabled(ready, send).clicked() {
                    let look = all[at].clone();
                    self.error = None;
                    self.system.send.start(ui, move || share::save_as(&look));
                }
            }
            let mut text = self.draft.clone().unwrap_or_else(|| all[at].name.clone());
            let field = ui.add(wiz_ui::text_edit(ui, &mut text).desired_width(180.));
            if field.changed() {
                self.draft = Some(text);
            }
            let done = field.lost_focus() || ui.input(|input| input.key_pressed(Key::Enter));
            if done && let Some(draft) = self.draft.take() {
                let name = store::name(&draft);
                if name != all[at].name {
                    all[at].name = name;
                    self.save(all);
                }
            }
        });
        if remove {
            self.draft = None;
            self.undo = Some(Undo::Removed(at, all.remove(at)));
            self.save(all);
        }
    }

    /// `new` is the present look when it is not saved yet.
    fn buttons(&mut self, ui: &mut Ui, m: &mut Model, all: &mut Vec<Saved>, new: Option<Saved>) {
        #[cfg(target_os = "linux")]
        let known = !self.system.read.busy() && !self.system.put.busy();
        #[cfg(not(target_os = "linux"))]
        let known = true;
        ui.horizontal_wrapped(|ui| {
            if let Some(look) = new {
                let save = Button::secondary(Icon::Plus, "Save this look");
                if ui.add_enabled(known, save).clicked() {
                    self.undo = None;
                    #[cfg(target_os = "linux")]
                    {
                        self.system.new = Some(look);
                        self.system.read.start(ui, Behind::now);
                    }
                    #[cfg(not(target_os = "linux"))]
                    {
                        add(all, look);
                        self.save(all);
                    }
                }
            }
            #[cfg(target_os = "linux")]
            {
                let load = Button::secondary(Icon::Folder, "Load from a file");
                if ui.add_enabled(!self.system.open.busy(), load).clicked() {
                    self.error = None;
                    self.system.open.start(ui, share::open);
                }
            }
            if self.undo.is_some()
                && ui
                    .add_enabled(known, Button::quiet(Icon::Back, "Undo"))
                    .clicked()
            {
                match self.undo.take() {
                    Some(Undo::Chose(before)) => self.put(ui, m, &before),
                    Some(Undo::Removed(at, look)) => {
                        all.insert(at.min(all.len()), look);
                        self.save(all);
                    }
                    None => {}
                }
            }
        });
    }

    fn draw(&self, painter: &Painter, place: Rect, look: &Saved) {
        let options = &look.options;
        let light = looks::light(options, shellwiz::native::local_time().hour);
        let theme = look.theme.unwrap_or(Product::ShellWiz);
        let colors = look.look(light).palette(theme);
        // An unusual place is what people know the look by.
        #[cfg(not(windows))]
        let part = match (options.bar_position, options.bar_shape) {
            (crate::model::BarPosition::Bottom, crate::model::BarShape::Full) => Part::Apps,
            _ => Part::Dock,
        };
        #[cfg(windows)]
        let part = Part::Apps;
        let ground = self.ground(look);
        sketch::paint_on(ground, colors, painter, place, options, part);
    }

    fn ground(&self, look: &Saved) -> Ground {
        if !look.options.own_picture {
            return Ground::Shades(art::ACCENTS[look.painting]);
        }
        #[cfg(target_os = "linux")]
        if let Some(behind) = &look.behind {
            if behind.own.mode == Mode::Color {
                let [r, g, b] = behind.own.color;
                return Ground::Plain(Color32::from_rgb(r, g, b));
            }
            let colors = look_colors(look);
            let tile = tile_of(behind, colors).and_then(|tile| self.system.tiles.get(&tile));
            if let Some(Some(tile)) = tile {
                return Ground::Picture(tile.id());
            }
        }
        Ground::Theme
    }

    /// Takes what is ready, and asks for what is missing.
    #[cfg(target_os = "linux")]
    fn follow(&mut self, ui: &mut Ui, m: &mut Model) {
        let system = &mut self.system;
        if let Some(behind) = system.read.finished() {
            system.behind = behind;
            if let Some(mut look) = system.new.take() {
                look.behind = system.behind.clone();
                let mut all = self.all.take().unwrap_or_else(store::load);
                add(&mut all, look);
                self.error = store::store(&all).err();
                self.all = Some(all);
            }
        }
        // Another page or program may have changed it while this was not shown.
        let pass = ui.ctx().cumulative_pass_nr();
        let away = pass > system.seen + 1 || system.seen == 0;
        system.seen = pass;
        if let Some(put) = system.put.finished() {
            self.error = put.err();
            system.read.start(ui, Behind::now);
        } else if away && !system.put.busy() {
            system.read.start(ui, Behind::now);
        }
        if let Some(Err(error)) = system.send.finished() {
            self.error = Some(error);
        }
        if let Some((tile, picture)) = system.loading.finished() {
            let load = |picture| {
                ui.ctx()
                    .load_texture("saved look", picture, TextureOptions::LINEAR)
            };
            system.tiles.insert(tile, picture.map(load));
        }
        if !system.loading.busy() {
            let all = self.all.iter().flatten().filter_map(|look| {
                let behind = look.behind.as_ref()?;
                tile_of(behind, look_colors(look)).filter(|_| look.options.own_picture)
            });
            let missing = all
                .into_iter()
                .find(|tile| !system.tiles.contains_key(tile));
            if let Some(tile) = missing {
                system.loading.start(ui, move || {
                    let (width, height) = THUMBNAIL;
                    let picture = match &tile {
                        Tile::File(path) => native::thumbnail(path, width, height),
                        Tile::Ours(kind, tint) => {
                            Some(wallpapers::draw(*kind, *tint, width, height))
                        }
                    };
                    (tile, picture)
                });
            }
        }
        match system.open.finished() {
            Some(Ok(Some(look))) => {
                let mut before = Saved::of(m, ui.ctx());
                before.behind = self.system.behind.clone();
                let mut all = self.all.take().unwrap_or_else(store::load);
                self.put(ui, m, &look);
                add(&mut all, look);
                self.save(&all);
                self.all = Some(all);
                self.undo = Some(Undo::Chose(before));
            }
            Some(Err(error)) => self.error = Some(error),
            _ => {}
        }
    }
}

/// Adds a look under a name that is still free.
fn add(all: &mut Vec<Saved>, mut look: Saved) {
    look.name = store::free_name(&look.name, all);
    all.push(look);
}

/// What a small picture is made of.
#[cfg(target_os = "linux")]
#[derive(Clone, PartialEq, Eq, Hash)]
enum Tile {
    File(PathBuf),
    Ours(Kind, Tint),
}

/// The colors that a saved look has now.
#[cfg(target_os = "linux")]
fn look_colors(look: &Saved) -> Tint {
    let light = looks::light(&look.options, shellwiz::native::local_time().hour);
    wallpapers::tint_of(look.look(light), look.theme)
}

#[cfg(target_os = "linux")]
fn tile_of(behind: &Behind, colors: Tint) -> Option<Tile> {
    match behind.own.mode {
        Mode::Ours => Some(Tile::Ours(behind.own.ours, colors)),
        _ => first_picture(behind).map(Tile::File),
    }
}

/// The picture that stands for what is behind the icons.
#[cfg(target_os = "linux")]
fn first_picture(behind: &Behind) -> Option<PathBuf> {
    match behind.own.mode {
        Mode::System | Mode::Video => behind.picture.clone(),
        Mode::Color | Mode::Ours => None,
        Mode::Folder => {
            let folder = behind.own.folder.as_ref()?;
            crate::desktop_picture::pictures_in(folder)
                .into_iter()
                .next()
        }
        Mode::Displays => behind.own.displays.values().next().cloned(),
    }
}
