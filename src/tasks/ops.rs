use std::io;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{HANDLE, HWND, WAIT_TIMEOUT};
use windows_sys::Win32::Security::{
    EqualSid, GetTokenInformation, IsWellKnownSid, SECURITY_MAX_SID_SIZE, TOKEN_ELEVATION,
    TOKEN_INFORMATION_CLASS, TOKEN_QUERY, TOKEN_USER, TokenElevation, TokenSessionId, TokenUser,
    WinLocalServiceSid, WinLocalSystemSid, WinNetworkServiceSid,
};
use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetProcessId, IsProcessCritical, OpenProcess,
    OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetDesktopWindow, GetShellWindow, GetWindowThreadProcessId,
    HWND_BROADCAST, IsIconic, IsWindowVisible, IsZoomed, PostMessageW, SW_MAXIMIZE, SW_MINIMIZE,
    SW_RESTORE, ShowWindowAsync, WM_CLOSE,
};

use super::Task;

pub use crate::window::Op;

pub fn apply(op: Op, task: &Task) -> Result<(), String> {
    if op == Op::End {
        return Err(target_error(
            task.pid,
            "Ending the task requires confirmation",
        ));
    }
    let target = Window::from_task(task)?;
    let hwnd = target.hwnd();
    match op {
        Op::Activate => {
            super::switch_to(task, false).map_err(|error| format!("PID {}: {error}", task.pid))
        }
        Op::Minimize if unsafe { IsIconic(hwnd) } != 0 => Ok(()),
        Op::Minimize => show(&target, SW_MINIMIZE, "minimize"),
        Op::Maximize if unsafe { IsZoomed(hwnd) != 0 && IsIconic(hwnd) == 0 } => Ok(()),
        Op::Maximize => show(&target, SW_MAXIMIZE, "maximize"),
        Op::Restore => show(&target, SW_RESTORE, "restore"),
        Op::Close => {
            target.revalidate()?;
            if unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) } == 0 {
                return Err(os_error(
                    task.pid,
                    "Windows could not request that the window close",
                ));
            }
            Ok(())
        }
        Op::End => unreachable!(),
    }
}

pub fn maximized(task: &Task) -> bool {
    Window::from_task(task).is_ok_and(|window| unsafe { IsZoomed(window.hwnd()) } != 0)
}

fn show(window: &Window, command: i32, action: &str) -> Result<(), String> {
    window.revalidate()?;
    if unsafe { ShowWindowAsync(window.hwnd(), command) } == 0 {
        return Err(target_error(
            window.pid,
            &format!("Windows could not {action} the window"),
        ));
    }
    Ok(())
}

#[derive(PartialEq, Eq)]
struct Window {
    id: isize,
    pid: u32,
    thread: u32,
    class: String,
}

impl Window {
    fn from_task(task: &Task) -> Result<Self, String> {
        Self::inspect(task.id, task.pid)
    }

    fn inspect(id: isize, expected_pid: u32) -> Result<Self, String> {
        let hwnd = id as HWND;
        let mut pid = 0;
        let thread = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if hwnd.is_null()
            || hwnd == HWND_BROADCAST
            || thread == 0
            || pid != expected_pid
            || unsafe {
                (pid == GetCurrentProcessId()
                    && super::window_title(hwnd) != crate::settings::TITLE)
                    || hwnd == GetShellWindow()
                    || hwnd == GetDesktopWindow()
                    || GetAncestor(hwnd, GA_ROOT) != hwnd
                    || IsWindowVisible(hwnd) == 0
            }
        {
            return Err(target_error(
                expected_pid,
                "The selected task window is no longer available",
            ));
        }
        let class = super::window_class(hwnd);
        if class.is_empty() || super::is_shell_class(&class) || super::is_cloaked(hwnd) {
            return Err(target_error(
                expected_pid,
                "The selected task window is no longer available",
            ));
        }
        let mut checked_pid = 0;
        if unsafe { GetWindowThreadProcessId(hwnd, &mut checked_pid) } != thread
            || checked_pid != pid
        {
            return Err(target_error(
                expected_pid,
                "The selected task window has changed",
            ));
        }
        Ok(Self {
            id,
            pid,
            thread,
            class,
        })
    }

