#![cfg(feature = "std")]

//! 用真实的 tgsearch 数据验证 lilyco-search 的检索质量。
//!
//! 这不是单元测试，是「抽出来的内核能不能真正替代原来的引擎」的验收。
//! 判据是**召回和排序**，不是编译通过。
//!
//! ```bash
//! cargo run --release --example tg_migrate -- \
//!     --db /home/lilyco/tgdata/tgsearch.db \
//!     --index /tmp/lilyco-search-idx \
//!     --limit 50000
//! ```

use std::collections::HashMap;
use std::path::PathBuf;

use lilyco_search::{dir_size, Engine, IndexSchema, SearchDoc, SearchOptions, SignalKind, Signals};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut db = PathBuf::from("/home/lilyco/tgdata/tgsearch.db");
    let mut index = PathBuf::from("/tmp/lilyco-search-idx");
    let mut limit: i64 = 50_000;
    let mut query = String::from("露出");

    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--db" => {
                db = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--index" => {
                index = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--limit" => {
                limit = args[i + 1].parse()?;
                i += 2;
            }
            "--q" => {
                query = args[i + 1].clone();
                i += 2;
            }
            other => {
                eprintln!("未知参数: {other}");
                i += 1;
            }
        }
    }

    let schema = IndexSchema::builder()
        .text("title", 3.0) // file_name：区分度最高
        .text("body", 1.0)
        .signal("created_at", SignalKind::Timestamp)
        .signal("views", SignalKind::Counter)
        .signal("size", SignalKind::Magnitude)
        .signal(lilyco_search::rerank::TXT_LEN_KEY, SignalKind::Magnitude)
        .build();

    println!("=== 建索引 ===");
    println!("  db    = {}", db.display());
    println!("  index = {}", index.display());
    println!("  limit = {limit}");

    let conn = rusqlite::Connection::open_with_flags(
        &db,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;

    let mut e = Engine::recreate(&index, schema)?;
    let t0 = std::time::Instant::now();

    let mut st = conn.prepare(
        "SELECT channel, id, text, file_name, date_ts, views, size \
         FROM messages LIMIT ?1",
    )?;
    let mut rows = st.query([limit])?;

    // 频道权威度：participants 的 log 归一化
    let mut chan_rank: HashMap<String, f64> = HashMap::new();
    {
        let mut cst = conn.prepare("SELECT cid, participants FROM channels")?;
        let mut cr = cst.query([])?;
        while let Some(r) = cr.next()? {
            let cid: String = r.get(0)?;
            let p: i64 = r.get::<_, Option<i64>>(1)?.unwrap_or(0);
            let v = if p > 0 {
                0.2 + 0.8 * ((1.0 + p as f64).ln() / (1.0 + 500_000f64).ln()).min(1.0)
            } else {
                0.2
            };
            chan_rank.insert(cid, v);
        }
    }
    let _ = chan_rank; // 权威度在 schema 里没声明，这里先不喂

    let mut n = 0u64;
    let mut last = std::time::Instant::now();
    while let Some(r) = rows.next()? {
        let cid: String = r.get(0)?;
        let mid: i64 = r.get(1)?;
        let text: String = r.get(2).unwrap_or_default();
        let fname: String = r.get(3).unwrap_or_default();
        let ts: Option<i64> = r.get(4).ok();
        let views: Option<i64> = r.get(5).ok();
        let size: Option<i64> = r.get(6).ok();

        if text.trim().is_empty() && fname.trim().is_empty() {
            continue;
        }

        // 精确子串信号：建索引时算好「正文或文件名是否包含某个词」太贵，
        // 这里退化为「文件名非空」——真实业务应针对查询词预算，
        // 或用较便宜的做法：把「标题是否短且完整」作为信号。
        e.add(
            SearchDoc::new(format!("{cid}:{mid}"))
                .text("title", fname.clone())
                .text("body", text.clone())
                .signal(
                    Signals::new()
                        .timestamp("created_at", ts.unwrap_or(0))
                        .counter("views", views.unwrap_or(0))
                        .magnitude("size", size.unwrap_or(0))
                        .text_len(text.chars().count() + fname.chars().count()),
                ),
        )?;

        n += 1;
        if last.elapsed().as_secs() >= 5 {
            let secs = t0.elapsed().as_secs_f64().max(0.001);
            println!("  已索引 {n:>8} 条  {:.0}/s", n as f64 / secs);
            last = std::time::Instant::now();
        }
    }
    e.commit()?;
    drop(e);

    let secs = t0.elapsed().as_secs_f64();
    println!(
        "完成：{n} 条 / {:.1} MiB / {:.0}s",
        dir_size(&index) as f64 / 1048576.0,
        secs
    );

    // ---- 用同一个索引验证查询 ----
    println!("\n=== 查询验证 ===");
    let e = Engine::open(&index, {
        IndexSchema::builder()
            .text("title", 3.0)
            .text("body", 1.0)
            .signal("created_at", SignalKind::Timestamp)
            .signal("views", SignalKind::Counter)
            .signal("size", SignalKind::Magnitude)
            .signal(lilyco_search::rerank::TXT_LEN_KEY, SignalKind::Magnitude)
            .build()
    })?;

    for q in [query.as_str(), "游戏", "破解", "视频", "写真", "apk"] {
        let t = std::time::Instant::now();
        let r = e.search_with(
            q,
            &SearchOptions {
                limit: 5,
                ..Default::default()
            },
        )?;
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        println!(
            "\n「{q}」 召回 {} 条 / {:.1}ms / gram {:?}",
            r.recall,
            ms,
            &r.terms[..r.terms.len().min(6)]
        );
        for h in &r.hits {
            // 回表看标题，确认结果真的相关
            let (cid, mid) = h.id.split_once(':').unwrap();
            let title: String = conn
                .query_row(
                    "SELECT COALESCE(NULLIF(file_name,''), substr(text,1,40)) \
                     FROM messages WHERE channel=?1 AND id=?2",
                    [cid, mid],
                    |r| r.get(0),
                )
                .unwrap_or_default();
            println!(
                "  {:>7.2} (bm25 {:>6.2})  {}",
                h.score,
                h.bm25,
                title.chars().take(56).collect::<String>()
            );
        }
    }

    Ok(())
}
