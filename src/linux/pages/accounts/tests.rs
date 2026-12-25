use super::*;

fn person(uid: u32, admin: bool) -> Account {
    Account {
        uid,
        admin,
        local: true,
        ..Account::default()
    }
}

#[test]
fn the_last_administrator_stays_one_and_stays() {
    let mut everyone = vec![person(1, true), person(2, false)];
    assert!(keeps_admin(&everyone, &everyone[0]).is_some());
    assert!(keeps_admin(&everyone, &everyone[1]).is_none());
    assert!(keeps_account(&everyone, 2, &everyone[0]).is_some());
    assert!(keeps_account(&everyone, 1, &everyone[1]).is_none());
    // Nobody removes the account they are using.
    everyone[1].admin = true;
    assert!(keeps_account(&everyone, 1, &everyone[0]).is_some());
    assert!(keeps_admin(&everyone, &everyone[0]).is_none());
    // One who has not chosen a password yet does not count.
    everyone[1].password_mode = SET_AT_LOGIN;
    assert!(keeps_admin(&everyone, &everyone[0]).is_some());
    assert!(keeps_account(&everyone, 1, &everyone[1]).is_none());
    everyone[1].password_mode = REGULAR;
    everyone[1].locked = true;
    assert!(keeps_admin(&everyone, &everyone[0]).is_some());
}

#[test]
fn accounts_in_use_or_managed_elsewhere_stay() {
    let mut everyone = vec![person(1, true), person(2, false)];
    everyone[1].signed_in = true;
    assert!(keeps_account(&everyone, 1, &everyone[1]).is_some());
    everyone[1].signed_in = false;
    everyone[1].local = false;
    assert!(keeps_account(&everyone, 1, &everyone[1]).is_some());
}

#[test]
fn user_names_follow_useradd() {
    for good in ["ann", "Ann.B", "a_1-x$", "_svc", "0day", "0xyz"] {
        assert_eq!(name_problem(good), None, "{good}");
    }
    for bad in [
        "",
        "-a",
        "+a",
        "~a",
        "a b",
        "a:b",
        "a,b",
        "a/b",
        "a\n",
        "12",
        "0x1F",
        ".",
        "..",
        "abcdefghijklmnopqrstuvwxyzabcdefg",
    ] {
        assert!(name_problem(bad).is_some(), "{bad}");
    }
    assert_eq!(group_problem("photo-club"), None);
    for bad in ["", "-x", "Photo", "a b", "9a"] {
        assert!(group_problem(bad).is_some(), "{bad}");
    }
}

#[test]
fn personal_and_administrator_groups_are_not_listed() {
    let group = "root:x:0:\nsudo:x:27:ann\nann:x:1000:\nlp:x:7:ann,bo\nclub:x:1002:bo\n";
    let passwd = "ann:x:1000:1000::/home/ann:/bin/bash\n";
    let (list, members) = groups(group, passwd);
    assert_eq!(
        list,
        [
            Group {
                name: "club".into(),
                own: true
            },
            Group {
                name: "lp".into(),
                own: false
            }
        ]
    );
    assert_eq!(members.len(), 3);
}

#[test]
fn a_picture_is_cut_square_and_made_small() {
    let folder = std::env::temp_dir();
    let from = folder.join(format!("accounts-{}-from.png", std::process::id()));
    let to = folder.join(format!("accounts-{}-to.png", std::process::id()));
    image::RgbaImage::new(600, 300).save(&from).unwrap();
    square(&from, &to).unwrap();
    assert_eq!(image::image_dimensions(&to).unwrap(), (255, 255));
    assert_eq!(
        shown(to.to_str().unwrap()).unwrap().pixels.len(),
        48 * 48 * 4
    );
    std::fs::remove_file(from).unwrap();
    std::fs::remove_file(to).unwrap();
}

#[test]
fn only_an_ordinary_file_is_read_as_a_picture() {
    let folder = std::env::temp_dir().join(format!("account-picture-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = |name: &str| folder.join(name).to_str().unwrap().to_owned();
    image::RgbaImage::new(4, 4).save(path("face.png")).unwrap();
    // The same picture, and more after it than a picture has.
    std::fs::copy(path("face.png"), path("large.png")).unwrap();
    let large = OpenOptions::new().write(true).open(path("large.png"));
    large.unwrap().set_len(LARGEST_PICTURE + 1).unwrap();
    control::run("mkfifo", &[&path("pipe")], Duration::from_secs(5)).unwrap();

    let (sender, answer) = std::sync::mpsc::channel();
    let paths = ["face.png", "large.png", "pipe"].map(path);
    std::thread::spawn(move || {
        let _ = sender.send(paths.map(|path| shown(&path).is_some()));
    });
    let answer = answer.recv_timeout(Duration::from_secs(5));
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(answer, Ok([true, false, false]));
}
