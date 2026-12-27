//! Tries setup in a folder of its own.
use super::*;

pub fn verify() -> Result<(), String> {
    with_fixture("setup-check", |fixture| {
        let (source, root, programs) = (
            fixture.join("package"),
            fixture.join("install"),
            fixture.join("Start Menu"),
        );
        for path in [&source, &root, &programs] {
            fs::create_dir(path).map_err(|error| describe(path, error))?;
        }
        let exe = fs::read(std::env::current_exe().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let write = |path: &Path, bytes: &[u8]| {
            fs::write(path, bytes).map_err(|error| describe(path, error))
        };
        for name in APPS {
            write(&source.join(name), &exe)?;
        }
        write(&source.join(README), b"fixture one")?;
        let notices = source.join(NOTICES);
        fs::create_dir(&notices).map_err(|error| describe(&notices, error))?;
        write(&notices.join("LICENSE.txt"), b"fixture notice")?;
        let tools = root.join("Tools");
        fs::create_dir(&tools).map_err(|error| describe(&tools, error))?;
        write(&tools.join("keep.txt"), b"existing tool")?;
        install_to(&source, &root, &programs)?;
        if shellwiz::signin::verify_installation(&root)? != root.join("ShellWiz.exe") {
            return Err("The Setup fixture could not verify the sign-in target.".into());
        }
        write(&source.join(README), b"fixture two")?;
        install_to(&source, &root, &programs)?;
        let read = |path: &Path| fs::read(path).map_err(|error| describe(path, error));
        if read(&root.join(README))? != b"fixture two"
            || read(&tools.join("keep.txt"))? != b"existing tool"
            || !programs.join(PRODUCT).join("ShellWiz.lnk").is_file()
        {
            return Err(
                "The setup fixture did not publish the package and preserve existing tools.".into(),
            );
        }

        let pkg_exe = source.join("FileWiz.exe");
        let target = root.join("ShellWiz.exe");
        write(&target, b"tampered shell")?;
        if shellwiz::signin::verify_installation(&root).is_ok() {
            return Err("The Setup fixture accepted a changed sign-in target.".into());
        }
        write(&target, &exe)?;
        write(&pkg_exe, b"invalid package")?;
        if install_to(&source, &root, &programs).is_ok() || read(&root.join("FileWiz.exe"))? != exe
        {
            return Err(
                "Setup did not preserve the previous executable after validation failed.".into(),
            );
        }
        write(&pkg_exe, &exe)?;
        write(&root.join("KeyWiz.exe"), b"outside setup")?;
        if install_to(&source, &root, &programs).is_ok()
            || read(&root.join("KeyWiz.exe"))? != b"outside setup"
        {
            return Err("Setup accepted an unrelated application collision in the fixture.".into());
        }

        let first = fixture.join("rollback-first");
        let second = fixture.join("rollback-second");
        let backup = fixture.join("rollback-backup");
        write(&first, b"previous")?;
        write(&second, b"staged")?;
        let mut transaction = Publish::default();
        transaction.replace(second, first.clone(), Some(backup))?;
        if transaction
            .replace(fixture.join("missing"), fixture.join("unused"), None)
            .is_ok()
            || !transaction.rollback().is_empty()
            || read(&first)? != b"previous"
        {
            return Err(
                "Setup did not restore the previous file after an interrupted publish.".into(),
            );
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use std::os::windows::fs::OpenOptionsExt;

    /// A package, an empty install folder and a Start menu.
    fn package(fixture: &Path) -> Result<(PathBuf, PathBuf, PathBuf), String> {
        let (source, root, programs) = (
            fixture.join("package"),
            fixture.join("install"),
            fixture.join("Start Menu"),
        );
        for path in [&source, &source.join(NOTICES), &root, &programs] {
            fs::create_dir(path).map_err(|error| describe(path, error))?;
        }
        // Any small program will do. This one is on every Windows.
        let windows = std::env::var_os("SystemRoot").ok_or("Windows has no folder.")?;
        let exe = PathBuf::from(windows).join(r"System32\where.exe");
        for name in APPS {
            fs::copy(&exe, source.join(name)).map_err(|error| error.to_string())?;
        }
        for path in [
            source.join(README),
            source.join(NOTICES).join("LICENSE.txt"),
        ] {
            fs::write(path, b"one").map_err(|error| error.to_string())?;
        }
        Ok((source, root, programs))
    }

    fn readme(folder: &Path) -> Vec<u8> {
        fs::read(folder.join(README)).unwrap()
    }

    #[test]
    fn the_version_before_comes_back_also_after_a_restart() {
        with_fixture("way-back", |fixture| {
            let (source, root, programs) = package(fixture)?;
            install_to(&source, &root, &programs)?;
            assert!(reopen(&root, &programs).is_err());
            for restarted in [false, true] {
                fs::write(source.join(README), b"two").unwrap();
                let placed = place(&source, &root, &programs)?;
                assert_eq!(readme(&root), b"two");
                let placed = if restarted {
                    drop(placed);
                    let found = reopen(&root, &programs)?;
                    assert!(found.whole());
                    found
                } else {
                    placed
                };
                placed.undo()?;
                assert_eq!(readme(&root), b"one");
                assert!(!root.join(SCRATCH).exists());
                assert!(!programs.join(SCRATCH).exists());
                shellwiz::signin::verify_installation(&root)?;
                // The way is free for the next one.
                place(&source, &root, &programs)?.undo()?;
            }
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn setup_that_was_stopped_halfway_does_not_lose_the_version_before() {
        with_fixture("halfway", |fixture| {
            let (source, root, programs) = package(fixture)?;
            install_to(&source, &root, &programs)?;
            fs::write(source.join(README), b"two").unwrap();
            drop(place(&source, &root, &programs)?);
            // As if the last program and the record had not come yet.
            let stage = root.join(SCRATCH).join("new");
            for name in ["KeyWiz.exe", MANIFEST] {
                fs::rename(root.join(name), stage.join(name)).unwrap();
            }
            let found = reopen(&root, &programs)?;
            assert!(!found.whole());
            drop(found);
            fs::write(source.join("KeyWiz.exe"), b"damaged").unwrap();
            assert!(install_to(&source, &root, &programs).is_err());
            assert_eq!(readme(&root), b"one");
            shellwiz::signin::verify_installation(&root)?;
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn only_what_setup_installed_is_removed() {
        with_fixture("remove", |fixture| {
            let (source, root, programs) = package(fixture)?;
            assert!(remove(&root, &programs).is_err());
            install_to(&source, &root, &programs)?;
            fs::create_dir(root.join("Tools")).unwrap();
            fs::write(root.join("Tools").join("keep.txt"), b"tool").unwrap();
            fs::write(root.join(README), b"my notes").unwrap();
            let left = remove(&root, &programs)?;
            assert_eq!(left, [root.join(README).display().to_string()]);
            assert_eq!(readme(&root), b"my notes");
            assert!(root.join("Tools").join("keep.txt").is_file());
            for name in APPS.iter().chain([&MANIFEST, &NOTICES]) {
                assert!(!root.join(name).exists(), "{name}");
            }
            assert!(!programs.join(PRODUCT).exists());

            // With nothing else in it, the folder goes too. A waiting way back goes with it.
            fs::remove_dir_all(&root).unwrap();
            install_to(&source, &root, &programs)?;
            fs::write(source.join(README), b"two").unwrap();
            drop(place(&source, &root, &programs)?);
            assert!(remove(&root, &programs)?.is_empty());
            assert!(!root.exists() && !programs.join(SCRATCH).exists());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn a_program_in_use_stops_setup_before_anything_moves() {
        with_fixture("in-use", |fixture| {
            let (source, root, programs) = package(fixture)?;
            let installed = root.join("ShellWiz.exe");
            fs::write(&installed, b"old").map_err(|error| error.to_string())?;
            // Others may only read, as with a program that is running.
            let _held = fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(&installed)
                .map_err(|error| error.to_string())?;
            let refused = install_to(&source, &root, &programs);
            assert!(refused.is_err_and(|error| error.starts_with("Close ShellWiz")));
            assert!(!root.join(SCRATCH).exists());
            Ok(())
        })
        .unwrap();
    }
}
