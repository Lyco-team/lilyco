//! 索引 schema：业务方声明「要搜什么」和「按什么排」。
//!
//! 本模块是 **`no_std` 的**（只依赖 `core` + `alloc` + serde）。
//!
//! 内核不预设字段。tgsearch 需要 `file_name`/`mime`/`views`，博客站需要
//! `title`/`author`/`published_at`，电商需要 `name`/`price`/`sold`——
//! 这些差异全部由 `IndexSchema` 表达，内核只认「文本字段」和「信号字段」两类。

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

/// 排序信号的类型。决定精排时怎么归一化。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalKind {
    /// 时间戳（秒级 Unix）。精排用指数衰减：越新越高。
    Timestamp,
    /// 计数（浏览量/销量/点赞）。精排用 log 压缩，防单条爆款压制全部。
    Counter,
    /// 权威度（0.0–1.0 的相对刻度，业务方自己归一化好）。
    /// 典型来源：站点权重、作者粉丝数、频道订阅数。
    Authority,
    /// 数值大小（字节数/价格）。精排只用来做「太小/太大」的软惩罚。
    Magnitude,
}

impl SignalKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            SignalKind::Timestamp => "timestamp",
            SignalKind::Counter => "counter",
            SignalKind::Authority => "authority",
            SignalKind::Magnitude => "magnitude",
        }
    }
}

/// 一个可搜文本字段。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldSpec {
    /// 字段名。查询时用它做 `field:词` 限定。
    pub name: String,
    /// 字段权重。同一个词命中 `title` 比命中 `body` 更相关。
    ///
    /// 实现方式：查询侧用 `BoostQuery` 乘分数。
    ///
    /// **不要**改成「建索引时重复写入 N 遍」——那会同时放大 fieldnorm
    /// （文档长度），BM25 的长度归一化反过来惩罚该字段，权重越大越吃亏。
    /// 这个错误写法在抽取前真实存在过，且不报错、只是悄悄排错。
    pub weight: f32,
}

/// 索引 schema。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexSchema {
    /// 可搜文本字段，按声明顺序。
    pub texts: Vec<FieldSpec>,
    /// 排序信号：名字 → 类型。
    pub signals: BTreeMap<String, SignalKind>,
}

impl IndexSchema {
    pub fn builder() -> IndexSchemaBuilder {
        IndexSchemaBuilder::default()
    }

    pub fn text_field(&self, name: &str) -> Option<&FieldSpec> {
        self.texts.iter().find(|f| f.name == name)
    }

    /// schema 指纹：用于检测索引目录里的 schema 与当前声明是否一致。
    ///
    /// 只对**结构**做指纹，不含 weight——调权重不必重建索引（权重体现为
    /// 重复写入次数，真要改还是得重建，但这里不强制拦）。
    pub fn fingerprint(&self) -> String {
        let mut s = String::new();
        for f in &self.texts {
            s.push_str(&f.name);
            s.push(',');
        }
        s.push('|');
        for (name, kind) in &self.signals {
            s.push_str(name);
            s.push(':');
            s.push_str(kind.as_str());
            s.push(',');
        }
        // 简单哈希足够：这不是加密，只是防「拿旧索引配新代码」
        let mut h: u64 = 0xcbf29ce484222325;
        for b in s.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        format!("{h:016x}")
    }
}

#[derive(Debug, Default)]
pub struct IndexSchemaBuilder {
    texts: Vec<FieldSpec>,
    signals: BTreeMap<String, SignalKind>,
}

impl IndexSchemaBuilder {
    /// 声明一个可搜文本字段。`weight` 默认 1.0。
    pub fn text(mut self, name: impl Into<String>, weight: f32) -> Self {
        self.texts.push(FieldSpec {
            name: name.into(),
            weight: weight.max(0.0),
        });
        self
    }

    /// 声明一个排序信号。
    pub fn signal(mut self, name: impl Into<String>, kind: SignalKind) -> Self {
        self.signals.insert(name.into(), kind);
        self
    }

    pub fn build(self) -> IndexSchema {
        assert!(
            !self.texts.is_empty(),
            "至少要有一个文本字段，否则索引里没有任何可搜内容"
        );
        IndexSchema {
            texts: self.texts,
            signals: self.signals,
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    fn sample() -> IndexSchema {
        IndexSchema::builder()
            .text("title", 3.0)
            .text("body", 1.0)
            .signal("created_at", SignalKind::Timestamp)
            .signal("views", SignalKind::Counter)
            .build()
    }

    #[test]
    fn builder_keeps_field_order() {
        let s = sample();
        assert_eq!(s.texts[0].name, "title");
        assert_eq!(s.texts[1].name, "body");
    }

    #[test]
    #[cfg(feature = "std")]
    fn builder_rejects_empty() {
        let r = std::panic::catch_unwind(|| IndexSchema::builder().build());
        assert!(
            r.is_err(),
            "没有文本字段的 schema 必须当场报错，不能生成空索引"
        );
    }

    #[test]
    fn fingerprint_is_stable() {
        assert_eq!(sample().fingerprint(), sample().fingerprint());
    }

    #[test]
    fn fingerprint_changes_when_field_added() {
        let a = sample().fingerprint();
        let b = IndexSchema::builder()
            .text("title", 3.0)
            .text("body", 1.0)
            .text("tags", 1.0)
            .signal("created_at", SignalKind::Timestamp)
            .signal("views", SignalKind::Counter)
            .build()
            .fingerprint();
        assert_ne!(a, b, "加字段必须改变指纹，否则会拿旧索引配新代码");
    }

    #[test]
    fn fingerprint_changes_when_signal_kind_changes() {
        let a = sample().fingerprint();
        let b = IndexSchema::builder()
            .text("title", 3.0)
            .text("body", 1.0)
            .signal("created_at", SignalKind::Timestamp)
            .signal("views", SignalKind::Authority) // 改了类型
            .build()
            .fingerprint();
        assert_ne!(a, b);
    }

    #[test]
    fn negative_weight_is_clamped() {
        let s = IndexSchema::builder().text("x", -5.0).build();
        assert_eq!(s.texts[0].weight, 0.0);
    }
}
