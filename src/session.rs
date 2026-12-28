use std::env;
use std::ffi::{OsStr, OsString};
use std::io;
use std::mem::size_of;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, MAX_PATH, SetLastError,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::JobObjects::{
    IsProcessInJob, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, QueryInformationJobObject,
};
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, CreateDesktopW, DESKTOP_CREATEWINDOW, DESKTOP_ENUMERATE, DESKTOP_READOBJECTS,
    DESKTOP_SWITCHDESKTOP, EnumDesktopWindows, GetProcessWindowStation, GetThreadDesktop,
    GetUserObjectInformationW, HDESK, OpenDesktopW, OpenInputDesktop, SetThreadDesktop,
    SwitchDesktop, UOI_NAME,
};
use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateEventW, CreateMutexW, CreateProcessW, EVENT_MODIFY_STATE,
    GetCurrentProcess, GetCurrentThreadId, GetExitCodeProcess, INFINITE, OpenEventW, OpenProcess,
    PROCESS_INFORMATION, PROCESS_SYNCHRONIZE, STARTUPINFOW, SYNCHRONIZATION_SYNCHRONIZE, SetEvent,
    TerminateProcess, WaitForMultipleObjects, WaitForSingleObject,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_F11,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetPropW, GetShellWindow, GetSystemMetrics, GetWindowThreadProcessId, MSG, MWMO_INPUTAVAILABLE,
    MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, PostMessageW, QS_HOTKEY, QS_POSTMESSAGE,
    SM_SHUTTINGDOWN, SetPropW, WM_CLOSE, WM_HOTKEY, WM_QUIT,
};

const STATION: &str = "WinSta0";
const DEFAULT_DESKTOP: &str = "Default";
// Opening the same desktop on another run allows the user to recover open app windows.
const SESSION_DESKTOP: &str = "ShellWiz";
const SESSION_LOCK: &str = r"Local\ShellWiz.InteractiveSession";
const STANDALONE_LOCK: &str = r"Local\ShellWiz.StandaloneShell";
const DESKTOP_ACCESS: u32 =
    DESKTOP_READOBJECTS | DESKTOP_CREATEWINDOW | DESKTOP_ENUMERATE | DESKTOP_SWITCHDESKTOP;
const STARTUP_TIMEOUT_MS: u32 = 30_000;
const VERIFY_EXIT_TIMEOUT_MS: u32 = 55_000;
// Includes navigation and the disposable shell file-operation process.
const VERIFY_SHELL_TIMEOUT_MS: u32 = 140_000;
const VERIFY_GUARD_TIMEOUT_MS: u32 = 5_000;
const CHROME_FIXTURE_ROLE: &str = "chrome-fixture";
const SHELL_CLOSE_TIMEOUT_MS: u32 = 3_000;
const TIMED_SESSION_MS: u32 = 9_000;
const HOTKEY_ID: i32 = 1;
const WALLPAPER_CLOSE_TIMEOUT: Duration = Duration::from_secs(8);
const EXPLORER_START_TIMEOUT: Duration = Duration::from_secs(15);

struct KernelHandle(HANDLE);

impl Drop for KernelHandle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

struct Desktop(HDESK);

impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe { CloseDesktop(self.0) };
    }
}

struct Process {
    handle: KernelHandle,
    id: u32,
}

// This handle comes directly from CreateProcessW for the shell we started.
// Only that one process is eligible for forced cleanup on a startup or shutdown error.
struct ShellProcess(Process);

impl Drop for ShellProcess {
    fn drop(&mut self) {
        let process = self.0.handle.0;
        if unsafe { WaitForSingleObject(process, 0) } == WAIT_TIMEOUT
            && unsafe { TerminateProcess(process, 1) } != 0
        {
            unsafe { WaitForSingleObject(process, SHELL_CLOSE_TIMEOUT_MS) };
        }
    }
}

pub fn run(verify: bool) -> Result<(), String> {
    ensure_interactive_station()?;
    let token = new_token()?;
    if verify {
        run_verification(&token)
    } else {
        run_interactive(&token, false)
    }
}

/// Collect the app's own render output without placing a window over the user's desktop.
pub fn capture(left: bool, compact: bool) -> Result<(), String> {
    ensure_interactive_station()?;
    let token = new_token()?;
    let original_name = input_desktop_name()?;
    let name = verify_desktop(&token);
    let _desktop = create_desktop(&name)?;
    let mut args = vec!["--render", "--session-token", &token];
    if left {
        args.push("--left");
    }
    if compact {
        args.push("--compact");
    }
    let render = ShellProcess(start_process(&wide(&name), &args, true)?);
    wait_for_exit(&render.0, VERIFY_EXIT_TIMEOUT_MS, "Preview capture")?;
    check_verification_input(&original_name)
}

