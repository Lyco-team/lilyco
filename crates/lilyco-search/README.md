# lilyco-search

> lilyco 全文检索内核：中文 1/2-gram + BM25 + 可解释精排。
> 任何 lilyco 应用（站点、桌面、TUI、移动端、MCP 工具）都能直接复用。

## 为什么单独抽一个 crate

搜索能力不该绑在某个业务里。`tgsearch` 只是第一个用户——它需要搜 Telegram
频道元数据，但「怎么切中文词」「怎么在慢存储上做 10ms 查询」「怎么可解释地
排序」这三件事跟 Telegram 一点关系都没有。

抽出来之后，下一个项目接搜索只需要：

```rust
let schema = IndexSchema::builder()
    .text("title", 3.0)
    .text("body", 1.0)
    .signal("created_at", SignalKind::Timestamp)
    .signal("views", SignalKind::Counter)
    .build();

let mut e = Engine::create("data/idx", schema)?;
e.add(SearchDoc::new("doc-1")
    .text("title", "露出的任务")
    .text("body", "完整攻略")
    .signal(Signals::new().timestamp("created_at", 1_700_000_000)))?;
e.commit()?;

let hits = e.search("露出")?;
```

不用再纠结分词器选型、不用再踩 fast field 的坑、不用再自己写排序公式。

## no_std 支持

crate 分两层，**纯算法层是 `no_std` 的**：

| 模块 | no_std | 依赖 | 能跑在 |
|---|---|---|---|
| `analyze` 分词 | ✅ | `alloc` | MCU / WASM / 内核 / 移动端 |
| `schema` 声明 | ✅ | `alloc` + serde | 同上 |
| `rerank` 精排打分 | ✅ | `alloc` | 同上 |
| `engine` 建索引/查询 | ❌ | tantivy + 文件系统 + 线程 | 有 OS 的环境 |

```bash
# 裸机核心（无 tantivy 依赖）
cargo build --no-default-features --target thumbv7em-none-eabi

# 完整引擎
cargo build
```

**引擎层做不到 `no_std` 是底层约束，不是取舍**：tantivy 0.22 直接用了
`std::fs`、`std::thread` 和 `memmap2`（已实测确认）。但边界刚好落在正确的位置——
最需要在嵌入设备上复用的是「中文怎么切词」和「怎么解释地排序」，那两块恰好
是纯函数。真要在 MCU 上检索，用 `analyze` + `rerank` 配自己的紧凑倒排结构即可。

无 std 时的降级：`rerank` 拿不到当前时间，新鲜度项失效（其余信号照常）。
需要新鲜度时把「文档年龄（天）」当 `SignalKind::Magnitude` 传进来，用自己的时钟算。

## 三档匹配：默认召回优先，可按场景加严

多词中文查询有个绕不开的矛盾：整段中文没有空格，`grams("日本写真")`
会切出**跨词**二元组 `本写`。全部必须命中就等于要求「日本写真」四个字
连续排列——实测 36,616 条真实数据里只召回 **1 条**。

所以查询分两档语义：**单字 Must**（保证每个字都出现）+ **双字 Should**
（奖励相邻）。在此之上有三档精度门槛：

| 档位 | 要求 | 38k 实测召回 | 前 10 精度 | 适用 |
|---|---|---|---|---|
| `Relaxed`（**默认**） | 单字全中 + 至少 1 个双字 | 12 查询全部 **100%** | 25–100% | 召回优先，噪声交给精排 |
| `Balanced` | 单字全中 + 双字命中过半 | 同样 **100%** | **100%** | 结果页要干净 |
| `Strict` | 全部 gram 都中（逐字短语） | 3–45% | 100% | 用户明确要精确短语 |

```rust
let r = engine.search_with("日本写真", &SearchOptions {
    mode: MatchMode::Balanced,
    ..Default::default()
})?;
```

实测三档对照（36,616 条，真值与档位同语义）：

| 查询 | Relaxed | Balanced | Strict |
|---|---|---|---|
| 露出任务 | 8 条 / 25% | 2 条 / 100% | 1 条 |
| 日本写真 | 14 条 / 80% | 10 条 / 100% | 1 条 |
| 中文搜索 | 134 条 / 90% | 74 条 / 100% | 6 条 |
| 视频下载 | 197 条 / 100% | 171 条 / 100% | 58 条 |

「过半双字」的查询写法是 `C(n,k)` 个 k-组合的 OR，组合数超过 256
时自动降级到 Relaxed——宁可精度降一档，也不让查询编译时间从微秒涨到几十毫秒。

## 三个设计决策

### 1. 中文用 CJK/ASCII 分段 + 1..=2 gram，不用 trigram

FTS5 的 trigram 对两字中文词命中 **0**（实测硬淘汰，不是口味问题）。
1/2-gram 让「游」「游戏」「玩游戏」都能命中，代价是索引更大，换来零漏检。

