//! Which apps run and which files are open, from /proc.
use std::{collections::HashSet, fs, os::unix::fs::MetadataExt};

#[derive(Default, Debug)]
pub struct Running {
    /// Names of programs of the person, as the kernel has them.
    pub programs: HashSet<String>,
    /// Drive and number of every file that one of them has open.
    pub open: HashSet<(u64, u64)>,
}

impl Running {
    pub fn now() -> Self {
        let mut found = Self::default();
        // SAFETY: cannot fail and touches nothing.
        let user = unsafe { libc::getuid() };
        for process in fs::read_dir("/proc").into_iter().flatten().flatten() {
            let path = process.path();
            let number = process.file_name();
            if !number.as_encoded_bytes().iter().all(u8::is_ascii_digit)
                || fs::metadata(&path).map_or(true, |process| process.uid() != user)
            {
                continue;
            }
            if let Ok(name) = fs::read_to_string(path.join("comm")) {
                found.programs.insert(name.trim_end().to_owned());
            }
            if let Ok(program) = fs::read_link(path.join("exe"))
                && let Some(name) = program.file_name().and_then(|name| name.to_str())
            {
                found.programs.insert(name.to_owned());
            }
            for file in fs::read_dir(path.join("fd"))
                .into_iter()
                .flatten()
                .flatten()
            {
                if let Ok(file) = fs::metadata(file.path()) {
                    found.open.insert((file.dev(), file.ino()));
                }
            }
        }
        found
    }

    pub fn any(&self, programs: &[&str]) -> bool {
        programs.iter().any(|name| self.programs.contains(*name))
    }
}
