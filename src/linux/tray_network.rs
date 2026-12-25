//! The taskbar's network state, from NetworkManager.
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use zbus::blocking::{Connection, connection::Builder};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use crate::tray::{Link, Network, Reach};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";

type Props = HashMap<String, OwnedValue>;

pub(super) fn network() -> Network {
    thread_local! {
        static BUS: RefCell<Option<Connection>> = const { RefCell::new(None) };
    }
    // The status worker calls this often, so it keeps its connection.
    BUS.with_borrow_mut(|bus| {
        if bus.is_none() {
            *bus = Builder::system()
                .and_then(|builder| builder.method_timeout(Duration::from_secs(2)).build())
                .ok();
        }
        let Some(connection) = bus else {
            return Network::default();
        };
        read(connection).unwrap_or_else(|error| {
            // Start again after a broken connection, not after a refused call.
            if !matches!(error, zbus::Error::MethodError(..)) {
                *bus = None;
            }
            Network::default()
        })
    })
}

fn all(bus: &Connection, path: &str, interface: &str) -> zbus::Result<Props> {
    bus.call_method(
        Some(SERVICE),
        path,
        Some("org.freedesktop.DBus.Properties"),
        "GetAll",
        &interface,
    )?
    .body()
    .deserialize()
}

fn get<T: TryFrom<OwnedValue>>(props: &Props, name: &str) -> Option<T> {
    props.get(name)?.try_clone().ok()?.try_into().ok()
}

fn path(props: &Props, name: &str) -> Option<String> {
    get::<OwnedObjectPath>(props, name).map(|path| path.as_str().to_owned())
}

/// One connection that NetworkManager has made or is making.
#[derive(Default)]
struct Active {
    path: String,
    kind: String,
    up: bool,
    vpn: bool,
    strength: u8,
}

fn read(bus: &Connection) -> zbus::Result<Network> {
    let manager = all(bus, "/org/freedesktop/NetworkManager", SERVICE)?;
    let number = |name| get::<u32>(&manager, name).unwrap_or(0);
    let listed = get::<Vec<OwnedObjectPath>>(&manager, "ActiveConnections").unwrap_or_default();
    // One that has just ended is no reason to lose the others.
    let connections: Vec<Active> = listed
        .iter()
        .filter_map(|path| active(bus, path.as_str()).ok())
        .collect();
    let primary = path(&manager, "PrimaryConnection").unwrap_or_default();
    Ok(picture(
        number("State"),
        number("Connectivity"),
        &primary,
        &connections,
    ))
}

fn active(bus: &Connection, at: &str) -> zbus::Result<Active> {
    let props = all(bus, at, ACTIVE)?;
    let kind = get::<String>(&props, "Type").unwrap_or_default();
    let point = path(&props, "SpecificObject").filter(|path| path != "/");
    let strength = point
        .filter(|_| kind == "802-11-wireless")
        .and_then(|point| {
            let interface = "org.freedesktop.NetworkManager.AccessPoint";
            get::<u8>(&all(bus, &point, interface).ok()?, "Strength")
        });
    Ok(Active {
        path: at.to_owned(),
        // 2 is activated.
        up: get::<u32>(&props, "State") == Some(2),
        vpn: get::<bool>(&props, "Vpn").unwrap_or(false) || kind == "vpn" || kind == "wireguard",
        strength: strength.unwrap_or(0),
        kind,
    })
}

/// What the taskbar shows: how far the network reaches, over what, and whether
/// a VPN is on.
fn picture(state: u32, connectivity: u32, primary: &str, connections: &[Active]) -> Network {
    let reach = reach(state, connectivity);
    if !matches!(reach, Reach::Online | Reach::Local | Reach::Limited) {
        return reach.into();
    }
    let link = |active: &Active| match active.kind.as_str() {
        "802-3-ethernet" => Some(Link::Cable),
        "802-11-wireless" => Some(Link::Wifi(bars(active.strength))),
        _ => None,
    };
    let up = || connections.iter().filter(|active| active.up);
    // With a VPN as the main connection, the one below it is looked for. A
    // cable goes before Wi-Fi then, as it does for NetworkManager.
    let link = up()
        .find(|active| active.path == primary)
        .and_then(link)
        .or_else(|| up().filter_map(link).find(|link| *link == Link::Cable))
        .or_else(|| up().find_map(link))
        .unwrap_or_default();
    Network {
        reach,
        link,
        vpn: up().any(|active| active.vpn),
    }
}

