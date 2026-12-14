# 生态融合路线图（P0-P3）

> 2026-09-19 立项。依据：全库 gh 体检（100+ 仓库）+ 内聚/耦合工程评估。
> 主线对齐 [lystack](https://github.com/lilyco-42/lystack)：记忆包协议 → **工具层(lilyco)** → 节点网格 → 记忆市场。

## P0 契约加固（当日完成 ✅）

| 动作 | 证据 |
|---|---|
| lly 锁定 lilyco git 依赖 `rev=fe28262f`（消除 HEAD 漂移） | lly@`3ccbf2d` |
| 归档 7 个零活动 fork（xmake-repo / workbuddy / ATAC / pigma / reverse-skill / cargo-quad-apk / my-girlfriend-jingtian-latex） | gh repo archive |
| 归档 2 个空仓（lfs-cors-test / dev_android_env_in_windows） | gh repo archive |
| 本路线图落库 | 本文件 |

> 纠偏记录：imgui / BitNet / WSL2-Linux-Kernel 实测非 fork（独立仓），BitNet 为 P3 参考件、WSL2 有 ⭐3 —— 不归档。

## P1 契约上收（进行中）

mpkg 格式上收 lystack 为单一契约源：
- `lystack/proto/mpkg/mpkg.schema.json`（JSON Schema 2020-12）
- golden 向量（样例包 → 期望 content-id / blob sha256，canon_json = 递归键排序 + 紧凑序列化）
- lilyco-mpkg 内嵌 golden 一致性测试；cache-node 验证器对齐同一向量
- 消除三处实现（lilyco-mpkg / cache-node / mpkg-registry 前端）的格式漂移

## P2 结构重组（进行中）

- **lyco_agent 拆仓**：`cloudstudio/` 运维脚本（a10_* 系列）迁私有 ops 仓，主仓只留 agent 核心 + 文档 —— 治理 374 文件低内聚
- **cache-node webrtc feature 化**：`mesh = ["dep:webrtc"]` 默认关，恢复"musl 单文件零运行时依赖"承诺；补 CI（fmt/clippy/test × 有无 feature）

## P3 旗舰融合（进行中）

**bitnet-rs ↔ lilyco 采样桥**：用本地 BitNet b1.58 推理实现 lilyco `HostBridge`（`sampling/createMessage` 的本地后端）。
闭环：pet 聊天 → ctx.sample → bitnet-rs 本地推理 → pet-say 语音 —— **全网首个从零 Rust MoE 桌宠全离线闭环**。

## 范围规则（B + C，2026-10-06 裁决）

> 问题：组织下有 137 仓、近两周活跃 45 仓，但本路线图只关联 19 仓，42 个活跃仓无处落板。这是范围规则缺失，不是漏关联几个仓。完整规则见 `lilyco-42/lilyco-42` 仓的 `docs/GOVERNANCE.md`。

### 纳入判据（机械可执行，规则 B）

仓库满足**至少一条**才纳入本路线图：

1. 被 P0/P1 需求基线（`lyco_agent/docs/requirements-baseline-2026-09-23.md`）或本文件 P1–P3 直接点名；
2. 是端侧 / 安卓 / 模型后端的**可核实**必需依赖 —— 必须有文档引用或代码 import 证据，不凭仓名猜测；
3. 本季度有 P0/P1 item 明确落在该仓。

不满足以上任一条的仓不自动纳入；组织全部 137 仓不是默认范围。

### 活跃未关联巡检（规则 C）

每周运行 `lilyco-42/lilyco-42` 仓的 `scripts/audit-active-unlinked.sh`（Actions：`roadmap-scope-audit`），列出「近 7 天有推送、但不在 `scripts/roadmap-repos.txt` 白名单」的仓。巡检输出是**决策输入**，不是 item；逐个按上面的判据确认后再纳入或明确排除。

### 已证实的必需依赖（直接纳入）

- `lyco-router` —— `lyco_agent/distribution/README.md` 明确模型走该后端（文中笔误 `lyco_router`）；分发管线必需。
- `a7a-npu-cli` —— 对应 P0-4 端侧 A7A 板/NPU 能力。

### `lyco-jev` 矛盾裁决

原「明确不做：接 Jev 快判断层（J-D）—— 可关闭」结论**已失效**：`lyco-jev` 仓库 README 与 CI 证据显示它在做端侧 Jev 判读（本地 GGUF 打分、识图、长期记忆），并非原结论所指的「单一判定层」。结论改为：**不是 P0 关键路径，保留为巡检对象，不直接纳板**；不把旧「不做」表述当作当前事实。

### 待逐个核实（不臆断）

`radxa-commander` / `radxa-monitor` / `radxa_utlra` / `awesome-radxa-a733`、`dsh-tool-brush` / `dsh-tool-nu`、`cute-pet`、`rust-build-optimization` / `rust-android-template`、`wasm-pixel-kernels` / `wasm-binary-formats` 等仍无直接证据，留在每周巡检清单，按纳入判据逐条确认；不再以「疑似」直接纳板。

## 内聚/耦合守则（从全库评估沉淀）

1. 跨仓格式必须有单一 schema 源 + golden 测试（P1）
2. git 依赖必须锁 rev/tag（P0）
3. 平台重依赖（webrtc / crossterm / tokio）一律 feature 门控默认关（P2）
4. 运维脚本与产品代码分仓（P2）
5. 对外工具一律走 lilyco 工具层（App derive + 安全门 + 遥测），不再手写 CLI

---

## 架构收口（2026-09-20，外部评审驱动）

| 项 | 状态 |
|---|---|
| 删 7 个冗余 `lilyco-core` 依赖（grep/ffmpeg/brush/vision/letsgal/pet/example 0 处使用）+ 过时注释 | ✅ |
| files/plc/mpkg/bitnet/graphite 的 `lilyco_core::` → `lilyco::__core::`（13 处）后删依赖 | ✅ |
| facade `default = []`（守则 3）：crossterm/ratatui/tokio/axum 全部显式 feature，版本升 0.3.0 | ✅ |
| facade 以 `=0.3.0` 精确锁 lilyco-macros（semver 不可见边 → 显式锁定；macros 须随 facade 发布——cargo 机制） | ✅ |
| `lilyco-ultra-ui` 接进组合根：`Backend::Ultra`（`--ultra` / LILYCO_UI=ultra，feature `ultra`） | ✅ |
| 全部 crate `version.workspace = true`，统一 0.3.0（消除 5 种版本分叉）；CODEGRAPH 表同步 | ✅ |
| CI 拆分：framework（8 crate）/ apps（12 crate）两 job——应用挂了不拖累框架绿 | ✅ |
| 组织级 `lilyco-42/.github` hygiene reusable workflow（守则 2 git 依赖锁 rev / 大文件扫描） | ✅ |
| 框架/应用分目录（crates/ + apps/） | 📌 挂账：等 lfiles 工作线收口后执行（避免路径冲突） |
