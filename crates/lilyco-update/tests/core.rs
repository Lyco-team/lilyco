//! 不联网的单元测试：清单解析与规范 JSON、版本比较、主机白名单、sha256。

use lilyco_update::manifest::{Asset, Manifest};
use lilyco_update::{check, sha256_hex, Trust, UpdateError, UpdateStatus};

fn manifest_json(version: &str) -> String {
    format!(
        r#"{{
          "version": "{version}",
          "notes_url": "https://example.com/notes",
          "assets": [
            {{"platform": "linux-x64", "url": "https://dl.example.com/app-linux.tar.gz",
              "sha256": "{sha}", "size": 1234}}
          ]
        }}"#,
        sha = "a".repeat(64)
    )
}

#[test]
fn parses_valid_manifest() {
    let m = Manifest::parse(&manifest_json("1.2.3")).unwrap();
    assert_eq!(m.version, "1.2.3");
    let a = m.asset_for("linux-x64").unwrap();
    assert_eq!(a.size, Some(1234));
    assert!(m.asset_for("windows-x64").is_none());
}

#[test]
fn rejects_bad_manifests() {
    // 非语义版本
    let err = Manifest::parse(&manifest_json("not-a-version")).unwrap_err();
    assert!(matches!(err, UpdateError::BadManifest(_)), "{err}");
    // 未知字段（deny_unknown_fields）
    let extra = manifest_json("1.0.0").replace("\"assets\"", "\"extra\": 1, \"assets\"");
    assert!(Manifest::parse(&extra).is_err());
    // 空资产
    let empty = r#"{"version":"1.0.0","assets":[]}"#;
    assert!(matches!(
        Manifest::parse(empty),
        Err(UpdateError::BadManifest(_))
    ));
    // 非 https 地址
    let plain = manifest_json("1.0.0").replace("https://dl.example.com", "http://dl.example.com");
    assert!(matches!(
        Manifest::parse(&plain),
        Err(UpdateError::UntrustedHost { .. })
    ));
    // 校验和不是 64 位十六进制
    let short = manifest_json("1.0.0").replace(&"a".repeat(64), "abc");
    assert!(matches!(
        Manifest::parse(&short),
        Err(UpdateError::BadManifest(_))
    ));
}

#[test]
fn canonical_json_is_stable_across_key_order() {
    let a = Manifest::parse(&manifest_json("1.0.0")).unwrap();
    // 交换 version 与 assets 的顺序，语义相同
    let reordered = format!(
        r#"{{"assets":[{{"sha256":"{sha}","url":"https://dl.example.com/app-linux.tar.gz",
          "platform":"linux-x64","size":1234}}],
          "notes_url":"https://example.com/notes","version":"1.0.0"}}"#,
        sha = "a".repeat(64)
    );
    let b = Manifest::parse(&reordered).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.canonical_json(), b.canonical_json());
}

#[test]
fn version_check_is_semantic() {
    let m = Manifest::parse(&manifest_json("0.5.21")).unwrap();
    assert!(matches!(
        check("0.5.20", m.clone()).unwrap(),
        UpdateStatus::Available { .. }
    ));
    // 数字比较，不是字典序
    let m9 = Manifest::parse(&manifest_json("0.5.9")).unwrap();
    assert!(matches!(
        check("0.5.20", m9).unwrap(),
        UpdateStatus::UpToDate { .. }
    ));
    // 同版本 / 更旧清单
    let same = Manifest::parse(&manifest_json("0.5.21")).unwrap();
    assert!(!check("0.5.21", same).unwrap().is_available());
    let old = Manifest::parse(&manifest_json("0.5.20")).unwrap();
    assert!(
        !check("v0.5.21", old).unwrap().is_available(),
        "v 前缀也能比"
    );
    // 预发布小于正式版
    let rc = Manifest::parse(&manifest_json("0.6.0-rc1")).unwrap();
    assert!(!check("0.6.0", rc).unwrap().is_available());
    let rc = Manifest::parse(&manifest_json("0.6.0-rc1")).unwrap();
    assert!(check("0.5.21", rc).unwrap().is_available());
}

#[test]
fn trust_checks_https_and_hosts() {
    let t = Trust::new(["example.com", "github.com"]);
    assert!(t.check_url("https://example.com/a/b?c=1").is_ok());
    assert!(t.check_url("https://sub.example.com/a").is_ok(), "子域允许");
    assert!(t.check_url("https://github.com/x").is_ok());
    // http 不行
    assert!(matches!(
        t.check_url("http://example.com/a"),
        Err(UpdateError::UntrustedHost { .. })
    ));
    // 其他主机不行
    assert!(matches!(
        t.check_url("https://evil.com/example.com"),
        Err(UpdateError::UntrustedHost { .. })
    ));
    // 后缀伪装：notexample.com 不是 example.com 的子域
    assert!(matches!(
        t.check_url("https://notexample.com/a"),
        Err(UpdateError::UntrustedHost { .. })
    ));
    // 端口与 userinfo 不影响主机判断
    assert!(t.check_url("https://user@example.com:8443/a").is_ok());
    // 空白名单只要求 https
    let open = Trust::default();
    assert!(open.check_url("https://anything.example/a").is_ok());
}

