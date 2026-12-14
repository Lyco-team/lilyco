#![cfg(feature = "std")]
use lilyco_search::{Engine, IndexSchema, MatchMode, SearchOptions, SignalKind};
use std::collections::HashMap;

fn schema() -> IndexSchema {
    IndexSchema::builder()
        .text("title", 3.0)
        .text("body", 1.0)
        .signal("created_at", SignalKind::Timestamp)
        .signal("views", SignalKind::Counter)
        .signal("size", SignalKind::Magnitude)
        .signal(lilyco_search::rerank::TXT_LEN_KEY, SignalKind::Magnitude)
        .build()
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let e = Engine::open("/home/lilyco/tgdata/ls-idx", schema())?;
    let conn = rusqlite::Connection::open_with_flags(
        "/home/lilyco/tgdata/tgsearch.db",
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;

    // 载入被索引的那 50k 条（与 tg_migrate 同一 LIMIT 顺序）
    let mut docs: HashMap<String, String> = HashMap::new();
    {
        let mut st = conn.prepare("SELECT channel,id,text,file_name FROM messages LIMIT 50000")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let cid: String = r.get(0)?;
            let mid: i64 = r.get(1)?;
            let t: String = r.get(2).unwrap_or_default();
            let f: String = r.get(3).unwrap_or_default();
            if t.trim().is_empty() && f.trim().is_empty() {
                continue;
            }
            docs.insert(format!("{cid}:{mid}"), norm(&format!("{f} {t}")));
        }
    }

    let queries = [
        "露出任务",
        "日本写真",
        "中文搜索",
        "单机游戏下载",
        "视频下载",
        "破解",
        "写真",
        "游戏",
        "apk",
        "Telegram",
        "教程",
        "台湾",
    ];
    for mode in [MatchMode::Relaxed, MatchMode::Balanced, MatchMode::Strict] {
        println!("\n=== {mode:?} ===");
        println!(
            "{:<14} {:>6} {:>6} {:>7} {:>7}",
            "查询", "召回", "真值", "覆盖%", "前10精度"
        );
        for q in queries {
            let qn = norm(q);
            // 真值 = 与查询**同语义**的文档：
            //   全部单字命中，且至少一个双字 gram 命中（对应 MatchMode::Relaxed 的 Must 集合）。
            // 只要求单字会把「泄露/任何/公务/出入」这类散落命中算进真值，
            // 那不是应该召回的东西，用它算覆盖率会得出错误的低分。
            let chars: Vec<char> = qn.chars().collect();
            let bigrams = lilyco_search::query_plan(&qn, mode).should;
            let need = lilyco_search::analyze::min_bigram_hits(bigrams.len(), mode);
            let truth = docs
                .values()
                .filter(|d| {
                    chars.iter().all(|c| d.contains(*c))
                        && (bigrams.is_empty()
                            || bigrams.iter().filter(|b| d.contains(b.as_str())).count() >= need)
                })
                .count();
            let r = e.search_with(
                q,
                &SearchOptions {
                    limit: 10,
                    mode,
                    ..Default::default()
                },
            )?;
            let rec = r.recall;
            // 召回首 200 上限：真值超过 200 时覆盖率天然封顶，标注而不是当成缺陷
            let capped = truth > 200;
            let cover = if truth > 0 {
                rec as f64 * 100.0 / truth as f64
            } else {
                0.0
            };
            // 精度：前 10 中有多少是「相关」的。
            // 相关 = 含完整查询词（强相关）**或** 双字 gram 命中数 ≥ 一半（部分相关）。
            // 用「必须含完整短语」当判据会低估：真实相关文档不必原样包含查询串
            // （如「中文搜索」的相关文章常写「中文搜索引擎」）。
            let p10 = if r.hits.is_empty() {
                0.0
            } else {
                let n_bi = bigrams.len().max(1);
                let hit = r
                    .hits
                    .iter()
                    .filter(|h| {
                        docs.get(&h.id)
                            .map(|d| {
                                if d.contains(&qn) {
                                    return true;
                                }
                                let c = bigrams.iter().filter(|b| d.contains(b.as_str())).count();
                                c * 2 >= n_bi
                            })
                            .unwrap_or(false)
                    })
                    .count();
                hit as f64 * 100.0 / r.hits.len() as f64
            };
            let mark = if capped { "≥" } else { " " };
            println!(
                "{mark}{:<13} {:>6} {:>6} {:>6.0}% {:>7.0}%",
                q, rec, truth, cover, p10
            );
        }
    }
    Ok(())
}
