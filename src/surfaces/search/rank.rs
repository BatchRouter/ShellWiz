//! How well a name fits what was typed.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::surfaces) enum MatchRank {
    Exact,
    Prefix,
    WordPrefix,
    Contains,
    Initials,
    Typo,
}

pub(in crate::surfaces) struct SearchQuery {
    text: String,
    terms: Vec<String>,
    pub(in crate::surfaces) compact: Vec<char>,
}

impl SearchQuery {
    pub(in crate::surfaces) fn new(query: &str) -> Self {
        let text = query.to_lowercase();
        let terms: Vec<String> = text
            .split_whitespace()
            .map(|term| {
                term.chars()
                    .filter(|character| character.is_alphanumeric())
                    .collect()
            })
            .filter(|term: &String| !term.is_empty())
            .collect();
        let compact = terms.iter().flat_map(|term| term.chars()).collect();
        Self {
            text,
            terms,
            compact,
        }
    }

    /// Whether a title has one of the words, or could be meant by them.
    pub(in crate::surfaces) fn touches(&self, title: &str) -> bool {
        self.rank(title, true).is_some()
            || search_words(title).iter().any(|word| {
                let starts = |term: &String| word.starts_with(term);
                self.terms.iter().any(starts)
            })
    }

    /// How well a title fits, or else other words for the same thing.
    pub(in crate::surfaces) fn rank_words(&self, title: &str, words: &str) -> Option<MatchRank> {
        self.rank(title, true).or_else(|| {
            let words = words.to_lowercase();
            self.text
                .split_whitespace()
                .all(|term| words.split_whitespace().any(|word| word.starts_with(term)))
                .then_some(MatchRank::Contains)
        })
    }

    pub(in crate::surfaces) fn rank(&self, label: &str, fuzzy: bool) -> Option<MatchRank> {
        let lowered = label.to_lowercase();
        if lowered == self.text {
            return Some(MatchRank::Exact);
        }
        if lowered.starts_with(&self.text) {
            return Some(MatchRank::Prefix);
        }
        let words = search_words(label);
        if !self.compact.is_empty()
            && self
                .compact
                .iter()
                .copied()
                .eq(words.iter().flat_map(|word| word.chars()))
        {
            return Some(MatchRank::Exact);
        }
        if self.terms.len() == 1 && words.iter().any(|word| word.starts_with(&self.terms[0])) {
            return Some(MatchRank::WordPrefix);
        }
        if self
            .text
            .split_whitespace()
            .all(|word| lowered.contains(word))
        {
            return Some(MatchRank::Contains);
        }
        if !self.terms.is_empty() && ordered_terms(&self.terms, &words) {
            return Some(MatchRank::Initials);
        }
        if fuzzy && self.compact.len() >= 4 {
            let full_name: Vec<char> = words.iter().flat_map(|word| word.chars()).collect();
            let candidates = lowered.split(|character: char| !character.is_alphanumeric());
            if one_edit(&self.compact, &full_name)
                || candidates
                    .filter(|word| !word.is_empty())
                    .any(|word| one_edit(&self.compact, &word.chars().collect::<Vec<_>>()))
            {
                return Some(MatchRank::Typo);
            }
        }
        None
    }
}

fn search_words(label: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut word = String::new();
    let mut previous_lowercase = false;
    for character in label.chars() {
        if (!character.is_alphanumeric() || (character.is_uppercase() && previous_lowercase))
            && !word.is_empty()
        {
            parts.push(std::mem::take(&mut word));
        }
        if character.is_alphanumeric() {
            word.extend(character.to_lowercase());
        }
        previous_lowercase = character.is_lowercase() || character.is_numeric();
    }
    if !word.is_empty() {
        parts.push(word);
    }
    parts
}

fn ordered_terms(terms: &[String], words: &[String]) -> bool {
    let mut after = 0;
    for term in terms {
        let Some(next) = (after..words.len()).find_map(|start| {
            if words[start].starts_with(term) {
                return Some(start + 1);
            }
            let count = term.chars().count();
            let initials = words.get(start..start + count)?;
            (count > 1
                && initials
                    .iter()
                    .zip(term.chars())
                    .all(|(word, initial)| word.starts_with(initial)))
            .then_some(start + count)
        }) else {
            return false;
        };
        after = next;
    }
    true
}

fn one_edit(a: &[char], b: &[char]) -> bool {
    if a.len().min(b.len()) < 4 || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let first = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    match a.len().cmp(&b.len()) {
        std::cmp::Ordering::Less => a[first..] == b[first + 1..],
        std::cmp::Ordering::Greater => a[first + 1..] == b[first..],
        std::cmp::Ordering::Equal => {
            first == a.len()
                || a[first + 1..] == b[first + 1..]
                || (first + 1 < a.len()
                    && a[first] == b[first + 1]
                    && a[first + 1] == b[first]
                    && a[first + 2..] == b[first + 2..])
        }
    }
}
