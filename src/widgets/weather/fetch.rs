//! Asks the weather service with the system's own program, which gets a fixed
//! list of arguments and no shell.
use super::data::http_date;
use std::{
    io::{self, Read},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};

const ADDRESS: &str = "https://api.met.no/weatherapi/locationforecast/2.0/compact";
const WHO: &str = "ShellWiz github.com/BatchRouter/ShellWiz";
const LARGEST: u64 = 1024 * 1024;
/// Room for the headers, which come on the same pipe from one of the programs.
const HEADERS: u64 = 32 * 1024;
const LIMIT: Duration = Duration::from_secs(30);

#[derive(PartialEq, Eq, Debug)]
pub enum Failure {
    NoTool,
    NoAnswer,
}

#[derive(Default, PartialEq, Eq, Debug)]
pub struct Answer {
    /// The service has nothing newer than what we asked about.
    pub unchanged: bool,
    pub expires: Option<u64>,
    pub modified: Option<String>,
    pub body: Vec<u8>,
}

/// Plain letters only, because it goes back to the service in a header.
fn plain(text: &str) -> bool {
    text.len() < 100 && text.bytes().all(|byte| (b' '..=b'~').contains(&byte))
}

fn address(lat: &str, lon: &str) -> String {
    format!("{ADDRESS}?lat={lat}&lon={lon}")
}

fn curl(lat: &str, lon: &str, since: Option<&str>) -> Command {
    let mut command = Command::new("curl");
    // `-q` must come first: no file of the person's changes what is asked.
    command.args(["-q", "--silent", "--include", "--compressed"]);
    command.args(["--proto", "=https", "--max-time", "20"]);
    command.args(["--max-filesize", &LARGEST.to_string()]);
    command.args(["--user-agent", WHO]);
    if let Some(since) = since.filter(|since| plain(since)) {
        command.args(["--header", &format!("If-Modified-Since: {since}")]);
    }
    command.arg(address(lat, lon));
    command
}

fn wget(lat: &str, lon: &str, since: Option<&str>) -> Command {
    let mut command = Command::new("wget");
    command.args(["--no-config", "--quiet", "--server-response"]);
    command.args(["--output-document=-", "--compression=auto"]);
    command.args(["--max-redirect=0", "--tries=1", "--timeout=20"]);
    command.arg(format!("--user-agent={WHO}"));
    if let Some(since) = since.filter(|since| plain(since)) {
        command.arg(format!("--header=If-Modified-Since: {since}"));
    }
    command.arg(address(lat, lon));
    command
}

/// What one pipe says, up to a limit. More than that is no answer.
fn drain(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Option<Vec<u8>>> {
    let (send, read) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let limit = LARGEST + HEADERS;
        let fine = pipe.is_some_and(|pipe| pipe.take(limit + 1).read_to_end(&mut bytes).is_ok());
        let _ = send.send((fine && bytes.len() as u64 <= limit).then_some(bytes));
    });
    read
}

struct Ran {
    out: Vec<u8>,
    errors: Vec<u8>,
    /// Whether the program says that all went well.
    well: bool,
}

fn run(mut command: Command) -> io::Result<Option<Ran>> {
    let mut child: Child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let out = drain(child.stdout.take());
    let errors = drain(child.stderr.take());
    let printed = out.recv_timeout(LIMIT).ok().flatten();
    // Stops one that hangs or says too much.
    if printed.is_none() {
        let _ = child.kill();
    }
    let well = child.wait()?.success();
    let errors = errors.recv_timeout(LIMIT).ok().flatten();
    Ok(printed
        .zip(errors)
        .map(|(out, errors)| Ran { out, errors, well }))
}

/// Reads the status and the headers that matter.
fn headers(text: &str) -> Option<(u16, Option<u64>, Option<String>)> {
    let mut status = None;
    let (mut expires, mut modified) = (None, None);
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("HTTP/") {
            status = rest.split_whitespace().nth(1)?.parse().ok();
            (expires, modified) = (None, None);
        } else if let Some((name, value)) = line.split_once(':') {
            let value = value.trim();
            if name.eq_ignore_ascii_case("expires") {
                expires = http_date(value);
            } else if name.eq_ignore_ascii_case("last-modified") && plain(value) {
                modified = Some(value.to_owned());
            }
        }
    }
    Some((status?, expires, modified))
}

