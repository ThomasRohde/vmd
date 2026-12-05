//! Native Windows System Tray support for minimizing VMD to the tray on `Esc`.
//!
//! Lazily initialized on first minimize (0 ms cold-start cost) with zero extra crates.
//! - Left-click / double-click tray icon -> restores VMD window to foreground
//! - Right-click tray icon -> native popup menu ("Show VMD" / "Quit VMD")

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::mpsc::{self, Sender};

    const VMD_ICO_BYTES: &[u8] = include_bytes!("../assets/vmd.ico");

    const WM_USER: u32 = 0x0400;
    const WM_TRAYICON: u32 = WM_USER + 1;
    const WM_APP_SHOW_TRAY: u32 = WM_USER + 2;
    const WM_APP_REMOVE_TRAY: u32 = WM_USER + 3;
    const WM_CLOSE: u32 = 0x0010;
    const WM_DESTROY: u32 = 0x0002;
    const WM_COMMAND: u32 = 0x0111;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_CONTEXTMENU: u32 = 0x007B;

    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;

    const NIF_MESSAGE: u32 = 0x0000_0001;
    const NIF_ICON: u32 = 0x0000_0002;
    const NIF_TIP: u32 = 0x0000_0004;
    const NIM_ADD: u32 = 0x0000_0000;
    const NIM_DELETE: u32 = 0x0000_0002;

    const MF_STRING: u32 = 0x0000_0000;
    const MF_SEPARATOR: u32 = 0x0000_0800;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const TPM_BOTTOMALIGN: u32 = 0x0020;

    const ID_TRAY_SHOW: usize = 1001;
    const ID_TRAY_QUIT: usize = 1002;

    const IDI_APPLICATION: *const u16 = 32512 as *const u16;

    type Hwnd = *mut c_void;
    type Hinstance = *mut c_void;
    type Hicon = *mut c_void;
    type Hmenu = *mut c_void;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: Point,
        lprivate: u32,
    }

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: Hinstance,
        h_icon: Hicon,
        h_cursor: *mut c_void,
        hbr_background: *mut c_void,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    struct NotifyIconDataW {
        cb_size: u32,
        h_wnd: Hwnd,
        u_id: u32,
        u_flags: u32,
        u_callback_message: u32,
        h_icon: Hicon,
        sz_tip: [u16; 128],
        dw_state: u32,
        dw_state_mask: u32,
        sz_info: [u16; 256],
        u_timeout_or_version: u32,
        sz_info_title: [u16; 64],
        dw_info_flags: u32,
        guid_item: [u8; 16],
        h_balloon_icon: Hicon,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> Hinstance;
        fn GetCurrentProcessId() -> u32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassW(lp_wnd_class: *const WndClassW) -> u16;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            h_wnd_parent: Hwnd,
            h_menu: Hmenu,
            h_instance: Hinstance,
            lp_param: *mut c_void,
        ) -> Hwnd;
        fn DefWindowProcW(h_wnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn GetMessageW(
            lp_msg: *mut Msg,
            h_wnd: Hwnd,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
        ) -> i32;
        fn TranslateMessage(lp_msg: *const Msg) -> i32;
        fn DispatchMessageW(lp_msg: *const Msg) -> isize;
        fn PostMessageW(h_wnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
        fn ShowWindow(h_wnd: Hwnd, n_cmd_show: i32) -> i32;
        fn SetForegroundWindow(h_wnd: Hwnd) -> i32;
        fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
        fn IsIconic(h_wnd: Hwnd) -> i32;
        fn SetWindowPos(
            h_wnd: Hwnd,
            h_wnd_insert_after: Hwnd,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
        fn GetForegroundWindow() -> Hwnd;
        fn GetActiveWindow() -> Hwnd;
        fn IsWindow(h_wnd: Hwnd) -> i32;
        fn IsWindowVisible(h_wnd: Hwnd) -> i32;
        fn GetWindowThreadProcessId(h_wnd: Hwnd, lpdw_process_id: *mut u32) -> u32;
        fn EnumWindows(
            lp_enum_func: unsafe extern "system" fn(Hwnd, isize) -> i32,
            lparam: isize,
        ) -> i32;
        fn CreatePopupMenu() -> Hmenu;
        fn AppendMenuW(
            h_menu: Hmenu,
            u_flags: u32,
            u_id_new_item: usize,
            lp_new_item: *const u16,
        ) -> i32;
        fn SetMenuDefaultItem(h_menu: Hmenu, u_item: u32, f_by_pos: u32) -> i32;
        fn TrackPopupMenu(
            h_menu: Hmenu,
            u_flags: u32,
            x: i32,
            y: i32,
            n_reserved: i32,
            h_wnd: Hwnd,
            prc_rect: *const c_void,
        ) -> i32;
        fn DestroyMenu(h_menu: Hmenu) -> i32;
        fn GetCursorPos(lp_point: *mut Point) -> i32;
        fn LoadIconW(h_instance: Hinstance, lp_icon_name: *const u16) -> Hicon;
        fn CreateIconFromResourceEx(
            presbits: *const u8,
            dw_res_size: u32,
            f_icon: i32,
            dw_ver: u32,
            cx_desired: i32,
            cy_desired: i32,
            flags: u32,
        ) -> Hicon;
        fn GetSystemMetrics(n_index: i32) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconW(dw_message: u32, lp_data: *mut NotifyIconDataW) -> i32;
    }

    static TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
    static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
    static TRAY_ICON: AtomicIsize = AtomicIsize::new(0);

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Loads the crisp embedded VMD icon from `assets/vmd.ico` (preferring the 32x32 entry).
    unsafe fn load_vmd_hicon() -> Hicon {
        let desired = unsafe { GetSystemMetrics(49) }.max(16); // SM_CXSMICON
        if VMD_ICO_BYTES.len() >= 22 {
            let count = u16::from_le_bytes([VMD_ICO_BYTES[4], VMD_ICO_BYTES[5]]) as usize;
            let mut best: Option<(i32, usize, usize)> = None;
            for i in 0..count {
                let entry_off = 6 + i * 16;
                if entry_off + 16 > VMD_ICO_BYTES.len() {
                    break;
                }
                let raw_w = VMD_ICO_BYTES[entry_off];
                let w = if raw_w == 0 { 256 } else { raw_w as i32 };
                let bytes_len = u32::from_le_bytes([
                    VMD_ICO_BYTES[entry_off + 8],
                    VMD_ICO_BYTES[entry_off + 9],
                    VMD_ICO_BYTES[entry_off + 10],
                    VMD_ICO_BYTES[entry_off + 11],
                ]) as usize;
                let data_off = u32::from_le_bytes([
                    VMD_ICO_BYTES[entry_off + 12],
                    VMD_ICO_BYTES[entry_off + 13],
                    VMD_ICO_BYTES[entry_off + 14],
                    VMD_ICO_BYTES[entry_off + 15],
                ]) as usize;
                if data_off + bytes_len <= VMD_ICO_BYTES.len() {
                    let diff = (w - desired).abs();
                    if best.is_none_or(|(best_diff, _, _)| diff < best_diff) {
                        best = Some((diff, data_off, bytes_len));
                    }
                }
            }
            if let Some((_, off, len)) = best {
                let icon = unsafe {
                    CreateIconFromResourceEx(
                        VMD_ICO_BYTES.as_ptr().add(off),
                        len as u32,
                        1,
                        0x0003_0000,
                        desired,
                        desired,
                        0,
                    )
                };
                if !icon.is_null() {
                    return icon;
                }
            }
        }
        unsafe { LoadIconW(null_mut(), IDI_APPLICATION) }
    }

    unsafe fn make_nid(tray_hwnd: Hwnd, icon: Hicon) -> NotifyIconDataW {
        let mut tip = [0u16; 128];
        for (i, ch) in "VMD — Click to restore".encode_utf16().take(127).enumerate() {
            tip[i] = ch;
        }
        NotifyIconDataW {
            cb_size: std::mem::size_of::<NotifyIconDataW>() as u32,
            h_wnd: tray_hwnd,
            u_id: 1,
            u_flags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            u_callback_message: WM_TRAYICON,
            h_icon: icon,
            sz_tip: tip,
            dw_state: 0,
            dw_state_mask: 0,
            sz_info: [0; 256],
            u_timeout_or_version: 0,
            sz_info_title: [0; 64],
            dw_info_flags: 0,
            guid_item: [0; 16],
            h_balloon_icon: null_mut(),
        }
    }

    unsafe fn restore_main_window(tray_hwnd: Hwnd) {
        let target = TARGET_HWND.load(Ordering::SeqCst) as Hwnd;
        if !target.is_null() && unsafe { IsWindow(target) } != 0 {
            unsafe {
                ShowWindow(target, SW_SHOW);
                ShowWindow(target, SW_RESTORE);
                SetForegroundWindow(target);
            }
        }
        let icon = TRAY_ICON.load(Ordering::SeqCst) as Hicon;
        let mut nid = unsafe { make_nid(tray_hwnd, icon) };
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &mut nid);
        }
    }

    unsafe fn show_context_menu(tray_hwnd: Hwnd) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            let show_label = wide("Show VMD");
            let quit_label = wide("Quit VMD");
            AppendMenuW(menu, MF_STRING, ID_TRAY_SHOW, show_label.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, ID_TRAY_QUIT, quit_label.as_ptr());
            SetMenuDefaultItem(menu, ID_TRAY_SHOW as u32, 0);

            let mut pt = Point { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(tray_hwnd);
            TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                0,
                tray_hwnd,
                null(),
            );
            PostMessageW(tray_hwnd, 0, 0, 0);
            DestroyMenu(menu);
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: Hwnd,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        match msg {
            WM_APP_SHOW_TRAY => {
                let icon = TRAY_ICON.load(Ordering::SeqCst) as Hicon;
                let mut nid = unsafe { make_nid(hwnd, icon) };
                unsafe {
                    Shell_NotifyIconW(NIM_ADD, &mut nid);
                }
                0
            }
            WM_APP_REMOVE_TRAY => {
                let icon = TRAY_ICON.load(Ordering::SeqCst) as Hicon;
                let mut nid = unsafe { make_nid(hwnd, icon) };
                unsafe {
                    Shell_NotifyIconW(NIM_DELETE, &mut nid);
                }
                0
            }
            WM_TRAYICON => {
                let event = (lparam & 0xFFFF) as u32;
                match event {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => unsafe {
                        restore_main_window(hwnd);
                    },
                    WM_RBUTTONUP | WM_CONTEXTMENU => unsafe {
                        show_context_menu(hwnd);
                    },
                    _ => {}
                }
                0
            }
            WM_COMMAND => {
                let cmd_id = wparam & 0xFFFF;
                match cmd_id {
                    ID_TRAY_SHOW => unsafe {
                        restore_main_window(hwnd);
                    },
                    ID_TRAY_QUIT => {
                        let icon = TRAY_ICON.load(Ordering::SeqCst) as Hicon;
                        let mut nid = unsafe { make_nid(hwnd, icon) };
                        unsafe {
                            Shell_NotifyIconW(NIM_DELETE, &mut nid);
                        }
                        let target = TARGET_HWND.load(Ordering::SeqCst) as Hwnd;
                        if !target.is_null() && unsafe { IsWindow(target) } != 0 {
                            unsafe {
                                ShowWindow(target, SW_SHOW);
                                PostMessageW(target, WM_CLOSE, 0, 0);
                            }
                        } else {
                            std::process::exit(0);
                        }
                    }
                    _ => {}
                }
                0
            }
            WM_DESTROY => {
                let icon = TRAY_ICON.load(Ordering::SeqCst) as Hicon;
                let mut nid = unsafe { make_nid(hwnd, icon) };
                unsafe {
                    Shell_NotifyIconW(NIM_DELETE, &mut nid);
                }
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn ensure_tray_thread() -> Hwnd {
        static INIT: OnceLock<isize> = OnceLock::new();
        *INIT.get_or_init(|| {
            let (tx, rx): (Sender<isize>, _) = mpsc::channel();
            std::thread::Builder::new()
                .name("vmd-tray".to_string())
                .spawn(move || unsafe {
                    let hinstance = GetModuleHandleW(null());
                    let class_name = wide("VmdTrayWindowClass");
                    let wc = WndClassW {
                        style: 0,
                        lpfn_wnd_proc: Some(tray_wnd_proc),
                        cb_cls_extra: 0,
                        cb_wnd_extra: 0,
                        h_instance: hinstance,
                        h_icon: null_mut(),
                        h_cursor: null_mut(),
                        hbr_background: null_mut(),
                        lpsz_menu_name: null(),
                        lpsz_class_name: class_name.as_ptr(),
                    };
                    RegisterClassW(&wc);

                    let icon = load_vmd_hicon();
                    TRAY_ICON.store(icon as isize, Ordering::SeqCst);

                    let title = wide("VMD Tray");
                    let hwnd = CreateWindowExW(
                        0,
                        class_name.as_ptr(),
                        title.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        null_mut(),
                        null_mut(),
                        hinstance,
                        null_mut(),
                    );
                    TRAY_HWND.store(hwnd as isize, Ordering::SeqCst);
                    let _ = tx.send(hwnd as isize);

                    let mut msg = std::mem::zeroed::<Msg>();
                    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                })
                .ok();
            rx.recv().unwrap_or(0)
        }) as Hwnd
    }

    unsafe extern "system" fn find_own_window_proc(hwnd: Hwnd, lparam: isize) -> i32 {
        unsafe {
            let tray_hwnd = TRAY_HWND.load(Ordering::SeqCst) as Hwnd;
            if hwnd == tray_hwnd || IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == GetCurrentProcessId() {
                let slot = &mut *(lparam as *mut Hwnd);
                *slot = hwnd;
                return 0; // stop enumeration
            }
            1
        }
    }

    unsafe fn find_main_window() -> Hwnd {
        unsafe {
            let my_pid = GetCurrentProcessId();
            for candidate in [GetActiveWindow(), GetForegroundWindow()] {
                if !candidate.is_null() {
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(candidate, &mut pid);
                    if pid == my_pid && candidate != (TRAY_HWND.load(Ordering::SeqCst) as Hwnd) {
                        return candidate;
                    }
                }
            }
            let cached = TARGET_HWND.load(Ordering::SeqCst) as Hwnd;
            if !cached.is_null() && IsWindow(cached) != 0 {
                return cached;
            }
            let mut found: Hwnd = null_mut();
            EnumWindows(find_own_window_proc, &mut found as *mut Hwnd as isize);
            found
        }
    }

    /// Hides the VMD window into the Windows System Tray.
    /// Returns `true` if the window was successfully minimized to the tray.
    pub fn minimize_to_tray() -> bool {
        let tray_hwnd = ensure_tray_thread();
        if tray_hwnd.is_null() {
            return false;
        }
        let main_hwnd = unsafe { find_main_window() };
        if main_hwnd.is_null() {
            return false;
        }
        TARGET_HWND.store(main_hwnd as isize, Ordering::SeqCst);
        unsafe {
            PostMessageW(tray_hwnd, WM_APP_SHOW_TRAY, 0, 0);
            ShowWindow(main_hwnd, SW_HIDE);
        }
        true
    }

    /// Removes the tray icon cleanly on application shutdown.
    pub fn cleanup_tray() {
        let tray_hwnd = TRAY_HWND.load(Ordering::SeqCst) as Hwnd;
        if !tray_hwnd.is_null() {
            unsafe {
                PostMessageW(tray_hwnd, WM_APP_REMOVE_TRAY, 0, 0);
            }
        }
    }

    /// Restores the VMD window if hidden in the tray or minimized, and optionally brings it to foreground.
    pub fn restore_or_focus_window(focus: bool) -> bool {
        let hwnd = unsafe { find_main_window() };
        if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
            return false;
        }
        TARGET_HWND.store(hwnd as isize, Ordering::SeqCst);
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                ShowWindow(hwnd, SW_SHOW);
            }
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            if focus {
                SetForegroundWindow(hwnd);
            }
        }
        cleanup_tray();
        true
    }

    /// Toggles native Win32 Always-on-Top (`HWND_TOPMOST` / `HWND_NOTOPMOST`) for sidecar pinning.
    pub fn set_always_on_top(enabled: bool) -> bool {
        const HWND_TOPMOST: isize = -1;
        const HWND_NOTOPMOST: isize = -2;
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOMOVE: u32 = 0x0002;
        const SWP_NOACTIVATE: u32 = 0x0010;

        let hwnd = unsafe { find_main_window() };
        if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
            return false;
        }
        TARGET_HWND.store(hwnd as isize, Ordering::SeqCst);
        let insert_after = if enabled {
            HWND_TOPMOST as Hwnd
        } else {
            HWND_NOTOPMOST as Hwnd
        };
        unsafe {
            SetWindowPos(
                hwnd,
                insert_after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            ) != 0
        }
    }

    /// Grants foreground activation permission to a running VMD instance before sending an IPC command.
    pub fn allow_foreground_process(pid: u32) {
        unsafe {
            let _ = AllowSetForegroundWindow(pid);
        }
    }
}

#[cfg(windows)]
pub use win::{
    allow_foreground_process, cleanup_tray, minimize_to_tray, restore_or_focus_window,
    set_always_on_top,
};

#[cfg(not(windows))]
pub fn minimize_to_tray() -> bool {
    false
}

#[cfg(not(windows))]
pub fn cleanup_tray() {}

#[cfg(not(windows))]
pub fn restore_or_focus_window(_focus: bool) -> bool {
    false
}

#[cfg(not(windows))]
pub fn set_always_on_top(_enabled: bool) -> bool {
    false
}

#[cfg(not(windows))]
pub fn allow_foreground_process(_pid: u32) {}
