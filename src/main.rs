#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod icon;
#[cfg(target_os = "windows")]
mod win_native;

use config::{AppConfig, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH, ZOOM_MAX, ZOOM_MIN, ZOOM_STEP};
use dpi::{LogicalSize, PhysicalPosition};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Fullscreen, Window, WindowId};
use wry::{
    NewWindowResponse, PermissionKind, PermissionResponse, ScrollBarStyle, Theme, WebContext,
    WebView, WebViewBuilder,
};

#[cfg(target_os = "windows")]
use win_native::{TrayManager, UserEvent};
#[cfg(target_os = "windows")]
use wry::{MemoryUsageLevel, WebViewBuilderExtWindows, WebViewExtWindows};

const WHATSAPP_URL: &str = "https://web.whatsapp.com/";
const INJECT_JS: &str = include_str!("inject.js");
const OFFLINE_HTML: &str = include_str!("offline.html");

/// Low-RAM WebView2 browser flags: caps V8 young/old-space heap, shader cache, disk/media caches,
/// and enables automatic Chromium memory-pressure signaling when the window is inactive.
const BROWSER_ARGS: &str = concat!(
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,BackForwardCache,Translate,OptimizationHints ",
    "--edge-webview-disable-crash-reporting=1 ",
    "--js-flags=--scavenger_max_new_space_capacity_mb=8,--max-old-space-size=384,--optimize-for-size ",
    "--msWebView2SimulateMemoryPressureWhenInactive=1 ",
    "--disk-cache-size=33554432 ",
    "--media-cache-size=16777216 ",
    "--gpu-program-cache-size-kb=2048 ",
    "--renderer-process-limit=2 ",
    "--disable-background-networking ",
    "--disable-component-update ",
    "--disable-domain-reliability ",
    "--disable-sync ",
    "--autoplay-policy=no-user-gesture-required"
);

/// Idle delay after losing window focus before dropping WebView2 to Low memory mode.
const IDLE_LOW_MEM_DELAY: Duration = Duration::from_secs(10);
/// Delay after setting Low memory mode before trimming unused Win32 working-set pages.
const WORKING_SET_TRIM_DELAY: Duration = Duration::from_millis(1500);
/// Periodic background working-set trim interval while QuickChat stays unfocused/minimized.
const PERIODIC_IDLE_TRIM_INTERVAL: Duration = Duration::from_secs(180);
/// One-shot post-login trim delay to reclaim temporary WhatsApp history-sync memory spikes.
const POST_LOGIN_TRIM_DELAY: Duration = Duration::from_secs(15);

#[cfg(not(target_os = "windows"))]
#[derive(Debug, Clone)]
enum UserEvent {
    RestoreWindow,
    Reload,
    TrimMemoryNow,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleMinimizeToTray,
    ToggleFullscreen,
    Quit,
    SurfaceChanged {
        r: u8,
        g: u8,
        b: u8,
        dark: bool,
        logged_in: bool,
    },
    PageReady,
    TitleChanged(String),
    NavigationFailed,
    ScreenshotDone(Option<String>),
}

struct CliArgs {
    screenshot: Option<PathBuf>,
}

fn parse_cli() -> CliArgs {
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--screenshot" {
            if let Some(p) = args.get(i + 1) {
                screenshot = Some(PathBuf::from(p));
                i += 1;
            }
        }
        i += 1;
    }
    CliArgs { screenshot }
}

pub(crate) fn parse_unread_count(raw_title: &str) -> usize {
    let trimmed = raw_title.trim();
    if let Some(rest) = trimmed.strip_prefix('(') {
        if let Some(end) = rest.find(')') {
            if let Ok(n) = rest[..end].trim().parse::<usize>() {
                return n;
            }
        }
    }
    0
}

pub(crate) fn format_window_title(unread: usize) -> String {
    if unread > 0 {
        format!("({}) QuickChat", unread)
    } else {
        "QuickChat".to_string()
    }
}

pub(crate) fn is_allowed_in_app_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("blob:") || lower.starts_with("data:") || lower.starts_with("about:") {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("https://") {
        let host = rest.split('/').next().unwrap_or("");
        return host == "web.whatsapp.com"
            || host == "whatsapp.com"
            || host.ends_with(".whatsapp.com")
            || host.ends_with(".whatsapp.net")
            || host.ends_with(".fbcdn.net");
    }
    false
}

