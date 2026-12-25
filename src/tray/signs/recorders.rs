//! Listens to the service for sound and pictures, which tells by itself when a
//! program starts or stops recording. It is silent while nothing changes.
use crate::pages::permissions::shared::{Use, recording};
use serde_json::{Deserializer, Value as Json};
use std::collections::BTreeMap;
use std::io::{BufReader, Error, ErrorKind};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

static ON: AtomicBool = AtomicBool::new(false);
static LISTENER: Mutex<Option<Child>> = Mutex::new(None);

/// The programs, their streams and what they are linked to, as last told.
#[derive(Default)]
struct Known(BTreeMap<u64, Json>);

impl Known {
    /// Returns whether a stream or a link changed. Programs alone do not count:
    /// they come and go with every question that we ask the service ourselves.
    fn take(&mut self, news: Vec<Json>) -> bool {
        let mut changed = false;
        for object in news {
            let Some(id) = object["id"].as_u64() else {
                continue;
            };
            let gone = object["info"].is_null();
            // What is gone comes without its kind.
            let old = self.0.remove(&id);
            let kind = if gone { old.as_ref() } else { Some(&object) };
            let kind = kind.and_then(|object| object["type"].as_str());
            let kind = kind.and_then(|kind| kind.rsplit(':').next());
            let stream = matches!(kind, Some("Node" | "Link"));
            changed |= stream;
            if !gone && (stream || kind == Some("Client")) {
                self.0.insert(id, object);
            }
        }
        changed
    }

    fn uses(&self) -> Vec<Use> {
        recording(&self.0.values().collect::<Vec<_>>())
    }
}

fn listener() -> MutexGuard<'static, Option<Child>> {
    LISTENER.lock().unwrap_or_else(|e| e.into_inner())
}

fn stop() {
    if let Some(mut child) = listener().take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn start() -> std::io::Result<Child> {
    let mut command = Command::new("pw-dump");
    command
        .args(["--monitor", "--no-colors"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let parent = std::process::id();
    // SAFETY: prctl and getppid are async-signal-safe. The signal follows the
    // thread that starts it, which lives as long as the app.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0
                || libc::getppid() as u32 != parent
            {
                return Err(Error::other("ShellWiz is gone"));
            }
            Ok(())
        });
    }
    command.spawn()
}

/// Tells who records until the service or the listener ends.
fn listen(tell: &impl Fn(Vec<Use>)) -> std::io::Result<()> {
    let mut child = start()?;
    let output = child.stdout.take();
    *listener() = Some(child);
    // It may have been switched off meanwhile, with nothing there to stop.
    if ON.load(Ordering::SeqCst)
        && let Some(output) = output
    {
        let mut known = Known::default();
        let news = Deserializer::from_reader(BufReader::new(output)).into_iter::<Vec<Json>>();
        for news in news.map_while(Result::ok) {
            if known.take(news) && ON.load(Ordering::SeqCst) {
                tell(known.uses());
            }
        }
    }
    stop();
    tell(Vec::new());
    Ok(())
}

fn run(tell: impl Fn(Vec<Use>)) {
    let mut pause = Duration::from_secs(1);
    loop {
        if !ON.load(Ordering::SeqCst) {
            thread::park();
            continue;
        }
        let started = Instant::now();
        let ended = listen(&tell);
        if ended.is_err_and(|error| error.kind() == ErrorKind::NotFound) {
            // Nothing here can tell. It is tried again when switched on again.
            thread::park();
        }
        if started.elapsed() > Duration::from_secs(30) {
            pause = Duration::from_secs(1);
        }
        // Switching it on again does not have to wait.
        thread::park_timeout(pause);
        pause = (pause * 2).min(Duration::from_secs(60));
    }
}

/// Starts or stops listening. `make` gives what is told, and is only asked for
/// it the first time.
pub fn follow<F>(on: bool, make: impl FnOnce() -> F)
where
    F: Fn(Vec<Use>) + Send + 'static,
{
    static THREAD: OnceLock<Thread> = OnceLock::new();
    if ON.swap(on, Ordering::SeqCst) == on {
        return;
    }
    if on {
        let start = || {
            let tell = make();
            thread::spawn(move || run(tell)).thread().clone()
        };
        THREAD.get_or_init(start).unpark();
    } else {
        stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::permissions::shared::Kind;
    use serde_json::json;

    fn node(id: u64, class: &str, state: &str) -> Json {
        let props = json!({"media.class": class, "application.name": "Chat"});
        json!({"id": id, "type": "PipeWire:Interface:Node",
            "info": {"state": state, "props": props}})
    }

    fn link(id: u64) -> Json {
        json!({"id": id, "type": "PipeWire:Interface:Link",
            "info": {"output-node-id": 1, "input-node-id": 2}})
    }

    fn gone(id: u64) -> Json {
        json!({"id": id, "info": null})
    }

    #[test]
    fn it_follows_a_program_that_starts_and_stops_recording() {
        let mut known = Known::default();
        assert!(known.take(vec![node(1, "Audio/Source", "suspended")]));
        assert!(known.uses().is_empty());
        let stream = node(2, "Stream/Input/Audio", "running");
        assert!(known.take(vec![stream, link(3)]));
        let uses = known.uses();
        assert_eq!((uses.len(), uses[0].kind), (1, Kind::Microphone));
        assert_eq!(uses[0].name, "Chat");
        assert!(known.take(vec![node(2, "Stream/Input/Audio", "idle")]));
        assert!(known.uses().is_empty());
        assert!(known.take(vec![node(2, "Stream/Input/Audio", "running")]));
        assert!(known.take(vec![gone(3)]));
        assert!(known.uses().is_empty());
    }

    #[test]
    fn our_own_questions_do_not_wake_it() {
        let mut known = Known::default();
        let client = json!({"id": 9, "type": "PipeWire:Interface:Client", "info": {"props": {}}});
        assert!(!known.take(vec![client]));
        assert!(!known.take(vec![gone(9)]));
        assert!(!known.take(vec![gone(40)]));
        assert!(known.0.is_empty());
    }

    #[test]
    fn changes_are_read_one_after_the_other() {
        let text = "[{\"id\":1}]\n[\n{\"id\":2}, {\"id\":3}]\n[{\"id\":";
        let news = Deserializer::from_reader(text.as_bytes()).into_iter::<Vec<Json>>();
        let sizes: Vec<_> = news.map_while(Result::ok).map(|news| news.len()).collect();
        assert_eq!(sizes, [1, 2]);
    }
}
