use super::*;

fn point(path: &str, name: &str, signal: u32, rsn: u32) -> AccessPoint {
    AccessPoint {
        path: path.into(),
        ssid: name.into(),
        signal,
        requires: Requires::from_flags(u32::from(rsn != 0), 0, rsn),
    }
}

fn saved(path: &str, name: &str, key_mgmt: &str, used: u64) -> Profile {
    Profile {
        path: path.into(),
        name: name.into(),
        ssid: name.into(),
        requires: Requires::from_key_mgmt(Some(key_mgmt)),
        interface: None,
        used,
    }
}

#[test]
fn access_point_flags_give_the_security() {
    let kind = |flags, wpa, rsn| Requires::from_flags(flags, wpa, rsn).security;
    assert_eq!(kind(0, 0, 0), Security::Open);
    assert_eq!(kind(1, 0, 0), Security::Wep);
    assert_eq!(kind(1, 0x100, 0), Security::Personal);
    assert_eq!(kind(1, 0, 0x400), Security::Personal);
    assert_eq!(kind(1, 0, 0x200), Security::Enterprise);
    assert_eq!(kind(1, 0, 0x2000), Security::Enterprise);
    assert_eq!(kind(1, 0, 0x800), Security::Enhanced);
    // The open half of an enhanced-open transition pair.
    assert_eq!(kind(0, 0, 0x1000), Security::Open);
}

#[test]
fn nearby_rows_merge_by_name_and_security_and_skip_hidden_names() {
    let mut pinned = saved("/s/3", "Cafe", "wpa-psk", 9);
    pinned.interface = Some("other0".into());
    let profiles = [
        saved("/s/1", "Home", "wpa-psk", 1),
        saved("/s/2", "Home", "wpa-psk", 5),
        pinned,
    ];
    let rows = merge(
        vec![
            point("/a/1", "Home", 40, 0x100),
            point("/a/2", "Home", 80, 0x400),
            point("/a/3", "Home", 90, 0),
            point("/a/4", "", 99, 0),
            point("/a/5", "\0\0", 99, 0),
            point("/a/6", "Cafe", 30, 0x100),
            point("/a/7", "Office", 100, 0x200),
        ],
        Some("/a/1"),
        Some("/s/1"),
        &profiles,
        "wlan0",
    );
    let shown: Vec<_> = rows
        .iter()
        .map(|r| (r.name.as_str(), r.security(), r.signal, r.action()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Home", "Secured", 80, WifiAction::Disconnect),
            ("Office", "Enterprise", 100, WifiAction::WindowsSettings),
            ("Home", "Open", 90, WifiAction::Connect),
            ("Cafe", "Secured", 30, WifiAction::Password),
        ]
    );
    // The profile in use wins over a more recently used one.
    assert_eq!(rows[0].key.profile, "/s/1");
    assert_eq!(rows[0].access_point, "/a/2");
    assert!(rows[0].requires.psk && rows[0].requires.sae);
    assert!(!rows[2].is_saved(), "an open row has no secured profile");
}

#[test]
fn a_wpa3_profile_does_not_match_a_wpa2_only_network() {
    let profiles = [saved("/s/1", "Home", "sae", 1)];
    let rows = |rsn| {
        merge(
            vec![point("/a/1", "Home", 50, rsn)],
            None,
            None,
            &profiles,
            "wlan0",
        )
    };
    assert!(!rows(0x100)[0].is_saved());
    assert!(rows(0x500)[0].is_saved());
}

#[test]
fn names_that_are_not_text_are_cleaned() {
    assert_eq!(label(b"Line\n\xff"), "Line\u{fffd}\u{fffd}");
}

#[test]
fn passwords_follow_the_wpa_lengths() {
    assert!(!usable_password("", false));
    assert!(usable_password("short", false));
    assert!(!usable_password("short", true));
    assert!(usable_password("long enough", true));
    assert!(!usable_password(&"g".repeat(64), true));
    assert!(usable_password(&"a".repeat(64), true));
    let mut text = String::from("secret");
    wipe(&mut text);
    assert!(text.is_empty());
}

#[test]
fn errors_and_reasons_map_to_plain_messages() {
    for (name, error) in [
        (
            "org.freedesktop.DBus.Error.ServiceUnknown",
            WifiError::ServiceUnavailable,
        ),
        (
            "org.freedesktop.NetworkManager.PermissionDenied",
            WifiError::AccessDenied,
        ),
        (
            "org.freedesktop.NetworkManager.Settings.NotAuthorized",
            WifiError::AccessDenied,
        ),
        (
            "org.freedesktop.NetworkManager.UnknownDevice",
            WifiError::Failed,
        ),
    ] {
        assert_eq!(WifiError::named(name), error);
    }
    assert_eq!(failure(7, true, false), "The password was not accepted.");
    assert!(failure(7, false, true).contains("saved password"));
    assert!(failure(11, true, false).contains("Check the password"));
    assert_eq!(
        failure(53, false, false),
        "The network is no longer in range."
    );
    assert_eq!(
        failure(8, false, false),
        "Could not connect to this network."
    );
}

#[test]
#[ignore = "reads properties from the real NetworkManager; reports counts only"]
fn native_network_discovery_counts() {
    let nm = Nm(Builder::system().unwrap().build().unwrap());
    let devices = nm.devices().expect("NetworkManager discovery failed");
    for (path, kind, props) in &devices {
        let adapter = nm.adapter(path, *kind, props, &devices);
        let nearby = (*kind == Kind::Wifi).then(|| nm.nearby(path, props, &[]).unwrap());
        println!(
            "{}: {}, {} addresses, {} gateways, speed {}, nearby {:?}, connected {:?}",
            adapter.kind.label(),
            adapter.status,
            adapter.addresses.len(),
            adapter.gateways.len(),
            adapter.receive_speed,
            nearby.as_ref().map(Vec::len),
            nearby.map(|rows| rows.iter().filter(|row| row.connected).count()),
        );
    }
}
