#![cfg(target_os = "windows")]

use std::{
    collections::{HashMap, HashSet},
    ffi::{c_void, OsStr},
    iter,
    os::windows::ffi::OsStrExt,
    path::Path,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

type Hwnd = *mut c_void;
type Hrgn = *mut c_void;
type Hicon = *mut c_void;
type Hbitmap = *mut c_void;
type Hdc = *mut c_void;
type Bool = i32;
type Lparam = isize;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct ShFileInfoW {
    h_icon: Hicon,
    i_icon: i32,
    dw_attributes: u32,
    sz_display_name: [u16; 260],
    sz_type_name: [u16; 80],
}

impl Default for ShFileInfoW {
    fn default() -> Self {
        Self {
            h_icon: std::ptr::null_mut(),
            i_icon: 0,
            dw_attributes: 0,
            sz_display_name: [0; 260],
            sz_type_name: [0; 80],
        }
    }
}

#[repr(C)]
struct IconInfo {
    f_icon: Bool,
    x_hotspot: u32,
    y_hotspot: u32,
    hbm_mask: Hbitmap,
    hbm_color: Hbitmap,
}

impl Default for IconInfo {
    fn default() -> Self {
        Self {
            f_icon: 0,
            x_hotspot: 0,
            y_hotspot: 0,
            hbm_mask: std::ptr::null_mut(),
            hbm_color: std::ptr::null_mut(),
        }
    }
}

#[repr(C)]
struct Bitmap {
    bm_type: i32,
    bm_width: i32,
    bm_height: i32,
    bm_width_bytes: i32,
    bm_planes: u16,
    bm_bits_pixel: u16,
    bm_bits: *mut c_void,
}

impl Default for Bitmap {
    fn default() -> Self {
        Self {
            bm_type: 0,
            bm_width: 0,
            bm_height: 0,
            bm_width_bytes: 0,
            bm_planes: 0,
            bm_bits_pixel: 0,
            bm_bits: std::ptr::null_mut(),
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
#[derive(Default)]
struct BitmapInfo {
    bmi_header: BitmapInfoHeader,
    bmi_colors: [u32; 1],
}

const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_APPWINDOW: isize = 0x0004_0000;
const WS_EX_LAYERED: isize = 0x0008_0000;
const LWA_ALPHA: u32 = 0x0000_0002;

const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const SW_SHOWNOACTIVATE: i32 = 4;

const HWND_TOP: Hwnd = std::ptr::null_mut();
const HWND_BOTTOM: Hwnd = 1 as Hwnd;

const SHGFI_ICON: u32 = 0x0000_0100;
const SHGFI_LARGEICON: u32 = 0x0000_0000;
const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;

const CONFIG_RETRY_INTERVAL: Duration = Duration::from_millis(200);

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
    fn GetWindowRect(hwnd: Hwnd, rect: *mut WinRect) -> Bool;
    fn GetDpiForWindow(hwnd: Hwnd) -> u32;
    fn SetLayeredWindowAttributes(hwnd: Hwnd, cr_key: u32, alpha: u8, flags: u32) -> Bool;
    fn SetWindowRgn(hwnd: Hwnd, h_rgn: Hrgn, b_redraw: Bool) -> i32;
    fn GetIconInfo(h_icon: Hicon, icon_info: *mut IconInfo) -> Bool;
    fn DestroyIcon(h_icon: Hicon) -> Bool;
    fn GetDC(hwnd: Hwnd) -> Hdc;
    fn ReleaseDC(hwnd: Hwnd, hdc: Hdc) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateRoundRectRgn(
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        w_ellipse: i32,
        h_ellipse: i32,
    ) -> Hrgn;
    fn GetObjectW(h: Hbitmap, c: i32, pv: *mut c_void) -> i32;
    fn GetDIBits(
        hdc: Hdc,
        hbm: Hbitmap,
        start: u32,
        c_lines: u32,
        lpv_bits: *mut c_void,
        lpbmi: *mut BitmapInfo,
        usage: u32,
    ) -> i32;
    fn DeleteObject(ho: *mut c_void) -> Bool;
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
    fn SHGetFileInfoW(
        psz_path: *const u16,
        dw_file_attributes: u32,
        psfi: *mut ShFileInfoW,
        cb_file_info: u32,
        u_flags: u32,
    ) -> usize;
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

/// Extracts the real Windows icon (.exe, .lnk, folder, file) as straight RGBA pixels.
pub fn extract_icon_rgba(path: &Path) -> Option<(usize, usize, Vec<u8>)> {
    let wide_path = wide_os(path.as_os_str());
    let mut sfi = ShFileInfoW::default();
    let res = unsafe {
        SHGetFileInfoW(
            wide_path.as_ptr(),
            0,
            &mut sfi,
            std::mem::size_of::<ShFileInfoW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if res == 0 || sfi.h_icon.is_null() {
        return None;
    }

    let mut info = IconInfo::default();
    let ok = unsafe { GetIconInfo(sfi.h_icon, &mut info) };
    if ok == 0 || info.hbm_color.is_null() {
        unsafe {
            if !info.hbm_mask.is_null() {
                let _ = DeleteObject(info.hbm_mask);
            }
            if !info.hbm_color.is_null() {
                let _ = DeleteObject(info.hbm_color);
            }
            let _ = DestroyIcon(sfi.h_icon);
        }
        return None;
    }

    let mut bmp = Bitmap::default();
    let got = unsafe {
        GetObjectW(
            info.hbm_color,
            std::mem::size_of::<Bitmap>() as i32,
            &mut bmp as *mut Bitmap as *mut c_void,
        )
    };
    if got == 0 || bmp.bm_width <= 0 || bmp.bm_height <= 0 {
        unsafe {
            let _ = DeleteObject(info.hbm_mask);
            let _ = DeleteObject(info.hbm_color);
            let _ = DestroyIcon(sfi.h_icon);
        }
        return None;
    }

    let w = bmp.bm_width as usize;
    let h = bmp.bm_height as usize;
    let mut pixels = vec![0u8; w * h * 4];
    let mut bmi = BitmapInfo::default();
    bmi.bmi_header = BitmapInfoHeader {
        bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
        bi_width: w as i32,
        bi_height: -(h as i32), // top-down DIB
        bi_planes: 1,
        bi_bit_count: 32,
        bi_compression: BI_RGB,
        bi_size_image: (w * h * 4) as u32,
        ..Default::default()
    };

    let hdc = unsafe { GetDC(std::ptr::null_mut()) };
    let lines = if !hdc.is_null() {
        unsafe {
            GetDIBits(
                hdc,
                info.hbm_color,
                0,
                h as u32,
                pixels.as_mut_ptr() as *mut c_void,
                &mut bmi,
                DIB_RGB_COLORS,
            )
        }
    } else {
        0
    };

    unsafe {
        if !hdc.is_null() {
            let _ = ReleaseDC(std::ptr::null_mut(), hdc);
        }
        let _ = DeleteObject(info.hbm_mask);
        let _ = DeleteObject(info.hbm_color);
        let _ = DestroyIcon(sfi.h_icon);
    }

    if lines == 0 {
        return None;
    }

    // BGRA -> RGBA and guard against all-zero alpha on legacy icons.
    let mut any_alpha = false;
    for px in pixels.chunks_exact_mut(4) {
        px.swap(0, 2);
        if px[3] != 0 {
            any_alpha = true;
        }
    }
    if !any_alpha {
        for px in pixels.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }

    Some((w, h, pixels))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct AppliedShape {
    hwnd: usize,
    width: i32,
    height: i32,
    radius: u8,
    alpha: u8,
}

struct StyleRequest {
    titles: HashSet<String>,
    keep_behind: bool,
    bring_to_front: bool,
    alpha: u8,
    corner_radius: u8,
    prev_shapes: HashMap<String, AppliedShape>,
    new_shapes: HashMap<String, AppliedShape>,
}

unsafe fn apply_round_region_and_alpha(
    hwnd: Hwnd,
    alpha: u8,
    corner_radius: u8,
    prev: Option<AppliedShape>,
) -> AppliedShape {
    let mut rect = WinRect::default();
    let _ = GetWindowRect(hwnd, &mut rect);
    let w = (rect.right - rect.left).max(1);
    let h = (rect.bottom - rect.top).max(1);

    let shape = AppliedShape {
        hwnd: hwnd as usize,
        width: w,
        height: h,
        radius: corner_radius,
        alpha,
    };

    if prev.is_none_or(|p| p.hwnd != shape.hwnd || p.alpha != shape.alpha) {
        let _ = SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
    }

    if prev.is_none_or(|p| {
        p.hwnd != shape.hwnd
            || p.width != shape.width
            || p.height != shape.height
            || p.radius != shape.radius
    }) {
        let dpi = GetDpiForWindow(hwnd).max(96) as f32;
        let ellipse = ((corner_radius as f32 * dpi / 96.0) * 2.0).round() as i32;
        let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, ellipse, ellipse);
        if !rgn.is_null() {
            let _ = SetWindowRgn(hwnd, rgn, 1);
        }
    }

    shape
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

    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    // Only apply WS_EX_LAYERED when actually translucent (keeps crisp ClearType text at 0% transparency).
    let wants_layered = request.alpha < 255;
    let mut desired = (ex_style | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
    if wants_layered {
        desired |= WS_EX_LAYERED;
    } else {
        desired &= !WS_EX_LAYERED;
    }
    let style_changed = desired != ex_style;
    if style_changed {
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
    }

    let prev = request.prev_shapes.get(&title).copied();
    let shape = if wants_layered {
        apply_round_region_and_alpha(hwnd, request.alpha, request.corner_radius, prev)
    } else {
        // Still apply rounded region with zero alpha overhead.
        let mut rect = WinRect::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        let w = (rect.right - rect.left).max(1);
        let h = (rect.bottom - rect.top).max(1);
        let s = AppliedShape {
            hwnd: hwnd as usize,
            width: w,
            height: h,
            radius: request.corner_radius,
            alpha: 255,
        };
        if prev.is_none_or(|p| {
            p.hwnd != s.hwnd || p.width != s.width || p.height != s.height || p.radius != s.radius
        }) {
            let dpi = GetDpiForWindow(hwnd).max(96) as f32;
            let ellipse = ((request.corner_radius as f32 * dpi / 96.0) * 2.0).round() as i32;
            let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, ellipse, ellipse);
            if !rgn.is_null() {
                let _ = SetWindowRgn(hwnd, rgn, 1);
            }
        }
        s
    };
    request.new_shapes.insert(title.clone(), shape);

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

    request.titles.remove(&title);
    if request.titles.is_empty() { 0 } else { 1 }
}

struct WindowState {
    last_scan: Option<Instant>,
    last_keep_behind: bool,
    last_alpha: u8,
    last_corner_radius: u8,
    shapes: HashMap<String, AppliedShape>,
}

static WINDOW_STATE: OnceLock<Mutex<WindowState>> = OnceLock::new();

pub fn sync_widget_windows(
    widget_ids: &[String],
    keep_behind: bool,
    force_bring_to_front: bool,
    alpha: u8,
    corner_radius: u8,
) -> bool {
    if widget_ids.is_empty() {
        return true;
    }
    let now = Instant::now();
    let state = WINDOW_STATE.get_or_init(|| {
        Mutex::new(WindowState {
            last_scan: None,
            last_keep_behind: false,
            last_alpha: 0,
            last_corner_radius: 0,
            shapes: HashMap::new(),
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
    state.shapes.retain(|title, _| live_titles.contains(title));

    let mode_changed = state.last_keep_behind != keep_behind;
    let appearance_changed = state.last_alpha != alpha || state.last_corner_radius != corner_radius;

    let mut targets = HashSet::with_capacity(widget_ids.len());
    for title in &live_titles {
        if let Some(shape) = state.shapes.get(title) {
            let hwnd = shape.hwnd as Hwnd;
            let is_valid = !hwnd.is_null() && unsafe { IsWindow(hwnd) != 0 };
            let resized = if is_valid {
                let mut rect = WinRect::default();
                unsafe {
                    let _ = GetWindowRect(hwnd, &mut rect);
                }
                (rect.right - rect.left) != shape.width || (rect.bottom - rect.top) != shape.height
            } else {
                false
            };
            if force_bring_to_front || mode_changed || appearance_changed || !is_valid || resized {
                targets.insert(title.clone());
            }
        } else {
            targets.insert(title.clone());
        }
    }

    if targets.is_empty() {
        return true;
    }
    if !mode_changed
        && !appearance_changed
        && state
            .last_scan
            .is_some_and(|last| now.duration_since(last) < CONFIG_RETRY_INTERVAL)
    {
        return !force_bring_to_front;
    }

    let prev_shapes = state.shapes.clone();
    let mut request = StyleRequest {
        titles: targets,
        keep_behind,
        bring_to_front: force_bring_to_front,
        alpha,
        corner_radius,
        prev_shapes,
        new_shapes: HashMap::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(configure_matching), &mut request as *mut StyleRequest as Lparam);
    }
    state.last_keep_behind = keep_behind;
    state.last_alpha = alpha;
    state.last_corner_radius = corner_radius;
    state.last_scan = Some(now);
    state.shapes.extend(request.new_shapes);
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
