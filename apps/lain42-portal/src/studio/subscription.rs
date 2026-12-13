//! 订阅链接与分流生成：Clash / 面板短链 / 音乐会员源（兼容原版 lain42.top）。
//!
use axum::Json;
use axum::extract::Path;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;
use serde_json::json;
use std::sync::Arc;
use crate::routes::AppState;

use super::*;

// =========================================================================
// 订阅链接、音乐会员源、软件下载门控与客户端验签（兼容原版 lain42.top）
// =========================================================================

pub(crate) async fn proxy_clash_shortcut(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(token): Path<String>,
) -> Response {
    proxy_subscription(State(st), headers, Path((token, "clash".to_string()))).await
}

pub(crate) async fn proxy_panel_sub_shortcut(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(token): Path<String>,
) -> Response {
    proxy_subscription(State(st), headers, Path((token, "base64".to_string()))).await
}

pub(crate) struct PanelLiveSub {
    userinfo: Option<String>,
    user_uuid: Option<String>,
    metered_clash_line: Option<String>,
}

pub(crate) fn fetch_panel_live_sub(panel_url: &str) -> PanelLiveSub {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(4)))
        .build()
        .new_agent();
    let Ok(mut resp) = agent
        .get(panel_url)
        .header("User-Agent", "v2rayN/6.0")
        .call()
    else {
        return PanelLiveSub {
            userinfo: None,
            user_uuid: None,
            metered_clash_line: None,
        };
    };
    let mut userinfo = resp
        .headers()
        .get("subscription-userinfo")
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);
    if userinfo.is_none() {
        if let Ok(r2) = agent
            .get(panel_url)
            .header("User-Agent", "clash-verge/v2.2.3")
            .call()
        {
            userinfo = r2
                .headers()
                .get("subscription-userinfo")
                .and_then(|v| v.to_str().ok())
                .map(ToString::to_string);
        }
    }
    let mut user_uuid: Option<String> = None;
    let metered_clash_line = resp
        .body_mut()
        .read_to_string()
        .ok()
        .and_then(|raw| {
            let trimmed = raw.trim();
            let decoded_bytes = STANDARD
                .decode(trimmed)
                .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(trimmed))
                .ok()?;
            let decoded = String::from_utf8(decoded_bytes).ok()?;
            for line in decoded.lines() {
                if let Some(b64) = line.strip_prefix("vmess://") {
                    let b = STANDARD
                        .decode(b64.trim())
                        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(b64.trim()))
                        .ok()?;
                    let v: serde_json::Value = serde_json::from_slice(&b).ok()?;
                    let add = v.get("add").and_then(|x| x.as_str())?;
                    let port = v
                        .get("port")
                        .and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.parse().ok())))?;
                    let uuid = v.get("id").and_then(|x| x.as_str())?;
                    user_uuid = Some(uuid.to_string());
                    let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("/vmess");
                    let host = v.get("host").and_then(|x| x.as_str()).unwrap_or(add);
                    let tls = v.get("tls").and_then(|x| x.as_str()).unwrap_or("") == "tls";
                    return Some(format!(
                        "  - {{ name: \"⚡ 云枢主线 · 实时计费 (推荐)\", type: vmess, server: {add}, port: {port}, uuid: {uuid}, alterId: 0, cipher: auto, udp: true, tls: {tls}, network: ws, ws-opts: {{ path: {path}, headers: {{ Host: {host} }} }} }}\n"
                    ));
                }
            }
            None
        });
    PanelLiveSub {
        userinfo,
        user_uuid,
        metered_clash_line,
    }
}

