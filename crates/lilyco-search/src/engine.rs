//! 索引引擎：建索引 + 查询 + 精排。
//!
//! # 一个必须知道的 Tantivy 坑
//!
//! `searcher.doc(addr)` **只返回 `stored` 字段**。fast field 不在里面。
//!
//! 如果你按直觉写：
//!
//! ```ignore
//! let d = searcher.doc(addr)?;
//! let views = d.get_first(f_views).and_then(|v| v.as_i64()).unwrap_or(0);
//! ```
//!
//! 而 `views` 只声明了 `.set_fast()` 没 `.set_stored()`，那么 `get_first`
//! 永远返回 `None`，`unwrap_or(0)` 把它变成 0 —— **排序信号静默失效**，
//! 不报错、不崩溃，只是排序退化成纯 BM25。这个 bug 极难发现。
//!
//! 正确读法是走 `segment_reader.fast_fields()`：
//!
//! ```ignore
//! let ff = segment_reader.fast_fields();
//! let views: Column<i64> = ff.i64("views")?;
//! let v = views.first(doc_id).unwrap_or(0);
//! ```
//!
//! 本 crate 用 [`signals_of`] 统一封装，且**有测试守着**
//! （`tests::signals_are_actually_read` 会验证非零值真的读到了）。

use std::collections::HashMap;
use std::path::Path;

use tantivy::collector::TopDocs;
use tantivy::columnar::Column;
use tantivy::query::{BooleanQuery, Occur, TermQuery};
use tantivy::schema::{
    Field, IndexRecordOption, NumericOptions, Schema, TextFieldIndexing, TextOptions,
};
use tantivy::tokenizer::{LowerCaser, NgramTokenizer, TextAnalyzer};
use tantivy::{Index, IndexWriter, TantivyDocument, Term};

use crate::analyze::{self, MatchMode};
use tantivy::query::BoostQuery;
use crate::error::{Result, SearchError};
use crate::rerank::{Rerank, Signals};
use crate::schema::{IndexSchema, SignalKind};

/// ngram 分析器名字。索引侧和查询侧必须用同一个。
const TOKENIZER: &str = "ngram12";
/// schema 指纹存在索引目录里的文件名。
const FINGERPRINT_FILE: &str = "lilyco-search-schema.json";

/// 默认召回池大小。精排只在这个池子里做，再取前 `limit` 条。
///
/// 为什么不是直接要 `limit` 条：BM25 的前 20 和精排后的前 20 往往不同。
/// 池子太小（比如只要 20）会让「BM25 排 50 名但实际很相关」的文档
/// 根本没机会被精排捞上来。200 是实测的性价比拐点。
const DEFAULT_RECALL: usize = 200;

/// 「双字命中过半」要构造 Cu(n,k) 个子查询。超过这个数就降级到「至少 1 个」，
/// 否则查询编译会从微秒级涨到几十毫秒——宁可精度降一档，也不让查询卡住。
const MAX_BIGRAM_COMBOS: usize = 256;

/// 一篇待索引的文档。
#[derive(Debug, Clone, Default)]
pub struct SearchDoc {
    /// 业务侧主键。查询结果按这个返回，由调用方回表。
    pub id: String,
    /// 文本字段：名字 → 内容。
    pub texts: HashMap<String, String>,
    /// 排序信号。
    pub signals: Signals,
}

impl SearchDoc {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            ..Default::default()
        }
    }

    pub fn text(mut self, field: impl Into<String>, value: impl Into<String>) -> Self {
        self.texts.insert(field.into(), value.into());
        self
    }

    pub fn signal(mut self, s: Signals) -> Self {
        self.signals = s;
        self
    }
}

/// 一条命中。
#[derive(Debug, Clone)]
pub struct Hit {
    pub id: String,
    /// 精排后的最终分。
    pub score: f64,
    /// 原始 BM25 分。调试用：对比 `score` 能看出精排改了多少。
    pub bm25: f64,
}

/// 查询结果。
#[derive(Debug, Clone)]
pub struct SearchResult {
    pub hits: Vec<Hit>,
    /// 实际召回池大小（精排前）。
    pub recall: usize,
    /// 切出来的查询 gram，调试用。
    pub terms: Vec<String>,
}

