//! 端到端集成测试。
//!
//! 需要 `std` feature（engine 层依赖 tantivy）。
//! no_std 下这个文件整体不编译——本文件的测试全都是「跑真索引」，
//! 纯算法层的行为由各模块内部的 `#[cfg(test)]` 覆盖。
//!
//! 这里的测试都在真实 Tantivy 索引上跑，覆盖三件最容易坏的事：
//!
//! 1. **中文召回**：两字词、单字、文件名、混合中英都能命中。
//! 2. **fast field 真的读得到**：这是全项目最容易静默退化的地方。
//! 3. **schema 变更会被拦住**：旧索引 + 新代码必须报错而不是返回空。

#![cfg(feature = "std")]

use lilyco_search::{
    Engine, IndexSchema, MatchMode, SearchDoc, SearchOptions, SignalKind, Signals,
};

fn schema() -> IndexSchema {
    IndexSchema::builder()
        .text("title", 3.0)
        .text("body", 1.0)
        .signal("created_at", SignalKind::Timestamp)
        .signal("views", SignalKind::Counter)
        .signal("size", SignalKind::Magnitude)
        .build()
}

fn build_engine(dir: &std::path::Path) -> Engine {
    let mut e = Engine::create(dir, schema()).unwrap();
    let now = 1_700_000_000i64;

    // doc1: 标题命中，有权威度和高热度
    e.add(
        SearchDoc::new("doc1")
            .text("title", "露出的任务")
            .text("body", "这是一个完整的解谜任务，共 12 关")
            .signal(
                Signals::new()
                    .timestamp("created_at", now)
                    .counter("views", 12_000)
                    .magnitude("size", 10 << 20)
                    .exact(true),
            ),
    )
    .unwrap();

    // doc2: 只在正文命中，很久以前，很小
    e.add(
        SearchDoc::new("doc2")
            .text("title", "无关标题")
            .text("body", "正文里顺便提了一句露出")
            .signal(
                Signals::new()
                    .timestamp("created_at", now - 86400 * 365 * 5)
                    .counter("views", 3)
                    .magnitude("size", 200),
            ),
    )
    .unwrap();

    // doc3: 完全不相关，用来验证不会误召回
    e.add(
        SearchDoc::new("doc3")
            .text("title", "完全不同的东西")
            .text("body", "这里没有任何关键词")
            .signal(Signals::new().timestamp("created_at", now)),
    )
    .unwrap();

    // doc4: 文件名式文本，验证 ASCII 也能搜
    e.add(
        SearchDoc::new("doc4")
            .text("title", "game-v1.2.3.apk")
            .text("body", "破解版")
            .signal(Signals::new().timestamp("created_at", now)),
    )
    .unwrap();

    e.commit().unwrap();
    e
}

#[test]
fn finds_two_char_chinese_word() {
    let td = tempfile::tempdir().unwrap();
    let e = build_engine(td.path());
    let r = e.search("露出").unwrap();
    let ids: Vec<&str> = r.hits.iter().map(|h| h.id.as_str()).collect();
    assert!(ids.contains(&"doc1"), "两字词必须命中，实际：{ids:?}");
    assert!(ids.contains(&"doc2"), "正文命中也要召回，实际：{ids:?}");
    assert!(!ids.contains(&"doc3"), "无关文档不能召回");
}

#[test]
fn finds_single_char() {
    let td = tempfile::tempdir().unwrap();
    let e = build_engine(td.path());
    // 单字「露」必须也能命中——这是 1/2-gram 的核心价值
    let r = e.search("露").unwrap();
    assert!(
        r.hits.iter().any(|h| h.id == "doc1"),
        "单字必须能搜到，否则漏检"
    );
}

#[test]
fn finds_ascii_version_string() {
    let td = tempfile::tempdir().unwrap();
    let e = build_engine(td.path());
    let r = e.search("v1.2.3").unwrap();
    assert!(
        r.hits.iter().any(|h| h.id == "doc4"),
        "版本号必须整体保留，实际：{:?}",
        r.hits.iter().map(|h| &h.id).collect::<Vec<_>>()
    );
}

