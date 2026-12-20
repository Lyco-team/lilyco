//! 可复用的中文全文检索内核。
//!
//! 这个 crate 是从 tgsearch 里抽出来的**搜索引擎**部分。它不知道 Telegram、
//! 不知道频道、不知道 APK 是什么——它只知道「有一批文档，每篇有若干可搜字段
//! 和若干排序信号」。
//!
//! # no_std 边界（重要）
//!
//! 本 crate 分两层，**只有纯算法层是 `no_std`**：
//!
//! | 模块 | no_std | 依赖 | 能跑在 |
//! |---|---|---|---|
//! | [`analyze`] 分词 | ✅ | `alloc` only | MCU / WASM / 内核 / 移动端 |
//! | [`schema`] 声明 | ✅ | `alloc` + serde | 同上 |
//! | [`rerank`] 精排打分 | ✅ | `alloc` only | 同上 |
//! | `engine` 建索引/查询 | ❌ 需 `std` | tantivy + 文件系统 | 有 OS 的环境 |
//!
//! 为什么引擎层做不到 `no_std`：tantivy 0.22 直接依赖 `std::fs`、`std::thread`
//! 和 `memmap2`（已实测确认，不是猜的）。这不是本 crate 的选择，是底层约束。
//!
//! 但**这个边界选得正好**：真正需要在嵌入设备上复用的是「怎么切中文词」和
//! 「怎么解释地排序」——那两块恰好都是纯函数。真要在 MCU 上做检索，用
//! [`analyze`] + [`rerank`] 配一个自己的紧凑倒排结构即可，不必背 tantivy。
//!
//! ```bash
//! cargo build --no-default-features --target thumbv7em-none-eabi  # 裸机核心
//! cargo build                                                     # 完整引擎
//! ```
//!
//! # 设计目标
//!
//! 1. **召回优先**。中文场景下漏检比排得丑严重得多。所以索引侧切 1..=2 gram，
//!    查询侧用 AND 串起来，宁可多召回再用精排压回去。
//! 2. **快照便宜**。排序信号全部塞进 Tantivy 的 fast field，查询时零回表。
//!    在 SD 卡这种慢存储上，这一条决定了查询是 5ms 还是 50ms。
//! 3. **业务零侵入**。用 [`SearchDoc`] 描述文档，用 [`Signals`] 描述排序信号。
//!    加一个字段不用改内核。
//!
//! # 典型用法
//!
//! 纯算法层（支持 no_std + alloc）
//!
//! ```
//! assert_eq!(lilyco_search::normalize("Rust"), "rust");
//! ```
//!
//! 完整引擎（需要 std）
//!
//! ```no_run
//! # #[cfg(feature = "std")]
//! # fn index() -> Result<(), lilyco_search::SearchError> {
//! use lilyco_search::{Engine, IndexSchema, SearchDoc, Signals, SignalKind};
//!
//! let schema = IndexSchema::builder()
//!     .text("title", 3.0)      // 字段权重：title 命中比 body 值钱 3 倍
//!     .text("body", 1.0)
//!     .signal("created_at", SignalKind::Timestamp)
//!     .signal("views", SignalKind::Counter)
//!     .build();
//!
//! let mut engine = Engine::create("/tmp/idx", schema)?;
//! engine.add(SearchDoc::new("doc-1")
//!     .text("title", "露出的任务")
//!     .text("body", "完整攻略")
//!     .signal(Signals::new()
//!         .timestamp("created_at", 1_700_000_000)
//!         .counter("views", 12_000)))?;
//! engine.commit()?;
//!
//! let hits = engine.search("露出")?;
//! for h in hits.hits {
//!     println!("{} {:.2}", h.id, h.score);
//! }
//! # Ok(())
//! # }
//! ```

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod analyze;
pub mod rerank;
pub mod schema;

#[cfg(feature = "std")]
mod engine;
#[cfg(feature = "std")]
mod error;

pub use analyze::{grams, normalize, query_plan, query_terms, runs, uniq, MatchMode, QueryPlan};
pub use rerank::{RankWeights, Rerank, Signals};
pub use schema::{FieldSpec, IndexSchema, IndexSchemaBuilder, SignalKind};

#[cfg(feature = "std")]
pub use engine::{
    dir_size, fast_f64, fast_i64, fast_u64, Engine, FastFields, Hit, SearchDoc, SearchOptions,
    SearchResult,
};
#[cfg(feature = "std")]
pub use error::{Result, SearchError};

/// re-export，方便调用方不用直接依赖 tantivy 就能写 `SignalKind` 等类型。
#[cfg(feature = "std")]
pub use tantivy;
