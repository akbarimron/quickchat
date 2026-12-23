//! Native Windows desktop integrations:
//! - Single-instance mutex & restore broadcast
//! - Seamless Windows 11 DWM titlebar theming matching the active light/dark surface
//! - System tray icon & native popup menu with live RAM readout and "Free RAM Now"
//! - Process-tree working set measurement & trimming (`K32GetProcessMemoryInfo` / `K32EmptyWorkingSet`)
//! - Direct `ICoreWebView2` hooks: custom offline screen, clean context menu, and `CapturePreview` export.

#![cfg(target_os = "windows")]

use crate::icon;
use std::collections::HashSet;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2_11, COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
    COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED,
};
use webview2_com::{
    CapturePreviewCompletedHandler, ContextMenuRequestedEventHandler,
    NavigationCompletedEventHandler,
};
use windows::core::{Interface, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, COLORREF, ERROR_ALREADY_EXISTS, HANDLE, HGLOBAL, HWND, LPARAM,
    LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONULL,
};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::ProcessStatus::{
    K32EmptyWorkingSet, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SET_QUOTA,
};
use windows::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass, Shell_NotifyIconW, NIF_ICON,
    NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, DestroyIcon,
    DestroyMenu, FlashWindowEx, GetCursorPos, PostMessageW, RegisterWindowMessageW,
    SetForegroundWindow, SetMenuDefaultItem, ShowWindow, TrackPopupMenu, ASFW_ANY, FLASHWINFO,
    FLASHW_TIMERNOFG, FLASHW_TRAY, HICON, HWND_BROADCAST, LR_DEFAULTCOLOR, MF_CHECKED,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, SW_RESTORE, SW_SHOW, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_NONOTIFY, TPM_RETURNCMD, WM_APP, WM_CONTEXTMENU, WM_LBUTTONDBLCLK, WM_LBUTTONUP,
    WM_RBUTTONUP,
};
use winit::event_loop::EventLoopProxy;

const WM_TRAY_CALLBACK: u32 = WM_APP + 101;
const SUBCLASS_ID: usize = 0x5143_0001; // Distinct from wry's subclass id
const TRAY_UID: u32 = 1;

const CMD_OPEN: u32 = 1001;
const CMD_RELOAD: u32 = 1002;
const CMD_FREE_MEMORY: u32 = 1003;
const CMD_ZOOM_IN: u32 = 1004;
const CMD_ZOOM_OUT: u32 = 1005;
const CMD_ZOOM_RESET: u32 = 1006;
const CMD_TOGGLE_TRAY_CLOSE: u32 = 1007;
const CMD_QUIT: u32 = 1008;

