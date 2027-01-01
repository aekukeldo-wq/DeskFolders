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

const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_APPWINDOW: isize = 0x0004_0000;

const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const SW_SHOWNOACTIVATE: i32 = 4;

const HWND_TOP: Hwnd = std::ptr::null_mut();
const HWND_BOTTOM: Hwnd = 1 as Hwnd;

const CONFIG_RETRY_INTERVAL: Duration = Duration::from_millis(250);

const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
const RRF_RT_REG_DWORD: u32 = 0x0000_0010;

#[link(name = "user32")]
extern "system" {
    fn SetProcessDpiAwarenessContext(value: isize) -> Bool;
    fn EnumWindows(
        callback: Option<unsafe extern "system" fn(Hwnd, Lparam) -> Bool>,
        param: Lparam,
    ) -> Bool;
    fn GetWindowTextLengthW(hwnd: Hwnd) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, text: *mut u16, max: i32) -> i32;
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
    fn ShowWindow(hwnd: Hwnd, cmd_show: i32) -> Bool;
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

struct StyleRequest {
    titles: HashSet<String>,
    keep_behind: bool,
    bring_to_front: bool,
    configured: HashMap<String, usize>,
}

unsafe extern "system" fn configure_matching(hwnd: Hwnd, data: Lparam) -> Bool {
    let request = &mut *(data as *mut StyleRequest);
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

    // Keep widget windows as top-level tool windows (NO SetParent to WorkerW).
    // Reparenting live transparent OpenGL/winit windows into WorkerW makes them
    // disappear behind the desktop wallpaper or lose DWM transparency on Windows 10/11.
    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    let desired = (ex_style | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
    let style_changed = desired != ex_style;
    if style_changed {
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
    }

    if request.bring_to_front {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(
            hwnd,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    } else if request.keep_behind {
        let _ = SetWindowPos(
            hwnd,
            HWND_BOTTOM,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    } else if style_changed {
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

    request.configured.insert(title.clone(), hwnd as usize);
    request.titles.remove(&title);
    if request.titles.is_empty() { 0 } else { 1 }
}

struct WindowState {
    last_scan: Option<Instant>,
    last_keep_behind: bool,
    configured: HashMap<String, usize>,
}

static WINDOW_STATE: OnceLock<Mutex<WindowState>> = OnceLock::new();

/// Configures widget windows. Returns `true` when all requested `force_bring_to_front`
/// windows were found and raised (so newly created windows can retry on the next tick).
pub fn sync_widget_windows(
    widget_ids: &[String],
    keep_behind: bool,
    force_bring_to_front: bool,
) -> bool {
    if widget_ids.is_empty() {
        return true;
    }
    let now = Instant::now();
    let state = WINDOW_STATE.get_or_init(|| {
        Mutex::new(WindowState {
            last_scan: None,
            last_keep_behind: false,
            configured: HashMap::new(),
        })
    });
    let mut state = match state.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };

    let live_titles: HashSet<String> = widget_ids
        .iter()
        .map(|id| format!("DeskFoldersWidget-{id}"))
        .collect();
    state.configured.retain(|title, _| live_titles.contains(title));

    let mode_changed = state.last_keep_behind != keep_behind;
    let mut targets = HashSet::with_capacity(widget_ids.len());
    for title in &live_titles {
        let hwnd = state.configured.get(title).copied().unwrap_or(0) as Hwnd;
        let is_valid = !hwnd.is_null() && unsafe { IsWindow(hwnd) != 0 };
        if force_bring_to_front || mode_changed || !is_valid {
            targets.insert(title.clone());
        }
    }

    if targets.is_empty() {
        return true;
    }
    if !mode_changed
        && state
            .last_scan
            .is_some_and(|last| now.duration_since(last) < CONFIG_RETRY_INTERVAL)
    {
        return !force_bring_to_front;
    }

    let mut request = StyleRequest {
        titles: targets,
        keep_behind,
        bring_to_front: force_bring_to_front,
        configured: HashMap::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(configure_matching), &mut request as *mut StyleRequest as Lparam);
    }
    state.last_keep_behind = keep_behind;
    state.last_scan = Some(now);
    state.configured.extend(request.configured);
    request.titles.is_empty()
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