/// Start the test application *before* the shared bar. Check that the exact
/// window survives the bar coming and going, without touching live windows.
pub fn verify_attach() -> Result<(), String> {
    ensure_interactive_station()?;
    let original = input_desktop_name()?;
    let token = new_token()?;
    let name = verify_desktop(&token);
    let desktop = create_desktop(&name)?;
    let path = env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("FileWiz.exe");
    let fixture = ShellProcess(start_executable(
        &path,
        &wide(&name),
        &["src", "--attach-fixture"],
        true,
    )?);
    struct Search {
        pid: u32,
        hwnd: HWND,
    }
    unsafe extern "system" fn find(hwnd: HWND, ptr: isize) -> i32 {
        let search = unsafe { &mut *(ptr as *mut Search) };
        if crate::native::alive(hwnd as isize, search.pid)
            && unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd) } != 0
            && crate::native::dim(hwnd as isize).0 > 200
        {
            search.hwnd = hwnd;
            return 0;
        }
        1
    }
    let mut search = Search {
        pid: fixture.0.id,
        hwnd: null_mut(),
    };
    let start = Instant::now();
    while search.hwnd.is_null() {
        if start.elapsed() > Duration::from_secs(14) {
            return Err("No pre-existing FileWiz fixture.".into());
        }
        ensure_running(&fixture.0, "FileWiz")?;
        unsafe {
            EnumDesktopWindows(desktop.0, Some(find), (&mut search as *mut Search) as isize);
        }
        thread::sleep(Duration::from_millis(80));
    }
    let id = (search.hwnd as isize).to_string();
    let pid = search.pid.to_string();
    // Two real top-level windows with different PIDs for the same app.
    // The attach probe is allowed to close only this second fixture.
    let extra = ShellProcess(start_executable(
        &path,
        &wide(&name),
        &["src", "--attach-fixture"],
        true,
    )?);
    let extra_pid = extra.0.id.to_string();
    let bar = ShellProcess(start_process(
        &wide(&name),
        &[
            "--attach-probe",
            &id,
            &pid,
            &extra_pid,
            "--session-token",
            &token,
        ],
        true,
    )?);
    wait_for_exit(&bar.0, VERIFY_EXIT_TIMEOUT_MS, "Current desktop bar")?;
    wait_for_exit(&extra.0, 12000, "Second FileWiz fixture")?;
    ensure_running(&fixture.0, "FileWiz")?;
    if !crate::native::alive(search.hwnd as isize, search.pid) {
        return Err("The existing window changed when the bar closed.".into());
    }
    unsafe {
        PostMessageW(search.hwnd, WM_CLOSE, 0, 0);
    }
    wait_for_exit(&fixture.0, 12000, "FileWiz")?;
    check_verification_input(&original)?;
    crate::log(
        "PASS the same FileWiz HWND was present before the shared taskbar started and remained open after it exited. Original input desktop unchanged.",
    );
    Ok(())
}

pub fn verify_chrome() -> Result<(), String> {
    ensure_interactive_station()?;
    let original = input_desktop_name()?;
    let token = new_token()?;
    let name = verify_desktop(&token);
    let desktop = create_desktop(&name)?;
    let target = wide(&name);
    let ready = create_event(&token, CHROME_FIXTURE_ROLE)?;
    let fixture = ShellProcess(start_process(
        &target,
        &["--chrome-fixture", "--session-token", &token],
        true,
    )?);
    wait_until_ready(&ready, &fixture.0, "Window frame fixtures")?;

    // Keep both process handles here so a failed probe cannot leave its fixtures behind.
    let pid = fixture.0.id.to_string();
    let probe = ShellProcess(start_process(
        &target,
        &["--chrome-probe", &pid, "--session-token", &token],
        true,
    )?);
    let result = wait_for_exit(&probe.0, VERIFY_EXIT_TIMEOUT_MS, "Window frame probe");
    drop(probe);
    let fixture_running = ensure_running(&fixture.0, "Window frame fixture");
    close_shell_windows(&desktop, fixture.0.id);
    let cleanup = wait_for_exit(&fixture.0, SHELL_CLOSE_TIMEOUT_MS, "Window frame fixtures");
    let unchanged = check_verification_input(&original);
    result.and(fixture_running).and(cleanup).and(unchanged)?;
    crate::log("PASS window frame fixtures closed. Original input desktop unchanged.");
    Ok(())
}

pub(crate) fn chrome_fixture_ready() -> Result<(), String> {
    signal_event(&shell_token()?, CHROME_FIXTURE_ROLE)
}

pub fn companion(binary: &str, flag: &str) -> Result<(), String> {
    ensure_interactive_station()?;
    let original = input_desktop_name()?;
    let name = verify_desktop(&new_token()?);
    let _desktop = create_desktop(&name)?;
    let path = env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name(binary);
    let child = ShellProcess(start_executable(&path, &wide(&name), &[flag], true)?);
    wait_for_exit(&child.0, VERIFY_EXIT_TIMEOUT_MS, binary)?;
    check_verification_input(&original)
}
pub fn ensure_probe_desktop() -> Result<(), String> {
    let name = wide(&verify_desktop(&shell_token()?));
    if thread_desktop_name()? != name || input_desktop_name()? == name {
        return Err("This probe requires a disposable, non-input desktop.".into());
    }
    Ok(())
}

pub fn run_timed() -> Result<(), String> {
    ensure_interactive_station()?;
    run_interactive(&new_token()?, true)
}

pub fn run_as_shell(verify: bool) -> Result<(), String> {
    ensure_interactive_station()?;
    if env::args().any(|arg| arg == "--standalone" || arg == "--session-token") {
        return Err("ShellWiz's standalone shell child cannot start a second shell host.".into());
    }
    if verify {
        return run_standalone_verification(&new_token()?);
    }

    let desktop = thread_desktop_name()?;
    if desktop != wide(DEFAULT_DESKTOP) {
        return Err("The standalone Windows shell must start on WinSta0\\Default.".into());
    }
    let (_lock, existed) = open_named_lock(STANDALONE_LOCK)?;
    if existed {
        return Err("A standalone ShellWiz shell host is already running.".into());
    }
    if !unsafe { GetShellWindow() }.is_null() {
        return Err("Windows already has a shell on this desktop.".into());
    }
    if shutting_down() {
        return Ok(());
    }

    // A crash starts both windows again. Explorer comes back after the fourth
    // in a minute, or at once when the person asks for it.
    let shell = open_desktop(&desktop).and_then(|handle| {
        crate::keeper::until_given_up(
            || run_standalone_children(&handle, &desktop, &new_token()?, false),
            shutting_down,
        )
    });
    let explorer = start_explorer_fallback(&desktop);
    match (shell, explorer) {
        (Err(shell_error), Err(explorer_error)) => Err(format!("{shell_error}\n{explorer_error}")),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Ok(()), Ok(())) => Ok(()),
    }
}

fn run_standalone_verification(token: &str) -> Result<(), String> {
    let original_name = input_desktop_name()?;
    let name = verify_desktop(token);
    let _desktop = create_desktop(&name)?;
    // Start on the disposable desktop. A worker thread can already own
    // windows by the time SetThreadDesktop runs, which makes the move fail.
    let controller = ShellProcess(start_process(
        &wide(&name),
        &["--standalone-probe", "--session-token", token],
        true,
    )?);
    wait_for_exit(
        &controller.0,
        VERIFY_EXIT_TIMEOUT_MS,
        "Standalone verification controller",
    )?;
    check_verification_input(&original_name)
}

