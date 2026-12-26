//! Which glyphs of the font become one: a flag, a family or a skin tone is
//! several characters and one picture.

use skrifa::{
    FontRef,
    raw::{
        TableProvider,
        tables::gsub::{ExtensionSubtable, LigatureSubstFormat1, SubstitutionLookup},
    },
};
use std::collections::HashMap;

/// For each first glyph, what may follow and what that makes.
type Lookup = HashMap<u16, Vec<(Vec<u16>, u16)>>;

#[derive(Default)]
pub struct Ligatures(Vec<Lookup>);

fn add(lookup: &mut Lookup, table: &LigatureSubstFormat1<'_>) {
    let Ok(coverage) = table.coverage() else {
        return;
    };
    for (first, set) in coverage.iter().zip(table.ligature_sets().iter()) {
        let Ok(set) = set else { continue };
        for ligature in set.ligatures().iter().flatten() {
            let rest = ligature.component_glyph_ids();
            let rest = rest.iter().map(|glyph| glyph.get().to_u16()).collect();
            let made = ligature.ligature_glyph().to_u16();
            lookup.entry(first.to_u16()).or_default().push((rest, made));
        }
    }
}

impl Ligatures {
    pub fn read(font: &FontRef<'_>) -> Self {
        let lookups = font.gsub().and_then(|gsub| gsub.lookup_list());
        let Ok(lookups) = lookups else {
            return Self::default();
        };
        let mut all = Vec::new();
        for found in lookups.lookups().iter().flatten() {
            let mut lookup = Lookup::new();
            match found {
                SubstitutionLookup::Ligature(table) => {
                    for part in table.subtables().iter().flatten() {
                        add(&mut lookup, &part);
                    }
                }
                SubstitutionLookup::Extension(table) => {
                    for part in table.subtables().iter().flatten() {
                        if let ExtensionSubtable::Ligature(part) = part
                            && let Ok(part) = part.extension()
                        {
                            add(&mut lookup, &part);
                        }
                    }
                }
                _ => {}
            }
            if !lookup.is_empty() {
                all.push(lookup);
            }
        }
        Self(all)
    }

    /// The one glyph that these become, if they become one.
    pub fn join(&self, mut glyphs: Vec<u16>) -> Option<u16> {
        for lookup in &self.0 {
            if glyphs.len() < 2 {
                break;
            }
            let mut at = 0;
            while at < glyphs.len() {
                // The longest one that fits.
                let fits = lookup.get(&glyphs[at]).and_then(|all| {
                    let fits = all
                        .iter()
                        .filter(|(rest, _)| glyphs[at + 1..].starts_with(rest));
                    fits.max_by_key(|(rest, _)| rest.len())
                });
                if let Some((rest, made)) = fits {
                    glyphs.splice(at..=at + rest.len(), [*made]);
                }
                at += 1;
            }
        }
        match glyphs[..] {
            [glyph] => Some(glyph),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_join_in_the_order_of_the_font() {
        let first = Lookup::from([(1, vec![(vec![2], 10), (vec![2, 3], 11)])]);
        let then = Lookup::from([(11, vec![(vec![4], 20)])]);
        let font = Ligatures(vec![first, then]);
        assert_eq!(font.join(vec![1]), Some(1));
        assert_eq!(font.join(vec![1, 2]), Some(10));
        assert_eq!(font.join(vec![1, 2, 3, 4]), Some(20));
        assert_eq!(font.join(vec![1, 5]), None);
        assert_eq!(font.join(vec![]), None);
    }
}