fn open_in_external_browser(url: &str) {
    if !url.starts_with("http://") && !url.starts_with("https://") && !url.starts_with("mailto:") {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
}

pub(crate) fn unique_download_path_in(dir: &Path, suggested: &Path) -> PathBuf {
    let file_name = suggested
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "QuickChat-download".to_string());

    let candidate = dir.join(&file_name);
    if !candidate.exists() {
        return candidate;
    }
    let stem = candidate
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let ext = candidate
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for idx in 1..10_000 {
        let p = dir.join(format!("{} ({}){}", stem, idx, ext));
        if !p.exists() {
            return p;
        }
    }
    candidate
}

fn unique_download_path(suggested: &Path) -> PathBuf {
    let downloads = dirs::download_dir().unwrap_or_else(|| PathBuf::from("."));
    unique_download_path_in(&downloads, suggested)
}

struct QuickChatApp {
    proxy: EventLoopProxy<UserEvent>,
    config: AppConfig,
    screenshot: Option<PathBuf>,
    screenshot_started_at: Instant,
    screenshot_triggered: bool,
    window: Option<Window>,
    hwnd_raw: isize,
    web_context: Option<WebContext>,
    webview: Option<WebView>,
    browser_pid: Option<u32>,
    #[cfg(target_os = "windows")]
    tray: Option<TrayManager>,
    modifiers: ModifiersState,
    unread_count: usize,
    is_focused: bool,
    is_minimized: bool,
    hidden_to_tray: bool,
    in_low_memory_mode: bool,
    idle_low_mem_at: Option<Instant>,
    pending_ws_trim_at: Option<Instant>,
    next_periodic_trim_at: Option<Instant>,
    post_login_trim_scheduled: bool,
}

impl QuickChatApp {
    fn new(proxy: EventLoopProxy<UserEvent>, cli: CliArgs) -> Self {
        let mut config = AppConfig::load();
        if cli.screenshot.is_some() {
            config.window_width = config::DEFAULT_WINDOW_WIDTH;
            config.window_height = config::DEFAULT_WINDOW_HEIGHT;
            config.maximized = false;
        }
        Self {
            proxy,
            config,
            screenshot: cli.screenshot,
            screenshot_started_at: Instant::now(),
            screenshot_triggered: false,
            window: None,
            hwnd_raw: 0,
            web_context: None,
            webview: None,
            browser_pid: None,
            #[cfg(target_os = "windows")]
            tray: None,
            modifiers: ModifiersState::empty(),
            unread_count: 0,
            is_focused: true,
            is_minimized: false,
            hidden_to_tray: false,
            in_low_memory_mode: false,
            idle_low_mem_at: None,
            pending_ws_trim_at: None,
            next_periodic_trim_at: None,
            post_login_trim_scheduled: false,
        }
    }

    fn save_window_placement(&mut self) {
        if self.screenshot.is_some() || self.hidden_to_tray {
            return;
        }
        let Some(window) = &self.window else { return };
        let maximized = window.is_maximized();
        self.config.maximized = maximized;
        if !maximized && !window.is_minimized().unwrap_or(false) {
            let scale = window.scale_factor();
            let sz = window.inner_size().to_logical::<f64>(scale);
            if sz.width >= MIN_WINDOW_WIDTH && sz.height >= MIN_WINDOW_HEIGHT {
                self.config.window_width = sz.width.round();
                self.config.window_height = sz.height.round();
            }
            if let Ok(pos) = window.outer_position() {
                self.config.window_x = Some(pos.x);
                self.config.window_y = Some(pos.y);
            }
        }
        self.config.save();
    }

    fn apply_zoom(&mut self, next_zoom: f64, show_pill: bool) {
        let clamped = ((next_zoom * 10.0).round() / 10.0).clamp(ZOOM_MIN, ZOOM_MAX);
        self.config.zoom = clamped;
        if let Some(wv) = &self.webview {
            let _ = wv.zoom(clamped);
            if show_pill {
                let pct = (clamped * 100.0).round() as i32;
                let _ = wv.evaluate_script(&format!(
                    "window.__qcShowZoom && window.__qcShowZoom({});",
                    pct
                ));
            }
        }
        if self.screenshot.is_none() {
            self.config.save();
        }
    }

