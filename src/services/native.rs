use std::collections::HashMap;
use std::io;
use std::ptr;
use std::slice;

use windows_sys::Win32::Foundation::ERROR_MORE_DATA;
use windows_sys::Win32::System::Services::{
    CloseServiceHandle, ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW, OpenSCManagerW,
    SC_ENUM_PROCESS_INFO, SC_HANDLE, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_ACTIVE,
    SERVICE_CONTINUE_PENDING, SERVICE_PAUSE_PENDING, SERVICE_PAUSED, SERVICE_RUNNING,
    SERVICE_START_PENDING, SERVICE_STOP_PENDING, SERVICE_WIN32,
};

use super::Service;

// EnumServicesStatusExW permits a maximum of 256 KiB per page.
const PAGE_BYTES: usize = 256 * 1024;

struct Manager(SC_HANDLE);

impl Drop for Manager {
    fn drop(&mut self) {
        // SAFETY: This owns a live, non-null handle from OpenSCManagerW.
        unsafe { CloseServiceHandle(self.0) };
    }
}

pub(super) fn active_services() -> io::Result<Vec<Service>> {
    // SAFETY: Two null names select the local machine and its active database.
    let handle = unsafe { OpenSCManagerW(ptr::null(), ptr::null(), SC_MANAGER_ENUMERATE_SERVICE) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    let manager = Manager(handle);

    // Pointer-aligned storage for both the returned records and UTF-16 strings.
    let mut buffer = vec![0_usize; PAGE_BYTES / size_of::<usize>()];
    let mut resume = 0;
    let mut services = HashMap::new();
    loop {
        let previous_resume = resume;
        let mut bytes_needed = 0;
        let mut returned = 0;
        // SAFETY: The handle is live and the buffer and output variables are writable.
        let success = unsafe {
            EnumServicesStatusExW(
                manager.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_ACTIVE,
                buffer.as_mut_ptr().cast(),
                PAGE_BYTES as u32,
                &mut bytes_needed,
                &mut returned,
                &mut resume,
                ptr::null(),
            )
        } != 0;
        if !success {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_MORE_DATA as i32) {
                return Err(error);
            }
            if returned == 0 || resume == 0 || resume == previous_resume {
                return Err(io::Error::other(
                    "Windows could not continue the service listing.",
                ));
            }
        }

        let returned = returned as usize;
        if returned > PAGE_BYTES / size_of::<ENUM_SERVICE_STATUS_PROCESSW>() {
            return Err(invalid_page());
        }
        // SAFETY: The buffer is aligned and the API writes `returned` records for
        // both success and ERROR_MORE_DATA. The count fits the allocated buffer.
        let records = unsafe {
            slice::from_raw_parts(
                buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
                returned,
            )
        };
        for record in records {
            let status = &record.ServiceStatusProcess;
            let state = match status.dwCurrentState {
                SERVICE_RUNNING => "Running",
                SERVICE_PAUSED => "Paused",
                SERVICE_START_PENDING => "Starting",
                SERVICE_STOP_PENDING => "Stopping",
                SERVICE_PAUSE_PENDING => "Pausing",
                SERVICE_CONTINUE_PENDING => "Resuming",
                _ => continue,
            };
            let name = wide_name(&buffer, record.lpServiceName)?;
            let display_name = wide_name(&buffer, record.lpDisplayName)?;
            // SERVICE_STATUS_PROCESS can carry an invalid PID during start or stop.
            let pid = (status.dwProcessId != 0
                && !matches!(
                    status.dwCurrentState,
                    SERVICE_START_PENDING | SERVICE_STOP_PENDING
                ))
            .then_some(status.dwProcessId);
            services.insert(
                name.to_lowercase(),
                Service {
                    name,
                    display_name,
                    state,
                    pid,
                },
            );
        }
        if success {
            let mut rows: Vec<_> = services.into_values().collect();
            rows.sort_by_cached_key(|row| {
                (row.display_name.to_lowercase(), row.name.to_lowercase())
            });
            return Ok(rows);
        }
    }
}

fn wide_name(buffer: &[usize], text: *const u16) -> io::Result<String> {
    let start = buffer.as_ptr().cast::<u8>();
    let bytes = size_of_val(buffer);
    let width = size_of::<u16>();
    let offset = text
        .addr()
        .checked_sub(start.addr())
        .filter(|&offset| offset < bytes && offset.is_multiple_of(width))
        .ok_or_else(invalid_page)?;
    // SAFETY: The validated offset is aligned, in the initialized buffer, and
    // the slice stops at the end of the buffer even if the terminator is missing.
    let units =
        unsafe { slice::from_raw_parts(start.add(offset).cast(), (bytes - offset) / width) };
    let end = units
        .iter()
        .position(|&unit| unit == 0)
        .ok_or_else(invalid_page)?;
    Ok(String::from_utf16_lossy(&units[..end]))
}

fn invalid_page() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Windows returned an invalid service listing.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "reads the local Windows service inventory without changing it"]
    fn native_active_services() {
        let services = active_services().expect("read the local service control manager");
        assert!(!services.is_empty(), "the service inventory is empty");
        assert!(services.iter().all(|service| !service.name.is_empty()));
        println!(
            "Active Win32 services: {}; with PID: {}",
            services.len(),
            services
                .iter()
                .filter(|service| service.pid.is_some())
                .count()
        );
    }
}
