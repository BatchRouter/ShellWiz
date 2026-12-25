//! Reading the addresses, name servers and routes a person types.
use std::net::IpAddr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    pub dest: IpAddr,
    pub prefix: u32,
    pub gateway: Option<IpAddr>,
    pub metric: Option<u32>,
}

/// Entries of a list, one per line or separated by commas.
pub fn entries(text: &str) -> impl Iterator<Item = &str> {
    text.split([',', ';', '\n'])
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
}

pub fn ip(text: &str, v6: bool) -> Option<IpAddr> {
    text.trim()
        .parse()
        .ok()
        .filter(|address: &IpAddr| address.is_ipv6() == v6)
}

/// A prefix length, or for IPv4 a netmask such as 255.255.255.0.
pub fn prefix(text: &str, v6: bool) -> Option<u32> {
    let most = if v6 { 128 } else { 32 };
    if let Ok(length) = text.parse::<u32>() {
        return (1..=most).contains(&length).then_some(length);
    }
    let Some(IpAddr::V4(mask)) = ip(text, false).filter(|_| !v6) else {
        return None;
    };
    let bits = u32::from(mask);
    (bits != 0 && bits.count_ones() == bits.leading_ones()).then(|| bits.count_ones())
}

/// `192.0.2.5/24` or `192.0.2.5 255.255.255.0`.
pub fn address(text: &str, v6: bool) -> Option<(IpAddr, u32)> {
    let (address, length) = text
        .split_once('/')
        .or_else(|| text.trim().split_once(char::is_whitespace))?;
    Some((ip(address, v6)?, prefix(length.trim(), v6)?))
}

/// `192.0.2.0/24 via 192.0.2.1 metric 100`, where only the first part is needed.
pub fn route(text: &str, v6: bool) -> Option<Route> {
    let mut words = text.split_whitespace();
    let (dest, length) = words.next()?.split_once('/')?;
    let dest = ip(dest, v6)?;
    // 0 is the route to everywhere.
    let prefix = if length == "0" {
        0
    } else {
        prefix(length, v6)?
    };
    let mut route = Route {
        dest,
        prefix,
        gateway: None,
        metric: None,
    };
    while let Some(word) = words.next() {
        let value = words.next()?;
        match word {
            "via" if route.gateway.is_none() => route.gateway = Some(ip(value, v6)?),
            "metric" if route.metric.is_none() => route.metric = Some(value.parse().ok()?),
            _ => return None,
        }
    }
    Some(route)
}

pub fn domain(text: &str) -> bool {
    let name = text.strip_prefix('~').unwrap_or(text);
    let name = name.strip_suffix('.').unwrap_or(name);
    name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        })
}

/// Six pairs of hex digits.
pub fn mac(text: &str) -> Option<[u8; 6]> {
    let mut bytes = [0; 6];
    let mut parts = text.trim().split([':', '-']);
    for byte in &mut bytes {
        let part = parts.next()?;
        if part.len() != 2 || !part.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        *byte = u8::from_str_radix(part, 16).ok()?;
    }
    parts.next().is_none().then_some(bytes)
}

/// An address an adapter may take: not a group address and not all zeros.
pub fn usable_mac(text: &str) -> bool {
    mac(text).is_some_and(|bytes| bytes[0] & 1 == 0 && bytes != [0; 6])
}

pub fn mac_text(bytes: &[u8]) -> String {
    let pairs: Vec<_> = bytes.iter().map(|byte| format!("{byte:02X}")).collect();
    pairs.join(":")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn addresses_take_a_prefix_or_a_netmask() {
        let found = Some((at("192.0.2.5"), 24));
        assert_eq!(address("192.0.2.5/24", false), found);
        assert_eq!(address("192.0.2.5 255.255.255.0", false), found);
        assert_eq!(address("192.0.2.5/255.255.255.0", false), found);
        assert_eq!(
            address("2001:db8::5/64", true),
            Some((at("2001:db8::5"), 64))
        );
        for wrong in [
            "192.0.2.5",
            "192.0.2.5/33",
            "192.0.2.5/0",
            "192.0.2.5/255.0.255.0",
            "192.0.2.300/24",
            "2001:db8::5/64",
        ] {
            assert_eq!(address(wrong, false), None, "{wrong}");
        }
        assert_eq!(address("2001:db8::5/129", true), None);
        assert_eq!(address("192.0.2.5/24", true), None);
    }

    #[test]
    fn lists_names_and_routes() {
        let found: Vec<_> = entries("192.0.2.1, 192.0.2.2;\n 192.0.2.3,").collect();
        assert_eq!(found, ["192.0.2.1", "192.0.2.2", "192.0.2.3"]);
        assert_eq!(ip("192.0.2.1", true), None);
        assert_eq!(ip("2001:db8::1", true), Some(at("2001:db8::1")));
        assert!(domain("example.com") && domain("~lan") && !domain("two words"));
        assert!(!domain("a..b"));
        let full = route("198.51.100.0/24 via 192.0.2.1 metric 50", false).unwrap();
        assert_eq!(
            (full.prefix, full.gateway, full.metric),
            (24, Some(at("192.0.2.1")), Some(50))
        );
        assert_eq!(route("::/0 via 2001:db8::1", true).unwrap().prefix, 0);
        assert_eq!(route("2001:db8:1::/48", true).unwrap().gateway, None);
        for wrong in [
            "198.51.100.0",
            "198.51.100.0/24 via",
            "198.51.100.0/24 via 2001:db8::1",
            "198.51.100.0/24 by 192.0.2.1",
            "198.51.100.0/24 metric x",
        ] {
            assert_eq!(route(wrong, false), None, "{wrong}");
        }
    }

    #[test]
    fn hardware_addresses() {
        assert_eq!(mac("02:00:5e:10:00:01"), Some([2, 0, 0x5e, 0x10, 0, 1]));
        assert!(usable_mac("02-00-5E-10-00-01"));
        for wrong in [
            "01:00:5e:10:00:01",
            "00:00:00:00:00:00",
            "02:00:5e:10:00",
            "02:00:5e:10:00:01:02",
            "02:00:5e:10:00:0g",
            "+2:00:5e:10:00:01",
        ] {
            assert!(!usable_mac(wrong), "{wrong}");
        }
        assert_eq!(mac_text(&[2, 0, 0x5e, 0x10, 0, 1]), "02:00:5E:10:00:01");
    }
}