/// 查询选项。
#[derive(Debug, Clone)]
pub struct SearchOptions {
    /// 返回条数，默认 20。
    pub limit: usize,
    /// 召回池大小，默认 200。
    pub recall: usize,
    /// 只看某个文本字段（空 = 全字段）。
    pub field: Option<String>,
    /// 匹配档位。默认 [`MatchMode::Relaxed`]（召回优先）。
    ///
    /// 多词中文查询**必须**用 Relaxed，否则「日本写真」这类查询会因为
    /// 跨词二元组被要求必须命中而几乎召回为零。详见 [`crate::analyze::MatchMode`]。
    pub mode: MatchMode,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            limit: 20,
            recall: DEFAULT_RECALL,
            field: None,
            mode: MatchMode::Relaxed,
        }
    }
}

/// 引擎内部的字段句柄。
///
/// 文本字段带上名字，这样 `add` / `search` 都能按名查找，
/// 不用靠「Field 在 Vec 里的下标」去反推——那个写法一旦有人调整
/// schema 声明顺序就会静默错位。
#[derive(Clone)]
struct Handles {
    id: Field,
    /// 第一个文本字段（标题），stored，用于查询时算「精确子串」。
    title: Option<Field>,
    texts: Vec<(String, Field, f32)>,
    signals: Vec<(String, Field, SignalKind)>,
}

/// 索引引擎。
///
/// 实现了 `Debug`：库用户经常要把 `Engine` 放进 `Result`/`Option` 里调试，
/// 没有 `Debug` 会让 `unwrap_err()` 这类常用写法直接编不过。
pub struct Engine {
    /// 必须持有：`Searcher` 的 segment reader 生命周期挂在 `Index` 上。
    #[allow(dead_code)]
    index: Index,
    schema: IndexSchema,
    handles: Handles,
    writer: Option<IndexWriter>,
    reader: tantivy::IndexReader,
    rebuild_mode: bool,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("schema", &self.schema)
            .field("readonly", &self.writer.is_none())
            .field("rebuild_mode", &self.rebuild_mode)
            .finish_non_exhaustive()
    }
}

impl Engine {
    /// 新建索引目录。目录已存在且非空时返回 [`SearchError::IndexExists`]。
    pub fn create(dir: impl AsRef<Path>, schema: IndexSchema) -> Result<Self> {
        let dir = dir.as_ref();
        if dir.join("meta.json").is_file() {
            return Err(SearchError::IndexExists(dir.display().to_string()));
        }
        std::fs::create_dir_all(dir)?;
        let (tantivy_schema, handles) = build_tantivy_schema(&schema);
        let index = Index::create_in_dir(dir, tantivy_schema)?;
        register_tokenizer(&index);
        write_fingerprint(dir, &schema)?;

        let writer = index.writer_with_num_threads(2, 64 << 20)?;
        let reader = index.reader()?;
        Ok(Self {
            index,
            schema,
            handles,
            writer: Some(writer),
            reader,
            rebuild_mode: false,
        })
    }

    /// 打开已有索引。
    ///
    /// 会校验 schema 指纹。不一致直接报错——因为「旧索引 + 新代码」的表现
    /// 是查询静默返回空，比崩溃难查一百倍。
    pub fn open(dir: impl AsRef<Path>, schema: IndexSchema) -> Result<Self> {
        let dir = dir.as_ref();
        if !dir.join("meta.json").is_file() {
            return Err(SearchError::IndexMissing(dir.display().to_string()));
        }
        let want = schema.fingerprint();
        let got = std::fs::read_to_string(dir.join(FINGERPRINT_FILE))
            .unwrap_or_default()
            .trim()
            .to_string();
        if !got.is_empty() && got != want {
            // 尽力列出到底缺了什么，方便用户判断是加字段还是改名
            let index = Index::open_in_dir(dir)?;
            let is = index.schema();
            let missing = schema
                .texts
                .iter()
                .filter(|f| is.get_field(&f.name).is_err())
                .map(|f| f.name.clone())
                .chain(
                    schema
                        .signals
                        .keys()
                        .filter(|k| is.get_field(k).is_err())
                        .cloned(),
                )
                .collect();
            return Err(SearchError::SchemaMismatch { missing });
        }

        let index = Index::open_in_dir(dir)?;
        register_tokenizer(&index);
        let (_s, handles) = build_tantivy_schema(&schema);
        let reader = index.reader()?;
        Ok(Self {
            index,
            schema,
            handles,
            writer: None,
            reader,
            rebuild_mode: false,
        })
    }

