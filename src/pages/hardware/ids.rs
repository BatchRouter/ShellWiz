//! Names from `pci.ids` and `usb.ids`: makers at the margin, their devices
//! below them after one tab.

/// The maker and the device, as far as the list knows them.
pub fn names<'a>(list: &'a str, maker: &str, device: &str) -> (Option<&'a str>, Option<&'a str>) {
    let mut lines = list.lines();
    let found = lines.find_map(|line| line.strip_prefix(maker)?.strip_prefix("  "));
    if found.is_none() {
        return (None, None);
    }
    let model = lines
        .take_while(|line| line.starts_with('\t') || line.starts_with('#'))
        .find_map(|line| {
            line.strip_prefix('\t')?
                .strip_prefix(device)?
                .strip_prefix("  ")
        });
    (found, model)
}

/// A name a person knows: "Acme Graphics 9".
pub fn name(list: &str, maker: &str, device: &str) -> Option<String> {
    let (maker, model) = names(list, maker, device);
    let model = model?;
    // The marketing name is in brackets when the list has one.
    let model = model
        .split_once('[')
        .and_then(|(_, rest)| rest.split_once(']'))
        .map_or(model, |(name, _)| name);
    let maker = maker?.split([' ', ',']).next()?;
    if model.starts_with(maker) {
        return Some(model.to_owned());
    }
    Some(format!("{maker} {model}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_a_made_up_list() {
        let list = "1111  Other Maker\n\t0002  Wrong\n2222  Acme Corporation, Inc.\n\
                    # a comment\n\t0001  Acme Old\n\t0002  Chip [Graphics 9]\n\t\t2222 0002  Sub\n\
                    3333  Next\n\t0003  Elsewhere\n";
        assert_eq!(name(list, "2222", "0002"), Some("Acme Graphics 9".into()));
        assert_eq!(name(list, "2222", "0001"), Some("Acme Old".into()));
        assert_eq!(name(list, "2222", "0003"), None);
        assert_eq!(name(list, "4444", "0001"), None);
    }
}
