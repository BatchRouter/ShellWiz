//! The details of one saved network, with Save and Cancel.
use eframe::egui::{self, Ui};
use wiz_ui::{Button, Icon, settings::settings_card};

use super::forms::{choice, field, password, text};
use super::native::profile::{
    Auth, Field, Form, IpForm, Kind, Mac, Problems, check, company_draft,
};
use super::native::{self, Link, Snapshot};
use super::{Connections, Done, Place, heading, reveal};
use crate::center::{self, Job};

#[derive(Clone, Copy)]
enum File {
    Ca,
    Client,
    Key,
}

struct Loaded {
    old: Form,
    new: Form,
    kind: Kind,
    problems: Problems,
}

/// A company network that is being joined for the first time.
struct Draft {
    ssid: Vec<u8>,
    hidden: bool,
    /// A profile of a failed try that could not be removed.
    left: Option<String>,
}

pub struct Details {
    draft: Option<Draft>,
    profile: String,
    /// Set when the profile is in use.
    link: Option<Link>,
    load: Job<Result<(Form, Kind), String>>,
    loaded: Option<Result<Loaded, String>>,
    picking: Job<(File, Result<Option<String>, String>)>,
    pick_error: Option<String>,
    /// Going on without a CA certificate waits for an answer.
    asked: bool,
    fresh: bool,
}

impl Details {
    pub fn open(ui: &Ui, profile: String, link: Option<Link>) -> Self {
        let mut load = Job::default();
        let path = profile.clone();
        load.start(ui, move || native::form(&path));
        Self {
            draft: None,
            profile,
            link,
            load,
            loaded: None,
            picking: Job::default(),
            pick_error: None,
            asked: false,
            fresh: true,
        }
    }

    pub fn join(ssid: &[u8], hidden: bool) -> Self {
        let (old, new) = company_draft(ssid, hidden);
        Self {
            draft: Some(Draft {
                ssid: ssid.to_vec(),
                hidden,
                left: None,
            }),
            profile: String::new(),
            link: None,
            load: Job::default(),
            loaded: Some(Ok(Loaded {
                old,
                new,
                kind: Kind::Wifi,
                problems: Problems::new(),
            })),
            picking: Job::default(),
            pick_error: None,
            asked: false,
            fresh: true,
        }
    }

    pub fn is_draft(&self) -> bool {
        self.draft.is_some()
    }

    pub fn left(&mut self, profile: Option<String>) {
        if let Some(draft) = &mut self.draft {
            draft.left = profile;
        }
    }

    pub fn receive(&mut self) {
        if let Some(result) = self.load.finished() {
            self.loaded = Some(result.map(|(form, kind)| Loaded {
                old: form.clone(),
                new: form,
                kind,
                problems: Problems::new(),
            }));
        }
        if let Some((file, result)) = self.picking.finished() {
            match result {
                Ok(Some(path)) => {
                    if let Some(Ok(loaded)) = &mut self.loaded {
                        let security = &mut loaded.new.security;
                        *match file {
                            File::Ca => &mut security.ca,
                            File::Client => &mut security.client,
                            File::Key => &mut security.key,
                        } = path;
                    }
                }
                Ok(None) => {}
                Err(error) => self.pick_error = Some(error),
            }
        }
    }
}

