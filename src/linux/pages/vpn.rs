//! VPN connections through `nmcli`, and the system proxy in GSettings.
use crate::{
    control,
    pages::keep::{self, Undo},
};
use std::{path::Path, time::Duration};

const QUICK: Duration = Duration::from_secs(15);
/// Connecting can wait for a password window.
const CONNECTING: Duration = Duration::from_secs(90);
const OPENVPN_PLUGIN: &str = "/usr/lib/NetworkManager/VPN/nm-openvpn-service.name";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Off,
    Connecting,
    On,
    Disconnecting,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vpn {
    pub uuid: String,
    pub name: String,
    pub wireguard: bool,
    /// Only WireGuard can connect by itself. The network service ignores this
    /// for other kinds.
    pub automatic: bool,
    pub link: Link,
}

/// The columns of one line of `nmcli -t -e yes`, where `\` escapes `:` and `\`.
fn columns(line: &str) -> Vec<String> {
    let mut columns = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            ':' => columns.push(String::new()),
            '\\' => {
                if let Some(next) = chars.next() {
                    columns.last_mut().unwrap().push(next);
                }
            }
            _ => columns.last_mut().unwrap().push(c),
        }
    }
    columns
}

fn parse_list(printed: &str) -> Vec<Vpn> {
    let mut found: Vec<Vpn> = printed
        .lines()
        .filter_map(|line| {
            let [uuid, kind, automatic, state, name] =
                <[String; 5]>::try_from(columns(line)).ok()?;
            let wireguard = match kind.as_str() {
                "wireguard" => true,
                "vpn" => false,
                _ => return None,
            };
            valid_uuid(&uuid).then(|| Vpn {
                uuid,
                name,
                wireguard,
                automatic: automatic == "yes",
                link: match state.as_str() {
                    "activated" => Link::On,
                    "activating" => Link::Connecting,
                    "deactivating" => Link::Disconnecting,
                    _ => Link::Off,
                },
            })
        })
        .collect();
    found.sort_by_key(|vpn| vpn.name.to_lowercase());
    found
}

fn valid_uuid(uuid: &str) -> bool {
    uuid.len() == 36 && uuid.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

fn nmcli(arguments: &[&str], limit: Duration) -> Result<String, String> {
    control::run("nmcli", arguments, limit).map_err(|error| reason(&error))
}

/// What went wrong, in plain words.
fn reason(error: &str) -> String {
    let has = |part: &str| error.contains(part);
    if has("is not installed") {
        "This system has no network service this page can use.".into()
    } else if has("is not running") {
        "The network service is not running.".into()
    } else if has("Secrets were required") || has("no secrets") || has("No agents") {
        "The password is missing and nothing on this desktop asked for it. Connect once from the network menu of the desktop, or save the password in the connection.".into()
    } else if has("Timeout") || has("did not finish in time") {
        "No answer in time. A password window may still be waiting.".into()
    } else if has("Insufficient privileges") || has("not authorized") || has("Not authorized") {
        "Nothing changed, because the system did not get permission.".into()
    } else if has("VPN service") && (has("not installed") || has("not found")) {
        "This kind of VPN needs an extra piece of software, its plugin for the network service."
            .into()
    } else if has("interface name") {
        "Give the file a short name without spaces, such as office.conf, and add it again.".into()
    } else {
        error
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("It gave no reason.")
            .trim_start_matches("Error: ")
            .to_owned()
    }
}

pub fn list() -> Result<Vec<Vpn>, String> {
    nmcli(
        &[
            "-t",
            "-e",
            "yes",
            "-f",
            "UUID,TYPE,AUTOCONNECT,STATE,NAME",
            "connection",
            "show",
        ],
        QUICK,
    )
    .map(|printed| parse_list(&printed))
}

fn on_one(verb: &str, uuid: &str, limit: Duration) -> Result<(), String> {
    if !valid_uuid(uuid) {
        return Err("This connection cannot be used.".into());
    }
    let wait = limit.as_secs().saturating_sub(10).max(5).to_string();
    nmcli(&["--wait", &wait, "connection", verb, "uuid", uuid], limit).map(drop)
}

pub fn connect(uuid: &str) -> Result<(), String> {
    on_one("up", uuid, CONNECTING)
}

pub fn disconnect(uuid: &str) -> Result<(), String> {
    on_one("down", uuid, QUICK * 2)
}

pub fn remove(uuid: &str) -> Result<(), String> {
    on_one("delete", uuid, QUICK * 2)
}

pub fn set_automatic(uuid: &str, on: bool) -> Result<(), String> {
    if !valid_uuid(uuid) {
        return Err("This connection cannot be used.".into());
    }
    let value = if on { "yes" } else { "no" };
    nmcli(
        &[
            "connection",
            "modify",
            "uuid",
            uuid,
            "connection.autoconnect",
            value,
        ],
        QUICK * 4,
    )
    .map(drop)
}

/// `wireguard` or `openvpn`, from the file's own words.
fn kind_of(name: &str, text: &str) -> Option<&'static str> {
    let has_line = |wanted: &str| text.lines().any(|line| line.trim() == wanted);
    if has_line("[Interface]") {
        Some("wireguard")
    } else if name.ends_with(".ovpn")
        || text
            .lines()
            .any(|line| line.trim_start().starts_with("remote "))
    {
        Some("openvpn")
    } else {
        None
    }
}

