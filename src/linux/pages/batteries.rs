//! Every battery UPower knows, and the charge limit of the kernel.
use crate::control::{self, Properties};
use std::{
    fs,
    path::{Path, PathBuf},
};
use zbus::zvariant::OwnedObjectPath;

const SERVICE: &str = "org.freedesktop.UPower";
const SUPPLIES: &str = "/sys/class/power_supply";
const END: &str = "charge_control_end_threshold";
/// Limits people choose, highest first.
pub const LIMITS: &[u8] = &[100, 90, 80, 70, 60];

/// Sets the limit now, and with a rule for every later start of the computer.
/// The start of charging must stay below its end at every moment. `$2` is
/// empty except in tests.
const SET_LIMIT: &str = r#"
limit=$1
rule=$2/etc/udev/rules.d/90-battery-charge-limit.rules
start=$((limit - 5))
[ "$limit" -lt 100 ] || start=0
changed=
for battery in "$2"/sys/class/power_supply/BAT*; do
    [ -e "$battery/charge_control_end_threshold" ] || continue
    from=$battery/charge_control_start_threshold
    [ ! -e "$from" ] || echo 0 > "$from" || exit 1
    echo "$limit" > "$battery/charge_control_end_threshold" || exit 1
    [ ! -e "$from" ] || echo "$start" > "$from" || exit 1
    changed=1
done
[ -n "$changed" ] || { echo "This battery has no charge limit." >&2; exit 1; }
if [ "$limit" -lt 100 ]; then
    match='SUBSYSTEM=="power_supply", KERNEL=="BAT*"'
    {
        echo "$match, ATTR{charge_control_start_threshold}=\"$start\""
        echo "$match, ATTR{charge_control_end_threshold}=\"$limit\""
    } > "$rule.new" && chmod 644 "$rule.new" && mv "$rule.new" "$rule"
else
    rm -f "$rule"
fi
"#;

#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    pub name: String,
    pub percent: f32,
    /// Whether it is charging, and for how long it lasts.
    pub state: String,
    /// What is left of the capacity it had when it was new.
    pub health: Option<u8>,
    pub cycles: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub batteries: Vec<Battery>,
    /// Where charging stops, on computers that can stop it.
    pub limit: Option<u8>,
    /// The taskbar panel names the busy apps here.
    pub busy: Vec<(String, u8)>,
}

pub fn read() -> Status {
    Status {
        busy: Vec::new(),
        batteries: devices().map(|all| named(&all)).unwrap_or_default(),
        limit: limit(Path::new(SUPPLIES)),
    }
}

fn devices() -> zbus::Result<Vec<Properties>> {
    let bus = control::system_bus()?;
    let paths: Vec<OwnedObjectPath> = bus
        .call_method(
            Some(SERVICE),
            "/org/freedesktop/UPower",
            Some(SERVICE),
            "EnumerateDevices",
            &(),
        )?
        .body()
        .deserialize()?;
    // One that was just unplugged is no reason to hide the others.
    Ok(paths
        .iter()
        .filter_map(|path| {
            control::properties(&bus, SERVICE, path, "org.freedesktop.UPower.Device").ok()
        })
        .collect())
}

fn number<T: TryFrom<zbus::zvariant::OwnedValue>>(device: &Properties, name: &str) -> Option<T> {
    T::try_from(device.get(name)?.try_clone().ok()?).ok()
}

fn named(devices: &[Properties]) -> Vec<Battery> {
    let kind = |device: &Properties| number::<u32>(device, "Type");
    let own = devices.iter().filter(|device| kind(device) == Some(2));
    let several = own.clone().count() > 1;
    let mut count = 0;
    devices
        .iter()
        .filter(|device| number(device, "IsPresent") != Some(false))
        .filter_map(|device| {
            let name = match kind(device)? {
                2 => {
                    count += 1;
                    if several {
                        format!("Battery {count}")
                    } else {
                        "Battery".to_owned()
                    }
                }
                // A plug has no charge.
                1 => return None,
                other => {
                    let model: String = number(device, "Model").unwrap_or_default();
                    if model.trim().is_empty() {
                        thing(other).to_owned()
                    } else {
                        model.trim().to_owned()
                    }
                }
            };
            Some(Battery {
                name,
                percent: number::<f64>(device, "Percentage")?.clamp(0., 100.) as f32,
                state: state(device),
                health: number::<f64>(device, "Capacity")
                    .filter(|&health| health > 0. && kind(device) == Some(2))
                    .map(|health| health.min(100.).round() as u8),
                cycles: number::<i32>(device, "ChargeCycles")
                    .and_then(|cycles| u32::try_from(cycles).ok())
                    .filter(|&cycles| cycles > 0),
            })
        })
        .collect()
}

fn thing(kind: u32) -> &'static str {
    match kind {
        3 => "Backup power",
        5 => "Mouse",
        6 => "Keyboard",
        8 => "Phone",
        10 => "Tablet",
        12 => "Game controller",
        13 => "Pen",
        14 => "Touchpad",
        17 => "Headset",
        18 => "Speakers",
        19 => "Headphones",
        _ => "Device",
    }
}