pub(crate) fn parse_iso_to_unix(iso: &str) -> Option<i64> {
    // Parse "YYYY-MM-DDTHH:MM:SS..." (UTC) using Howard Hinnant days-from-civil algorithm
    let b = iso.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let y: i64 = iso.get(0..4)?.parse().ok()?;
    let m: i64 = iso.get(5..7)?.parse().ok()?;
    let d: i64 = iso.get(8..10)?.parse().ok()?;
    let hh: i64 = iso.get(11..13)?.parse().ok()?;
    let mm: i64 = iso.get(14..16)?.parse().ok()?;
    let ss: i64 = iso.get(17..19)?.parse().ok()?;
    let yr = y - if m <= 2 { 1 } else { 0 };
    let era = if yr >= 0 { yr } else { yr - 399 } / 400;
    let yoe = yr - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + hh * 3600 + mm * 60 + ss)
}

pub(crate) const METERED_PROXY_NAME: &str = "⚡ 云枢主线 · 实时计费 (推荐)";
pub(crate) const STABLE_GROUP: &str = "🛡️ 稳定优先";
pub(crate) const AUTO_GROUP: &str = "LYCO-Auto";
pub(crate) const GAME_GROUP: &str = "🇰🇷 韩国游戏 · 固定韩国出口";
pub(crate) const MOBILE_GROUP: &str = "📱 手机稳定 TCP";
pub(crate) const ACADEMIC_GROUP: &str = "📚 学术文献 · 校园网直连";
pub(crate) const CLASH_HEALTHCHECK: &str = "url: https://www.gstatic.com/generate_204, expected-status: 204, interval: 240, timeout: 6500, max-failed-times: 2, lazy: false";

