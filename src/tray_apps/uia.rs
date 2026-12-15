//! Discover and act on Explorer's notification icons through UI Automation.

use std::{fmt, io, ptr::NonNull};

use windows::Win32::Foundation::HWND as AutomationHwnd;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    SAFEARRAY,
};
use windows::Win32::System::Ole::{
    SafeArrayDestroy, SafeArrayGetDim, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayGetVartype,
};
use windows::Win32::System::Variant::VT_I4;
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationCondition, IUIAutomationElement,
    IUIAutomationElement3, IUIAutomationInvokePattern, TreeScope_Descendants,
    UIA_AutomationIdPropertyId, UIA_ClassNamePropertyId, UIA_InvokePatternId,
};
use windows::core::Interface;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GA_ROOT, GetAncestor, GetClassNameW, GetShellWindow,
    GetWindowThreadProcessId,
};
use windows_sys::core::BOOL;

const TASKBAR: &str = "Shell_TrayWnd";
const OVERFLOW: &str = "TopLevelWindowForOverflowXamlIsland";
const COMPOSITION_BRIDGE: &str = "Windows.UI.Composition.DesktopWindowContentBridge";
const INPUT_SITE: &str = "Windows.UI.Input.InputSite.WindowClass";
const ITEM_ID: &str = "NotifyItemIcon";
const ITEM_CLASS: &str = "SystemTray.NormalButton";

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Shell {
    hwnd: isize,
    pid: u32,
}

