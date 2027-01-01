#![cfg(target_os = "windows")]

use std::{
    collections::{HashMap, HashSet},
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
const WS_EX_APPWINDOW: isize = 0x0004_0000;

const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const SWP_NOMOVE: u32 = 0x0002;
const HWND_BOTTOM: Hwnd = 1 as Hwnd;

const WM_SPAWN_WORKERW: u32 = 0x052C;
const SMTO_ABORTIFHUNG: u32 = 0x0002;
const ATTACH_RETRY_INTERVAL: Duration = Duration::from_millis(500);
const FALLBACK_RETRY_INTERVAL: Duration = Duration::from_secs(10);

const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
const RRF_RT_REG_DWORD: u32 = 0x0000_0010;

#[link(name = "user32")]
extern "system" {
    fn SetProcessDpiAwarenessContext(value: isize) -> Bool;
    fn FindWindowW(class_name: *const u16, window_name: *const u16) -> Hwnd;
    fn FindWindowExW(
        parent: Hwnd,
        after: Hwnd,
        class_name: *const u16,
        window_name: *const u16,
    ) -> Hwnd;
    fn SendMessageTimeoutW(
        hwnd: Hwnd,
        msg: u32,
        wp: usize,
        lp: isize,
        flags: u32,
        timeout: u32,
        result: *mut usize,
    ) -> isize;
    fn EnumWindows(
        callback: Option<unsafe extern "system" fn(Hwnd, Lparam) -> Bool>,
        param: Lparam,
    ) -> Bool;
    fn GetWindowTextLengthW(hwnd: Hwnd) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, text: *mut u16, max: i32) -> i32;
    fn SetParent(child: Hwnd, parent: Hwnd) -> Hwnd;
    fn GetParent(hwnd: Hwnd) -> Hwnd;
    fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    fn SetWindowPos(
        hwnd: Hwnd,
        after: Hwnd,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> Bool;
    fn IsWindow(hwnd: Hwnd) -> Bool;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: Hwnd,
        operation: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> Hwnd;
}

#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        hkey: isize,
        sub_key: *const u16,
        value: *const u16,
        flags: u32,
        pdw_type: *mut u32,
        pv_data: *mut c_void,
        pcb_data: *mut u32,
    ) -> i32;
}

pub fn enable_per_monitor_dpi() {
    // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(-4);
    }
}

fn wide(value: &str) -> Vec<u16> {
    wide_os(OsStr::new(value))
}

fn wide_os(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(iter::once(0)).collect()
}

/// Reads Windows' current light/dark app theme from the registry.
/// Returns `Some(true)` for dark mode, `Some(false)` for light mode.
pub fn read_windows_dark_theme() -> Option<bool> {
    let sub_key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let value_name = wide("AppsUseLightTheme");
    let mut data: u32 = 1;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub_key.as_ptr(),
            value_name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut c_void,
            &mut size,
        )
    };
    if status == 0 {
        Some(data == 0)
    } else {
        None
    }
}

unsafe extern "system" fn find_workerw_sibling(top: Hwnd, output: Lparam) -> Bool {
    let defview = FindWindowExW(
        top,
        std::ptr::null_mut(),
        wide("SHELLDLL_DefView").as_ptr(),
        std::ptr::null(),
    );
    if !defview.is_null() {
        let worker = FindWindowExW(
            std::ptr::null_mut(),
            top,
            wide("WorkerW").as_ptr(),
            std::ptr::null(),
        );
        if !worker.is_null() {
            *(output as *mut Hwnd) = worker;
            return 0;
        }
    }
    1
}

/// Locates the WorkerW layer behind desktop icons on both Windows 10/11 <=23H2
/// (top-level sibling) and Windows 11 24H2+ (child of Progman).
unsafe fn desktop_workerw() -> Hwnd {
    let progman_class = wide("Progman");
    let progman = FindWindowW(progman_class.as_ptr(), std::ptr::null());
    if progman.is_null() {
        return std::ptr::null_mut();
    }

    let mut result = 0usize;
    let _ = SendMessageTimeoutW(
        progman,
        WM_SPAWN_WORKERW,
        0x0D,
        0x01,
        SMTO_ABORTIFHUNG,
        150,
        &mut result,
    );

    let worker_class = wide("WorkerW");
    let defview_class = wide("SHELLDLL_DefView");

    // Windows 11 24H2+: WorkerW is spawned as a child of Progman right after SHELLDLL_DefView.
    let defview_in_progman = FindWindowExW(
        progman,
        std::ptr::null_mut(),
        defview_class.as_ptr(),
        std::ptr::null(),
    );
    if !defview_in_progman.is_null() {
        let child_worker = FindWindowExW(
            progman,
            defview_in_progman,
            worker_class.as_ptr(),
            std::ptr::null(),
        );
        if !child_worker.is_null() {
            return child_worker;
        }
    }

    // Legacy Windows 10 / 11 <=23H2: WorkerW is a top-level sibling behind the window owning SHELLDLL_DefView.
    let mut worker = std::ptr::null_mut();
    let _ = EnumWindows(Some(find_workerw_sibling), &mut worker as *mut Hwnd as Lparam);
    worker
}

