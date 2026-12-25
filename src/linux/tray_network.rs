//! The taskbar's network state, from NetworkManager.
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use zbus::blocking::{Connection, connection::Builder};
use zbus::zvariant::OwnedValue;

use crate::tray::Network;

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
            return Network::Unknown;
        };
        read(connection).unwrap_or_else(|error| {
            // Start again after a broken connection, not after a refused call.
            if !matches!(error, zbus::Error::MethodError(..)) {
                *bus = None;
            }
            Network::Unknown
        })
    })
}

fn read(bus: &Connection) -> zbus::Result<Network> {
    let reply = bus.call_method(
        Some("org.freedesktop.NetworkManager"),
        "/org/freedesktop/NetworkManager",
        Some("org.freedesktop.DBus.Properties"),
        "GetAll",
        &"org.freedesktop.NetworkManager",
    )?;
    let props: HashMap<String, OwnedValue> = reply.body().deserialize()?;
    let number = |name| {
        props
            .get(name)
            .and_then(|value| u32::try_from(value).ok())
            .unwrap_or(0)
    };
    Ok(state(number("State"), number("Connectivity")))
}

/// From NMState and NMConnectivityState.
fn state(state: u32, connectivity: u32) -> Network {
    match (state, connectivity) {
        (10..=40, _) => Network::Offline,
        (50, _) | (70, 1) => Network::Local,
        (60, _) | (70, 2 | 3) => Network::Limited,
        // Connectivity is 0 when the check is turned off.
        (70, _) => Network::Online,
        _ => Network::Unknown,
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
    fn states_map_to_the_taskbar_icon() {
        for (nm, check, shown) in [
            (20, 1, Network::Offline),
            (40, 0, Network::Offline),
            (50, 1, Network::Local),
            (60, 3, Network::Limited),
            (70, 4, Network::Online),
            (70, 0, Network::Online),
            (70, 2, Network::Limited),
            (0, 0, Network::Unknown),
        ] {
            assert!(state(nm, check) == shown, "{nm} {check}");
        }
    }
}