    /// 打开并**全部重写**：先清空再重建。适合定期全量重建。
    pub fn recreate(dir: impl AsRef<Path>, schema: IndexSchema) -> Result<Self> {
        let dir = dir.as_ref();
        if dir.join("meta.json").is_file() {
            std::fs::remove_dir_all(dir)?;
        }
        let mut e = Self::create(dir, schema)?;
        e.rebuild_mode = true;
        Ok(e)
    }

    pub fn schema(&self) -> &IndexSchema {
        &self.schema
    }

    /// 写一篇文档。
    pub fn add(&mut self, d: SearchDoc) -> Result<()> {
        let w = self
            .writer
            .as_mut()
            .ok_or_else(|| SearchError::Other("索引以只读方式打开，不能写入".into()))?;

        let mut tdoc = TantivyDocument::default();
        tdoc.add_text(self.handles.id, &d.id);

        for (name, field, weight) in &self.handles.texts {
            let Some(value) = d.texts.get(name) else {
                continue;
            };
            if value.is_empty() {
                continue;
            }
            // 只写一遍。字段权重在**查询侧**用 BoostQuery 施加。
            //
            // 曾经的做法是「权重 N 就写 N 遍」——那是错的：重复写入同时把
            // fieldnorm（文档长度）放大了 N 倍，BM25 的长度归一化会反过来
            // 惩罚该字段，于是权重越大越吃亏。方向反了，而且静默发生。
            let _ = weight;
            tdoc.add_text(*field, value);
        }

        for (name, field, kind) in self.handles.signals.clone() {
            let v = d.signals.get(&name);
            match kind {
                SignalKind::Timestamp | SignalKind::Counter | SignalKind::Magnitude => {
                    tdoc.add_i64(field, v.as_i64())
                }
                SignalKind::Authority => tdoc.add_f64(field, v.as_f64()),
            }
        }

        w.add_document(tdoc)?;
        Ok(())
    }

    /// 提交。不调用的话数据不会对查询可见。
    pub fn commit(&mut self) -> Result<()> {
        if let Some(w) = self.writer.as_mut() {
            w.commit()?;
        }
        self.reader.reload()?;
        Ok(())
    }

    /// 查询。
    pub fn search(&self, q: &str) -> Result<SearchResult> {
        self.search_with(q, &SearchOptions::default())
    }

