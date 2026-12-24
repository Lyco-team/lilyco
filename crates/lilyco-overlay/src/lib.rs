//! `lilyco-overlay` — Cross-platform floating danmaku & synced lyrics overlay crate.
//!
//! Shared across `lyblive`, `lilyco-music-studio`, and desktop/OBS/WebView hosts:
//! - Deterministic collision-free scrolling lane layout (`DanmakuEngine`)
//! - Externalized TOML config & bilingual copy (`OverlayConfig`, `OverlayI18n`)
//! - Cross-platform capability & native style descriptors (Linux Wayland layer-shell / X11,
//!   Windows `WS_EX_LAYERED | WS_EX_TRANSPARENT`, macOS `NSWindow`, universal Web/OBS SSE)

#![forbid(unsafe_code)]

pub mod config;
pub mod engine;
pub mod model;
pub mod platform;
pub mod web;

pub use config::{
    DisplayMode, OverlayBehavior, OverlayBounds, OverlayConfig, OverlayError, OverlayI18n,
    OverlayLocale, OverlayTypography,
};
pub use engine::DanmakuEngine;
pub use model::{DanmakuItem, DanmakuKind, DanmakuStyle, LyricHud, RenderItem, RenderRect};
pub use platform::{
    AndroidOverlayParams, HeadlessBackend, OverlayBackend, PlatformCapabilities, PlatformKind,
    Win32OverlayFlags, capabilities, detect_platform,
};
pub use web::render_web_overlay_html;

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_dm(sender: &str, text: &str) -> DanmakuItem {
        DanmakuItem {
            id: 0,
            sender: sender.into(),
            text: text.into(),
            style: DanmakuStyle::default(),
        }
    }

    #[test]
    fn starter_toml_and_bilingual_i18n_parse_and_validate() {
        let cfg = OverlayConfig::from_toml_str(OverlayConfig::starter_toml())
            .expect("starter overlay TOML must parse");
        assert_eq!(cfg.mode, DisplayMode::Hybrid);
        assert_eq!(cfg.behavior.lanes, 6);
        assert!(cfg.behavior.click_through);

        let i18n = OverlayI18n::bundled().expect("bundled i18n.toml must parse");
        assert!(!i18n.zh_cn.idle_song.is_empty());
        assert!(!i18n.en.idle_song.is_empty());

        // Zero-trust rejection of unknown fields and out-of-range values
        assert!(OverlayConfig::from_toml_str("unknown_key = 1").is_err());
        assert!(OverlayConfig::from_toml_str("[typography]\nfont_size = 0.0\n").is_err());
        assert!(OverlayConfig::from_toml_str("[behavior]\nmax_on_screen = 0\n").is_err());
        assert!(serde_json::from_str::<LyricHud>(r#"{"title":"a","extra":1}"#).is_err());
    }

    #[test]
    fn allocates_non_overlapping_lanes_and_evicts_expired_scroll_items() {
        let mut engine = DanmakuEngine::new(OverlayConfig::default());
        let id1 = engine
            .push(sample_dm("观众A", "点歌 晴天"))
            .expect("push 1");
        let id2 = engine.push(sample_dm("观众B", "好听 666")).expect("push 2");
        assert_ne!(id1, id2);

        let frame1 = engine.step(0.1);
        assert_eq!(frame1.len(), 2);
        assert_ne!(frame1[0].rect.y, frame1[1].rect.y);

        for _ in 0..80 {
            engine.step(0.25);
        }
        assert_eq!(engine.active_count(), 0);
    }

    #[test]
    fn computes_win32_click_through_flags_and_renders_web_overlay() {
        let click = Win32OverlayFlags::combined(true);
        let solid = Win32OverlayFlags::combined(false);
        assert_ne!(click, solid);
        assert_eq!(click & Win32OverlayFlags::STANDARD.ws_ex_transparent, 0x20);
        assert_eq!(solid & Win32OverlayFlags::STANDARD.ws_ex_transparent, 0);

        let android_click = AndroidOverlayParams::combined_flags(true);
        let android_solid = AndroidOverlayParams::combined_flags(false);
        assert_eq!(AndroidOverlayParams::STANDARD.layout_type, 2038);
        assert_eq!(
            android_click & AndroidOverlayParams::STANDARD.flag_not_touchable,
            0x10
        );
        assert_eq!(
            android_solid & AndroidOverlayParams::STANDARD.flag_not_touchable,
            0
        );

        let caps = capabilities();
        assert!(!caps.native_window_hint.is_empty());

        let html = render_web_overlay_html(&OverlayConfig::default(), "/api/events");
        assert!(html.contains("EventSource(\"/api/events\")"));
        assert!(html.contains("spawnDanmaku"));
        assert!(html.contains("activeLyric"));
        assert!(html.contains("Requested by:"));
    }
}