    fn hwnd(&self) -> HWND {
        self.id as HWND
    }

    fn revalidate(&self) -> Result<(), String> {
        if Self::inspect(self.id, self.pid)? != *self {
            return Err(target_error(
                self.pid,
                "The selected task window has changed",
            ));
        }
        Ok(())
    }
}

/// Keeps the selected process object alive across the confirmation dialog.
pub struct PendingEnd {
    window: Window,
    process: OwnedHandle,
}

pub fn prepare_end(task: &Task) -> Result<PendingEnd, String> {
    let window = Window::from_task(task)?;
    if window.pid == std::process::id()
        || (task.app == crate::settings::APP
            && task.title == crate::settings::TITLE
            // Windows has a Settings app too, and that one is packaged.
            && task.package.is_none())
    {
        return Err(target_error(
            window.pid,
            "Use Close window for Settings. Ending it would stop the taskbar.",
        ));
    }
    if window.class.eq_ignore_ascii_case("ApplicationFrameWindow") || task.package.is_some() {
        return Err(target_error(
            window.pid,
            "This window is owned by a shared Windows app host",
        ));
    }
    let process = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE,
            0,
            window.pid,
        )
    };
    if process.is_null() {
        return Err(os_error(
            window.pid,
            "Windows did not grant access to end the selected process",
        ));
    }
    let pending = PendingEnd {
        window,
        process: unsafe { OwnedHandle::from_raw_handle(process) },
    };
    pending.check_process()?;
    check_image(pending.process.as_raw_handle(), pending.window.pid)?;
    pending.window.revalidate()?;
    Ok(pending)
}

impl PendingEnd {
    pub fn finish(self) -> Result<(), String> {
        self.check_process()?;
        self.window.revalidate()?;
        if unsafe { TerminateProcess(self.process.as_raw_handle(), 1) } == 0 {
            return Err(os_error(
                self.window.pid,
                "Windows could not end the selected process",
            ));
        }
        Ok(())
    }

    fn check_process(&self) -> Result<(), String> {
        let pid = self.window.pid;
        if pid == super::window_pid(unsafe { GetShellWindow() }) {
            return Err(target_error(
                pid,
                "The selected process hosts the Windows shell",
            ));
        }
        let process = self.process.as_raw_handle();
        if unsafe { GetProcessId(process) } != pid
            || unsafe { WaitForSingleObject(process, 0) } != WAIT_TIMEOUT
        {
            return Err(target_error(
                pid,
                "The selected process has exited or changed",
            ));
        }
        let mut critical = 0;
        if unsafe { IsProcessCritical(process, &mut critical) } == 0 {
            return Err(os_error(
                pid,
                "Windows could not verify whether the selected process is critical",
            ));
        }
        if critical != 0 {
            return Err(target_error(
                pid,
                "Windows marks the selected process as critical",
            ));
        }
        check_token(process, pid)
    }
}

