//! What a display says about itself (EDID).

use crate::arrange::Known;

/// Fills in maker, model and serial number, as far as they are there.
pub fn read(data: &[u8], known: &mut Known) {
    let Some(maker) = data.get(8..10) else { return };
    let letters = u16::from_be_bytes([maker[0], maker[1]]);
    known.maker = [10, 5, 0]
        .map(|shift| (letters >> shift & 31) as u8)
        .into_iter()
        .filter(|letter| (1..=26).contains(letter))
        .map(|letter| char::from(b'A' - 1 + letter))
        .collect();
    let text = |tag: u8| {
        // Four blocks of 18 bytes follow the first 54.
        let blocks = data.get(54..126)?.as_chunks::<18>().0;
        let block = blocks
            .iter()
            .find(|block| block[..3] == [0; 3] && block[3] == tag)?;
        let text = block[5..].iter().take_while(|byte| **byte != b'\n');
        let text: String = text
            .filter(|byte| byte.is_ascii_graphic() || **byte == b' ')
            .map(|byte| char::from(*byte))
            .collect();
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    };
    let number = |at: usize, length: usize| {
        let bytes = data.get(at..at + length)?;
        let number = bytes
            .iter()
            .rev()
            .fold(0u32, |all, byte| all << 8 | u32::from(*byte));
        (number != 0).then_some(number)
    };
    let model = || number(10, 2).map(|number| format!("{number:04X}"));
    known.model = text(0xFC).or_else(model).unwrap_or_default();
    let serial = || number(12, 4).map(|number| number.to_string());
    known.serial = text(0xFF).or_else(serial).unwrap_or_default();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> Vec<u8> {
        let mut data = vec![0; 128];
        // "DEL", model 0x40F1, number 7.
        data[8..16].copy_from_slice(&[0x10, 0xAC, 0xF1, 0x40, 7, 0, 0, 0]);
        data
    }

    #[test]
    fn a_display_tells_its_name() {
        let mut data = data();
        data[54..72].copy_from_slice(b"\0\0\0\xFC\0Desk 27\n     ");
        data[72..90].copy_from_slice(b"\0\0\0\xFF\0A1B2C3\n      ");
        let mut known = Known::default();
        read(&data, &mut known);
        assert_eq!(
            (
                known.maker.as_str(),
                known.model.as_str(),
                known.serial.as_str()
            ),
            ("DEL", "Desk 27", "A1B2C3")
        );
    }

    #[test]
    fn numbers_stand_in_for_missing_names() {
        let mut known = Known::default();
        read(&data(), &mut known);
        assert_eq!((known.model.as_str(), known.serial.as_str()), ("40F1", "7"));
        read(&[], &mut known);
        read(&[0; 20], &mut known);
        assert_eq!((known.maker.as_str(), known.model.as_str()), ("", ""));
    }
}
