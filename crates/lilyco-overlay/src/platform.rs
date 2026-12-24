//! Cross-platform floating window capabilities, native style descriptors, and backend trait.
//!
//! Covers:
//! - Linux Wayland (`wlr-layer-shell` Overlay layer + empty `wl_region` click-through)
//! - Linux X11 (`_NET_WM_WINDOW_TYPE_DOCK` + `XShape` click-through fallback)
//! - Windows (`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`)
//! - macOS (`NSWindowStyleMaskBorderless` + `NSFloatingWindowLevel` + `ignoresMouseEvents`)
//! - Android (`WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY` + `FLAG_NOT_TOUCHABLE` + Foreground Service)
//! - HarmonyOS / OpenHarmony (`WINDOW_TYPE_FLOAT` + `setWindowTouchable(false)`)
//! - Universal Web / OBS / Mobile WebView fallback

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

use crate::{
    config::{OverlayConfig, OverlayError},
    engine::DanmakuEngine,
    model::{DanmakuItem, LyricHud, RenderItem},
};

/// Active host display server / rendering platform.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PlatformKind {
    LinuxWayland,
    LinuxX11,
    Windows,
    MacOs,
    Android,
    HarmonyOs,
    WebObs,
}

/// Runtime capability report exposed to CLI, MCP, and Web settings UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlatformCapabilities {
    pub platform: PlatformKind,
    pub supports_click_through: bool,
    pub supports_fullscreen_overlay: bool,
    pub native_window_hint: String,
}

/// Win32 extended window style flags for transparent topmost click-through overlays.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Win32OverlayFlags {
    pub ws_ex_layered: u32,
    pub ws_ex_transparent: u32,
    pub ws_ex_topmost: u32,
    pub ws_ex_toolwindow: u32,
}

impl Win32OverlayFlags {
    pub const STANDARD: Self = Self {
        ws_ex_layered: 0x0008_0000,
        ws_ex_transparent: 0x0000_0020,
        ws_ex_topmost: 0x0000_0008,
        ws_ex_toolwindow: 0x0000_0080,
    };

    /// Compute combined `dwExStyle` bitmask (`WS_EX_NOACTIVATE = 0x0800_0000` always included).
    pub fn combined(click_through: bool) -> u32 {
        let s = Self::STANDARD;
        let base = s.ws_ex_layered | s.ws_ex_topmost | s.ws_ex_toolwindow | 0x0800_0000;
        if click_through {
            base | s.ws_ex_transparent
        } else {
            base
        }
    }
}

/// Android `WindowManager.LayoutParams` constants for click-through system overlays (API 26+).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct AndroidOverlayParams {
    /// `WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY` (`2038`, requires `SYSTEM_ALERT_WINDOW`).
    pub layout_type: u32,
    /// `FLAG_NOT_FOCUSABLE` (`0x0000_0008`).
    pub flag_not_focusable: u32,
    /// `FLAG_NOT_TOUCHABLE` (`0x0000_0010`).
    pub flag_not_touchable: u32,
    /// `FLAG_LAYOUT_IN_SCREEN` (`0x0000_0100`).
    pub flag_layout_in_screen: u32,
}

impl AndroidOverlayParams {
    pub const STANDARD: Self = Self {
        layout_type: 2038,
        flag_not_focusable: 0x0000_0008,
        flag_not_touchable: 0x0000_0010,
        flag_layout_in_screen: 0x0000_0100,
    };

    /// Compute combined `WindowManager.LayoutParams.flags` bitmask.
    pub fn combined_flags(click_through: bool) -> u32 {
        let s = Self::STANDARD;
        let base = s.flag_not_focusable | s.flag_layout_in_screen;
        if click_through {
            base | s.flag_not_touchable
        } else {
            base
        }
    }
}

/// Detect the current host's best floating overlay platform.
pub fn detect_platform() -> PlatformKind {
    #[cfg(target_os = "android")]
    {
        return PlatformKind::Android;
    }
    #[cfg(target_env = "ohos")]
    {
        return PlatformKind::HarmonyOs;
    }
    #[cfg(target_os = "windows")]
    {
        return PlatformKind::Windows;
    }
    #[cfg(target_os = "macos")]
    {
        return PlatformKind::MacOs;
    }
    #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
    {
        if wayland_available() {
            return PlatformKind::LinuxWayland;
        }
        if std::env::var_os("DISPLAY").is_some() {
            return PlatformKind::LinuxX11;
        }
        return PlatformKind::WebObs;
    }
    #[allow(unreachable_code)]
    PlatformKind::WebObs
}