fn state(device: &Properties) -> String {
    let time = |name, end: &str| {
        number::<i64>(device, name)
            .filter(|&seconds| seconds >= 60)
            .map(|seconds| format!(", {} {end}", duration(seconds)))
            .unwrap_or_default()
    };
    match number::<u32>(device, "State") {
        Some(1) => format!("Charging{}", time("TimeToFull", "until full")),
        Some(2) => format!("In use{}", time("TimeToEmpty", "left")),
        Some(3) => "Empty".to_owned(),
        Some(4) => "Full".to_owned(),
        Some(5 | 6) => "Plugged in, not charging".to_owned(),
        _ => String::new(),
    }
}

fn duration(seconds: i64) -> String {
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// The lowest limit of all batteries. The kernel says 0 for none.
fn limit(supplies: &Path) -> Option<u8> {
    let files = fs::read_dir(supplies).ok()?.flatten().filter(|entry| {
        entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with("BAT"))
    });
    let limits = files.map(|entry| entry.path().join(END));
    limits
        .filter_map(|file: PathBuf| {
            let limit = fs::read_to_string(file).ok()?.trim().parse::<u8>().ok()?;
            Some(if limit == 0 { 100 } else { limit.min(100) })
        })
        .min()
}

pub fn set_limit(limit: u8) -> Result<(), String> {
    let limit = limit.to_string();
    control::run_as_admin("/bin/sh", &["-c", SET_LIMIT, "charge-limit", &limit, ""]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use zbus::zvariant::Value;

    fn device(values: Vec<(&str, Value<'static>)>) -> Properties {
        values
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.try_into().unwrap()))
            .collect()
    }

    #[test]
    fn batteries_say_how_long_they_last_and_how_worn_they_are() {
        let plug = device(vec![("Type", 1u32.into()), ("Percentage", 0f64.into())]);
        let first = device(vec![
            ("Type", 2u32.into()),
            ("IsPresent", true.into()),
            ("Percentage", 63.4f64.into()),
            ("State", 2u32.into()),
            ("TimeToEmpty", 5460i64.into()),
            ("Capacity", 79.6f64.into()),
            ("ChargeCycles", 162i32.into()),
        ]);
        let mouse = device(vec![
            ("Type", 5u32.into()),
            ("Percentage", 40f64.into()),
            ("Model", "".into()),
            ("State", 0u32.into()),
            ("ChargeCycles", (-1i32).into()),
        ]);
        let gone = device(vec![
            ("Type", 2u32.into()),
            ("IsPresent", false.into()),
            ("Percentage", 0f64.into()),
        ]);
        let one = named(&[plug, first.clone(), mouse]);
        assert_eq!(one.len(), 2);
        assert_eq!(one[0].name, "Battery");
        assert_eq!(one[0].state, "In use, 1 h 31 min left");
        assert_eq!((one[0].health, one[0].cycles), (Some(80), Some(162)));
        assert_eq!(one[1].name, "Mouse");
        assert_eq!((one[1].health, one[1].cycles), (None, None));
        assert_eq!(one[1].state, "");
        let two = named(&[first.clone(), gone, first]);
        let names: Vec<_> = two.iter().map(|battery| battery.name.as_str()).collect();
        assert_eq!(names, ["Battery 1", "Battery 2"]);
    }

    #[test]
    fn the_limit_is_set_for_now_and_for_the_next_start() {
        let root = std::env::temp_dir().join(format!("charge-limit-{}", std::process::id()));
        let supplies = root.join("sys/class/power_supply");
        let rules = root.join("etc/udev/rules.d");
        for battery in ["BAT0", "BAT1"] {
            fs::create_dir_all(supplies.join(battery)).unwrap();
            fs::write(supplies.join(battery).join(END), "0\n").unwrap();
        }
        let start = supplies.join("BAT0/charge_control_start_threshold");
        fs::write(&start, "0\n").unwrap();
        fs::create_dir_all(&rules).unwrap();
        assert_eq!(limit(&supplies), Some(100));

        let set = |limit: &str| {
            let root = root.to_str().unwrap();
            let arguments = ["-c", SET_LIMIT, "charge-limit", limit, root];
            control::run("/bin/sh", &arguments, Duration::from_secs(5))
        };
        set("80").unwrap();
        assert_eq!(limit(&supplies), Some(80));
        assert_eq!(fs::read_to_string(&start).unwrap(), "75\n");
        let rule = rules.join("90-battery-charge-limit.rules");
        assert_eq!(
            fs::read_to_string(&rule).unwrap(),
            "SUBSYSTEM==\"power_supply\", KERNEL==\"BAT*\", ATTR{charge_control_start_threshold}=\"75\"\n\
             SUBSYSTEM==\"power_supply\", KERNEL==\"BAT*\", ATTR{charge_control_end_threshold}=\"80\"\n"
        );
        set("100").unwrap();
        assert_eq!(limit(&supplies), Some(100));
        assert_eq!(fs::read_to_string(&start).unwrap(), "0\n");
        assert!(!rule.exists());
        fs::remove_dir_all(&supplies).unwrap();
        assert!(set("80").unwrap_err().contains("no charge limit"));
        assert_eq!(limit(&supplies), None);
        fs::remove_dir_all(&root).unwrap();
    }
}
