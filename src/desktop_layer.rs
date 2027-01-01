#![cfg(target_os = "windows")]

use std::ffi::{c_void, OsStr};
use std::iter;
use std::os::windows::ffi::OsStrExt;
use std::sync::{Mutex, OnceLock};
use std::collections::HashMap;
use std::time::{Duration, Instant};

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
const RETRY: Duration = Duration::from_secs(2);
static LAST_SCAN: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();

#[link(name = "user32")]
extern "system" {
    fn SetProcessDpiAwarenessContext(value: isize) -> Bool;
    fn FindWindowW(class_name: *const u16, window_name: *const u16) -> Hwnd;
    fn FindWindowExW(parent: Hwnd, after: Hwnd, class_name: *const u16, window_name: *const u16) -> Hwnd;
    fn SendMessageTimeoutW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize, flags: u32, timeout: u32, result: *mut usize) -> isize;
    fn EnumWindows(callback: Option<unsafe extern "system" fn(Hwnd, Lparam) -> Bool>, param: Lparam) -> Bool;
    fn EnumChildWindows(parent: Hwnd, callback: Option<unsafe extern "system" fn(Hwnd, Lparam) -> Bool>, param: Lparam) -> Bool;
    fn GetWindowTextLengthW(hwnd: Hwnd) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, text: *mut u16, max: i32) -> i32;
    fn SetParent(child: Hwnd, parent: Hwnd) -> Hwnd;
    fn GetParent(hwnd: Hwnd) -> Hwnd;
    fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> Bool;
    fn GetDpiForWindow(hwnd: Hwnd) -> u32;
    fn ShellExecuteW(hwnd: Hwnd, operation: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> Hwnd;
}

pub fn enable_per_monitor_dpi() {
    unsafe { let _ = SetProcessDpiAwarenessContext(-4); }
}

fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(iter::once(0)).collect()
}

unsafe extern "system" fn find_workerw(top: Hwnd, output: Lparam) -> Bool {
    let defview = FindWindowExW(top, std::ptr::null_mut(), wide("SHELLDLL_DefView").as_ptr(), std::ptr::null());
    if !defview.is_null() {
        let worker = FindWindowExW(std::ptr::null_mut(), top, wide("WorkerW").as_ptr(), std::ptr::null());
        if !worker.is_null() { *(output as *mut Hwnd) = worker; return 0; }
    }
    1
}

unsafe fn desktop_workerw() -> Hwnd {
    let progman = FindWindowW(wide("Progman").as_ptr(), std::ptr::null());
    if progman.is_null() { return std::ptr::null_mut(); }
    let mut result = 0usize;
    let _ = SendMessageTimeoutW(progman, WM_SPAWN_WORKERW, 0, 0, 0, 1000, &mut result);
    let mut worker = std::ptr::null_mut();
    let _ = EnumWindows(Some(find_workerw), &mut worker as *mut Hwnd as Lparam);
    worker
}

struct AttachRequest { title: String, parent: Hwnd, x: i32, y: i32 }

unsafe extern "system" fn attach_matching(hwnd: Hwnd, data: Lparam) -> Bool {
    let request = &*(data as *const AttachRequest);
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 || len > 512 { return 1; }
    let mut text = vec![0u16; len as usize + 1];
    let read = GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32);
    if read <= 0 || String::from_utf16_lossy(&text[..read as usize]) != request.title { return 1; }

    if GetParent(hwnd) != request.parent {
        let style = GetWindowLongPtrW(hwnd, GWLP_STYLE);
        let _ = SetWindowLongPtrW(hwnd, GWLP_STYLE, (style & !WS_POPUP) | WS_CHILD | WS_VISIBLE);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_TOOLWINDOW);
        let _ = SetParent(hwnd, request.parent);
        if GetParent(hwnd) != request.parent { return 1; }
    }
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let x = (request.x as i64 * dpi as i64 / 96) as i32;
    let y = (request.y as i64 * dpi as i64 / 96) as i32;
    let _ = SetWindowPos(hwnd, std::ptr::null_mut(), x, y, 0, 0, SWP_NOACTIVATE | SWP_FRAMECHANGED);
    0
}

pub fn attach_window(widget_id: &str, x: f32, y: f32) {
    let now = Instant::now();
    let cache = LAST_SCAN.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let mut cache = match cache.lock() { Ok(v) => v, Err(e) => e.into_inner() };
        if cache.get(widget_id).is_some_and(|last| now.duration_since(*last) < RETRY) { return; }
        cache.insert(widget_id.to_owned(), now);
        if cache.len() > 256 { cache.retain(|_, t| now.duration_since(*t) < Duration::from_secs(30)); }
    }
    let request = AttachRequest {
        title: format!("DeskFoldersWidget-{widget_id}"),
        parent: unsafe { desktop_workerw() },
        x: x.round() as i32,
        y: y.round() as i32,
    };
    if request.parent.is_null() { return; }
    unsafe { let _ = EnumChildWindows(std::ptr::null_mut(), Some(attach_matching), &request as *const _ as Lparam); }
}

pub fn launch_path(path: &std::path::Path) -> Result<(), String> {
    let path = path.to_str().ok_or_else(|| "Путь содержит неподдерживаемые символы".to_owned())?;
    let operation = wide("open");
    let file = wide(path);
    let result = unsafe { ShellExecuteW(std::ptr::null_mut(), operation.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), 1) } as isize;
    if result <= 32 { Err(format!("Windows не смогла открыть ярлык (код {result})")) } else { Ok(()) }
}
