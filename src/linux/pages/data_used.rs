//! The counted data, for the card on the Network page.
use crate::data_used::{self, count::Counted};

pub fn read() -> (String, Counted) {
    (data_used::today(), data_used::load())
}

pub fn forget() -> Result<(), String> {
    data_used::forget()
}
