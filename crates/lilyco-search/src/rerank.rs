//! 排序信号与精排。
//!
//! # 为什么是线性融合而不是 LTR
//!
//! 学习排序（LTR）需要标注数据。这个 crate 的使用场景（个人站点、
//! 内部工具、边缘设备）通常没有标注集，硬上 LTR 等于用随机权重。
//!
//! 线性融合的每个项都能用一句话解释、能单独关掉、能在线上日志里核对。
//! 对「召回优先」的中文检索，可解释性比那 2% 的线上指标更值钱。
//!
//! # 信号
//!
//! | 信号 | 默认权重 | 理由 |
//! |---|---|---|
//! | BM25 | 1.0（基线） | 词频 + 逆文档频率 + 长度归一化 |
//! | 精确子串 | 4.0 | ngram 必然误召回，靠原文完整匹配压回去 |
//! | 权威度 | 0.35 | 同类文档里「更可信来源」优先 |
//! | 新鲜度 | 0.6 | 半衰期 365 天，旧文档不淘汰但降权 |
//! | 热度 | 0.2 | log 压缩，防单条爆款压制全部 |
//! | 质量 | 0.3 | 太小/占位/半成品降权 |
//! | 极短文本 | -0.8 | 纯占位没有检索价值 |
//!
//! 本模块是 **`no_std` 的**：只做纯计算。唯一的环境依赖是「当前时间」，
//! 用 `cfg(feature = "std")` 分叉——无 std 时返回 0，新鲜度项自动失效，
//! 其余信号照常工作（这是合理的降级，不是缺失）。

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use crate::schema::{IndexSchema, SignalKind};

/// 一个信号值。只有三种，够用且省空间。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SignalValue {
    Int(i64),
    Float(f64),
}

impl SignalValue {
    pub fn as_i64(self) -> i64 {
        match self {
            SignalValue::Int(v) => v,
            SignalValue::Float(v) => v as i64,
        }
    }

    pub fn as_f64(self) -> f64 {
        match self {
            SignalValue::Int(v) => v as f64,
            SignalValue::Float(v) => v,
        }
    }
}

impl Default for SignalValue {
    fn default() -> Self {
        SignalValue::Int(0)
    }
}

/// 一篇文档的全部排序信号。
#[derive(Debug, Clone, Default)]
pub struct Signals {
    inner: BTreeMap<String, SignalValue>,
}

impl Signals {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn timestamp(mut self, name: &str, ts: i64) -> Self {
        self.inner.insert(name.to_string(), SignalValue::Int(ts));
        self
    }

    pub fn counter(mut self, name: &str, n: i64) -> Self {
        self.inner.insert(name.to_string(), SignalValue::Int(n));
        self
    }

    pub fn magnitude(mut self, name: &str, n: i64) -> Self {
        self.inner.insert(name.to_string(), SignalValue::Int(n));
        self
    }

    pub fn authority(mut self, name: &str, v: f64) -> Self {
        self.inner
            .insert(name.to_string(), SignalValue::Float(v.clamp(0.0, 1.0)));
        self
    }

    pub fn set(&mut self, name: &str, v: SignalValue) {
        self.inner.insert(name.to_string(), v);
    }

    pub fn get(&self, name: &str) -> SignalValue {
        self.inner.get(name).copied().unwrap_or_default()
    }

    /// 区分「没设置」和「设置成 0」。短文本惩罚必须用这个——
    /// 否则所有没带该信号的文档都会被当成 0 长度无限重罚。
    pub fn get_opt(&self, name: &str) -> Option<SignalValue> {
        self.inner.get(name).copied()
    }

    pub fn get_i64(&self, name: &str) -> i64 {
        self.get(name).as_i64()
    }

    pub fn get_f64(&self, name: &str) -> f64 {
        self.get(name).as_f64()
    }

    /// 显式标记「查询词是该文档原文的完整子串」。
    ///
    /// ngram 索引必然误召回（`1.2.3` 会命中 `1.34.12.2`，因为共享 `1`/`.`/`2`）。
    /// 内核看不到原文（正文不进 fast field，太贵），所以这个判定必须由
    /// 业务侧在建索引时算好、作为一个信号存进来。
    ///
    /// 不设这个信号时精排**不会**给任何文档加精确分——宁可少加 4 分，
    /// 也不要给不相关文档乱加 4 分。
    pub fn exact(mut self, hit: bool) -> Self {
        self.inner.insert(
            EXACT_KEY.to_string(),
            SignalValue::Int(if hit { 1 } else { 0 }),
        );
        self
    }

