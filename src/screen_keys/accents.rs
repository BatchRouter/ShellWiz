//! The other forms of a letter, which a long press offers.

const SMALL: &[(char, &str)] = &[
    ('a', "áàâäåãæāą"),
    ('c', "çćč"),
    ('d', "ďđð"),
    ('e', "éèêëēėęě"),
    ('g', "ğ"),
    ('i', "íìîïīįı"),
    ('l', "łľ"),
    ('n', "ñńň"),
    ('o', "óòôöõøœō"),
    ('r', "ř"),
    ('s', "śšşß"),
    ('t', "ťţþ"),
    ('u', "úùûüūůű"),
    ('y', "ýÿ"),
    ('z', "źżž"),
    ('α', "ά"),
    ('ε', "έ"),
    ('η', "ή"),
    ('ι', "ίϊΐ"),
    ('ο', "ό"),
    ('υ', "ύϋΰ"),
    ('ω', "ώ"),
];

/// Those of this letter, in the same case.
pub fn of(letter: char) -> Vec<char> {
    let small = letter.to_lowercase().next().unwrap_or(letter);
    let found = SMALL.iter().find(|(own, _)| *own == small);
    let others = found.map_or("", |(_, others)| others).chars();
    if small == letter {
        return others.collect();
    }
    others
        .filter_map(|other| {
            let mut large = other.to_uppercase();
            let first = large.next()?;
            // A letter that becomes two, such as ß, has no large form here.
            large.next().is_none().then_some(first)
        })
        .collect()
}