impl Connections {
    pub(super) fn details_card(&mut self, ui: &mut Ui, data: &Snapshot) {
        let Some(mut details) = self.details.take() else {
            return;
        };
        reveal(ui, &mut details.fresh);
        let joining = details.is_draft();
        let title = match &details.loaded {
            Some(Ok(loaded)) if joining => format!("Sign in to {}", loaded.old.name),
            Some(Ok(loaded)) => format!("Details of {}", loaded.old.name),
            _ => "Details".into(),
        };
        let mut close = false;
        settings_card(ui, &title, None, |ui| {
            let busy = self.change.busy();
            match &mut details.loaded {
                None => center::waiting(ui, "Reading this connection"),
                Some(Err(error)) => {
                    center::warning(ui, error);
                    close = ui.add(Button::quiet(Icon::Back, "Back")).clicked();
                }
                Some(Ok(loaded)) => {
                    let mut pick = None;
                    ui.add_enabled_ui(!busy, |ui| {
                        if joining {
                            let Loaded {
                                old, new, problems, ..
                            } = loaded;
                            pick = company(ui, problems, old, &mut new.security, true);
                        } else {
                            general(ui, loaded);
                            ip(ui, loaded, false);
                            ip(ui, loaded, true);
                            link(ui, loaded);
                            pick = security(ui, loaded);
                        }
                    });
                    if let Some(file) = pick {
                        details.pick_error = None;
                        details
                            .picking
                            .start(ui, move || (file, native::pick_certificate()));
                    }
                    if let Some(error) = &details.pick_error {
                        center::warning(ui, error);
                    }
                    ui.add_space(10.);
                    if !loaded.problems.is_empty() {
                        // Keeps up with what is being corrected.
                        loaded.problems = check(&loaded.new, &loaded.old, loaded.kind);
                        if !loaded.problems.is_empty() {
                            center::warning(ui, "Correct the marked fields first.");
                        }
                    }
                    self.status(ui, Place::Details);
                    let trusts_any = loaded.new.security.trusts_any();
                    details.asked &= trusts_any;
                    let mut go = false;
                    ui.horizontal(|ui| {
                        let changed = loaded.new != loaded.old;
                        let button = if joining {
                            Button::primary(Icon::Link, "Connect")
                        } else {
                            Button::primary(Icon::Check, "Save")
                        };
                        let free = !busy && changed && !details.asked;
                        if ui.add_enabled(free, button).clicked() {
                            loaded.problems = check(&loaded.new, &loaded.old, loaded.kind);
                            // The marked fields say what to correct.
                            details.asked = trusts_any && loaded.problems.is_empty();
                            go = !trusts_any;
                        }
                        close = ui.add(Button::quiet(Icon::Back, "Cancel")).clicked();
                    });
                    let asked = details.asked;
                    center::question(ui, "certificate", asked, |ui| {
                        if asked {
                            center::warning(
                                ui,
                                "Go on without a CA certificate? Only do this if the people who run the network say that it needs none.",
                            );
                            ui.horizontal(|ui| {
                                let anyway = if joining {
                                    "Connect anyway"
                                } else {
                                    "Save anyway"
                                };
                                if ui.add(Button::primary(Icon::Check, anyway)).clicked() {
                                    loaded.problems = check(&loaded.new, &loaded.old, loaded.kind);
                                    details.asked = false;
                                    go = true;
                                }
                                if ui.add(Button::quiet(Icon::Back, "Go back")).clicked() {
                                    details.asked = false;
                                }
                            });
                        }
                    });
                    if go && loaded.problems.is_empty() {
                        if let Some(draft) = &details.draft {
                            let settings = native::profile::company(
                                &draft.ssid,
                                draft.hidden,
                                &loaded.old,
                                &loaded.new,
                            );
                            let left = draft.left.clone();
                            if let Some(card) = &data.card {
                                let device = card.device.clone();
                                self.run(ui, Place::Details, move || {
                                    let nm = native::changing()?;
                                    Ok(match nm.join(settings, left.as_deref(), &device) {
                                        Ok(()) => Done::Joined,
                                        Err((error, left)) => Done::SignInFailed(error, left),
                                    })
                                });
                            }
                        } else {
                            let (old, new) = (loaded.old.clone(), loaded.new.clone());
                            let profile = details.profile.clone();
                            let link = details.link.clone();
                            self.run(ui, Place::Details, move || {
                                // Only the connection in use can leave someone without a network.
                                let risky = link.is_some() && native::moves(&old, &new);
                                let before = risky.then(|| native::addresses_of(&profile));
                                let before = before.transpose()?;
                                native::save(&profile, &old, &new).map(|()| Done::Saved {
                                    profile,
                                    link,
                                    before,
                                })
                            });
                        }
                    }
                }
            }
        });
        self.details = Some(details);
        if close {
            self.error = None;
            self.close_details(ui);
        }
    }
}

