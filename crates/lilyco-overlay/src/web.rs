//! Universal zero-dependency transparent HTML5 `/overlay` renderer for OBS, Wayland/WebView,
//! Windows WebView2, macOS WKWebView, and mobile browsers.
//!
//! Supports `scroll` (danmaku lanes), `lyrics` (synced LRC HUD), and `hybrid` (both),
//! with URL query overrides (`?mode=scroll|lyrics|hybrid&lang=zh|en&opacity=0.9&font=24`)
//! and bilingual copy loaded from external `i18n.toml`.

#![forbid(unsafe_code)]

use crate::config::{DisplayMode, OverlayConfig, OverlayI18n};

const OVERLAY_HTML_TEMPLATE: &str = r##"<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Lilyco Floating Overlay</title>
  <style>
    * { box-sizing: border-box; }
    html, body {
      margin: 0; padding: 0; width: 100%; height: 100%;
      background: transparent; overflow: hidden;
      font-family: __FONT_FAMILY__;
      color: #f8fafc;
      user-select: none;
      pointer-events: none;
    }
    #danmaku-stage {
      position: fixed; inset: 0 0 110px 0;
      overflow: hidden; opacity: __OPACITY__;
    }
    .dm-item {
      position: absolute; left: 100%; white-space: nowrap;
      font-weight: 700; font-size: var(--dm-font, __FONT_SIZE__px);
      text-shadow: 0 2px 6px rgba(0,0,0,0.88), 0 0 2px rgba(0,0,0,0.95);
      will-change: transform;
    }
    #lyric-hud {
      position: fixed; left: 18px; bottom: 18px;
      display: inline-flex; align-items: center; gap: 14px;
      padding: 12px 18px; border-radius: 12px;
      background: rgba(18, 22, 20, 0.84); backdrop-filter: blur(14px);
      border: 1px solid rgba(62, 207, 142, 0.32);
      box-shadow: 0 10px 30px rgba(0,0,0,0.45);
      max-width: min(560px, calc(100vw - 36px));
    }
    .cover { width: 54px; height: 54px; border-radius: 8px; object-fit: cover; background: #1f2421; flex-shrink: 0; }
    .meta { min-width: 0; }
    .song { font-weight: 600; font-size: 15px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 420px; }
    .lrc { font-size: 14.5px; color: #3ecf8e; font-weight: 600; margin-top: 4px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 420px; }
    .sub { font-size: 12px; color: #9ca3af; margin-top: 3px; }
  </style>
</head>
<body>
  <div id="danmaku-stage"></div>
  <div id="lyric-hud">
    <img id="cover" class="cover" alt="" />
    <div class="meta">
      <div id="song" class="song"></div>
      <div id="lrc" class="lrc"></div>
      <div id="sub" class="sub"></div>
    </div>
  </div>
  <script>
    const I18N = __I18N_JSON__;
    const qs = new URLSearchParams(location.search);
    const langParam = (qs.get("lang") || navigator.language || "zh").toLowerCase();
    const t = langParam.startsWith("en") ? I18N.en : I18N.zh_cn;
    document.documentElement.lang = langParam.startsWith("en") ? "en" : "zh-CN";
    document.getElementById("song").textContent = t.idle_song;
    document.getElementById("lrc").textContent = t.idle_lyric;
    document.getElementById("sub").textContent = t.waiting_status;

    const mode = (qs.get("mode") || __DEFAULT_MODE__).toLowerCase();
    const lanes = Math.max(1, Number(qs.get("lanes") || __LANES__));
    const speed = Math.max(40, Number(qs.get("speed") || __SPEED__));
    const font = Number(qs.get("font") || __FONT_SIZE__);
    const stage = document.getElementById("danmaku-stage");
    const hud = document.getElementById("lyric-hud");
    document.documentElement.style.setProperty("--dm-font", font + "px");
    if (qs.get("opacity")) stage.style.opacity = qs.get("opacity");
    if (mode === "lyrics") stage.style.display = "none";
    if (mode === "scroll") hud.style.display = "none";

    const laneFreeAt = new Array(lanes).fill(0);
    function spawnDanmaku(text, sender, color) {
      if (mode === "lyrics" || !text) return;
      const now = performance.now();
      let lane = 0;
      for (let i = 0; i < lanes; i++) {
        if (laneFreeAt[i] <= now) { lane = i; break; }
        if (laneFreeAt[i] < laneFreeAt[lane]) lane = i;
      }
      const el = document.createElement("div");
      el.className = "dm-item";
      el.style.color = color || "#f8fafc";
      el.style.top = (16 + lane * (font * 1.45)) + "px";
      el.textContent = sender ? `${sender}: ${text}` : text;
      stage.appendChild(el);
      const totalDist = window.innerWidth + el.offsetWidth + 40;
      const durMs = Math.max(3500, (totalDist / speed) * 1000);
      laneFreeAt[lane] = now + Math.min(2800, durMs * 0.35);
      const anim = el.animate(
        [{ transform: "translateX(0px)" }, { transform: `translateX(-${totalDist}px)` }],
        { duration: durMs, easing: "linear" }
      );
      anim.onfinish = () => el.remove();
    }

    function activeLyric(raw, sec) {
      let best = "";
      for (const line of (raw || "").split("\n")) {
        const m = /^\[(\d{1,2}):(\d{2})(?:\.(\d{1,3}))?\](.*)$/.exec(line.trim());
        if (!m) continue;
        const ts = Number(m[1]) * 60 + Number(m[2]) + Number((m[3] || "0").padEnd(3, "0")) / 1000;
        const txt = m[4].trim();
        if (txt && ts <= sec + 0.3) best = txt;
      }
      return best;
    }

    const es = new EventSource(__EVENTS_PATH__);
    es.addEventListener("danmaku", (ev) => {
      try {
        const d = JSON.parse(ev.data);
        spawnDanmaku(d.text || d.msg, d.sender || d.user, d.style?.color || d.color);
      } catch {}
    });
    es.addEventListener("state", (ev) => {
      try {
        const s = JSON.parse(ev.data);
        const cur = s.current;
        document.getElementById("song").textContent = cur ? `${cur.track.name} — ${cur.track.artist}` : t.idle_song;
        document.getElementById("cover").src = cur?.track?.cover_url || "";
        const line = cur ? activeLyric(s.lyric, s.position_sec || 0) : "";
        document.getElementById("lrc").textContent = line || (cur ? "♪ …" : t.idle_lyric);
        const next = s.queue?.[0] ? ` · ${s.queue[0].track.name}` : "";
        document.getElementById("sub").textContent = cur ? `${t.requester_prefix}${cur.requester}${next}` : t.waiting_status;
      } catch {}
    });
  </script>
</body>
</html>"##;

/// Render a self-contained transparent HTML5 overlay page driven by an SSE `events_path`
/// (e.g. `/api/events`) emitting `state` (lyrics/song) and/or `danmaku` events.
pub fn render_web_overlay_html(config: &OverlayConfig, events_path: &str) -> String {
    let default_mode = match config.mode {
        DisplayMode::Scroll => "scroll",
        DisplayMode::Lyrics => "lyrics",
        DisplayMode::Hybrid => "hybrid",
    };
    let font_size = config.typography.font_size;
    let opacity = config.typography.opacity.clamp(0.1, 1.0);
    let lanes = config.behavior.lanes.max(1);
    let speed = config.behavior.speed_px_per_sec.max(40.0);
    let mode_js = serde_json::to_string(default_mode).unwrap_or_else(|_| "\"hybrid\"".to_string());
    let events_js =
        serde_json::to_string(events_path).unwrap_or_else(|_| "\"/api/events\"".to_string());
    let i18n_json = OverlayI18n::bundled()
        .ok()
        .and_then(|bundle| serde_json::to_string(&bundle).ok())
        .unwrap_or_else(|| "{}".to_string());

    OVERLAY_HTML_TEMPLATE
        .replace("__FONT_FAMILY__", &config.typography.font_family)
        .replace("__OPACITY__", &opacity.to_string())
        .replace("__FONT_SIZE__", &font_size.to_string())
        .replace("__DEFAULT_MODE__", &mode_js)
        .replace("__LANES__", &lanes.to_string())
        .replace("__SPEED__", &speed.to_string())
        .replace("__EVENTS_PATH__", &events_js)
        .replace("__I18N_JSON__", &i18n_json)
}
