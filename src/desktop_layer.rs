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
#[derive(Default, Clone, Copy)]
struct WinPoint {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const IID_IIMAGE_LIST: Guid = Guid {
    data1: 0x46EB_5926,
    data2: 0x582E,
    data3: 0x4017,
    data4: [0x9F, 0xDF, 0xE8, 0x99, 0x8D, 0xAA, 0x09, 0x50],
};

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

const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
const WS_POPUP: isize = 0x8000_0000u32 as isize;
const WS_CAPTION: isize = 0x00C0_0000;
const WS_SYSMENU: isize = 0x0008_0000;
const WS_THICKFRAME: isize = 0x0004_0000;
const WS_MINIMIZEBOX: isize = 0x0002_0000;
const WS_MAXIMIZEBOX: isize = 0x0001_0000;
const WS_BORDER: isize = 0x0080_0000;
const WS_DLGFRAME: isize = 0x0040_0000;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_APPWINDOW: isize = 0x0004_0000;
const WS_EX_LAYERED: isize = 0x0008_0000;
const WS_EX_NOACTIVATE: isize = 0x0800_0000;

const WCA_ACCENT_POLICY: u32 = 19;
const ACCENT_DISABLED: i32 = 0;
const ACCENT_ENABLE_BLURBEHIND: i32 = 3;

#[repr(C)]
struct AccentPolicy {
    accent_state: i32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attribute: u32,
    data: *mut c_void,
    size_of_data: usize,
}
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
const SHGFI_SYSICONINDEX: u32 = 0x0000_4000;
const SHIL_EXTRALARGE: i32 = 2;
const SHIL_JUMBO: i32 = 4;
const ILD_TRANSPARENT: u32 = 0x0000_0001;
const VK_LBUTTON: i32 = 0x01;
const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;

const CONFIG_RETRY_INTERVAL: Duration = Duration::from_millis(200);

const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
const RRF_RT_REG_DWORD: u32 = 0x0000_0010;

const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_ROUND: i32 = 2;
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
const DWMSBT_TRANSIENTWINDOW: i32 = 3; // Real Win11 Acrylic backdrop
const DWMSBT_NONE: i32 = 1;

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: Hwnd,
        dw_attribute: u32,
        pv_attribute: *const c_void,
        cb_attribute: u32,
    ) -> i32;
}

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
    fn GetCursorPos(pt: *mut WinPoint) -> Bool;
    fn GetAsyncKeyState(v_key: i32) -> i16;
    fn GetForegroundWindow() -> Hwnd;
    fn GetWindowThreadProcessId(hwnd: Hwnd, lpdw_process_id: *mut u32) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *mut c_void;
    fn GetCurrentProcessId() -> u32;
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
    fn SHGetImageList(
        i_image_list: i32,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32;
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

/// Converts a Win32 HICON into straight RGBA pixels and destroys the icon handle.
unsafe fn hicon_to_rgba(h_icon: Hicon) -> Option<(usize, usize, Vec<u8>)> {
    if h_icon.is_null() {
        return None;
    }

    let mut info = IconInfo::default();
    let ok = GetIconInfo(h_icon, &mut info);
    if ok == 0 || info.hbm_color.is_null() {
        if !info.hbm_mask.is_null() {
            let _ = DeleteObject(info.hbm_mask);
        }
        if !info.hbm_color.is_null() {
            let _ = DeleteObject(info.hbm_color);
        }
        let _ = DestroyIcon(h_icon);
        return None;
    }

    let mut bmp = Bitmap::default();
    let got = GetObjectW(
        info.hbm_color,
        std::mem::size_of::<Bitmap>() as i32,
        &mut bmp as *mut Bitmap as *mut c_void,
    );
    if got == 0 || bmp.bm_width <= 0 || bmp.bm_height <= 0 || bmp.bm_width > 2048 || bmp.bm_height > 2048 {
        let _ = DeleteObject(info.hbm_mask);
        let _ = DeleteObject(info.hbm_color);
        let _ = DestroyIcon(h_icon);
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

    let hdc = GetDC(std::ptr::null_mut());
    let lines = if !hdc.is_null() {
        GetDIBits(
            hdc,
            info.hbm_color,
            0,
            h as u32,
            pixels.as_mut_ptr() as *mut c_void,
            &mut bmi,
            DIB_RGB_COLORS,
        )
    } else {
        0
    };

    // BGRA -> RGBA and detect whether the icon carries a 32-bit alpha channel.
    let mut any_alpha = false;
    if lines != 0 {
        for px in pixels.chunks_exact_mut(4) {
            px.swap(0, 2);
            if px[3] != 0 {
                any_alpha = true;
            }
        }
        // Fallback to the 1-bit AND mask for legacy icons so backgrounds stay transparent.
        if !any_alpha && !hdc.is_null() && !info.hbm_mask.is_null() {
            let mut mask_pixels = vec![0u8; w * h * 4];
            let mut mask_bmi = BitmapInfo::default();
            mask_bmi.bmi_header = BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: w as i32,
                bi_height: -(h as i32),
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: (w * h * 4) as u32,
                ..Default::default()
            };
            let mask_lines = GetDIBits(
                hdc,
                info.hbm_mask,
                0,
                h as u32,
                mask_pixels.as_mut_ptr() as *mut c_void,
                &mut mask_bmi,
                DIB_RGB_COLORS,
            );
            if mask_lines != 0 {
                for (px, mpx) in pixels.chunks_exact_mut(4).zip(mask_pixels.chunks_exact(4)) {
                    // White in AND mask means transparent; black means opaque.
                    px[3] = if mpx[0] > 127 && mpx[1] > 127 && mpx[2] > 127 {
                        0
                    } else {
                        255
                    };
                }
            } else {
                for px in pixels.chunks_exact_mut(4) {
                    px[3] = 255;
                }
            }
        } else if !any_alpha {
            for px in pixels.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
    }

    if !hdc.is_null() {
        let _ = ReleaseDC(std::ptr::null_mut(), hdc);
    }
    if !info.hbm_mask.is_null() {
        let _ = DeleteObject(info.hbm_mask);
    }
    let _ = DeleteObject(info.hbm_color);
    let _ = DestroyIcon(h_icon);

    if lines == 0 {
        return None;
    }

    Some((w, h, pixels))
}

/// Crops empty transparent borders so legacy small icons inside a 256x256 jumbo canvas fill the tile sharply.
fn crop_transparent_bounds(w: usize, h: usize, pixels: Vec<u8>) -> (usize, usize, Vec<u8>) {
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut found = false;

    for y in 0..h {
        let row = y * w * 4;
        for x in 0..w {
            let a = pixels[row + x * 4 + 3];
            if a > 12 {
                found = true;
                if x < min_x {
                    min_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if x > max_x {
                    max_x = x;
                }
                if y > max_y {
                    max_y = y;
                }
            }
        }
    }

    if !found {
        return (w, h, pixels);
    }

    let cw = max_x - min_x + 1;
    let ch = max_y - min_y + 1;
    // Avoid blowing up tiny specks or over-cropping already well-sized icons.
    if cw < 8 || ch < 8 || (cw >= (w * 7) / 10 && ch >= (h * 7) / 10) {
        return (w, h, pixels);
    }

    let side = cw.max(ch);
    let mut out = vec![0u8; side * side * 4];
    let ox = (side - cw) / 2;
    let oy = (side - ch) / 2;
    for y in 0..ch {
        let src_start = ((min_y + y) * w + min_x) * 4;
        let dst_start = ((oy + y) * side + ox) * 4;
        out[dst_start..dst_start + cw * 4].copy_from_slice(&pixels[src_start..src_start + cw * 4]);
    }
    (side, side, out)
}

/// Calls IImageList::GetIcon via COM vtable slot 10 (no shortcut overlay arrow!).
unsafe fn extract_icon_from_imagelist(icon_index: i32, shil_size: i32) -> Option<(usize, usize, Vec<u8>)> {
    let mut obj: *mut c_void = std::ptr::null_mut();
    let hr = SHGetImageList(shil_size, &IID_IIMAGE_LIST, &mut obj);
    if hr != 0 || obj.is_null() {
        return None;
    }

    let vtable = *(obj as *mut *const usize);
    if vtable.is_null() {
        return None;
    }
    let raw_get_icon = *vtable.add(10);
    let raw_release = *vtable.add(2);
    if raw_get_icon == 0 || raw_release == 0 {
        return None;
    }
    let get_icon: extern "system" fn(*mut c_void, i32, u32, *mut Hicon) -> i32 =
        std::mem::transmute(raw_get_icon);
    let release: extern "system" fn(*mut c_void) -> u32 =
        std::mem::transmute(raw_release);

    let mut h_icon: Hicon = std::ptr::null_mut();
    let icon_hr = get_icon(obj, icon_index, ILD_TRANSPARENT, &mut h_icon);
    let _ = release(obj);

    if icon_hr != 0 || h_icon.is_null() {
        return None;
    }

    let (w, h, rgba) = hicon_to_rgba(h_icon)?;
    Some(crop_transparent_bounds(w, h, rgba))
}

/// Extracts a high-resolution Windows icon (up to 256x256) WITHOUT shortcut arrow overlays.
pub fn extract_icon_rgba(path: &Path) -> Option<(usize, usize, Vec<u8>)> {
    let wide_path = wide_os(path.as_os_str());

    // SHGFI_SYSICONINDEX gives the raw target icon index without baking in shortcut arrows.
    let mut sfi = ShFileInfoW::default();
    let res = unsafe {
        SHGetFileInfoW(
            wide_path.as_ptr(),
            0,
            &mut sfi,
            std::mem::size_of::<ShFileInfoW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_LARGEICON,
        )
    };
    if res != 0 {
        if let Some(jumbo) = unsafe { extract_icon_from_imagelist(sfi.i_icon, SHIL_JUMBO) } {
            if jumbo.0 >= 40 && jumbo.1 >= 40 {
                return Some(jumbo);
            }
            if let Some(xl) = unsafe { extract_icon_from_imagelist(sfi.i_icon, SHIL_EXTRALARGE) } {
                return Some(if xl.0 >= jumbo.0 { xl } else { jumbo });
            }
            return Some(jumbo);
        }
        if let Some(xl) = unsafe { extract_icon_from_imagelist(sfi.i_icon, SHIL_EXTRALARGE) } {
            return Some(xl);
        }
    }

    // Fallback to standard 32x32 SHGetFileInfoW icon if image lists fail.
    let mut fallback_sfi = ShFileInfoW::default();
    let fb = unsafe {
        SHGetFileInfoW(
            wide_path.as_ptr(),
            0,
            &mut fallback_sfi,
            std::mem::size_of::<ShFileInfoW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if fb == 0 || fallback_sfi.h_icon.is_null() {
        return None;
    }
    unsafe { hicon_to_rgba(fallback_sfi.h_icon) }
}

pub fn get_cursor_pos_px() -> Option<(i32, i32)> {
    let mut pt = WinPoint::default();
    let ok = unsafe { GetCursorPos(&mut pt) };
    if ok != 0 { Some((pt.x, pt.y)) } else { None }
}

pub fn is_left_mouse_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_LBUTTON) as u16) & 0x8000 != 0 }
}

pub fn get_window_pos_px(widget_id: &str) -> Option<(i32, i32)> {
    let state = WINDOW_STATE.get()?;
    let guard = state.lock().ok()?;
    let title = format!("DeskFoldersWidget-{widget_id}");
    let shape = guard.shapes.get(&title)?;
    let hwnd = shape.hwnd as Hwnd;
    if hwnd.is_null() || unsafe { IsWindow(hwnd) == 0 } {
        return None;
    }
    let mut rect = WinRect::default();
    unsafe {
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return None;
        }
    }
    Some((rect.left, rect.top))
}