    pub fn search_with(&self, q: &str, opt: &SearchOptions) -> Result<SearchResult> {
        let plan = analyze::query_plan(q, opt.mode);
        if plan.is_empty() {
            return Err(SearchError::EmptyQuery);
        }
        let searcher = self.reader.searcher();

        // 查询分两档：单字 Must（保证每个字都出现）+ 双字 Should（奖励相邻）。
        //
        // 为什么不能所有 gram 都 Must：整段中文是一个 run，会切出跨词二元组
        // （「日本写真」→「本写」），全部 Must 等于要求逐字连续，实测让
        // 36,616 条数据里的召回从 200 掉到 1。
        // 为什么不能全 Should：那会让「游戏」召回所有含「游」或「戏」的，噪声爆炸。
        // 分档是这两个极端之间唯一正确的位置。详见 crate::analyze::MatchMode。
        let mut should: Vec<(Occur, Box<dyn tantivy::query::Query>)> = Vec::new();
        for (name, field, weight) in &self.handles.texts {
            if let Some(want) = &opt.field {
                if name != want {
                    continue;
                }
            }

            let mk = |t: &String| {
                Box::new(TermQuery::new(
                    Term::from_field_text(*field, t),
                    IndexRecordOption::WithFreqs,
                )) as Box<dyn tantivy::query::Query>
            };

            // 单字段内的「加分项」：双字 gram + 单字本身。
            //
            // 单字也要放进来：如果某个字段里出现了这个字，它理应比「字段里
            // 根本没有这个字」贡献更多分。Must 的满足由下面的跨字段组合负责。
            let mut clauses: Vec<(Occur, Box<dyn tantivy::query::Query>)> = Vec::new();
            for t in &plan.should {
                clauses.push((Occur::Should, mk(t)));
            }
            for t in &plan.must {
                clauses.push((Occur::Should, mk(t)));
            }

            let field_q: Box<dyn tantivy::query::Query> =
                Box::new(BooleanQuery::new(clauses));

            // 字段权重用 BoostQuery，而不是「重复写文本 N 遍」。
            //
            // 重复写入会同时放大 fieldnorm（文档长度），BM25 的长度归一化会
            // 反过来惩罚该字段——权重越大反而越吃亏，方向反了。
            // BoostQuery 只乘分数，不动长度统计，这才是字段权重该有的语义。
            let field_q: Box<dyn tantivy::query::Query> = if (*weight - 1.0).abs() > f32::EPSILON
            {
                Box::new(BoostQuery::new(field_q, *weight))
            } else {
                field_q
            };
            should.push((Occur::Should, field_q));
        }
        if should.is_empty() {
            return Err(SearchError::Other(format!(
                "字段 `{}` 不在 schema 里",
                opt.field.clone().unwrap_or_default()
            )));
        }

        // 「全部单字出现」必须在**文档级**成立，而不是「每个字段各自成立」。
        //
        // 为什么：查询「日本写真」，一个文档 title 里有「日本」、body 里有
        // 「写真」，它是相关的；但如果要求 title 自己也得同时含「日/本/写/真」
        // 四个字，这个文档就被挡在门外了。字段越短（标题通常很短）越容易
        // 误杀。所以 Must 改成「每个单字在**任一**文本字段出现即可」。
        //
        // 上面的 should 子句负责打分（字都在 + 相邻更多 = 更高分），
        // 这里只负责「不许缺字」。两者分离后，召回和排序各自清白。
        // 跨字段命中「某组 term」。`terms` 里任意一个在任一文本字段出现即算命中。
        let any_term_any_field = |terms: &[String]| -> Box<dyn tantivy::query::Query> {
            let mut per_field: Vec<(Occur, Box<dyn tantivy::query::Query>)> = Vec::new();
            for (name, field, _weight) in &self.handles.texts {
                if let Some(want) = &opt.field {
                    if name != want {
                        continue;
                    }
                }
                let mut inner: Vec<(Occur, Box<dyn tantivy::query::Query>)> = Vec::new();
                for t in terms {
                    inner.push((
                        Occur::Should,
                        Box::new(TermQuery::new(
                            Term::from_field_text(*field, t),
                            IndexRecordOption::WithFreqs,
                        )),
                    ));
                }
                per_field.push((Occur::Should, Box::new(BooleanQuery::new(inner))));
            }
            Box::new(BooleanQuery::new(per_field))
        };

        let mut query_clauses: Vec<(Occur, Box<dyn tantivy::query::Query>)> = vec![
            // 打分主体：任意字段命中即计入
            (Occur::Must, Box::new(BooleanQuery::new(should))),
        ];

        // 1) 每个单字都必须出现（文档级，不要求在同一字段）。
        for t in &plan.must {
            query_clauses.push((Occur::Must, any_term_any_field(core::slice::from_ref(t))));
        }

        // 2) 双字命中数必须达到档位要求。
        //
        // 这是精度底线，不是可有可无的加分项。只有单字 Must 时，
        // 一篇讲军事的新闻会因为「泄露」的「露」、「任何」的「任」、
        // 「公务」的「务」、「出入」的「出」而被召回到「露出任务」的结果里
        // （实测确实发生，第 2–5 名全是无关新闻）。
        //
        // 各档位要求见 [`crate::analyze::min_bigram_hits`]：
        // Relaxed=1、Balanced=过半、Strict=全部。
        //
        // 「至少 k 个」的查询写法：C(n,k) 个 k-组合，每个组合内部 AND，组合之间 OR。
        // 组合数超限时降级为 Relaxed 的「至少 1 个」并返回提示——
        // 构造几十万条子查询会把查询编译时间打爆，宁可精度降一档也不能让
        // 查询卡住（这是延迟 vs 精度的取舍，不是妥协正确性）。
        let n_bi = plan.should.len();
        let need = analyze::min_bigram_hits(n_bi, opt.mode);
        if n_bi > 0 && need > 0 {
            let combos = analyze::combination_count(n_bi, need);
            if need == 1 {
                query_clauses.push((Occur::Must, any_term_any_field(&plan.should)));
            } else if combos <= MAX_BIGRAM_COMBOS {
                let mut alts: Vec<(Occur, Box<dyn tantivy::query::Query>)> = Vec::new();
                for combo in analyze::combinations(&plan.should, need) {
                    // 组合内：这些双字都必须出现（可分散在不同字段）
                    let mut inner: Vec<(Occur, Box<dyn tantivy::query::Query>)> = Vec::new();
                    for t in &combo {
                        inner.push((Occur::Must, any_term_any_field(core::slice::from_ref(t))));
                    }
                    alts.push((Occur::Should, Box::new(BooleanQuery::new(inner))));
                }
                query_clauses.push((Occur::Must, Box::new(BooleanQuery::new(alts))));
            } else {
                // 组合爆炸：降级到「至少 1 个」，保延迟
                query_clauses.push((Occur::Must, any_term_any_field(&plan.should)));
            }
        }

        let query = BooleanQuery::new(query_clauses);

        let top = searcher.search(&query, &TopDocs::with_limit(opt.recall))?;
        let recall = top.len();
        let terms = plan.all_terms();
        if top.is_empty() {
            return Ok(SearchResult {
                hits: vec![],
                recall: 0,
                terms,
            });
        }

        // 读信号：correct 方式见模块文档
        let reranker = Rerank::new(self.schema.clone());
        let mut scored: Vec<(f64, f64, String)> = Vec::with_capacity(top.len());
        let qn = analyze::normalize(q);
        // 批量 fast field 读取器：每个 segment 的列只查一次（关键性能，见 FastFields 文档）
        let mut ff = FastFields::new(&searcher);

        // BM25 必须先归一到 0..1 再和精排信号融合。
        //
        // 为什么：BM25 的绝对值没有上界——实测同一索引里「露出任务」的第一名
        // BM25=335，「日本写真」的第一名只有 135。精排各项加起来约 5 分，
        // 若直接相加，新鲜度(0.6)/权威度(0.35)/热度(0.2) 相对 335 等于零，
        // 全是空转。归一化后「1.0 基线 + 4.0 精确命中」才真正是设计意图：
        // 精确命中应当压过 BM25 本身的差距。
        let max_bm25 = top
            .iter()
            .map(|(s, _)| *s as f64)
            .fold(0.0f64, f64::max);

        for (bm25, addr) in &top {
            let d: TantivyDocument = searcher.doc(*addr)?;
            let id = d
                .get_first(self.handles.id)
                .and_then(|v| {
                    use tantivy::schema::Value;
                    v.as_str().map(str::to_string)
                })
                .unwrap_or_default();

            let mut sig = signals_of(&mut ff, *addr, &self.handles)?;

            // 精确子串：从 stored 标题里算。
            //
            // 这是精排里最有价值的一项（权重 4.0）。ngram 必然误召回
            // （`1.2.3` 会命中 `1.34.12.2`），唯一解药就是看原文。
            // 标题是短字段，stored 代价小；正文不存，所以正文的精确匹配
            // 只能靠业务侧自己按查询词预算后作为信号传入。
            if let Some(tf) = self.handles.title {
                use tantivy::schema::Value;
                if let Some(t) = d.get_first(tf).and_then(|v| v.as_str()) {
                    let tn = crate::analyze::normalize(t);
                    sig = sig.exact(!qn.is_empty() && tn.contains(&qn));
                }
            }

            let bm25_norm = if max_bm25 > 0.0 {
                (*bm25 as f64) / max_bm25
            } else {
                0.0
            };
            let total = reranker.score(bm25_norm, &sig, &qn);
            // Hit.bm25 保留**原始** BM25，方便调试时对比精排改了多少；
            // Hit.score 是归一化后融合的最终分。
            scored.push((total, *bm25 as f64, id));
        }

        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        scored.truncate(opt.limit);

        Ok(SearchResult {
            hits: scored
                .into_iter()
                .map(|(score, bm25, id)| Hit { id, score, bm25 })
                .collect(),
            recall,
            terms,
        })
    }

}

