//! What is wrong with a form, field by field, before anything is sent.
use super::{Auth, Form, IpForm, Kind, Mac, STORED, SecurityForm, addresses};

/// Where a wrong value was typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Name,
    Priority,
    Addresses(bool),
    Gateway(bool),
    Dns(bool),
    Search(bool),
    Routes(bool),
    Bssid,
    OwnMac,
    Mtu,
    Speed,
    Password,
    Identity,
    Ca,
    Client,
    Key,
}

pub type Problems = Vec<(Field, String)>;

/// WPA2 takes 8 to 63 characters, or 64 hex digits. WPA3 has no minimum.
pub fn usable_password(password: &str, wpa3: bool) -> bool {
    match password.len() {
        0 => false,
        _ if wpa3 => true,
        8..=63 => true,
        64 => password.bytes().all(|b| b.is_ascii_hexdigit()),
        _ => false,
    }
}

pub const PASSWORD_RULE: &str = "Use 8 to 63 characters.";

fn check_ip(form: &IpForm, v6: bool, problems: &mut Problems) {
    if !form.configurable() {
        return;
    }
    let example = if v6 {
        "2001:db8::5/64"
    } else {
        "192.168.1.5/24"
    };
    if let Some(wrong) =
        addresses::entries(&form.addresses).find(|e| addresses::address(e, v6).is_none())
    {
        problems.push((
            Field::Addresses(v6),
            format!("{wrong} is not an address. Write it like {example}."),
        ));
    } else if form.method == "manual" && addresses::entries(&form.addresses).next().is_none() {
        problems.push((
            Field::Addresses(v6),
            format!("Add at least one address, such as {example}."),
        ));
    }
    let gateway = form.gateway.trim();
    if form.method != "shared" && !gateway.is_empty() {
        if addresses::ip(gateway, v6).is_none() {
            problems.push((Field::Gateway(v6), "This is not an address.".into()));
        } else if addresses::entries(&form.addresses).next().is_none() {
            problems.push((
                Field::Gateway(v6),
                "A gateway needs an address of your own above.".into(),
            ));
        }
    }
    if let Some(wrong) = addresses::entries(&form.dns).find(|e| addresses::ip(e, v6).is_none()) {
        problems.push((Field::Dns(v6), format!("{wrong} is not a server address.")));
    }
    if let Some(wrong) = addresses::entries(&form.search).find(|e| !addresses::domain(e)) {
        problems.push((Field::Search(v6), format!("{wrong} is not a domain name.")));
    }
    if let Some(wrong) =
        addresses::entries(&form.routes).find(|e| addresses::route(e, v6).is_none())
    {
        let example = if v6 {
            "2001:db8:1::/48 via 2001:db8::1"
        } else {
            "10.0.0.0/8 via 192.168.1.1"
        };
        problems.push((
            Field::Routes(v6),
            format!("{wrong} is not a route. Write it like {example}."),
        ));
    }
}

fn check_security(form: &SecurityForm, old: &SecurityForm, problems: &mut Problems) {
    let mut wrong = |field, text: &str| problems.push((field, text.into()));
    match form.auth {
        Auth::Wpa2 | Auth::Wpa3 => {
            let kept = matches!(old.auth, Auth::Wpa2 | Auth::Wpa3);
            if form.password.is_empty() {
                if !kept {
                    wrong(Field::Password, "Type the password.");
                }
            } else if !usable_password(&form.password, form.auth == Auth::Wpa3) {
                wrong(Field::Password, PASSWORD_RULE);
            }
        }
        Auth::Company => {
            if form.identity.trim().is_empty() {
                wrong(Field::Identity, "Type the user name you sign in with.");
            }
            let file = |path: &str| path == STORED || path.starts_with('/');
            if !form.ca.is_empty() && !file(&form.ca) {
                wrong(Field::Ca, "Choose a file, or write its full path.");
            }
            if form.eap == "tls" {
                if !file(&form.client) {
                    wrong(Field::Client, "Choose your certificate file.");
                }
                if !file(&form.key) {
                    wrong(Field::Key, "Choose your key file.");
                }
            } else {
                let kept = old.auth == Auth::Company && old.eap != "tls";
                if form.password.is_empty() && !kept {
                    wrong(Field::Password, "Type the password.");
                }
            }
        }
        Auth::Open | Auth::Other => {}
    }
}

pub fn check(form: &Form, old: &Form, kind: Kind) -> Problems {
    let mut problems = Problems::new();
    if form.name.trim().is_empty() {
        problems.push((Field::Name, "Give it a name.".into()));
    }
    if !form
        .priority
        .trim()
        .parse::<i32>()
        .is_ok_and(|n| (-999..=999).contains(&n))
    {
        problems.push((
            Field::Priority,
            "Use a whole number from -999 to 999.".into(),
        ));
    }
    check_ip(&form.v4, false, &mut problems);
    check_ip(&form.v6, true, &mut problems);
    let link = &form.link;
    if kind != Kind::Wired && !link.bssid.trim().is_empty() && addresses::mac(&link.bssid).is_none()
    {
        problems.push((
            Field::Bssid,
            "Write it as six pairs, such as 02:00:5E:10:00:01.".into(),
        ));
    }
    if link.mac == Mac::Own && !addresses::usable_mac(&link.own_mac) {
        problems.push((
            Field::OwnMac,
            "Write six pairs, such as 02:00:5E:10:00:01. The first pair must be even.".into(),
        ));
    }
    let mtu = link.mtu.trim();
    if !mtu.is_empty() && !mtu.parse::<u32>().is_ok_and(|n| (576..=65535).contains(&n)) {
        problems.push((
            Field::Mtu,
            "Use a number from 576 to 65535, or leave it empty.".into(),
        ));
    }
    if kind == Kind::Wired
        && link.fixed_speed
        && !link.speed.trim().parse::<u32>().is_ok_and(|n| n > 0)
    {
        problems.push((
            Field::Speed,
            "Write the speed in Mbit/s, such as 1000.".into(),
        ));
    }
    check_security(&form.security, &old.security, &mut problems);
    problems
}
