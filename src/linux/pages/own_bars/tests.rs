use super::*;

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let home = std::env::temp_dir().join(format!("own-bars-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        Self(home)
    }

    fn file(&self, path: &str, text: &str) -> PathBuf {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, text).unwrap();
        file
    }

    fn files(&self, app: &App) -> Vec<PathBuf> {
        app.files(&self.0, &self.0.join(".config"))
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn app(name: &str) -> &'static App {
    APPS.iter().find(|app| app.name == name).unwrap()
}

#[test]
fn every_profile_of_a_browser_changes_and_comes_back() {
    let home = Home::new("chrome");
    let one = home.file(
        ".config/google-chrome/Default/Preferences",
        r#"{"browser":{"custom_chrome_frame":true,"w":1},"n":12345678901234567890}"#,
    );
    let two = home.file(".config/google-chrome/Profile 1/Preferences", r#"{"n":1}"#);
    home.file(".config/google-chrome/Crashpad/settings.dat", "no");
    let chrome = app("Chrome");
    let files = home.files(chrome);
    assert_eq!(files, [one.clone(), two.clone()]);

    let before = [&one, &two].map(|file| fs::read_to_string(file).unwrap());
    let bar = || chrome.state(&files, &Running::default()).unwrap().bar;
    assert_eq!(bar(), None);
    change(chrome, &files, Bar::Shared).unwrap();
    assert_eq!(bar(), Some(Bar::Shared));
    assert_eq!(
        fs::read_to_string(&one).unwrap(),
        r#"{"browser":{"custom_chrome_frame":false,"w":1},"n":12345678901234567890}"#
    );
    change(chrome, &files[1..], Bar::AppDecides).unwrap();
    assert_eq!(bar(), None);
    change(chrome, &files[..1], Bar::Own).unwrap();
    assert_eq!(fs::read_to_string(&one).unwrap(), before[0]);
    let two = fs::read_to_string(&two).unwrap();
    assert_eq!(two, r#"{"browser":{},"n":1}"#);
    change(chrome, &files, Bar::AppDecides).unwrap();
    assert_eq!(bar(), Some(Bar::AppDecides));
}

#[test]
fn nothing_is_written_when_one_file_cannot_be_understood() {
    let home = Home::new("broken");
    let good = home.file(".config/chromium/Default/Preferences", "{}");
    home.file(".config/chromium/Profile 1/Preferences", "{\"a\":");
    let chromium = app("Chromium");
    let files = home.files(chromium);
    assert!(change(chromium, &files, Bar::Shared).is_err());
    assert_eq!(fs::read_to_string(good).unwrap(), "{}");
    assert_eq!(chromium.state(&files, &Running::default()), None);
}

#[test]
fn firefox_has_the_line_once() {
    let firefox = app("Firefox");
    let text = "// Mozilla\n\nuser_pref(\"a\", \"x\");\nuser_pref(\"browser.tabs.inTitlebar\", 1);\nuser_pref(\"b\", 2);\n";
    assert_eq!(firefox.bar(text), Some(Bar::Own));
    let new = firefox.changed(text, Bar::Shared).unwrap();
    assert_eq!(
        new,
        "// Mozilla\n\nuser_pref(\"a\", \"x\");\nuser_pref(\"b\", 2);\nuser_pref(\"browser.tabs.inTitlebar\", 0);\n"
    );
    assert_eq!(firefox.bar(&new), Some(Bar::Shared));
    let none = firefox.changed(&new, Bar::AppDecides).unwrap();
    assert!(!none.contains("inTitlebar") && none.contains("user_pref(\"b\", 2);\n"));
    assert_eq!(firefox.bar(&none), Some(Bar::AppDecides));
}

#[test]
fn an_editor_without_settings_gets_a_file_and_a_link_stays_one() {
    let home = Home::new("editor");
    fs::create_dir_all(home.0.join(".config/Code/User")).unwrap();
    let code = app("Visual Studio Code");
    let files = home.files(code);
    assert_eq!(files.len(), 1);
    change(code, &files, Bar::Shared).unwrap();
    assert_eq!(
        fs::read_to_string(&files[0]).unwrap(),
        "{\n    \"window.titleBarStyle\": \"native\"\n}"
    );

    let real = home.file("dotfiles/cursor.json", "{\n    // mine\n    \"a\": 1,\n}\n");
    fs::create_dir_all(home.0.join(".config/Cursor/User")).unwrap();
    std::os::unix::fs::symlink(&real, home.0.join(".config/Cursor/User/settings.json")).unwrap();
    let cursor = app("Cursor");
    let files = home.files(cursor);
    change(cursor, &files, Bar::Shared).unwrap();
    assert!(files[0].is_symlink());
    let text = fs::read_to_string(real).unwrap();
    assert!(text.contains("// mine") && text.contains("\"native\","));
}

#[test]
fn an_app_that_is_not_there_is_not_shown() {
    let home = Home::new("none");
    for app in APPS {
        let files = home.files(app);
        assert!(files.is_empty());
        assert_eq!(app.state(&files, &Running::default()), None);
    }
}