/// Clash proxy entries. `{CRED}` is replaced with the subscriber's panel
/// UUID/password. WebSocket paths stay literal on purpose: they belong to the
/// node, not to the user, so rewriting them with the user UUID makes every WS
/// handshake fail with `bad path`.
pub(crate) const CLASH_PROXY_LINES: &[&str] = &[
    r#"  - { name: "🇰🇷 韩国首尔 · AnyTLS 极速", type: anytls, server: 43.108.96.128, port: 46462, password: {CRED}, sni: www.bing.com, skip-cert-verify: true, udp: true }"#,
    r#"  - { name: "🇰🇷 韩国首尔 · VLESS 专线", type: vless, server: 43.108.96.128, port: 443, uuid: {CRED}, udp: true, tls: true, flow: xtls-rprx-vision, client-fingerprint: chrome, servername: apple.com, reality-opts: { public-key: 6wq54dJFy1fLskAQq1wl99afSQI8-j3LaMHIOvMBSm4, short-id: 293b1096 } }"#,
    r#"  - { name: "🇰🇷 韩国首尔 · VMess WS", type: vmess, server: 43.108.96.128, port: 2052, uuid: {CRED}, alterId: 0, cipher: auto, udp: true, tls: false, network: ws, ws-opts: { path: /f15f4aa6-e908-4f6a-b539-f5a8bdc1ad66-vm, headers: { Host: www.bing.com } } }"#,
    r#"  - { name: "🇰🇷 韩国首尔 · TUIC v5 极速", type: tuic, server: 43.108.96.128, port: 58781, uuid: {CRED}, password: {CRED}, sni: www.bing.com, alpn: [h3], skip-cert-verify: true, udp-relay-mode: native, congestion-controller: bbr }"#,
    r#"  - { name: "🇰🇷 韩国首尔 · Hysteria2", type: hysteria2, server: 43.108.96.128, port: 64581, password: {CRED}, sni: www.bing.com, alpn: [h3], up: "50 Mbps", down: "200 Mbps", skip-cert-verify: true }"#,
    r#"  - { name: "🇰🇷 韩国二 · VLESS 中转", type: vless, server: 43.108.97.29, port: 51215, uuid: 3200e506-fc3e-4df2-b196-ebb54c8e7894, udp: true, tls: true, flow: xtls-rprx-vision, client-fingerprint: chrome, servername: apple.com, dialer-proxy: "🇰🇷 韩国首尔 · VLESS 专线", reality-opts: { public-key: s-tFxsSP3k0Jdb_B_ZJALBG67Hozc5g3Njx7CWTSyG4, short-id: 5d10928b } }"#,
    r#"  - { name: "🇦🇺 澳大利亚悉尼 · AnyTLS 极速", type: anytls, server: 13.236.116.49, port: 34657, password: {CRED}, sni: www.bing.com, skip-cert-verify: true, udp: true }"#,
    r#"  - { name: "🇦🇺 澳大利亚悉尼 · VLESS 专线", type: vless, server: 13.236.116.49, port: 32549, uuid: {CRED}, udp: true, tls: true, flow: xtls-rprx-vision, client-fingerprint: chrome, servername: apple.com, reality-opts: { public-key: drsVOt3moGRJSi5XJ1HXdDcyxUnL0dt9_L5-XSgEGlc, short-id: 59baa9e3 } }"#,
    r#"  - { name: "🇦🇺 澳大利亚悉尼 · TUIC v5", type: tuic, server: 13.236.116.49, port: 19893, uuid: {CRED}, password: {CRED}, sni: www.bing.com, alpn: [h3], skip-cert-verify: true, udp-relay-mode: native, congestion-controller: bbr }"#,
    r#"  - { name: "🇦🇺 澳大利亚悉尼 · Hysteria2", type: hysteria2, server: 13.236.116.49, port: 27739, password: {CRED}, sni: www.bing.com, alpn: [h3], up: "50 Mbps", down: "200 Mbps", skip-cert-verify: true }"#,
    r#"  - { name: "🇦🇺 澳大利亚悉尼 · VMess WS", type: vmess, server: 13.236.116.49, port: 12360, uuid: {CRED}, alterId: 0, cipher: auto, udp: true, tls: false, network: ws, ws-opts: { path: /244022a3-0176-4409-95f2-72a4fbc6d800-vm, headers: { Host: www.bing.com } } }"#,
    r#"  - { name: "🇵🇭 菲律宾马尼拉 · AnyTLS 极速", type: anytls, server: 8.220.186.171, port: 42596, password: {CRED}, sni: www.bing.com, skip-cert-verify: true, udp: true }"#,
    r#"  - { name: "🇵🇭 菲律宾马尼拉 · VLESS 专线", type: vless, server: 8.220.186.171, port: 12360, uuid: {CRED}, udp: true, tls: true, flow: xtls-rprx-vision, client-fingerprint: chrome, servername: apple.com, reality-opts: { public-key: -5ZOXIcqFgL8_sqASL3VaJ8XFiGKQXT1D4iLYNDsTgs, short-id: b4e1150a } }"#,
    r#"  - { name: "🇵🇭 菲律宾马尼拉 · TUIC v5", type: tuic, server: 8.220.186.171, port: 15913, uuid: {CRED}, password: {CRED}, sni: www.bing.com, alpn: [h3], skip-cert-verify: true, udp-relay-mode: native, congestion-controller: bbr }"#,
    r#"  - { name: "🇵🇭 菲律宾马尼拉 · Hysteria2", type: hysteria2, server: 8.220.186.171, port: 57782, password: {CRED}, sni: www.bing.com, alpn: [h3], up: "50 Mbps", down: "200 Mbps", skip-cert-verify: true }"#,
    r#"  - { name: "🇵🇭 菲律宾马尼拉 · VMess WS", type: vmess, server: 8.220.186.171, port: 8880, uuid: {CRED}, alterId: 0, cipher: auto, udp: true, tls: false, network: ws, ws-opts: { path: /dafe41d4-1f78-4527-9f7e-d080a47ba577-vm, headers: { Host: www.bing.com } } }"#,
    r#"  - { name: "🇺🇸 美国洛杉矶 · AnyTLS 极速", type: anytls, server: 107.174.95.132, port: 34657, password: {CRED}, sni: www.bing.com, skip-cert-verify: true, udp: true }"#,
    r#"  - { name: "🇺🇸 美国洛杉矶 · VLESS 专线", type: vless, server: 107.174.95.132, port: 443, uuid: {CRED}, udp: true, tls: true, flow: xtls-rprx-vision, client-fingerprint: chrome, servername: apple.com, reality-opts: { public-key: n0Y80pUPw0QuX347DbsgS2nbSEMFy2BoqylSMks2qgw, short-id: a94d2d17 } }"#,
    r#"  - { name: "🇺🇸 美国洛杉矶 · TUIC v5", type: tuic, server: 107.174.95.132, port: 24062, uuid: {CRED}, password: {CRED}, sni: www.bing.com, alpn: [h3], skip-cert-verify: true, udp-relay-mode: native, congestion-controller: bbr }"#,
    r#"  - { name: "🇺🇸 美国洛杉矶 · Hysteria2", type: hysteria2, server: 107.174.95.132, port: 51466, password: {CRED}, sni: www.bing.com, alpn: [h3], up: "50 Mbps", down: "200 Mbps", skip-cert-verify: true }"#,
    r#"  - { name: "🇺🇸 美国洛杉矶 · VMess WS", type: vmess, server: 107.174.95.132, port: 2052, uuid: {CRED}, alterId: 0, cipher: auto, udp: true, tls: false, network: ws, ws-opts: { path: /9e9c28ca-1afd-4584-84e8-2d37b2737447-vm, headers: { Host: www.bing.com } } }"#,
    r#"  - { name: "🇺🇸 美国西雅图 · Hysteria2", type: hysteria2, server: 107.174.11.33, port: 51466, password: {CRED}, sni: www.bing.com, alpn: [h3], up: "50 Mbps", down: "200 Mbps", skip-cert-verify: true }"#,
    r#"  - { name: "🇺🇸 美国西雅图 · TUIC", type: tuic, server: 107.174.11.33, port: 24062, uuid: {CRED}, password: {CRED}, sni: www.bing.com, alpn: [h3], skip-cert-verify: true, udp-relay-mode: native, congestion-controller: bbr }"#,
    r#"  - { name: "🇺🇸 美国西雅图 · AnyTLS", type: anytls, server: 107.174.11.33, port: 26983, password: {CRED}, sni: www.bing.com, skip-cert-verify: true, udp: true, dialer-proxy: "🇵🇭 菲律宾马尼拉 · VLESS 专线" }"#,
    r#"  - { name: "🇺🇸 美国西雅图 · VLESS 专线", type: vless, server: 107.174.11.33, port: 32549, uuid: {CRED}, udp: true, tls: true, flow: xtls-rprx-vision, client-fingerprint: chrome, servername: apple.com, reality-opts: { public-key: UECDs9_eQZwo6nlF7l1nw5gGJRaV-reXsX88yKL00TA, short-id: 1c66dccd } }"#,
    r#"  - { name: "🇺🇸 美国西雅图 · VMess WS", type: vmess, server: 107.174.11.33, port: 8080, uuid: {CRED}, alterId: 0, cipher: auto, udp: true, tls: false, network: ws, ws-opts: { path: /67b84bf3-b69a-482b-95a9-769640b5e4b3-vm, headers: { Host: www.bing.com } } }"#,
    r#"  - { name: "🇩🇪 德国法兰克福 · AnyTLS", type: anytls, server: 217.216.188.167, port: 25395, password: 4470b15f-953e-4820-9145-fbc2bf606537, sni: www.bing.com, skip-cert-verify: true, udp: true, dialer-proxy: "🇦🇺 澳大利亚悉尼 · VLESS 专线" }"#,
];