/// Rare settings, closed unless something in them is wrong.
fn more(ui: &mut Ui, id: &str, wrong: bool, add: impl FnOnce(&mut Ui)) {
    let id = ui.id().with(("more", id));
    let open = wrong || ui.data(|data| data.get_temp(id).unwrap_or(false));
    if center::more(ui, open, add) {
        ui.data_mut(|data| data.insert_temp(id, !open));
    }
}

fn general(ui: &mut Ui, loaded: &mut Loaded) {
    let Loaded { new, problems, .. } = loaded;
    heading(ui, "General");
    field(ui, problems, Some(Field::Name), "Name", |ui| {
        text(ui, &mut new.name, "");
    });
    crate::desktop::switch_row(ui, "Connect automatically", &mut new.automatic);
    field(ui, problems, None, "Metered", |ui| {
        choice(
            ui,
            "metered",
            &mut new.metered,
            &[(0, "Automatic"), (1, "Yes"), (2, "No")],
        );
    });
    let wrong = problems.iter().any(|p| p.0 == Field::Priority);
    more(ui, "general", wrong, |ui| {
        field(ui, problems, Some(Field::Priority), "Priority", |ui| {
            text(ui, &mut new.priority, "0");
            center::muted(ui, "A higher number is tried first.");
        });
        crate::desktop::switch_row(ui, "All users may use it", &mut new.everyone);
    });
}

/// A box for a list, one entry per line.
fn lines(ui: &mut Ui, value: &mut String, hint: &str) {
    let width = ui.available_width().min(320.);
    ui.add(
        egui::TextEdit::multiline(value)
            .hint_text(hint)
            .desired_rows(1)
            .margin(egui::Margin::symmetric(8, 7))
            .desired_width(width),
    );
}

const METHODS: [(&str, &str); 5] = [
    ("auto", "Automatic"),
    ("manual", "By hand"),
    ("link-local", "Only this link"),
    ("shared", "Shared with others"),
    ("disabled", "Off"),
];

fn addresses(ui: &mut Ui, problems: &Problems, form: &mut IpForm, v6: bool) {
    let example = if v6 {
        "2001:db8::5/64"
    } else {
        "192.168.1.5/24"
    };
    field(
        ui,
        problems,
        Some(Field::Addresses(v6)),
        "Addresses",
        |ui| {
            lines(ui, &mut form.addresses, example);
        },
    );
}

fn gateway(ui: &mut Ui, problems: &Problems, form: &mut IpForm, v6: bool) {
    field(ui, problems, Some(Field::Gateway(v6)), "Gateway", |ui| {
        let example = if v6 { "2001:db8::1" } else { "192.168.1.1" };
        text(ui, &mut form.gateway, example);
    });
}