pub fn standalone_probe() -> Result<(), String> {
    ensure_interactive_station()?;
    ensure_probe_desktop()?;
    let token = shell_token()?;
    let name = wide(&verify_desktop(&token));
    let desktop = open_desktop(&name)?;
    run_standalone_children(&desktop, &name, &token, true)
}

fn run_standalone_children(
    desktop: &Desktop,
    name: &[u16],
    token: &str,
    verify: bool,
) -> Result<(), String> {
    let _recovery = register_recovery()?;
    let bar_ready = create_event(token, "bar")?;
    let ready = create_event(token, "shell")?;
    let test_wake = verify
        .then(|| create_event(token, "standalone-test-wake"))
        .transpose()?;
    let mut args = vec!["--shell", "--standalone"];
    if verify {
        args.push("--verify-shell");
    }
    args.extend(["--session-token", token]);
    if crate::keeper::safe() {
        args.push("--safe");
    }
    let shell = ShellProcess(start_process(name, &args, true)?);
    let mut wallpaper = None;
    let result = (|| {
        if !wait_standalone_startup(&[bar_ready.0, shell.0.handle.0], verify, "taskbar window")? {
            return Ok(());
        }
        let hwnd = standalone_taskbar(desktop, shell.0.id, token)?;
        let child = wallpaper.insert(ShellProcess(start_background(
            name,
            hwnd as isize,
            shell.0.id,
            verify,
            true,
        )?));
        if !wait_standalone_startup(
            &[ready.0, shell.0.handle.0, child.0.handle.0],
            verify,
            "standalone shell readiness",
        )? {
            return Ok(());
        }
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(GetShellWindow(), &mut owner) };
        if owner != child.0.id {
            return Err(
                "The registered desktop window does not belong to the standalone wallpaper.".into(),
            );
        }

        if let Some(wake) = &test_wake {
            match wait_standalone(
                &[shell.0.handle.0, child.0.handle.0, wake.0],
                Some(VERIFY_SHELL_TIMEOUT_MS),
                true,
            )? {
                StandaloneWake::Object(2) => Ok(()),
                StandaloneWake::Timeout => {
                    Err("The standalone UI probe did not request recovery in time.".into())
                }
                _ => {
                    Err("A standalone window closed before the UI probe requested recovery.".into())
                }
            }
        } else {
            match wait_standalone(&[shell.0.handle.0, child.0.handle.0], None, false)? {
                StandaloneWake::Object(0) => wait_for_exit(&shell.0, 0, "Standalone taskbar"),
                StandaloneWake::Object(1) => {
                    Err("The standalone wallpaper exited while the taskbar was running.".into())
                }
                StandaloneWake::Recover => Ok(()),
                _ => Err("Unexpected wake while waiting for the standalone shell.".into()),
            }
        }
    })();

    let cleanup = stop_standalone_children(desktop, &shell, wallpaper.as_ref(), verify);
    if verify && result.is_ok() && cleanup.is_ok() {
        if !unsafe { GetShellWindow() }.is_null() {
            return Err(
                "The standalone wallpaper remained registered after verification recovery.".into(),
            );
        }
        crate::log(
            "PASS standalone controller registered Ctrl+Alt+F11, accepted the private recovery wake, and closed both owned windows.",
        );
    }
    match (result, cleanup) {
        (Err(shell_error), Err(cleanup_error)) => Err(format!("{shell_error}\n{cleanup_error}")),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Ok(()), Ok(())) => Ok(()),
    }
}

pub fn verify_recovery() -> Result<(), String> {
    let token = shell_token()?;
    if !env::args().any(|arg| arg == "--standalone")
        || !env::args().any(|arg| arg == "--verify-shell")
        || thread_desktop_name()? != wide(&verify_desktop(&token))
    {
        return Err("The standalone recovery probe requires a disposable ShellWiz desktop.".into());
    }
    signal_event(&token, "standalone-test-wake")
}

enum StandaloneWake {
    Object(u32),
    Recover,
    Timeout,
}

fn wait_standalone_startup(handles: &[HANDLE], verify: bool, stage: &str) -> Result<bool, String> {
    match wait_standalone(handles, Some(STARTUP_TIMEOUT_MS), verify)? {
        StandaloneWake::Object(0) => Ok(true),
        StandaloneWake::Recover if !verify => Ok(false),
        StandaloneWake::Timeout => Err(format!("Timed out waiting for {stage}.")),
        _ => Err(format!(
            "A standalone window closed while waiting for {stage}. Check %TEMP%\\ShellWiz-prototype.log."
        )),
    }
}

fn wait_standalone(
    handles: &[HANDLE],
    timeout: Option<u32>,
    verify: bool,
) -> Result<StandaloneWake, String> {
    let deadline = timeout.map(|ms| Instant::now() + Duration::from_millis(u64::from(ms)));
    let count = handles.len() as u32;
    loop {
        let remaining = deadline.map_or(INFINITE, |end| {
            end.saturating_duration_since(Instant::now()).as_millis() as u32
        });
        if remaining == 0 {
            return Ok(StandaloneWake::Timeout);
        }
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(
                count,
                handles.as_ptr(),
                remaining,
                QS_HOTKEY | QS_POSTMESSAGE,
                MWMO_INPUTAVAILABLE,
            )
        };
        match result {
            WAIT_TIMEOUT => return Ok(StandaloneWake::Timeout),
            index if index < count => return Ok(StandaloneWake::Object(index)),
            index if index == count => {
                let mut message = MSG::default();
                if unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0
                    && (message.message == WM_QUIT
                        || (!verify
                            && message.message == WM_HOTKEY
                            && message.wParam == HOTKEY_ID as usize))
                {
                    return Ok(StandaloneWake::Recover);
                }
            }
            _ => {
                return Err(win_error(
                    "Waiting for the standalone shell or its recovery shortcut",
                ));
            }
        }
    }
}

