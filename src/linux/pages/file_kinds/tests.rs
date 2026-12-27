use super::*;

#[test]
fn extensions_come_from_simple_globs() {
    let text = "# note\n80:image/jpeg:*.jpg\n50:image/jpeg:*.JPEG\n50:image/jpeg:*.jpg\n\
                50:text/x-makefile:makefile\n50:text/x-c:*.[ch]\n50:--help/x:*.x\nbroken\n";
    let mut found = BTreeMap::new();
    read_globs(text, &mut found);
    assert_eq!(found.len(), 1);
    assert_eq!(found["image/jpeg"], [".jpg", ".jpeg"]);
}

#[test]
fn only_a_real_kind_reaches_a_command() {
    for good in [
        "text/plain",
        "application/vnd.ms-excel",
        "x-scheme-handler/https",
    ] {
        assert!(valid(good), "{good}");
    }
    for bad in ["-h/x", "text", "text/", "a/b c", "a/b/c", "a/--x", ""] {
        assert!(!valid(bad), "{bad}");
    }
}

#[test]
fn the_name_is_in_the_person_s_language_or_in_english() {
    let xml = "<comment>Plain &amp; simple</comment>\n<comment xml:lang=\"de\">Einfach</comment>";
    let name = |locale: &str| comment(xml, &languages(locale));
    assert_eq!(name("de_AT.UTF-8").as_deref(), Some("Einfach"));
    assert_eq!(name("fr_FR.UTF-8").as_deref(), Some("Plain & simple"));
    assert_eq!(name("C").as_deref(), Some("Plain & simple"));
    assert_eq!(comment("<x/>", &languages("de")), None);
}

#[test]
fn kinds_are_read_from_every_folder_and_sorted_by_name() {
    let root = std::env::temp_dir().join(format!("shellwiz-kinds-{}", std::process::id()));
    let (own, shared) = (root.join("own"), root.join("shared"));
    for folder in [&own, &shared] {
        std::fs::create_dir_all(folder.join("mime/text")).unwrap();
    }
    std::fs::write(own.join("mime/globs2"), "50:text/x-own:*.own\n").unwrap();
    std::fs::write(shared.join("mime/globs2"), "50:text/plain:*.txt\n").unwrap();
    std::fs::write(
        shared.join("mime/text/plain.xml"),
        "<comment>A text</comment>",
    )
    .unwrap();
    let kinds = read_kinds(&[own, shared], &[]);
    std::fs::remove_dir_all(root).unwrap();
    let names: Vec<_> = kinds.iter().map(|kind| kind.name.as_str()).collect();
    assert_eq!(names, ["A text", "text/x-own"]);
    assert_eq!(kinds[0].words, "a text .txt text/plain");
}

#[test]
fn an_app_s_kinds_are_listed_once() {
    let launcher = "[Desktop Entry]\nMimeType=text/plain;text/plain;--x/y;image/png;\n";
    assert_eq!(declared(launcher), ["text/plain", "image/png"]);
}