fn ip(ui: &mut Ui, loaded: &mut Loaded, v6: bool) {
    let Loaded { new, problems, .. } = loaded;
    let form = if v6 { &mut new.v6 } else { &mut new.v4 };
    let id = if v6 { "ipv6" } else { "ipv4" };
    heading(
        ui,
        if v6 {
            "IPv6 addresses"
        } else {
            "IPv4 addresses"
        },
    );
    field(ui, problems, None, "Method", |ui| {
        let choices: Vec<_> = METHODS.map(|(v, l)| (v.to_owned(), l)).into();
        choice(ui, id, &mut form.method, &choices);
    });
    if !form.configurable() {
        return;
    }
    let by_hand = form.method == "manual";
    let shared = form.method == "shared";
    if by_hand {
        addresses(ui, problems, form, v6);
        gateway(ui, problems, form, v6);
    }
    if !shared {
        field(ui, problems, Some(Field::Dns(v6)), "Name servers", |ui| {
            let example = if v6 { "2001:db8::53" } else { "192.168.1.1" };
            text(ui, &mut form.dns, example);
        });
    }
    let hidden = [
        Field::Search(v6),
        Field::Routes(v6),
        Field::Addresses(v6),
        Field::Gateway(v6),
    ];
    let shown = if by_hand { 2 } else { 4 };
    let wrong = problems.iter().any(|p| hidden[..shown].contains(&p.0));
    more(ui, id, wrong, |ui| {
        if !by_hand {
            addresses(ui, problems, form, v6);
        }
        if shared {
            return;
        }
        if !by_hand {
            gateway(ui, problems, form, v6);
        }
        field(
            ui,
            problems,
            Some(Field::Search(v6)),
            "Search names",
            |ui| {
                text(ui, &mut form.search, "example.com");
            },
        );
        field(ui, problems, Some(Field::Routes(v6)), "Routes", |ui| {
            let example = if v6 {
                "2001:db8:1::/48 via 2001:db8::1"
            } else {
                "10.0.0.0/8 via 192.168.1.1"
            };
            lines(ui, &mut form.routes, example);
        });
        crate::desktop::switch_row(ui, "Use only for its own network", &mut form.own_only);
        if v6 {
            field(ui, problems, None, "Privacy addresses", |ui| {
                choice(
                    ui,
                    "privacy",
                    &mut form.privacy,
                    &[
                        (-1, "System default"),
                        (0, "Off"),
                        (1, "Prefer the fixed one"),
                        (2, "Prefer temporary ones"),
                    ],
                );
            });
        }
    });
}

fn link(ui: &mut Ui, loaded: &mut Loaded) {
    let Loaded {
        new,
        kind,
        problems,
        ..
    } = loaded;
    let wired = *kind == Kind::Wired;
    let form = &mut new.link;
    heading(ui, if wired { "Wired" } else { "Wi-Fi" });
    let fields = [Field::Bssid, Field::OwnMac, Field::Mtu, Field::Speed];
    let wrong = problems.iter().any(|p| fields.contains(&p.0));
    more(ui, "link", wrong, |ui| {
        if !wired {
            field(
                ui,
                problems,
                Some(Field::Bssid),
                "Only this access point",
                |ui| {
                    text(ui, &mut form.bssid, "Any");
                },
            );
            field(ui, problems, None, "Band", |ui| {
                choice(
                    ui,
                    "band",
                    &mut form.band,
                    &[
                        (String::new(), "Automatic"),
                        ("a".into(), "5 GHz"),
                        ("bg".into(), "2.4 GHz"),
                    ],
                );
            });
        }
        field(ui, problems, None, "Hardware address", |ui| {
            choice(
                ui,
                "mac",
                &mut form.mac,
                &[
                    (Mac::Default, "System default"),
                    (Mac::Real, "The real one"),
                    (Mac::Random, "Random each time"),
                    (Mac::Stable, "Stable for this network"),
                    (Mac::Own, "My own"),
                ],
            );
        });
        if form.mac == Mac::Own {
            field(ui, problems, Some(Field::OwnMac), "My address", |ui| {
                text(ui, &mut form.own_mac, "02:00:5E:10:00:01");
            });
        }
        field(
            ui,
            problems,
            Some(Field::Mtu),
            "Largest packet (MTU)",
            |ui| {
                text(ui, &mut form.mtu, "Automatic");
            },
        );
        if !wired {
            return;
        }
        field(ui, problems, None, "Speed", |ui| {
            choice(
                ui,
                "speed-mode",
                &mut form.fixed_speed,
                &[(false, "Automatic"), (true, "Fixed")],
            );
        });
        if form.fixed_speed {
            field(ui, problems, Some(Field::Speed), "Mbit/s", |ui| {
                text(ui, &mut form.speed, "1000");
            });
            field(ui, problems, None, "Duplex", |ui| {
                choice(
                    ui,
                    "duplex",
                    &mut form.half_duplex,
                    &[(false, "Full"), (true, "Half")],
                );
            });
        }
        field(ui, problems, None, "Wake on LAN", |ui| {
            choice(
                ui,
                "wake",
                &mut form.wake,
                &[(1, "System default"), (64, "On"), (0, "Off")],
            );
        });
    });
}