    /// 文本长度，用于「极短文本惩罚」。
    pub fn text_len(mut self, n: usize) -> Self {
        self.inner
            .insert(TXT_LEN_KEY.to_string(), SignalValue::Int(n as i64));
        self
    }
}

/// 精确子串信号的保留键名。
pub const EXACT_KEY: &str = "__exact";
/// 文本长度信号的保留键名。
pub const TXT_LEN_KEY: &str = "__txt_len";

/// 精排权重。全部可调，默认值来自实测。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankWeights {
    /// 精确子串命中。ngram 会误召回，这是唯一解药。
    pub exact: f64,
    /// 权威度。
    pub authority: f64,
    /// 新鲜度。
    pub freshness: f64,
    /// 新鲜度半衰期（天）。
    pub freshness_half_life_days: f64,
    /// 热度。
    pub popularity: f64,
    /// 质量。
    pub quality: f64,
    /// 极短文本惩罚（负数）。
    pub short_text: f64,
}

impl Default for RankWeights {
    fn default() -> Self {
        Self {
            exact: 4.0,
            authority: 0.35,
            freshness: 0.6,
            freshness_half_life_days: 365.0,
            popularity: 0.2,
            quality: 0.3,
            short_text: -0.8,
        }
    }
}

/// 精排器。
pub struct Rerank {
    w: RankWeights,
    /// 各信号在 schema 里的名字，按类型挑第一个。
    ts_field: Option<String>,
    counter_fields: Vec<String>,
    authority_field: Option<String>,
    /// 全部 Magnitude 字段。不能只取第一个——调用方可能同时声明
    /// `size`（体积）和 `__txt_len`（文本长度）等多个 Magnitude，
    /// 只取第一个会静默漏掉其它信号（实测踩过）。
    magnitude_fields: Vec<String>,
    /// schema 里是否声明了保留键，避免每次都去查。
    has_txt_len: bool,
}

impl Rerank {
    pub fn new(schema: IndexSchema) -> Self {
        Self::with_weights(schema, RankWeights::default())
    }

    pub fn with_weights(schema: IndexSchema, w: RankWeights) -> Self {
        let mut ts_field = None;
        let mut counter_fields = Vec::new();
        let mut authority_field = None;
        let mut magnitude_fields: Vec<String> = Vec::new();
        for (name, kind) in &schema.signals {
            match kind {
                SignalKind::Timestamp if ts_field.is_none() => ts_field = Some(name.clone()),
                SignalKind::Counter => counter_fields.push(name.clone()),
                SignalKind::Authority if authority_field.is_none() => {
                    authority_field = Some(name.clone())
                }
                SignalKind::Magnitude => magnitude_fields.push(name.clone()),
                _ => {}
            }
        }
        let has_txt_len = schema.signals.contains_key(TXT_LEN_KEY);
        Self {
            w,
            ts_field,
            counter_fields,
            authority_field,
            magnitude_fields,
            has_txt_len,
        }
    }

    pub fn weights(&self) -> &RankWeights {
        &self.w
    }