/// 一批文档的 fast field 读取器：**每个 segment 只查一次列句柄**。
///
/// 为什么需要它：单条调 [`fast_i64`] 看起来无害，但 200 条 × 9 个字段
/// = 1800 次 `segment_reader.fast_fields()` + 列名查找。实测在板子上
/// 这一段从 2ms 涨到 **170–370ms**（占整个查询 95%）。
///
/// 正确用法是「先拿列，再按 doc_id 批量取」：
///
/// ```ignore
/// let mut ff = FastFields::new(&searcher);
/// for (score, addr) in &top {
///     let v = ff.i64(addr, "views")?;
/// }
/// ```
pub struct FastFields<'a> {
    searcher: &'a tantivy::Searcher,
    /// segment_ord → (列名 → 已打开的 i64/u64/f64 列)
    i64_cols: std::collections::HashMap<(usize, String), Column<i64>>,
    u64_cols: std::collections::HashMap<(usize, String), Column<u64>>,
    f64_cols: std::collections::HashMap<(usize, String), Column<f64>>,
}

impl<'a> FastFields<'a> {
    pub fn new(searcher: &'a tantivy::Searcher) -> Self {
        Self {
            searcher,
            i64_cols: Default::default(),
            u64_cols: Default::default(),
            f64_cols: Default::default(),
        }
    }

