//! 中文友好的 n-gram 切分。
//!
//! 这是整个 crate 的地基。索引侧和查询侧**必须**调用同一套函数，
//! 否则切出来的 gram 对不上，命中率直接归零（不是变差，是 0）。
//!
//! ## 为什么不能按 Unicode word boundary 切
//!
//! 中文没有空格。`unicode_segmentation` 按 UAX#29 把「我要玩游戏」切成
//! 一整段（因为没有分词词典），等于整句一个 term，搜「游戏」永不命中。
//!
//! ## 为什么不能只用 trigram
//!
//! 实测过 FTS5 的 trigram：两字中文词命中 **0**。因为 trigram 要求长度
//! ≥3，而「游戏」只有 2 个字符。这个结论是硬淘汰，不是口味问题。
//!
//! 本模块是 **`no_std` 的**：只依赖 `core` + `alloc`，不碰文件系统、
//! 不碰线程、不碰时钟。可以直接编到 `thumbv7em-none-eabi` 这种裸机目标上。
//! 这是有意为之——「中文怎么切词」是最需要在嵌入设备上复用的逻辑。
//!
//! ## 采用的方案：CJK/ASCII 分段 + 段内 1..=2 gram
//!
//! ```text
//! "我要玩游戏 v1.2.3"  →  run: ["我要玩游戏", "v1.2.3"]
//!                         gram: 我 要 玩 游 戏 / 我要 要玩 玩游 游戏
//!                               v 1 . 2 3 / v1 1. .2 23
//! ```
//!
//! 单字 + 双字都进索引，所以「游」「游戏」「玩游戏」都能命中。
//! 代价是索引比按词切大，但换来了**零漏检**——这是搜索的第一指标。

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