    fn enter_low_memory_mode(&mut self) {
        if !self.in_low_memory_mode {
            #[cfg(target_os = "windows")]
            if let Some(wv) = &self.webview {
                let _ = wv.set_memory_usage_level(MemoryUsageLevel::Low);
            }
            self.in_low_memory_mode = true;
        }
        self.pending_ws_trim_at = Some(Instant::now() + WORKING_SET_TRIM_DELAY);
        self.next_periodic_trim_at = Some(Instant::now() + PERIODIC_IDLE_TRIM_INTERVAL);
    }

    fn restore_normal_memory_mode(&mut self) {
        self.idle_low_mem_at = None;
        self.pending_ws_trim_at = None;
        self.next_periodic_trim_at = None;
        if self.in_low_memory_mode {
            #[cfg(target_os = "windows")]
            if let Some(wv) = &self.webview {
                let _ = wv.set_memory_usage_level(MemoryUsageLevel::Normal);
            }
            self.in_low_memory_mode = false;
        }
    }

    fn trim_memory_interactive(&mut self) {
        #[cfg(target_os = "windows")]
        {
            if let Some(wv) = &self.webview {
                let _ = wv.set_memory_usage_level(MemoryUsageLevel::Low);
            }
            let (before, after) = win_native::trim_owned_working_set(self.browser_pid);
            if self.is_focused && !self.is_minimized && !self.hidden_to_tray {
                if let Some(wv) = &self.webview {
                    let _ = wv.set_memory_usage_level(MemoryUsageLevel::Normal);
                }
                self.in_low_memory_mode = false;
            } else {
                self.in_low_memory_mode = true;
            }
            if let Some(tray) = &self.tray {
                tray.update_status(self.unread_count, Some(after));
            }
            if let Some(wv) = &self.webview {
                let _ = wv.evaluate_script(&format!(
                    "window.__qcToast && window.__qcToast('RAM optimized: {} MB \u{2192} {} MB');",
                    before, after
                ));
            }
        }
    }

    fn restore_from_tray(&mut self) {
        if let Some(window) = &self.window {
            window.set_visible(true);
            window.set_minimized(false);
            window.focus_window();
        }
        #[cfg(target_os = "windows")]
        if self.hwnd_raw != 0 {
            win_native::restore_and_focus_hwnd(self.hwnd_raw);
        }
        if let Some(wv) = &self.webview {
            let _ = wv.set_visible(true);
            let _ = wv.focus();
        }
        self.hidden_to_tray = false;
        self.is_minimized = false;
        self.restore_normal_memory_mode();
    }

    fn hide_to_tray(&mut self) {
        self.save_window_placement();
        if let Some(window) = &self.window {
            window.set_visible(false);
        }
        self.hidden_to_tray = true;
        self.enter_low_memory_mode();
    }

    fn trigger_screenshot(&mut self) {
        if self.screenshot_triggered {
            return;
        }
        let Some(path) = self.screenshot.clone() else {
            return;
        };
        self.screenshot_triggered = true;
        #[cfg(target_os = "windows")]
        if let Some(wv) = &self.webview {
            let core = wv.webview();
            win_native::capture_webview_png(&core, path, self.proxy.clone());
            return;
        }
        let _ = self.proxy.send_event(UserEvent::ScreenshotDone(Some(
            "Screenshot capture only supported on Windows WebView2".into(),
        )));
    }
}