/// Weak, fair or good, as one to three arcs.
fn bars(strength: u8) -> u8 {
    match strength {
        0..34 => 1,
        34..67 => 2,
        _ => 3,
    }
}

/// From NMState and NMConnectivityState.
fn reach(state: u32, connectivity: u32) -> Reach {
    match (state, connectivity) {
        (10..=40, _) => Reach::Offline,
        (50, _) | (70, 1) => Reach::Local,
        (60, _) | (70, 2 | 3) => Reach::Limited,
        // Connectivity is 0 when the check is turned off.
        (70, _) => Reach::Online,
        _ => Reach::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "reads properties from the real NetworkManager"]
    fn native_taskbar_state() {
        println!("{}", network().label());
    }

    #[test]
    fn states_say_how_far_the_network_reaches() {
        for (nm, check, shown) in [
            (20, 1, Reach::Offline),
            (40, 0, Reach::Offline),
            (50, 1, Reach::Local),
            (60, 3, Reach::Limited),
            (70, 4, Reach::Online),
            (70, 0, Reach::Online),
            (70, 2, Reach::Limited),
            (0, 0, Reach::Unknown),
        ] {
            assert!(reach(nm, check) == shown, "{nm} {check}");
        }
    }

    fn made(path: &str, kind: &str, strength: u8) -> Active {
        Active {
            path: path.to_owned(),
            kind: kind.to_owned(),
            up: true,
            vpn: kind == "vpn",
            strength,
        }
    }

    fn shown(reach: Reach, link: Link, vpn: bool) -> Network {
        Network { reach, link, vpn }
    }

    #[test]
    fn wi_fi_has_its_strength() {
        for (strength, level) in [(10, 1), (34, 2), (66, 2), (67, 3), (100, 3)] {
            let all = [made("/1", "802-11-wireless", strength)];
            let wanted = shown(Reach::Online, Link::Wifi(level), false);
            assert!(picture(70, 4, "/1", &all) == wanted, "{strength}");
        }
    }

    #[test]
    fn a_cable_is_shown_as_one() {
        let all = [made("/1", "bridge", 0), made("/2", "802-3-ethernet", 0)];
        assert!(picture(70, 4, "/2", &all) == shown(Reach::Online, Link::Cable, false));
    }

    #[test]
    fn a_vpn_goes_on_top_of_the_connection_below() {
        let all = [made("/1", "802-11-wireless", 90), made("/2", "vpn", 0)];
        assert!(picture(70, 4, "/2", &all) == shown(Reach::Online, Link::Wifi(3), true));
        let mut waiting = made("/2", "vpn", 0);
        waiting.up = false;
        let all = [made("/1", "802-3-ethernet", 0), waiting];
        assert!(picture(70, 4, "/1", &all) == shown(Reach::Online, Link::Cable, false));
    }

    #[test]
    fn a_network_without_internet_keeps_its_kind() {
        let all = [made("/1", "802-11-wireless", 50)];
        assert!(picture(70, 2, "/1", &all) == shown(Reach::Limited, Link::Wifi(2), false));
        assert!(picture(50, 1, "", &all) == shown(Reach::Local, Link::Wifi(2), false));
    }

    #[test]
    fn a_network_that_is_off_has_no_kind() {
        let all = [made("/1", "802-3-ethernet", 0)];
        assert!(picture(20, 1, "/1", &all) == Network::from(Reach::Offline));
    }
}
