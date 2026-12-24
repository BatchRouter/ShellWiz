//! Running background services.
use super::Service;
use std::io;

pub(super) fn active_services() -> io::Result<Vec<Service>> {
    Err(io::Error::other("Services are not available on Linux yet."))
}