pub fn set_window_pos_px(widget_id: &str, x: i32, y: i32) {
    let Some(state) = WINDOW_STATE.get() else {
        return;
    };
    let Ok(guard) = state.lock() else {
        return;
    };
    let title = format!("DeskFoldersWidget-{widget_id}");
    let Some(shape) = guard.shapes.get(&title) else {
        return;
    };
    let hwnd = shape.hwnd as Hwnd;
    if hwnd.is_null() || unsafe { IsWindow(hwnd) == 0 } {
        return;
    }
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Enables real Windows compositor acrylic blur-behind (SetWindowCompositionAttribute).
unsafe fn apply_liquid_glass(hwnd: Hwnd, enabled: bool, dark: bool, alpha: u8) {
    type SetWcaFn = unsafe extern "system" fn(Hwnd, *mut WindowCompositionAttribData) -> Bool;
    static SET_WCA: OnceLock<Option<SetWcaFn>> = OnceLock::new();
    let func = SET_WCA.get_or_init(|| {
        let mod_name = wide("user32.dll");
        let hmod = GetModuleHandleW(mod_name.as_ptr());
        if hmod.is_null() {
            return None;
        }
        let proc = GetProcAddress(hmod, b"SetWindowCompositionAttribute\0".as_ptr());
        if proc.is_null() {
            None
        } else {
            Some(std::mem::transmute::<*mut c_void, SetWcaFn>(proc))
        }
    });
    let Some(set_wca) = *func else {
        return;
    };
    // Native Win11 hardware anti-aliased rounded corners (no jagged pixel stair-step).
    let corner_pref: i32 = DWMWCP_ROUND;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &corner_pref as *const i32 as *const c_void,
        std::mem::size_of::<i32>() as u32,
    );

    // Subtle real-glass tint (Apple Liquid Glass style: translucent so wallpaper breathes through!).
    let slider_ratio = (alpha as f32 / 255.0).clamp(0.0, 1.0);
    let tint_a: u32 = if dark {
        (36.0 + slider_ratio * 58.0).round() as u32 // ~14%..37% smoked tint
    } else {
        (22.0 + slider_ratio * 42.0).round() as u32 // ~9%..25% crystal tint (never solid white!)
    };
    let gradient_color: u32 = if dark {
        (tint_a << 24) | 0x1A_14_14 // ABGR dark smoked glass
    } else {
        (tint_a << 24) | 0xFF_FF_FF // ABGR pure clear frost
    };

    let mut policy = AccentPolicy {
        accent_state: if enabled {
            ACCENT_ENABLE_BLURBEHIND
        } else {
            ACCENT_DISABLED
        },
        accent_flags: 2,
        gradient_color,
        animation_id: 0,
    };
    let mut data = WindowCompositionAttribData {
        attribute: WCA_ACCENT_POLICY,
        data: &mut policy as *mut AccentPolicy as *mut c_void,
        size_of_data: std::mem::size_of::<AccentPolicy>(),
    };
    let _ = set_wca(hwnd, &mut data);

    // Also request official Win11 DWM backdrop when supported (harmless no-op on Win10).
    let backdrop: i32 = if enabled {
        DWMSBT_TRANSIENTWINDOW
    } else {
        DWMSBT_NONE
    };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_SYSTEMBACKDROP_TYPE,
        &backdrop as *const i32 as *const c_void,
        std::mem::size_of::<i32>() as u32,
    );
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
    liquid_glass: bool,
    dark: bool,
    appearance_changed: bool,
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
        if !rgn.is_null() && SetWindowRgn(hwnd, rgn, 1) == 0 {
            let _ = DeleteObject(rgn);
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
    // Never touch windows belonging to other processes that happen to share a title.
    let mut win_pid: u32 = 0;
    let _ = GetWindowThreadProcessId(hwnd, &mut win_pid);
    if win_pid != GetCurrentProcessId() {
        return 1;
    }

    // Strip caption/sysmenu/borders and use true WS_POPUP so Windows never flashes a titlebar or X button.
    let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
    let strip_mask =
        WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_BORDER | WS_DLGFRAME;
    let desired_style = (style & !strip_mask) | WS_POPUP;
    let base_style_changed = desired_style != style;
    if base_style_changed {
        let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, desired_style);
    }

    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    // Only apply WS_EX_LAYERED when actually translucent (keeps crisp ClearType text at 0% transparency).
    let wants_layered = request.alpha < 255 && !request.liquid_glass;
    let mut desired = (ex_style | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
    if wants_layered {
        desired |= WS_EX_LAYERED;
    } else {
        desired &= !WS_EX_LAYERED;
    }
    // WS_EX_NOACTIVATE keeps "Keep behind windows" from jumping above browsers/games on click!
    if request.keep_behind {
        desired |= WS_EX_NOACTIVATE;
    } else {
        desired &= !WS_EX_NOACTIVATE;
    }
    let style_changed = base_style_changed || desired != ex_style;
    if desired != ex_style {
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
    }

    let prev = if request.appearance_changed { None } else { request.prev_shapes.get(&title).copied() };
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
            if !rgn.is_null() && SetWindowRgn(hwnd, rgn, 1) == 0 {
                let _ = DeleteObject(rgn);
            }
        }
        s
    };
    if request.appearance_changed || style_changed {
        apply_liquid_glass(hwnd, request.liquid_glass, request.dark, request.alpha);
    }
    request.new_shapes.insert(title.clone(), shape);

    let frame_flag = if style_changed || request.appearance_changed { SWP_FRAMECHANGED } else { 0 };
    if request.bring_to_front {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(
            hwnd,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | frame_flag,
        );
    } else if request.keep_behind {
        let _ = SetWindowPos(
            hwnd,
            HWND_BOTTOM,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | frame_flag,
        );
    } else if style_changed || request.appearance_changed {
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
    last_liquid_glass: bool,
    last_dark: bool,
    shapes: HashMap<String, AppliedShape>,
}

