use super::*;
use std::os::unix::fs::PermissionsExt;

const MENU: &str = r#"set default="0"
function recordfail {
  set recordfail=1
}
menuentry 'Linux Mint 22.3' --class linuxmint $menuentry_id_option 'gnulinux-simple-aa' {
	recordfail
	if [ x$grub_platform = xxen ]; then insmod xzio; fi
	linux	/boot/vmlinuz-6.8.0-50-generic root=UUID=aa ro quiet
	initrd	/boot/initrd.img-6.8.0-50-generic
}
submenu 'Advanced options for Linux Mint 22.3' $menuentry_id_option 'gnulinux-advanced-aa' {
	menuentry 'Linux Mint 22.3, with Linux 6.8.0-40' --class os $menuentry_id_option 'gnulinux-6.8.0-40-advanced-aa' {
		linux	/boot/vmlinuz-6.8.0-40-generic root=UUID=aa ro
	}
	menuentry 'Linux Mint 22.3, with Linux 6.8.0-40 (recovery mode)' $menuentry_id_option 'gnulinux-6.8.0-40-recovery-aa' {
		linux	/boot/vmlinuz-6.8.0-40-generic root=UUID=aa ro single
	}
}
menuentry 'Memory test' $menuentry_id_option 'memtest86+' {
	linux	/boot/memtest86+x64.bin
}
menuentry 'Sam'\''s Windows (on /dev/sda1)' --class windows $menuentry_id_option 'osprober-efi-6A3F' {
	chainloader /EFI/Microsoft/Boot/bootmgfw.efi
}
menuentry 'UEFI Firmware Settings' $menuentry_id_option 'uefi-firmware' {
	fwsetup
}
menuentry 'By hand' {
	chainloader +1
}
menuentry 'Odd' $menuentry_id_option 'a"; reboot' {
	true
}
"#;

const SETTINGS: &str = "# How the computer starts.\nGRUB_DEFAULT=0\nGRUB_TIMEOUT_STYLE=hidden\nGRUB_TIMEOUT=0\nGRUB_CMDLINE_LINUX=\"\"\n";

/// Stands in for `grub-mkconfig`: copies `made` with the settings on top.
const MAKE: &str = r##"#!/bin/sh
root=$(dirname "$(dirname "$(dirname "$(readlink -f "$0")")")")
[ -e "$root/broken" ] && { echo "/usr/sbin/grub-probe: no such drive" >&2; exit 1; }
. "$root/etc/default/grub"
{ echo "# $GRUB_TIMEOUT_STYLE $GRUB_TIMEOUT $GRUB_DEFAULT $GRUB_SAVEDEFAULT"; cat "$root/made"; } > "$2"
"##;

struct Computer(PathBuf);

impl Computer {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("wiz-boot-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for folder in ["etc/default/grub.d", "boot/grub", "usr/sbin"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        let computer = Self(fs::canonicalize(root).unwrap());
        computer.write("etc/default/grub", SETTINGS);
        computer.write("boot/grub/grub.cfg", MENU);
        computer.write("boot/vmlinuz-6.8.0-50-generic", "kernel");
        computer.write("made", MENU);
        computer.tool("grub-mkconfig", MAKE);
        computer.tool("grub-script-check", "#!/bin/sh\n! grep -q mistake \"$1\"\n");
        computer.tool(
            "grub-editenv",
            "#!/bin/sh\nf=$1; [ \"$2\" = set ] && echo \"$3\" > \"$f\" || : > \"$f\"\n",
        );
        computer
    }

    fn write(&self, path: &str, text: &str) {
        fs::write(self.0.join(path), text).unwrap();
    }

    fn text(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap()
    }

