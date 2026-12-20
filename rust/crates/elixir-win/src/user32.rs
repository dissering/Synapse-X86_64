                                                                                 
                                                                 

use core::ffi::c_void;

use crate::types::*;

pub type EnumWindowsProc = unsafe extern "system" fn(hwnd: *mut c_void, lparam: isize) -> Bool;

#[link(name = "user32")]
extern "system" {
    pub fn EnumWindows(callback: EnumWindowsProc, lparam: isize) -> Bool;
    pub fn GetClassNameW(hwnd: *mut c_void, name: *mut u16, max_count: i32) -> i32;
    pub fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut Dword) -> Dword;
    pub fn IsWindowVisible(hwnd: *mut c_void) -> Bool;
    pub fn GetWindowTextW(hwnd: *mut c_void, text: *mut u16, max_count: i32) -> i32;
    pub fn IsWindow(hwnd: *mut c_void) -> Bool;
    pub fn GetForegroundWindow() -> *mut c_void;
    pub fn SetWindowDisplayAffinity(hwnd: *mut c_void, affinity: Dword) -> Bool;
}

pub const WDA_EXCLUDEFROMCAPTURE: Dword = 0x0000_0011;

pub struct WindowInfo {
    pub hwnd: *mut c_void,
    pub pid: u32,
    pub class_name: String,
    pub title: String,
    pub visible: bool,
}

pub fn window_class(hwnd: *mut c_void) -> String {
    let mut buffer = [0u16; 256];
    let length = unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    if length <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..length as usize])
}

pub fn window_title(hwnd: *mut c_void) -> String {
    let mut buffer = [0u16; 512];
    let length = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    if length <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..length as usize])
}

pub fn enum_windows() -> Vec<WindowInfo> {
    struct Collect {
        items: Vec<WindowInfo>,
    }

    unsafe extern "system" fn callback(hwnd: *mut c_void, lparam: isize) -> Bool {
        let sink = &mut *(lparam as *mut Collect);
        let mut pid: Dword = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }
        sink.items.push(WindowInfo {
            hwnd,
            pid,
            class_name: window_class(hwnd),
            title: window_title(hwnd),
            visible: unsafe { IsWindowVisible(hwnd) } != 0,
        });
        1
    }

    let mut sink = Collect { items: Vec::new() };
    unsafe {
        EnumWindows(callback, &mut sink as *mut Collect as isize);
    }
    sink.items
}

pub fn find_window(pid: u32, class_name: &str) -> Option<*mut c_void> {
    enum_windows()
        .into_iter()
        .find(|window| window.pid == pid && window.class_name == class_name)
        .map(|window| window.hwnd)
}
