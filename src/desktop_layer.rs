#![cfg(target_os = "windows")]

use std::{
    collections::HashMap,
    ffi::{c_void, OsStr},
    iter,
    os::windows::ffi::OsStrExt,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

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
const ATTACH_INTERVAL: Duration = Duration::from_secs(5);

#[link(name = "user32")]
extern "system" {
    fn SetProcessDpiAwarenessContext(value: isize) -> Bool;
    fn FindWindowW(class_name: *const u16, window_name: *const u16) -> Hwnd;
    fn FindWindowExW(parent: Hwnd, after: Hwnd, class_name: *const u16, window_name: *const u16) -> Hwnd;
    fn SendMessageTimeoutW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize, flags: u32, timeout: u32, result: *mut usize) -> isize;
    fn EnumWindows(callback: Option<unsafe extern "system" fn(Hwnd, Lparam) -> Bool>, param: Lparam) -> Bool;
    fn GetWindowTextLengthW(hwnd: Hwnd) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, text: *mut u16, max: i32) -> i32;
    fn SetParent(child: Hwnd, parent: Hwnd) -> Hwnd;
    fn GetParent(hwnd: Hwnd) -> Hwnd;
    fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> Bool;
    fn GetDpiForWindow(hwnd: Hwnd) -> u32;
    fn IsWindow(hwnd: Hwnd) -> Bool;
    fn ShellExecuteW(hwnd: Hwnd, operation: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> Hwnd;
}

pub fn enable_per_monitor_dpi() {
    // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4.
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
    // A short timeout prevents a hung shell from stalling the UI thread.
    let _ = SendMessageTimeoutW(progman, WM_SPAWN_WORKERW, 0, 0, 0x0002, 150, &mut result);
    let mut worker = std::ptr::null_mut();
    let _ = EnumWindows(Some(find_workerw), &mut worker as *mut Hwnd as Lparam);
    worker
}

struct WidgetTarget { x: i32, y: i32 }
struct ScanRequest { parent: Hwnd, targets: HashMap<String, WidgetTarget> }

unsafe extern "system" fn attach_matching(hwnd: Hwnd, data: Lparam) -> Bool {
    let request = &mut *(data as *mut ScanRequest);
    let length = GetWindowTextLengthW(hwnd);
    if length <= 0 || length > 512 { return 1; }
    let mut buffer = vec![0u16; length as usize + 1];
    let read = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
    if read <= 0 { return 1; }
    let title = String::from_utf16_lossy(&buffer[..read as usize]);
    let Some(target) = request.targets.get(&title) else { return 1; };

    if GetParent(hwnd) != request.parent {
        let style = GetWindowLongPtrW(hwnd, GWLP_STYLE);
        let _ = SetWindowLongPtrW(hwnd, GWLP_STYLE, (style & !WS_POPUP) | WS_CHILD | WS_VISIBLE);
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style | WS_EX_TOOLWINDOW);
        let _ = SetParent(hwnd, request.parent);
        if GetParent(hwnd) != request.parent { return 1; }
    }

    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let x = (target.x as i64 * dpi as i64 / 96) as i32;
    let y = (target.y as i64 * dpi as i64 / 96) as i32;
    let _ = SetWindowPos(hwnd, std::ptr::null_mut(), x, y, 0, 0, SWP_NOACTIVATE | SWP_FRAMECHANGED);
    request.targets.remove(&title);
    if request.targets.is_empty() { 0 } else { 1 }
}

struct AttachState { last_scan: Option<Instant>, worker: Hwnd }
static ATTACH_STATE: OnceLock<Mutex<AttachState>> = OnceLock::new();

// One batched shell/window scan for every widget, not one expensive scan per folder.
pub fn attach_windows(widgets: &[(String, f32, f32)]) {
    if widgets.is_empty() { return; }
    let now = Instant::now();
    let state = ATTACH_STATE.get_or_init(|| Mutex::new(AttachState { last_scan: None, worker: std::ptr::null_mut() }));
    let mut state = match state.lock() { Ok(guard) => guard, Err(poisoned) => poisoned.into_inner() };
    let worker_is_valid = !state.worker.is_null() && unsafe { IsWindow(state.worker) != 0 };
    if worker_is_valid && state.last_scan.is_some_and(|last| now.duration_since(last) < ATTACH_INTERVAL) {
        return;
    }

    let worker = unsafe { desktop_workerw() };
    if worker.is_null() {
        state.worker = std::ptr::null_mut();
        state.last_scan = Some(now);
        return;
    }

    let mut targets = HashMap::with_capacity(widgets.len());
    for (id, x, y) in widgets {
        targets.insert(format!("DeskFoldersWidget-{id}"), WidgetTarget {
            x: x.round() as i32,
            y: y.round() as i32,
        });
    }
    let mut request = ScanRequest { parent: worker, targets };
    unsafe { let _ = EnumWindows(Some(attach_matching), &mut request as *mut ScanRequest as Lparam); }
    state.worker = worker;
    state.last_scan = Some(now);
}

pub fn launch_path(path: &std::path::Path) -> Result<(), String> {
    let path = path.to_str().ok_or_else(|| "Путь содержит неподдерживаемые символы".to_owned())?;
    let operation = wide("open");
    let file = wide(path);
    let result = unsafe { ShellExecuteW(std::ptr::null_mut(), operation.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), 1) } as isize;
    if result <= 32 { Err(format!("Windows не смогла открыть ярлык (код {result})")) } else { Ok(()) }
}
