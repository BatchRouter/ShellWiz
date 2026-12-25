//! Putting what was changed in the form back into the profile.

use super::*;

/// Keeps the old entry, with anything else it holds, when its values stay.
fn entry_like(old: &[Group], show: fn(&Group) -> Option<String>, text: &str) -> Option<Group> {
    old.iter()
        .find(|data| show(data).is_some_and(|shown| shown == text))
        .map(|data| {
            data.iter()
                .filter_map(|(key, value)| Some((key.clone(), value.try_clone().ok()?)))
                .collect()
        })
}

fn address_data(old: &[Group], text: &str, v6: bool) -> Vec<Group> {
    addresses::entries(text)
        .filter_map(|entry| addresses::address(entry, v6))
        .map(|(address, prefix)| {
            entry_like(old, address_of, &format!("{address}/{prefix}")).unwrap_or_else(|| {
                Group::from([
                    ("address".into(), owned(address.to_string())),
                    ("prefix".into(), owned(prefix)),
                ])
            })
        })
        .collect()
}

fn route_data(old: &[Group], text: &str, v6: bool) -> Vec<Group> {
    addresses::entries(text)
        .filter_map(|entry| {
            entry_like(old, route_of, entry).or_else(|| {
                let Route {
                    dest,
                    prefix,
                    gateway,
                    metric,
                } = addresses::route(entry, v6)?;
                let mut data = Group::from([
                    ("dest".into(), owned(dest.to_string())),
                    ("prefix".into(), owned(prefix)),
                ]);
                if let Some(gateway) = gateway {
                    data.insert("next-hop".into(), owned(gateway.to_string()));
                }
                if let Some(metric) = metric {
                    data.insert("metric".into(), owned(metric));
                }
                Some(data)
            })
        })
        .collect()
}

pub(super) fn put_maps(settings: &mut Settings, group: &str, key: &str, maps: Vec<Group>) {
    let maps: Vec<HashMap<String, Value>> = maps
        .into_iter()
        .map(|map| map.into_iter().map(|(k, v)| (k, v.into())).collect())
        .collect();
    put(settings, group, key, maps);
}

/// `modern` is whether the service knows `dns-data`.
fn apply_ip(settings: &mut Settings, group: &str, old: &IpForm, new: &IpForm, modern: bool) {
    if old == new {
        return;
    }
    let v6 = group == "ipv6";
    let mut new = new.clone();
    if !new.configurable() {
        for text in [
            &mut new.addresses,
            &mut new.gateway,
            &mut new.dns,
            &mut new.search,
            &mut new.routes,
        ] {
            text.clear();
        }
    } else if new.method == "shared" {
        new.gateway.clear();
    }
    let servers = name_servers(settings, group);
    let old_addresses = maps(settings, group, "address-data");
    let old_routes = maps(settings, group, "route-data");
    let present = |key: &str| settings.get(group).is_some_and(|g| g.contains_key(key));
    let (had_addresses, had_routes) = (present("address-data"), present("route-data"));
    // The old forms of these would win over, or disagree with, the new ones.
    for twin in ["addresses", "routes", "dns", "dns-data"] {
        remove(settings, group, twin);
    }
    put(settings, group, "method", new.method.as_str());
    if old.addresses != new.addresses || !had_addresses {
        let data = address_data(&old_addresses, &new.addresses, v6);
        put_maps(settings, group, "address-data", data);
    }
    if old.routes != new.routes || !had_routes {
        let data = route_data(&old_routes, &new.routes, v6);
        put_maps(settings, group, "route-data", data);
    }
    put_text(settings, group, "gateway", new.gateway.trim());
    let servers: Vec<String> = if old.dns == new.dns && new.configurable() {
        servers
    } else {
        addresses::entries(&new.dns)
            .filter_map(|e| addresses::ip(e, v6))
            .map(|ip| ip.to_string())
            .collect()
    };
    if !servers.is_empty() {
        if modern {
            put(settings, group, "dns-data", servers);
        } else {
            let ips = servers.iter().filter_map(|s| s.parse::<IpAddr>().ok());
            if v6 {
                let bytes: Vec<Vec<u8>> = ips
                    .filter_map(|ip| match ip {
                        IpAddr::V6(ip) => Some(ip.octets().to_vec()),
                        IpAddr::V4(_) => None,
                    })
                    .collect();
                put(settings, group, "dns", bytes);
            } else {
                let numbers: Vec<u32> = ips
                    .filter_map(|ip| match ip {
                        IpAddr::V4(ip) => Some(u32::from_ne_bytes(ip.octets())),
                        IpAddr::V6(_) => None,
                    })
                    .collect();
                put(settings, group, "dns", numbers);
            }
        }
    }
    if old.search != new.search {
        let search: Vec<String> = addresses::entries(&new.search).map(str::to_owned).collect();
        put(settings, group, "dns-search", search);
    }
    if old.own_only != new.own_only {
        put(settings, group, "never-default", new.own_only);
    }
    if v6 && old.privacy != new.privacy {
        put(settings, group, "ip6-privacy", new.privacy);
    }
}