#[test]
fn signals_are_actually_read() {
    // 这条是防回归的核心。
    //
    // 曾经的 bug：用 `searcher.doc()` 读 fast field，永远返回 None，
    // 于是所有信号静默变成 0，精排退化成纯 BM25。不报错、不崩溃。
    //
    // 判据：doc1 和 doc2 都命中「露出」，但 doc1 有 exact + 高热度 +
    // 新时间 + 大体积，精排后 doc1 必须排第一，且分数差距显著。
    let td = tempfile::tempdir().unwrap();
    let e = build_engine(td.path());
    let r = e.search("露出").unwrap();
    assert!(r.hits.len() >= 2, "应至少召回 2 条");
    assert_eq!(r.hits[0].id, "doc1", "信号没生效：doc1 应排第一");

    let gap = r.hits[0].score - r.hits[1].score;
    assert!(
        gap > 2.0,
        "精排差距过小（{gap:.2}），说明信号可能没读到。\
         如果 fast field 读取失效，score 会退化成纯 BM25，差距接近 0。"
    );
}

#[test]
fn exact_signal_outranks_pure_bm25() {
    // doc1 有 exact 信号（+4 分），doc2 没有。
    // 即使不看其它信号，doc1 也必须赢。
    let td = tempfile::tempdir().unwrap();
    let e = build_engine(td.path());
    let r = e.search("露出").unwrap();
    let d1 = r.hits.iter().find(|h| h.id == "doc1").unwrap();
    let d2 = r.hits.iter().find(|h| h.id == "doc2").unwrap();
    assert!(
        d1.score > d2.score,
        "exact 命中的文档必须比纯 BM25 的高：{} vs {}",
        d1.score,
        d2.score
    );
}

