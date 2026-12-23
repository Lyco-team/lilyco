//! Deterministic, collision-free danmaku lane layout & frame stepper.
//! Pure Rust (`#![forbid(unsafe_code)]`), zero GUI dependencies — runs identically on
//! Linux, Windows, macOS, Android, iOS, OpenHarmony, and headless CI.

#![forbid(unsafe_code)]

use crate::{
    config::{OverlayConfig, OverlayError},
    model::{DanmakuItem, DanmakuKind, LyricHud, RenderItem, RenderRect},
};

#[derive(Debug, Clone, Copy)]
struct SlotMotion {
    lane: usize,
    x: f32,
    width: f32,
    remaining_sec: f32,
}

#[derive(Debug, Clone)]
struct ActiveSlot {
    item: DanmakuItem,
    motion: SlotMotion,
}

/// Core layout engine holding active danmaku tracks and current synced lyrics HUD.
#[derive(Debug, Clone)]
pub struct DanmakuEngine {
    config: OverlayConfig,
    slots: Vec<ActiveSlot>,
    lyric: LyricHud,
    next_id: u64,
}

impl DanmakuEngine {
    pub fn new(config: OverlayConfig) -> Self {
        Self {
            config,
            slots: Vec::new(),
            lyric: LyricHud::default(),
            next_id: 1,
        }
    }

    pub fn config(&self) -> &OverlayConfig {
        &self.config
    }

    pub fn lyric_hud(&self) -> &LyricHud {
        &self.lyric
    }

    pub fn set_lyric_hud(&mut self, hud: LyricHud) {
        self.lyric = hud;
    }

    pub fn active_count(&self) -> usize {
        self.slots.len()
    }

    /// Push a new danmaku item into a collision-free lane.
    /// Enforces `max_on_screen` anti-flood cap by evicting the oldest scroll slot when full.
    pub fn push(&mut self, mut item: DanmakuItem) -> Result<u64, OverlayError> {
        let trimmed = item.text.trim();
        if trimmed.is_empty() {
            return Err(OverlayError::InvalidPayload("danmaku text is empty".into()));
        }
        if item.id == 0 {
            item.id = self.next_id;
            self.next_id = self.next_id.saturating_add(1);
        }
        if self.slots.len() >= self.config.behavior.max_on_screen {
            if let Some(oldest) = self
                .slots
                .iter()
                .position(|s| s.item.style.kind == DanmakuKind::Scroll)
            {
                self.slots.remove(oldest);
            } else {
                self.slots.remove(0);
            }
        }

        let label = format_label(&item);
        let width = estimate_text_width(&label, self.config.typography.font_size);
        let lane = self.pick_lane(item.style.kind);
        let start_x = match item.style.kind {
            DanmakuKind::Scroll => self.config.bounds.width as f32 + 12.0,
            DanmakuKind::Top | DanmakuKind::Bottom | DanmakuKind::Notice => {
                ((self.config.bounds.width as f32) - width).max(16.0) * 0.5
            }
        };
        let remaining_sec = (item.style.sticky_ms.max(1500) as f32) / 1000.0;
        let id = item.id;
        self.slots.push(ActiveSlot {
            item,
            motion: SlotMotion {
                lane,
                x: start_x,
                width,
                remaining_sec,
            },
        });
        Ok(id)
    }

    /// Advance simulation by `dt_sec` and return the current frame's render items.
    pub fn step(&mut self, dt_sec: f32) -> Vec<RenderItem> {
        let dt = dt_sec.clamp(0.0, 0.25);
        let speed = self.config.behavior.speed_px_per_sec;
        for slot in &mut self.slots {
            match slot.item.style.kind {
                DanmakuKind::Scroll => slot.motion.x -= speed * dt,
                DanmakuKind::Top | DanmakuKind::Bottom | DanmakuKind::Notice => {
                    slot.motion.remaining_sec -= dt;
                }
            }
        }
        self.slots.retain(|slot| match slot.item.style.kind {
            DanmakuKind::Scroll => slot.motion.x + slot.motion.width > -24.0,
            DanmakuKind::Top | DanmakuKind::Bottom | DanmakuKind::Notice => {
                slot.motion.remaining_sec > 0.0
            }
        });

        let lane_height = self.config.typography.font_size * 1.45;
        let top_margin = self.config.bounds.margin_top as f32;
        let opacity = self.config.typography.opacity.clamp(0.1, 1.0);
        self.slots
            .iter()
            .map(|slot| RenderItem {
                id: slot.item.id,
                label: format_label(&slot.item),
                color: slot.item.style.color.clone(),
                rect: RenderRect {
                    x: slot.motion.x,
                    y: top_margin + (slot.motion.lane as f32) * lane_height,
                    width: slot.motion.width,
                    opacity,
                },
            })
            .collect()
    }

    /// Choose the lane with the most trailing horizontal clearance to prevent text overlap.
    fn pick_lane(&self, kind: DanmakuKind) -> usize {
        let total = self.config.behavior.lanes.max(1);
        if kind == DanmakuKind::Bottom {
            return total.saturating_sub(1);
        }
        let canvas_w = self.config.bounds.width as f32;
        let mut best_lane = 0;
        let mut best_clearance = f32::NEG_INFINITY;

        for lane in 0..total {
            let right_edge = self
                .slots
                .iter()
                .filter(|s| s.motion.lane == lane && s.item.style.kind == kind)
                .map(|s| s.motion.x + s.motion.width)
                .fold(f32::NEG_INFINITY, f32::max);
            if right_edge == f32::NEG_INFINITY {
                return lane;
            }
            let clearance = canvas_w - right_edge;
            if clearance > best_clearance {
                best_clearance = clearance;
                best_lane = lane;
            }
        }
        best_lane
    }
}

fn format_label(item: &DanmakuItem) -> String {
    let sender = item.sender.trim();
    match (&item.style.badge, sender.is_empty()) {
        (Some(badge), false) => format!("[{badge}] {sender}: {}", item.text.trim()),
        (Some(badge), true) => format!("[{badge}] {}", item.text.trim()),
        (None, false) => format!("{sender}: {}", item.text.trim()),
        (None, true) => item.text.trim().to_owned(),
    }
}

/// Fast CJK-aware width heuristic so layout works deterministically without FreeType/Pango.
fn estimate_text_width(text: &str, font_size: f32) -> f32 {
    let units: f32 = text
        .chars()
        .map(|c| if c.is_ascii() { 0.58 } else { 1.05 })
        .sum();
    (units * font_size + 28.0).max(font_size * 2.0)
}