#[test]
fn sha256_matches_known_vector() {
    // sha256("abc")
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn platform_id_is_non_empty() {
    let p = lilyco_update::platform_id();
    assert!(p.contains('-'), "{p}");
}

#[test]
fn asset_roundtrip() {
    let a = Asset {
        platform: "linux-x64".into(),
        url: "https://x.example/f".into(),
        sha256: "b".repeat(64),
        size: None,
    };
    let json = serde_json::to_string(&a).unwrap();
    let back: Asset = serde_json::from_str(&json).unwrap();
    assert_eq!(a, back);
}

#[test]
fn manifest_signature_roundtrip() {
    use ed25519_dalek::{Signer, SigningKey};

    let m = Manifest::parse(&manifest_json("1.0.0")).unwrap();
    // 测试专用密钥：只验证「验签逻辑对不对」，与任何真实发布密钥无关。
    let sk = SigningKey::from_bytes(&[7u8; 32]);
    let sig = sk.sign(m.canonical_json().as_bytes()).to_bytes();
    let trust = Trust::default().with_signing_key(sk.verifying_key().to_bytes());
    assert!(trust.verify_manifest(&m, &sig).is_ok());

    // 清单被篡改 → 失败
    let mut tampered = m.clone();
    tampered.version = "1.0.1".into();
    assert_eq!(
        trust.verify_manifest(&tampered, &sig),
        Err(UpdateError::SignatureInvalid)
    );

    // 换了公钥 → 失败
    let other = SigningKey::from_bytes(&[8u8; 32]);
    let trust2 = Trust::default().with_signing_key(other.verifying_key().to_bytes());
    assert_eq!(
        trust2.verify_manifest(&m, &sig),
        Err(UpdateError::SignatureInvalid)
    );

    // 签名长度不对 → 失败
    assert_eq!(
        trust.verify_manifest(&m, &sig[..32]),
        Err(UpdateError::SignatureInvalid)
    );

    // 没配置公钥 → 显式的不验签模式
    assert!(Trust::default().verify_manifest(&m, &sig).is_ok());
}

#[test]
fn verify_bytes_checks_sha256_in_memory() {
    let a = Asset {
        platform: "linux-x64".into(),
        url: "https://x.example/f".into(),
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        size: Some(3),
    };
    assert!(lilyco_update::verify_bytes(b"abc", &a).is_ok());
    assert!(matches!(
        lilyco_update::verify_bytes(b"abd", &a),
        Err(UpdateError::ChecksumMismatch { .. })
    ));
}

#[cfg(feature = "std")]
#[test]
fn cache_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let cache = lilyco_update::Cache::new(dir.path().join("update"));
    let url = "https://api.github.com/repos/a/b/releases/latest";
    assert_eq!(cache.load(url), None, "空缓存");
    cache.store(
        url,
        &lilyco_update::cache::Cached {
            etag: "W/\"abc\"".into(),
            body: "{\"v\":1}".into(),
        },
    );
    let hit = cache.load(url).expect("应命中");
    assert_eq!(hit.etag, "W/\"abc\"");
    assert_eq!(hit.body, "{\"v\":1}");
    // 不同 URL 互不影响
    assert_eq!(cache.load("https://other.example/x"), None);
    cache.remove(url);
    assert_eq!(cache.load(url), None);
}

/// ETag 条件请求：第一次 200 并写缓存，第二次带 If-None-Match 收到 304，
/// 必须复用缓存里的响应体（ureq 2.x 把 304 当成功响应返回，不是 Err::Status）。
#[cfg(feature = "http")]
#[test]
fn http_source_reuses_cache_on_304() {
    use lilyco_update::http::ManifestUrl;
    use lilyco_update::Provider;
    use std::io::{BufRead, BufReader, Write};

    let body = manifest_json("1.0.0");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let etag = "\"v1\"";
    let expected_body = body.clone();
    let server = std::thread::spawn(move || {
        let mut seen_if_none_match = Vec::new();
        for _ in 0..2 {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut conditional = false;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                if line.to_ascii_lowercase().starts_with("if-none-match:") {
                    conditional = true;
                }
            }
            seen_if_none_match.push(conditional);
            let mut s = stream;
            if conditional {
                write!(
                    s,
                    "HTTP/1.1 304 Not Modified\r\nETag: {etag}\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
            } else {
                write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nETag: {etag}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{expected_body}",
                    expected_body.len()
                )
                .unwrap();
            }
        }
        seen_if_none_match
    });

    let dir = tempfile::tempdir().unwrap();
    let provider = ManifestUrl::new(format!("http://127.0.0.1:{port}/latest.json"))
        .with_cache(lilyco_update::Cache::new(dir.path().join("cache")));
    let first = provider.latest().expect("首次请求");
    let second = provider.latest().expect("304 时复用缓存");
    assert_eq!(first, second);
    let seen = server.join().unwrap();
    assert_eq!(seen, vec![false, true], "第二次请求必须带 If-None-Match");
}