fn check_image(process: HANDLE, pid: u32) -> Result<(), String> {
    let mut image = vec![0; 32_768];
    let mut length = image.len() as u32;
    if unsafe { QueryFullProcessImageNameW(process, 0, image.as_mut_ptr(), &mut length) } == 0 {
        return Err(os_error(
            pid,
            "Windows could not verify the selected process executable",
        ));
    }
    let mut windows_path = [0; 260];
    let windows_len =
        unsafe { GetSystemWindowsDirectoryW(windows_path.as_mut_ptr(), windows_path.len() as u32) }
            as usize;
    if windows_len == 0 || windows_len >= windows_path.len() {
        return Err(target_error(
            pid,
            "Windows could not verify the system directory",
        ));
    }
    let image = String::from_utf16_lossy(&image[..length as usize]).to_lowercase();
    let windows = String::from_utf16_lossy(&windows_path[..windows_len]).to_lowercase();
    let image = Path::new(&image);
    let Some(stem) = image.file_stem().and_then(|stem| stem.to_str()) else {
        return Err(target_error(
            pid,
            "Windows could not verify the selected process executable",
        ));
    };
    if !image.is_absolute()
        || protected_executable(stem)
        || (image.starts_with(windows) && !standalone_windows_app(stem))
    {
        return Err(target_error(
            pid,
            "The selected process is a protected Windows or ShellWiz executable",
        ));
    }
    Ok(())
}

fn standalone_windows_app(stem: &str) -> bool {
    // These built-ins can own their own app window. The separate console and
    // app frame hosts are always refused, regardless of the visible app name.
    matches!(
        stem,
        "calc"
            | "cmd"
            | "mspaint"
            | "notepad"
            | "powershell"
            | "powershell_ise"
            | "wordpad"
            | "write"
    )
}

fn protected_executable(stem: &str) -> bool {
    super::is_shell_process(stem)
        || matches!(
            stem,
            "applicationframehost"
                | "backgroundtaskhost"
                | "conhost"
                | "csrss"
                | "dashost"
                | "dllhost"
                | "dwm"
                | "explorer"
                | "fontdrvhost"
                | "lsass"
                | "openconsole"
                | "runtimebroker"
                | "services"
                | "shellhost"
                | "sihost"
                | "smss"
                | "svchost"
                | "system"
                | "taskhost"
                | "taskhostw"
                | "wininit"
                | "winlogon"
                | "wwahost"
        )
}

fn process_token(process: HANDLE, pid: u32) -> Result<OwnedHandle, String> {
    let mut token = null_mut();
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return Err(os_error(
            pid,
            "Windows could not verify the process security information",
        ));
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(token) })
}

fn token_info<T>(
    token: &OwnedHandle,
    class: TOKEN_INFORMATION_CLASS,
    info: &mut T,
    pid: u32,
) -> Result<(), String> {
    let mut size = 0;
    if unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            class,
            (info as *mut T).cast(),
            size_of::<T>() as u32,
            &mut size,
        )
    } == 0
    {
        return Err(os_error(
            pid,
            "Windows could not verify the process security information",
        ));
    }
    Ok(())
}

fn check_token(process: HANDLE, pid: u32) -> Result<(), String> {
    #[repr(C)]
    #[derive(Default)]
    struct User {
        info: TOKEN_USER,
        // GetTokenInformation points the user SID into this stack buffer.
        sid: [u32; SECURITY_MAX_SID_SIZE as usize / size_of::<u32>()],
    }

    let token = process_token(process, pid)?;
    let current = process_token(unsafe { GetCurrentProcess() }, pid)?;
    let mut elevation = TOKEN_ELEVATION::default();
    token_info(&token, TokenElevation, &mut elevation, pid)?;
    if elevation.TokenIsElevated != 0 {
        return Err(target_error(pid, "The selected process is elevated"));
    }
    let mut session = 0u32;
    let mut current_session = 0u32;
    token_info(&token, TokenSessionId, &mut session, pid)?;
    token_info(&current, TokenSessionId, &mut current_session, pid)?;
    if session == 0 || session != current_session {
        return Err(target_error(
            pid,
            "The selected process belongs to another Windows session",
        ));
    }
    let mut user = User::default();
    let mut current_user = User::default();
    token_info(&token, TokenUser, &mut user, pid)?;
    token_info(&current, TokenUser, &mut current_user, pid)?;
    let sid = user.info.User.Sid;
    if [WinLocalSystemSid, WinLocalServiceSid, WinNetworkServiceSid]
        .into_iter()
        .any(|kind| unsafe { IsWellKnownSid(sid, kind) } != 0)
    {
        return Err(target_error(
            pid,
            "The selected process runs as a Windows service account",
        ));
    }
    if unsafe { EqualSid(sid, current_user.info.User.Sid) } == 0 {
        return Err(target_error(
            pid,
            "The selected process belongs to another Windows user",
        ));
    }
    Ok(())
}

