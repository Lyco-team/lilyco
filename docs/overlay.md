# `lilyco-overlay` — Cross-Platform Floating Danmaku & Synced Lyrics

## Goal
Provide a single pure-Rust (`#![forbid(unsafe_code)]`), zero-C-dependency crate shared by `lyblive`, `lilyco-music-studio`, and future Lilyco desktop/mobile apps for collision-free floating danmaku and synchronized lyrics overlays across Linux Wayland/X11, Windows, macOS, and OBS/WebView hosts.

## Design & Why (Aligned with `/lyco_dev`)
- **Zero-Trust Typed Boundary**: All config and payload structs (`OverlayConfig`, `DanmakuItem`, `DanmakuStyle`, `LyricHud`) use `#[serde(deny_unknown_fields)]` and finite positive-range validation in `OverlayConfig::from_toml_str`.
- **Rule of 4**: Every domain struct (`OverlayConfig`, `OverlayBounds`, `OverlayTypography`, `OverlayBehavior`, `DanmakuEngine`, `ActiveSlot`, `SlotMotion`, `OverlayLocale`, `OverlayI18n`) holds ≤ 4 fields.
- **Externalized TOML Config & Bilingual Copy**: Visual/behavior defaults live in `OverlayConfig::starter_toml()`; bilingual `zh_cn` / `en` UI copy lives in `crates/lilyco-overlay/i18n.toml` and follows browser/OS locale (`?lang=zh|en` override supported).
- **Zero Heavy Dependencies by Default**: Default feature set compiles cleanly on Linux musl, Android `aarch64`, Windows, and macOS without GTK/Cairo/Win32 SDKs. Native windowing features (`native-linux`, `native-windows`, `native-macos`) are target-gated.

## Cross-Platform Strategy

| Platform | Detection (`PlatformKind`) | Native Click-Through Strategy |
| --- | --- | --- |
| Linux Wayland | `linux_wayland` | `wlr-layer-shell` Overlay layer + empty `wl_region` input mask |
| Linux X11 | `linux_x11` | `_NET_WM_WINDOW_TYPE_DOCK` / `ABOVE` + `XShape` click-through |
| Windows | `windows` | `WS_EX_LAYERED \| WS_EX_TRANSPARENT \| WS_EX_TOPMOST \| WS_EX_TOOLWINDOW \| WS_EX_NOACTIVATE` |
| macOS | `macos` | `NSWindow` (`Borderless` + `FloatingLevel` + `ignoresMouseEvents` + `CanJoinAllSpaces`) |
| Android (API 26+) | `android` | `WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY` (`2038`) + `FLAG_NOT_FOCUSABLE \| FLAG_NOT_TOUCHABLE \| FLAG_LAYOUT_IN_SCREEN` (`SYSTEM_ALERT_WINDOW` + Foreground Service) |
| HarmonyOS / OHOS | `harmony_os` | `WindowType.TYPE_FLOAT` + `setWindowTouchable(false)` (`ohos.permission.SYSTEM_FLOAT_WINDOW`) |
| OBS / WebView | `web_obs` | Transparent HTML5 + SSE renderer (`render_web_overlay_html`, `?mode=scroll\|lyrics\|hybrid`) |
