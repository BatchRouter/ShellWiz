//! Other servers with the same packages, and how fast they answer. Nothing is
//! asked before the person presses the button.
use crate::control;
use std::{
    thread,
    time::{Duration, Instant},
};

const MOST: usize = 12;
const LIMIT: Duration = Duration::from_secs(3);

/// Each server of a list with the country it is in.
pub fn parse(text: &str) -> Vec<(String, String)> {
    let mut country = String::new();
    let mut found = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(code) = line.strip_prefix("#LOC:") {
            country = code.trim().to_owned();
        } else if line.starts_with("http://") || line.starts_with("https://") {
            found.push((country.clone(), line.to_owned()));
        }
    }
    found
}

/// Those in the person's countries, then those next to them in the list, on
/// one side and the other in turn.
pub fn choose(list: &[(String, String)], countries: &[String], current: &str) -> Vec<String> {
    let same = |a: &str, b: &str| a.trim_end_matches('/') == b.trim_end_matches('/');
    let mut picked: Vec<usize> = Vec::new();
    for country in countries {
        let here = list.iter().enumerate().filter(|(_, (c, _))| c == country);
        for (at, _) in here {
            if !picked.contains(&at) {
                picked.push(at);
            }
        }
    }
    let first = picked.iter().min().copied().unwrap_or(0);
    let last = picked.iter().max().copied().unwrap_or(0);
    for step in 0..list.len() {
        for at in [last.checked_add(step), first.checked_sub(step)] {
            if let Some(at) = at
                && at < list.len()
                && !picked.contains(&at)
            {
                picked.push(at);
            }
        }
    }
    let mut found: Vec<String> = Vec::new();
    // The one in use is measured too, so the others can be compared with it.
    if current.starts_with("http") {
        found.push(current.to_owned());
    }
    for at in picked {
        let url = &list[at].1;
        if found.len() < MOST && !found.iter().any(|known| same(known, url)) {
            found.push(url.clone());
        }
    }
    found
}

/// The country of a time zone, from the system's table of zones.
pub fn zone_country(table: &str, zone: &str) -> Option<String> {
    table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .find_map(|line| {
            let mut parts = line.split('\t');
            let codes = parts.next()?;
            (parts.nth(1)? == zone).then(|| codes.split(',').next().unwrap_or(codes).to_owned())
        })
}

/// `sv_SE.UTF-8` is in `SE`.
pub fn locale_country(locale: &str) -> Option<String> {
    let (_, rest) = locale.split_once('_')?;
    let code: String = rest.chars().take_while(char::is_ascii_uppercase).collect();
    (code.len() == 2).then_some(code)
}

#[derive(Clone, Copy)]
enum Tool {
    Curl,
    Wget,
}

/// Bytes each second, or `None` when the server did not answer in time.
fn speed(tool: Tool, url: &str) -> Option<f64> {
    match tool {
        Tool::Curl => {
            let arguments = [
                "-s",
                "-L",
                "--proto",
                "=http,https",
                "--max-time",
                "3",
                "-r",
                "0-262143",
                "-o",
                "/dev/null",
                "-w",
                "%{http_code} %{speed_download}",
                url,
            ];
            let printed = control::run("curl", &arguments, LIMIT + Duration::from_secs(1)).ok()?;
            let (code, speed) = printed.trim().split_once(' ')?;
            let speed = speed.parse().ok()?;
            (code.starts_with('2') && speed > 0.).then_some(speed)
        }
        Tool::Wget => {
            let started = Instant::now();
            let arguments = ["-q", "-T", "3", "-t", "1", "-O", "-", url];
            let printed = control::run("wget", &arguments, LIMIT).ok()?;
            let seconds = started.elapsed().as_secs_f64().max(0.001);
            (!printed.is_empty()).then_some(printed.len() as f64 / seconds)
        }
    }
}

/// The five fastest, all asked at the same time.
pub fn measure(urls: &[String], suite: &str) -> Result<Vec<(String, f64)>, String> {
    let tool = if found("curl") {
        Tool::Curl
    } else if found("wget") {
        Tool::Wget
    } else {
        return Err("This computer has no tool that can measure servers.".into());
    };
    let mut measured: Vec<(String, f64)> = thread::scope(|scope| {
        let asked: Vec<_> = urls
            .iter()
            .map(|url| {
                let file = format!("{}/dists/{suite}/Release", url.trim_end_matches('/'));
                scope.spawn(move || Some((url.clone(), speed(tool, &file)?)))
            })
            .collect();
        asked
            .into_iter()
            .filter_map(|one| one.join().ok().flatten())
            .collect()
    });
    if measured.is_empty() {
        return Err("No server answered. Check the connection and try again.".into());
    }
    measured.sort_by(|a, b| b.1.total_cmp(&a.1));
    measured.truncate(5);
    Ok(measured)
}

fn found(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|f| f.join(program).is_file()))
}

pub fn readable(speed: f64) -> String {
    if speed >= 1_000_000. {
        format!("{:.1} MB/s", speed / 1_000_000.)
    } else {
        format!("{:.0} kB/s", speed / 1000.)
    }
}