/// Return structured overlay capabilities for the current OS & session.
pub fn capabilities() -> PlatformCapabilities {
    match detect_platform() {
        PlatformKind::LinuxWayland => PlatformCapabilities {
            platform: PlatformKind::LinuxWayland,
            supports_click_through: true,
            supports_fullscreen_overlay: true,
            native_window_hint: "Wayland wlr-layer-shell (Overlay layer, empty wl_region input)"
                .into(),
        },
        PlatformKind::LinuxX11 => PlatformCapabilities {
            platform: PlatformKind::LinuxX11,
            supports_click_through: true,
            supports_fullscreen_overlay: false,
            native_window_hint: "X11 DOCK/ABOVE window with XShape click-through".into(),
        },
        PlatformKind::Windows => PlatformCapabilities {
            platform: PlatformKind::Windows,
            supports_click_through: true,
            supports_fullscreen_overlay: true,
            native_window_hint: format!(
                "Win32 layered topmost window (dwExStyle=0x{:08X})",
                Win32OverlayFlags::combined(true)
            ),
        },
        PlatformKind::MacOs => PlatformCapabilities {
            platform: PlatformKind::MacOs,
            supports_click_through: true,
            supports_fullscreen_overlay: true,
            native_window_hint:
                "AppKit NSWindow (Borderless + FloatingLevel + ignoresMouseEvents + CanJoinAllSpaces)"
                    .into(),
        },
        PlatformKind::Android => PlatformCapabilities {
            platform: PlatformKind::Android,
            supports_click_through: true,
            supports_fullscreen_overlay: true,
            native_window_hint: format!(
                "Android WindowManager TYPE_APPLICATION_OVERLAY ({}, flags=0x{:08X}, SYSTEM_ALERT_WINDOW)",
                AndroidOverlayParams::STANDARD.layout_type,
                AndroidOverlayParams::combined_flags(true)
            ),
        },
        PlatformKind::HarmonyOs => PlatformCapabilities {
            platform: PlatformKind::HarmonyOs,
            supports_click_through: true,
            supports_fullscreen_overlay: true,
            native_window_hint:
                "HarmonyOS WindowType.TYPE_FLOAT (setWindowTouchable(false) + ohos.permission.SYSTEM_FLOAT_WINDOW)"
                    .into(),
        },
        PlatformKind::WebObs => PlatformCapabilities {
            platform: PlatformKind::WebObs,
            supports_click_through: true,
            supports_fullscreen_overlay: true,
            native_window_hint: "Universal OBS / WebView transparent HTML5 /overlay SSE".into(),
        },
    }
}

#[cfg(all(target_os = "linux", not(target_env = "ohos")))]
fn wayland_available() -> bool {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return true;
    }
    let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") else {
        return false;
    };
    ["wayland-1", "wayland-0"]
        .iter()
        .any(|sock| std::path::Path::new(&runtime).join(sock).exists())
}

/// Unified backend interface implemented by native OS overlays and headless/web runners.
pub trait OverlayBackend {
    fn platform(&self) -> PlatformKind;
    fn push(&mut self, item: DanmakuItem) -> Result<u64, OverlayError>;
    fn set_lyric(&mut self, hud: LyricHud);
    fn tick(&mut self, dt_sec: f32) -> Vec<RenderItem>;
}

/// Portable in-memory backend backed by `DanmakuEngine` (used by tests, MCP, and Web SSE servers).
pub struct HeadlessBackend {
    engine: DanmakuEngine,
    platform: PlatformKind,
}

impl HeadlessBackend {
    pub fn new(config: OverlayConfig) -> Self {
        Self {
            engine: DanmakuEngine::new(config),
            platform: detect_platform(),
        }
    }

    pub fn engine(&self) -> &DanmakuEngine {
        &self.engine
    }
}

impl OverlayBackend for HeadlessBackend {
    fn platform(&self) -> PlatformKind {
        self.platform
    }

    fn push(&mut self, item: DanmakuItem) -> Result<u64, OverlayError> {
        self.engine.push(item)
    }

    fn set_lyric(&mut self, hud: LyricHud) {
        self.engine.set_lyric_hud(hud);
    }

    fn tick(&mut self, dt_sec: f32) -> Vec<RenderItem> {
        self.engine.step(dt_sec)
    }
}
