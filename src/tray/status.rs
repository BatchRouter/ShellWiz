//! Network, sound and battery state, read away from the screen.
use super::*;
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Network {
    Online,
    Local,
    Limited,
    Offline,
    #[default]
    Unknown,
}

impl Network {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Online => "Internet connected",
            Self::Local => "Local network only",
            Self::Limited => "Limited internet access",
            Self::Offline => "Offline",
            Self::Unknown => "Status unavailable",
        }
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
}

impl Battery {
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
