//! Window placement and user preferences persistence.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Minimum window dimensions for comfortable split-pane chat layouts.
pub const MIN_WINDOW_WIDTH: f64 = 800.0;
pub const MIN_WINDOW_HEIGHT: f64 = 600.0;

/// Default window size when no previous placement has been saved.
/// Sized comfortably so the QR login card and full split-pane chat view fit without clipping.
pub const DEFAULT_WINDOW_WIDTH: f64 = 1200.0;
pub const DEFAULT_WINDOW_HEIGHT: f64 = 780.0;

pub const ZOOM_MIN: f64 = 0.6;
pub const ZOOM_MAX: f64 = 2.0;
pub const ZOOM_STEP: f64 = 0.1;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct AppConfig {
    pub window_x: Option<i32>,
    pub window_y: Option<i32>,
    pub window_width: f64,
    pub window_height: f64,
    pub maximized: bool,
    pub zoom: f64,
    pub minimize_to_tray: bool,
    /// Last known WhatsApp theme ("light" | "dark") so startup background/titlebar never flashes.
    pub last_theme: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            window_x: None,
            window_y: None,
            window_width: DEFAULT_WINDOW_WIDTH,
            window_height: DEFAULT_WINDOW_HEIGHT,
            maximized: false,
            zoom: 1.0,
            minimize_to_tray: false,
            last_theme: "light".into(),
        }
    }
}

impl AppConfig {
    pub fn app_data_dir() -> PathBuf {
        let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("QuickChat")
    }

    pub fn config_path() -> PathBuf {
        Self::app_data_dir().join("settings.json")
    }

    /// Persistent WebView2 profile directory so sessions remain signed in across restarts.
    pub fn webview_cache_dir() -> PathBuf {
        Self::app_data_dir().join("WebView2Cache")
    }

    pub fn load() -> Self {
        let mut cfg = std::fs::read(Self::config_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice::<AppConfig>(&bytes).ok())
            .unwrap_or_default();
        cfg.window_width = cfg.window_width.clamp(MIN_WINDOW_WIDTH, 3840.0);
        cfg.window_height = cfg.window_height.clamp(MIN_WINDOW_HEIGHT, 2160.0);
        cfg.zoom = cfg.zoom.clamp(ZOOM_MIN, ZOOM_MAX);
        cfg
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}
