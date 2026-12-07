//! Platform-native window chrome integration (Windows 11 DWM frameless handling).

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WinRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl WinRect {
    #[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
    pub fn width(self) -> i32 {
        self.right.saturating_sub(self.left)
    }

    #[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
    pub fn height(self) -> i32 {
        self.bottom.saturating_sub(self.top)
    }
}

/// Computes the client rectangle for `WM_NCCALCSIZE` so non-client frame insets
/// stay zeroed while maximized bounds clamp cleanly to the monitor work area.
#[cfg(any(target_os = "windows", test))]
#[doc(hidden)]
pub fn compute_nccalcsize_client_rect(
    proposed: WinRect,
    monitor_work: Option<WinRect>,
    is_maximized: bool,
) -> WinRect {
    if is_maximized {
        if let Some(work) = monitor_work {
            if work.width() > 0 && work.height() > 0 {
                return work;
            }
        }
    }
    proposed
}

/// Maps window edge coordinates to Win32 `HT*` resize hit-test codes while keeping
/// the top-right titlebar window control buttons clickable to the outer edge.
#[cfg(any(target_os = "windows", test))]
#[doc(hidden)]
pub fn compute_nchittest_border(
    rect: WinRect,
    x: i32,
    y: i32,
    border_px: i32,
    top_right_buttons_w_px: i32,
    titlebar_h_px: i32,
) -> Option<isize> {
    const HTLEFT: isize = 10;
    const HTRIGHT: isize = 11;
    const HTTOP: isize = 12;
    const HTTOPLEFT: isize = 13;
    const HTTOPRIGHT: isize = 14;
    const HTBOTTOM: isize = 15;
    const HTBOTTOMLEFT: isize = 16;
    const HTBOTTOMRIGHT: isize = 17;

    if y < rect.top + titlebar_h_px && x >= rect.right - top_right_buttons_w_px {
        return None;
    }

    let on_left = x >= rect.left && x < rect.left + border_px;
    let on_right = x <= rect.right && x >= rect.right - border_px;
    let on_top = y >= rect.top && y < rect.top + border_px;
    let on_bottom = y <= rect.bottom && y >= rect.bottom - border_px;

    match (on_left, on_right, on_top, on_bottom) {
        (true, false, true, false) => Some(HTTOPLEFT),
        (false, true, true, false) => Some(HTTOPRIGHT),
        (true, false, false, true) => Some(HTBOTTOMLEFT),
        (false, true, false, true) => Some(HTBOTTOMRIGHT),
        (true, false, false, false) => Some(HTLEFT),
        (false, true, false, false) => Some(HTRIGHT),
        (false, false, true, false) => Some(HTTOP),
        (false, false, false, true) => Some(HTBOTTOM),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
pub(super) mod win32_frameless {
    use super::{compute_nccalcsize_client_rect, compute_nchittest_border, WinRect};

    const GWLP_WNDPROC: i32 = -4;
    const GWL_STYLE: i32 = -16;
    const GWL_EXSTYLE: i32 = -20;

    const WM_SIZE: u32 = 0x0005;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_STYLECHANGING: u32 = 0x007C;
    const WM_NCDESTROY: u32 = 0x0082;
    const WM_NCCALCSIZE: u32 = 0x0083;
    const WM_NCHITTEST: u32 = 0x0084;
    const WM_NCPAINT: u32 = 0x0085;
    const WM_NCACTIVATE: u32 = 0x0086;
    const WM_DWMCOMPOSITIONCHANGED: u32 = 0x031E;

    const SIZE_RESTORED: usize = 0;
    const SIZE_MAXIMIZED: usize = 2;

    const SW_MAXIMIZE: i32 = 3;
    const SW_MINIMIZE: i32 = 6;
    const SW_RESTORE: i32 = 9;

    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_DONOTROUND: u32 = 1;
    const DWMWCP_ROUND: u32 = 2;

    const PROP_ORIG_WNDPROC: &[u16] = &[
        b'c' as u16,
        b't' as u16,
        b'd' as u16,
        b'o' as u16,
        b'z' as u16,
        b'l' as u16,
        b'i' as u16,
        b't' as u16,
        b'e' as u16,
        b'.' as u16,
        b'o' as u16,
        b'r' as u16,
        b'i' as u16,
        b'g' as u16,
        b'_' as u16,
        b'w' as u16,
        b'n' as u16,
        b'd' as u16,
        b'p' as u16,
        b'r' as u16,
        b'o' as u16,
        b'c' as u16,
        0,
    ];
    const PROP_KEEP_DWM_FRAME: &[u16] = &[
        b'c' as u16,
        b't' as u16,
        b'd' as u16,
        b'o' as u16,
        b'z' as u16,
        b'l' as u16,
        b'i' as u16,
        b't' as u16,
        b'e' as u16,
        b'.' as u16,
        b'k' as u16,
        b'e' as u16,
        b'e' as u16,
        b'p' as u16,
        b'_' as u16,
        b'd' as u16,
        b'w' as u16,
        b'm' as u16,
        0,
    ];

    const WS_MINIMIZEBOX: u32 = 0x0002_0000;
    const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
    const WS_SYSMENU: u32 = 0x0008_0000;
    const WS_BORDER: u32 = 0x0080_0000;
    const WS_DLGFRAME: u32 = 0x0040_0000;
    const WS_CAPTION: u32 = WS_BORDER | WS_DLGFRAME;
    const WS_THICKFRAME: u32 = 0x0004_0000;
    const STRIP_STYLE_MASK: u32 = WS_CAPTION | WS_THICKFRAME;
    const DWM_FRAME_STYLE_MASK: u32 =
        WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU;

    const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
    const WS_EX_WINDOWEDGE: u32 = 0x0000_0100;
    const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
    const STRIP_EX_STYLE_MASK: u32 = WS_EX_DLGMODALFRAME | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE;

    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    const GW_OWNER: u32 = 4;
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const SPI_GETWORKAREA: u32 = 0x0030;

    #[repr(C)]
    struct StyleStruct {
        style_old: u32,
        style_new: u32,
    }

    #[repr(C)]
    struct NcCalcSizeParams {
        rgrc: [WinRect; 3],
        lppos: usize,
    }

    #[repr(C)]
    struct DwmMargins {
        cx_left_width: i32,
        cx_right_width: i32,
        cy_top_height: i32,
        cy_bottom_height: i32,
    }

    #[repr(C)]
    struct RawPoint {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: WinRect,
        rc_work: WinRect,
        dw_flags: u32,
    }

    struct EnumSearchState {
        visible_match: usize,
        any_match: usize,
    }

    struct EnumTitleState<'a> {
        target_title: &'a str,
        matched: usize,
    }

    #[link(name = "opengl32")]
    extern "system" {
        fn wglGetCurrentDC() -> usize;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmExtendFrameIntoClientArea(hwnd: usize, p_mar_inset: *const DwmMargins) -> i32;
        fn DwmSetWindowAttribute(
            hwnd: usize,
            dw_attribute: u32,
            pv_attribute: *const u32,
            cb_attribute: u32,
        ) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn CallWindowProcW(
            lp_prev_wnd_func: isize,
            hwnd: usize,
            msg: u32,
            w_param: usize,
            l_param: isize,
        ) -> isize;
        fn DefWindowProcW(hwnd: usize, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn GetPropW(hwnd: usize, lp_string: *const u16) -> usize;
        fn SetPropW(hwnd: usize, lp_string: *const u16, h_data: usize) -> i32;
        fn RemovePropW(hwnd: usize, lp_string: *const u16) -> usize;
        #[cfg_attr(target_pointer_width = "32", link_name = "SetWindowLongW")]
        fn SetWindowLongPtrW(hwnd: usize, n_index: i32, dw_new_long: isize) -> isize;
        fn WindowFromDC(hdc: usize) -> usize;
        fn GetActiveWindow() -> usize;
        fn EnumThreadWindows(
            dw_thread_id: u32,
            lpfn: unsafe extern "system" fn(usize, isize) -> i32,
            l_param: isize,
        ) -> i32;
        fn GetWindow(hwnd: usize, u_cmd: u32) -> usize;
        fn GetWindowTextW(hwnd: usize, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn IsWindow(hwnd: usize) -> i32;
        fn IsWindowVisible(hwnd: usize) -> i32;
        fn IsZoomed(hwnd: usize) -> i32;
        fn ShowWindow(hwnd: usize, n_cmd_show: i32) -> i32;
        fn GetWindowLongW(hwnd: usize, n_index: i32) -> i32;
        fn SetWindowLongW(hwnd: usize, n_index: i32, dw_new_long: i32) -> i32;
        fn SetWindowPos(
            hwnd: usize,
            hwnd_insert_after: usize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
        fn GetWindowRect(hwnd: usize, lp_rect: *mut WinRect) -> i32;
        fn GetCursorPos(lp_point: *mut RawPoint) -> i32;
        fn MonitorFromRect(lprc: *const WinRect, dw_flags: u32) -> usize;
        fn MonitorFromWindow(hwnd: usize, dw_flags: u32) -> usize;
        fn GetMonitorInfoW(h_monitor: usize, lpmi: *mut MonitorInfo) -> i32;
        fn SystemParametersInfoW(
            ui_action: u32,
            ui_param: u32,
            pv_param: *mut WinRect,
            f_win_ini: u32,
        ) -> i32;
    }

    fn set_win11_corner_preference(hwnd: usize, zoomed: bool) {
        let pref = if zoomed {
            DWMWCP_DONOTROUND
        } else {
            DWMWCP_ROUND
        };
        // SAFETY: `hwnd` is a valid Win32 window and `pref` is a stack 4-byte DWORD.
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref,
                std::mem::size_of::<u32>() as u32,
            )
        };
    }

    #[inline]
    fn strip_style_bits(style: u32) -> u32 {
        style & !STRIP_STYLE_MASK
    }

    #[inline]
    fn strip_ex_style_bits(ex_style: u32) -> u32 {
        ex_style & !STRIP_EX_STYLE_MASK
    }

    /// Subclassed window procedure supporting:
    /// - Full DWM frameless mode (`PROP_KEEP_DWM_FRAME != 0`) for the main window: strips all
    ///   non-client caption/border insets via `WM_NCCALCSIZE` while preserving Windows 11
    ///   minimize/maximize/unmaximize animations, Snap Layouts, and rounded corners.
    /// - Borderless popup mode (`PROP_KEEP_DWM_FRAME == 0`) for corner notification overlays.
    unsafe extern "system" fn frameless_wnd_proc(
        hwnd: usize,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        // SAFETY: `PROP_KEEP_DWM_FRAME` is a static NUL-terminated UTF-16 property name for `hwnd`.
        let keep_dwm_frame = unsafe { GetPropW(hwnd, PROP_KEEP_DWM_FRAME.as_ptr()) } != 0;

        if keep_dwm_frame {
            match msg {
                WM_NCCALCSIZE => {
                    if w_param != 0 && l_param != 0 {
                        // SAFETY: Win32 guarantees `l_param` points to `NCCALCSIZE_PARAMS` when `w_param != 0`.
                        let params = unsafe { &mut *(l_param as *mut NcCalcSizeParams) };
                        // SAFETY: `hwnd` is the active Win32 window for this procedure.
                        let zoomed = unsafe { IsZoomed(hwnd) } != 0;
                        let monitor_work = if zoomed {
                            // SAFETY: `params.rgrc[0]` is a valid `RECT` inside `NCCALCSIZE_PARAMS`.
                            let mon = unsafe {
                                MonitorFromRect(&params.rgrc[0], MONITOR_DEFAULTTONEAREST)
                            };
                            get_monitor_work_from_handle(mon)
                        } else {
                            None
                        };
                        params.rgrc[0] =
                            compute_nccalcsize_client_rect(params.rgrc[0], monitor_work, zoomed);
                    }
                    return 0;
                }
                WM_NCPAINT => {
                    return 0;
                }
                WM_NCACTIVATE => {
                    // Prevent DefWindowProcW from painting legacy Aero Basic titlebar
                    // during Snipping Tool / overlay composition transitions.
                    return 1;
                }
                WM_ERASEBKGND => {
                    return 1;
                }
                WM_DWMCOMPOSITIONCHANGED => {
                    let margins = DwmMargins {
                        cx_left_width: 1,
                        cx_right_width: 0,
                        cy_top_height: 0,
                        cy_bottom_height: 0,
                    };
                    // SAFETY: `hwnd` is a valid top-level window handle; re-asserting 1px DWM
                    // frame inset keeps composition active after DWM resets (e.g. Snipping Tool).
                    let _ = unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) };
                }
                WM_NCHITTEST => {
                    // SAFETY: `hwnd` is a valid Win32 window for this procedure.
                    if unsafe { IsZoomed(hwnd) } == 0 {
                        if let Some(rect) = get_window_rect(hwnd) {
                            let x = (l_param & 0xFFFF) as i16 as i32;
                            let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
                            if let Some(hit) = compute_nchittest_border(rect, x, y, 6, 224, 38) {
                                return hit;
                            }
                        }
                    }
                }
                WM_SIZE => {
                    if w_param == SIZE_MAXIMIZED || w_param == SIZE_RESTORED {
                        set_win11_corner_preference(hwnd, w_param == SIZE_MAXIMIZED);
                    }
                }
                WM_STYLECHANGING if l_param != 0 => {
                    let style_kind = w_param as i32;
                    // SAFETY: `l_param` is a live `STYLESTRUCT` for the duration of `WM_STYLECHANGING`.
                    let style_struct = unsafe { &mut *(l_param as *mut StyleStruct) };
                    if style_kind == GWL_STYLE {
                        style_struct.style_new |= DWM_FRAME_STYLE_MASK;
                    } else if style_kind == GWL_EXSTYLE {
                        style_struct.style_new = strip_ex_style_bits(style_struct.style_new);
                    }
                }
                _ => {}
            }
        } else if msg == WM_STYLECHANGING && l_param != 0 {
            let style_kind = w_param as i32;
            // SAFETY: For `WM_STYLECHANGING` with non-null `l_param`, Win32 guarantees `l_param`
            // points to a live mutable `STYLESTRUCT` for the duration of the message.
            let style_struct = unsafe { &mut *(l_param as *mut StyleStruct) };
            if style_kind == GWL_STYLE {
                style_struct.style_new = strip_style_bits(style_struct.style_new);
            } else if style_kind == GWL_EXSTYLE {
                style_struct.style_new = strip_ex_style_bits(style_struct.style_new);
            }
        }

        let orig = if msg == WM_NCDESTROY {
            // SAFETY: Cleaning up the per-HWND properties and restoring the original proc on `WM_NCDESTROY`.
            let _ = unsafe { RemovePropW(hwnd, PROP_KEEP_DWM_FRAME.as_ptr()) };
            let removed = unsafe { RemovePropW(hwnd, PROP_ORIG_WNDPROC.as_ptr()) } as isize;
            if removed != 0 {
                // SAFETY: `removed` was the original `GWLP_WNDPROC` recorded when subclassing `hwnd`.
                let _ = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, removed) };
            }
            removed
        } else {
            // SAFETY: `PROP_ORIG_WNDPROC` is a static NUL-terminated UTF-16 property name for `hwnd`.
            unsafe { GetPropW(hwnd, PROP_ORIG_WNDPROC.as_ptr()) as isize }
        };

        if orig != 0 {
            // SAFETY: `orig` is the non-null prior window procedure retrieved from `GWLP_WNDPROC`.
            unsafe { CallWindowProcW(orig, hwnd, msg, w_param, l_param) }
        } else {
            // SAFETY: Fallback to `DefWindowProcW` when no prior procedure property is present.
            unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) }
        }
    }

    unsafe extern "system" fn enum_thread_window_cb(hwnd: usize, l_param: isize) -> i32 {
        // SAFETY: `l_param` points to stack-allocated `EnumSearchState` owned by `find_window_hwnd`.
        let state = unsafe { &mut *(l_param as *mut EnumSearchState) };
        // SAFETY: Win32 passes a valid thread `HWND` into `EnumThreadWindows` callback.
        let is_top_level = unsafe { GetWindow(hwnd, GW_OWNER) } == 0;
        if !is_top_level {
            return 1;
        }
        let Some(rect) = get_window_rect(hwnd) else {
            return 1;
        };
        if rect.width() < 400 || rect.height() < 300 {
            return 1;
        }
        // SAFETY: `hwnd` was enumerated by Win32 and verified non-null above.
        if unsafe { IsWindowVisible(hwnd) } != 0 {
            state.visible_match = hwnd;
            return 0;
        }
        if state.any_match == 0 {
            state.any_match = hwnd;
        }
        1
    }

    unsafe extern "system" fn enum_title_window_cb(hwnd: usize, l_param: isize) -> i32 {
        // SAFETY: `l_param` points to stack-allocated `EnumTitleState` owned by caller.
        let state = unsafe { &mut *(l_param as *mut EnumTitleState<'_>) };
        let mut buf = [0u16; 128];
        // SAFETY: `hwnd` comes from `EnumThreadWindows` and `buf` is a 128-unit stack buffer.
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len > 0 {
            let title = String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())]);
            if title == state.target_title {
                state.matched = hwnd;
                return 0;
            }
        }
        1
    }

    fn find_thread_window_by_title(title: &str) -> usize {
        let mut state = EnumTitleState {
            target_title: title,
            matched: 0,
        };
        // SAFETY: `state` outlives the synchronous `EnumThreadWindows` call on this thread.
        unsafe {
            let tid = GetCurrentThreadId();
            let _ = EnumThreadWindows(
                tid,
                enum_title_window_cb,
                (&mut state as *mut EnumTitleState<'_>) as isize,
            );
        }
        state.matched
    }

    pub(in crate::gui) fn is_valid_window(hwnd: usize) -> bool {
        if hwnd == 0 {
            return false;
        }
        // SAFETY: `IsWindow` safely validates any pointer-sized HWND integer.
        unsafe { IsWindow(hwnd) != 0 }
    }

    pub(in crate::gui) fn find_window_hwnd() -> usize {
        // SAFETY: `wglGetCurrentDC` and `WindowFromDC` operate on thread-local GL state.
        let dc_hwnd = unsafe {
            let hdc = wglGetCurrentDC();
            if hdc == 0 {
                0
            } else {
                WindowFromDC(hdc)
            }
        };
        if dc_hwnd != 0
            && get_window_rect(dc_hwnd).is_some_and(|r| r.width() >= 400 && r.height() >= 300)
        {
            return dc_hwnd;
        }

        // Prefer exact main window title lookup before falling back to active/size heuristics.
        let by_title = find_thread_window_by_title("ctdozlite");
        if by_title != 0 {
            return by_title;
        }

        // SAFETY: `GetActiveWindow` returns the calling thread's active window or zero.
        let active = unsafe { GetActiveWindow() };
        if active != 0 {
            // SAFETY: `active` is non-zero and owned by the calling thread.
            let is_top_level = unsafe { GetWindow(active, GW_OWNER) } == 0;
            if is_top_level
                && get_window_rect(active).is_some_and(|r| r.width() >= 400 && r.height() >= 300)
            {
                return active;
            }
        }

        let mut state = EnumSearchState {
            visible_match: 0,
            any_match: 0,
        };
        // SAFETY: `state` outlives the synchronous `EnumThreadWindows` call on this thread.
        unsafe {
            let tid = GetCurrentThreadId();
            let _ = EnumThreadWindows(
                tid,
                enum_thread_window_cb,
                (&mut state as *mut EnumSearchState) as isize,
            );
        }
        if state.visible_match != 0 {
            state.visible_match
        } else {
            state.any_match
        }
    }

    /// Strips border/caption bits on secondary frameless popups and issues `SWP_FRAMECHANGED`.
    pub(in crate::gui) fn sync_frameless_style(hwnd: usize) -> bool {
        if !is_valid_window(hwnd) {
            return false;
        }
        // SAFETY: `hwnd` was just verified by `IsWindow` on the GUI thread.
        unsafe {
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if (style & STRIP_STYLE_MASK) == 0 && (ex_style & STRIP_EX_STYLE_MASK) == 0 {
                return false;
            }
            let new_style = strip_style_bits(style) as i32;
            let new_ex_style = strip_ex_style_bits(ex_style) as i32;
            let _ = SetWindowLongW(hwnd, GWL_STYLE, new_style);
            let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex_style);
            let _ = SetWindowPos(
                hwnd,
                0,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            true
        }
    }

    fn sync_main_dwm_frame_style(hwnd: usize, force_dwm_refresh: bool) -> bool {
        if !is_valid_window(hwnd) {
            return false;
        }
        // SAFETY: `hwnd` was verified by `IsWindow` on the GUI thread.
        unsafe {
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let missing_frame_bits = (style & DWM_FRAME_STYLE_MASK) != DWM_FRAME_STYLE_MASK;
            let has_bad_ex = (ex_style & STRIP_EX_STYLE_MASK) != 0;
            if !force_dwm_refresh && !missing_frame_bits && !has_bad_ex {
                return false;
            }
            if missing_frame_bits {
                let _ = SetWindowLongW(hwnd, GWL_STYLE, (style | DWM_FRAME_STYLE_MASK) as i32);
            }
            if has_bad_ex {
                let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, strip_ex_style_bits(ex_style) as i32);
            }
            let margins = DwmMargins {
                cx_left_width: 0,
                cx_right_width: 0,
                cy_top_height: 0,
                cy_bottom_height: 1,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            set_win11_corner_preference(hwnd, IsZoomed(hwnd) != 0);
            let _ = SetWindowPos(
                hwnd,
                0,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            true
        }
    }

    fn attach_subclass(hwnd: usize, keep_dwm_frame: bool) -> (bool, bool) {
        if !is_valid_window(hwnd) {
            return (false, false);
        }
        // SAFETY: `hwnd` is a valid Win32 window created on this GUI thread and property names
        // are static NUL-terminated UTF-16 strings.
        let already_installed = unsafe { GetPropW(hwnd, PROP_ORIG_WNDPROC.as_ptr()) } != 0;
        let mut newly_subclassed = false;
        if keep_dwm_frame {
            // SAFETY: Static property name, `hwnd` validated above.
            let _ = unsafe { SetPropW(hwnd, PROP_KEEP_DWM_FRAME.as_ptr(), 1) };
        }
        if !already_installed {
            let proc_addr = frameless_wnd_proc as *const () as isize;
            // SAFETY: `hwnd` is owned by the current GUI thread and `frameless_wnd_proc` is a valid `extern "system"` WNDPROC.
            let prev = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc_addr) };
            if prev != 0 && prev != proc_addr {
                // SAFETY: Stores `prev` per-HWND so `frameless_wnd_proc` forwards cleanly without global locks.
                if unsafe { SetPropW(hwnd, PROP_ORIG_WNDPROC.as_ptr(), prev as usize) } != 0 {
                    newly_subclassed = true;
                } else {
                    // SAFETY: Failed to record original proc in window properties; restore immediately.
                    let _ = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, prev) };
                }
            }
        }
        let style_changed = if keep_dwm_frame {
            sync_main_dwm_frame_style(hwnd, newly_subclassed)
        } else {
            sync_frameless_style(hwnd)
        };
        (newly_subclassed, style_changed)
    }

    /// Attaches the DWM frameless subclass to the main application window, preserving Windows 11
    /// animations and Snap while eliminating non-client frame insets.
    pub(in crate::gui) fn install_frameless_subclass(hwnd: usize) -> (bool, bool) {
        attach_subclass(hwnd, true)
    }

    /// Protects secondary frameless viewports (such as the corner notification popup) identified by
    /// their exact title on the GUI thread.
    pub(in crate::gui) fn sync_frameless_window_by_title(
        title: &str,
        rounded_corners: bool,
    ) -> bool {
        let matched = find_thread_window_by_title(title);
        if matched == 0 {
            return false;
        }
        let (newly_subclassed, style_changed) = attach_subclass(matched, false);
        if rounded_corners && (newly_subclassed || style_changed) {
            set_win11_corner_preference(matched, false);
        }
        newly_subclassed || style_changed
    }

    pub(in crate::gui) fn is_window_maximized(hwnd: usize) -> bool {
        if !is_valid_window(hwnd) {
            return false;
        }
        // SAFETY: `hwnd` was verified by `IsWindow` on the GUI thread.
        unsafe { IsZoomed(hwnd) != 0 }
    }

    pub(in crate::gui) fn maximize_window(hwnd: usize) {
        if is_valid_window(hwnd) {
            // SAFETY: `hwnd` is a valid HWND owned by this thread; `SW_MAXIMIZE` plays OS animation.
            unsafe {
                let _ = ShowWindow(hwnd, SW_MAXIMIZE);
            }
        }
    }

    pub(in crate::gui) fn restore_window(hwnd: usize) {
        if is_valid_window(hwnd) {
            // SAFETY: `hwnd` is a valid HWND owned by this thread; `SW_RESTORE` plays OS animation.
            unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
        }
    }

    pub(in crate::gui) fn minimize_window(hwnd: usize) {
        if is_valid_window(hwnd) {
            // SAFETY: `hwnd` is a valid HWND owned by this thread; `SW_MINIMIZE` plays OS animation.
            unsafe {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
        }
    }

    pub(in crate::gui) fn get_window_rect(hwnd: usize) -> Option<WinRect> {
        if !is_valid_window(hwnd) {
            return None;
        }
        let mut raw = WinRect::default();
        // SAFETY: `hwnd` is a valid Win32 window and `raw` is a properly aligned output struct.
        let ok = unsafe { GetWindowRect(hwnd, &mut raw) != 0 };
        ok.then_some(raw)
    }

    pub(in crate::gui) fn set_window_rect(hwnd: usize, rect: WinRect, frame_changed: bool) {
        if !is_valid_window(hwnd) {
            return;
        }
        let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
        if frame_changed {
            flags |= SWP_FRAMECHANGED;
        }
        // SAFETY: `hwnd` was verified by `IsWindow` and width/height are clamped positive.
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                0,
                rect.left,
                rect.top,
                rect.width().max(1),
                rect.height().max(1),
                flags,
            );
        }
    }

    pub(in crate::gui) fn get_cursor_pos() -> Option<(i32, i32)> {
        let mut pt = RawPoint { x: 0, y: 0 };
        // SAFETY: `pt` is a stack-allocated Win32 `POINT` initialized to zero.
        let ok = unsafe { GetCursorPos(&mut pt) != 0 };
        ok.then_some((pt.x, pt.y))
    }

    fn get_monitor_work_from_handle(mon: usize) -> Option<WinRect> {
        if mon == 0 {
            return None;
        }
        let mut info = MonitorInfo {
            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: WinRect::default(),
            rc_work: WinRect::default(),
            dw_flags: 0,
        };
        // SAFETY: `mon` is a valid `HMONITOR` handle and `info.cb_size` is set before calling `GetMonitorInfoW`.
        let ok = unsafe { GetMonitorInfoW(mon, &mut info) != 0 };
        (ok && info.rc_work.width() > 0 && info.rc_work.height() > 0).then_some(info.rc_work)
    }

    pub(in crate::gui) fn get_monitor_work_area(hwnd: usize) -> Option<WinRect> {
        if !is_valid_window(hwnd) {
            return None;
        }
        // SAFETY: `MonitorFromWindow` accepts valid `HWND`.
        let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        get_monitor_work_from_handle(mon)
    }

    pub(in crate::gui) fn active_window_work_area() -> Option<WinRect> {
        // SAFETY: `GetActiveWindow` returns the thread's active `HWND` or zero.
        let active = unsafe { GetActiveWindow() };
        if let Some(work) = get_monitor_work_area(active) {
            return Some(work);
        }
        let hwnd = find_window_hwnd();
        if let Some(work) = get_monitor_work_area(hwnd) {
            return Some(work);
        }
        let mut primary_work = WinRect::default();
        // SAFETY: `primary_work` is a stack-allocated `RECT` passed to `SPI_GETWORKAREA`.
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut primary_work as *mut WinRect, 0) != 0
        };
        (ok && primary_work.width() > 0 && primary_work.height() > 0).then_some(primary_work)
    }
}