static WINDOW_STATE: OnceLock<Mutex<WindowState>> = OnceLock::new();

pub fn sync_widget_windows(
    widget_ids: &[String],
    keep_behind: bool,
    force_bring_to_front: bool,
    alpha: u8,
    corner_radius: u8,
    liquid_glass: bool,
    dark: bool,
    is_dragging: bool,
) -> bool {
    if widget_ids.is_empty() || is_dragging {
        return true;
    }
    let now = Instant::now();
    let state = WINDOW_STATE.get_or_init(|| {
        Mutex::new(WindowState {
            last_scan: None,
            last_keep_behind: false,
            last_alpha: 0,
            last_corner_radius: 0,
            last_liquid_glass: false,
            last_dark: true,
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
    let appearance_changed = state.last_alpha != alpha
        || state.last_corner_radius != corner_radius
        || state.last_liquid_glass != liquid_glass
        || state.last_dark != dark;

    let mut targets = HashSet::with_capacity(widget_ids.len());
    let mut urgent = force_bring_to_front || mode_changed || appearance_changed;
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
            let stole_focus = keep_behind && is_valid && unsafe { GetForegroundWindow() == hwnd };
            if stole_focus {
                urgent = true;
            }
            if force_bring_to_front || mode_changed || appearance_changed || !is_valid || resized || stole_focus {
                targets.insert(title.clone());
            }
        } else {
            targets.insert(title.clone());
        }
    }

    if targets.is_empty() {
        return true;
    }
    if !urgent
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
        liquid_glass,
        dark,
        appearance_changed: appearance_changed || mode_changed,
        prev_shapes,
        new_shapes: HashMap::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(configure_matching), &mut request as *mut StyleRequest as Lparam);
    }
    let all_found = request.titles.is_empty();
    if all_found {
        state.last_keep_behind = keep_behind;
        state.last_alpha = alpha;
        state.last_corner_radius = corner_radius;
        state.last_liquid_glass = liquid_glass;
        state.last_dark = dark;
    }
    state.last_scan = Some(now);
    state.shapes.extend(request.new_shapes);
    all_found
}

pub fn launch_path(path: &std::path::Path) -> Result<(), String> {
    let raw = path.to_string_lossy();
    if raw.starts_with("\\\\") || raw.starts_with("//") {
        return Err("Сетевые UNC-пути заблокированы в целях безопасности".to_owned());
    }
    if !path.exists() {
        return Err("Файл или папка больше не существуют".to_owned());
    }
    let operation = wide("open");
    let file = wide_os(path.as_os_str());
    let parent_wide = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| wide_os(p.as_os_str()));
    let dir_ptr = parent_wide
        .as_ref()
        .map_or(std::ptr::null(), |v| v.as_ptr());
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            dir_ptr,
            1,
        )
    } as isize;
    if result <= 32 {
        Err(format!("Windows не смогла открыть ярлык (код {result})"))
    } else {
        Ok(())
    }
}