struct ScanRequest {
    parent: Hwnd,
    titles: HashSet<String>,
    attached: HashMap<String, usize>,
    fallback_styled: HashSet<String>,
}

unsafe fn apply_toolwindow_style(hwnd: Hwnd) {
    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    let desired = (ex_style | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
    if desired != ex_style {
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
    }
}

unsafe extern "system" fn attach_matching(hwnd: Hwnd, data: Lparam) -> Bool {
    let request = &mut *(data as *mut ScanRequest);
    let length = GetWindowTextLengthW(hwnd);
    if length <= 0 || length > 512 {
        return 1;
    }
    let mut buffer = vec![0u16; length as usize + 1];
    let read = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
    if read <= 0 {
        return 1;
    }
    let title = String::from_utf16_lossy(&buffer[..read as usize]);
    if !request.titles.contains(&title) {
        return 1;
    }

    apply_toolwindow_style(hwnd);

    if request.parent.is_null() {
        // Fallback when WorkerW is unavailable: push behind normal apps once per window.
        if !request.fallback_styled.contains(&title) {
            let _ = SetWindowPos(
                hwnd,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            request.fallback_styled.insert(title.clone());
        }
        request.titles.remove(&title);
        return if request.titles.is_empty() { 0 } else { 1 };
    }

    if GetParent(hwnd) != request.parent {
        let style = GetWindowLongPtrW(hwnd, GWLP_STYLE);
        let _ = SetWindowLongPtrW(hwnd, GWLP_STYLE, (style & !WS_POPUP) | WS_CHILD | WS_VISIBLE);
        let _ = SetParent(hwnd, request.parent);
        if GetParent(hwnd) != request.parent {
            return 1;
        }
        // Keep the window at the position winit/egui already computed to avoid DPI double-scaling.
        let _ = SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }

    request.attached.insert(title.clone(), hwnd as usize);
    request.fallback_styled.remove(&title);
    request.titles.remove(&title);
    if request.titles.is_empty() { 0 } else { 1 }
}

struct AttachState {
    last_scan: Option<Instant>,
    worker: usize,
    worker_missing: bool,
    attached: HashMap<String, usize>,
    fallback_styled: HashSet<String>,
}

static ATTACH_STATE: OnceLock<Mutex<AttachState>> = OnceLock::new();

pub fn attach_windows(widget_ids: &[String]) {
    if widget_ids.is_empty() {
        return;
    }
    let now = Instant::now();
    let state = ATTACH_STATE.get_or_init(|| {
        Mutex::new(AttachState {
            last_scan: None,
            worker: 0,
            worker_missing: false,
            attached: HashMap::new(),
            fallback_styled: HashSet::new(),
        })
    });
    let mut state = match state.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };

    let cached_worker = state.worker as Hwnd;
    let worker_is_valid = !cached_worker.is_null() && unsafe { IsWindow(cached_worker) != 0 };
    if !worker_is_valid {
        state.worker = 0;
        state.attached.clear();
    }

    let live_titles: HashSet<String> = widget_ids
        .iter()
        .map(|id| format!("DeskFoldersWidget-{id}"))
        .collect();
    state.attached.retain(|title, _| live_titles.contains(title));
    state.fallback_styled.retain(|title| live_titles.contains(title));

    let mut missing = HashSet::with_capacity(widget_ids.len());
    for title in &live_titles {
        let attached = state.attached.get(title).copied().unwrap_or(0) as Hwnd;
        let is_attached = worker_is_valid
            && !attached.is_null()
            && unsafe { IsWindow(attached) != 0 && GetParent(attached) == cached_worker };
        if !is_attached {
            missing.insert(title.clone());
        }
    }

    if missing.is_empty() {
        return;
    }

    let retry_interval = if state.worker_missing {
        FALLBACK_RETRY_INTERVAL
    } else {
        ATTACH_RETRY_INTERVAL
    };
    if state
        .last_scan
        .is_some_and(|last| now.duration_since(last) < retry_interval)
    {
        return;
    }

    let worker = if worker_is_valid {
        cached_worker
    } else {
        unsafe { desktop_workerw() }
    };

    let mut fallback_styled = std::mem::take(&mut state.fallback_styled);
    let mut request = ScanRequest {
        parent: worker,
        titles: missing,
        attached: HashMap::new(),
        fallback_styled: std::mem::take(&mut fallback_styled),
    };
    unsafe {
        let _ = EnumWindows(Some(attach_matching), &mut request as *mut ScanRequest as Lparam);
    }
    state.worker = worker as usize;
    state.worker_missing = worker.is_null();
    state.last_scan = Some(now);
    state.attached.extend(request.attached);
    state.fallback_styled = request.fallback_styled;
}

pub fn launch_path(path: &std::path::Path) -> Result<(), String> {
    let operation = wide("open");
    let file = wide_os(path.as_os_str());
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    } as isize;
    if result <= 32 {
        Err(format!("Windows не смогла открыть ярлык (код {result})"))
    } else {
        Ok(())
    }
}
