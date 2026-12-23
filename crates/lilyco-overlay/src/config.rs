//! Externalized TOML configuration for `lilyco-overlay`.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum OverlayError {
    #[error("invalid overlay config TOML: {0}")]
    InvalidConfig(String),
    #[error("platform backend '{backend}' unavailable: {reason}")]
    BackendUnavailable { backend: String, reason: String },
    #[error("invalid danmaku payload: {0}")]
    InvalidPayload(String),
}

/// Visual presentation mode for the floating overlay.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum DisplayMode {
    /// Traditional right-to-left scrolling danmaku tracks.
    Scroll,
    /// Dual-line synced lyrics & now-playing HUD.
    Lyrics,
    /// Combined top scrolling danmaku lanes + bottom synced lyrics bar.
    #[default]
    Hybrid,
}

/// Overlay canvas geometry in logical pixels.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, default)]
pub struct OverlayBounds {
    pub width: u32,
    pub height: u32,
    pub margin_top: u32,
    pub margin_bottom: u32,
}

impl Default for OverlayBounds {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 360,
            margin_top: 16,
            margin_bottom: 16,
        }
    }
}

/// Typography and visual contrast settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct OverlayTypography {
    pub font_family: String,
    pub font_size: f32,
    pub stroke_width: f32,
    pub opacity: f32,
}

impl Default for OverlayTypography {
    fn default() -> Self {
        Self {
            font_family: "Google Sans Flex, Inter, system-ui, sans-serif".into(),
            font_size: 26.0,
            stroke_width: 2.0,
            opacity: 0.92,
        }
    }
}

/// Lane density, scroll speed, and click-through interaction behavior.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct OverlayBehavior {
    pub lanes: usize,
    pub speed_px_per_sec: f32,
    pub max_on_screen: usize,
    pub click_through: bool,
}

impl Default for OverlayBehavior {
    fn default() -> Self {
        Self {
            lanes: 6,
            speed_px_per_sec: 185.0,
            max_on_screen: 60,
            click_through: true,
        }
    }
}

/// Top-level TOML configuration composed of 4 semantic sub-structs (Rule of 4).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields, default)]
pub struct OverlayConfig {
    pub mode: DisplayMode,
    pub bounds: OverlayBounds,
    pub typography: OverlayTypography,
    pub behavior: OverlayBehavior,
}

impl OverlayConfig {
    pub fn from_toml_str(raw: &str) -> Result<Self, OverlayError> {
        let cfg: Self =
            toml::from_str(raw).map_err(|e| OverlayError::InvalidConfig(e.to_string()))?;
        if cfg.bounds.width < 120 || cfg.bounds.height < 60 {
            return Err(OverlayError::InvalidConfig(
                "bounds must be at least 120x60".into(),
            ));
        }
        if cfg.behavior.lanes == 0
            || cfg.behavior.max_on_screen == 0
            || !cfg.behavior.speed_px_per_sec.is_finite()
            || cfg.behavior.speed_px_per_sec <= 0.0
        {
            return Err(OverlayError::InvalidConfig(
                "lanes, max_on_screen, and speed_px_per_sec must be finite and positive".into(),
            ));
        }
        if !cfg.typography.font_size.is_finite()
            || cfg.typography.font_size <= 0.0
            || !cfg.typography.stroke_width.is_finite()
            || cfg.typography.stroke_width < 0.0
            || !cfg.typography.opacity.is_finite()
            || !(0.05..=1.0).contains(&cfg.typography.opacity)
        {
            return Err(OverlayError::InvalidConfig(
                "typography font_size (>0), stroke_width (>=0), and opacity (0.05..=1.0) must be valid"
                    .into(),
            ));
        }
        Ok(cfg)
    }

    pub fn starter_toml() -> &'static str {
        r#"# Lilyco Cross-Platform Floating Overlay Configuration
mode = "hybrid" # scroll | lyrics | hybrid

[bounds]
width = 1920
height = 360
margin_top = 16
margin_bottom = 16

[typography]
font_family = "Google Sans Flex, Inter, system-ui, sans-serif"
font_size = 26.0
stroke_width = 2.0
opacity = 0.92

[behavior]
lanes = 6
speed_px_per_sec = 185.0
max_on_screen = 60
click_through = true
"#
    }
}

/// Externalized single-locale UI copy loaded from `i18n.toml` (4 fields, Rule of 4).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OverlayLocale {
    pub idle_song: String,
    pub idle_lyric: String,
    pub waiting_status: String,
    pub requester_prefix: String,
}

/// Bilingual overlay copy bundle (`zh_cn` + `en`) parsed from TOML.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OverlayI18n {
    pub zh_cn: OverlayLocale,
    pub en: OverlayLocale,
}

impl OverlayI18n {
    pub const DEFAULT_TOML: &'static str = include_str!("../i18n.toml");

    pub fn from_toml_str(raw: &str) -> Result<Self, OverlayError> {
        toml::from_str(raw).map_err(|e| OverlayError::InvalidConfig(e.to_string()))
    }

    pub fn bundled() -> Result<Self, OverlayError> {
        Self::from_toml_str(Self::DEFAULT_TOML)
    }
}