/// The identifier in "Connection 'x' (uuid) successfully added."
fn added_uuid(printed: &str) -> Option<&str> {
    let line = printed
        .lines()
        .find(|line| line.contains("successfully added"))?;
    let uuid = line.rsplit_once('(')?.1.split_once(')')?.0;
    valid_uuid(uuid).then_some(uuid)
}

/// Asks for a file and adds it. `Ok(false)` when the person cancels.
pub fn import() -> Result<bool, String> {
    let Some(path) = control::pick_file(
        "Add a VPN",
        "VPN settings (WireGuard or OpenVPN)",
        &["*.conf", "*.ovpn"],
    )?
    else {
        return Ok(false);
    };
    add(&path)?;
    Ok(true)
}

fn add(path: &Path) -> Result<(), String> {
    let unreadable = || "This file could not be read.".to_owned();
    let size = std::fs::metadata(path).map_err(|_| unreadable())?.len();
    let text = (size < 1_000_000)
        .then(|| std::fs::read_to_string(path).ok())
        .flatten()
        .ok_or_else(unreadable)?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(unreadable)?;
    let kind = kind_of(name, &text).ok_or("This is not a WireGuard or OpenVPN file.")?;
    if kind == "openvpn" && !Path::new(OPENVPN_PLUGIN).exists() {
        return Err(
            "OpenVPN files need an extra piece of software, the OpenVPN plugin for the network service."
                .into(),
        );
    }
    let path = path.to_str().ok_or_else(unreadable)?;
    let printed = nmcli(
        &["connection", "import", "type", kind, "file", path],
        QUICK * 4,
    )?;
    // Adding a file must not send all traffic somewhere new. WireGuard would
    // connect right away and on every start.
    if kind == "wireguard"
        && let Some(uuid) = added_uuid(&printed)
    {
        keep_off(set_automatic(uuid, false), || disconnect(uuid))?;
    }
    Ok(())
}

/// Disconnects also when the connection could not be kept from starting itself.
fn keep_off(
    automatic: Result<(), String>,
    disconnect: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    // It is not an error when it had not connected yet.
    let _ = disconnect();
    automatic
}

const PROXY: &str = "org.gnome.system.proxy";
const HTTP: &str = "org.gnome.system.proxy.http";
const HTTPS: &str = "org.gnome.system.proxy.https";
const SOCKS: &str = "org.gnome.system.proxy.socks";
/// In the order of `Proxy::servers`.
const SERVERS: [&str; 3] = [HTTP, HTTPS, SOCKS];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    None,
    Manual,
    Automatic,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Server {
    pub host: String,
    /// As typed.
    pub port: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Proxy {
    pub mode: Mode,
    /// HTTP, HTTPS and SOCKS.
    pub servers: [Server; 3],
    /// Comma separated, as typed.
    pub exceptions: String,
    pub address: String,
}

/// `None` when this desktop has no proxy settings.
pub fn proxy() -> Option<Result<Proxy, String>> {
    if !control::has_key(PROXY, "mode") {
        return None;
    }
    Some(read_proxy())
}

fn read_proxy() -> Result<Proxy, String> {
    let read = |schema, key| {
        control::get(schema, key).map_err(|_| "The proxy settings could not be read.".to_owned())
    };
    let mut servers: [Server; 3] = Default::default();
    for (server, schema) in servers.iter_mut().zip(SERVERS) {
        server.host = read(schema, "host")?;
        let port = read(schema, "port")?;
        server.port = if port == "0" { String::new() } else { port };
    }
    Ok(Proxy {
        mode: match read(PROXY, "mode")?.as_str() {
            "manual" => Mode::Manual,
            "auto" => Mode::Automatic,
            _ => Mode::None,
        },
        servers,
        exceptions: control::strings(&read(PROXY, "ignore-hosts")?).join(", "),
        address: read(PROXY, "autoconfig-url")?,
    })
}

fn valid_host(host: &str) -> bool {
    !host.starts_with('-')
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_alphanumeric() || ".-_:[]".contains(c))
}