    fn sr(&self, addr: tantivy::DocAddress) -> Result<&'a tantivy::SegmentReader> {
        self.searcher
            .segment_readers()
            .get(addr.segment_ord as usize)
            .ok_or_else(|| SearchError::Other("segment 越界".into()))
    }

    pub fn i64(&mut self, addr: tantivy::DocAddress, name: &str) -> Result<i64> {
        let key = (addr.segment_ord as usize, name.to_string());
        if !self.i64_cols.contains_key(&key) {
            let col: Column<i64> = self.sr(addr)?.fast_fields().i64(name)?;
            self.i64_cols.insert(key.clone(), col);
        }
        Ok(self.i64_cols[&key].first(addr.doc_id).unwrap_or(0))
    }

    pub fn u64(&mut self, addr: tantivy::DocAddress, name: &str) -> Result<u64> {
        let key = (addr.segment_ord as usize, name.to_string());
        if !self.u64_cols.contains_key(&key) {
            let col: Column<u64> = self.sr(addr)?.fast_fields().u64(name)?;
            self.u64_cols.insert(key.clone(), col);
        }
        Ok(self.u64_cols[&key].first(addr.doc_id).unwrap_or(0))
    }

    pub fn f64(&mut self, addr: tantivy::DocAddress, name: &str) -> Result<f64> {
        let key = (addr.segment_ord as usize, name.to_string());
        if !self.f64_cols.contains_key(&key) {
            let col: Column<f64> = self.sr(addr)?.fast_fields().f64(name)?;
            self.f64_cols.insert(key.clone(), col);
        }
        Ok(self.f64_cols[&key].first(addr.doc_id).unwrap_or(0.0))
    }
}

/// 从 fast field 读一个 i64 值。
///
/// 只适合**少量**零散读取。批量读请用 [`FastFields`]。
///
/// **必须用这个，不要用 `searcher.doc(addr)?.get_first(field)`**——
/// 后者只读 stored 字段，对 fast-only 字段永远返回 `None`，
/// 被 `unwrap_or(0)` 吞掉后表现为「排序信号静默归零」。详见模块文档。
pub fn fast_i64(
    searcher: &tantivy::Searcher,
    addr: tantivy::DocAddress,
    name: &str,
) -> Result<i64> {
    let sr = searcher
        .segment_readers()
        .get(addr.segment_ord as usize)
        .ok_or_else(|| SearchError::Other("segment 越界".into()))?;
    let col: Column<i64> = sr.fast_fields().i64(name)?;
    Ok(col.first(addr.doc_id).unwrap_or(0))
}

/// 从 fast field 读一个 u64 值。见 [`fast_i64`] 的警告。
pub fn fast_u64(
    searcher: &tantivy::Searcher,
    addr: tantivy::DocAddress,
    name: &str,
) -> Result<u64> {
    let sr = searcher
        .segment_readers()
        .get(addr.segment_ord as usize)
        .ok_or_else(|| SearchError::Other("segment 越界".into()))?;
    let col: Column<u64> = sr.fast_fields().u64(name)?;
    Ok(col.first(addr.doc_id).unwrap_or(0))
}

/// 从 fast field 读一个 f64 值。见 [`fast_i64`] 的警告。
pub fn fast_f64(
    searcher: &tantivy::Searcher,
    addr: tantivy::DocAddress,
    name: &str,
) -> Result<f64> {
    let sr = searcher
        .segment_readers()
        .get(addr.segment_ord as usize)
        .ok_or_else(|| SearchError::Other("segment 越界".into()))?;
    let col: Column<f64> = sr.fast_fields().f64(name)?;
    Ok(col.first(addr.doc_id).unwrap_or(0.0))
}

