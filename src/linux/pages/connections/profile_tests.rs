use super::*;

fn group(values: Vec<(&str, OwnedValue)>) -> Group {
    values.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn profile(kind: &str, interface: &str) -> Settings {
    Settings::from([(
        "connection".into(),
        group(vec![
            ("type", owned(kind)),
            ("interface-name", owned(interface)),
        ]),
    )])
}

#[test]
fn only_wifi_and_wired_profiles_of_people_are_listed() {
    assert_eq!(listed(&profile(WIRED, "")), Some(Kind::Wired));
    assert_eq!(listed(&profile(WIFI, "wlan0")), Some(Kind::Wifi));
    for kind in ["vpn", "wireguard", "loopback", "bridge", "tun", "gsm"] {
        assert_eq!(listed(&profile(kind, "")), None, "{kind}");
    }
    for interface in ["veth12ab", "docker0", "br-1234", "virbr0", "tap0", "lo"] {
        assert_eq!(listed(&profile(WIRED, interface)), None, "{interface}");
    }
    let mut port = profile(WIRED, "eth1");
    put(&mut port, "connection", "master", "br0");
    assert_eq!(listed(&port), None);
    let spot = hotspot("Example spot", "example-secret");
    assert_eq!(listed(&spot), Some(Kind::Hotspot));
}

#[test]
fn a_hotspot_is_a_private_access_point_that_shares() {
    let spot = hotspot("Example spot", "example-secret");
    let text = |g, k| text_of(&spot, g, k).unwrap();
    assert_eq!(text(WIFI, "mode"), "ap");
    assert_eq!(text("ipv4", "method"), "shared");
    assert_eq!(text(SECURITY, "key-mgmt"), "wpa-psk");
    assert_eq!(text(SECURITY, "psk"), "example-secret");
    assert_eq!(ssid(&spot), "Example spot");
    assert_eq!(
        read::<Vec<String>>(&spot, SECURITY, "proto").unwrap(),
        ["rsn"]
    );
    assert_eq!(
        read::<bool>(&spot, "connection", "autoconnect"),
        Some(false)
    );
    assert!(!spot[WIFI].contains_key("band"), "the band is automatic");
}

/// A profile with legacy twins and settings this page knows nothing about.
fn busy() -> Settings {
    let mut settings = hidden("Office", Auth::Wpa2, "old-password");
    put(&mut settings, "connection", "zone", "work");
    put(&mut settings, "user", "note", "keep");
    put(&mut settings, "ipv4", "method", "manual");
    put_maps(
        &mut settings,
        "ipv4",
        "address-data",
        vec![group(vec![
            ("address", owned("192.0.2.10")),
            ("prefix", owned(24u32)),
            ("label", owned("main")),
        ])],
    );
    put_maps(&mut settings, "ipv4", "route-data", Vec::new());
    put(&mut settings, "ipv4", "addresses", vec![1u32]);
    put(&mut settings, "ipv4", "routes", vec![1u32]);
    put(
        &mut settings,
        "ipv4",
        "dns",
        vec![u32::from_ne_bytes([192, 0, 2, 53])],
    );
    put(&mut settings, "ipv4", "dhcp-timeout", 30i32);
    put(&mut settings, "ipv6", "method", "auto");
    put(&mut settings, "ipv6", "addresses", vec![1u32]);
    settings
}

#[test]
fn saving_changes_only_what_was_edited() {
    let mut settings = busy();
    let old = Form::read(&settings, Kind::Wifi);
    assert_eq!(old.v4.addresses, "192.0.2.10/24");
    assert_eq!(old.v4.dns, "192.0.2.53");

    let mut new = old.clone();
    new.name = "Office 2".into();
    apply(&mut settings, Kind::Wifi, &old, &new, true, "someone");
    assert!(
        settings["ipv4"].contains_key("addresses"),
        "untouched group"
    );

    new.v4.gateway = "192.0.2.1".into();
    new.v4.routes = "198.51.100.0/24 via 192.0.2.1 metric 5".into();
    apply(&mut settings, Kind::Wifi, &old, &new, true, "someone");
    let v4 = &settings["ipv4"];
    for twin in ["addresses", "routes", "dns"] {
        assert!(!v4.contains_key(twin), "{twin}");
    }
    assert_eq!(
        read::<Vec<String>>(&settings, "ipv4", "dns-data").unwrap(),
        ["192.0.2.53"]
    );
    let data = maps(&settings, "ipv4", "address-data");
    assert_eq!(get::<String>(&data[0], "label").as_deref(), Some("main"));
    assert_eq!(maps(&settings, "ipv4", "route-data").len(), 1);
    assert_eq!(read::<i32>(&settings, "ipv4", "dhcp-timeout"), Some(30));
    assert!(
        settings["ipv6"].contains_key("addresses"),
        "IPv6 was not edited"
    );
    assert_eq!(
        text_of(&settings, "connection", "zone").as_deref(),
        Some("work")
    );
    assert_eq!(text_of(&settings, "user", "note").as_deref(), Some("keep"));
    assert_eq!(
        text_of(&settings, SECURITY, "psk").as_deref(),
        Some("old-password")
    );
    let after = Form::read(&settings, Kind::Wifi);
    assert!(after.v4 == new.v4 && after.name == "Office 2");
}

#[test]
fn older_services_get_name_servers_as_numbers() {
    let mut settings = busy();
    let old = Form::read(&settings, Kind::Wifi);
    let mut new = old.clone();
    new.v4.dns = "192.0.2.1".into();
    new.v6.method = "manual".into();
    new.v6.addresses = "2001:db8::5/64".into();
    new.v6.dns = "2001:db8::53".into();
    apply(&mut settings, Kind::Wifi, &old, &new, false, "someone");
    assert!(!settings["ipv4"].contains_key("dns-data"));
    let after = Form::read(&settings, Kind::Wifi);
    assert_eq!(after.v4.dns, "192.0.2.1");
    assert_eq!(after.v6.dns, "2001:db8::53");
    assert_eq!(after.v6.addresses, "2001:db8::5/64");
}

#[test]
fn switching_the_method_off_removes_what_it_cannot_have() {
    let mut settings = busy();
    let old = Form::read(&settings, Kind::Wifi);
    let mut new = old.clone();
    new.v4.method = "disabled".into();
    apply(&mut settings, Kind::Wifi, &old, &new, true, "someone");
    assert!(maps(&settings, "ipv4", "address-data").is_empty());
    assert!(!settings["ipv4"].contains_key("dns-data"));
}

#[test]
fn saved_secrets_are_added_and_typed_ones_win() {
    let mut settings = busy();
    remove(&mut settings, SECURITY, "psk");
    let old = Form::read(&settings, Kind::Wifi);
    let saved = Settings::from([(
        SECURITY.into(),
        group(vec![("psk", owned("saved-password"))]),
    )]);
    keep_secrets(&mut settings, saved);
    let mut new = old.clone();
    new.security.auth = Auth::Wpa3;
    apply(&mut settings, Kind::Wifi, &old, &new, true, "someone");
    assert_eq!(
        text_of(&settings, SECURITY, "psk").as_deref(),
        Some("saved-password")
    );
    assert_eq!(
        text_of(&settings, SECURITY, "key-mgmt").as_deref(),
        Some("sae")
    );
    new.security.password = "typed-password".into();
    apply(&mut settings, Kind::Wifi, &old, &new, true, "someone");
    assert_eq!(
        text_of(&settings, SECURITY, "psk").as_deref(),
        Some("typed-password")
    );
}

#[test]
fn company_sign_in_is_written_and_read_back() {
    let mut settings = wired("Desk");
    let old = Form::read(&settings, Kind::Wired);
    let mut new = old.clone();
    new.security.auth = Auth::Company;
    new.security.eap = "ttls".into();
    new.security.inner = "pap".into();
    new.security.identity = "person".into();
    new.security.password = "example-secret".into();
    new.security.ca = "/etc/example/ca.pem".into();
    apply(&mut settings, Kind::Wired, &old, &new, true, "someone");
    assert!(
        !settings.contains_key(SECURITY),
        "wired has no Wi-Fi security"
    );
    let after = Form::read(&settings, Kind::Wired);
    assert!(after.security.auth == Auth::Company);
    assert_eq!(after.security.ca, "/etc/example/ca.pem");
    assert_eq!(after.security.inner, "pap");
}

#[test]
fn link_settings_and_users() {
    let mut settings = wired("Desk");
    let old = Form::read(&settings, Kind::Wired);
    let mut new = old.clone();
    new.link.mac = Mac::Own;
    new.link.own_mac = "02:00:5E:10:00:01".into();
    new.link.fixed_speed = true;
    new.link.speed = "100".into();
    new.link.wake = 64;
    new.everyone = false;
    apply(&mut settings, Kind::Wired, &old, &new, true, "someone");
    let after = Form::read(&settings, Kind::Wired);
    assert!(after.link == new.link && !after.everyone);
    assert_eq!(
        read::<Vec<String>>(&settings, "connection", "permissions").unwrap(),
        ["user:someone:"]
    );
}

#[test]
fn wrong_values_are_marked_at_their_field() {
    let settings = hidden("Office", Auth::Wpa2, "example-secret");
    let old = Form::read(&settings, Kind::Wifi);
    assert!(check(&old, &old, Kind::Wifi).is_empty());
    let mut new = old.clone();
    new.name.clear();
    new.priority = "high".into();
    new.v4.method = "manual".into();
    new.v4.gateway = "nowhere".into();
    new.v6.dns = "192.0.2.1".into();
    new.link.mtu = "12".into();
    new.link.bssid = "xx".into();
    new.security.password = "short".into();
    let fields: Vec<_> = check(&new, &old, Kind::Wifi)
        .into_iter()
        .map(|p| p.0)
        .collect();
    for field in [
        Field::Name,
        Field::Priority,
        Field::Addresses(false),
        Field::Gateway(false),
        Field::Dns(true),
        Field::Mtu,
        Field::Bssid,
        Field::Password,
    ] {
        assert!(fields.contains(&field), "{field:?}");
    }
    assert!(usable_password("x", true) && !usable_password("1234567", false));
    assert!(usable_password(&"a".repeat(64), false) && !usable_password(&"g".repeat(64), false));
}

#[test]
fn a_company_network_is_added_complete() {
    let (old, mut new) = company_draft(b"campus", false);
    let fields: Vec<_> = check(&new, &old, Kind::Wifi)
        .into_iter()
        .map(|p| p.0)
        .collect();
    assert_eq!(fields, [Field::Identity, Field::Password]);
    new.security.identity = "person@example.org".into();
    new.security.password = "example-secret".into();
    assert!(check(&new, &old, Kind::Wifi).is_empty());

    let settings = company(b"campus", false, &old, &new);
    let text = |g, k| text_of(&settings, g, k);
    assert_eq!(text(SECURITY, "key-mgmt").as_deref(), Some("wpa-eap"));
    assert_eq!(
        read::<Vec<String>>(&settings, EAP, "eap").unwrap(),
        ["peap"]
    );
    assert_eq!(text(EAP, "identity").as_deref(), Some("person@example.org"));
    assert_eq!(text(EAP, "password").as_deref(), Some("example-secret"));
    assert_eq!(text(EAP, "phase2-auth").as_deref(), Some("mschapv2"));
    assert_eq!(read::<Vec<u8>>(&settings, WIFI, "ssid").unwrap(), b"campus");
    assert_eq!(text("connection", "id").as_deref(), Some("campus"));
    assert!(!settings[WIFI].contains_key("hidden"));
    let hidden = company(b"campus", true, &old, &new);
    assert_eq!(read::<bool>(&hidden, WIFI, "hidden"), Some(true));
}
