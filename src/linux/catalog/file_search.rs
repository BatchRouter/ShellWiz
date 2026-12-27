//! Files and folders that match what was typed.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

fn tool(name: &str) -> Option<PathBuf> {
    find_program(name, &Environment::current().path)
}

fn locate_tool() -> Option<PathBuf> {
    tool("plocate").or_else(|| tool("locate"))
}

pub fn file_search_available() -> bool {
    tool("srw").is_some() || locate_tool().is_some()
}

pub fn search_files(query: &str, superseded: impl Fn() -> bool) -> Result<Vec<Entry>, String> {
    search_files_outside(query, &[], superseded)
}

/// Like `search_files`, without what lies in the left-out folders, so that
/// they take no place among the few results.
pub fn search_files_outside(
    query: &str,
    left_out: &[PathBuf],
    superseded: impl Fn() -> bool,
) -> Result<Vec<Entry>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let locate = locate_tool();
    if let Some(program) = tool("srw") {
        let found = wiz_search(&program, query, left_out, &superseded);
        // Without an index it finds nothing, and the other one still does.
        let enough = match &found {
            Ok(hits) => !hits.is_empty() || indexed(&program, &superseded),
            Err(_) => superseded(),
        };
        if enough || locate.is_none() {
            return found;
        }
    }
    let program = locate.ok_or("Neither SearchWiz nor locate is installed.")?;
    let mut command = Command::new(program);
    command
        .args(["-i", "-b", "-0", "-l", LOCATE_LIMIT, "--"])
        .arg(locate_pattern(query));
    let output = run(command, SEARCH_TIMEOUT, MAX_SEARCH_OUTPUT, superseded)?;
    // It also exits with 1 when nothing matches, but then says nothing.
    let empty = output.code == Some(1) && output.stderr.is_empty();
    if output.code != Some(0) && !empty {
        return Err("The file index could not be searched.".into());
    }
    Ok(locate_results(&output.stdout, home().as_deref(), left_out))
}

fn wiz_search(
    program: &Path,
    query: &str,
    left_out: &[PathBuf],
    superseded: impl Fn() -> bool,
) -> Result<Vec<Entry>, String> {
    let limit = if left_out.is_empty() {
        SEARCH_LIMIT
    } else {
        SEARCH_LIMIT * 16
    };
    let limit = limit.to_string();
    let mut command = Command::new(program);
    command.args(["--json", "search", "--limit", &limit, "--", query]);
    let output = run(command, SEARCH_TIMEOUT, MAX_SEARCH_OUTPUT, superseded)?;
    if output.code != Some(0) {
        return Err("SearchWiz could not search its index.".into());
    }
    let mut hits = parse_search_results(&output.stdout, left_out)?;
    // The index can be older than the files.
    hits.retain(|hit| hit.path.exists());
    Ok(hits)
}

/// How many folders were chosen, and how many of them have been listed.
#[derive(Debug, Default, PartialEq, Deserialize)]
pub(super) struct Status {
    pub roots: u64,
    pub indexed_roots: u64,
    #[serde(default)]
    pub background_running: bool,
}

pub(super) fn parse_status(output: &[u8]) -> Option<Status> {
    serde_json::from_slice(output).ok()
}

fn ask(program: &Path, args: &[&str], superseded: impl Fn() -> bool) -> Option<Vec<u8>> {
    let mut command = Command::new(program);
    command.args(args);
    let output = run(command, SEARCH_TIMEOUT, MAX_SEARCH_OUTPUT, superseded).ok()?;
    (output.code == Some(0)).then_some(output.stdout)
}

fn status(program: &Path, superseded: impl Fn() -> bool) -> Option<Status> {
    parse_status(&ask(program, &["--json", "status"], superseded)?)
}

fn indexed(program: &Path, superseded: impl Fn() -> bool) -> bool {
    status(program, superseded).is_some_and(|status| status.indexed_roots > 0)
}

/// Folders inside another one in the list are listed with it.
pub(super) fn outermost(roots: Vec<PathBuf>) -> Vec<PathBuf> {
    let inside = |root: &PathBuf| {
        roots
            .iter()
            .any(|other| other != root && root.starts_with(other))
    };
    roots.iter().filter(|root| !inside(root)).cloned().collect()
}

fn roots(output: &[u8]) -> Vec<PathBuf> {
    #[derive(Deserialize)]
    struct Roots {
        roots: Vec<Root>,
    }
    #[derive(Deserialize)]
    struct Root {
        path: PathBuf,
    }
    let roots = serde_json::from_slice::<Roots>(output).ok();
    roots.map_or_else(Vec::new, |found| {
        found.roots.into_iter().map(|root| root.path).collect()
    })
}