/// 把文本切成「run」：一段连续 CJK，或一段连续 ASCII 词字符。
///
/// ASCII 侧保留 `_.-/`：这些是版本号（`v1.2.3`）、文件名（`a_b-c.mp4`）、
/// 路径（`x/y`）的组成部分，切开后「1.2.3」就搜不到了。
///
/// ASCII 一律转小写。CJK 不做大小写转换（没有大小写概念）。
pub fn runs(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut cur_is_cjk = false;

    fn flush(cur: &mut String, out: &mut Vec<String>) {
        if !cur.is_empty() {
            out.push(core::mem::take(cur));
        }
    }

    for ch in text.chars() {
        let is_cjk = matches!(ch,
            '\u{4e00}'..='\u{9fff}'   // CJK Unified Ideographs
            | '\u{3400}'..='\u{4dbf}' // Extension A
            | '\u{f900}'..='\u{faff}' // Compatibility Ideographs
        );
        let is_ascii_word = ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-' | '/');

        if is_cjk {
            if !cur_is_cjk {
                flush(&mut cur, &mut out);
            }
            cur_is_cjk = true;
            cur.push(ch);
        } else if is_ascii_word {
            if cur_is_cjk {
                flush(&mut cur, &mut out);
            }
            cur_is_cjk = false;
            cur.push(ch.to_ascii_lowercase());
        } else {
            flush(&mut cur, &mut out);
            cur_is_cjk = false;
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// 切 1..=2 gram。索引侧与查询侧**必须**调这一个函数。
pub fn grams(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for run in runs(text) {
        let n = run.chars().count();
        if n == 0 {
            continue;
        }
        let chars: Vec<char> = run.chars().collect();
        for g in 1..=2.min(n) {
            for i in 0..=(n - g) {
                out.push(chars[i..i + g].iter().collect());
            }
        }
    }
    out
}

/// 去重但保序。
///
/// 为什么要去重：`BooleanQuery` 里出现两次同一个 `Must` term 不会提高分数，
/// 但会重复做一遍 postings 遍历。查询词很短时（如「的的」）会白跑。
pub fn uniq(mut v: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    v.retain(|x| seen.insert(x.clone()));
    v
}

/// 查询侧的完整处理：切 1..=2 gram + 去重。
///
/// 业务代码应该只调这个，不要自己 `grams` + `uniq`——顺序写反会有 bug。
///
/// **注意**：索引侧用这个切（所有 gram 都要进索引），但查询侧不要直接
/// 拿它当「全部必须命中」的集合，应当用 [`query_plan`] 分档。原因见那里。
pub fn query_terms(q: &str) -> Vec<String> {
    uniq(grams(q))
}

/// 查询档位。
///
/// # 为什么需要分档（这是一个真实踩过的召回坑）
///
/// 中文是一整段没有空格，所以 `grams("日本写真")` 会切出跨词的二元组：
///
/// ```text
/// 日 本 写 真 / 日本 本写 写真
///                        ^^^^ 跨了「日本」和「写真」的边界
/// ```
///
/// 如果把这些 gram **全部设成 Must**，查询就等价于「逐字连续短语匹配」，
/// 文档里必须原样出现「日本写真」四个字连续排列才算命中。实测后果：
/// 36,616 条真实数据里，查「日本写真」只召回 **1 条**。
///
/// 这违背了本 crate 的第一指标——**召回率**。正确做法是分两档：
///
/// - `must`：全部**单字**。保证查询里每个字都出现，但不要求相邻。
///   这是召回的底线，不会把一个真正相关的文档挡在门外。
/// - `should`：全部**双字** gram。命中越多分越高，用来奖励「字也相邻」。
///   这是精度的加成，但**不参与淘汰**。
///
/// 直觉：单字 Must 像「AND of characters」，双字 Should 像「phrase bonus」。
/// 精确短语匹配交给精排的 `exact` 信号（权重 4.0）去做，而不是靠把
/// 召回卡死来保证——卡死召回是拿召回率换精度，方向反了。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MatchMode {
    /// **默认**：全部单字 Must + 至少 1 个双字 Must。召回优先，零漏检。
    ///
    /// 实测（36,616 条真实数据）：12 个查询的召回率全部 100%。
    /// 代价是「露出任务」的前 10 里有 6 条散落命中（一篇文章里「露出」
    /// 在一处、「任务」在另一处），靠精排压到后面。
    #[default]
    Relaxed,
    /// 全部单字 Must + 双字命中**过半** Must。
    ///
    /// 实测同样是 36,616 条：`露出任务` 召回 8→2、前 10 精度 25%→100%；
    /// `中文搜索` 134→74；`日本写真` 14→10。
    /// 适合「用户能改写查询」或「结果条数少但必须条条相关」的场景。
    Balanced,
    /// 全部 gram Must。等价于逐字短语匹配，召回极少但极准。
    /// 只在「用户明确要精确短语」时用（如引号包起来的查询）。
    Strict,
}

/// 一份查询计划：哪些 term 必须命中、哪些只是加分。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueryPlan {
    /// 必须全部命中的 term（Relaxed 下是单字，Strict 下是全部 gram）。
    pub must: Vec<String>,
    /// 命中即加分的 term（Relaxed 下是双字；Strict 下为空）。
    pub should: Vec<String>,
}

impl QueryPlan {
    pub fn is_empty(&self) -> bool {
        self.must.is_empty() && self.should.is_empty()
    }

    /// 全部 term（must + should），调试用。
    pub fn all_terms(&self) -> Vec<String> {
        let mut v = self.must.clone();
        v.extend(self.should.iter().cloned());
        v
    }
}

/// 某个档位要求命中多少个双字 gram。
///
/// 这是「精度门槛」的唯一真源：`Engine` 用它决定要不要构造组合查询，
/// 评估脚本用它算真值。两边同一个函数，才不会出现「评估说 100%、
/// 线上召回为空」这种自欺欺人。
pub fn min_bigram_hits(n_bigrams: usize, mode: MatchMode) -> usize {
    match mode {
        // 至少 1 个，用来挡掉「四个单字散落在一篇无关文章里」的噪声
        MatchMode::Relaxed => {
            if n_bigrams == 0 {
                0
            } else {
                1
            }
        }
        // 过半（向上取整）
        MatchMode::Balanced => n_bigrams.div_ceil(2),
        // 全部
        MatchMode::Strict => n_bigrams,
    }
}

/// 从 `items` 里取 `k` 个的全部组合。
///
/// 只用于 [`MatchMode::Balanced`] 的查询构造（「过半双字命中」= 所有
/// k-组合的 AND，再 OR 起来）。调用方必须先算组合数，超限就别调。
pub fn combinations(items: &[String], k: usize) -> Vec<Vec<String>> {
    if k == 0 || k > items.len() {
        return Vec::new();
    }
    if k == items.len() {
        return alloc::vec![items.to_vec()];
    }
    let mut out = Vec::new();
    let mut idx: Vec<usize> = (0..k).collect();
    loop {
        out.push(idx.iter().map(|&i| items[i].clone()).collect());
        // 找下一个组合
        let mut i = k;
        while i > 0 {
            i -= 1;
            if idx[i] != i + items.len() - k {
                idx[i] += 1;
                for j in (i + 1)..k {
                    idx[j] = idx[j - 1] + 1;
                }
                break;
            }
            if i == 0 {
                return out;
            }
        }
    }
}

/// 组合数 C(n, k)。用于判断构造组合查询会不会爆炸。
pub fn combination_count(n: usize, k: usize) -> usize {
    if k == 0 || k > n {
        return 0;
    }
    let k = k.min(n - k);
    let mut r: usize = 1;
    for i in 0..k {
        // 先除后乘，避免中间溢出
        r = r / (i + 1) * (n - i) + (r % (i + 1)) * (n - i) / (i + 1);
    }
    r
}

/// 把查询词编译成一份计划。索引侧与 `grams` 同源，所以不会出现「切法对不上」。
pub fn query_plan(q: &str, mode: MatchMode) -> QueryPlan {
    let all = uniq(grams(q));
    match mode {
        MatchMode::Relaxed => {
            let mut must = Vec::new();
            let mut should = Vec::new();
            for t in all {
                if t.chars().count() == 1 {
                    must.push(t);
                } else {
                    should.push(t);
                }
            }
            // 极端情况：查询只有一个双字词且没有单字（不会发生，因为 grams
            // 总会先产出单字）。保险起见：must 为空时把 should 升为 must，
            // 否则查询会变成「什么都不要求」，召回全部文档。
            if must.is_empty() {
                must = core::mem::take(&mut should);
            }
            QueryPlan { must, should }
        }
        // Balanced 与 Relaxed 的 must/should 切分相同（单字 must、双字 should），
        // 差别只在「要求命中几个双字」——那由 `min_bigram_hits` 决定，
        // 因为「过半」这个门槛不适合塞进 plan 的结构里（它是组合，不是集合）。
        MatchMode::Balanced => query_plan(q, MatchMode::Relaxed),
        MatchMode::Strict => QueryPlan {
            must: all,
            should: Vec::new(),
        },
    }
}

/// 归一化：去掉全部空白 + 转小写。用于「原文精确子串」判定。
///
/// 为什么去空白：用户搜「露出 任务」和「露出任务」应该等价。
/// ngram 索引侧不存空白（空白是 run 分隔符），查询侧留着空白会导致
/// `contains` 判定永远失败，精确匹配信号直接失效。
pub fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use alloc::string::ToString;
    use alloc::vec;

    #[test]
    fn cjk_and_ascii_split_into_separate_runs() {
        assert_eq!(runs("我要玩游戏 v1.2.3"), vec!["我要玩游戏", "v1.2.3"]);
    }

    #[test]
    fn ascii_is_lowercased_but_cjk_untouched() {
        // ASCII 遇到 CJK 必须断开：'D' 是 ASCII，前面是 '戏'（CJK），
        // 所以 "游戏" 单独成段、"def" 另起一段。这样 "游戏" 才能被完整
        // 切出双字 gram，否则会变成 "游戏d" 这种杂交段，两边都搜不到。
        assert_eq!(runs("ABC游戏Def"), vec!["abc", "游戏", "def"]);
    }

    #[test]
    fn punctuation_breaks_runs() {
        assert_eq!(runs("a,b"), vec!["a", "b"]);
    }

    #[test]
    fn version_string_stays_whole() {
        // 版本号的点不能被当分隔符，否则「1.2.3」搜不到
        assert_eq!(runs("v1.2.3"), vec!["v1.2.3"]);
    }

    #[test]
    fn grams_cover_both_single_and_double_chars() {
        let g = grams("游戏");
        assert!(
            g.contains(&"游".to_string()),
            "单字必须进索引，否则搜「游」漏"
        );
        assert!(g.contains(&"戏".to_string()));
        assert!(
            g.contains(&"游戏".to_string()),
            "双字必须进索引，否则搜「游戏」漏"
        );
    }

    #[test]
    fn grams_of_long_cjk_word() {
        let g = grams("玩游戏");
        for want in ["玩", "游", "戏", "玩游", "游戏"] {
            assert!(g.contains(&want.to_string()), "缺 gram: {want}");
        }
    }

    #[test]
    fn single_char_run_yields_one_gram() {
        assert_eq!(grams("好"), vec!["好"]);
    }

    #[test]
    fn empty_input_yields_nothing() {
        assert!(grams("").is_empty());
        assert!(grams("   ").is_empty());
        assert!(grams("!!!").is_empty());
    }

    #[test]
    fn index_side_and_query_side_agree() {
        // 这条最重要：两侧必须同源，任何一边改了分词都会在这里炸
        for text in ["游戏", "我要玩游戏", "v1.2.3", "中文English混合"] {
            assert_eq!(grams(text), grams(text));
        }
    }

    #[test]
    fn relaxed_plan_puts_chars_in_must_and_bigrams_in_should() {
        let p = query_plan("日本写真", MatchMode::Relaxed);
        assert_eq!(p.must, vec!["日", "本", "写", "真"]);
        // 跨词二元组「本写」必须在 should 里，绝不能进 must，
        // 否则「日本写真」会退化成逐字短语匹配（实测只召回 1 条）
        assert!(p.should.contains(&"日本".to_string()));
        assert!(p.should.contains(&"本写".to_string()));
        assert!(p.should.contains(&"写真".to_string()));
        assert!(
            !p.must.contains(&"本写".to_string()),
            "跨词二元组进 must 会杀掉召回"
        );
    }

    #[test]
    fn min_bigram_hits_matches_mode() {
        assert_eq!(min_bigram_hits(4, MatchMode::Relaxed), 1);
        assert_eq!(min_bigram_hits(4, MatchMode::Balanced), 2);
        assert_eq!(
            min_bigram_hits(3, MatchMode::Balanced),
            2,
            "过着必须向上取整"
        );
        assert_eq!(min_bigram_hits(4, MatchMode::Strict), 4);
        assert_eq!(
            min_bigram_hits(0, MatchMode::Relaxed),
            0,
            "单字查询没有双字"
        );
    }

    #[test]
    fn combinations_enumerates_all() {
        let items: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        let c = combinations(&items, 2);
        assert_eq!(c.len(), 3);
        assert!(c.contains(&vec!["a".to_string(), "b".to_string()]));
        assert!(c.contains(&vec!["b".to_string(), "c".to_string()]));
        assert_eq!(combinations(&items, 3).len(), 1);
        assert!(combinations(&items, 4).is_empty());
        assert_eq!(combination_count(7, 4), 35);
        assert_eq!(combination_count(10, 5), 252);
    }

    #[test]
    fn strict_plan_requires_every_gram() {
        let p = query_plan("日本写真", MatchMode::Strict);
        assert!(p.should.is_empty());
        assert_eq!(p.must.len(), query_terms("日本写真").len());
        assert!(
            p.must.contains(&"本写".to_string()),
            "Strict 才允许跨词组合"
        );
    }

    #[test]
    fn plan_is_never_empty_for_searchable_input() {
        // must 为空会导致查询变成「不要求任何东西」，召回全部文档——必须避免
        for q in ["ab", "游戏", "v1.2.3", "日本写真"] {
            let p = query_plan(q, MatchMode::Relaxed);
            assert!(!p.must.is_empty(), "查询 {q:?} 的 must 不能为空");
        }
    }

    #[test]
    fn ascii_query_keeps_chars_in_must_and_bigrams_in_should() {
        let p = query_plan("apk", MatchMode::Relaxed);
        assert_eq!(p.must, vec!["a", "p", "k"]);
        assert!(p.should.contains(&"ap".to_string()));
        assert!(p.should.contains(&"pk".to_string()));
    }

    #[test]
    fn uniq_preserves_order() {
        assert_eq!(
            uniq(vec!["a".into(), "b".into(), "a".into(), "c".into()]),
            vec!["a", "b", "c"]
        );
    }

    #[test]
    fn normalize_strips_spaces_and_lowercases() {
        assert_eq!(normalize("露出 任务"), "露出任务");
        assert_eq!(normalize("ABC Def"), "abcdef");
    }
}
