//! Strongly-typed danmaku & lyric data models for `lilyco-overlay`.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// Spatial placement category for a floating danmaku message.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum DanmakuKind {
    #[default]
    Scroll,
    Top,
    Bottom,
    Notice,
}

/// Incoming danmaku item submitted by `lyblive`, `lilyco-music-studio`, or any bot/MCP tool.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DanmakuItem {
    pub id: u64,
    pub sender: String,
    pub text: String,
    pub style: DanmakuStyle,
}

/// Visual styling metadata for a single danmaku item.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DanmakuStyle {
    pub kind: DanmakuKind,
    pub color: String,
    pub badge: Option<String>,
    pub sticky_ms: u32,
}

impl Default for DanmakuStyle {
    fn default() -> Self {
        Self {
            kind: DanmakuKind::Scroll,
            color: "#f8fafc".into(),
            badge: None,
            sticky_ms: 4500,
        }
    }
}

/// Synchronized lyrics HUD payload.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LyricHud {
    pub title: String,
    pub subtitle: String,
    pub active_line: String,
    pub next_line: String,
}

/// Computed 2D render command emitted each frame by `DanmakuEngine::step`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RenderItem {
    pub id: u64,
    pub label: String,
    pub color: String,
    pub rect: RenderRect,
}

/// Frame position and opacity of a rendered danmaku item.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct RenderRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub opacity: f32,
}
