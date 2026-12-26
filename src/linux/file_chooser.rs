//! Other apps ask the desktop portal for a file window, and the portal asks
//! us. The window is a program of its own. When no taskbar runs, the session
//! bus starts a stand-in that passes each call on to the window apps had
//! before.
use crate::portal_setup::{self, NAME};
use shellwiz::choose::{Answer, Choice, Filter, Mode, Request};
use std::{
    collections::HashMap,
    io::{Read, Write},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};
use zbus::{
    blocking::{Connection, MessageIterator, fdo::DBusProxy},
    fdo::{RequestNameFlags, RequestNameReply},
    message::{Message, Type},
    zvariant::{OwnedObjectPath, OwnedValue, Structure, Value},
};

const PATH: &str = "/org/freedesktop/portal/desktop";
const CHOOSER: &str = "org.freedesktop.impl.portal.FileChooser";
const HANDLE: &str = "org.freedesktop.impl.portal.Request";
/// More windows at once than this are a mistake or an attack.
const MOST: usize = 8;
/// The stand-in ends after this long without work.
const IDLE: Duration = Duration::from_secs(60);
const DONE: u32 = 0;
const CANCELLED: u32 = 1;
const FAILED: u32 = 2;

type Options = HashMap<String, OwnedValue>;
/// The handle, the app, its window, the title and the options.
type Args = (OwnedObjectPath, String, String, String, Options);
type Results = HashMap<&'static str, Value<'static>>;

enum Running {
    Starting,
    Window(Child),
    /// Passed on to the backend with this name.
    Old(String),
}

struct Call {
    /// Who asked, to close the window when they leave the bus.
    sender: String,
    running: Running,
}

type Calls = Arc<Mutex<HashMap<String, Call>>>;

fn lock(calls: &Calls) -> MutexGuard<'_, HashMap<String, Call>> {
    calls.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Serves other apps from the taskbar.
pub fn start() {
    let _ = std::thread::Builder::new()
        .name("file-window".into())
        .spawn(|| {
            keep_files();
            if let Err(error) = run(false) {
                crate::log(&format!("The open and save window for other apps: {error}"));
            }
        });
}

/// In our own session the switch is always on. Elsewhere only a moved program
/// has to be written into the stand-in's file again.
fn keep_files() {
    let Some(places) = portal_setup::places() else {
        return;
    };
    let kept = std::env::current_exe().and_then(|program| {
        if crate::session::own() && portal_setup::can(&places) {
            portal_setup::on(&places, &program)
        } else if portal_setup::is_on(&places) {
            portal_setup::stand_in(&places, &program)
        } else {
            Ok(())
        }
    });
    match kept {
        Ok(()) => reload(),
        Err(error) => crate::log(&format!("The open and save window for other apps: {error}")),
    }
}

/// The session bus has to read the file that starts the stand-in.
pub fn reload() {
    let told = Connection::session().and_then(|bus| Ok(DBusProxy::new(&bus)?.reload_config()?));
    if let Err(error) = told {
        crate::log(&format!(
            "The session bus does not read its files again: {error}"
        ));
    }
}

/// The stand-in, for when no taskbar runs.
pub fn old_window() -> Result<(), String> {
    run(true).map_err(|error| error.to_string())
}

fn run(stand_in: bool) -> zbus::Result<()> {
    let connection = Connection::session()?;
    // Listening before the name is taken, so that no call is lost.
    let messages = MessageIterator::from(&connection);
    let bus = DBusProxy::new(&connection)?;
    bus.add_match_rule(
        zbus::MatchRule::builder()
            .msg_type(Type::Signal)
            .sender("org.freedesktop.DBus")?
            .member("NameOwnerChanged")?
            .arg(2, "")?
            .build(),
    )?;
    let flags = if stand_in {
        RequestNameFlags::AllowReplacement | RequestNameFlags::DoNotQueue
    } else {
        // Takes the name from a stand-in.
        RequestNameFlags::ReplaceExisting.into()
    };
    let reply = connection.request_name_with_flags(NAME, flags)?;
    let calls = Calls::default();
    if stand_in {
        if reply != RequestNameReply::PrimaryOwner {
            return Ok(());
        }
        end_when_idle(calls.clone());
    }
    for message in messages.flatten() {
        match message.message_type() {
            Type::MethodCall => called(&connection, &calls, message, stand_in),
            Type::Signal => left(&connection, &calls, &message),
            _ => {}
        }
    }
    Ok(())
}