impl Shell {
    fn current() -> Option<Self> {
        let hwnd = unsafe { GetShellWindow() };
        let pid = window_pid(hwnd);
        (pid != 0).then_some(Self {
            hwnd: hwnd as isize,
            pid,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Owner {
    shell: Shell,
    root: isize,
    provider: isize,
}

impl Owner {
    fn is_current(self) -> bool {
        let root = self.root as HWND;
        let provider = self.provider as HWND;
        Shell::current() == Some(self.shell)
            && window_pid(root) == self.shell.pid
            && window_pid(provider) == self.shell.pid
            && is_tray_root(&window_class(root))
            && (root == provider
                || (unsafe { GetAncestor(provider, GA_ROOT) } == root
                    && matches!(
                        window_class(provider).as_str(),
                        COMPOSITION_BRIDGE | INPUT_SITE
                    )))
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct Key {
    owner: Owner,
    runtime_id: Vec<i32>,
    name: Vec<u16>,
}

impl fmt::Debug for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Key").finish_non_exhaustive()
    }
}

pub(super) struct Item {
    pub name: String,
    pub key: Key,
    pub enabled: bool,
}

struct Apartment;

impl Apartment {
    fn enter() -> windows::core::Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct Automation {
    client: IUIAutomation,
    condition: IUIAutomationCondition,
}

impl Automation {
    fn new() -> windows::core::Result<Self> {
        let client: IUIAutomation =
            unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)? };
        let condition = unsafe {
            let id = client.CreatePropertyCondition(UIA_AutomationIdPropertyId, &ITEM_ID.into())?;
            let class =
                client.CreatePropertyCondition(UIA_ClassNamePropertyId, &ITEM_CLASS.into())?;
            client.CreateAndCondition(&id, &class)?
        };
        Ok(Self { client, condition })
    }

    fn scan(&self, owner: Owner) -> windows::core::Result<Vec<(Item, IUIAutomationElement)>> {
        let root = unsafe {
            self.client
                .ElementFromHandle(AutomationHwnd(owner.provider as HWND))?
        };
        let found = unsafe { root.FindAll(TreeScope_Descendants, &self.condition)? };
        let mut items = Vec::new();
        for index in 0..unsafe { found.Length()? } {
            // Explorer may remove an item between enumeration and property retrieval.
            if let Ok(element) = unsafe { found.GetElement(index) }
                && let Some(item) = current_item(owner, &element)
            {
                items.push((item, element));
            }
        }
        Ok(items)
    }
}

/// Run on a worker thread with no UI windows.
pub(super) fn read() -> Result<Vec<Item>, String> {
    let Some(shell) = Shell::current() else {
        return Ok(Vec::new());
    };
    let _apartment = Apartment::enter().map_err(|error| uia_error("initialization", error))?;
    let automation = Automation::new().map_err(|error| uia_error("setup", error))?;
    let mut items = Vec::new();
    let mut scanned = false;
    let mut first_error = None;
    for root in tray_roots(shell)? {
        // The XAML composition bridge exposes the icons even when the overflow panel
        // is hidden. InputSite can expose the same tree, so use it only as a fallback.
        let (bridges, input_sites) = child_providers(shell, root);
        let start = items.len();
        for providers in [bridges, input_sites, vec![root]] {
            for provider in providers {
                let owner = Owner {
                    shell,
                    root: root as isize,
                    provider: provider as isize,
                };
                if owner.is_current() {
                    match automation.scan(owner) {
                        Ok(found) => {
                            scanned = true;
                            items.extend(found.into_iter().map(|(item, _)| item));
                        }
                        Err(error) => {
                            first_error.get_or_insert(error);
                        }
                    }
                }
            }
            if items.len() > start {
                break;
            }
        }
    }
    if !scanned && let Some(error) = first_error {
        return Err(uia_error("tray discovery", error));
    }
    Ok(items)
}

/// Resolve the exact item again on a worker thread before asking its provider to act.
pub(super) fn act(key: &Key, context: bool) -> Result<(), String> {
    const ITEM_GONE: &str = "The selected tray app is no longer available.";
    if !key.owner.is_current() {
        return Err(ITEM_GONE.into());
    }
    let _apartment = Apartment::enter().map_err(|error| uia_error("initialization", error))?;
    let automation = Automation::new().map_err(|error| uia_error("setup", error))?;
    let items = automation
        .scan(key.owner)
        .map_err(|error| uia_error("finding the selected tray app", error))?;
    let element = target(items, key).ok_or(ITEM_GONE)?;
    if !key.owner.is_current() {
        return Err(ITEM_GONE.into());
    }
    if context {
        let element: IUIAutomationElement3 = element
            .cast()
            .map_err(|error| uia_error("tray app context menu", error))?;
        unsafe { element.ShowContextMenu() }
            .map_err(|error| uia_error("tray app context menu", error))
    } else {
        let pattern: IUIAutomationInvokePattern =
            unsafe { element.GetCurrentPatternAs(UIA_InvokePatternId) }
                .map_err(|error| uia_error("tray app activation", error))?;
        unsafe { pattern.Invoke() }.map_err(|error| uia_error("tray app activation", error))
    }
}

fn target<T>(items: Vec<(Item, T)>, key: &Key) -> Option<T> {
    let mut matches = items.into_iter().filter(|(item, _)| &item.key == key);
    let (item, value) = matches.next()?;
    (item.enabled && matches.next().is_none()).then_some(value)
}

fn current_item(owner: Owner, element: &IUIAutomationElement) -> Option<Item> {
    let pid = unsafe { element.CurrentProcessId().ok()? };
    if u32::try_from(pid).ok()? != owner.shell.pid {
        return None;
    }
    let name = unsafe { element.CurrentName().ok()? };
    let display = String::from_utf16_lossy(&name);
    if display.trim().is_empty() {
        return None;
    }
    let enabled = unsafe { element.CurrentIsEnabled().ok()?.as_bool() };
    Some(Item {
        name: display,
        key: Key {
            owner,
            runtime_id: runtime_id(element)?,
            name: name.to_vec(),
        },
        enabled,
    })
}

struct RuntimeIdArray(NonNull<SAFEARRAY>);

impl Drop for RuntimeIdArray {
    fn drop(&mut self) {
        let _ = unsafe { SafeArrayDestroy(self.0.as_ptr()) };
    }
}

fn runtime_id(element: &IUIAutomationElement) -> Option<Vec<i32>> {
    let array = RuntimeIdArray(NonNull::new(unsafe { element.GetRuntimeId().ok()? })?);
    let pointer = array.0.as_ptr();
    // UI Automation returns a one-dimensional array of 32-bit integers.
    unsafe {
        if SafeArrayGetDim(pointer) != 1 || SafeArrayGetVartype(pointer).ok()? != VT_I4 {
            return None;
        }
        let first = SafeArrayGetLBound(pointer, 1).ok()?;
        let last = SafeArrayGetUBound(pointer, 1).ok()?;
        if last < first {
            return None;
        }
        (first..=last)
            .map(|index| {
                let mut value = 0i32;
                SafeArrayGetElement(pointer, &index, (&raw mut value).cast()).ok()?;
                Some(value)
            })
            .collect()
    }
}

fn tray_roots(shell: Shell) -> Result<Vec<HWND>, String> {
    let mut windows = Vec::new();
    // EnumWindows calls back synchronously while the vector is on this stack.
    if unsafe { EnumWindows(Some(collect_window), &raw mut windows as LPARAM) } == 0 {
        return Err(format!(
            "Finding Explorer's taskbar: {}",
            io::Error::last_os_error()
        ));
    }
    windows.retain(|&hwnd| window_pid(hwnd) == shell.pid && is_tray_root(&window_class(hwnd)));
    Ok(windows)
}

fn child_providers(shell: Shell, root: HWND) -> (Vec<HWND>, Vec<HWND>) {
    let mut children = Vec::new();
    // EnumChildWindows includes descendants of nonvisible windows.
    unsafe { EnumChildWindows(root, Some(collect_window), &raw mut children as LPARAM) };
    let mut bridges = Vec::new();
    let mut input_sites = Vec::new();
    for hwnd in children {
        if window_pid(hwnd) == shell.pid {
            match window_class(hwnd).as_str() {
                COMPOSITION_BRIDGE => bridges.push(hwnd),
                INPUT_SITE => input_sites.push(hwnd),
                _ => {}
            }
        }
    }
    (bridges, input_sites)
}

unsafe extern "system" fn collect_window(hwnd: HWND, data: LPARAM) -> BOOL {
    unsafe { (&mut *(data as *mut Vec<HWND>)).push(hwnd) };
    1
}

fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

fn window_class(hwnd: HWND) -> String {
    let mut class = [0; 128];
    let length = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    String::from_utf16_lossy(&class[..length as usize])
}

fn is_tray_root(class: &str) -> bool {
    matches!(class, TASKBAR | OVERFLOW)
}

fn uia_error(operation: &str, error: windows::core::Error) -> String {
    format!(
        "Windows UI Automation could not complete {operation} (0x{:08X}).",
        error.code().0
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> Key {
        Key {
            owner: Owner {
                shell: Shell { hwnd: 1, pid: 2 },
                root: 3,
                provider: 4,
            },
            runtime_id: vec![5, 6],
            name: "Example".encode_utf16().collect(),
        }
    }

    fn item(key: Key, enabled: bool) -> Item {
        Item {
            name: String::from_utf16_lossy(&key.name),
            key,
            enabled,
        }
    }

    #[test]
    fn target_requires_the_current_identity() {
        let requested = key();
        let mut different_id = requested.clone();
        different_id.runtime_id[0] += 1;
        let mut different_name = requested.clone();
        different_name.name[0] = u16::from(b'e');
        let mut different_process = requested.clone();
        different_process.owner.shell.pid += 1;
        let mut different_provider = requested.clone();
        different_provider.owner.provider += 1;
        let mismatches = [
            different_id,
            different_name,
            different_process,
            different_provider,
        ];
        for key in &mismatches {
            assert_eq!(target(vec![(item(key.clone(), true), 1)], &requested), None);
        }
        assert_eq!(
            target(vec![(item(requested.clone(), true), 1)], &requested),
            Some(1)
        );
    }

    #[test]
    fn target_rejects_disabled_or_ambiguous_items() {
        let key = key();
        assert_eq!(target(vec![(item(key.clone(), false), 1)], &key), None);
        assert_eq!(
            target(
                vec![(item(key.clone(), true), 1), (item(key.clone(), false), 2)],
                &key
            ),
            None
        );
    }

    #[test]
    #[ignore = "read-only probe of the active Explorer session"]
    fn live_tray_enumeration() {
        let items = read().expect("querying the active Explorer tray");
        let enabled = items.iter().filter(|item| item.enabled).count();
        println!("Tray apps: {} total, {enabled} enabled", items.len());
    }
}
