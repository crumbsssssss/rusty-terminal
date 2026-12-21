//! Velora's own taskbar button. Windows groups taskbar buttons by an "app ID", and Velora runs inside
//! a Windows Terminal window, so normally it shows Terminal's icon. Velora gives that window its own
//! app ID and its logo (in the theme's colours), and gives Terminal's back when Velora closes.

use std::ffi::c_void;
use std::sync::Mutex;

type Hwnd = *mut c_void;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

#[repr(C)]
struct PropertyKey {
    fmtid: Guid,
    pid: u32,
}

/// A Windows "PROPVARIANT" holding either nothing or a text (24 bytes on 64-bit Windows).
#[repr(C)]
struct PropVariant {
    kind: u16,
    reserved: [u16; 3],
    text: *const u16,
    padding: usize,
}

#[repr(C)]
struct PropertyStoreVtbl {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut PropertyStore) -> u32,
    get_count: usize,
    get_at: usize,
    get_value: usize,
    set_value: unsafe extern "system" fn(*mut PropertyStore, *const PropertyKey, *const PropVariant) -> i32,
    commit: unsafe extern "system" fn(*mut PropertyStore) -> i32,
}

#[repr(C)]
struct PropertyStore {
    vtbl: *const PropertyStoreVtbl,
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetPropertyStoreForWindow(hwnd: Hwnd, riid: *const Guid, store: *mut *mut PropertyStore) -> i32;
}
#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetConsoleWindow() -> Hwnd;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn GetAncestor(hwnd: Hwnd, flags: u32) -> Hwnd;
    fn GetForegroundWindow() -> Hwnd;
    fn GetClassNameW(hwnd: Hwnd, name: *mut u16, size: i32) -> i32;
    fn SendMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn LoadImageW(instance: Hwnd, name: *const u16, kind: u32, width: i32, height: i32, flags: u32) -> isize;
}

const IID_PROPERTY_STORE: Guid = Guid(0x886D8EEB, 0x8CF2, 0x4446, [0x8D, 0x02, 0xCD, 0xBA, 0x1D, 0xBD, 0xCF, 0x99]);
const APP_USER_MODEL: Guid = Guid(0x9F4C2855, 0x9F79, 0x4B39, [0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3]);
const RELAUNCH_COMMAND: u32 = 2;
const RELAUNCH_ICON: u32 = 3;
const RELAUNCH_NAME: u32 = 4;
const APP_ID: u32 = 5;
const WM_SETICON: u32 = 0x80;
const WM_GETICON: u32 = 0x7F;

/// The Terminal window and its own icons (small, big), to give back on exit.
static WINDOW: Mutex<Option<(isize, isize, isize)>> = Mutex::new(None);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Is this a Windows Terminal window (and not, say, Chrome)?
fn is_terminal(hwnd: Hwnd) -> bool {
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), 64) }.max(0) as usize;
    String::from_utf16_lossy(&name[..length]) == "CASCADIA_HOSTING_WINDOW_CLASS"
}

/// The Windows Terminal window Velora runs in: the owner of Velora's hidden console window.
/// If that isn't known, the window in front, but only if it is a terminal: it could be any app.
fn terminal_window() -> Hwnd {
    unsafe {
        let console = GetConsoleWindow();
        let owner = GetAncestor(console, 3); // GA_ROOTOWNER
        if !owner.is_null() && owner != console {
            return owner;
        }
        let front = GetForegroundWindow();
        if front == console || is_terminal(front) { front } else { std::ptr::null_mut() }
    }
}

/// Each logo gets its own app ID: the taskbar keeps showing the first icon it saw for an ID.
fn app_id(icon: &str) -> String {
    let logo = std::path::Path::new(icon).file_stem().unwrap_or_default().to_string_lossy();
    format!("Crumbs.Velora.{logo}")
}

/// Sets (or with None, clears) the window's app ID, relaunch command, icon and name.
fn set_identity(hwnd: Hwnd, icon: Option<&str>) {
    let command = format!("\"{}\"", crate::setup::exe().display());
    let values: [(u32, Option<String>); 4] = [
        (RELAUNCH_COMMAND, icon.map(|_| command)),
        (RELAUNCH_ICON, icon.map(|icon| format!("{icon},0"))),
        (RELAUNCH_NAME, icon.map(|_| "Velora Terminal".to_string())),
        (APP_ID, icon.map(app_id)), // last: this one moves the button
    ];
    unsafe {
        CoInitializeEx(std::ptr::null_mut(), 2);
        let mut store: *mut PropertyStore = std::ptr::null_mut();
        if SHGetPropertyStoreForWindow(hwnd, &IID_PROPERTY_STORE, &mut store) < 0 || store.is_null() {
            return;
        }
        for (pid, value) in values {
            let text = value.as_deref().map(wide);
            let variant = PropVariant {
                kind: if text.is_some() { 31 } else { 0 }, // 31 = text, 0 = nothing
                reserved: [0; 3],
                text: text.as_ref().map_or(std::ptr::null(), |t| t.as_ptr()),
                padding: 0,
            };
            ((*(*store).vtbl).set_value)(store, &PropertyKey { fmtid: Guid(APP_USER_MODEL.0, APP_USER_MODEL.1, APP_USER_MODEL.2, APP_USER_MODEL.3), pid }, &variant);
        }
        ((*(*store).vtbl).commit)(store);
        ((*(*store).vtbl).release)(store);
    }
}

/// Gives the window Velora's taskbar button and logo (the .ico in the theme's colours).
pub(crate) fn apply(icon: &std::path::Path) {
    let hwnd = {
        let mut window = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
        match *window {
            Some((hwnd, _, _)) => hwnd as Hwnd,
            None => {
                let hwnd = terminal_window();
                if hwnd.is_null() {
                    return;
                }
                let small = unsafe { SendMessageW(hwnd, WM_GETICON, 0, 0) };
                let big = unsafe { SendMessageW(hwnd, WM_GETICON, 1, 0) };
                *window = Some((hwnd as isize, small, big));
                hwnd
            }
        }
    };
    let path = icon.display().to_string();
    set_identity(hwnd, None); // clear first, so a new theme's icon is picked up
    set_identity(hwnd, Some(&path));
    let name = wide(&path);
    for (which, size) in [(0, 16), (1, 32)] {
        let handle = unsafe { LoadImageW(std::ptr::null_mut(), name.as_ptr(), 1, size, size, 0x10) }; // an icon, from a file
        if handle != 0 {
            unsafe { SendMessageW(hwnd, WM_SETICON, which, handle) };
        }
    }
}

/// Gives the window back to Windows Terminal's own taskbar button and icon.
pub(crate) fn restore() {
    if let Some((hwnd, small, big)) = WINDOW.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let hwnd = hwnd as Hwnd;
        set_identity(hwnd, None);
        unsafe {
            SendMessageW(hwnd, WM_SETICON, 0, small);
            SendMessageW(hwnd, WM_SETICON, 1, big);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_new_logo_gets_a_new_taskbar_id() {
        assert_eq!(super::app_id("C:\\icons\\ocean-prompt.ico"), "Crumbs.Velora.ocean-prompt");
    }
}
