//! Zero-idle-RAM native Win32 region screenshot ("Snip-to-Tray").
//!
//! Spawns NO permanent second WebView2 window. When triggered:
//! 1. Briefly hides only the pill (never the rest of the screen).
//! 2. Captures the entire virtual desktop into memory via Win32 GDI `BitBlt`.
//! 3. Displays a lightweight borderless topmost native Win32 selection window with
//!    a ~35% dark veil, crosshair cursor, crisp 1.5px white border, and live pixel dimensions.
//! 4. On mouse release, crops the exact region, encodes PNG to
//!    `%TEMP%\gemini-island-snips\snip_YYYYMMDD_HHMMSS.png`, copies the bitmap directly
//!    to the Windows clipboard (`CF_DIB`), destroys the overlay, frees all full-screen
//!    buffers immediately, and restores the pill ready in the Tray.

use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::AppHandle;

static SNIP_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnipResult {
    pub ok: bool,
    pub cancelled: bool,
    pub path: Option<String>,
    pub name: Option<String>,
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    pub copied_to_clipboard: bool,
    pub error: Option<String>,
}

impl SnipResult {
    fn cancelled() -> Self {
        Self {
            ok: false,
            cancelled: true,
            path: None,
            name: None,
            width: 0,
            height: 0,
            size_bytes: 0,
            copied_to_clipboard: false,
            error: None,
        }
    }

    fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            cancelled: false,
            path: None,
            name: None,
            width: 0,
            height: 0,
            size_bytes: 0,
            copied_to_clipboard: false,
            error: Some(msg.into()),
        }
    }
}

struct SnipGuard;
impl Drop for SnipGuard {
    fn drop(&mut self) {
        SNIP_IN_PROGRESS.store(false, Ordering::SeqCst);
    }
}