fn apply_link(settings: &mut Settings, kind: Kind, old: &LinkForm, new: &LinkForm) {
    let group = link_group(kind);
    if old.mac != new.mac || old.own_mac != new.own_mac {
        remove(settings, group, "cloned-mac-address");
        let value = match new.mac {
            Mac::Default => "",
            Mac::Real => "permanent",
            Mac::Random => "random",
            Mac::Stable => "stable",
            Mac::Own => new.own_mac.trim(),
        };
        put_text(settings, group, "assigned-mac-address", value);
    }
    if old.mtu != new.mtu {
        match new.mtu.trim().parse::<u32>() {
            Ok(mtu) => put(settings, group, "mtu", mtu),
            Err(_) => remove(settings, group, "mtu"),
        }
    }
    if kind == Kind::Wired {
        if (old.fixed_speed, &old.speed, old.half_duplex)
            != (new.fixed_speed, &new.speed, new.half_duplex)
        {
            if new.fixed_speed {
                let speed: u32 = new.speed.trim().parse().unwrap_or(0);
                put(settings, group, "auto-negotiate", false);
                put(settings, group, "speed", speed);
                let duplex = if new.half_duplex { "half" } else { "full" };
                put(settings, group, "duplex", duplex);
            } else {
                put(settings, group, "auto-negotiate", true);
                remove(settings, group, "speed");
                remove(settings, group, "duplex");
            }
        }
        if old.wake != new.wake {
            put(settings, group, "wake-on-lan", new.wake);
        }
    } else {
        if old.bssid != new.bssid {
            match addresses::mac(&new.bssid) {
                Some(bytes) => put(settings, group, "bssid", bytes.to_vec()),
                None => remove(settings, group, "bssid"),
            }
        }
        if old.band != new.band {
            put_text(settings, group, "band", &new.band);
            // A channel only makes sense on its own band.
            remove(settings, group, "channel");
        }
    }
}

fn put_file(settings: &mut Settings, key: &str, old: &str, new: &str) {
    if old == new || new == STORED {
        return;
    }
    if new.is_empty() {
        remove(settings, EAP, key);
    } else {
        let mut bytes = format!("file://{new}").into_bytes();
        bytes.push(0);
        put(settings, EAP, key, bytes);
    }
}

fn apply_security(settings: &mut Settings, kind: Kind, old: &SecurityForm, new: &SecurityForm) {
    if old == new || new.auth == Auth::Other {
        return;
    }
    let wireless = kind != Kind::Wired;
    let changed = old.auth != new.auth;
    if new.auth == Auth::Open {
        settings.remove(SECURITY);
        settings.remove(EAP);
        return;
    }
    if wireless && changed {
        let key_mgmt = match new.auth {
            Auth::Wpa2 => "wpa-psk",
            Auth::Wpa3 => "sae",
            _ => "wpa-eap",
        };
        put(settings, SECURITY, "key-mgmt", key_mgmt);
    }
    if matches!(new.auth, Auth::Wpa2 | Auth::Wpa3) {
        settings.remove(EAP);
        if !new.password.is_empty() {
            put(settings, SECURITY, "psk", new.password.as_str());
        }
        return;
    }
    remove(settings, SECURITY, "psk");
    let fresh = changed || old.eap != new.eap;
    if fresh {
        put(settings, EAP, "eap", vec![new.eap.clone()]);
    }
    if old.identity != new.identity || changed {
        put_text(settings, EAP, "identity", new.identity.trim());
    }
    let tunnel = matches!(new.eap.as_str(), "peap" | "ttls");
    if tunnel && (old.anonymous != new.anonymous || changed) {
        put_text(settings, EAP, "anonymous-identity", new.anonymous.trim());
    }
    if tunnel && (old.inner != new.inner || fresh) {
        remove(settings, EAP, "phase2-autheap");
        put(settings, EAP, "phase2-auth", new.inner.as_str());
    } else if !tunnel && fresh {
        for key in ["phase2-auth", "phase2-autheap", "anonymous-identity"] {
            remove(settings, EAP, key);
        }
    }
    put_file(settings, "ca-cert", &old.ca, &new.ca);
    if new.eap == "tls" {
        put_file(settings, "client-cert", &old.client, &new.client);
        put_file(settings, "private-key", &old.key, &new.key);
        if !new.key_password.is_empty() {
            put(
                settings,
                EAP,
                "private-key-password",
                new.key_password.as_str(),
            );
        } else if fresh {
            // The key file has no password of its own.
            put(settings, EAP, "private-key-password-flags", 4u32);
        }
    } else if !new.password.is_empty() {
        put(settings, EAP, "password", new.password.as_str());
    }
}

/// Writes what differs between `old` and `new` into fresh settings.
pub fn apply(
    settings: &mut Settings,
    kind: Kind,
    old: &Form,
    new: &Form,
    modern: bool,
    user: &str,
) {
    if old.name != new.name {
        put(settings, "connection", "id", new.name.trim());
    }
    if old.automatic != new.automatic {
        put(settings, "connection", "autoconnect", new.automatic);
    }
    if old.priority != new.priority {
        let priority: i32 = new.priority.trim().parse().unwrap_or(0);
        put(settings, "connection", "autoconnect-priority", priority);
    }
    if old.metered != new.metered {
        put(settings, "connection", "metered", new.metered);
    }
    if old.everyone != new.everyone {
        let users: Vec<String> = if new.everyone {
            Vec::new()
        } else {
            vec![format!("user:{user}:")]
        };
        put(settings, "connection", "permissions", users);
    }
    apply_ip(settings, "ipv4", &old.v4, &new.v4, modern);
    apply_ip(settings, "ipv6", &old.v6, &new.v6, modern);
    apply_link(settings, kind, &old.link, &new.link);
    apply_security(settings, kind, &old.security, &new.security);
}

/// Adds the saved secrets to settings, without replacing anything.
pub fn keep_secrets(settings: &mut Settings, secrets: Settings) {
    for (name, values) in secrets {
        let group = settings.entry(name).or_default();
        for (key, value) in values {
            group.entry(key).or_insert(value);
        }
    }
}
