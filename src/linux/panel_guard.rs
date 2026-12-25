//! Borrows the place of Cinnamon's bottom panel while ShellWiz runs.
//!
//! Cinnamon draws its panels above every window, so it would cover the
//! taskbar. It can hide them for a while without touching a saved setting. A
//! small separate process does that and brings them back when ShellWiz ends,
//! even after a crash. Restarting Cinnamon brings them back as well.
use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    time::Duration,
};
use zbus::blocking::{Proxy, connection::Builder};

pub const OPTION: &str = "--panel-guard";
/// Cinnamon shows its panels again after its overview or a change of displays.
const REPEAT: Duration = Duration::from_secs(2);
/// ShellWiz waits for this process when it closes, so a Cinnamon that hangs
/// must not hold it. Cinnamon still does what it was asked when it is back.
const LIMIT: Duration = Duration::from_secs(5);
/// Hides the bottom panels and frees the Super key of their menu.
const HOLD: &str = "\
for (const panel of Main.panelManager.panels)
    if (panel && panel.panelPosition === 1 && !panel._disabled) panel.disable();
for (const menu of AppletManager.getRunningInstancesForUuid('menu@cinnamon.org'))
    if (menu.panel && menu.panel.panelPosition === 1)
        Main.keybindingManager.removeXletHotKey(menu, 'overlay-key');
true";
const RELEASE: &str = "\
for (const panel of Main.panelManager.panels)
    if (panel && panel.panelPosition === 1 && panel._disabled) panel.enable();
for (const menu of AppletManager.getRunningInstancesForUuid('menu@cinnamon.org'))
    if (menu.panel && menu.panel.panelPosition === 1) menu._updateKeybinding();
true";

/// The guard sees the end of its input when this process is gone.
pub struct Guard(Child);

impl Guard {
    pub fn start() -> std::io::Result<Self> {
        Command::new(std::env::current_exe()?)
            .arg(OPTION)
            .stdin(Stdio::piped())
            .spawn()
            .map(Self)
    }

    /// There is no Cinnamon panel to borrow from, or it does not answer.
    pub fn gone(&mut self) -> bool {
        !matches!(self.0.try_wait(), Ok(None))
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

/// The guard process.
pub fn run() -> Result<(), String> {
    // Ctrl+C or a stopped service reaches this process as well. It has to
    // outlive ShellWiz to bring the panels back.
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        unsafe { libc::signal(signal, libc::SIG_IGN) };
    }
    let cinnamon = Builder::session()
        .and_then(|bus| connect(bus, LIMIT))
        .map_err(|error| format!("Cinnamon: {error}"))?;
    let evaluate = |script: &str| match cinnamon.call::<_, _, (bool, String)>("Eval", &script) {
        Ok((true, _)) => Ok(()),
        Ok((false, reason)) => Err(format!("Cinnamon refused: {reason}")),
        Err(error) => Err(format!("Cinnamon: {error}")),
    };
    let (sender, ended) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        drop(sender);
    });
    let result = hold(evaluate, &ended, REPEAT);
    evaluate(RELEASE).and(result)
}

fn connect(bus: Builder<'_>, limit: Duration) -> zbus::Result<Proxy<'static>> {
    let bus = bus.method_timeout(limit).build()?;
    Proxy::new(&bus, "org.Cinnamon", "/org/Cinnamon", "org.Cinnamon")
}

/// Keeps the panels hidden until `ended` closes. Fails only when the first try
/// does, because then there is no Cinnamon to borrow from.
fn hold(
    evaluate: impl Fn(&str) -> Result<(), String>,
    ended: &Receiver<()>,
    every: Duration,
) -> Result<(), String> {
    evaluate(HOLD)?;
    while ended.recv_timeout(every) == Err(RecvTimeoutError::Timeout) {
        // A restarting Cinnamon is away for a moment and then shows its panels.
        let _ = evaluate(HOLD);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[test]
    fn a_restarting_cinnamon_is_waited_for() {
        let (sender, ended) = mpsc::channel::<()>();
        let sender = RefCell::new(Some(sender));
        let calls = Cell::new(0);
        let evaluate = |_: &str| {
            calls.set(calls.get() + 1);
            if calls.get() == 4 {
                sender.take();
            }
            match calls.get() {
                2 | 3 => Err("Cinnamon is gone".to_owned()),
                _ => Ok(()),
            }
        };
        assert_eq!(hold(evaluate, &ended, Duration::from_millis(1)), Ok(()));
        assert_eq!(calls.get(), 4);
    }

    #[test]
    fn a_cinnamon_that_hangs_is_given_up() {
        use std::io::{BufRead, BufReader};
        let daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn();
        // There may be no dbus-daemon to make a private bus with.
        let Ok(mut daemon) = daemon else { return };
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let bus = || Builder::address(address.trim()).unwrap();
        // It has the name, and never answers a call.
        let hung = bus().build().unwrap();
        hung.request_name("org.Cinnamon").unwrap();
        let cinnamon = connect(bus(), Duration::from_millis(200)).unwrap();
        let (sender, answer) = mpsc::channel();
        std::thread::spawn(move || {
            sender.send(cinnamon.call::<_, _, (bool, String)>("Eval", &HOLD))
        });
        let answer = answer.recv_timeout(Duration::from_secs(5));
        daemon.kill().unwrap();
        daemon.wait().unwrap();
        assert!(answer.expect("still waiting").is_err());
    }

    #[test]
    fn a_desktop_without_cinnamon_ends_the_guard() {
        let (_sender, ended) = mpsc::channel::<()>();
        let none = |_: &str| Err("no Cinnamon".to_owned());
        assert!(hold(none, &ended, Duration::from_millis(1)).is_err());
    }
}