fn target_error(pid: u32, message: &str) -> String {
    format!("{message} (PID {pid}).")
}

fn os_error(pid: u32, message: &str) -> String {
    format!("{message} (PID {pid}): {}", io::Error::last_os_error())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;
    use std::ptr::null;
    use std::time::{Duration, Instant, UNIX_EPOCH};
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::StationsAndDesktops::{
        CloseDesktop, CreateDesktopW, DESKTOP_CREATEWINDOW, DESKTOP_ENUMERATE, DESKTOP_READOBJECTS,
        DESKTOP_WRITEOBJECTS, EnumDesktopWindows, GetThreadDesktop, GetUserObjectInformationW,
        HDESK, SetThreadDesktop, UOI_NAME,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CreateProcessW, GetCurrentThreadId, GetExitCodeProcess,
        PROCESS_INFORMATION, STARTUPINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, IsWindow, MSG,
        RegisterClassW, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };
    use windows_sys::core::w;

    const DESKTOP_PREFIX: &str = "ShellWiz.TaskOpsTest.";
    const GRACEFUL: &str = "Task actions graceful fixture";
    const FORCE: &str = "Task actions force fixture";

    fn task(id: isize, pid: u32) -> Task {
        Task {
            id,
            pid,
            title: "Task actions fixture".into(),
            app: "Task actions fixture".into(),
            package: None,
            sunset_id: None,
            icon: None,
            minimized: false,
        }
    }

    #[test]
    fn stale_handles_and_unconfirmed_end_are_rejected() {
        for id in [0, HWND_BROADCAST as isize] {
            let target = task(id, 1);
            for op in [
                Op::Activate,
                Op::Minimize,
                Op::Maximize,
                Op::Restore,
                Op::Close,
                Op::End,
            ] {
                assert!(apply(op, &target).is_err());
            }
            assert!(!maximized(&target));
            assert!(prepare_end(&target).is_err());
        }
    }

    #[test]
    #[ignore = "requires permission to create a disposable Windows desktop and process"]
    fn window_actions_on_disposable_desktop() {
        let name = format!("{DESKTOP_PREFIX}{}", std::process::id());
        let desktop = TestDesktop::new(&name);
        let fixture = FixtureProcess::start(&name);

        let mut windows = None;
        await_condition(|| {
            let mut found = FixtureWindows {
                pid: fixture.pid,
                graceful: 0,
                force: 0,
            };
            // Until the fixture creates its first window the desktop can be
            // empty and EnumDesktopWindows returns zero with ERROR_SUCCESS.
            assert_eq!(
                unsafe { WaitForSingleObject(fixture.process.as_raw_handle(), 0) },
                WAIT_TIMEOUT
            );
            unsafe {
                EnumDesktopWindows(
                    desktop.handle,
                    Some(find_fixtures),
                    (&mut found as *mut FixtureWindows) as LPARAM,
                );
            }
            if found.graceful != 0 && found.force != 0 {
                windows = Some(found);
            }
            windows.is_some()
        });
        let windows = windows.unwrap();
        let graceful = task(windows.graceful, windows.pid);
        let force = task(windows.force, windows.pid);
        let wrong_pid = task(windows.force, std::process::id());
        assert!(apply(Op::Close, &wrong_pid).is_err());
        assert!(prepare_end(&wrong_pid).is_err());
        assert!(apply(Op::End, &force).is_err());

        apply(Op::Maximize, &graceful).unwrap();
        await_condition(|| maximized(&graceful));
        apply(Op::Restore, &graceful).unwrap();
        await_condition(|| !maximized(&graceful));
        apply(Op::Minimize, &graceful).unwrap();
        await_condition(|| unsafe { IsIconic(graceful.id as HWND) } != 0);
        apply(Op::Restore, &graceful).unwrap();
        await_condition(|| unsafe { IsIconic(graceful.id as HWND) } == 0);

        let stale = prepare_end(&graceful).unwrap();
        apply(Op::Close, &graceful).unwrap();
        await_condition(|| unsafe { IsWindow(graceful.id as HWND) } == 0);
        assert!(stale.finish().is_err());
        assert_eq!(
            unsafe { WaitForSingleObject(fixture.process.as_raw_handle(), 0) },
            WAIT_TIMEOUT
        );
        assert_ne!(unsafe { IsWindow(force.id as HWND) }, 0);

        // The second window ignores WM_CLOSE. Only explicit confirmation ends it.
        apply(Op::Close, &force).unwrap();
        let cancelled = prepare_end(&force).unwrap();
        drop(cancelled);
        assert_eq!(
            unsafe { WaitForSingleObject(fixture.process.as_raw_handle(), 0) },
            WAIT_TIMEOUT
        );
        let exited = prepare_end(&force).unwrap();
        prepare_end(&force).unwrap().finish().unwrap();
        assert_eq!(
            unsafe { WaitForSingleObject(fixture.process.as_raw_handle(), 5_000) },
            WAIT_OBJECT_0
        );
        let mut exit_code = 0;
        assert_ne!(
            unsafe { GetExitCodeProcess(fixture.process.as_raw_handle(), &mut exit_code) },
            0
        );
        assert_eq!(exit_code, 1);
        assert!(exited.finish().is_err());
        assert!(prepare_end(&force).is_err());
    }

    fn await_condition(mut ready: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ready() {
            assert!(
                Instant::now() < deadline,
                "disposable task fixture did not update"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    struct TestDesktop {
        handle: HDESK,
        previous: HDESK,
    }

    impl TestDesktop {
        fn new(name: &str) -> Self {
            let previous = unsafe { GetThreadDesktop(GetCurrentThreadId()) };
            assert!(!previous.is_null());
            let name = name.encode_utf16().chain([0]).collect::<Vec<_>>();
            let handle = unsafe {
                CreateDesktopW(
                    name.as_ptr(),
                    null(),
                    null(),
                    0,
                    DESKTOP_CREATEWINDOW
                        | DESKTOP_ENUMERATE
                        | DESKTOP_READOBJECTS
                        | DESKTOP_WRITEOBJECTS,
                    null(),
                )
            };
            assert!(!handle.is_null(), "{}", io::Error::last_os_error());
            let desktop = Self { handle, previous };
            assert_ne!(
                unsafe { SetThreadDesktop(handle) },
                0,
                "{}",
                io::Error::last_os_error()
            );
            desktop
        }
    }

    impl Drop for TestDesktop {
        fn drop(&mut self) {
            unsafe {
                SetThreadDesktop(self.previous);
                CloseDesktop(self.handle);
            }
        }
    }

    struct FixtureProcess {
        process: OwnedHandle,
        pid: u32,
        _files: FixtureFiles,
    }

    impl FixtureProcess {
        fn start(desktop: &str) -> Self {
            let nonce = UNIX_EPOCH.elapsed().unwrap().as_nanos();
            let directory = std::env::temp_dir()
                .join(format!("shellwiz-task-ops-{}-{nonce}", std::process::id()));
            std::fs::create_dir(&directory).unwrap();
            let files = FixtureFiles(directory);
            let executable = files.executable();
            // The product executable's real name is protected, including test builds.
            std::fs::copy(std::env::current_exe().unwrap(), &executable).unwrap();
            let image = executable
                .as_os_str()
                .encode_wide()
                .chain([0])
                .collect::<Vec<_>>();
            let mut command =
                "task-action-fixture.exe --exact tasks::ops::tests::task_action_fixture"
                    .encode_utf16()
                    .chain([0])
                    .collect::<Vec<_>>();
            let mut desktop = desktop.encode_utf16().chain([0]).collect::<Vec<_>>();
            let startup = STARTUPINFOW {
                cb: size_of::<STARTUPINFOW>() as u32,
                lpDesktop: desktop.as_mut_ptr(),
                ..Default::default()
            };
            let mut child = PROCESS_INFORMATION::default();
            assert_ne!(
                unsafe {
                    CreateProcessW(
                        image.as_ptr(),
                        command.as_mut_ptr(),
                        null(),
                        null(),
                        0,
                        CREATE_NO_WINDOW,
                        null(),
                        null(),
                        &startup,
                        &mut child,
                    )
                },
                0,
                "{}",
                io::Error::last_os_error()
            );
            let _thread = unsafe { OwnedHandle::from_raw_handle(child.hThread) };
            Self {
                process: unsafe { OwnedHandle::from_raw_handle(child.hProcess) },
                pid: child.dwProcessId,
                _files: files,
            }
        }
    }

    impl Drop for FixtureProcess {
        fn drop(&mut self) {
            let process = self.process.as_raw_handle();
            if unsafe { WaitForSingleObject(process, 0) } == WAIT_TIMEOUT {
                unsafe {
                    TerminateProcess(process, 2);
                    WaitForSingleObject(process, 5_000);
                }
            }
        }
    }

    struct FixtureFiles(PathBuf);

    impl FixtureFiles {
        fn executable(&self) -> PathBuf {
            self.0.join("task-action-fixture.exe")
        }
    }

    impl Drop for FixtureFiles {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.executable());
            let _ = std::fs::remove_dir(&self.0);
        }
    }

    struct FixtureWindows {
        pid: u32,
        graceful: isize,
        force: isize,
    }

    unsafe extern "system" fn find_fixtures(hwnd: HWND, data: LPARAM) -> i32 {
        let found = unsafe { &mut *(data as *mut FixtureWindows) };
        if crate::tasks::window_pid(hwnd) == found.pid {
            match crate::tasks::window_title(hwnd).as_str() {
                GRACEFUL => found.graceful = hwnd as isize,
                FORCE => found.force = hwnd as isize,
                _ => {}
            }
        }
        1
    }

    #[test]
    fn task_action_fixture() {
        let desktop = unsafe { GetThreadDesktop(GetCurrentThreadId()) };
        let mut name = [0u16; 128];
        let mut len = 0;
        let found = unsafe {
            GetUserObjectInformationW(
                desktop,
                UOI_NAME,
                name.as_mut_ptr().cast(),
                size_of_val(&name) as u32,
                &mut len,
            )
        };
        if found == 0 || !String::from_utf16_lossy(&name).starts_with(DESKTOP_PREFIX) {
            return;
        }

        let class = w!("ShellWiz.TaskActionsTestWindow");
        let instance = unsafe { GetModuleHandleW(null()) };
        let registration = WNDCLASSW {
            lpfnWndProc: Some(fixture_wndproc),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        };
        assert_ne!(unsafe { RegisterClassW(&registration) }, 0);
        for title in [GRACEFUL, FORCE] {
            let title = title.encode_utf16().chain([0]).collect::<Vec<_>>();
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    class,
                    title.as_ptr(),
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    0,
                    0,
                    300,
                    240,
                    null_mut(),
                    null_mut(),
                    instance,
                    null(),
                )
            };
            assert!(!hwnd.is_null(), "{}", io::Error::last_os_error());
        }

        let mut message = MSG::default();
        loop {
            assert!(unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0);
            unsafe { DispatchMessageW(&message) };
        }
    }

    unsafe extern "system" fn fixture_wndproc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == WM_CLOSE && crate::tasks::window_title(hwnd) == FORCE {
            return 0;
        }
        unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
    }
}