#[test]
fn multi_word_chinese_query_recalls_documents_without_exact_phrase() {
    // 这是实测抓到的严重召回 bug 的回归测试。
    //
    // 整段中文是一个 run，`grams("日本写真")` 会切出跨词二元组「本写」。
    // 旧实现把所有 gram 都设为 Must，等价于要求「日本写真」四个字连续
    // 出现——真实数据里 36,616 条只召回 1 条。
    //
    // 现在：单字 Must + 双字 Should。文档里只要有这四个字（不要求相邻）
    // 就必须被召回。
    let td = tempfile::tempdir().unwrap();
    let mut e = Engine::create(td.path(), schema()).unwrap();
    e.add(
        SearchDoc::new("scattered")
            .text("title", "日本旅行见闻")
            .text("body", "随手拍了一些写真风格的照片")
            .signal(Signals::new().timestamp("created_at", 1_700_000_000)),
    )
    .unwrap();
    e.commit().unwrap();

    // 四个字都有，但没有「日本写真」这个连续短语
    let r = e
        .search_with(
            "日本写真",
            &SearchOptions {
                limit: 10,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(
        r.hits.iter().any(|h| h.id == "scattered"),
        "缺字相邻但字都齐全的文档必须被召回，否则召回率崩"
    );
}

#[test]
fn strict_mode_requires_all_grams() {
    // Strict 档是「逐字短语匹配」，用于用户明确要精确短语的场景。
    let td = tempfile::tempdir().unwrap();
    let mut e = Engine::create(td.path(), schema()).unwrap();
    e.add(
        SearchDoc::new("scattered")
            .text("title", "日本旅行见闻")
            .text("body", "随手拍了一些写真风格的照片")
            .signal(Signals::new().timestamp("created_at", 1_700_000_000)),
    )
    .unwrap();
    e.commit().unwrap();

    let r = e
        .search_with(
            "日本写真",
            &SearchOptions {
                limit: 10,
                mode: MatchMode::Strict,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(
        !r.hits.iter().any(|h| h.id == "scattered"),
        "Strict 下不该召回没有连续短语的文档"
    );
}

#[test]
fn multi_word_query_ranks_exact_phrase_first() {
    // 召回放宽后，精度必须由精排（exact 信号）补回来：
    // 有连续短语的文档应当排在「字齐全但分散」的文档前面。
    let td = tempfile::tempdir().unwrap();
    let mut e = Engine::create(td.path(), schema()).unwrap();
    e.add(
        SearchDoc::new("exact")
            .text("title", "日本写真集")
            .text("body", "合集")
            .signal(Signals::new().timestamp("created_at", 1_700_000_000)),
    )
    .unwrap();
    e.add(
        SearchDoc::new("scattered")
            .text("title", "日本旅行见闻")
            .text("body", "随手拍了一些写真风格的照片")
            .signal(Signals::new().timestamp("created_at", 1_700_000_000)),
    )
    .unwrap();
    e.commit().unwrap();

    let r = e
        .search_with(
            "日本写真",
            &SearchOptions {
                limit: 10,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        r.hits.first().map(|h| h.id.as_str()),
        Some("exact"),
        "连续短语必须排第一（精确信号生效）"
    );
}

#[test]
fn unrelated_query_returns_nothing() {
    let td = tempfile::tempdir().unwrap();
    let e = build_engine(td.path());
    let r = e.search("量子力学").unwrap();
    assert!(r.hits.is_empty(), "不存在的词不该召回任何东西");
}

#[test]
fn empty_query_is_an_error() {
    let td = tempfile::tempdir().unwrap();
    let e = build_engine(td.path());
    assert!(e.search("").is_err(), "空查询必须报错而不是返回全部");
    assert!(e.search("   ").is_err());
    assert!(e.search("!!!").is_err());
}

#[test]
fn limit_is_respected() {
    let td = tempfile::tempdir().unwrap();
    let e = build_engine(td.path());
    let r = e
        .search_with(
            "露出",
            &SearchOptions {
                limit: 1,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(r.hits.len(), 1, "limit 必须生效");
}

#[test]
fn field_filter_works() {
    let td = tempfile::tempdir().unwrap();
    let e = build_engine(td.path());

    // 只在 title 里搜：doc2 的「露出」在 body，不该命中
    let r = e
        .search_with(
            "露出",
            &SearchOptions {
                field: Some("title".into()),
                ..Default::default()
            },
        )
        .unwrap();
    let ids: Vec<&str> = r.hits.iter().map(|h| h.id.as_str()).collect();
    assert!(ids.contains(&"doc1"));
    assert!(
        !ids.contains(&"doc2"),
        "限定 title 时不该命中只在 body 的文档：{ids:?}"
    );
}

#[test]
fn reopen_works_and_sees_data() {
    let td = tempfile::tempdir().unwrap();
    {
        let _e = build_engine(td.path());
    }
    // 换一个进程/时间段打开，数据必须还在
    let e = Engine::open(td.path(), schema()).unwrap();
    let r = e.search("露出").unwrap();
    assert!(r.hits.iter().any(|h| h.id == "doc1"), "重启后数据丢失");
}

#[test]
fn schema_change_is_rejected() {
    let td = tempfile::tempdir().unwrap();
    {
        let _e = build_engine(td.path());
    }
    // 加了一个字段，旧的索引对不上
    let changed = IndexSchema::builder()
        .text("title", 3.0)
        .text("body", 1.0)
        .text("tags", 1.0) // 新增
        .signal("created_at", SignalKind::Timestamp)
        .signal("views", SignalKind::Counter)
        .signal("size", SignalKind::Magnitude)
        .build();
    let err = Engine::open(td.path(), changed).unwrap_err();
    let msg = format!("{err}");
    assert!(
        msg.contains("schema"),
        "schema 不一致必须报错（否则查询静默返回空）：{msg}"
    );
}

#[test]
fn open_missing_index_is_clear_error() {
    let td = tempfile::tempdir().unwrap();
    let missing = td.path().join("nope");
    let err = Engine::open(&missing, schema()).unwrap_err();
    assert!(format!("{err}").contains("不存在"), "报错要说人话：{err}");
}

#[test]
fn create_twice_is_rejected() {
    let td = tempfile::tempdir().unwrap();
    let _e = build_engine(td.path());
    let err = Engine::create(td.path(), schema()).unwrap_err();
    assert!(format!("{err}").contains("已存在"), "重复创建要明确拒绝");
}

#[test]
fn title_weight_beats_body() {
    // title 权重 3、body 权重 1，同样命中时应排前面
    let td = tempfile::tempdir().unwrap();
    let e = build_engine(td.path());
    let r = e.search("露出").unwrap();
    // doc1 在 title，doc2 在 body
    let p1 = r.hits.iter().position(|h| h.id == "doc1").unwrap();
    let p2 = r.hits.iter().position(|h| h.id == "doc2").unwrap();
    assert!(p1 < p2, "title 命中的应排在 body 命中的前面");
}

#[test]
fn recreate_clears_old_data() {
    let td = tempfile::tempdir().unwrap();
    {
        let _e = build_engine(td.path());
    }
    let mut e = Engine::recreate(td.path(), schema()).unwrap();
    e.add(
        SearchDoc::new("only")
            .text("title", "露出")
            .signal(Signals::new().timestamp("created_at", 1_700_000_000)),
    )
    .unwrap();
    e.commit().unwrap();
    let r = e.search("露出").unwrap();
    assert_eq!(r.hits.len(), 1, "重建后旧数据必须消失");
    assert_eq!(r.hits[0].id, "only");
}