fn valid_exception(entry: &str) -> bool {
    !entry.is_empty()
        && entry
            .chars()
            .all(|c| c.is_alphanumeric() || ".-_:[]*/".contains(c))
}

fn valid_address(address: &str) -> bool {
    address.is_empty()
        || ["http://", "https://", "file://"].iter().any(|start| {
            address
                .strip_prefix(start)
                .is_some_and(|rest| !rest.is_empty())
        }) && !address
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "'\"\\".contains(c))
}

fn exceptions(typed: &str) -> impl Iterator<Item = &str> {
    typed
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
}

/// Why these settings cannot be saved. Only what the chosen mode uses counts.
pub fn check(proxy: &Proxy) -> Result<(), &'static str> {
    match proxy.mode {
        Mode::None => {}
        Mode::Automatic => {
            if !valid_address(&proxy.address) {
                return Err("The address must start with http://, https:// or file://.");
            }
        }
        Mode::Manual => {
            for server in &proxy.servers {
                let (host, port) = (server.host.trim(), server.port.trim());
                if !valid_host(host) {
                    return Err("A server is a name or number without spaces or slashes.");
                }
                if !host.is_empty() && !port.parse::<u16>().is_ok_and(|p| p > 0) {
                    return Err("Each server needs a port from 1 to 65535.");
                }
            }
            if proxy.servers.iter().all(|s| s.host.trim().is_empty()) {
                return Err("Enter at least one server.");
            }
            if !exceptions(&proxy.exceptions).all(valid_exception) {
                return Err("Separate the exceptions with commas.");
            }
        }
    }
    Ok(())
}

/// Every write for these settings, the mode last so a half written setup is
/// never in use.
fn writes(proxy: &Proxy) -> Vec<(&'static str, &'static str, String)> {
    let mut writes = Vec::new();
    match proxy.mode {
        Mode::None => {}
        Mode::Automatic => writes.push((PROXY, "autoconfig-url", proxy.address.clone())),
        Mode::Manual => {
            for (server, schema) in proxy.servers.iter().zip(SERVERS) {
                let host = server.host.trim();
                let port = match server.port.trim() {
                    port if !host.is_empty() => port,
                    _ => "0",
                };
                writes.push((schema, "host", host.to_owned()));
                writes.push((schema, "port", port.to_owned()));
            }
            let list: Vec<_> = exceptions(&proxy.exceptions)
                .map(|entry| format!("'{entry}'"))
                .collect();
            writes.push((PROXY, "ignore-hosts", format!("[{}]", list.join(", "))));
        }
    }
    let mode = match proxy.mode {
        Mode::None => "none",
        Mode::Manual => "manual",
        Mode::Automatic => "auto",
    };
    writes.push((PROXY, "mode", mode.to_owned()));
    writes
}

/// Whether these settings put a proxy in use where there was none.
fn turns_on(before: &str, proxy: &Proxy) -> bool {
    before == "none" && proxy.mode != Mode::None
}

