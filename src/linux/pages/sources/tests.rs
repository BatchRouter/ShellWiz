use super::*;
use std::os::unix::fs::PermissionsExt;

const OWN: &str = "# Written by the system.\n\
    deb http://packages.linuxmint.com name main upstream import backport #id:own\n\
    \n\
    deb http://archive.ubuntu.com/ubuntu base main universe\n\
    deb http://archive.ubuntu.com/ubuntu base-updates main universe\n\
    # deb-src http://archive.ubuntu.com/ubuntu base main universe\n\
    deb http://security.ubuntu.com/ubuntu/ base-security main universe\n";
const BLOCK: &str = "# Kept comment\nX-Repolib-Name: Example Editor\nTypes: deb\n\
    URIs: https://example.org/apt\nSuites: stable\nComponents: main\nSigned-By: /etc/apt/keyrings/example.asc\n\
    Odd-Field: stays\n\nTypes: deb\nURIs: https://other.example.org\nSuites: ./\nEnabled: no\n";
const OWN_PATH: &str = "/etc/apt/sources.list.d/official-package-repositories.list";
const BLOCK_PATH: &str = "/etc/apt/sources.list.d/example-editor.sources";

/// A made-up computer in a folder of its own.
struct Made(PathBuf);

impl Drop for Made {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Made {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("sources-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let made = Self(root);
        made.write(
            "/etc/os-release",
            "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n",
        );
        made.write(OWN_PATH, OWN);
        made.write(BLOCK_PATH, BLOCK);
        made.write("/etc/apt/keyrings/example.asc", "key");
        made.write("/etc/apt/trusted.gpg.d/own.gpg", "key");
        // Refuses a source that has "gone" in its address.
        made.write(
            "/bin/apt-get",
            "#!/bin/sh\nfor a; do case $a in Dir::Etc::sourcelist=*) f=${a#*=};; esac; done\n\
             ! grep -q gone \"$f\" || { echo \"E: The repository does not have a Release file.\" >&2; exit 100; }\n",
        );
        let fake = under(&made.0, "/bin/apt-get");
        fs::set_permissions(fake, fs::Permissions::from_mode(0o755)).unwrap();
        made
    }