#[derive(Debug, Clone)]
pub enum UserEvent {
    RestoreWindow,
    Reload,
    TrimMemoryNow,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleMinimizeToTray,
    ToggleFullscreen,
    Quit,
    SurfaceChanged { r: u8, g: u8, b: u8, dark: bool },
    PageReady,
    TitleChanged(String),
    NavigationFailed,
    ScreenshotDone(Option<String>),
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn restore_window_message_id() -> u32 {
    let name = wide("QuickChat_RestoreWindow_v1");
    // SAFETY: `name` is a NUL-terminated UTF-16 string valid for the call duration.
    unsafe { RegisterWindowMessageW(PCWSTR(name.as_ptr())) }
}

pub struct SingleInstanceGuard {
    handle: HANDLE,
}

impl SingleInstanceGuard {
    /// Acquires the single-instance mutex. Returns `None` if another instance is
    /// already running (after signalling it to restore and focus its window).
    pub fn acquire() -> Option<Self> {
        let name = wide("Local\\QuickChat_SingleInstance_Mutex_v1");
        // SAFETY: `name` is NUL-terminated UTF-16; handle is closed cleanly on error or Drop.
        unsafe {
            let handle = CreateMutexW(None, false, PCWSTR(name.as_ptr())).ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let msg = restore_window_message_id();
                if msg != 0 {
                    let _ = PostMessageW(Some(HWND_BROADCAST), msg, WPARAM(0), LPARAM(0));
                }
                return None;
            }
            Some(Self { handle })
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        // SAFETY: `self.handle` was created by `CreateMutexW` and is uniquely owned by `self`.
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

fn colorref(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

/// Syncs Windows 11 titlebar background & caption button theme to match the exact RGB
/// of the active WhatsApp Web top surface (login cream #FCF5EB, light #F0F2F5, dark #161717).
pub fn apply_titlebar_rgb(hwnd_raw: isize, r: u8, g: u8, b: u8, dark: bool) {
    let hwnd = HWND(hwnd_raw as *mut _);
    let caption = colorref(r, g, b);
    let text = if dark {
        colorref(0xFA, 0xFA, 0xFA)
    } else {
        colorref(0x11, 0x1B, 0x21)
    };
    let dark_val = BOOL::from(dark);
    // SAFETY: `hwnd` is our active top-level window handle and each attribute pointer points
    // to a stack local with exact matching byte size for the call duration.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_val as *const BOOL).cast(),
            std::mem::size_of::<BOOL>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            (&caption as *const COLORREF).cast(),
            std::mem::size_of::<COLORREF>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR,
            (&text as *const COLORREF).cast(),
            std::mem::size_of::<COLORREF>() as u32,
        );
    }
}

/// Checks that a restored window rect overlaps an active display monitor (`EnsureIsVisible`).
pub fn is_rect_visible_on_monitor(x: i32, y: i32, w: i32, h: i32) -> bool {
    let rect = RECT {
        left: x,
        top: y,
        right: x + w.max(100),
        bottom: y + h.max(100),
    };
    // SAFETY: `rect` and `info` are valid stack structs with `cbSize` initialized.
    unsafe {
        let mon = MonitorFromRect(&rect, MONITOR_DEFAULTTONULL);
        if mon.is_invalid() {
            return false;
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut info).as_bool() {
            let work = info.rcWork;
            let inter_w = rect.right.min(work.right) - rect.left.max(work.left);
            let inter_h = rect.bottom.min(work.bottom) - rect.top.max(work.top);
            inter_w >= 200 && inter_h >= 120
        } else {
            false
        }
    }
}

/// Brings a hidden/minimized window cleanly back into focus.
pub fn restore_and_focus_hwnd(hwnd_raw: isize) {
    let hwnd = HWND(hwnd_raw as *mut _);
    // SAFETY: `hwnd` is our own live window handle.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Gently highlights the taskbar button when a message arrives while QuickChat is unfocused.
pub fn flash_taskbar(hwnd_raw: isize) {
    let hwnd = HWND(hwnd_raw as *mut _);
    let info = FLASHWINFO {
        cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
        hwnd,
        dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
        uCount: 3,
        dwTimeout: 0,
    };
    // SAFETY: `info` has valid `cbSize` and points to our live window handle.
    unsafe {
        let _ = FlashWindowEx(&info);
    }
}

/// Collects PIDs belonging strictly to this QuickChat instance and its owned WebView2 child tree.
fn collect_owned_process_tree(browser_pid: Option<u32>) -> Vec<u32> {
    // SAFETY: `GetCurrentProcessId` is always safe and side-effect free.
    let self_pid = unsafe { GetCurrentProcessId() };
    let mut edges: Vec<(u32, u32)> = Vec::new();

    // SAFETY: Snapshot handle is checked and closed before returning; `entry.dwSize` is set.
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut entry).is_ok() {
                loop {
                    edges.push((entry.th32ProcessID, entry.th32ParentProcessID));
                    if Process32NextW(snap, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }

    let mut owned = HashSet::new();
    owned.insert(self_pid);
    if let Some(bpid) = browser_pid {
        if bpid != 0 {
            owned.insert(bpid);
        }
    }

    // BFS transitive closure over child PIDs (depth <= 4 for QuickChat -> WebView2 Manager -> Renderers)
    for _ in 0..4 {
        let mut added = false;
        for &(pid, ppid) in &edges {
            if owned.contains(&ppid) && owned.insert(pid) {
                added = true;
            }
        }
        if !added {
            break;
        }
    }

    owned.into_iter().collect()
}

/// Returns total Working Set RAM (in MiB) across QuickChat and its owned WebView2 processes.
pub fn measure_owned_working_set_mb(browser_pid: Option<u32>) -> u64 {
    let pids = collect_owned_process_tree(browser_pid);
    let mut total_bytes: u64 = 0;

    for pid in pids {
        // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` only reads counters,
        // and the returned handle is always closed immediately.
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut pmc = PROCESS_MEMORY_COUNTERS {
                    cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                    ..Default::default()
                };
                if K32GetProcessMemoryInfo(h, &mut pmc, pmc.cb).as_bool() {
                    total_bytes = total_bytes.saturating_add(pmc.WorkingSetSize as u64);
                }
                let _ = CloseHandle(h);
            }
        }
    }

    total_bytes / (1024 * 1024)
}

/// Releases unused working-set pages back to Windows across QuickChat and its owned WebView2 tree.
/// Returns `(before_mb, after_mb)`.
pub fn trim_owned_working_set(browser_pid: Option<u32>) -> (u64, u64) {
    let before = measure_owned_working_set_mb(browser_pid);
    let pids = collect_owned_process_tree(browser_pid);

    for pid in pids {
        // SAFETY: Only trims processes in our own child tree using `PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION`;
        // every handle is closed immediately after `K32EmptyWorkingSet`.
        unsafe {
            if let Ok(h) = OpenProcess(
                PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                pid,
            ) {
                let _ = K32EmptyWorkingSet(h);
                let _ = CloseHandle(h);
            }
        }
    }

    let after = measure_owned_working_set_mb(browser_pid);
    (before, after)
}

/// Queries the WebView2 browser manager PID so memory monitoring/trimming targets only our WebView2.
pub fn webview_browser_pid(webview: &ICoreWebView2) -> Option<u32> {
    let mut pid: u32 = 0;
    // SAFETY: `webview` is a valid COM interface pointer and `pid` is a valid stack out-param.
    unsafe {
        webview.BrowserProcessId(&mut pid).ok()?;
    }
    (pid != 0).then_some(pid)
}

/// Builds a crisp Win32 `HICON` from a 32x32 procedural PNG.
fn create_hicon(unread_badge: bool) -> Option<HICON> {
    let rgba = icon::render_icon_rgba(32, unread_badge);
    let img = image::RgbaImage::from_raw(32, 32, rgba)?;
    let mut png = Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png).ok()?;
    let bytes = png.into_inner();
    // SAFETY: `bytes` is a valid encoded PNG slice; returned HICON is owned and freed on Drop.
    unsafe { CreateIconFromResourceEx(&bytes, true, 0x00030000, 32, 32, LR_DEFAULTCOLOR).ok() }
}

struct SubclassState {
    proxy: EventLoopProxy<UserEvent>,
    restore_msg: u32,
    minimize_to_tray: Arc<AtomicBool>,
}

pub struct TrayManager {
    hwnd: HWND,
    normal_icon: HICON,
    unread_icon: HICON,
    minimize_to_tray: Arc<AtomicBool>,
    state_ptr: *mut SubclassState,
    installed: bool,
}

impl TrayManager {
    pub fn new(
        hwnd_raw: isize,
        proxy: EventLoopProxy<UserEvent>,
        initial_minimize_to_tray: bool,
    ) -> Option<Self> {
        let hwnd = HWND(hwnd_raw as *mut _);
        let normal_icon = create_hicon(false)?;
        let unread_icon = create_hicon(true).unwrap_or(normal_icon);
        let minimize_to_tray = Arc::new(AtomicBool::new(initial_minimize_to_tray));
        let state = Box::new(SubclassState {
            proxy,
            restore_msg: restore_window_message_id(),
            minimize_to_tray: minimize_to_tray.clone(),
        });
        let state_ptr = Box::into_raw(state);

        // SAFETY: `state_ptr` stays valid until `Drop`, which removes the subclass before freeing it.
        unsafe {
            let _ = SetWindowSubclass(
                hwnd,
                Some(tray_subclass_proc),
                SUBCLASS_ID,
                state_ptr as usize,
            );
        }

        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_UID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY_CALLBACK,
            hIcon: normal_icon,
            ..Default::default()
        };
        write_tip(&mut nid.szTip, "QuickChat");