/// Splits what curl prints: blocks of headers, then the body.
fn split(mut printed: &[u8]) -> Option<(&str, &[u8])> {
    loop {
        let end = printed.windows(4).position(|four| four == b"\r\n\r\n")?;
        let (head, rest) = (&printed[..end], &printed[end + 4..]);
        // A proxy answers first, with headers of its own.
        if rest.starts_with(b"HTTP/") {
            printed = rest;
            continue;
        }
        return Some((std::str::from_utf8(head).ok()?, rest));
    }
}

fn answer(head: &str, body: &[u8], whole: bool) -> Result<Answer, Failure> {
    let (status, expires, modified) = headers(head).ok_or(Failure::NoAnswer)?;
    let unchanged = status == 304;
    if !unchanged && (!matches!(status, 200 | 203) || !whole || body.len() as u64 > LARGEST) {
        return Err(Failure::NoAnswer);
    }
    Ok(Answer {
        unchanged,
        expires,
        modified,
        body: body.to_vec(),
    })
}

/// Waits for the service, so call this on a thread of its own.
pub fn ask(lat: &str, lon: &str, since: Option<&str>) -> Result<Answer, Failure> {
    let missing = |error: &io::Error| error.kind() == io::ErrorKind::NotFound;
    match run(curl(lat, lon, since)) {
        Ok(ran) => {
            let ran = ran.ok_or(Failure::NoAnswer)?;
            let (head, body) = split(&ran.out).ok_or(Failure::NoAnswer)?;
            return answer(head, body, ran.well);
        }
        Err(error) if missing(&error) => {}
        Err(_) => return Err(Failure::NoAnswer),
    }
    let ran = run(wget(lat, lon, since)).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            Failure::NoTool
        } else {
            Failure::NoAnswer
        }
    })?;
    // wget prints the headers beside the body.
    let ran = ran.ok_or(Failure::NoAnswer)?;
    answer(&String::from_utf8_lossy(&ran.errors), &ran.out, ran.well)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_read_with_their_headers() {
        let printed = b"HTTP/1.1 200 Connection established\r\n\r\nHTTP/2 200 \r\n\
            expires: Fri, 25 Dec 2026 12:00:00 GMT\r\n\
            Last-Modified: Fri, 25 Dec 2026 11:00:00 GMT\r\n\r\n{}";
        let (head, body) = split(printed).unwrap();
        let found = answer(head, body, true).unwrap();
        assert_eq!(found.expires, Some(1_798_200_000));
        assert_eq!(found.body, b"{}");
        assert_eq!(
            found.modified.as_deref(),
            Some("Fri, 25 Dec 2026 11:00:00 GMT")
        );
        assert_eq!(answer(head, body, false), Err(Failure::NoAnswer));
        assert!(
            answer("  HTTP/1.1 304 Not Modified", b"", false)
                .unwrap()
                .unchanged
        );
        assert_eq!(answer("HTTP/2 429", b"", true), Err(Failure::NoAnswer));
        assert_eq!(answer("", b"", true), Err(Failure::NoAnswer));
    }

    #[test]
    fn the_program_gets_a_fixed_list_and_nothing_odd() {
        let arguments = |command: Command| {
            let all = command.get_args().map(|a| a.to_string_lossy().into_owned());
            all.collect::<Vec<_>>()
        };
        let found = arguments(curl("59.33", "18.07", Some("a\r\nX: y")));
        assert_eq!(found[0], "-q");
        assert!(found.contains(&WHO.to_owned()));
        assert!(!found.iter().any(|a| a.contains("If-Modified")));
        assert_eq!(found.last().unwrap(), &address("59.33", "18.07"));
        let found = arguments(wget("1.00", "2.00", Some("Fri")));
        assert!(found.contains(&"--header=If-Modified-Since: Fri".to_owned()));
    }
}