/// When there is no index yet: the folders that would be listed, and whether
/// they were chosen before.
pub fn index_offer() -> Option<(Vec<PathBuf>, bool)> {
    let program = tool("srw")?;
    let status = status(&program, || false)?;
    if status.indexed_roots > 0 {
        return None;
    }
    let chosen = status.roots > 0;
    let args: &[&str] = if chosen {
        &["--json", "roots"]
    } else {
        &["--json", "roots", "suggested"]
    };
    let found = outermost(roots(&ask(&program, args, || false)?));
    (!found.is_empty()).then_some((found, chosen))
}

static LISTS_MADE: AtomicU64 = AtomicU64::new(0);

/// Grows when an index is made, so that what was asked before is asked again.
pub fn lists_made() -> u64 {
    LISTS_MADE.load(Ordering::Acquire)
}

/// Lists the files, and then sees to it that the list follows later changes.
/// This takes as long as it takes. None when nothing was listed, otherwise
/// whether it will be kept up to date. Only for a choice somebody made.
pub fn make_index(roots: &[PathBuf], rebuild: bool) -> Option<bool> {
    let program = tool("srw")?;
    let mut command = Command::new(&program);
    if rebuild {
        command.arg("rebuild");
    } else {
        command.args(["index", "--"]).args(roots);
    }
    let made = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if made {
        LISTS_MADE.fetch_add(1, Ordering::Release);
    }
    made.then(|| keep_up(&program))
}

/// Has the indexer start at sign-in, and starts it now unless it runs.
fn keep_up(program: &Path) -> bool {
    let at_sign_in = ask(program, &["--json", "startup", "enable"], || false).is_some();
    if status(program, || false).is_some_and(|status| status.background_running) {
        return at_sign_in;
    }
    let mut command = Command::new(program);
    command.arg("background");
    let Ok(ended) = start(command, "SearchWiz") else {
        return false;
    };
    // It runs on. Ending at once with an error is the way it says that it cannot.
    let failed =
        matches!(ended.recv_timeout(Duration::from_millis(500)), Ok(code) if code != Some(0));
    at_sign_in && !failed
}

/// Glob characters are part of the name being searched for.
pub(super) fn locate_pattern(query: &str) -> String {
    if !query.contains(['*', '?', '[', '\\']) {
        return query.to_owned();
    }
    let mut pattern = String::from("*");
    for c in query.chars() {
        if matches!(c, '*' | '?' | '[' | ']' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('*');
    pattern
}

/// Hidden files and caches are noise in Start.
pub(super) fn is_noise(path: &[u8]) -> bool {
    path.split(|&byte| byte == b'/').any(|part| {
        part.starts_with(b".")
            || part.eq_ignore_ascii_case(b"cache")
            || matches!(part, b"caches" | b"node_modules" | b"__pycache__")
    })
}

/// The person's own files first, the ones near the top before deep ones.
fn locate_results(output: &[u8], home: Option<&Path>, left_out: &[PathBuf]) -> Vec<Entry> {
    let mut paths: Vec<_> = output
        .split(|&byte| byte == 0)
        .filter(|path| path.starts_with(b"/") && !is_noise(path))
        .map(|path| PathBuf::from(OsString::from_vec(path.to_vec())))
        .filter(|path| !left_out.iter().any(|folder| path.starts_with(folder)))
        .collect();
    paths.sort_by_cached_key(|path| {
        (
            !home.is_some_and(|home| path.starts_with(home)),
            path.components().count(),
            path.as_os_str().len(),
        )
    });
    paths
        .into_iter()
        // The index can list files that are gone.
        .filter_map(|path| {
            let kind = if std::fs::metadata(&path).ok()?.is_dir() {
                Kind::Folder
            } else {
                Kind::File
            };
            Some(found(path, kind))
        })
        .take(SEARCH_LIMIT)
        .collect()
}

fn found(path: PathBuf, kind: Kind) -> Entry {
    Entry {
        label: path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned(),
        path,
        kind,
    }
}

#[derive(Deserialize)]
struct SearchResponse {
    results: Vec<SearchResult>,
}

#[derive(Deserialize)]
struct SearchResult {
    kind: String,
    path: PathBuf,
}

pub(super) fn parse_search_results(
    output: &[u8],
    left_out: &[PathBuf],
) -> Result<Vec<Entry>, String> {
    let response: SearchResponse =
        serde_json::from_slice(output).map_err(|_| "SearchWiz returned invalid search results.")?;
    let mut seen = HashSet::new();
    Ok(response
        .results
        .into_iter()
        .filter_map(|hit| {
            let kind = match hit.kind.as_str() {
                "directory" => Kind::Folder,
                "file" => Kind::File,
                _ => return None,
            };
            let valid = hit.path.is_absolute()
                && !hit.path.as_os_str().as_bytes().contains(&0)
                && !left_out.iter().any(|folder| hit.path.starts_with(folder))
                && seen.insert(hit.path.clone());
            valid.then(|| found(hit.path, kind))
        })
        .take(SEARCH_LIMIT)
        .collect())
}
