//! Windows knows the launcher's window as the browser that draws it. This gives
//! that window its own name, icon and pin target on the taskbar.

use std::{ffi::c_void, path::Path};
use windows::Win32::Foundation::HWND;

type Ptr = *mut c_void;
#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
#[repr(C)]
struct Key(Guid, u32);
/// A PROPVARIANT that holds one string.
#[repr(C)]
struct Text {
    kind: u16,
    reserved: [u16; 3],
    text: *const u16,
    rest: usize,
}
/// IPropertyStore's functions, in the order of its interface.
#[repr(C)]
struct Store {
    query: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(Ptr) -> u32,
    get_count: usize,
    get_at: usize,
    get_value: usize,
    set_value: unsafe extern "system" fn(Ptr, *const Key, *const Text) -> i32,
    commit: unsafe extern "system" fn(Ptr) -> i32,
}
#[link(name = "shell32")]
extern "system" {
    fn SHGetPropertyStoreForWindow(w: Ptr, id: *const Guid, out: *mut Ptr) -> i32;
    fn ExtractIconExW(file: *const u16, index: i32, large: *mut Ptr, small: *mut Ptr, n: u32) -> u32;
}
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: Ptr, mode: u32) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn SendMessageTimeoutW(w: Ptr, m: u32, wp: usize, lp: isize, flags: u32, ms: u32, out: *mut usize) -> isize;
}

const STORE: Guid = Guid(0x886d8eeb, 0x8cf2, 0x4446, [0x8d, 0x02, 0xcd, 0xba, 0x1d, 0xbd, 0xcf, 0x99]);
/// System.AppUserModel.*
fn key(id: u32) -> Key {
    Key(Guid(0x9f4c2855, 0x9f79, 0x4b39, [0xa8, 0xd0, 0xe1, 0xd4, 0x2d, 0xe1, 0xd5, 0xf3]), id)
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Names the window. `true` when Windows took every value.
pub fn name(w: HWND, exe: &Path) -> bool {
    let exe = exe.display().to_string();
    // The name and command count only together, and the identity goes last.
    let values = [
        (2, format!("\"{exe}\"")),
        // By its resource number. Windows keeps an icon it has seen under the same
        // name, so a new logo takes the next number here, in veyr.rc and in the identity.
        (3, format!("{exe},-2")),
        (4, "Veyr".to_owned()),
        (5, "Veyr.Launcher.2".to_owned()),
    ];
    unsafe {
        CoInitializeEx(std::ptr::null_mut(), 2);
        let mut store: Ptr = std::ptr::null_mut();
        if SHGetPropertyStoreForWindow(w.0, &STORE, &mut store) < 0 || store.is_null() {
            return false;
        }
        let table = &**store.cast::<*const Store>();
        let mut ok = true;
        for (id, value) in values {
            let value = wide(&value);
            let text = Text { kind: 31, reserved: [0; 3], text: value.as_ptr(), rest: 0 };
            ok &= (table.set_value)(store, &key(id), &text) >= 0;
        }
        ok &= (table.commit)(store) >= 0;
        (table.release)(store);
        ok
    }
}

/// The program's own icon, for windows that belong to another program.
pub struct Icon {
    large: Ptr,
    small: Ptr,
}
impl Icon {
    pub fn load(exe: &Path) -> Self {
        let file = wide(&exe.display().to_string());
        let mut icon = Self { large: std::ptr::null_mut(), small: std::ptr::null_mut() };
        unsafe {
            ExtractIconExW(file.as_ptr(), 0, &mut icon.large, &mut icon.small, 1);
        }
        icon
    }
    pub fn put(&self, w: HWND) {
        for (size, icon) in [(1, self.large), (0, self.small)] {
            if !icon.is_null() {
                let mut out = 0;
                // WM_SETICON. A window that does not answer is left alone.
                unsafe {
                    SendMessageTimeoutW(w.0, 0x80, size, icon as isize, 2, 500, &mut out);
                }
            }
        }
    }
}