        // SAFETY: `nid` has valid `cbSize`, live `hwnd`, and owned `normal_icon`.
        let installed = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
        Some(Self {
            hwnd,
            normal_icon,
            unread_icon,
            minimize_to_tray,
            state_ptr,
            installed,
        })
    }

    pub fn set_minimize_to_tray(&self, enabled: bool) {
        self.minimize_to_tray.store(enabled, Ordering::Relaxed);
    }

    pub fn update_status(&self, unread: usize, ram_mb: Option<u64>) {
        if !self.installed {
            return;
        }
        let ram_suffix = ram_mb.map(|m| format!(" ({} MB)", m)).unwrap_or_default();
        let tip = if unread == 0 {
            format!("QuickChat{}", ram_suffix)
        } else if unread == 1 {
            format!("QuickChat — 1 unread{}", ram_suffix)
        } else {
            format!("QuickChat — {} unread{}", unread, ram_suffix)
        };
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_UID,
            uFlags: NIF_ICON | NIF_TIP,
            hIcon: if unread > 0 {
                self.unread_icon
            } else {
                self.normal_icon
            },
            ..Default::default()
        };
        write_tip(&mut nid.szTip, &tip);
        // SAFETY: `nid` references our registered tray icon and valid owned HICONs.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }
}

impl Drop for TrayManager {
    fn drop(&mut self) {
        // SAFETY: Removes tray icon and window subclass before reclaiming `state_ptr` and HICONs.
        unsafe {
            if self.installed {
                let nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: self.hwnd,
                    uID: TRAY_UID,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            let _ = RemoveWindowSubclass(self.hwnd, Some(tray_subclass_proc), SUBCLASS_ID);
            if !self.state_ptr.is_null() {
                drop(Box::from_raw(self.state_ptr));
                self.state_ptr = std::ptr::null_mut();
            }
            if self.unread_icon != self.normal_icon {
                let _ = DestroyIcon(self.unread_icon);
            }
            let _ = DestroyIcon(self.normal_icon);
        }
    }
}

fn write_tip(dest: &mut [u16; 128], text: &str) {
    dest.fill(0);
    for (i, u) in text.encode_utf16().take(127).enumerate() {
        dest[i] = u;
    }
}

unsafe extern "system" fn tray_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid: usize,
    ref_data: usize,
) -> LRESULT {
    if ref_data != 0 {
        // SAFETY: `ref_data` points to `SubclassState` allocated in `TrayManager::new`
        // and remains alive until `RemoveWindowSubclass` runs in `TrayManager::drop`.
        let st = unsafe { &*(ref_data as *const SubclassState) };
        if st.restore_msg != 0 && msg == st.restore_msg {
            let _ = st.proxy.send_event(UserEvent::RestoreWindow);
            return LRESULT(0);
        }
        if msg == WM_TRAY_CALLBACK {
            let ev = (lparam.0 & 0xFFFF) as u32;
            match ev {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    let _ = st.proxy.send_event(UserEvent::RestoreWindow);
                    return LRESULT(0);
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    // SAFETY: Called on the UI thread with a live `hwnd` and valid `st`.
                    unsafe { show_tray_menu(hwnd, st) };
                    return LRESULT(0);
                }
                _ => {}
            }
        }
    }
    // SAFETY: Standard Win32 subclass forwarding.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