fn stop_standalone_children(
    desktop: &Desktop,
    shell: &ShellProcess,
    wallpaper: Option<&ShellProcess>,
    verify: bool,
) -> Result<(), String> {
    let children = [Some(shell), wallpaper];
    let mut handles = Vec::new();
    for child in children.into_iter().flatten() {
        if unsafe { WaitForSingleObject(child.0.handle.0, 0) } == WAIT_TIMEOUT {
            close_shell_windows(desktop, child.0.id);
        }
        handles.push(child.0.handle.0);
    }
    match unsafe {
        WaitForMultipleObjects(
            handles.len() as u32,
            handles.as_ptr(),
            1,
            SHELL_CLOSE_TIMEOUT_MS,
        )
    } {
        WAIT_OBJECT_0 => Ok(()),
        WAIT_TIMEOUT => {
            // These are the handles returned when this controller created each
            // child. Apps launched from ShellWiz are outside this cleanup.
            for handle in handles {
                if unsafe { WaitForSingleObject(handle, 0) } == WAIT_TIMEOUT
                    && unsafe { TerminateProcess(handle, 1) } == 0
                    && unsafe { WaitForSingleObject(handle, 0) } != WAIT_OBJECT_0
                {
                    return Err(win_error("Stopping an unresponsive standalone child"));
                }
                if unsafe { WaitForSingleObject(handle, SHELL_CLOSE_TIMEOUT_MS) } != WAIT_OBJECT_0 {
                    return Err("A standalone child remained running after forced cleanup.".into());
                }
            }
            if verify {
                return Err("The standalone recovery probe required forced child cleanup.".into());
            }
            crate::log("Stopped an unresponsive ShellWiz child before restoring Explorer.");
            Ok(())
        }
        _ => Err(win_error("Waiting for the standalone windows to close")),
    }
}

fn standalone_bar_property(token: &str) -> Vec<u16> {
    wide(&format!("ShellWiz.Standalone.{token}"))
}

fn standalone_taskbar(desktop: &Desktop, pid: u32, token: &str) -> Result<HWND, String> {
    struct BarSearch {
        pid: u32,
        property: Vec<u16>,
        found: HWND,
    }

    unsafe extern "system" fn find_taskbar(hwnd: HWND, data: isize) -> i32 {
        let search = unsafe { &mut *(data as *mut BarSearch) };
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
        if owner == search.pid && !unsafe { GetPropW(hwnd, search.property.as_ptr()) }.is_null() {
            search.found = hwnd;
            return 0;
        }
        1
    }

    let mut search = BarSearch {
        pid,
        property: standalone_bar_property(token),
        found: null_mut(),
    };
    unsafe {
        EnumDesktopWindows(
            desktop.0,
            Some(find_taskbar),
            (&mut search as *mut BarSearch) as isize,
        )
    };
    if search.found.is_null() {
        return Err(
            "The standalone taskbar did not publish an owned window on its desktop.".into(),
        );
    }
    Ok(search.found)
}

fn shutting_down() -> bool {
    (unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) }) != 0
}

fn start_explorer_fallback(desktop: &[u16]) -> Result<(), String> {
    let deadline = Instant::now() + WALLPAPER_CLOSE_TIMEOUT;
    loop {
        if shutting_down() {
            return Ok(());
        }
        if unsafe { GetShellWindow() }.is_null() {
            break;
        }
        if Instant::now() >= deadline {
            return Err("A desktop shell is still registered after ShellWiz exited. The Explorer fallback requires a free shell slot.".into());
        }
        thread::sleep(Duration::from_millis(100));
    }

    let explorer = explorer_executable()?;
    if shutting_down() || !unsafe { GetShellWindow() }.is_null() {
        return Ok(());
    }
    let explorer = start_executable(&explorer, desktop, &[], false)?;
    let deadline = Instant::now() + EXPLORER_START_TIMEOUT;
    while unsafe { GetShellWindow() }.is_null() {
        if shutting_down() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "Explorer process {} started but Windows did not register a shell window.",
                explorer.id
            ));
        }
        thread::sleep(Duration::from_millis(100));
    }
    crate::log("Windows registered a shell window after the Explorer fallback.");
    Ok(())
}