/// Returns the file the person wants to choose.
fn security(ui: &mut Ui, loaded: &mut Loaded) -> Option<File> {
    let Loaded {
        old,
        new,
        kind,
        problems,
    } = loaded;
    let form = &mut new.security;
    // A hotspot's password is set in its own card.
    if *kind == Kind::Hotspot {
        return None;
    }
    heading(ui, "Security");
    if form.auth == Auth::Other {
        center::muted(ui, "This kind of security is kept as it is.");
        return None;
    }
    if *kind == Kind::Wired {
        let mut company = form.auth == Auth::Company;
        crate::desktop::switch_row(ui, "Company sign-in (802.1X)", &mut company);
        form.auth = if company { Auth::Company } else { Auth::Open };
    } else {
        field(ui, problems, None, "Type", |ui| {
            choice(
                ui,
                "auth",
                &mut form.auth,
                &[
                    (Auth::Open, "None"),
                    (Auth::Wpa2, "WPA2 personal"),
                    (Auth::Wpa3, "WPA3 personal"),
                    (Auth::Company, "Company sign-in"),
                ],
            );
        });
    }
    match form.auth {
        Auth::Wpa2 | Auth::Wpa3 => {
            let kept = matches!(old.security.auth, Auth::Wpa2 | Auth::Wpa3);
            field(ui, problems, Some(Field::Password), "Password", |ui| {
                password(ui, "password", &mut form.password, keep_hint(kept));
            });
            None
        }
        Auth::Company => company(ui, problems, old, form, false),
        Auth::Open | Auth::Other => None,
    }
}

fn keep_hint(kept: bool) -> &'static str {
    if kept {
        "Leave empty to keep the saved one"
    } else {
        ""
    }
}

fn company(
    ui: &mut Ui,
    problems: &Problems,
    old: &Form,
    form: &mut native::profile::SecurityForm,
    // Rare fields are closed while joining for the first time.
    folded: bool,
) -> Option<File> {
    let mut pick = None;
    field(ui, problems, None, "Method", |ui| {
        let choices = [
            ("peap", "PEAP"),
            ("ttls", "TTLS"),
            ("tls", "TLS"),
            ("pwd", "PWD"),
        ];
        let choices: Vec<_> = choices.map(|(v, l)| (v.to_owned(), l)).into();
        choice(ui, "eap", &mut form.eap, &choices);
    });
    field(ui, problems, Some(Field::Identity), "User name", |ui| {
        text(ui, &mut form.identity, "");
    });
    let mut file = |ui: &mut Ui, id, label, value: &mut String, which| {
        field(ui, problems, Some(id), label, |ui| {
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 100.).clamp(80., 320.);
                wiz_ui::text_edit(ui, value)
                    .hint_text("Full path of the file")
                    .desired_width(width)
                    .show(ui);
                if ui.add(Button::quiet(Icon::Folder, "Choose")).clicked() {
                    pick = Some(which);
                }
            });
        });
    };
    if form.eap != "pwd" {
        file(ui, Field::Ca, "CA certificate", &mut form.ca, File::Ca);
    }
    if form.trusts_any() {
        center::warning(
            ui,
            "Without a CA certificate this computer cannot tell the real network from a fake one, and a fake one can get your password.",
        );
    }
    if form.eap == "tls" {
        file(
            ui,
            Field::Client,
            "Your certificate",
            &mut form.client,
            File::Client,
        );
        file(ui, Field::Key, "Your key", &mut form.key, File::Key);
        field(ui, problems, None, "Key password", |ui| {
            let kept = old.security.eap == "tls";
            password(ui, "key-password", &mut form.key_password, keep_hint(kept));
        });
        return pick;
    }
    let tunnel = matches!(form.eap.as_str(), "peap" | "ttls");
    if tunnel && !folded {
        tunnel_fields(ui, problems, form);
    }
    let kept = old.security.auth == Auth::Company && old.security.eap != "tls";
    field(ui, problems, Some(Field::Password), "Password", |ui| {
        password(ui, "password", &mut form.password, keep_hint(kept));
    });
    if tunnel && folded {
        more(ui, "sign-in", false, |ui| tunnel_fields(ui, problems, form));
    }
    pick
}

