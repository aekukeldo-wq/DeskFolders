#![cfg(target_os = "windows")]
use std::ffi::c_void;
use std::iter;
use std::os::windows::ffi::OsStrExt;
use std::ffi::OsStr;

type Hwnd = *mut c_void;
type Bool = i32;
type Lparam = isize;
const GWLP_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
const WS_CHILD: isize = 0x4000_0000;
const WS_POPUP: isize = 0x8000_0000u32 as isize;
const WS_VISIBLE: isize = 0x1000_0000;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const WM_SPAWN_WORKERW: u32 = 0x052C;

#[link(name = "user32")]
extern "system" {
    fn SetProcessDpiAwarenessContext(value: isize) -> Bool;
    fn FindWindowW(class_name: *const u16, window_name: *const u16) -> Hwnd;
    fn FindWindowExW(parent: Hwnd, child_after: Hwnd, class_name: *const u16, window_name: *const u16) -> Hwnd;
    fn SendMessageTimeoutW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize, flags: u32, timeout: u32, result: *mut usize) -> isize;
    fn EnumWindows(callback: Option<unsafe extern "system" fn(Hwnd, Lparam) -> Bool>, param: Lparam) -> Bool;
    fn EnumChildWindows(parent: Hwnd, callback: Option<unsafe extern "system" fn(Hwnd, Lparam) -> Bool>, param: Lparam) -> Bool;
    fn GetWindowTextLengthW(hwnd: Hwnd) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, text: *mut u16, max_count: i32) -> i32;
    fn SetParent(child: Hwnd, new_parent: Hwnd) -> Hwnd;
    fn GetParent(hwnd: Hwnd) -> Hwnd;
    fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    fn SetWindowPos(hwnd: Hwnd, insert_after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> Bool;
}

pub fn enable_per_monitor_dpi() {
    // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4. Must be set before creating HWNDs.
    unsafe { let _ = SetProcessDpiAwarenessContext(-4); }
}

fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(iter::once(0)).collect()
}

unsafe extern "system" fn find_workerw(top: Hwnd, output: Lparam) -> Bool {
    let defview = FindWindowExW(top, std::ptr::null_mut(), wide("SHELLDLL_DefView").as_ptr(), std::ptr::null());
    if !defview.is_null() {
        let worker = FindWindowExW(std::ptr::null_mut(), top, wide("WorkerW").as_ptr(), std::ptr::null());
        if !worker.is_null() {
            *(output as *mut Hwnd) = worker;
            return 0;
        }
    }
    1
}

unsafe fn desktop_workerw() -> Hwnd {
    let progman = FindWindowW(wide("Progman").as_ptr(), std::ptr::null());
    if progman.is_null() { return std::ptr::null_mut(); }
    let mut result = 0usize;
    let _ = SendMessageTimeoutW(progman, WM_SPAWN_WORKERW, 0, 0, 0, 1000, &mut result);
    let mut worker: Hwnd = std::ptr::null_mut();
    let _ = EnumWindows(Some(find_workerw), &mut worker as *mut Hwnd as Lparam);
    worker
}

unsafe extern "system" fn attach_matching(hwnd: Hwnd, param: Lparam) -> Bool {
    let request = &*(param as *const Request);
    let length = GetWindowTextLengthW(hwnd);
    if length <= 0 || length > 512 { return 1; }
    let mut buffer = vec![0u16; length as usize + 1];
    let read = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
    if read <= 0 { return 1; }
    let title = String::from_utf16_lossy(&buffer[..read as usize]);
    if title != request.title { return 1; }

    let worker = desktop_workerw();
    if worker.is_null() || GetParent(hwnd) == worker { return 1; }

    let style = GetWindowLongPtrW(hwnd, GWLP_STYLE);
    SetWindowLongPtrW(hwnd, GWLP_STYLE, (style & !WS_POPUP) | WS_CHILD | WS_VISIBLE);
    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style | WS_EX_TOOLWINDOW);

    // SetParent returns the PREVIOUS parent, which is legitimately NULL for a top-level window.
    let _previous_parent = SetParent(hwnd, worker);
    if GetParent(hwnd) != worker { return 1; }
    let _ = SetWindowPos(hwnd, std::ptr::null_mut(), request.x, request.y, 0, 0,
        SWP_NOACTIVATE | SWP_FRAMECHANGED);
    0
}

struct Request { title: String, x: i32, y: i32 }

pub fn attach_window_by_title(title: &str, x: f32, y: f32) {
    let request = Request { title: title.to_owned(), x: x.round() as i32, y: y.round() as i32 };
    unsafe { let _ = EnumChildWindows(std::ptr::null_mut(), Some(attach_matching), &request as *const Request as Lparam); }
}