fn end_when_idle(calls: Calls) {
    std::thread::spawn(move || {
        let mut since = Instant::now();
        loop {
            std::thread::sleep(Duration::from_secs(1));
            if !lock(&calls).is_empty() {
                since = Instant::now();
            } else if since.elapsed() > IDLE {
                std::process::exit(0);
            }
        }
    });
}

/// Only the bus itself may say who has left.
fn left(connection: &Connection, calls: &Calls, message: &Message) {
    let header = message.header();
    if header
        .sender()
        .is_none_or(|from| from.as_str() != "org.freedesktop.DBus")
    {
        return;
    }
    let Ok((name, _, owner)) = message.body().deserialize::<(String, String, String)>() else {
        return;
    };
    if !owner.is_empty() {
        return;
    }
    let theirs: Vec<String> = lock(calls)
        .iter()
        .filter(|(_, call)| call.sender == name)
        .map(|(handle, _)| handle.clone())
        .collect();
    for handle in theirs {
        close(connection, calls, &handle);
    }
}

/// Ends the window of one call.
fn close(connection: &Connection, calls: &Calls, handle: &str) {
    let mut open = lock(calls);
    match open.get_mut(handle).map(|call| &mut call.running) {
        Some(Running::Window(child)) => drop(child.kill()),
        Some(Running::Old(backend)) => {
            let (connection, backend) = (connection.clone(), backend.clone());
            let handle = handle.to_owned();
            std::thread::spawn(move || {
                let _ = connection.call_method(
                    Some(backend.as_str()),
                    handle.as_str(),
                    Some(HANDLE),
                    "Close",
                    &(),
                );
            });
        }
        // Closed before there was a window.
        Some(Running::Starting) => drop(open.remove(handle)),
        None => {}
    }
}