fn explorer_executable() -> Result<PathBuf, String> {
    let mut buffer = [0u16; MAX_PATH as usize];
    let count =
        unsafe { GetSystemWindowsDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if count == 0 {
        return Err(win_error(
            "Getting the Windows installation directory for the Explorer fallback",
        ));
    }
    if count >= buffer.len() {
        return Err(
            "The Windows installation directory exceeded the Explorer fallback path limit.".into(),
        );
    }

    let explorer = PathBuf::from(OsString::from_wide(&buffer[..count])).join("explorer.exe");
    let resolved_explorer = explorer.canonicalize().map_err(|error| {
        format!(
            "Resolving the Explorer fallback at {}: {error}",
            explorer.display()
        )
    })?;
    let launcher = env::current_exe()
        .and_then(|path| path.canonicalize())
        .map_err(|error| format!("Resolving the ShellWiz executable: {error}"))?;
    if resolved_explorer
        .to_string_lossy()
        .eq_ignore_ascii_case(&launcher.to_string_lossy())
    {
        return Err("The Explorer fallback resolves to ShellWiz itself.".into());
    }
    Ok(explorer)
}

fn new_token() -> Result<String, String> {
    Ok(format!(
        "{:x}-{:x}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos()
    ))
}

fn run_verification(token: &str) -> Result<(), String> {
    let original_name = input_desktop_name()?;
    let name = verify_desktop(token);
    let _desktop = create_desktop(&name)?;
    let ready = create_event(token, "shell")?;
    let shell = ShellProcess(start_process(
        &wide(&name),
        &["--shell", "--verify-shell", "--session-token", token],
        false,
    )?);
    verify_watchdog(token, shell.0.id, &original_name)?;

    wait_until_ready(&ready, &shell.0, "Shell verification child")?;
    wait_for_exit(
        &shell.0,
        VERIFY_SHELL_TIMEOUT_MS,
        "Shell verification child",
    )?;
    check_verification_input(&original_name)
}

fn verify_watchdog(token: &str, shell_id: u32, original_name: &[u16]) -> Result<(), String> {
    let wake = create_event(token, "guard-test-wake")?;
    let guard_ready = create_event(token, "guard")?;
    let guard = start_guard(
        &wide(&verify_desktop(token)),
        token,
        shell_id,
        "--verify-guard",
    )?;
    wait_until_ready(&guard_ready, &guard, "Verification watchdog")?;
    check_verification_input(original_name)?;
    if unsafe { SetEvent(wake.0) } == 0 {
        return Err(win_error("Waking the verification watchdog"));
    }
    wait_for_exit(&guard, VERIFY_GUARD_TIMEOUT_MS, "Verification watchdog")?;
    check_verification_input(original_name)?;
    crate::log(
        "PASS watchdog registered Ctrl+Alt+F11 on the isolated desktop, handled the test wake, and left the input desktop in place.",
    );

    Ok(())
}

fn run_interactive(token: &str, timed: bool) -> Result<(), String> {
    let _lock = session_lock(true)?;
    let (original, original_name) = original_desktop()?;
    let desktop = create_desktop(SESSION_DESKTOP)?;
    let ready = create_event(token, "shell")?;
    let mut args = vec!["--shell"];
    if timed {
        args.push("--timed");
    }
    args.extend(["--session-token", token]);
    let shell = ShellProcess(start_process(&wide(SESSION_DESKTOP), &args, true)?);
    wait_until_ready(&ready, &shell.0, "Shell child")?;

    let guard_ready = create_event(token, "guard")?;
    let guard = start_guard(
        &original_name,
        token,
        shell.0.id,
        if timed {
            "--timed-guard"
        } else {
            "--interactive-guard"
        },
    )?;
    wait_until_ready(&guard_ready, &guard, "Desktop watchdog")?;

    ensure_running(&shell.0, "Shell child")?;
    ensure_running(&guard, "Desktop watchdog")?;
    if input_desktop_name()? != original_name {
        return Err("The input desktop changed during startup. Start ShellWiz again from the active desktop.".into());
    }
    if unsafe { SwitchDesktop(desktop.0) } == 0 {
        return Err("Windows refused to activate the ShellWiz desktop.".into());
    }

    let switched_at = Instant::now();
    let handles = [shell.0.handle.0, guard.handle.0];
    let timeout = if timed { TIMED_SESSION_MS } else { INFINITE };
    let ended = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, timeout) };
    let success = matches!(ended, WAIT_OBJECT_0 | 1) || (timed && ended == WAIT_TIMEOUT);
    let failure = (!success).then(|| win_error("Waiting for the ShellWiz session"));
    // Both the launcher and the watchdog can restore the desktop independently.
    // Restore before waiting for a potentially unresponsive shell to close.
    restore_original(&original, &original_name);
    if timed {
        crate::log(&format!(
            "Timed session confirmed the original input desktop after {:.2} seconds.",
            switched_at.elapsed().as_secs_f64()
        ));
    }
    if let Some(error) = failure {
        return Err(error);
    }
    if ended != WAIT_OBJECT_0 {
        close_shell_windows(&desktop, shell.0.id);
    }
    wait_for_exit(&shell.0, SHELL_CLOSE_TIMEOUT_MS, "Shell child")?;
    if ended == WAIT_OBJECT_0 + 1 {
        wait_for_exit(&guard, 0, "Desktop watchdog")?;
    }
    Ok(())
}

fn start_guard(
    startup_desktop: &[u16],
    token: &str,
    shell_id: u32,
    mode: &str,
) -> Result<Process, String> {
    let host_id = std::process::id().to_string();
    let shell_id = shell_id.to_string();
    start_process(
        startup_desktop,
        &["--session-guard", token, &host_id, &shell_id, mode],
        true,
    )
}

pub fn signal_ready() -> Result<(), String> {
    let token = shell_token()?;
    let verify = env::args().any(|arg| arg == "--verify-shell");
    let standalone = env::args().any(|arg| arg == "--standalone");
    let name = shell_desktop(&token, verify, standalone);
    if thread_desktop_name()? != wide(&name) {
        return Err("The shell is attached to the wrong Windows desktop.".into());
    }
    if standalone && unsafe { GetShellWindow() }.is_null() {
        return Err("The standalone wallpaper has not registered its shell window.".into());
    }
    signal_event(&token, "shell")
}

pub(crate) fn shell_token() -> Result<String, String> {
    env::args()
        .skip_while(|arg| arg != "--session-token")
        .nth(1)
        .filter(|value| valid_token(value))
        .ok_or_else(|| "Shell mode requires a session token from the ShellWiz launcher.".into())
}

fn shell_desktop(token: &str, verify: bool, standalone: bool) -> String {
    if verify {
        verify_desktop(token)
    } else if standalone {
        DEFAULT_DESKTOP.to_owned()
    } else {
        SESSION_DESKTOP.to_owned()
    }
}

pub fn run_guard() -> Result<(), String> {
    let mut args = env::args().skip(2);
    let token = args
        .next()
        .filter(|value| valid_token(value))
        .ok_or("Desktop watchdog requires a launcher token.")?;
    let host_id = parse_process_id(args.next(), "launcher")?;
    let shell_id = parse_process_id(args.next(), "shell")?;
    let mode = args.next();
    let (verify, timed) = match mode.as_deref() {
        Some("--verify-guard") => (true, false),
        Some("--timed-guard") => (false, true),
        Some("--interactive-guard") => (false, false),
        _ => return Err("Unknown desktop watchdog mode.".into()),
    };
    let host = watch_process(host_id, "Opening the launcher for the desktop watchdog")?;
    let shell = watch_process(shell_id, "Opening the shell for the desktop watchdog")?;

    let _lock = if verify {
        None
    } else {
        check_watchdog_job()?;
        Some(session_lock(false)?)
    };
    let original = (!verify).then(original_desktop).transpose()?;
    let input_before_test = verify.then(input_desktop_name).transpose()?;
    let verification_wake = verify.then(|| open_guard_test_event(&token)).transpose()?;
    let initial_thread_desktop = unsafe { GetThreadDesktop(GetCurrentThreadId()) };
    let name = if verify {
        wide(&verify_desktop(&token))
    } else {
        wide(SESSION_DESKTOP)
    };
    let raw = unsafe { OpenDesktopW(name.as_ptr(), 0, 0, DESKTOP_ACCESS) };
    if raw.is_null() {
        return Err(win_error("Opening the ShellWiz desktop for its watchdog"));
    }
    let desktop = Desktop(raw);
    if verify {
        if thread_desktop_name()? != name || input_desktop_name()? == name {
            return Err("The verification watchdog requires its isolated desktop.".into());
        }
    } else if unsafe { SetThreadDesktop(desktop.0) } == 0 {
        return Err(win_error("Attaching the watchdog to the ShellWiz desktop"));
    }

    let result = (|| {
        if thread_desktop_name()? != name {
            return Err("The watchdog is attached to the wrong Windows desktop.".into());
        }
        let mut handles = vec![host.0, shell.0];
        if let Some(wake) = &verification_wake {
            handles.push(wake.0);
        }

        let wake = watch_session(&token, &handles, timed);
        if let Some((original, original_name)) = original {
            restore_original(&original, &original_name);
            if timed
                && wake
                    .as_ref()
                    .is_ok_and(|reason| *reason == GuardWake::Deadline)
            {
                crate::log(
                    "The timed watchdog reached its deadline and confirmed the original input desktop.",
                );
            }
            if wake.is_ok() && unsafe { WaitForSingleObject(shell.0, 0) } == WAIT_TIMEOUT {
                close_shell_windows(&desktop, shell_id);
            }
        }
        if let Some(input) = input_before_test {
            if wake? != GuardWake::Simulation {
                return Err(
                    "The verification watchdog exited before the expected test wake.".into(),
                );
            }
            check_verification_input(&input)?;
        } else {
            wake?;
        }
        Ok(())
    })();
    if !verify {
        unsafe { SetThreadDesktop(initial_thread_desktop) };
    }
    result
}