pub(crate) const CLASH_PREAMBLE: &str = "port: 7890\nsocks-port: 7891\nallow-lan: false\nmode: rule\nlog-level: info\nunified-delay: true\ntcp-concurrent: true\nkeep-alive-interval: 15\n";

pub(crate) const CLASH_RULES: &str = r#"rules:
  - IP-CIDR,127.0.0.0/8,DIRECT,no-resolve
  - IP-CIDR,10.0.0.0/8,DIRECT,no-resolve
  - IP-CIDR,172.16.0.0/12,DIRECT,no-resolve
  - IP-CIDR,192.168.0.0/16,DIRECT,no-resolve
  - IP-CIDR,100.64.0.0/10,DIRECT,no-resolve
  - DOMAIN-SUFFIX,edu.cn,DIRECT
  - DOMAIN-SUFFIX,ac.cn,DIRECT
  - DOMAIN-SUFFIX,gov.cn,DIRECT
  - DOMAIN-SUFFIX,cnki.net,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,cnki.com.cn,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,wanfangdata.com.cn,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,cqvip.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,chaoxing.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,duxiu.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,sslibrary.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,ncpssd.org,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,nstl.gov.cn,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,sciengine.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,carsi.edu.cn,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,elsevier.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,sciencedirect.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,scopus.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,springer.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,springerlink.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,nature.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,ieee.org,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,wiley.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,webofscience.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,webofknowledge.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,clarivate.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,acs.org,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,rsc.org,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,tandfonline.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,jstor.org,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,oup.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,cambridge.org,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,sagepub.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,proquest.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,ebscohost.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,nih.gov,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,mdpi.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,arxiv.org,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,acm.org,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,aps.org,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,aip.org,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,science.org,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,cell.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,thelancet.com,📚 学术文献 · 校园网直连
  - DOMAIN-SUFFIX,cn,DIRECT
  - GEOIP,CN,DIRECT
  - MATCH,PROXY