#[cfg(target_os = "windows")]
mod win32_snip {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use std::cell::RefCell;
    use std::ffi::OsStr;
    use std::fs;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};
    use std::sync::Once;
    use std::thread;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{
        COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SYSTEMTIME, WPARAM,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection,
        CreateFontW, CreatePen, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint,
        GetDC, GetDIBits, GetStockObject, InvalidateRect, ReleaseDC, RoundRect, SelectObject,
        SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT,
        DIB_RGB_COLORS, DT_CENTER, DT_NOCLIP, DT_SINGLELINE, DT_VCENTER, FW_SEMIBOLD, HBITMAP,
        HDC, HFONT, NULL_BRUSH, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
    };
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GHND};
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    use windows_sys::Win32::UI::HiDpi::{
        SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        GetSystemMetrics, IsWindow, LoadCursorW, PostQuitMessage, RegisterClassExW, SetCursor,
        SetForegroundWindow, SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
        HWND_TOPMOST, IDC_CROSS, MSG, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN, SWP_SHOWWINDOW, SW_SHOW, WM_CANCELMODE, WM_CAPTURECHANGED, WM_DESTROY,
        WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
        WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_POPUP, WS_VISIBLE,
    };

    const CF_DIB: u32 = 8;
    const CLASS_NAME: &str = "GeminiIslandSnipOverlay";
    static REGISTER_CLASS: Once = Once::new();

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
        (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
    }

    #[inline]
    fn get_xy(lp: LPARAM) -> (i32, i32) {
        let x = (lp & 0xFFFF) as i16 as i32;
        let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
        (x, y)
    }

    struct OverlayState {
        width: i32,
        height: i32,
        hdc_orig: HDC,
        hbmp_orig: HBITMAP,
        old_orig: *mut core::ffi::c_void,
        hdc_dim: HDC,
        hbmp_dim: HBITMAP,
        old_dim: *mut core::ffi::c_void,
        hdc_back: HDC,
        hbmp_back: HBITMAP,
        old_back: *mut core::ffi::c_void,
        font: HFONT,
        dragging: bool,
        start_x: i32,
        start_y: i32,
        cur_x: i32,
        cur_y: i32,
        has_selection: bool,
        result_rect: Option<(i32, i32, i32, i32)>,
        cancelled: bool,
    }

    impl OverlayState {
        fn norm_rect(&self) -> (i32, i32, i32, i32) {
            let x0 = self.start_x.min(self.cur_x).clamp(0, self.width);
            let y0 = self.start_y.min(self.cur_y).clamp(0, self.height);
            let x1 = self.start_x.max(self.cur_x).clamp(0, self.width);
            let y1 = self.start_y.max(self.cur_y).clamp(0, self.height);
            (x0, y0, x1, y1)
        }

        fn cleanup_gdi(&mut self) {
            unsafe {
                if !self.font.is_null() {
                    DeleteObject(self.font);
                    self.font = null_mut();
                }
                if !self.hdc_back.is_null() {
                    if !self.old_back.is_null() {
                        SelectObject(self.hdc_back, self.old_back);
                        self.old_back = null_mut();
                    }
                    DeleteDC(self.hdc_back);
                    self.hdc_back = null_mut();
                }
                if !self.hbmp_back.is_null() {
                    DeleteObject(self.hbmp_back);
                    self.hbmp_back = null_mut();
                }
                if !self.hdc_dim.is_null() {
                    if !self.old_dim.is_null() {
                        SelectObject(self.hdc_dim, self.old_dim);
                        self.old_dim = null_mut();
                    }
                    DeleteDC(self.hdc_dim);
                    self.hdc_dim = null_mut();
                }
                if !self.hbmp_dim.is_null() {
                    DeleteObject(self.hbmp_dim);
                    self.hbmp_dim = null_mut();
                }
                if !self.hdc_orig.is_null() {
                    if !self.old_orig.is_null() {
                        SelectObject(self.hdc_orig, self.old_orig);
                        self.old_orig = null_mut();
                    }
                    DeleteDC(self.hdc_orig);
                    self.hdc_orig = null_mut();
                }
                if !self.hbmp_orig.is_null() {
                    DeleteObject(self.hbmp_orig);
                    self.hbmp_orig = null_mut();
                }
            }
        }
    }

    thread_local! {
        static OVERLAY: RefCell<Option<OverlayState>> = const { RefCell::new(None) };
    }

    fn draw_rounded_badge(hdc: HDC, x: i32, y: i32, w: i32, h: i32, text: &str, font: HFONT) {
        unsafe {
            let brush = CreateSolidBrush(rgb(14, 16, 20));
            let pen = CreatePen(PS_SOLID, 1, rgb(88, 94, 108));
            let old_brush = SelectObject(hdc, brush);
            let old_pen = SelectObject(hdc, pen);
            RoundRect(hdc, x, y, x + w, y + h, 12, 12);
            SelectObject(hdc, old_brush);
            SelectObject(hdc, old_pen);
            DeleteObject(brush);
            DeleteObject(pen);

            let old_font = if !font.is_null() {
                SelectObject(hdc, font)
            } else {
                null_mut()
            };
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextColor(hdc, rgb(245, 247, 250));
            let mut rc = RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            let mut wt = wide(text);
            DrawTextW(
                hdc,
                wt.as_mut_ptr(),
                -1,
                &mut rc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
            );
            if !old_font.is_null() {
                SelectObject(hdc, old_font);
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_SETCURSOR => {
                let cursor = LoadCursorW(null_mut(), IDC_CROSS);
                SetCursor(cursor);
                1
            }
            WM_ERASEBKGND => 1,
            WM_LBUTTONDOWN => {
                let (x, y) = get_xy(lparam);
                SetCapture(hwnd);
                OVERLAY.with(|cell| {
                    if let Some(st) = cell.borrow_mut().as_mut() {
                        st.dragging = true;
                        st.has_selection = true;
                        st.start_x = x;
                        st.start_y = y;
                        st.cur_x = x;
                        st.cur_y = y;
                    }
                });
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_MOUSEMOVE => {
                let (x, y) = get_xy(lparam);
                let mut repaint = false;
                OVERLAY.with(|cell| {
                    if let Some(st) = cell.borrow_mut().as_mut() {
                        if st.dragging {
                            st.cur_x = x;
                            st.cur_y = y;
                            repaint = true;
                        }
                    }
                });
                if repaint {
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_LBUTTONUP => {
                let (x, y) = get_xy(lparam);
                ReleaseCapture();
                let mut should_close = false;
                OVERLAY.with(|cell| {
                    if let Some(st) = cell.borrow_mut().as_mut() {
                        if st.dragging {
                            st.dragging = false;
                            st.cur_x = x;
                            st.cur_y = y;
                            let (x0, y0, x1, y1) = st.norm_rect();
                            if x1 - x0 >= 4 && y1 - y0 >= 4 {
                                st.result_rect = Some((x0, y0, x1, y1));
                            } else {
                                st.cancelled = true;
                            }
                            should_close = true;
                        }
                    }
                });
                if should_close {
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_RBUTTONDOWN | WM_RBUTTONUP => {
                ReleaseCapture();
                OVERLAY.with(|cell| {
                    if let Some(st) = cell.borrow_mut().as_mut() {
                        st.cancelled = true;
                    }
                });
                DestroyWindow(hwnd);
                0
            }
            WM_CANCELMODE | WM_CAPTURECHANGED => {
                OVERLAY.with(|cell| {
                    if let Some(st) = cell.borrow_mut().as_mut() {
                        st.dragging = false;
                    }
                });
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_KEYDOWN => {
                if wparam == VK_ESCAPE as usize {
                    ReleaseCapture();
                    OVERLAY.with(|cell| {
                        if let Some(st) = cell.borrow_mut().as_mut() {
                            st.cancelled = true;
                        }
                    });
                    DestroyWindow(hwnd);
                    return 0;
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                OVERLAY.with(|cell| {
                    if let Some(st) = cell.borrow().as_ref() {
                        let w = st.width;
                        let h = st.height;
                        let dst = st.hdc_back;

                        // Base dimmed desktop frame (~35% veil).
                        BitBlt(dst, 0, 0, w, h, st.hdc_dim, 0, 0, SRCCOPY);

                        if st.has_selection {
                            let (x0, y0, x1, y1) = st.norm_rect();
                            let sw = x1 - x0;
                            let sh = y1 - y0;

                            if sw > 0 && sh > 0 {
                                // Reveal selected region at full brightness.
                                BitBlt(dst, x0, y0, sw, sh, st.hdc_orig, x0, y0, SRCCOPY);

                                // Crisp ~1.5-2px pure white border around the crop rectangle.
                                let pen_outer = CreatePen(PS_SOLID, 2, rgb(255, 255, 255));
                                let old_pen = SelectObject(dst, pen_outer);
                                let old_brush = SelectObject(dst, GetStockObject(NULL_BRUSH));
                                let _ = windows_sys::Win32::Graphics::Gdi::Rectangle(
                                    dst, x0, y0, x1, y1,
                                );
                                SelectObject(dst, old_brush);
                                SelectObject(dst, old_pen);
                                DeleteObject(pen_outer);

                                // Subtle live pixel dimensions badge (e.g. "842 × 490").
                                let label = format!("{sw} × {sh}");
                                let badge_w = (label.len() as i32 * 8 + 20).max(86);
                                let badge_h = 26;
                                let mut bx = x0;
                                let mut by = y0 - badge_h - 8;
                                if by < 6 {
                                    by = (y0 + 8).min(h - badge_h - 6);
                                }
                                if bx + badge_w > w - 6 {
                                    bx = (w - badge_w - 6).max(6);
                                }
                                draw_rounded_badge(dst, bx, by, badge_w, badge_h, &label, st.font);
                            }
                        } else {
                            // Subtle top-center instruction pill before drag begins.
                            let hint = "Drag to snip  ·  Esc or right-click to cancel";
                            let bw = 310;
                            let bh = 30;
                            let bx = (w - bw) / 2;
                            let by = 28;
                            draw_rounded_badge(dst, bx, by, bw, bh, hint, st.font);
                        }

                        // Blit double-buffered frame directly to screen with zero flicker.
                        BitBlt(hdc, 0, 0, w, h, dst, 0, 0, SRCCOPY);
                    }
                });
                EndPaint(hwnd, &mut ps);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn ensure_class_registered() {
        REGISTER_CLASS.call_once(|| unsafe {
            let hinst = GetModuleHandleW(null());
            let cls_name = wide(CLASS_NAME);
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_CROSS),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: cls_name.as_ptr(),
                hIconSm: null_mut(),
            };
            RegisterClassExW(&wc);
        });
    }

    fn create_dib_surface(
        hdc_ref: HDC,
        width: i32,
        height: i32,
        fill_pixels: impl FnOnce(&mut [u8]),
    ) -> Result<(HDC, HBITMAP, *mut core::ffi::c_void), String> {
        unsafe {
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = width;
            bi.bmiHeader.biHeight = -height; // top-down
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB;

            let mut bits_ptr: *mut core::ffi::c_void = null_mut();
            let hbmp = CreateDIBSection(hdc_ref, &bi, DIB_RGB_COLORS, &mut bits_ptr, null_mut(), 0);
            if hbmp.is_null() || bits_ptr.is_null() {
                return Err("Failed to allocate DIB section.".into());
            }
            let len = (width as usize) * (height as usize) * 4;
            let slice = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, len);
            fill_pixels(slice);

            let hdc = CreateCompatibleDC(hdc_ref);
            if hdc.is_null() {
                DeleteObject(hbmp);
                return Err("Failed to create memory DC.".into());
            }
            let old = SelectObject(hdc, hbmp);
            Ok((hdc, hbmp, old))
        }
    }

    fn copy_bgra_crop_to_clipboard(bgra_top_down: &[u8], w: u32, h: u32) -> bool {
        let row_bytes = (w as usize) * 4;
        let pixel_bytes = row_bytes * (h as usize);
        let header_size = size_of::<BITMAPINFOHEADER>();
        let total_size = header_size + pixel_bytes;

        unsafe {
            if OpenClipboard(null_mut()) == 0 {
                return false;
            }
            if EmptyClipboard() == 0 {
                CloseClipboard();
                return false;
            }

            let hmem = GlobalAlloc(GHND, total_size);
            if hmem.is_null() {
                CloseClipboard();
                return false;
            }
            let ptr = GlobalLock(hmem) as *mut u8;
            if ptr.is_null() {
                let _ = windows_sys::Win32::Foundation::GlobalFree(hmem);
                CloseClipboard();
                return false;
            }

            let bih = BITMAPINFOHEADER {
                biSize: header_size as u32,
                biWidth: w as i32,
                biHeight: h as i32, // Positive = bottom-up DIB for maximum Windows app compatibility.
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: pixel_bytes as u32,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            };
            std::ptr::copy_nonoverlapping(
                &bih as *const BITMAPINFOHEADER as *const u8,
                ptr,
                header_size,
            );

            let dst_pixels = std::slice::from_raw_parts_mut(ptr.add(header_size), pixel_bytes);
            for y in 0..(h as usize) {
                let src_y = (h as usize - 1) - y;
                let src_row = &bgra_top_down[src_y * row_bytes..(src_y + 1) * row_bytes];
                let dst_row = &mut dst_pixels[y * row_bytes..(y + 1) * row_bytes];
                for x in (0..row_bytes).step_by(4) {
                    dst_row[x] = src_row[x]; // B
                    dst_row[x + 1] = src_row[x + 1]; // G
                    dst_row[x + 2] = src_row[x + 2]; // R
                    dst_row[x + 3] = 255; // X/A
                }
            }

            GlobalUnlock(hmem);
            let res = SetClipboardData(CF_DIB, hmem);
            if res.is_null() {
                let _ = windows_sys::Win32::Foundation::GlobalFree(hmem);
            }
            CloseClipboard();
            !res.is_null()
        }
    }

    fn snips_dir() -> Result<PathBuf, String> {
        let dir = std::env::temp_dir().join("gemini-island-snips");
        fs::create_dir_all(&dir).map_err(|e| format!("Failed to create snip folder: {e}"))?;
        Ok(dir)
    }

    fn unique_snip_path() -> Result<(PathBuf, String), String> {
        let dir = snips_dir()?;
        let st: SYSTEMTIME = unsafe {
            let mut t = std::mem::zeroed();
            GetLocalTime(&mut t);
            t
        };
        let stem = format!(
            "snip_{:04}{:02}{:02}_{:02}{:02}{:02}",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
        );
        let mut candidate = dir.join(format!("{stem}.png"));
        let mut idx = 1u32;
        while candidate.exists() {
            candidate = dir.join(format!("{stem}_{idx}.png"));
            idx += 1;
        }
        let name = candidate
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("{stem}.png"));
        Ok((candidate, name))
    }

    pub fn run_capture(app: AppHandle) -> SnipResult {
        if SNIP_IN_PROGRESS
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return SnipResult::cancelled();
        }
        let _guard = SnipGuard;

        // 1. Briefly hide only the pill (never the rest of the screen).
        crate::window::hide_pill_for_snip(&app);
        thread::sleep(Duration::from_millis(110));

        // Ensure exact physical pixel coordinates on multi-DPI setups.
        unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }

        // 2. Capture virtual desktop frame into memory via Win32 GDI BitBlt.
        let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
        let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };

        if vw <= 0 || vh <= 0 {
            crate::window::restore_pill_after_snip(&app, false);
            return SnipResult::err("Could not determine screen dimensions.");
        }

        let buf_len = (vw as usize) * (vh as usize) * 4;
        let mut orig_bgra = vec![0u8; buf_len];

        let captured_ok = unsafe {
            let hdc_screen = GetDC(null_mut());
            if hdc_screen.is_null() {
                false
            } else {
                let hdc_mem = CreateCompatibleDC(hdc_screen);
                let hbmp = CreateCompatibleBitmap(hdc_screen, vw, vh);
                let ok = if !hdc_mem.is_null() && !hbmp.is_null() {
                    let old = SelectObject(hdc_mem, hbmp);
                    let blt_ok = BitBlt(hdc_mem, 0, 0, vw, vh, hdc_screen, vx, vy, SRCCOPY | CAPTUREBLT) != 0;
                    let lines = if blt_ok {
                        let mut bi: BITMAPINFO = std::mem::zeroed();
                        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                        bi.bmiHeader.biWidth = vw;
                        bi.bmiHeader.biHeight = -vh; // top-down
                        bi.bmiHeader.biPlanes = 1;
                        bi.bmiHeader.biBitCount = 32;
                        bi.bmiHeader.biCompression = BI_RGB;
                        GetDIBits(
                            hdc_mem,
                            hbmp,
                            0,
                            vh as u32,
                            orig_bgra.as_mut_ptr() as *mut core::ffi::c_void,
                            &mut bi,
                            DIB_RGB_COLORS,
                        )
                    } else {
                        0
                    };
                    SelectObject(hdc_mem, old);
                    blt_ok && lines > 0
                } else {
                    false
                };
                if !hbmp.is_null() {
                    DeleteObject(hbmp);
                }
                if !hdc_mem.is_null() {
                    DeleteDC(hdc_mem);
                }
                ReleaseDC(null_mut(), hdc_screen);
                ok
            }
        };

        if !captured_ok {
            drop(orig_bgra);
            crate::window::restore_pill_after_snip(&app, false);
            return SnipResult::err("Screen capture failed.");
        }

        // 3. Build lightweight GDI surfaces (original + ~35% dimmed veil + double-buffer).
        let hdc_screen = unsafe { GetDC(null_mut()) };
        if hdc_screen.is_null() {
            drop(orig_bgra);
            crate::window::restore_pill_after_snip(&app, false);
            return SnipResult::err("Could not acquire screen DC.");
        }

        let (hdc_orig, hbmp_orig, old_orig) =
            match create_dib_surface(hdc_screen, vw, vh, |dst| {
                dst.copy_from_slice(&orig_bgra);
            }) {
                Ok(s) => s,
                Err(e) => {
                    unsafe { ReleaseDC(null_mut(), hdc_screen) };
                    drop(orig_bgra);
                    crate::window::restore_pill_after_snip(&app, false);
                    return SnipResult::err(e);
                }
            };

        let (hdc_dim, hbmp_dim, old_dim) =
            match create_dib_surface(hdc_screen, vw, vh, |dst| {
                // ~35% dark veil (multiply RGB by 166/256 ≈ 0.65).
                for (i, &b) in orig_bgra.iter().enumerate() {
                    if i % 4 == 3 {
                        dst[i] = 255;
                    } else {
                        dst[i] = ((b as u32 * 166) >> 8) as u8;
                    }
                }
            }) {
                Ok(s) => s,
                Err(e) => {
                    unsafe {
                        SelectObject(hdc_orig, old_orig);
                        DeleteObject(hbmp_orig);
                        DeleteDC(hdc_orig);
                        ReleaseDC(null_mut(), hdc_screen);
                    }
                    drop(orig_bgra);
                    crate::window::restore_pill_after_snip(&app, false);
                    return SnipResult::err(e);
                }
            };

        let hdc_back = unsafe { CreateCompatibleDC(hdc_screen) };
        let hbmp_back = unsafe { CreateCompatibleBitmap(hdc_screen, vw, vh) };
        if hdc_back.is_null() || hbmp_back.is_null() {
            unsafe {
                if !hdc_back.is_null() {
                    DeleteDC(hdc_back);
                }
                if !hbmp_back.is_null() {
                    DeleteObject(hbmp_back);
                }
                SelectObject(hdc_dim, old_dim);
                DeleteObject(hbmp_dim);
                DeleteDC(hdc_dim);
                SelectObject(hdc_orig, old_orig);
                DeleteObject(hbmp_orig);
                DeleteDC(hdc_orig);
                ReleaseDC(null_mut(), hdc_screen);
            }
            drop(orig_bgra);
            crate::window::restore_pill_after_snip(&app, false);
            return SnipResult::err("Failed to allocate snip backbuffer.");
        }
        let old_back = unsafe { SelectObject(hdc_back, hbmp_back) };
        unsafe { ReleaseDC(null_mut(), hdc_screen) };

        let font_name = wide("Segoe UI");
        let font = unsafe {
            CreateFontW(
                -15,
                0,
                0,
                0,
                FW_SEMIBOLD as i32,
                0,
                0,
                0,
                1,
                0,
                0,
                5, // CLEARTYPE_QUALITY
                0,
                font_name.as_ptr(),
            )
        };

        OVERLAY.with(|cell| {
            *cell.borrow_mut() = Some(OverlayState {
                width: vw,
                height: vh,
                hdc_orig,
                hbmp_orig,
                old_orig,
                hdc_dim,
                hbmp_dim,
                old_dim,
                hdc_back,
                hbmp_back,
                old_back,
                font,
                dragging: false,
                start_x: 0,
                start_y: 0,
                cur_x: 0,
                cur_y: 0,
                has_selection: false,
                result_rect: None,
                cancelled: false,
            });
        });

        // 4. Create borderless topmost native selection window spanning virtual desktop.
        ensure_class_registered();
        let cls_name = wide(CLASS_NAME);
        let title = wide("Gemini Island Snip");
        let hwnd = unsafe {
            let hinst = GetModuleHandleW(null());
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                cls_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP | WS_VISIBLE,
                vx,
                vy,
                vw,
                vh,
                null_mut(),
                null_mut(),
                hinst,
                null(),
            )
        };

        if hwnd.is_null() {
            OVERLAY.with(|cell| {
                if let Some(mut st) = cell.borrow_mut().take() {
                    st.cleanup_gdi();
                }
            });
            drop(orig_bgra);
            crate::window::restore_pill_after_snip(&app, false);
            return SnipResult::err("Failed to create selection overlay window.");
        }

        unsafe {
            SetWindowPos(hwnd, HWND_TOPMOST, vx, vy, vw, vh, SWP_SHOWWINDOW);
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if IsWindow(hwnd) != 0 {
                DestroyWindow(hwnd);
            }
        }

        // 5. Immediately destroy GDI surfaces and extract result rect.
        let (result_rect, cancelled) = OVERLAY.with(|cell| {
            if let Some(mut st) = cell.borrow_mut().take() {
                let res = (st.result_rect, st.cancelled);
                st.cleanup_gdi();
                res
            } else {
                (None, true)
            }
        });

        let Some((x0, y0, x1, y1)) = result_rect else {
            drop(orig_bgra);
            crate::window::restore_pill_after_snip(&app, false);
            return if cancelled {
                SnipResult::cancelled()
            } else {
                SnipResult::cancelled()
            };
        };

        let crop_w = (x1 - x0).max(1) as u32;
        let crop_h = (y1 - y0).max(1) as u32;
        let src_stride = (vw as usize) * 4;
        let dst_stride = (crop_w as usize) * 4;
        let mut crop_bgra = vec![0u8; dst_stride * (crop_h as usize)];

        for row in 0..(crop_h as usize) {
            let sy = (y0 as usize) + row;
            let sx = (x0 as usize) * 4;
            let src_slice = &orig_bgra[sy * src_stride + sx..sy * src_stride + sx + dst_stride];
            let dst_slice = &mut crop_bgra[row * dst_stride..(row + 1) * dst_stride];
            dst_slice.copy_from_slice(src_slice);
        }

        // Free full-screen capture buffer immediately!
        drop(orig_bgra);

        // 6. Copy cropped bitmap directly to Windows clipboard (CF_DIB).
        let copied_to_clipboard = copy_bgra_crop_to_clipboard(&crop_bgra, crop_w, crop_h);

        // 7. Convert BGRA -> RGBA and save clean PNG to %TEMP%\gemini-island-snips\.
        let mut rgba = Vec::with_capacity(crop_bgra.len());
        for px in crop_bgra.chunks_exact(4) {
            rgba.push(px[2]); // R
            rgba.push(px[1]); // G
            rgba.push(px[0]); // B
            rgba.push(255); // A
        }
        drop(crop_bgra);

        let (out_path, file_name) = match unique_snip_path() {
            Ok(p) => p,
            Err(e) => {
                crate::window::restore_pill_after_snip(&app, false);
                return SnipResult::err(e);
            }
        };

        let img_buf: Option<ImageBuffer<Rgba<u8>, Vec<u8>>> =
            ImageBuffer::from_raw(crop_w, crop_h, rgba);
        let Some(img) = img_buf else {
            crate::window::restore_pill_after_snip(&app, false);
            return SnipResult::err("Failed to construct cropped image buffer.");
        };

        if let Err(e) = img.save_with_format(&out_path, image::ImageFormat::Png) {
            drop(img);
            crate::window::restore_pill_after_snip(&app, false);
            return SnipResult::err(format!("Failed to save PNG: {e}"));
        }
        drop(img);

        let size_bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);

        // 8. Restore pill right into Tray!
        crate::window::restore_pill_after_snip(&app, true);

        SnipResult {
            ok: true,
            cancelled: false,
            path: Some(out_path.to_string_lossy().into_owned()),
            name: Some(file_name),
            width: crop_w,
            height: crop_h,
            size_bytes,
            copied_to_clipboard,
            error: None,
        }
    }

    pub fn _keep_point_import_used(_p: POINT) {}
}

#[tauri::command]
pub async fn start_screen_snip(app: AppHandle) -> Result<SnipResult, String> {
    #[cfg(target_os = "windows")]
    {
        // Run the Win32 overlay message pump on a dedicated OS thread with its own queue
        // so the Tokio/Tauri async runtime and main WebView2 thread never block.
        let (tx, rx) = std::sync::mpsc::sync_channel::<SnipResult>(1);
        std::thread::Builder::new()
            .name("island-snip-overlay".into())
            .spawn(move || {
                let res = win32_snip::run_capture(app);
                let _ = tx.send(res);
            })
            .map_err(|e| format!("Failed to spawn snip thread: {e}"))?;

        tauri::async_runtime::spawn_blocking(move || {
            rx.recv()
                .map_err(|_| "Snip thread exited unexpectedly.".to_string())
        })
        .await
        .map_err(|e| format!("Snip task error: {e}"))?
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        Ok(SnipResult::err("Screen snip is Windows-only."))
    }
}