pub fn check_watchdog_job() -> Result<(), String> {
    let mut in_job = 0;
    if unsafe { IsProcessInJob(GetCurrentProcess(), null_mut(), &mut in_job) } == 0 {
        return Err(win_error(
            "Checking whether the desktop watchdog belongs to a Windows job",
        ));
    }
    if in_job == 0 {
        return Ok(());
    }

    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    if unsafe {
        QueryInformationJobObject(
            null_mut(),
            JobObjectExtendedLimitInformation,
            (&mut limits as *mut JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            null_mut(),
        )
    } == 0
    {
        return Err(win_error(
            "Checking the desktop watchdog's Windows job limits",
        ));
    }
    if limits.BasicLimitInformation.LimitFlags & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE != 0 {
        return Err("This Windows job would terminate the desktop watchdog along with the launcher. Start ShellWiz from Windows Explorer.".into());
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GuardWake {
    ProcessExit,
    Shortcut,
    Quit,
    Deadline,
    Simulation,
}

struct RecoveryHotkey;

impl Drop for RecoveryHotkey {
    fn drop(&mut self) {
        unsafe { UnregisterHotKey(null_mut(), HOTKEY_ID) };
    }
}

fn register_recovery() -> Result<RecoveryHotkey, String> {
    // Make the watchdog's thread message queue available before binding
    // the shortcut to it.
    let mut message = MSG::default();
    unsafe { PeekMessageW(&mut message, null_mut(), WM_HOTKEY, WM_HOTKEY, 0) };
    let modifiers = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
    if unsafe { RegisterHotKey(null_mut(), HOTKEY_ID, modifiers, u32::from(VK_F11)) } == 0 {
        return Err(win_error("Registering the Ctrl+Alt+F11 recovery shortcut"));
    }
    Ok(RecoveryHotkey)
}

fn watch_session(token: &str, handles: &[HANDLE], timed: bool) -> Result<GuardWake, String> {
    let _recovery = register_recovery()?;
    let deadline =
        timed.then(|| Instant::now() + Duration::from_millis(u64::from(TIMED_SESSION_MS)));
    signal_event(token, "guard").and_then(|()| wait_for_recovery(handles, deadline))
}

fn wait_for_recovery(handles: &[HANDLE], deadline: Option<Instant>) -> Result<GuardWake, String> {
    let count = handles.len() as u32;
    loop {
        let wait_ms = if let Some(deadline) = deadline {
            let remaining = deadline
                .saturating_duration_since(Instant::now())
                .as_millis() as u32;
            if remaining == 0 {
                return Ok(GuardWake::Deadline);
            }
            remaining
        } else {
            INFINITE
        };
        match unsafe {
            MsgWaitForMultipleObjectsEx(
                count,
                handles.as_ptr(),
                wait_ms,
                QS_HOTKEY | QS_POSTMESSAGE,
                MWMO_INPUTAVAILABLE,
            )
        } {
            WAIT_OBJECT_0 | 1 => return Ok(GuardWake::ProcessExit),
            WAIT_TIMEOUT => return Ok(GuardWake::Deadline),
            2 if count == 3 => return Ok(GuardWake::Simulation),
            messages if messages == count => {
                let mut message = MSG::default();
                if unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                    if message.message == WM_QUIT {
                        return Ok(GuardWake::Quit);
                    }
                    if count == 2
                        && message.message == WM_HOTKEY
                        && message.wParam == HOTKEY_ID as usize
                    {
                        return Ok(GuardWake::Shortcut);
                    }
                }
            }
            _ => return Err(win_error("Waiting for the desktop recovery shortcut")),
        }
    }
}

fn restore_original(original: &Desktop, original_name: &[u16]) {
    let shell_name = wide(SESSION_DESKTOP);
    loop {
        if let Ok(name) = input_desktop_name() {
            if name == original_name {
                return;
            }
            if name == shell_name
                && unsafe { SwitchDesktop(original.0) } != 0
                && input_desktop_name().is_ok_and(|active| active == original_name)
            {
                return;
            }
        }
        // A lock or secure prompt can temporarily change the active desktop.
        // Keep the original open and retry once Windows returns to our desktop.
        thread::sleep(Duration::from_millis(250));
    }
}

fn check_verification_input(expected: &[u16]) -> Result<(), String> {
    if input_desktop_name()? != expected {
        return Err(
            "The active Windows desktop changed during isolated watchdog verification.".into(),
        );
    }
    Ok(())
}

fn close_shell_windows(desktop: &Desktop, shell_id: u32) {
    unsafe extern "system" fn close_shell_window(hwnd: HWND, shell_id: isize) -> i32 {
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
        if owner == shell_id as u32 {
            unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
        }
        1
    }

    unsafe { EnumDesktopWindows(desktop.0, Some(close_shell_window), shell_id as isize) };
}

fn ensure_interactive_station() -> Result<(), String> {
    let station = unsafe { GetProcessWindowStation() };
    if station.is_null() || object_name(station)? != wide(STATION) {
        return Err("ShellWiz requires the interactive Windows window station (WinSta0).".into());
    }
    Ok(())
}

fn original_desktop() -> Result<(Desktop, Vec<u16>), String> {
    let original = open_input_desktop(DESKTOP_READOBJECTS | DESKTOP_SWITCHDESKTOP)?;
    let name = object_name(original.0)?;
    if name != thread_desktop_name()? || name == wide(SESSION_DESKTOP) {
        return Err("Start ShellWiz from your active Windows desktop.".into());
    }
    Ok((original, name))
}

/// Child threads normally inherit the desktop selected at process startup.
/// A UI library can already own windows on the worker by the time it starts.
pub(crate) fn join_taskbar_desktop(thread_id: u32) -> Result<(), String> {
    let target = unsafe { GetThreadDesktop(thread_id) };
    if target.is_null() {
        return Err(win_error("Getting the ShellWiz taskbar desktop"));
    }
    let expected = object_name(target)?;
    if thread_desktop_name()? == expected {
        return Ok(());
    }
    if unsafe { SetThreadDesktop(target) } == 0 {
        return Err(win_error("Joining the ShellWiz taskbar desktop"));
    }
    if thread_desktop_name()? != expected {
        return Err("The worker and taskbar desktops differ.".into());
    }
    Ok(())
}

fn thread_desktop_name() -> Result<Vec<u16>, String> {
    let desktop = unsafe { GetThreadDesktop(GetCurrentThreadId()) };
    if desktop.is_null() {
        return Err(win_error("Getting the current thread's Windows desktop"));
    }
    object_name(desktop)
}

fn input_desktop_name() -> Result<Vec<u16>, String> {
    let desktop = open_input_desktop(DESKTOP_READOBJECTS)?;
    object_name(desktop.0)
}

fn open_input_desktop(access: u32) -> Result<Desktop, String> {
    let raw = unsafe { OpenInputDesktop(0, 0, access) };
    if raw.is_null() {
        return Err(win_error("Opening the Windows input desktop"));
    }
    Ok(Desktop(raw))
}

fn open_desktop(name: &[u16]) -> Result<Desktop, String> {
    let raw = unsafe { OpenDesktopW(name.as_ptr(), 0, 0, DESKTOP_ACCESS) };
    if raw.is_null() {
        return Err(win_error("Opening the shell desktop"));
    }
    Ok(Desktop(raw))
}

fn object_name(handle: HANDLE) -> Result<Vec<u16>, String> {
    let mut needed = 0;
    unsafe { GetUserObjectInformationW(handle, UOI_NAME, null_mut(), 0, &mut needed) };
    if needed == 0 {
        return Err(win_error(
            "Getting the Windows desktop or station name length",
        ));
    }

    let mut name = vec![0u16; (needed as usize).div_ceil(size_of::<u16>())];
    let ok = unsafe {
        GetUserObjectInformationW(
            handle,
            UOI_NAME,
            name.as_mut_ptr().cast(),
            (name.len() * size_of::<u16>()) as u32,
            &mut needed,
        )
    };
    if ok == 0 {
        return Err(win_error("Reading the Windows desktop or station name"));
    }
    if let Some(count) = name.iter().position(|&value| value == 0) {
        name.truncate(count + 1);
    }
    Ok(name)
}

fn create_desktop(name: &str) -> Result<Desktop, String> {
    let name = wide(name);
    let thread_id = unsafe { GetCurrentThreadId() };
    let previous = unsafe { GetThreadDesktop(thread_id) };
    if previous.is_null() {
        return Err(win_error("Getting the desktop of the ShellWiz launcher"));
    }

    let raw = unsafe { CreateDesktopW(name.as_ptr(), null(), null(), 0, DESKTOP_ACCESS, null()) };
    if raw.is_null() {
        return Err(win_error("Creating the isolated Windows desktop"));
    }
    let desktop = Desktop(raw);
    if unsafe { GetThreadDesktop(thread_id) } != previous
        && unsafe { SetThreadDesktop(previous) } == 0
    {
        return Err(win_error("Preserving the launcher thread's desktop"));
    }
    Ok(desktop)
}

fn verify_desktop(token: &str) -> String {
    format!("ShellWiz-Verify-{token}")
}

fn valid_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
}

fn session_lock(require_new: bool) -> Result<KernelHandle, String> {
    let (lock, existed) = open_named_lock(SESSION_LOCK)?;
    if require_new && existed {
        return Err("A ShellWiz session is already running or restoring your desktop.".into());
    }
    if !require_new && !existed {
        return Err("The ShellWiz launcher is no longer holding its session lock.".into());
    }
    Ok(lock)
}

fn open_named_lock(name: &str) -> Result<(KernelHandle, bool), String> {
    let name = wide(name);
    unsafe { SetLastError(0) };
    let raw = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
    if raw.is_null() {
        return Err(win_error("Opening the ShellWiz session lock"));
    }
    let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    Ok((KernelHandle(raw), existed))
}

fn event_name(token: &str, role: &str) -> Vec<u16> {
    wide(&format!(r"Local\ShellWiz.{token}.{role}.Ready"))
}

fn create_event(token: &str, role: &str) -> Result<KernelHandle, String> {
    let name = event_name(token, role);
    unsafe { SetLastError(0) };
    let raw = unsafe { CreateEventW(null(), 1, 0, name.as_ptr()) };
    if raw.is_null() {
        return Err(win_error("Creating the ShellWiz readiness event"));
    }
    let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let event = KernelHandle(raw);
    if existed {
        return Err("The ShellWiz readiness event already exists.".into());
    }
    Ok(event)
}

fn open_guard_test_event(token: &str) -> Result<KernelHandle, String> {
    let name = event_name(token, "guard-test-wake");
    let raw = unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr()) };
    if raw.is_null() {
        return Err(win_error("Opening the verification watchdog wake event"));
    }
    Ok(KernelHandle(raw))
}

