use super::*;
use std::{collections::HashMap, env, process::Command};
use wiz_ui::Product;

fn made_up(name: &str) -> PathBuf {
    let folder = env::temp_dir().join(format!("shellwiz-qt-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn the_file_has_our_colors_the_font_and_the_icons() {
    let palette = Product::ShellWiz.palette();
    let text = colors(&palette, "Noto Sans 10", "Mono Regular 11", "Mint-Y");
    let panel = palette.panel;
    let window = format!(
        "[Colors:Window]\nBackgroundNormal={},{},{}\n",
        panel.r(),
        panel.g(),
        panel.b()
    );
    assert!(text.contains(&window), "{text}");
    assert!(text.contains("font=\"Noto Sans,10,"));
    assert!(text.contains("fixed=\"Mono,11,"));
    assert!(text.contains("[Icons]\nTheme=Mint-Y\n"));
    assert!(text.contains("SingleClick=false"));
    let bare = colors(&palette, "", "odd\nname 10", "");
    assert!(!bare.contains("font=") && !bare.contains("fixed=") && !bare.contains("[Icons]"));
}

#[test]
fn what_the_person_set_wins() {
    let env = |set: &[(&str, &str)]| {
        let set: HashMap<String, OsString> = set
            .iter()
            .map(|(name, value)| (name.to_string(), value.into()))
            .collect();
        move |name: &str| set.get(name).cloned()
    };
    let folder = Path::new("/made-up/qt");
    assert_eq!(session_env(folder, env(&[(PLATFORM, "qt6ct")])), []);
    let added = session_env(folder, env(&[(VERSION, "6"), (FOLDERS, "/a:/b")]));
    assert_eq!(
        added,
        [
            (PLATFORM, "kde".into()),
            (FOLDERS, "/made-up/qt:/a:/b".into())
        ]
    );
    let back = to_withdraw(
        folder,
        env(&[
            (PLATFORM, "kde"),
            (VERSION, "6"),
            (FOLDERS, "/made-up/qt:/a:/b"),
        ]),
    );
    assert_eq!(back, [(FOLDERS, Some("/a:/b".into())), (PLATFORM, None)]);
    assert_eq!(to_withdraw(folder, env(&[(PLATFORM, "kde")])), []);
}

#[test]
fn the_lines_at_sign_in_do_what_they_say() {
    let home = made_up("shell");
    let folder = home.join("o'brien qt");
    fs::create_dir_all(&folder).unwrap();
    let file = home.join("profile");
    switch(&file, &folder, true).unwrap();
    let run = |set: &[(&str, &str)]| {
        let said = Command::new("sh")
            .args([
                "-eu",
                "-c",
                ". \"$1\"; echo \"${QT_QPA_PLATFORMTHEME-}|${XDG_CONFIG_DIRS-}\"",
                "sh",
            ])
            .arg(&file)
            .env_clear()
            .envs(set.iter().copied())
            .output()
            .unwrap();
        assert!(said.status.success());
        String::from_utf8(said.stdout).unwrap().trim().to_owned()
    };
    // Without our colors, nothing happens.
    assert_eq!(run(&[]), "|");
    fs::write(folder.join(FILE), "").unwrap();
    assert_eq!(run(&[]), format!("kde|{}:/etc/xdg", folder.display()));
    assert_eq!(run(&[(PLATFORM, "qt5ct")]), "qt5ct|");
    assert_eq!(run(&[("XDG_CURRENT_DESKTOP", "KDE")]), "|");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn turning_it_off_leaves_the_file_as_it_was() {
    let home = made_up("switch");
    let (folder, file) = (home.join("qt"), home.join("profile"));
    for before in [None, Some(""), Some("export A=1\n"), Some("export A=1")] {
        match before {
            Some(text) => fs::write(&file, text).unwrap(),
            None => drop(fs::remove_file(&file)),
        }
        switch(&file, &folder, true).unwrap();
        switch(&file, &folder, true).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap().matches(START).count(), 1);
        switch(&file, &folder, false).unwrap();
        assert_eq!(read(&file).unwrap().as_deref(), before);
    }
    // What was written after ours stays.
    fs::write(&file, "a\n").unwrap();
    switch(&file, &folder, true).unwrap();
    let with = fs::read_to_string(&file).unwrap();
    fs::write(&file, format!("{with}b\n")).unwrap();
    switch(&file, &folder, false).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "a\nb\n");
    // The lines of another version are found by their marks.
    switch(&file, &folder, true).unwrap();
    let other = fs::read_to_string(&file).unwrap().replace("=kde", "=gtk3");
    fs::write(&file, &other).unwrap();
    switch(&file, &folder, false).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "a\nb\n");
    // Without the last mark nobody knows where they end.
    switch(&file, &folder, true).unwrap();
    let changed = fs::read_to_string(&file).unwrap().replace(END, "");
    fs::write(&file, &changed).unwrap();
    assert!(switch(&file, &folder, false).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), changed);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_trial_leaves_nothing_behind() {
    let home = made_up("trial");
    let (settings, folder, file) = (home.join("trial"), home.join("qt"), home.join("profile"));
    keep_in(&settings, &folder, false).unwrap();
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(FILE), "trial").unwrap();
    switch(&file, &folder, true).unwrap();
    give_back(&settings, &folder, &file).unwrap();
    assert!(!folder.exists() && !file.exists());
    // What was on before is on again, in the colors from before.
    fs::remove_dir_all(&settings).unwrap();
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(FILE), "mine").unwrap();
    switch(&file, &folder, true).unwrap();
    let before = fs::read_to_string(&file).unwrap();
    keep_in(&settings, &folder, true).unwrap();
    switch(&file, &folder, false).unwrap();
    fs::write(folder.join(FILE), "trial").unwrap();
    give_back(&settings, &folder, &file).unwrap();
    assert_eq!(fs::read_to_string(folder.join(FILE)).unwrap(), "mine");
    assert_eq!(fs::read_to_string(&file).unwrap(), before);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_dark_button_starts_darker_than_ours() {
    let ours = Color32::from_rgb(34, 49, 63);
    assert_eq!(under_the_shine(ours, true), ours);
    // Measured with the style itself: this comes out as `ours` in the middle.
    assert_eq!(under_the_shine(ours, false), Color32::from_rgb(18, 33, 47));
}
