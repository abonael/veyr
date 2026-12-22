use serde_json::{json, Value};
use std::ptr;
use std::{fs, sync::mpsc, time::Instant};
use windows::Win32::{Foundation::*, System::Com::*};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[cfg(test)]
use windows::Win32::UI::WindowsAndMessaging::*;
mod backend;
mod cache;
mod library;
mod install;
mod tuning;
pub use backend::State;
pub fn dispatch(state: &mut State, v: Value, window: isize) -> Option<Value> {
    if v["op"] == "poll" {
        return state.poll();
    }
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let reply = state.handle(v, HWND(window as *mut _));
        if init {
            CoUninitialize()
        }
        reply
    }
}
impl Drop for State {
    fn drop(&mut self) {
        self.cancel()
    }
}
use windows::core::w;