    fn tool(&self, name: &str, text: &str) {
        let path = self.0.join("usr/sbin").join(name);
        fs::write(&path, text).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn status(&self) -> Status {
        status(&self.0, true).unwrap()
    }

    fn run(&self, arguments: &[&str]) -> Result<String, String> {
        let path = format!("PATH={}/usr/sbin:/usr/bin:/bin", self.0.display());
        let arguments: Vec<_> = [path.as_str(), "/bin/sh"]
            .iter()
            .chain(arguments)
            .copied()
            .collect();
        control::run("env", &arguments, Duration::from_secs(20))
    }

    fn save(&self, choice: &Choice, fewer: bool) -> Result<Saved, String> {
        save_with(&self.0, &self.status(), choice, fewer, |arguments| {
            self.run(arguments)
        })
    }

    /// Saving fails with this sentence, and leaves every file as it was.
    #[track_caller]
    fn refuses(&self, choice: &Choice, sentence: &str) {
        let before = [
            self.text("etc/default/grub"),
            self.text("boot/grub/grub.cfg"),
        ];
        let error = self.save(choice, false).unwrap_err();
        assert!(error.contains(sentence), "{error}");
        self.unchanged(before);
    }

    #[track_caller]
    fn unchanged(&self, before: [String; 2]) {
        let after = [
            self.text("etc/default/grub"),
            self.text("boot/grub/grub.cfg"),
        ];
        assert_eq!(before, after);
        self.tidy();
    }

    /// Nothing of the work is left behind.
    #[track_caller]
    fn tidy(&self) {
        for (folder, count) in [("etc/default", 2), ("boot/grub", 1)] {
            let files: Vec<_> = fs::read_dir(self.0.join(folder)).unwrap().collect();
            assert_eq!(files.len(), count, "{files:?}");
        }
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn windows() -> Choice {
    Choice {
        start: Start::Other("osprober-efi-6A3F".into()),
        shown: true,
        wait: Some(10),
    }
}

#[test]
fn the_list_is_read_with_its_groups_and_kinds() {
    let entries = menu::entries(MENU);
    let found: Vec<_> = entries
        .iter()
        .map(|entry| (entry.title.as_str(), entry.id.as_str(), entry.kind))
        .collect();
    assert_eq!(
        found,
        [
            ("Linux Mint 22.3", "gnulinux-simple-aa", Kind::System),
            (
                "Linux Mint 22.3, with Linux 6.8.0-40",
                "gnulinux-advanced-aa>gnulinux-6.8.0-40-advanced-aa",
                Kind::Older
            ),
            (
                "Linux Mint 22.3, with Linux 6.8.0-40 (recovery mode)",
                "gnulinux-advanced-aa>gnulinux-6.8.0-40-recovery-aa",
                Kind::Recovery
            ),
            ("Memory test", "memtest86+", Kind::Tool),
            ("Sam's Windows", "osprober-efi-6A3F", Kind::System),
            ("UEFI Firmware Settings", "uefi-firmware", Kind::Tool),
        ]
    );
}

#[test]
fn two_systems_with_one_name_keep_their_drives() {
    let two = MENU.to_owned() + &MENU.replace("sda1", "sdb1").replace("6A3F", "7B40");
    let titles: Vec<_> = menu::entries(&two)
        .into_iter()
        .filter(|entry| entry.id.starts_with("osprober"))
        .map(|entry| entry.title)
        .collect();
    let drives = [
        "Sam's Windows (on /dev/sda1)",
        "Sam's Windows (on /dev/sdb1)",
    ];
    assert_eq!(titles, drives);
}

#[test]
fn only_the_lines_with_names_are_read_as_administrator() {
    let computer = Computer::new("list");
    computer.write(
        "boot/grub/grub.cfg",
        &format!("password_pbkdf2 sam secret\n{MENU}"),
    );
    let printed = computer
        .run(&["-c", LIST, "list", &base(&computer.0)])
        .unwrap();
    assert!(!printed.contains("secret") && !printed.contains("vmlinuz"));
    assert_eq!(menu::entries(&printed), menu::entries(MENU));
}

#[test]
fn a_setting_changes_where_it_counts_and_the_rest_stays() {
    let text = "# GRUB_DEFAULT=9\nGRUB_DEFAULT=1\nexport GRUB_DEFAULT=2\nGRUB_DEFAULT_BUTTON=3";
    assert_eq!(
        set(text, "GRUB_DEFAULT", "a>b"),
        "# GRUB_DEFAULT=9\nGRUB_DEFAULT=1\nGRUB_DEFAULT=\"a>b\"\nGRUB_DEFAULT_BUTTON=3\n"
    );
    assert_eq!(set("", "GRUB_TIMEOUT", "5"), "GRUB_TIMEOUT=5\n");
}

#[test]
fn a_choice_is_saved_and_read_back() {
    let computer = Computer::new("saved");
    let status = computer.status();
    let hidden = Choice {
        start: Start::First,
        shown: false,
        wait: Some(0),
    };
    assert_eq!(status.choice, hidden);
    assert_eq!(computer.save(&windows(), false), Ok(Saved::Done));
    assert_eq!(computer.status().choice, windows());
    let menu = computer.text("boot/grub/grub.cfg");
    assert!(menu.starts_with("# menu 10 osprober-efi-6A3F \n"), "{menu}");
    let settings = computer.text("etc/default/grub");
    assert!(settings.starts_with("# How the computer starts.\n"));
    assert!(settings.contains("GRUB_CMDLINE_LINUX=\"\"\n"));
    computer.tidy();

    let last = Choice {
        start: Start::Last,
        shown: true,
        wait: None,
    };
    assert_eq!(computer.save(&last, false), Ok(Saved::Done));
    assert_eq!(computer.status().choice, last);
    assert!(
        computer
            .text("etc/default/grub")
            .contains("GRUB_SAVEDEFAULT=true")
    );
    assert_eq!(computer.save(&hidden, false), Ok(Saved::Done));
    let settings = computer.text("etc/default/grub");
    assert!(settings.contains("GRUB_SAVEDEFAULT=false") && settings.contains("GRUB_TIMEOUT=0"));
    computer.tidy();
}

#[test]
fn what_was_not_changed_stays_as_it_is_written_down() {
    let computer = Computer::new("kept");
    computer.write("etc/default/grub", "GRUB_TIMEOUT=2.5\nGRUB_DEFAULT=2\n");
    let mut choice = computer.status().choice;
    assert_eq!(choice.start, Start::Other("2".into()));
    choice.start = Start::First;
    let (text, wanted) = plan(&computer.status(), &choice);
    assert_eq!(text, "GRUB_TIMEOUT=2.5\nGRUB_DEFAULT=0\n");
    assert_eq!(wanted, "|2.5|0|");
}

#[test]
fn nothing_is_saved_that_could_not_start() {
    let computer = Computer::new("refused");
    fs::rename(
        computer.0.join("boot/vmlinuz-6.8.0-50-generic"),
        computer.0.join("boot/gone"),
    )
    .unwrap();
    computer.refuses(&windows(), "could not start this system");
    computer.write("boot/vmlinuz-6.8.0-50-generic", "");
    computer.refuses(&windows(), "could not start this system");
    computer.write("boot/vmlinuz-6.8.0-50-generic", "kernel");

    computer.write("broken", "");
    computer.refuses(&windows(), "The new list could not be made.");
    fs::remove_file(computer.0.join("broken")).unwrap();

    computer.write("made", &format!("{MENU}# mistake\n"));
    computer.refuses(&windows(), "has a mistake");
    computer.write("made", MENU);

    let gone = Choice {
        start: Start::Other("gnulinux-advanced-aa>gnulinux-5".into()),
        ..windows()
    };
    computer.refuses(&gone, "not in the new list");

    computer.write("etc/default/grub.d/50-other.cfg", "GRUB_TIMEOUT=30\n");
    computer.refuses(&windows(), "Another file in /etc/default/grub.d");
}

#[test]
fn a_change_from_elsewhere_is_not_overwritten() {
    let computer = Computer::new("raced");
    let status = computer.status();
    let newer = format!("{SETTINGS}GRUB_THEME=x\n");
    computer.write("etc/default/grub", &newer);
    let error = save_with(&computer.0, &status, &windows(), false, |arguments| {
        computer.run(arguments)
    })
    .unwrap_err();
    assert!(error.contains("Something else changed"), "{error}");
    computer.unchanged([newer, MENU.into()]);
}

#[test]
fn a_system_that_would_leave_the_list_is_named_first() {
    let computer = Computer::new("lost");
    let without = MENU.replace("osprober-efi-6A3F", "osprober-efi-OTHER");
    computer.write("made", &without);
    let choice = Choice {
        start: Start::First,
        ..windows()
    };
    let lost = Saved::Lost(vec!["Sam's Windows (on /dev/sda1)".into()]);
    assert_eq!(computer.save(&choice, false), Ok(lost));
    computer.unchanged([SETTINGS.into(), MENU.into()]);
    assert_eq!(computer.save(&choice, true), Ok(Saved::Done));
    assert!(computer.text("boot/grub/grub.cfg").contains("OTHER"));
}

#[test]
fn systems_in_files_of_their_own_count_as_well() {
    let computer = Computer::new("files");
    computer.write("made", "insmod blscfg\nblscfg\n");
    computer.write("boot/grub/grub.cfg", "blscfg\n");
    let choice = Choice {
        start: Start::First,
        ..windows()
    };
    computer.refuses(&choice, "could not start this system");
    fs::create_dir_all(computer.0.join("boot/loader/entries")).unwrap();
    computer.write("boot/loader/entries/a.conf", "title Fedora\n");
    assert_eq!(computer.save(&choice, false), Ok(Saved::Done));
}

#[test]
fn one_start_can_be_another_system() {
    let computer = Computer::new("once");
    let base = base(&computer.0);
    let run = |id: &str| computer.run(&["-c", NEXT, "once", &base, id]);
    run("osprober-efi-6A3F").unwrap();
    assert_eq!(computer.status().next.as_deref(), Some("osprober-efi-6A3F"));
    run("").unwrap();
    assert_eq!(computer.status().next, None);
    assert!(run("osprober-efi-GONE").unwrap_err().contains("no longer"));
}

#[test]
fn a_drive_that_grub_cannot_write_to_keeps_no_choice() {
    assert!(writable("ext4", "part\ndisk\n"));
    assert!(writable("vfat", "part\ndisk"));
    for (system, layers) in [
        ("btrfs", "part\ndisk"),
        ("ext4", "lvm\ncrypt\npart\ndisk"),
        ("ext4", "raid1\npart\ndisk"),
        ("", "part"),
    ] {
        assert!(!writable(system, layers), "{system} {layers}");
    }
}
