//! Network, sound and battery state, read away from the screen.
use super::*;
/// How far the network reaches.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Reach {
    Online,
    Local,
    Limited,
    Offline,
    #[default]
    Unknown,
}

impl Reach {
    fn label(self) -> &'static str {
        match self {
            Self::Online => "Internet connected",
            Self::Local => "Local network only",
            Self::Limited => "Limited internet access",
            Self::Offline => "Offline",
            Self::Unknown => "Status unavailable",
        }
    }
}

/// What the connection goes over, where the system tells.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Link {
    #[default]
    Other,
    // Windows says only how far its network reaches.
    #[cfg_attr(windows, allow(dead_code))]
    Cable,
    /// Signal from one to three arcs.
    #[cfg_attr(windows, allow(dead_code))]
    Wifi(u8),
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Network {
    pub(crate) reach: Reach,
    pub(crate) link: Link,
    pub(crate) vpn: bool,
}

impl From<Reach> for Network {
    fn from(reach: Reach) -> Self {
        Self {
            reach,
            ..Self::default()
        }
    }
}

impl Network {
    pub(crate) fn label(self) -> String {
        let link = match self.link {
            Link::Other => "",
            Link::Cable => "Cable, ",
            Link::Wifi(1) => "Wi-Fi with a weak signal, ",
            Link::Wifi(2) => "Wi-Fi with a fair signal, ",
            Link::Wifi(_) => "Wi-Fi with a good signal, ",
        };
        let vpn = if self.vpn { ", VPN on" } else { "" };
        format!("{link}{}{vpn}", self.reach.label())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Audio {
    pub(super) volume: u8,
    pub(super) muted: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BatteryPower {
    Charging,
    PluggedIn,
    OnBattery,
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Battery {
    pub(super) percent: Option<u8>,
    pub(super) power: BatteryPower,
    /// Until empty, or until full while it charges.
    pub(super) minutes: Option<u32>,
}

impl Battery {
    /// One short text for all batteries together.
    pub(super) fn text(self, wanted: BatteryText) -> Option<String> {
        let percent = || self.percent.map(|percent| format!("{percent}%"));
        match wanted {
            BatteryText::None => None,
            BatteryText::Percent => percent(),
            // A full battery, or one just unplugged, has no time.
            BatteryText::TimeLeft => self
                .minutes
                .map(|minutes| format!("{}:{:02}", minutes / 60, minutes % 60))
                .or_else(percent),
        }
    }

    pub(super) fn detail(self) -> String {
        let level = self.percent.map_or_else(
            || "Level unavailable".to_owned(),
            |value| format!("{value}%"),
        );
        let power = match self.power {
            BatteryPower::Charging => "Charging",
            BatteryPower::PluggedIn => "Plugged in",
            BatteryPower::OnBattery => "On battery",
            BatteryPower::Unknown => "Power source unavailable",
        };
        format!("{level} · {power}")
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Status {
    pub(super) network: Network,
    pub(super) audio: Option<Audio>,
    pub(super) battery: Option<Battery>,
}

impl Status {
    pub(super) fn hover_label(self) -> String {
        let network = self.network.label();
        let audio = match self.audio {
            Some(Audio {
                volume,
                muted: true,
            }) => format!("Muted ({volume}%)"),
            Some(Audio {
                volume,
                muted: false,
            }) => format!("{volume}%"),
            None => "Unavailable".to_owned(),
        };
        if let Some(battery) = self.battery {
            format!(
                "Network: {network}\nVolume: {audio}\nBattery: {}",
                battery.detail()
            )
        } else {
            format!("Network: {network}\nVolume: {audio}")
        }
    }
}

#[derive(Default)]
pub(super) struct AudioChanges {
    pub(super) volume: Option<u8>,
    pub(super) mute: Option<bool>,
}

#[derive(Default)]
pub(super) struct SharedStatus {
    pub(super) status: Status,
    pub(super) pending: AudioChanges,
}

impl SharedStatus {
    pub(super) fn update_volume(&mut self, change: impl FnOnce(u8) -> u8) -> Option<(Audio, bool)> {
        let audio = self.status.audio.as_mut()?;
        let volume = change(audio.volume);
        let changed = volume != audio.volume;
        if changed {
            audio.volume = volume;
            self.pending.volume = Some(volume);
        }
        Some((*audio, changed))
    }

    pub(super) fn publish(&mut self, mut status: Status) -> bool {
        if self.pending.volume.is_some() || self.pending.mute.is_some() {
            status.audio = status.audio.or(self.status.audio);
            if let Some(audio) = &mut status.audio {
                audio.volume = self.pending.volume.unwrap_or(audio.volume);
                audio.muted = self.pending.mute.unwrap_or(audio.muted);
            }
        }
        mem::replace(&mut self.status, status) != status
    }
}

pub(super) struct StatusWorker {
    shared: Arc<Mutex<SharedStatus>>,
    wake: SyncSender<()>,
}

impl StatusWorker {
    pub(super) fn start(ctx: Context) -> Self {
        let shared = Arc::new(Mutex::new(SharedStatus::default()));
        let thread_state = shared.clone();
        let (wake, requests) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mixer = native::Speakers::open();
            loop {
                let pending = mem::take(&mut thread_state.lock().unwrap().pending);
                let audio = mixer.sync(pending);
                let status = Status {
                    network: native::network(),
                    audio,
                    battery: native::battery(),
                };
                let changed = thread_state.lock().unwrap().publish(status);
                if changed {
                    ctx.request_repaint();
                }
                if requests.recv_timeout(Duration::from_millis(850))
                    == Err(RecvTimeoutError::Disconnected)
                {
                    break;
                }
            }
        });
        Self { shared, wake }
    }

    pub(super) fn snapshot(&self) -> Status {
        self.shared.lock().unwrap().status
    }

    pub(super) fn update_volume(&self, change: impl FnOnce(u8) -> u8) -> Option<Audio> {
        let (audio, changed) = self.shared.lock().unwrap().update_volume(change)?;
        if changed {
            let _ = self.wake.try_send(());
        }
        Some(audio)
    }

    pub(super) fn set_mute(&self, mute: bool) {
        let mut shared = self.shared.lock().unwrap();
        if let Some(audio) = &mut shared.status.audio {
            audio.muted = mute;
            shared.pending.mute = Some(mute);
            let _ = self.wake.try_send(());
        }
    }
}
