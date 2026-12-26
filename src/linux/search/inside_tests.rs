use super::*;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

/// A made-up folder that is removed again.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("inside-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("folder");
        Self(path)
    }

    fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        std::fs::write(&path, text).expect("file");
        path
    }

    /// A program that stands for `gwz`.
    fn program(&self, script: &str) -> PathBuf {
        let path = self.file("tool.sh", &format!("#!/bin/sh\n{script}\n"));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("mode");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn only_whole_matching_lines_are_read() {
    let lines = parse(
        br#"{"type":"match","path":"/a","line_number":3,"text":"ab","submatches":[{"start":0,"end":1}]}
{"type":"context","path":"/a","line_number":4,"text":"c"}
{"type":"error","path":"/b","message":"no"}
not json
{"type":"match","path":null,"line_number":1,"text":"x"}
{"type":"match","path":"/c","line_number":9,"te"#,
    );
    assert_eq!(
        lines,
        [Line {
            path: "/a".into(),
            number: Some(3),
            text: "ab".into(),
            marks: std::iter::once(0..1).collect(),
        }]
    );
    assert!(parse(b"").is_empty());
}

#[test]
fn hidden_big_and_left_out_files_are_not_given_to_the_tool() {
    let scratch = Scratch::new("walk");
    let tree = scratch.0.join("tree");
    for name in [
        "tree/a.txt",
        "tree/sub/b.txt",
        "tree/.hidden",
        "tree/.git/config",
        "tree/node_modules/x.js",
        "tree/private/c.txt",
    ] {
        scratch.file(name, "needle");
    }
    let big = scratch.file("tree/big.txt", "needle");
    let big = std::fs::File::options().write(true).open(big).expect("big");
    big.set_len(BIGGEST + 1).expect("size");
    // It writes down what it was asked and finds nothing.
    let asked = scratch.0.join("asked");
    let grep = scratch.program(&format!("printf '%s\\n' \"$@\" >> {}", asked.display()));
    let tools = Tools {
        grep,
        pdftotext: None,
    };
    let folders = [tree.clone(), tree.join("sub")];
    let left_out = [tree.join("private")];
    search(
        &tools,
        &folders,
        "-x",
        &left_out,
        200,
        &AtomicBool::new(false),
        |_| {},
    );
    let asked = std::fs::read_to_string(asked).expect("asked");
    let expected = format!(
        "--json\n-F\n-i\n--max-matches\n200\n--\n-x\n{0}/a.txt\n{0}/sub/b.txt\n",
        tree.display()
    );
    assert_eq!(asked, expected);
}

#[test]
fn no_more_than_asked_for_is_given() {
    let scratch = Scratch::new("most");
    for at in 0..3 {
        scratch.file(&format!("tree/{at}.txt"), "needle");
    }
    let line = r#"{"type":"match","path":"/a","line_number":1,"text":"needle"}"#;
    let grep = scratch.program(&format!("for i in 1 2 3 4; do echo '{line}'; done"));
    let tools = Tools {
        grep,
        pdftotext: None,
    };
    let mut lines = 0;
    let tree = [scratch.0.join("tree")];
    search(
        &tools,
        &tree,
        "needle",
        &[],
        3,
        &AtomicBool::new(false),
        |found| {
            lines += found.len();
        },
    );
    assert_eq!(lines, 3);
}

#[test]
fn a_stop_ends_the_running_program() {
    let scratch = Scratch::new("stop");
    scratch.file("tree/a.txt", "needle");
    let number = scratch.0.join("pid");
    let grep = scratch.program(&format!("echo $$ > {}\nexec sleep 30", number.display()));
    let tools = Tools {
        grep,
        pdftotext: None,
    };
    let tree = [scratch.0.join("tree")];
    let stop = Arc::new(AtomicBool::new(false));
    let worker = {
        let stop = stop.clone();
        thread::spawn(move || search(&tools, &tree, "needle", &[], 200, &stop, |_| {}))
    };
    let pid = loop {
        let text = std::fs::read_to_string(&number).unwrap_or_default();
        if let Ok(pid) = text.trim().parse::<u32>() {
            break pid;
        }
        thread::sleep(Duration::from_millis(5));
    };
    let started = Instant::now();
    stop.store(true, Ordering::Release);
    worker.join().expect("worker");
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(!Path::new(&format!("/proc/{pid}")).exists());
}

#[test]
fn a_named_folder_is_found_from_home() {
    let scratch = Scratch::new("named");
    let home = &scratch.0;
    scratch.file("Old Things/2024/a.txt", "");
    let places = [("Documents".to_owned(), PathBuf::from("/elsewhere"))];
    let found = |typed| named(typed, home, &places);
    assert_eq!(found("documents"), Some("/elsewhere".into()));
    assert_eq!(
        found("old things/2024/"),
        Some(home.join("Old Things/2024"))
    );
    assert_eq!(found("~/Old Things"), Some(home.join("Old Things")));
    assert_eq!(found("Old Things/2024/a.txt"), None);
    assert_eq!(found("nothing"), None);
}

#[test]
fn pdf_files_without_a_reader_are_said_to_be_left_out() {
    let scratch = Scratch::new("pdf");
    scratch.file("tree/a.txt", "needle");
    let tools = Tools {
        grep: scratch.program("exit 1"),
        pdftotext: None,
    };
    let tree = [scratch.0.join("tree")];
    let run = || {
        search(
            &tools,
            &tree,
            "needle",
            &[],
            9,
            &AtomicBool::new(false),
            |_| {},
        )
    };
    assert!(!run());
    scratch.file("tree/b.PDF", "needle");
    assert!(run());
}
