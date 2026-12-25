//! Which of the kernel's input devices are drawing tablets.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tablet {
    /// Maker and product, as the desktop's settings are named after them.
    pub id: String,
    pub name: String,
    /// The buttons on the tablet itself.
    pub buttons: usize,
}

/// The kernel prints long bit sets as words with the highest first.
fn bits(words: &str) -> impl Fn(usize) -> bool + '_ {
    let width = usize::BITS as usize;
    move |bit| {
        words
            .split_whitespace()
            .rev()
            .nth(bit / width)
            .and_then(|word| usize::from_str_radix(word, 16).ok())
            .is_some_and(|word| word >> (bit % width) & 1 == 1)
    }
}

/// Reads `/proc/bus/input/devices`. A tablet can report a pen.
pub fn tablets(list: &str) -> Vec<Tablet> {
    const PEN: usize = 0x140;
    let mut found = Vec::<Tablet>::new();
    let mut pads = Vec::new();
    for block in list.split("\n\n") {
        let line = |start: &str| block.lines().find_map(|line| line.strip_prefix(start));
        let number = |name: &str| {
            let line = line("I: ")?;
            line.split_whitespace()
                .find_map(|part| part.strip_prefix(name))
        };
        let (Some(vendor), Some(product)) = (number("Vendor="), number("Product=")) else {
            continue;
        };
        let id = format!("{vendor}:{product}");
        let name = line("N: Name=").unwrap_or_default().trim_matches('"');
        let keys = bits(line("B: KEY=").unwrap_or_default());
        if name.ends_with(" Pad") {
            pads.push((id, (0x100..0x140).filter(|&bit| keys(bit)).count()));
        } else if keys(PEN) && found.iter().all(|tablet| tablet.id != id) {
            let name = name.strip_suffix(" Pen").unwrap_or(name);
            found.push(Tablet {
                id,
                name: name.to_owned(),
                buttons: 0,
            });
        }
    }
    for tablet in &mut found {
        if let Some((_, buttons)) = pads.iter().find(|(id, _)| *id == tablet.id) {
            // The settings name them with letters.
            tablet.buttons = (*buttons).min(26);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tablets_are_the_devices_with_a_pen() {
        // Bit 0x140 is the lowest bit of the sixth word, 0x100 of the fifth.
        let list = "I: Bus=0003 Vendor=056a Product=0001\nN: Name=\"Acme Draw Pen\"\n\
                    B: KEY=1 0 0 0 0 0\n\n\
                    I: Bus=0003 Vendor=056a Product=0001\nN: Name=\"Acme Draw Pad\"\n\
                    B: KEY=f 0 0 0 0\n\n\
                    I: Bus=0011 Vendor=0002 Product=0007\nN: Name=\"Touchpad\"\n\
                    B: KEY=420 0 0 0 0 0\n";
        let tablet = Tablet {
            id: "056a:0001".into(),
            name: "Acme Draw".into(),
            buttons: 4,
        };
        assert_eq!(tablets(list), [tablet]);
    }
}