fn signal_event(token: &str, role: &str) -> Result<(), String> {
    let name = event_name(token, role);
    let raw = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
    if raw.is_null() {
        return Err(win_error("Opening the ShellWiz readiness event"));
    }
    let event = KernelHandle(raw);
    if unsafe { SetEvent(event.0) } == 0 {
        return Err(win_error("Signaling ShellWiz readiness"));
    }
    Ok(())
}

fn parse_process_id(pid: Option<String>, role: &str) -> Result<u32, String> {
    pid.and_then(|pid| pid.parse::<u32>().ok())
        .ok_or_else(|| format!("Desktop watchdog requires a {role} process ID."))
}

fn watch_process(pid: u32, action: &str) -> Result<KernelHandle, String> {
    let raw = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if raw.is_null() {
        return Err(win_error(action));
    }
    Ok(KernelHandle(raw))
}

fn start_process(desktop: &[u16], args: &[&str], detached: bool) -> Result<Process, String> {
    let exe = env::current_exe().map_err(|error| format!("Finding ShellWiz: {error}"))?;
    start_executable(&exe, desktop, args, detached)
}

fn start_executable(
    exe: &Path,
    desktop: &[u16],
    args: &[&str],
    detached: bool,
) -> Result<Process, String> {
    let executable = exe.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    // The executable path cannot contain a quote. All arguments here are
    // fixed switches, decimal IDs, or the generated alphanumeric token.
    let mut command = vec![b'"' as u16];
    command.extend(exe.as_os_str().encode_wide());
    command.push(b'"' as u16);
    if !args.is_empty() {
        command.push(b' ' as u16);
        command.extend(args.join(" ").encode_utf16());
    }
    command.push(0);

    let mut target = r"WinSta0\".encode_utf16().collect::<Vec<_>>();
    target.extend_from_slice(desktop);
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        lpDesktop: target.as_mut_ptr(),
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();
    let flags = if detached { CREATE_NO_WINDOW } else { 0 };
    if unsafe {
        CreateProcessW(
            executable.as_ptr(),
            command.as_mut_ptr(),
            null(),
            null(),
            0,
            flags,
            null(),
            null(),
            &startup,
            &mut process,
        )
    } == 0
    {
        return Err(win_error(&format!(
            "Starting {} on its assigned desktop",
            exe.display()
        )));
    }
    let _initial_thread = KernelHandle(process.hThread);
    Ok(Process {
        handle: KernelHandle(process.hProcess),
        id: process.dwProcessId,
    })
}