"#;

/// Generic subscription URIs for v2rayN / Karing / Shadowrocket.
pub(crate) const URI_LINES: &[&str] = &[
    "anytls://{CRED}@43.108.96.128:46462?sni=www.bing.com&insecure=1#%F0%9F%87%B0%F0%9F%87%B7%20KR%20AnyTLS",
    "vless://{CRED}@43.108.96.128:443?encryption=none&security=reality&sni=apple.com&fp=chrome&pbk=6wq54dJFy1fLskAQq1wl99afSQI8-j3LaMHIOvMBSm4&sid=293b1096&type=tcp&flow=xtls-rprx-vision#%F0%9F%87%B0%F0%9F%87%B7%20KR%20VLESS",
    "hysteria2://{CRED}@43.108.96.128:64581?sni=www.bing.com&alpn=h3&insecure=1#%F0%9F%87%B0%F0%9F%87%B7%20KR%20Hysteria2",
    "tuic://{CRED}:{CRED}@43.108.96.128:58781?sni=www.bing.com&alpn=h3&insecure=1&congestion_control=bbr&udp_relay_mode=native#%F0%9F%87%B0%F0%9F%87%B7%20KR%20TUIC",
    "anytls://{CRED}@13.236.116.49:34657?sni=www.bing.com&insecure=1#%F0%9F%87%A6%F0%9F%87%BA%20AU%20AnyTLS",
    "vless://{CRED}@13.236.116.49:32549?encryption=none&security=reality&sni=apple.com&fp=chrome&pbk=drsVOt3moGRJSi5XJ1HXdDcyxUnL0dt9_L5-XSgEGlc&sid=59baa9e3&type=tcp&flow=xtls-rprx-vision#%F0%9F%87%A6%F0%9F%87%BA%20AU%20VLESS",
    "anytls://{CRED}@8.220.186.171:42596?sni=www.bing.com&insecure=1#%F0%9F%87%B5%F0%9F%87%AD%20PH%20AnyTLS",
    "vless://{CRED}@8.220.186.171:12360?encryption=none&security=reality&sni=apple.com&fp=chrome&pbk=-5ZOXIcqFgL8_sqASL3VaJ8XFiGKQXT1D4iLYNDsTgs&sid=b4e1150a&type=tcp&flow=xtls-rprx-vision#%F0%9F%87%B5%F0%9F%87%AD%20PH%20VLESS",
    "anytls://{CRED}@107.174.95.132:34657?sni=www.bing.com&insecure=1#%F0%9F%87%BA%F0%9F%87%B8%20US%20AnyTLS",
    "vless://{CRED}@107.174.95.132:443?encryption=none&security=reality&sni=apple.com&fp=chrome&pbk=n0Y80pUPw0QuX347DbsgS2nbSEMFy2BoqylSMks2qgw&sid=a94d2d17&type=tcp&flow=xtls-rprx-vision#%F0%9F%87%BA%F0%9F%87%B8%20US%20VLESS",
];