unsafe fn show_tray_menu(hwnd: HWND, st: &SubclassState) {
    // SAFETY: All menu handles are created and destroyed within this function on the UI thread.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let add =
            |id: u32,
             label: &str,
             flags: windows::Win32::UI::WindowsAndMessaging::MENU_ITEM_FLAGS| {
                let w = wide(label);
                let _ = AppendMenuW(menu, flags, id as usize, PCWSTR(w.as_ptr()));
            };

        add(CMD_OPEN, "Open QuickChat", MF_STRING);
        let _ = SetMenuDefaultItem(menu, CMD_OPEN, 0);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        add(CMD_FREE_MEMORY, "Free RAM Now\tCtrl+Shift+M", MF_STRING);
        add(CMD_RELOAD, "Reload WhatsApp\tCtrl+R", MF_STRING);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        add(CMD_ZOOM_IN, "Zoom In\tCtrl++", MF_STRING);
        add(CMD_ZOOM_OUT, "Zoom Out\tCtrl+-", MF_STRING);
        add(CMD_ZOOM_RESET, "Reset Zoom (100%)\tCtrl+0", MF_STRING);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let tray_flag = if st.minimize_to_tray.load(Ordering::Relaxed) {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING | MF_UNCHECKED
        };
        add(
            CMD_TOGGLE_TRAY_CLOSE,
            "Minimize to tray on close",
            tray_flag,
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        add(CMD_QUIT, "Quit QuickChat\tCtrl+Q", MF_STRING);

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            Some(0),
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);

        let event = match cmd.0 as u32 {
            CMD_OPEN => Some(UserEvent::RestoreWindow),
            CMD_FREE_MEMORY => Some(UserEvent::TrimMemoryNow),
            CMD_RELOAD => Some(UserEvent::Reload),
            CMD_ZOOM_IN => Some(UserEvent::ZoomIn),
            CMD_ZOOM_OUT => Some(UserEvent::ZoomOut),
            CMD_ZOOM_RESET => Some(UserEvent::ZoomReset),
            CMD_TOGGLE_TRAY_CLOSE => Some(UserEvent::ToggleMinimizeToTray),
            CMD_QUIT => Some(UserEvent::Quit),
            _ => None,
        };
        if let Some(ev) = event {
            let _ = st.proxy.send_event(ev);
        }
    }
}