fn tunnel_fields(ui: &mut Ui, problems: &Problems, form: &mut native::profile::SecurityForm) {
    field(ui, problems, None, "Anonymous name", |ui| {
        text(ui, &mut form.anonymous, "Only if you were given one");
    });
    field(ui, problems, None, "Inner method", |ui| {
        let mut choices = vec![("mschapv2", "MSCHAPv2"), ("gtc", "GTC")];
        if form.eap == "ttls" {
            choices.extend([("pap", "PAP"), ("chap", "CHAP"), ("mschap", "MSCHAP")]);
            choices.push(("md5", "MD5"));
        }
        let choices: Vec<_> = choices
            .into_iter()
            .map(|(v, l)| (v.to_owned(), l))
            .collect();
        choice(ui, "inner", &mut form.inner, &choices);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};

    /// Draws the form and returns where this button is.
    fn draw(
        page: &mut Connections,
        ctx: &egui::Context,
        events: Vec<Event>,
        label: &str,
    ) -> Option<Pos2> {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 1200.))),
            events,
            ..RawInput::default()
        };
        // Without a card, nothing is asked of the real network service.
        let data = Snapshot {
            wifi: None,
            airplane: native::Airplane {
                radio: native::Radio {
                    on: false,
                    locked: false,
                },
                all: false,
            },
            saved: Vec::new(),
            card: None,
            hotspot: None,
            editor: false,
        };
        let output = ctx.run_ui(input, |ui| page.details_card(ui, &data));
        let update = output.platform_output.accesskit_update?;
        let bounds = update.nodes.iter().find_map(|(_, node)| {
            (node.label() == Some(label) && !node.is_disabled())
                .then(|| node.bounds())
                .flatten()
        })?;
        Some(pos2(
            (bounds.x0 + bounds.x1) as f32 / 2.,
            (bounds.y0 + bounds.y1) as f32 / 2.,
        ))
    }

    fn click(page: &mut Connections, ctx: &egui::Context, label: &str) {
        let pos = draw(page, ctx, Vec::new(), label).unwrap_or_else(|| panic!("no {label}"));
        draw(page, ctx, vec![Event::PointerMoved(pos)], label);
        for pressed in [true, false] {
            let event = Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            draw(page, ctx, vec![event], label);
        }
    }

    #[test]
    fn a_network_that_cannot_prove_itself_needs_a_second_yes() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut details = Details::join(b"campus", false);
        let Some(Ok(loaded)) = &mut details.loaded else {
            unreachable!()
        };
        loaded.new.security.identity = "person".into();
        loaded.new.security.password = "typed".into();
        let mut page = Connections {
            details: Some(details),
            ..Default::default()
        };
        let asked = |page: &Connections| page.details.as_ref().unwrap().asked;
        assert!(draw(&mut page, &ctx, Vec::new(), "Connect anyway").is_none());
        click(&mut page, &ctx, "Connect");
        assert!(asked(&page));
        // The first button does not count as the answer.
        assert!(draw(&mut page, &ctx, Vec::new(), "Connect").is_none());
        click(&mut page, &ctx, "Go back");
        assert!(!asked(&page) && page.details.is_some());
        click(&mut page, &ctx, "Connect");
        click(&mut page, &ctx, "Connect anyway");
        assert!(!asked(&page));

        // With a certificate there is nothing to ask.
        let Some(Ok(loaded)) = &mut page.details.as_mut().unwrap().loaded else {
            unreachable!()
        };
        loaded.new.security.ca = "/etc/ssl/campus.pem".into();
        click(&mut page, &ctx, "Connect");
        assert!(!asked(&page));
    }
}