fn called(connection: &Connection, calls: &Calls, message: Message, stand_in: bool) {
    let header = message.header();
    let interface = header.interface().map(|name| name.as_str());
    let member = header
        .member()
        .map(|name| name.as_str())
        .unwrap_or_default();
    let path = header.path().map(|path| path.as_str()).unwrap_or_default();
    let mode = match member {
        "OpenFile" => Some(Mode::Open),
        "SaveFile" => Some(Mode::Save),
        "SaveFiles" => Some(Mode::SaveInto),
        _ => None,
    };
    let answered = match (interface, mode) {
        (Some(CHOOSER), Some(mode)) if path == PATH => {
            let connection = connection.clone();
            let calls = calls.clone();
            let message = message.clone();
            std::thread::spawn(move || choose(&connection, &calls, &message, mode, stand_in));
            return;
        }
        (Some(HANDLE), _) if member == "Close" && lock(calls).contains_key(path) => {
            close(connection, calls, path);
            connection.reply(&header, &())
        }
        // The portal asks for properties when it starts. There are none.
        (Some("org.freedesktop.DBus.Properties"), _) if member == "GetAll" => {
            connection.reply(&header, &HashMap::<&str, Value<'_>>::new())
        }
        _ => connection.reply_error(&header, "org.freedesktop.DBus.Error.UnknownMethod", &member),
    };
    if let Err(error) = answered {
        crate::log(&format!("Answering the portal: {error}"));
    }
}

fn choose(connection: &Connection, calls: &Calls, message: &Message, mode: Mode, stand_in: bool) {
    let header = message.header();
    let Ok((handle, app, parent, title, options)) = message.body().deserialize::<Args>() else {
        let name = "org.freedesktop.DBus.Error.InvalidArgs";
        let _ = connection.reply_error(&header, name, &"");
        return;
    };
    let handle = handle.as_str().to_owned();
    let sender = header
        .sender()
        .map_or_else(String::new, ToString::to_string);
    let taken = {
        let mut calls = lock(calls);
        let taken = calls.len() >= MOST || calls.contains_key(&handle);
        if !taken {
            let running = Running::Starting;
            calls.insert(handle.clone(), Call { sender, running });
        }
        taken
    };
    if taken {
        let _ = connection.reply(&header, &(FAILED, Results::new()));
        return;
    }
    if !stand_in {
        let (request, filters) = request(mode, app, parent, title, options);
        match window(calls, &handle, &request) {
            Ok(answered) => {
                let (response, results) = response(answered, &filters);
                let _ = connection.reply(&header, &(response, results));
                lock(calls).remove(&handle);
                return;
            }
            Err(error) => crate::log(&format!("Starting the file window: {error}")),
        }
    }
    // No window of ours: the one from before gets the call as it came.
    old(connection, calls, &handle, message);
    lock(calls).remove(&handle);
}

/// Passes the call on and the answer back.
fn old(connection: &Connection, calls: &Calls, handle: &str, message: &Message) {
    let header = message.header();
    let backend = portal_setup::places().map(|places| portal_setup::old_backend(&places));
    let answered = backend
        .ok_or_else(|| zbus::Error::Failure("No home folder.".into()))
        .and_then(|backend| {
            match lock(calls).get_mut(handle) {
                Some(call) => call.running = Running::Old(backend.clone()),
                None => return Err(zbus::Error::Failure("Closed.".into())),
            }
            let body = message.body().deserialize::<Args>()?;
            let member = header.member().ok_or(zbus::Error::MissingField)?;
            connection.call_method(Some(backend.as_str()), PATH, Some(CHOOSER), member, &body)
        });
    let replied = match answered {
        Ok(reply) => match reply.body().deserialize::<(u32, Options)>() {
            Ok(body) => connection.reply(&header, &body),
            Err(error) => Err(error),
        },
        Err(error) => {
            crate::log(&format!("The window from before: {error}"));
            connection.reply(&header, &(FAILED, Results::new()))
        }
    };
    if let Err(error) = replied {
        crate::log(&format!("Answering the portal: {error}"));
    }
}

/// Runs the window. `Ok(None)` when nothing was chosen or it was ended. An
/// error means that there was no window at all.
fn window(calls: &Calls, handle: &str, request: &Request) -> Result<Option<Answer>, String> {
    let mut command = Command::new(std::env::current_exe().map_err(|error| error.to_string())?);
    command
        .arg("--open-save")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    // A window can only belong to an X11 window when it is one itself.
    if request.parent.starts_with("x11:") {
        command.env_remove("WAYLAND_DISPLAY");
    }
    let mut line = serde_json::to_vec(request).map_err(|error| error.to_string())?;
    line.push(b'\n');
    let (mut input, output) = {
        let mut calls = lock(calls);
        // Closed while this was prepared.
        let Some(call) = calls.get_mut(handle) else {
            return Ok(None);
        };
        let mut child = command.spawn().map_err(|error| error.to_string())?;
        let pipes = (child.stdin.take(), child.stdout.take());
        call.running = Running::Window(child);
        pipes
    };
    if let Some(input) = &mut input {
        // A window that ended at once says so below.
        let _ = input.write_all(&line);
    }
    drop(input);
    let mut answer = Vec::new();
    if let Some(output) = output {
        let _ = output.take(4 << 20).read_to_end(&mut answer);
    }
    let call = lock(calls).remove(handle);
    if let Some(Call {
        running: Running::Window(mut child),
        ..
    }) = call
    {
        let _ = child.wait();
    }
    Ok(serde_json::from_slice(&answer).ok().flatten())
}

fn take<T>(options: &mut Options, name: &str) -> Option<T>
where
    T: TryFrom<Value<'static>>,
{
    T::try_from(Value::from(options.remove(name)?)).ok()
}

type SentFilter = (String, Vec<(u32, String)>);
type SentChoice = (String, String, Vec<(String, String)>, String);

/// The call as the window takes it, and the filters as the app sent them.
fn request(
    mode: Mode,
    app: String,
    parent: String,
    title: String,
    mut options: Options,
) -> (Request, Vec<SentFilter>) {
    let mut filters: Vec<SentFilter> = take(&mut options, "filters").unwrap_or_default();
    let current: Option<SentFilter> = take(&mut options, "current_filter");
    let filter = current.map_or(0, |current| {
        let found = filters.iter().position(|one| *one == current);
        found.unwrap_or_else(|| {
            filters.push(current);
            filters.len() - 1
        })
    });
    let choices: Vec<SentChoice> = take(&mut options, "choices").unwrap_or_default();
    let request = Request {
        mode,
        app,
        parent,
        title,
        accept: take(&mut options, "accept_label").unwrap_or_default(),
        multiple: take(&mut options, "multiple").unwrap_or(false),
        folder: take(&mut options, "directory").unwrap_or(false),
        filters: filters
            .iter()
            .map(|(name, rules)| Filter {
                name: name.clone(),
                rules: rules.clone(),
            })
            .collect(),
        filter,
        choices: choices
            .into_iter()
            .map(|(id, label, options, value)| Choice {
                id,
                label,
                options,
                value,
            })
            .collect(),
        current_folder: take(&mut options, "current_folder").unwrap_or_default(),
        current_name: take(&mut options, "current_name").unwrap_or_default(),
        current_file: take(&mut options, "current_file").unwrap_or_default(),
        files: take(&mut options, "files").unwrap_or_default(),
    };
    (request, filters)
}

/// The answer of the window in the words of the portal.
fn response(answer: Option<Answer>, filters: &[SentFilter]) -> (u32, Results) {
    let Some(answer) = answer else {
        return (CANCELLED, Results::new());
    };
    let mut results = Results::new();
    results.insert("uris", Value::from(answer.uris));
    results.insert("choices", Value::from(answer.choices));
    if let Some((name, rules)) = answer.filter.and_then(|at| filters.get(at)) {
        let filter = Structure::from((name.clone(), rules.clone()));
        results.insert("current_filter", Value::from(filter));
    }
    (DONE, results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::{Array, Type};

    fn options(all: Vec<(&str, Value<'static>)>) -> Options {
        all.into_iter()
            .map(|(name, value)| (name.to_owned(), value.try_to_owned().unwrap()))
            .collect()
    }

    fn list(filter: &SentFilter) -> Value<'static> {
        let mut all = Array::new(<SentFilter as Type>::SIGNATURE);
        all.append(Value::from(Structure::from(filter.clone())))
            .unwrap();
        Value::from(all)
    }

    #[test]
    fn options_become_a_request_and_the_answer_names_the_apps_filter() {
        let images: SentFilter = ("Images".into(), vec![(0, "*.png".into())]);
        let text: SentFilter = ("Text".into(), vec![(1, "text/plain".into())]);
        let sent = options(vec![
            (
                "filters",
                Value::from(vec![Structure::from(images.clone())]),
            ),
            ("current_filter", Value::from(Structure::from(text.clone()))),
            ("multiple", Value::from(true)),
            ("current_folder", Value::from(b"/tmp\0".to_vec())),
            ("directory", Value::from("not a yes or no")),
        ]);
        let (request, filters) = request(
            Mode::Open,
            "app".into(),
            "x11:1".into(),
            "Title".into(),
            sent,
        );
        assert!(request.multiple && !request.folder);
        assert_eq!(request.filter, 1);
        assert_eq!(request.current_folder, b"/tmp\0");
        assert_eq!(filters, [images, text]);
        let answer = Answer {
            uris: vec!["file:///a".into()],
            filter: Some(1),
            choices: Vec::new(),
        };
        let (code, results) = response(Some(answer), &filters);
        assert_eq!(code, DONE);
        assert_eq!(results.len(), 3);
        assert_eq!(response(None, &filters).0, CANCELLED);
    }
}