/// Applies native desktop WebView2 preferences:
/// - Disables Chromium's built-in error page so QuickChat's offline reconnect view renders instead.
/// - Strips browser-only right-click menu entries (Back, Forward, Print, Save As, Web Capture, etc.).
/// - Detects navigation failures to display the offline reconnect screen.
pub fn configure_native_webview2(webview: &ICoreWebView2, proxy: EventLoopProxy<UserEvent>) {
    // SAFETY: `webview` is a live `ICoreWebView2` COM object created on the current STA UI thread.
    unsafe {
        if let Ok(settings) = webview.Settings() {
            let _ = settings.SetIsBuiltInErrorPageEnabled(false);
            let _ = settings.SetIsStatusBarEnabled(false);
        }

        let nav_proxy = proxy.clone();
        let mut nav_token = 0i64;
        let _ = webview.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut ok = BOOL::from(true);
                let _ = args.IsSuccess(&mut ok);
                if !ok.as_bool() {
                    let mut status = COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED;
                    let _ = args.WebErrorStatus(&mut status);
                    if status != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                        let _ = nav_proxy.send_event(UserEvent::NavigationFailed);
                    }
                }
                Ok(())
            })),
            &mut nav_token,
        );

        if let Ok(wv11) = webview.cast::<ICoreWebView2_11>() {
            let mut ctx_token = 0i64;
            let _ = wv11.add_ContextMenuRequested(
                &ContextMenuRequestedEventHandler::create(Box::new(|_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let Ok(items) = args.MenuItems() else {
                        return Ok(());
                    };
                    let mut count = 0u32;
                    if items.Count(&mut count).is_err() {
                        return Ok(());
                    }
                    let mut i = count;
                    while i > 0 {
                        i -= 1;
                        if let Ok(item) = items.GetValueAtIndex(i) {
                            let mut name_ptr = PWSTR::null();
                            if item.Name(&mut name_ptr).is_ok() && !name_ptr.is_null() {
                                let name = name_ptr.to_string().unwrap_or_default();
                                windows::Win32::System::Com::CoTaskMemFree(Some(
                                    name_ptr.0 as *const _,
                                ));
                                let drop_item = matches!(
                                    name.as_str(),
                                    "back"
                                        | "forward"
                                        | "reload"
                                        | "saveAs"
                                        | "print"
                                        | "webCapture"
                                        | "share"
                                        | "copyLinkToHighlight"
                                        | "createQrCode"
                                        | "openLinkInNewWindow"
                                        | "other"
                                ) || (!cfg!(debug_assertions)
                                    && name == "inspectElement");
                                if drop_item {
                                    let _ = items.RemoveValueAtIndex(i);
                                }
                            }
                        }
                    }
                    Ok(())
                })),
                &mut ctx_token,
            );
        }
    }
}

/// Captures the live rendered WebView2 surface as a crisp PNG directly from the Chromium compositor.
pub fn capture_webview_png(
    webview: &ICoreWebView2,
    out_path: PathBuf,
    proxy: EventLoopProxy<UserEvent>,
) {
    // SAFETY: `stream` is COM-managed via `CreateStreamOnHGlobal(..., true)`; global memory is
    // locked only for the slice copy and unlocked immediately before writing the file.
    unsafe {
        let Ok(stream) = CreateStreamOnHGlobal(HGLOBAL::default(), true) else {
            let _ = proxy.send_event(UserEvent::ScreenshotDone(Some(
                "CreateStreamOnHGlobal failed".into(),
            )));
            return;
        };
        let stream_clone = stream.clone();
        let proxy_cb = proxy.clone();
        let handler = CapturePreviewCompletedHandler::create(Box::new(move |hr| {
            let result = (|| -> Result<(), String> {
                if hr.is_err() {
                    return Err(format!("CapturePreview failed: {:?}", hr));
                }
                let hglobal = GetHGlobalFromStream(&stream_clone).map_err(|e| e.to_string())?;
                let size = GlobalSize(hglobal);
                let ptr = GlobalLock(hglobal);
                if ptr.is_null() || size == 0 {
                    return Err("Empty CapturePreview PNG buffer".into());
                }
                let bytes = std::slice::from_raw_parts(ptr as *const u8, size).to_vec();
                let _ = GlobalUnlock(hglobal);
                if let Some(dir) = out_path.parent() {
                    if !dir.as_os_str().is_empty() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                }
                std::fs::write(&out_path, bytes).map_err(|e| e.to_string())?;
                Ok(())
            })();
            let _ = proxy_cb.send_event(UserEvent::ScreenshotDone(result.err()));
            Ok(())
        }));

        if let Err(e) = webview.CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
            &stream,
            &handler,
        ) {
            let _ = proxy.send_event(UserEvent::ScreenshotDone(Some(e.to_string())));
        }
    }
}