pub fn save_proxy(proxy: &Proxy) -> Result<(), String> {
    check(proxy)?;
    let unreadable = |_| "The proxy settings could not be read.".to_owned();
    let mut before = Vec::new();
    if turns_on(&control::get(PROXY, "mode").map_err(unreadable)?, proxy) {
        for (schema, key, _) in writes(proxy) {
            before.push((schema, key, control::get(schema, key).map_err(unreadable)?));
        }
        // The mode goes back first, so a half restored proxy is never in use.
        before.reverse();
    }
    for (schema, key, value) in writes(proxy) {
        control::set(schema, key, &value)
            .map_err(|_| "The proxy settings could not be saved.".to_owned())?;
    }
    if !before.is_empty() {
        keep::start(Undo::new(
            "proxy",
            "The old proxy settings could not be put back.",
            move || {
                before
                    .iter()
                    .try_for_each(|(schema, key, value)| control::set(schema, key, value))
            },
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "12345678-1234-1234-1234-123456789abc";

    #[test]
    fn a_new_tunnel_is_closed_even_when_it_stays_automatic() {
        let mut closed = false;
        let result = keep_off(Err("cancelled".into()), || {
            closed = true;
            Ok(())
        });
        assert!(closed && result.is_err());
    }

    #[test]
    fn terse_lines_keep_colons_and_backslashes_in_names() {
        assert_eq!(columns(r"a:b\:c:d\\:"), ["a", "b:c", r"d\", ""]);
        assert_eq!(columns(""), [""]);
        let printed = format!(
            "{ID}:vpn:no:activated:Work\\: main\n{ID}:wireguard:yes::alpha\n{ID}:802-3-ethernet:yes:activated:Wired\nbad:vpn:no::x\n"
        );
        let found = parse_list(&printed);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "alpha");
        assert!(found[0].wireguard && found[0].automatic && found[0].link == Link::Off);
        assert_eq!(found[1].name, "Work: main");
        assert_eq!(found[1].link, Link::On);
    }

    #[test]
    fn files_are_told_apart_and_the_new_connection_found() {
        assert_eq!(
            kind_of("a.conf", "[Interface]\nPrivateKey=x"),
            Some("wireguard")
        );
        assert_eq!(
            kind_of("a.conf", "client\nremote host 1194"),
            Some("openvpn")
        );
        assert_eq!(kind_of("a.ovpn", ""), Some("openvpn"));
        assert_eq!(kind_of("a.conf", "hello"), None);
        let printed = format!("Connection 'wg (home)' ({ID}) successfully added.\n");
        assert_eq!(added_uuid(&printed), Some(ID));
        assert_eq!(added_uuid("Error"), None);
    }

    #[test]
    fn errors_are_put_in_plain_words() {
        let none =
            "Error: Connection activation failed: Secrets were required, but none were provided.";
        assert!(reason(none).starts_with("The password is missing"));
        assert!(reason("Error: nmcli is not installed.").starts_with("This system"));
        assert_eq!(reason("Error: odd thing\nmore"), "odd thing");
    }

    fn manual(host: &str, port: &str, exceptions: &str) -> Proxy {
        let mut proxy = Proxy {
            mode: Mode::Manual,
            exceptions: exceptions.into(),
            ..Proxy::default()
        };
        proxy.servers[0] = Server {
            host: host.into(),
            port: port.into(),
        };
        proxy
    }

    #[test]
    fn a_proxy_is_checked_before_it_is_saved() {
        assert!(
            check(&manual(
                "proxy.example",
                "8080",
                "localhost, *.local, 10.0.0.0/8"
            ))
            .is_ok()
        );
        for bad in [
            manual("", "", ""),
            manual("http://x", "80", ""),
            manual("x y", "80", ""),
            manual("x", "0", ""),
            manual("x", "99999", ""),
            manual("x", "80", "a b"),
            manual("x", "80", "'a'"),
        ] {
            assert!(check(&bad).is_err(), "{bad:?}");
        }
        let automatic = |address: &str| Proxy {
            mode: Mode::Automatic,
            address: address.into(),
            ..Proxy::default()
        };
        assert!(check(&automatic("https://example/proxy.pac")).is_ok());
        assert!(check(&automatic("")).is_ok());
        assert!(check(&automatic("example")).is_err());
        assert!(check(&automatic("http://a b")).is_err());
    }

    #[test]
    fn only_turning_a_proxy_on_is_risky() {
        let proxy = |mode| Proxy {
            mode,
            ..Default::default()
        };
        assert!(turns_on("none", &proxy(Mode::Manual)));
        assert!(turns_on("none", &proxy(Mode::Automatic)));
        assert!(!turns_on("manual", &proxy(Mode::Automatic)));
        assert!(!turns_on("auto", &proxy(Mode::None)));
    }

    #[test]
    fn the_mode_is_written_last() {
        let writes = writes(&manual(" proxy ", "8080", "a,b"));
        assert_eq!(writes.first().unwrap().2, "proxy");
        assert_eq!(writes[writes.len() - 2].2, "['a', 'b']");
        assert_eq!(
            writes.last().unwrap(),
            &(PROXY, "mode", "manual".to_owned())
        );
        // Servers left empty are cleared.
        assert!(writes.contains(&(SOCKS, "port", "0".to_owned())));
        assert_eq!(super::writes(&Proxy::default()).len(), 1);
        assert_eq!(control::strings("['a', 'b']"), ["a", "b"]);
    }
}