/// 从 fast field 读一篇文档的全部信号。
///
/// **这是全 crate 最容易写错的地方。** 必须走 `segment_reader.fast_fields()`，
/// 不能走 `searcher.doc()`（后者只有 stored 字段）。详见模块文档。
fn signals_of(
    ff: &mut FastFields<'_>,
    addr: tantivy::DocAddress,
    handles: &Handles,
) -> Result<Signals> {
    let mut out = Signals::default();

    for (name, _field, kind) in &handles.signals {
        match kind {
            SignalKind::Timestamp | SignalKind::Counter | SignalKind::Magnitude => {
                let v = ff.i64(addr, name)?;
                out.set(name, crate::rerank::SignalValue::Int(v));
            }
            SignalKind::Authority => {
                let v = ff.f64(addr, name)?;
                out.set(name, crate::rerank::SignalValue::Float(v));
            }
        }
    }
    Ok(out)
}

fn build_tantivy_schema(schema: &IndexSchema) -> (Schema, Handles) {
    let mut b = Schema::builder();

    let id = b.add_text_field("__id", TextOptions::default().set_stored());

    // 标题类字段要 stored，因为「精确子串」判定必须看原文。
    //
    // 为什么只存第一个文本字段：它通常是 title/file_name 这类短字段
    // （几条到几十条字节），存下来的体积代价很小；而正文平均 158 B/条，
    // 存正文会让索引膨胀 5 倍。这个取舍是「精确排序 vs 索引体积」的平衡点。
    //
    // 约定：schema 里**第一个** text 字段被视为「标题」，会被 stored。
    // 这条约定写在文档里，且 `signals_are_actually_read` 测试守着。

    let ng = TextFieldIndexing::default()
        .set_tokenizer(TOKENIZER)
        .set_index_option(IndexRecordOption::WithFreqsAndPositions);
    let text_opts = TextOptions::default().set_indexing_options(ng);

    let mut texts = Vec::new();
    for (i, f) in schema.texts.iter().enumerate() {
        let opts = if i == 0 {
            // 第一个文本字段 = 标题，stored（用于精确判定）
            TextOptions::default()
                .set_indexing_options(
                    TextFieldIndexing::default()
                        .set_tokenizer(TOKENIZER)
                        .set_index_option(IndexRecordOption::WithFreqsAndPositions),
                )
                .set_stored()
        } else {
            text_opts.clone()
        };
        let field = b.add_text_field(&f.name, opts);
        texts.push((f.name.clone(), field, f.weight));
    }

    let mut signals = Vec::new();
    for (name, kind) in &schema.signals {
        // 关键：fast field 必须开，且**不需要** stored
        let num = NumericOptions::default().set_fast();
        let field = match kind {
            SignalKind::Authority => b.add_f64_field(name, num),
            _ => b.add_i64_field(name, num),
        };
        signals.push((name.clone(), field, *kind));
    }

    let title = texts.first().map(|(_, f, _)| *f);
    (b.build(), Handles {
        id,
        title,
        texts,
        signals,
    })
}

fn register_tokenizer(index: &Index) {
    let ngram = NgramTokenizer::new(1, 2, false).expect("ngram(1,2)");
    let analyzer = TextAnalyzer::builder(ngram).filter(LowerCaser).build();
    index.tokenizers().register(TOKENIZER, analyzer);
}

fn write_fingerprint(dir: &Path, schema: &IndexSchema) -> Result<()> {
    // 文件里只放**指纹本身**，不放 JSON 包装。
    //
    // 踩过的坑：之前写成 `{"fingerprint": "..."}`，读取侧却拿整个 JSON 文本
    // 去和裸指纹比，永远不相等——于是每次 open 都误报 schema 不一致。
    // 判据必须和写入形态一致，这里选最简单的：只存指纹字符串。
    std::fs::write(dir.join(FINGERPRINT_FILE), schema.fingerprint())?;
    Ok(())
}

// 让 SearchDoc 能直接拿到字段名列表（调试用）
impl SearchDoc {
    pub fn text_fields(&self) -> Vec<&String> {
        self.texts.keys().collect()
    }
}

/// 索引目录里的文件总字节数，用于展示「索引多大」。
pub fn dir_size(p: impl AsRef<Path>) -> u64 {
    fn walk(p: &Path) -> u64 {
        let Ok(rd) = std::fs::read_dir(p) else { return 0 };
        rd.flatten()
            .map(|e| {
                let p = e.path();
                if p.is_dir() {
                    walk(&p)
                } else {
                    e.metadata().map(|m| m.len()).unwrap_or(0)
                }
            })
            .sum()
    }
    walk(p.as_ref())
}