fn wait_until_ready(ready: &KernelHandle, process: &Process, label: &str) -> Result<(), String> {
    let handles = [ready.0, process.handle.0];
    // Readiness takes precedence for verification, where the child can
    // signal its event and exit before the launcher resumes.
    match unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, STARTUP_TIMEOUT_MS) } {
        WAIT_OBJECT_0 => Ok(()),
        1 => Err(format!(
            "{label} exited before readiness (exit code {}). {}",
            exit_code(process)?,
            if label.ends_with("watchdog") {
                "Check %TEMP%\\ShellWiz-prototype.log for the Windows job or Ctrl+Alt+F11 registration failure."
            } else {
                "Check %TEMP%\\ShellWiz-prototype.log for window creation and renderer errors."
            }
        )),
        WAIT_TIMEOUT => Err(format!("{label} timed out before it reported readiness.")),
        _ => Err(win_error("Waiting for ShellWiz readiness")),
    }
}

fn ensure_running(process: &Process, label: &str) -> Result<(), String> {
    match unsafe { WaitForSingleObject(process.handle.0, 0) } {
        WAIT_TIMEOUT => Ok(()),
        WAIT_OBJECT_0 => Err(format!("{label} exited before desktop activation.")),
        _ => Err(win_error(
            "Checking whether the ShellWiz process is running",
        )),
    }
}

fn wait_for_exit(process: &Process, timeout: u32, label: &str) -> Result<(), String> {
    match unsafe { WaitForSingleObject(process.handle.0, timeout) } {
        WAIT_OBJECT_0 => {
            let code = exit_code(process)?;
            if code == 0 {
                Ok(())
            } else {
                Err(format!("{label} exited with code {code}."))
            }
        }
        WAIT_TIMEOUT => Err(format!("{label} timed out during shutdown.")),
        _ => Err(win_error("Waiting for the ShellWiz process to exit")),
    }
}

fn exit_code(process: &Process) -> Result<u32, String> {
    let mut code = 0;
    if unsafe { GetExitCodeProcess(process.handle.0, &mut code) } == 0 {
        return Err(win_error("Reading the ShellWiz process exit code"));
    }
    Ok(code)
}

fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain([0]).collect()
}

fn win_error(action: &str) -> String {
    format!("{action}: {}", io::Error::last_os_error())
}

/// A desktop window must join the exact same desktop as its taskbar even
/// when the latter is being tested without switching the input desktop.
pub fn background(parent: isize, verify: bool) -> Result<u32, String> {
    let target = thread_desktop_name()?;
    let token = shell_token()?;
    let standalone = env::args().any(|arg| arg == "--standalone");
    let expected = shell_desktop(&token, verify, standalone);
    if target != wide(&expected) {
        return Err("ShellWiz background must be started by its own desktop.".into());
    }
    if standalone {
        let property = standalone_bar_property(&token);
        let marker = std::ptr::dangling_mut::<std::ffi::c_void>();
        if unsafe { SetPropW(parent as HWND, property.as_ptr(), marker) } == 0 {
            return Err(win_error("Publishing the standalone taskbar window"));
        }
        signal_event(&token, "bar")?;
        return Ok(0);
    }
    Ok(start_background(&target, parent, std::process::id(), verify, false)?.id)
}

fn start_background(
    target: &[u16],
    hwnd: isize,
    pid: u32,
    verify: bool,
    standalone: bool,
) -> Result<Process, String> {
    let hwnd = hwnd.to_string();
    let pid = pid.to_string();
    let mut args = vec!["--backdrop", &hwnd, &pid];
    if standalone {
        args.push("--standalone");
    }
    args.push(if verify {
        "--verify-shell"
    } else {
        "--interactive"
    });
    start_process(target, &args, true)
}