    fn write(&self, path: &str, text: &str) {
        let path = under(&self.0, path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn text(&self, path: &str) -> Option<String> {
        fs::read_to_string(under(&self.0, path)).ok()
    }

    fn setup(&self) -> Setup {
        read_from(&self.0).unwrap()
    }

    fn run(&self, arguments: &[String]) -> Result<(), String> {
        run(&self.0, arguments, |all| {
            let script = format!("PATH='{}/bin':$PATH\n{}", self.0.display(), all[1]);
            let mut all = all.to_vec();
            all[1] = &script;
            control::run("/bin/sh", &all, Duration::from_secs(20))
        })
    }

    fn save(&self, plan: &Plan) -> Result<(), String> {
        self.run(&arguments(plan))
    }
}

fn row<'a>(setup: &'a Setup, name: &str) -> &'a Source {
    setup.sources.iter().find(|s| s.name == name).unwrap()
}

/// The lines that differ, as they were and as they are.
fn differences(old: &str, new: &str) -> (Vec<String>, Vec<String>) {
    let only = |a: &str, b: &str| {
        a.lines()
            .filter(|line| !b.lines().any(|other| other == *line))
            .map(str::to_owned)
            .collect()
    };
    (only(old, new), only(new, old))
}

#[test]
fn both_ways_of_writing_are_read() {
    let made = Made::new("read");
    let setup = made.setup();
    let names: Vec<_> = setup
        .sources
        .iter()
        .map(|s| (s.name.as_str(), s.system, s.on, s.key))
        .collect();
    assert_eq!(
        names,
        [
            ("Example Editor", false, true, Key::Found),
            ("Example editor", false, false, Key::Shared),
            ("Linux Mint", true, true, Key::Shared),
            ("Ubuntu", true, true, Key::Shared),
            ("Ubuntu security updates", true, true, Key::Shared),
        ]
    );
    assert_eq!(setup.source_code, Some(false));
    assert_eq!(setup.test_packages, Some(false));
    let families: Vec<_> = setup.families.iter().map(|f| f.name).collect();
    assert_eq!(families, ["Linux Mint", "Ubuntu"]);
    assert!(!setup.undo);
    let prose = "# deb lines are explained in the manual\n#deb cdrom:[A disc]/ base main\n";
    assert!(format::entries(Format::Lines, prose).is_empty());
}

#[test]
fn a_change_touches_only_its_own_lines() {
    let own = |ids: &[usize], on| format::set_enabled(Format::Lines, OWN, ids, on);
    let off = own(&[3], false);
    assert_eq!(
        differences(OWN, &off),
        (
            vec!["deb http://archive.ubuntu.com/ubuntu base main universe".into()],
            vec!["# deb http://archive.ubuntu.com/ubuntu base main universe".into()]
        )
    );
    assert_eq!(format::set_enabled(Format::Lines, &off, &[3], true), OWN);

    let block = |ids: &[usize], on| format::set_enabled(Format::Blocks, BLOCK, ids, on);
    let off = block(&[0], false);
    assert_eq!(
        off,
        BLOCK.replace("Odd-Field: stays\n", "Odd-Field: stays\nEnabled: no\n")
    );
    let second = format::entries(Format::Blocks, BLOCK)[1].id;
    assert_eq!(
        block(&[second], true),
        BLOCK.replace("Enabled: no", "Enabled: yes")
    );
    assert_eq!(
        format::remove(Format::Blocks, BLOCK, &[second]),
        BLOCK
            .split("Types: deb\nURIs: https://other")
            .next()
            .unwrap()
    );

    let code = format::set_source_code(Format::Lines, OWN, &[3, 4, 5], true);
    let (gone, new) = differences(OWN, &code);
    assert_eq!(
        gone,
        ["# deb-src http://archive.ubuntu.com/ubuntu base main universe"]
    );
    assert_eq!(
        new,
        [
            "deb-src http://archive.ubuntu.com/ubuntu base-updates main universe",
            "deb-src http://archive.ubuntu.com/ubuntu base main universe",
        ]
    );
    let code = format::set_source_code(Format::Blocks, BLOCK, &[0], true);
    assert_eq!(code, BLOCK.replacen("Types: deb", "Types: deb deb-src", 1));
    assert_eq!(
        format::set_source_code(Format::Blocks, &code, &[0], false),
        BLOCK
    );

    let test = format::set_component(Format::Lines, OWN, &[1], "romeo", true);
    assert_eq!(test, OWN.replace("backport #id", "backport romeo #id"));
    assert_eq!(
        format::set_component(Format::Lines, &test, &[1], "romeo", false),
        OWN
    );

    let moved = format::set_uri(
        Format::Lines,
        OWN,
        &[3, 4],
        "http://archive.ubuntu.com/ubuntu",
        "https://near.example.org/ubuntu",
    );
    assert_eq!(differences(OWN, &moved).1.len(), 2);
}

#[test]
fn a_change_is_saved_and_can_be_undone() {
    let made = Made::new("undo");
    let setup = made.setup();
    made.save(&switch(&setup, row(&setup, "Ubuntu"), false))
        .unwrap();
    assert!(
        made.text(OWN_PATH)
            .unwrap()
            .contains("# deb http://archive")
    );
    assert!(made.setup().undo);
    made.run(&["undo".into()]).unwrap();
    assert_eq!(made.text(OWN_PATH).unwrap(), OWN);
    assert!(!made.setup().undo);

    // A file without a source left goes, and comes back.
    let one = "/etc/apt/sources.list.d/one.list";
    made.write(one, "deb https://one.example.org/apt base main\n");
    let setup = made.setup();
    made.save(&remove(&setup, row(&setup, "One"))).unwrap();
    assert_eq!(made.text(one), None);
    made.run(&["undo".into()]).unwrap();
    assert!(made.text(one).is_some());
}

#[test]
fn a_source_that_cannot_be_read_changes_nothing() {
    let made = Made::new("gone");
    let setup = made.setup();
    let typed = "deb [signed-by=/etc/apt/keyrings/example.asc] https://gone.example.org base main";
    let Ok(Add::Plan(plan)) = add(&setup, typed, None) else {
        panic!("a plan");
    };
    assert_eq!(
        made.save(&plan),
        Err("Nothing changed. The source has nothing for this version of the system.".into())
    );
    assert_eq!(
        made.text("/etc/apt/sources.list.d/gone-example-org.list"),
        None
    );
    assert!(!made.setup().undo);

    // Something else wrote the file after it was read.
    let plan = switch(&setup, row(&setup, "Ubuntu"), false);
    made.write(OWN_PATH, "deb http://else.example.org base main\n");
    assert!(made.save(&plan).unwrap_err().starts_with("Something else"));
}

#[test]
fn a_line_without_a_key_asks_for_one_and_keeps_it() {
    let made = Made::new("key");
    let setup = made.setup();
    let typed = "deb https://new.example.org/apt base main";
    assert_eq!(add(&setup, typed, None), Ok(Add::NeedsKey));
    made.write("/home/key", "-----BEGIN PGP PUBLIC KEY BLOCK-----\n");
    let key = under(&made.0, "/home/key");
    let Ok(Add::Plan(plan)) = add(&setup, typed, Some(&key)) else {
        panic!("a plan");
    };
    made.save(&plan).unwrap();
    let file = "/etc/apt/sources.list.d/new-example-org-apt.list";
    assert_eq!(
        made.text(file).unwrap(),
        "deb [signed-by=/etc/apt/keyrings/new-example-org-apt.asc] https://new.example.org/apt base main\n"
    );
    assert!(
        made.text("/etc/apt/keyrings/new-example-org-apt.asc")
            .is_some()
    );
    made.run(&["undo".into()]).unwrap();
    assert_eq!(made.text(file), None);
    assert_eq!(made.text("/etc/apt/keyrings/new-example-org-apt.asc"), None);

    made.write("/home/key", "a letter");
    assert!(add(&setup, typed, Some(&key)).is_err());
    assert!(add(&setup, "rm -rf /", None).is_err());
    assert!(add(&setup, "deb [trusted=yes] https://a.example.org b c", None).is_err());
    assert!(
        add(
            &setup,
            "deb http://archive.ubuntu.com/ubuntu base main",
            None
        )
        .is_err()
    );
    assert!(add(&setup, "ppa:maker/tools", None).is_err());
    assert!(ppa("maker/tools") && !ppa("-x") && !ppa("a/b/c") && !ppa("a b"));
}

#[test]
fn a_ppa_that_cannot_be_read_is_taken_away_again() {
    let made = Made::new("ppa");
    // Writes one source with the name that comes after `-y`.
    let tool = format!(
        "#!/bin/sh\n[ \"$1\" = -y ] || exit 0\n\
         echo \"deb https://ppa.example.org/$2 base main\" >'{}/etc/apt/sources.list.d/added.list'\n",
        made.0.display()
    );
    made.write("/bin/add-apt-repository", &tool);
    let fake = under(&made.0, "/bin/add-apt-repository");
    fs::set_permissions(fake, fs::Permissions::from_mode(0o755)).unwrap();
    let added = "/etc/apt/sources.list.d/added.list";
    made.run(&["ppa".into(), "ppa:maker/tools".into()]).unwrap();
    assert!(made.text(added).unwrap().contains("ppa:maker/tools"));
    made.run(&["undo".into()]).unwrap();
    assert_eq!(made.text(added), None);
    assert!(made.run(&["ppa".into(), "ppa:maker/gone".into()]).is_err());
    assert_eq!(made.text(added), None);
}

#[test]
fn servers_of_the_country_come_first_then_those_beside_it() {
    let list = mirrors::parse(
        "mirror://x\n#LOC:AA\nhttps://a.example.org/\n#LOC:BB\nhttps://b.example.org/\n\
         https://b2.example.org/\n#LOC:CC\nhttps://c.example.org/\n",
    );
    let chosen = mirrors::choose(&list, &["BB".into()], "http://now.example.org");
    let hosts: Vec<_> = chosen.iter().map(|url| host(url)).collect();
    assert_eq!(
        hosts,
        [
            "now.example.org",
            "b.example.org",
            "b2.example.org",
            "c.example.org",
            "a.example.org"
        ]
    );
    let many: Vec<_> = (0..40)
        .map(|n| ("AA".into(), format!("https://{n}/")))
        .collect();
    assert_eq!(mirrors::choose(&many, &[], "").len(), 12);
    let table = "# codes\nSE,AX\t+5920\tEurope/Stockholm\n";
    assert_eq!(
        mirrors::zone_country(table, "Europe/Stockholm").as_deref(),
        Some("SE")
    );
    assert_eq!(
        mirrors::locale_country("sv_SE.UTF-8").as_deref(),
        Some("SE")
    );
    assert_eq!(mirrors::locale_country("C.UTF-8"), None);
}

#[test]
fn each_failure_is_one_plain_sentence() {
    assert!(reason("W: GPG error: NO_PUBKEY 1234\nE: not signed").contains("key"));
    assert!(reason("Err: Could not resolve 'a'\nE: Failed to fetch").contains("reached"));
    assert!(reason("E: Failed to fetch x 404  Not Found").contains("version"));
    assert!(reason("odd").contains("could not be checked"));
}