    /// 计算最终分。
    ///
    /// `bm25` **必须是归一化到 0..1 的值**（见 [`crate::Engine::search_with`]）。
    /// 直接传原始 BM25（实测可达 300+）会让所有精排信号的权重量级归零，
    /// 表现为「排序信号完全不生效」——而且不报错。
    ///
    /// `qn` 是已归一化的查询词（见 [`crate::normalize`]）。
    ///
    /// `qn` 目前只用于「要不要算精确分」的前置判断；真正的子串判定
    /// 由 [`Signals::exact`] 在建索引时算好。这样内核不需要存原文。
    pub fn score(&self, bm25: f64, sig: &Signals, qn: &str) -> f64 {
        let mut s = bm25;

        // 1) 精确子串
        if !qn.is_empty() && sig.get_i64(EXACT_KEY) > 0 {
            s += self.w.exact;
        }

        // 2) 权威度：业务侧已归一化到 0..1
        if let Some(f) = &self.authority_field {
            s += sig.get_f64(f) * self.w.authority;
        }

        // 3) 新鲜度：指数衰减，半衰期可配
        if let Some(f) = &self.ts_field {
            let ts = sig.get_i64(f);
            if ts > 0 {
                let now = now_secs();
                if now > 0 {
                    let age_days = ((now - ts).max(0) as f64) / 86400.0;
                    let half = if self.w.freshness_half_life_days < 1.0 {
                        1.0
                    } else {
                        self.w.freshness_half_life_days
                    };
                    s += pow_half(age_days / half) * self.w.freshness;
                }
            }
        }

        // 4) 热度：log2 压缩后归一到 0..1
        //
        // 为什么 log：浏览量分布是幂律的。线性相加会让一条千万播放的
        // 内容压死全部；log 后 1 万 → 13.3、1000 万 → 23.3，差距可接受。
        if !self.counter_fields.is_empty() {
            let mut pop = 0.0;
            for f in &self.counter_fields {
                let v = sig.get_i64(f);
                let v = if v < 0 { 0 } else { v };
                pop += log2_1p(v as f64);
            }
            let mut norm = pop / 30.0;
            if norm > 1.0 {
                norm = 1.0;
            }
            s += norm * self.w.popularity;
        }

        // 5) 质量：体积太小多半是坏文件/占位。
        //
        // 遍历全部 Magnitude 字段，但跳过保留键 `__txt_len`（那是长度不是体积）。
        for f in &self.magnitude_fields {
            if f == TXT_LEN_KEY {
                continue;
            }
            let Some(v) = sig.get_opt(f) else { continue };
            let m = v.as_i64();
            let mut qual: f64 = 0.0;
            if m > 1 << 20 {
                qual += 0.3;
            }
            if m > 0 && m < 4096 {
                qual -= 0.5;
            }
            let qual = qual.clamp(-0.5, 1.0);
            s += qual * self.w.quality;
        }

        // 6) 极短文本惩罚
        //
        // 注意 `has_explicit` 而不是「值 < 8」：未设置该信号时 `get` 返回 0，
        // 0 < 8 会让所有不带这个信号的文档都被误罚 -0.8。
        // 这个坑在测试里被抓住过（zero_signals_leave_bm25_untouched）。
        if self.has_txt_len {
            if let Some(v) = sig.get_opt(TXT_LEN_KEY) {
                if v.as_i64() < 8 {
                    s += self.w.short_text;
                }
            }
        }

        if s < 0.0 {
            0.0
        } else {
            s
        }
    }
}

/// `0.5^n`，不依赖 `std::f64::powf`（那是 std-only）。
fn pow_half(x: f64) -> f64 {
    #[cfg(feature = "std")]
    {
        0.5f64.powf(x)
    }
    #[cfg(not(feature = "std"))]
    {
        // no_std 下没有 powf。用 exp2 的近似：0.5^x = 2^-x，
        // 对排序足够（新鲜度只需要单调递减）。
        // 用整数幂 + 线性插值近似，误差不影响排序决策。
        let neg = -x;
        // no_std 没有 floor()，用「向零截断 + 负数修正」实现
        let mut n = neg as i64 as f64;
        if neg < 0.0 && n != neg {
            n -= 1.0;
        }
        let frac = neg - n;
        let base = pow2_int(n as i64);
        // 2^frac ≈ 1 + 0.693*frac（小范围内足够）
        base * (1.0 + 0.693147 * frac)
    }
}

/// `2^n` 整数次幂（no_std 辅助）。
#[cfg(not(feature = "std"))]
fn pow2_int(n: i64) -> f64 {
    let mut v = 1.0f64;
    if n >= 0 {
        for _ in 0..n.min(1024) {
            v *= 2.0;
        }
    } else {
        for _ in 0..(-n).min(1024) {
            v *= 0.5;
        }
    }
    v
}

