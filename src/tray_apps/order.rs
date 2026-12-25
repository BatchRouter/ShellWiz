//! Which tray icons are on the bar, which are behind the arrow, and in which
//! order. Icons are told apart by the id of their item.
use serde::{Deserialize, Serialize};

/// Far more than a computer has tray icons. Past it, absent ones are forgotten.
const MOST: usize = 256;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Order {
    bar: Vec<String>,
    hidden: Vec<String>,
}

impl Order {
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub(crate) fn empty_bar(&self) -> bool {
        self.bar.is_empty()
    }

    /// The places in `ids` of the icons on the bar and behind the arrow, as
    /// they are shown. One that was never moved is last behind the arrow.
    pub(crate) fn arrange(&self, ids: &[&str]) -> (Vec<usize>, Vec<usize>) {
        let found = |saved: &[String]| -> Vec<usize> {
            saved
                .iter()
                .flat_map(|wanted| (0..ids.len()).filter(move |&at| ids[at] == wanted))
                .collect()
        };
        let bar = found(&self.bar);
        let mut hidden = found(&self.hidden);
        let new = (0..ids.len()).filter(|at| !bar.contains(at) && !hidden.contains(at));
        let new: Vec<usize> = new.collect();
        hidden.extend(new);
        (bar, hidden)
    }

    /// Puts `id` on the bar or behind the arrow, in front of `before` or last.
    /// `ids` are the icons that are there now; absent ones keep their places.
    pub(crate) fn put(&mut self, ids: &[&str], id: &str, on_bar: bool, before: Option<&str>) {
        for &present in ids {
            let known = self
                .bar
                .iter()
                .chain(&self.hidden)
                .any(|one| one == present);
            if !known {
                self.hidden.push(present.to_owned());
            }
        }
        self.bar.retain(|one| one != id);
        self.hidden.retain(|one| one != id);
        let list = if on_bar {
            &mut self.bar
        } else {
            &mut self.hidden
        };
        let at = before
            .and_then(|before| list.iter().position(|one| one == before))
            .unwrap_or(list.len());
        list.insert(at, id.to_owned());
        if self.bar.len() + self.hidden.len() > MOST {
            self.hidden
                .retain(|one| one == id || ids.contains(&one.as_str()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(order: &Order, ids: &[&str]) -> (String, String) {
        let (bar, hidden) = order.arrange(ids);
        let names = |found: Vec<usize>| found.into_iter().map(|at| ids[at]).collect();
        (names(bar), names(hidden))
    }

    fn are(bar: &str, hidden: &str) -> (String, String) {
        (bar.to_owned(), hidden.to_owned())
    }

    #[test]
    fn an_icon_that_is_gone_comes_back_to_its_place() {
        let mut order = Order::default();
        let all = ["a", "b", "c", "d"];
        assert_eq!(shown(&order, &all), are("", "abcd"));
        order.put(&all, "c", true, None);
        order.put(&all, "a", true, None);
        order.put(&all, "d", false, Some("a"));
        assert_eq!(shown(&order, &all), are("ca", "db"));
        // "c" and "d" leave, and the others are moved meanwhile.
        let some = ["a", "b"];
        assert_eq!(shown(&order, &some), are("a", "b"));
        order.put(&some, "b", true, Some("a"));
        assert_eq!(shown(&order, &all), are("cba", "d"));
        // The order of discovery does not matter for one that was moved.
        assert_eq!(shown(&order, &["d", "a", "c", "b"]), are("cba", "d"));
    }

    #[test]
    fn one_that_was_never_moved_goes_to_the_end() {
        let mut order = Order::default();
        order.put(&["a", "b"], "b", false, Some("a"));
        assert_eq!(shown(&order, &["new", "a", "b"]), are("", "banew"));
    }

    #[test]
    fn two_items_with_one_id_move_together() {
        let mut order = Order::default();
        order.put(&["a", "x", "x"], "x", true, None);
        assert_eq!(shown(&order, &["x", "a", "x"]), are("xx", "a"));
    }

    #[test]
    fn what_is_saved_comes_back_and_a_broken_file_does_not_matter() {
        let mut order = Order::default();
        order.put(&["a", "b"], "a", true, None);
        let text = serde_json::to_string(&order).unwrap();
        assert_eq!(serde_json::from_str::<Order>(&text).unwrap(), order);
        assert_eq!(
            serde_json::from_str::<Order>("{}").unwrap(),
            Order::default()
        );
    }
}