pub(crate) fn clash_group(name: &str, kind: &str, extra: &str, members: &[&str]) -> String {
    let list = members
        .iter()
        .map(|m| format!("\"{m}\""))
        .collect::<Vec<_>>()
        .join(", ");
    if extra.is_empty() {
        format!("  - {{ name: \"{name}\", type: {kind}, proxies: [{list}] }}\n")
    } else {
        format!("  - {{ name: \"{name}\", type: {kind}, {extra}, proxies: [{list}] }}\n")
    }
}

pub(crate) async fn proxy_subscription(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((token, mut format)): Path<(String, String)>,
) -> Response {
    let ent = match st.db.studio_find_active_proxy_by_token(&token).await {
        Ok(Some(v)) => v,
        _ => return (StatusCode::NOT_FOUND, "无效或已过期的代理订阅令牌").into_response(),
    };
    let meta_val: serde_json::Value = serde_json::from_str(&ent.2).unwrap_or_default();
    let meta_gb = meta_val
        .get("traffic_gb")
        .and_then(|v| v.as_u64())
        .filter(|&gb| gb > 0);
    let fallback_gb: u64 = match ent.1.as_str() {
        "proxy_1m_1g" => 10,
        "proxy_6m" => 40,
        "proxy_1y_15g" => 120,
        "proxy_1y_140g" => 480,
        "proxy_1m" => 100,
        "proxy_15_3m" => 300,
        "proxy_15_1y" => 1200,
        "proxy_1m_220g" => 220,
        "proxy_3m" => 660,
        "proxy_1y" => 2640,
        "proxy_3y" => 7920,
        "proxy_pro_1m" => 1000,
        "proxy_pro_3m" => 3000,
        "proxy_pro_1y" => 12000,
        "proxy_pro_3y" => 36000,
        _ => 100,
    };
    let total_bytes: u64 = meta_gb.unwrap_or(fallback_gb) * 1024 * 1024 * 1024;
    let fallback_expire: i64 = meta_val
        .get("expires_at")
        .and_then(|v| v.as_str())
        .and_then(parse_iso_to_unix)
        .unwrap_or(1893456000);

    // Sync real live traffic usage + personal metered node from Server A proxy-panel when linked
    let panel_url = meta_val
        .get("sub_url")
        .and_then(|v| v.as_str())
        .filter(|u| u.contains("lain42.top/panel/api/sub/"))
        .map(ToString::to_string);
    let panel_url = match panel_url {
        Some(u) => Some(u),
        None => st.db.studio_find_user_panel_sub_url(&ent.0).await.ok().flatten(),
    };
    let live_panel = if let Some(url) = panel_url {
        tokio::task::spawn_blocking(move || fetch_panel_live_sub(&url))
            .await
            .unwrap_or(PanelLiveSub {
                userinfo: None,
                user_uuid: None,
                metered_clash_line: None,
            })
    } else {
        PanelLiveSub {
            userinfo: None,
            user_uuid: None,
            metered_clash_line: None,
        }
    };

    let userinfo = live_panel
        .userinfo
        .unwrap_or_else(|| format!("upload=0; download=0; total={total_bytes}; expire={fallback_expire}"));
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if format.eq_ignore_ascii_case("base64")
        && (ua.contains("clash")
            || ua.contains("mihomo")
            || ua.contains("stash")
            || ua.contains("flclash")
            || ua.contains("verge"))
        && !ua.contains("v2ray")
        && !ua.contains("shadowrocket")
        && !ua.contains("karing")
        && !ua.contains("nekobox")
    {
        format = "clash".to_string();
    }
    if format.eq_ignore_ascii_case("clash") || format.eq_ignore_ascii_case("yaml") {
        let cred = live_panel
            .user_uuid
            .as_deref()
            .unwrap_or("f15f4aa6-e908-4f6a-b539-f5a8bdc1ad66");
        let mut proxies = String::new();
        for line in CLASH_PROXY_LINES {
            proxies.push_str(&line.replace("{CRED}", cred));
            proxies.push('\n');
        }
        if let Some(metered) = live_panel.metered_clash_line.as_deref() {
            proxies.push_str(metered);
        }

        let mut yaml = String::new();
        yaml.push_str(&format!("# LYCO Connect · {}\n", ent.0));
        yaml.push_str(CLASH_PREAMBLE);
        yaml.push_str("proxies:\n");
        yaml.push_str(&proxies);
        yaml.push_str("proxy-groups:\n");

        let mut root: Vec<&str> = vec![
            STABLE_GROUP,
            AUTO_GROUP,
            GAME_GROUP,
            MOBILE_GROUP,
            "🇰🇷 韩国 · 手动选择",
            "🇦🇺 澳大利亚 · 手动选择",
            "🇵🇭 菲律宾 · 手动选择",
            "🇺🇸 美国 · 手动选择",
            "🇩🇪 德国 · 手动选择",
        ];
        if live_panel.metered_clash_line.is_some() {
            root.push(METERED_PROXY_NAME);
        }
        yaml.push_str(&clash_group("PROXY", "select", "", &root));
        yaml.push_str(&clash_group(
            STABLE_GROUP,
            "fallback",
            CLASH_HEALTHCHECK,
            &[
                "🇦🇺 澳大利亚悉尼 · VLESS 专线",
                "🇵🇭 菲律宾马尼拉 · VLESS 专线",
                "🇺🇸 美国洛杉矶 · VLESS 专线",
                "🇺🇸 美国西雅图 · VLESS 专线",
                "🇰🇷 韩国首尔 · VLESS 专线",
            ],
        ));
        yaml.push_str(&clash_group(
            AUTO_GROUP,
            "url-test",
            "url: https://www.gstatic.com/generate_204, expected-status: 204, interval: 180, tolerance: 50, lazy: true",
            &[
                "🇰🇷 韩国首尔 · AnyTLS 极速",
                "🇰🇷 韩国首尔 · VLESS 专线",
                "🇦🇺 澳大利亚悉尼 · AnyTLS 极速",
                "🇦🇺 澳大利亚悉尼 · VLESS 专线",
                "🇵🇭 菲律宾马尼拉 · AnyTLS 极速",
                "🇵🇭 菲律宾马尼拉 · VLESS 专线",
                "🇺🇸 美国洛杉矶 · AnyTLS 极速",
                "🇺🇸 美国洛杉矶 · VLESS 专线",
            ],
        ));
        yaml.push_str(&clash_group(
            GAME_GROUP,
            "select",
            "",
            &[
                "🇰🇷 韩国首尔 · AnyTLS 极速",
                "🇰🇷 韩国首尔 · VMess WS",
                "🇰🇷 韩国首尔 · VLESS 专线",
                "🇰🇷 韩国首尔 · TUIC v5 极速",
                "🇰🇷 韩国首尔 · Hysteria2",
            ],
        ));
        yaml.push_str(&clash_group(
            MOBILE_GROUP,
            "fallback",
            CLASH_HEALTHCHECK,
            &[
                "🇦🇺 澳大利亚悉尼 · VLESS 专线",
                "🇵🇭 菲律宾马尼拉 · VLESS 专线",
                "🇺🇸 美国洛杉矶 · VLESS 专线",
                "🇰🇷 韩国首尔 · AnyTLS 极速",
                "🇰🇷 韩国首尔 · VLESS 专线",
            ],
        ));
        yaml.push_str(&clash_group(ACADEMIC_GROUP, "select", "", &["DIRECT", "PROXY"]));
        yaml.push_str(&clash_group(
            "🇰🇷 韩国 · 手动选择",
            "select",
            "",
            &[
                "🇰🇷 韩国首尔 · AnyTLS 极速",
                "🇰🇷 韩国首尔 · VLESS 专线",
                "🇰🇷 韩国首尔 · VMess WS",
                "🇰🇷 韩国首尔 · TUIC v5 极速",
                "🇰🇷 韩国首尔 · Hysteria2",
                "🇰🇷 韩国二 · VLESS 中转",
            ],
        ));
        yaml.push_str(&clash_group(
            "🇦🇺 澳大利亚 · 手动选择",
            "select",
            "",
            &[
                "🇦🇺 澳大利亚悉尼 · AnyTLS 极速",
                "🇦🇺 澳大利亚悉尼 · VLESS 专线",
                "🇦🇺 澳大利亚悉尼 · TUIC v5",
                "🇦🇺 澳大利亚悉尼 · Hysteria2",
                "🇦🇺 澳大利亚悉尼 · VMess WS",
            ],
        ));
        yaml.push_str(&clash_group(
            "🇵🇭 菲律宾 · 手动选择",
            "select",
            "",
            &[
                "🇵🇭 菲律宾马尼拉 · AnyTLS 极速",
                "🇵🇭 菲律宾马尼拉 · VLESS 专线",
                "🇵🇭 菲律宾马尼拉 · TUIC v5",
                "🇵🇭 菲律宾马尼拉 · Hysteria2",
                "🇵🇭 菲律宾马尼拉 · VMess WS",
            ],
        ));
        yaml.push_str(&clash_group(
            "🇺🇸 美国 · 手动选择",
            "select",
            "",
            &[
                "🇺🇸 美国洛杉矶 · AnyTLS 极速",
                "🇺🇸 美国洛杉矶 · VLESS 专线",
                "🇺🇸 美国洛杉矶 · TUIC v5",
                "🇺🇸 美国洛杉矶 · Hysteria2",
                "🇺🇸 美国西雅图 · Hysteria2",
                "🇺🇸 美国西雅图 · TUIC",
                "🇺🇸 美国西雅图 · AnyTLS",
                "🇺🇸 美国西雅图 · VLESS 专线",
            ],
        ));
        yaml.push_str(&clash_group(
            "🇩🇪 德国 · 手动选择",
            "select",
            "",
            &["🇩🇪 德国法兰克福 · AnyTLS"],
        ));
        yaml.push_str(CLASH_RULES);
        (
            [
                (header::CONTENT_TYPE, "text/yaml; charset=utf-8"),
                (
                    header::HeaderName::from_static("subscription-userinfo"),
                    userinfo.as_str(),
                ),
            ],
            yaml,
        )
            .into_response()
    } else {
        let cred = live_panel
            .user_uuid
            .as_deref()
            .unwrap_or("f15f4aa6-e908-4f6a-b539-f5a8bdc1ad66");
        let mut raw = String::new();
        for line in URI_LINES {
            raw.push_str(&line.replace("{CRED}", cred));
            raw.push('\n');
        }
        (
            [
                (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
                (
                    header::HeaderName::from_static("subscription-userinfo"),
                    userinfo.as_str(),
                ),
            ],
            STANDARD.encode(raw.as_bytes()),
        )
            .into_response()
    }
}

pub(crate) async fn music_subscription(
    State(st): State<Arc<AppState>>,
    Path(key): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let (username, product, _) = st
        .db
        .studio_find_active_entitlement_by_key(&key)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .filter(|(_, p, _)| p.starts_with("music_"))
        .ok_or_else(|| err(StatusCode::FORBIDDEN, "无效或已过期的音乐会员订阅令牌"))?;
    Ok(Json(json!({
        "ok": true,
        "username": username,
        "product": product,
        "client": "LX Music / Lyco Music",
        "sources": ["kw", "kg", "tx", "wy", "mg"],
        "sync_enabled": true
    })))
}

