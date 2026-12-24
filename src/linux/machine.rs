//! System pages that open outside ShellWiz, and the About page's facts.
pub type Links = (&'static str, &'static [(&'static str, &'static str)]);
pub const EXTERNAL: &[Links] = &[];

pub fn open(_id: &str) -> bool {
    false
}

pub fn specs() -> Vec<(&'static str, String)> {
    Vec::new()
}