/// `log2(1+x)`，不依赖 `std::f64::log2`。
fn log2_1p(x: f64) -> f64 {
    let v = x + 1.0;
    if v <= 1.0 {
        return 0.0;
    }
    #[cfg(feature = "std")]
    {
        v.log2()
    }
    #[cfg(not(feature = "std"))]
    {
        // no_std：整数部分用位长，小数部分用线性近似
        let mut n = 0i32;
        let mut t = v;
        while t >= 2.0 {
            t *= 0.5;
            n += 1;
        }
        n as f64 + (t - 1.0)
    }
}

/// 当前 Unix 秒。
///
/// `no_std` 下返回 0，新鲜度项自动失效（其余信号正常工作）。
/// 需要新鲜度时，业务侧可显式把「文档年龄（天）」作为 `SignalKind::Magnitude`
/// 传进来，用自己的时钟算——这是嵌入设备的正确做法。
fn now_secs() -> i64 {
    #[cfg(feature = "std")]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
    #[cfg(not(feature = "std"))]
    {
        0
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    fn schema() -> IndexSchema {
        IndexSchema::builder()
            .text("title", 1.0)
            .signal("ts", SignalKind::Timestamp)
            .signal("views", SignalKind::Counter)
            .signal("rank", SignalKind::Authority)
            .signal("size", SignalKind::Magnitude)
            .signal(TXT_LEN_KEY, SignalKind::Magnitude)
            .build()
    }

    #[test]
    fn authority_raises_score() {
        let r = Rerank::new(schema());
        let lo = r.score(10.0, &Signals::new().authority("rank", 0.0), "q");
        let hi = r.score(10.0, &Signals::new().authority("rank", 1.0), "q");
        assert!(hi > lo, "权威度必须能提高分数");
    }

    #[test]
    fn freshness_decays_with_age() {
        let r = Rerank::new(schema());
        let now = now_secs();
        if now == 0 {
            return; // no_std 下无时钟，跳过
        }
        let fresh = r.score(10.0, &Signals::new().timestamp("ts", now), "q");
        let old = r.score(
            10.0,
            &Signals::new().timestamp("ts", now - 86400 * 365 * 5),
            "q",
        );
        assert!(fresh > old, "新的必须比旧的分数高：{fresh} vs {old}");
    }

    #[test]
    fn popularity_is_log_compressed() {
        let r = Rerank::new(schema());
        let small = r.score(10.0, &Signals::new().counter("views", 10), "q");
        let big = r.score(10.0, &Signals::new().counter("views", 10_000_000), "q");
        assert!(big > small);
        assert!(big - small < 1.0, "log 压缩没生效：{big} vs {small}");
    }

    #[test]
    fn tiny_file_is_penalized() {
        let r = Rerank::new(schema());
        let tiny = r.score(10.0, &Signals::new().magnitude("size", 100), "q");
        let normal = r.score(10.0, &Signals::new().magnitude("size", 10 << 20), "q");
        assert!(
            normal > tiny,
            "几百字节的文件应该降权：tiny={tiny} normal={normal}"
        );
    }

    #[test]
    fn score_never_negative() {
        let r = Rerank::new(schema());
        let s = r.score(0.0, &Signals::new().magnitude("size", 1), "q");
        assert!(s >= 0.0, "分数不能为负：{s}");
    }

    #[test]
    fn zero_signals_leave_bm25_untouched() {
        let r = Rerank::new(schema());
        let s = r.score(12.5, &Signals::new(), "q");
        assert!((s - 12.5).abs() < 1e-9, "无信号时不应改变 BM25：{s}");
    }

    #[test]
    fn exact_signal_boosts() {
        let r = Rerank::new(schema());
        let plain = r.score(10.0, &Signals::new(), "露出");
        let exact = r.score(10.0, &Signals::new().exact(true), "露出");
        assert!((exact - plain - 4.0).abs() < 1e-9, "精确命中应加 4 分");
    }

    #[test]
    fn exact_ignored_when_query_empty() {
        let r = Rerank::new(schema());
        let a = r.score(10.0, &Signals::new().exact(true), "");
        assert!((a - 10.0).abs() < 1e-9, "空查询不应触发精确加分");
    }

    #[test]
    fn short_text_penalized() {
        let r = Rerank::new(schema());
        let short = r.score(10.0, &Signals::new().text_len(2), "q");
        let normal = r.score(10.0, &Signals::new().text_len(100), "q");
        assert!(normal > short, "极短文本应降权");
    }
}