impl ApplicationHandler<UserEvent> for QuickChatApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let is_shot = self.screenshot.is_some();
        let initial_dark = self.config.last_theme == "dark";
        let mut attrs = Window::default_attributes()
            .with_title("QuickChat")
            .with_inner_size(LogicalSize::new(
                self.config.window_width,
                self.config.window_height,
            ))
            .with_min_inner_size(LogicalSize::new(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT))
            .with_theme(Some(if initial_dark {
                winit::window::Theme::Dark
            } else {
                winit::window::Theme::Light
            }))
            .with_visible(!is_shot)
            .with_maximized(!is_shot && self.config.maximized);

        if let Some(ic) = icon::window_icon(false) {
            attrs = attrs.with_window_icon(Some(ic));
        }

        if !is_shot {
            if let (Some(x), Some(y)) = (self.config.window_x, self.config.window_y) {
                #[cfg(target_os = "windows")]
                let ok = win_native::is_rect_visible_on_monitor(
                    x,
                    y,
                    self.config.window_width as i32,
                    self.config.window_height as i32,
                );
                #[cfg(not(target_os = "windows"))]
                let ok = true;
                if ok {
                    attrs = attrs.with_position(PhysicalPosition::new(x, y));
                }
            }
        }

        let Ok(window) = event_loop.create_window(attrs) else {
            eprintln!("Failed to create QuickChat window");
            event_loop.exit();
            return;
        };

        if is_shot {
            window.set_visible(true);
        }

        #[cfg(target_os = "windows")]
        if let Ok(handle) = window.window_handle() {
            if let RawWindowHandle::Win32(h) = handle.as_raw() {
                self.hwnd_raw = h.hwnd.get();
                if initial_dark {
                    win_native::apply_titlebar_rgb(self.hwnd_raw, 0x16, 0x17, 0x17, true);
                } else {
                    win_native::apply_titlebar_rgb(self.hwnd_raw, 0xFC, 0xF5, 0xEB, false);
                }
                if !is_shot {
                    self.tray = TrayManager::new(
                        self.hwnd_raw,
                        self.proxy.clone(),
                        self.config.minimize_to_tray,
                    );
                }
            }
        }

        let cache_dir = AppConfig::webview_cache_dir();
        let _ = std::fs::create_dir_all(&cache_dir);
        let mut web_context = WebContext::new(Some(cache_dir));

        let init_bg = if initial_dark {
            (0x16, 0x17, 0x17, 0xFF)
        } else {
            (0xFC, 0xF5, 0xEB, 0xFF)
        };

        let ipc_proxy = self.proxy.clone();
        let title_proxy = self.proxy.clone();

        let builder = WebViewBuilder::new_with_web_context(&mut web_context)
            .with_url(WHATSAPP_URL)
            .with_background_color(init_bg)
            .with_clipboard(true)
            .with_hotkeys_zoom(true)
            .with_devtools(cfg!(debug_assertions))
            .with_initialization_script(INJECT_JS)
            .with_permission_handler(|kind| match kind {
                PermissionKind::Microphone
                | PermissionKind::Camera
                | PermissionKind::Notifications
                | PermissionKind::ClipboardRead
                | PermissionKind::LocalFonts
                | PermissionKind::AutomaticDownloads
                | PermissionKind::FileSystemAccess
                | PermissionKind::Autoplay => PermissionResponse::Allow,
                _ => PermissionResponse::Default,
            })
            .with_navigation_handler(|url| {
                if is_allowed_in_app_url(&url) {
                    true
                } else {
                    open_in_external_browser(&url);
                    false
                }
            })
            .with_new_window_req_handler(|url, _features| {
                open_in_external_browser(&url);
                NewWindowResponse::Deny
            })
            .with_download_started_handler(|_url, path| {
                *path = unique_download_path(path);
                true
            })
            .with_document_title_changed_handler(move |title| {
                let _ = title_proxy.send_event(UserEvent::TitleChanged(title));
            })
            .with_ipc_handler(move |req| {
                let body = req.body();
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(body) {
                    match v.get("type").and_then(|t| t.as_str()) {
                        Some("surface") => {
                            let r = v.get("r").and_then(|n| n.as_u64()).unwrap_or(252) as u8;
                            let g = v.get("g").and_then(|n| n.as_u64()).unwrap_or(245) as u8;
                            let b = v.get("b").and_then(|n| n.as_u64()).unwrap_or(235) as u8;
                            let dark = v.get("dark").and_then(|b| b.as_bool()).unwrap_or(false);
                            let logged_in = v
                                .get("logged_in")
                                .and_then(|b| b.as_bool())
                                .unwrap_or(false);
                            let _ = ipc_proxy.send_event(UserEvent::SurfaceChanged {
                                r,
                                g,
                                b,
                                dark,
                                logged_in,
                            });
                        }
                        Some("ready") => {
                            let _ = ipc_proxy.send_event(UserEvent::PageReady);
                        }
                        Some("reload") => {
                            let _ = ipc_proxy.send_event(UserEvent::Reload);
                        }
                        Some("trim_memory") => {
                            let _ = ipc_proxy.send_event(UserEvent::TrimMemoryNow);
                        }
                        Some("fullscreen") => {
                            let _ = ipc_proxy.send_event(UserEvent::ToggleFullscreen);
                        }
                        Some("zoom") => match v.get("action").and_then(|s| s.as_str()) {
                            Some("in") => {
                                let _ = ipc_proxy.send_event(UserEvent::ZoomIn);
                            }
                            Some("out") => {
                                let _ = ipc_proxy.send_event(UserEvent::ZoomOut);
                            }
                            Some("reset") => {
                                let _ = ipc_proxy.send_event(UserEvent::ZoomReset);
                            }
                            _ => {}
                        },
                        _ => {}
                    }
                }
            });

        #[cfg(target_os = "windows")]
        let builder = builder
            .with_additional_browser_args(BROWSER_ARGS)
            .with_scroll_bar_style(ScrollBarStyle::FluentOverlay)
            .with_theme(Theme::Auto)
            .with_browser_accelerator_keys(true);

        let webview = match builder.build(&window) {
            Ok(wv) => wv,
            Err(err) => {
                eprintln!(
                    "Failed to initialize WebView2 (ensure Microsoft Edge WebView2 Runtime is installed): {}",
                    err
                );
                event_loop.exit();
                return;
            }
        };

        if (self.config.zoom - 1.0).abs() > 0.01 {
            let _ = webview.zoom(self.config.zoom);
        }

        #[cfg(target_os = "windows")]
        {
            let core = webview.webview();
            self.browser_pid = win_native::webview_browser_pid(&core);
            win_native::configure_native_webview2(&core, self.proxy.clone());
        }

        self.window = Some(window);
        self.web_context = Some(web_context);
        self.webview = Some(webview);
        self.screenshot_started_at = Instant::now();
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::RestoreWindow => self.restore_from_tray(),
            UserEvent::Reload => {
                if let Some(wv) = &self.webview {
                    let _ = wv.load_url(WHATSAPP_URL);
                }
            }
            UserEvent::TrimMemoryNow => self.trim_memory_interactive(),
            UserEvent::ZoomIn => self.apply_zoom(self.config.zoom + ZOOM_STEP, true),
            UserEvent::ZoomOut => self.apply_zoom(self.config.zoom - ZOOM_STEP, true),
            UserEvent::ZoomReset => self.apply_zoom(1.0, true),
            UserEvent::ToggleMinimizeToTray => {
                self.config.minimize_to_tray = !self.config.minimize_to_tray;
                #[cfg(target_os = "windows")]
                if let Some(tray) = &self.tray {
                    tray.set_minimize_to_tray(self.config.minimize_to_tray);
                }
                self.config.save();
            }
            UserEvent::ToggleFullscreen => {
                if let Some(window) = &self.window {
                    let next = if window.fullscreen().is_some() {
                        None
                    } else {
                        Some(Fullscreen::Borderless(None))
                    };
                    window.set_fullscreen(next);
                }
            }
            UserEvent::Quit => {
                self.save_window_placement();
                #[cfg(target_os = "windows")]
                {
                    self.tray = None;
                }
                event_loop.exit();
            }
            UserEvent::SurfaceChanged {
                r,
                g,
                b,
                dark,
                logged_in,
            } => {
                let theme_str = if dark { "dark" } else { "light" };
                if self.config.last_theme != theme_str {
                    self.config.last_theme = theme_str.into();
                    if self.screenshot.is_none() {
                        self.config.save();
                    }
                }
                if let Some(window) = &self.window {
                    window.set_theme(Some(if dark {
                        winit::window::Theme::Dark
                    } else {
                        winit::window::Theme::Light
                    }));
                }
                #[cfg(target_os = "windows")]
                if self.hwnd_raw != 0 {
                    win_native::apply_titlebar_rgb(self.hwnd_raw, r, g, b, dark);
                }
                // Schedule a single post-login memory compaction after initial chat sync settles.
                if logged_in && !self.post_login_trim_scheduled && self.screenshot.is_none() {
                    self.post_login_trim_scheduled = true;
                    self.pending_ws_trim_at = Some(Instant::now() + POST_LOGIN_TRIM_DELAY);
                }
            }
            UserEvent::PageReady => {
                if self.screenshot.is_some() {
                    self.trigger_screenshot();
                }
            }
            UserEvent::TitleChanged(raw_title) => {
                let unread = parse_unread_count(&raw_title);
                let increased = unread > self.unread_count;
                self.unread_count = unread;
                if let Some(window) = &self.window {
                    window.set_title(&format_window_title(unread));
                    if let Some(ic) = icon::window_icon(unread > 0) {
                        window.set_window_icon(Some(ic));
                    }
                }
                #[cfg(target_os = "windows")]
                {
                    if let Some(tray) = &self.tray {
                        let mb = win_native::measure_owned_working_set_mb(self.browser_pid);
                        tray.update_status(unread, (mb > 0).then_some(mb));
                    }
                    if increased && !self.is_focused && self.hwnd_raw != 0 {
                        win_native::flash_taskbar(self.hwnd_raw);
                    }
                }
            }
            UserEvent::NavigationFailed => {
                if let Some(wv) = &self.webview {
                    let _ = wv.load_html(OFFLINE_HTML);
                }
            }
            UserEvent::ScreenshotDone(err) => {
                if let Some(e) = err {
                    eprintln!("Screenshot error: {}", e);
                }
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                if self.config.minimize_to_tray && self.screenshot.is_none() {
                    self.hide_to_tray();
                } else {
                    self.save_window_placement();
                    #[cfg(target_os = "windows")]
                    {
                        self.tray = None;
                    }
                    event_loop.exit();
                }
            }
            WindowEvent::Focused(focused) => {
                self.is_focused = focused;
                if focused {
                    self.is_minimized = false;
                    self.restore_normal_memory_mode();
                    if let Some(wv) = &self.webview {
                        let _ = wv.focus();
                    }
                } else if self.screenshot.is_none() {
                    self.idle_low_mem_at = Some(Instant::now() + IDLE_LOW_MEM_DELAY);
                }
            }
            WindowEvent::Resized(size) => {
                let minimized = size.width == 0 || size.height == 0;
                if minimized && !self.is_minimized && self.screenshot.is_none() {
                    self.is_minimized = true;
                    self.enter_low_memory_mode();
                } else if !minimized && self.is_minimized {
                    self.is_minimized = false;
                    if self.is_focused {
                        self.restore_normal_memory_mode();
                    }
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = m.state();
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => {
                let ctrl = self.modifiers.control_key();
                let shift = self.modifiers.shift_key();
                match logical_key {
                    Key::Named(NamedKey::F5) => {
                        let _ = self.proxy.send_event(UserEvent::Reload);
                    }
                    Key::Named(NamedKey::F11) => {
                        let _ = self.proxy.send_event(UserEvent::ToggleFullscreen);
                    }
                    Key::Character(ref c) if ctrl && shift && c.eq_ignore_ascii_case("m") => {
                        let _ = self.proxy.send_event(UserEvent::TrimMemoryNow);
                    }
                    Key::Character(ref c) if ctrl && (c == "=" || c == "+") => {
                        let _ = self.proxy.send_event(UserEvent::ZoomIn);
                    }
                    Key::Character(ref c) if ctrl && c == "-" => {
                        let _ = self.proxy.send_event(UserEvent::ZoomOut);
                    }
                    Key::Character(ref c) if ctrl && c == "0" => {
                        let _ = self.proxy.send_event(UserEvent::ZoomReset);
                    }
                    Key::Character(ref c) if ctrl && c.eq_ignore_ascii_case("r") => {
                        let _ = self.proxy.send_event(UserEvent::Reload);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();

        if self.screenshot.is_some() {
            if !self.screenshot_triggered {
                if self.screenshot_started_at.elapsed() >= Duration::from_secs(25) {
                    self.trigger_screenshot();
                } else {
                    event_loop
                        .set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(200)));
                }
            } else if self.screenshot_started_at.elapsed() >= Duration::from_secs(32) {
                event_loop.exit();
            }
            return;
        }

        // 1. Unfocused idle -> switch WebView2 to Low memory target level (triggers real Chromium GC).
        if let Some(at) = self.idle_low_mem_at {
            if now >= at {
                self.idle_low_mem_at = None;
                if !self.is_focused || self.is_minimized || self.hidden_to_tray {
                    self.enter_low_memory_mode();
                }
            }
        }

        // 2. Trim unused working-set pages after GC sweep (or post-login initial sync).
        if let Some(at) = self.pending_ws_trim_at {
            if now >= at {
                self.pending_ws_trim_at = None;
                #[cfg(target_os = "windows")]
                {
                    if self.is_focused && !self.is_minimized && !self.hidden_to_tray {
                        // Brief GC pulse to release initial sync bloat, then immediately restore Normal.
                        if let Some(wv) = &self.webview {
                            let _ = wv.set_memory_usage_level(MemoryUsageLevel::Low);
                        }
                        let (_, after) = win_native::trim_owned_working_set(self.browser_pid);
                        if let Some(wv) = &self.webview {
                            let _ = wv.set_memory_usage_level(MemoryUsageLevel::Normal);
                        }
                        if let Some(tray) = &self.tray {
                            tray.update_status(self.unread_count, (after > 0).then_some(after));
                        }
                    } else {
                        let (_, after) = win_native::trim_owned_working_set(self.browser_pid);
                        if let Some(tray) = &self.tray {
                            tray.update_status(self.unread_count, (after > 0).then_some(after));
                        }
                    }
                }
            }
        }

        // 3. Periodic background trim while unfocused/minimized so long sessions stay lean.
        if let Some(at) = self.next_periodic_trim_at {
            if now >= at {
                if !self.is_focused || self.is_minimized || self.hidden_to_tray {
                    #[cfg(target_os = "windows")]
                    {
                        let (_, after) = win_native::trim_owned_working_set(self.browser_pid);
                        if let Some(tray) = &self.tray {
                            tray.update_status(self.unread_count, (after > 0).then_some(after));
                        }
                    }
                    self.next_periodic_trim_at = Some(now + PERIODIC_IDLE_TRIM_INTERVAL);
                } else {
                    self.next_periodic_trim_at = None;
                }
            }
        }

        // Event-driven sleep: 0% CPU until the earliest pending timer fires.
        let next_deadline = [
            self.idle_low_mem_at,
            self.pending_ws_trim_at,
            self.next_periodic_trim_at,
        ]
        .into_iter()
        .flatten()
        .min();

        if let Some(deadline) = next_deadline {
            event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}

fn main() {
    let cli = parse_cli();

    #[cfg(target_os = "windows")]
    let _instance_guard = if cli.screenshot.is_none() {
        match win_native::SingleInstanceGuard::acquire() {
            Some(g) => Some(g),
            None => return,
        }
    } else {
        None
    };

    let Ok(event_loop) = EventLoop::<UserEvent>::with_user_event().build() else {
        eprintln!("Failed to initialize event loop");
        return;
    };
    let proxy = event_loop.create_proxy();
    let mut app = QuickChatApp::new(proxy, cli);
    let _ = event_loop.run_app(&mut app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_whatsapp_unread_titles() {
        assert_eq!(parse_unread_count("WhatsApp"), 0);
        assert_eq!(parse_unread_count("(4) WhatsApp"), 4);
        assert_eq!(parse_unread_count("  (128) WhatsApp  "), 128);
        assert_eq!(parse_unread_count("(abc) WhatsApp"), 0);
        assert_eq!(parse_unread_count(""), 0);
    }

    #[test]
    fn formats_quickchat_titles() {
        assert_eq!(format_window_title(0), "QuickChat");
        assert_eq!(format_window_title(4), "(4) QuickChat");
    }

    #[test]
    fn enforces_whatsapp_url_allowlist() {
        assert!(is_allowed_in_app_url("https://web.whatsapp.com/"));
        assert!(is_allowed_in_app_url("https://call.whatsapp.com/video/123"));
        assert!(is_allowed_in_app_url("https://mmg.whatsapp.net/file"));
        assert!(is_allowed_in_app_url("https://scontent.fbcdn.net/img.jpg"));
        assert!(is_allowed_in_app_url("blob:https://web.whatsapp.com/uuid"));
        assert!(is_allowed_in_app_url("about:blank"));
        assert!(!is_allowed_in_app_url("https://example.com/phish"));
        assert!(!is_allowed_in_app_url("https://whatsapp.com.evil.test/"));
        assert!(!is_allowed_in_app_url("http://web.whatsapp.com/"));
    }

    #[test]
    fn deduplicates_download_filenames() {
        let dir = std::env::temp_dir().join(format!("quickchat_dl_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let p1 = unique_download_path_in(&dir, Path::new("photo.jpg"));
        assert_eq!(p1.file_name().unwrap(), "photo.jpg");
        std::fs::write(&p1, b"1").unwrap();

        let p2 = unique_download_path_in(&dir, Path::new("photo.jpg"));
        assert_eq!(p2.file_name().unwrap(), "photo (1).jpg");
        std::fs::write(&p2, b"2").unwrap();

        let p3 = unique_download_path_in(&dir, Path::new("photo.jpg"));
        assert_eq!(p3.file_name().unwrap(), "photo (2).jpg");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