索引侧和查询侧**必须**调同一个 `analyze::grams`，否则切出来的 gram 对不上，
命中率直接归零——不是变差，是 0。

### 2. BM25 必须先归一化，否则精排全是空转

BM25 的绝对值没有上界：实测同一索引里「露出任务」第一名 BM25=335，
「日本写真」第一名只有 135。而精排各项权重加起来约 5 分。

直接相加的后果是新号（0.6）/权威度（0.35）/热度（0.2）相对 335 等于零——
**排序信号完全失效，且不报错**。归一化到 0..1 后，权重表里的「精确命中
4.0」才真正是设计意图：一次精确命中应当压过 BM25 本身的差距。

### 3. 排序信号进 fast field，不回表

板子是 SD 卡，随机读 200 行要 8–16ms，占整个查询 70%。把
`date_ts`/`views`/`size` 等定长数值放进 Tantivy 的 fast field，随 `doc()`
零额外 IO 读出，实测总耗时 15ms → 5ms。

**这里有个必须知道的坑**：`searcher.doc(addr)` 只返回 `stored` 字段，
fast field 不在里面。按直觉写 `searcher.doc().get_first(f_views)` 会永远返回
`None`，然后被 `unwrap_or(0)` 变成 0 —— 排序信号静默失效，不报错不崩溃。
正确写法走 `segment_reader.fast_fields()`。本 crate 封在 `signals_of` 里，
且 `tests/integration.rs::signals_are_actually_read` 守着这条不变量。

> 这个 bug 在 tgsearch 里真实存在过：八信号精排一直空转，实际排序等于
> BM25 减一个常数。抽 crate 时才被测试抓出来。

### 4. 线性融合，不做 LTR

LTR 需要标注数据。个人站点、内部工具、边缘设备通常没有标注集，硬上等于
用随机权重。线性融合每项都能一句话解释、能单独关掉、能在日志里核对。

| 信号 | 默认权重 | 理由 |
|---|---|---|
| BM25 | 1.0（基线） | 词频 + IDF + 长度归一化 |
| 精确子串 | 4.0 | ngram 必然误召回，靠原文压回去 |
| 权威度 | 0.35 | 更可信来源优先 |
| 新鲜度 | 0.6 | 半衰期 365 天 |
| 热度 | 0.2 | log 压缩，防爆款压制全部 |
| 质量 | 0.3 | 太小/占位降权 |
| 极短文本 | -0.8 | 纯占位无检索价值 |

权重可调：`Rerank::with_weights(schema, RankWeights { exact: 2.0, .. })`。

## 字段权重怎么实现的

查询侧用 `BoostQuery` 乘分数。权重可以是任意正实数。

> **不要**用「建索引时重复写入 N 遍」——那会同时把 fieldnorm（文档长度）
> 放大 N 倍，BM25 的长度归一化反过来惩罚该字段，权重越大越吃亏。
> 这个错误写法在抽取前真实存在过，且不报错、只是悄悄排错。

## 精确子串（exact）信号

ngram 必然误召回：搜 `1.2.3` 会命中 `1.34.12.2`（共享 `1`/`.`/`2`/`3`）。
唯一解药是看原文是否包含完整查询词。

内核的处理：
- **第一个文本字段**（约定为 title/file_name）会被 `stored`，查询时取回算 `contains`
- 正文不 store（会让索引膨胀 5 倍），正文的精确匹配由业务侧按需预算后作为
  `Signals::exact(true)` 传入

## 性能与相关性（真实数据）

36616 条真实 Telegram 频道元数据：

| 项 | 值 |
|---|---|
| 建索引 | 约 1.8 万条/s（2s / 36616 条） |
| 索引体积 | 18.4 MiB |
| 查询（召回池 200） | 2–6 ms |
| 中文两字词 / 单字 / ascii | 全部命中 |
| **Recall@200（Relaxed）** | **12 个查询全部 100%，零漏检** |
| 前 10 精度（Balanced） | 100% |

召回真值与档位同语义（`min_bigram_hits` 是唯一真源，评估脚本和引擎
调同一个函数）——避免「评估说 100%、线上召回为空」的自欺欺人。

## 测试

```bash
cargo test                              # 51 个测试（32 单元 + 18 集成 + 1 文档）
cargo test --no-default-features --lib  # 31 个 no_std 测试
cargo build --no-default-features --target thumbv7em-none-eabi
```

测试覆盖的重点不是「函数能跑」，而是这几条不变量：
- 索引侧和查询侧分词必须同源
- fast field 真的读得到（防那个静默 bug）
- schema 变了必须报错，不能静默返回空
- title 命中的排在 body 命中的前面
- 空查询/无关词不能返回全部或垃圾
- 多词查询不能因为跨词二元组而漏召回（`日本写真` 只召回 1 条的那个 bug）
- 三档门槛的真值必须和引擎一致
