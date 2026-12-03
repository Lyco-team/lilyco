# Lilyco: Token 2 Anything — 项目定位与演进计划

> 状态：方向已确认；下列新接口和能力仍为规划，未宣称已经实现。
> LYCO Team · Make software AI-native.

## 使命 / Mission

面向 AI 时代的通用软件框架。让新软件从诞生开始就能被人和 AI 使用，同时通过接入、适配与必要的重写，让既有软件和游戏进入 AI 时代。加速 Token 2 Anything，促进智能在现实世界流动，减少重复操作与维护成本，让人类获得更多自由时间。

Lilyco is a universal software framework for the AI era. Build new AI-native software, integrate existing software and games, and expose their capabilities to humans and agents through stable, authorized interfaces. Reduce the cost of turning intelligence into action.

## 两条路线，同等优先级

| 路线 | 目标 | 先做什么 |
|---|---|---|
| Native | 用最少代码构建新软件 | 普通 Rust handler、类型化参数、现有四端、可选宏 |
| Bridge | 接入/迁移既有软件与游戏 | 优先官方 API、CLI、插件、SDK/FFI、协议；需要时才源码重构或重写 |
| Fallback | 无可用语义接口的授权软件 | 可选 UI 自动化兜底，不把坐标操作当能力契约 |

不要求被接入的软件使用 Rust；不要求开发者自己写 CLI/TUI/Web/MCP 四套代码。保留软件已有的优秀界面；自定义 UI 是扩展而不是准入条件。遵守上游许可、服务条款和游戏规则；仅暴露获得授权的游戏状态与动作，不绕过反作弊或访问隐藏信息。

## 原有路线与兼容性

当前基础：App derive、CommandSchema、Registry、Context、Executor、Progress、SafetyPolicy 与 CLI/TUI/Web/MCP；CLI+MCP 默认 headless，TUI/Web 按 feature 启用。已存在 MCP 进度和采样桥（取决于客户端能力）。现有源码入口与业务应用不推倒重写；原有 App 和 Registry 可长期兼容，宏以后作为可选便利入口研究。

远端主线已拆分主题仓；旧本机开发分支仍保留原目录。框架依赖不得反向依赖应用，适配器不得相互依赖；执行宿主只用 core::executor，参数领域校验统一在 CommandSchema::validate_args。后续先移植并验证本机无宏 Builder，再设计新的主 API，不直接合并旧工作树。

## 目标架构

```mermaid
flowchart TD
    A[New software: typed Rust functions] --> C[Capability contract]
    B[Existing apps and games: adapters] --> C
    C --> D[Registry and discovery]
    D --> E[Authorization and validation]
    E --> F[Executor and task lifecycle]
    F --> G[Typed result / progress / state / events]
    H[CLI / TUI / Web / MCP / future adapters] <--> D
    G --> H
    I[Locale catalogs / request locale] --> H
```

- Command 是现有实现；Capability 是更广的目标概念，未来 Resource、Event、Session、Task、Workflow 按实际需要逐步增加，不预先拆出大量 crate。
- 面向 AI 的契约：稳定 ID、类型化输入输出、帮助和副作用、权限、结构化错误、进度及取消。敏感操作默认拒绝或按策略确认；命令中的权限声明不是 OS 沙箱的替代品。
- 面向人类：默认界面由契约生成；复杂 GUI 保留外部渲染器/原生 UI；不得强制手写组件树。
- i18n：语言资源独立于业务函数；稳定命令 ID / 参数 ID / 枚举值 / 错误码不翻译。请求级 locale、可配置 fallback、复数和格式化。保留现有 Web TOML 语言资源，评估成熟 locale crate；CLI/TUI/MCP 统一国际化为后续目标，MCP 语言协商须遵守协议能力，无法协商时使用配置默认语言。

## 开发阶段（验收驱动，版本未承诺）

| 阶段 | 原路线延续 + 新路线 | 验收 |
|---|---|---|
| A 基线 | 现有四端、宏、Registry、安全、GUI 生命周期；移植本机补丁 | fmt、clippy、workspace tests；Linux/Windows/Android 支持矩阵，四端契约一致 |
| B API 选型 | 15 个候选（见 API RFC）；优先原型 01/04/06，保留原 API | 同一任务、编译失败测试、类型约束、错误诊断、行数和认知成本 |
| C Bridge MVP | 一项旧 CLI/API 工具接入 + 一项有授权的单机游戏接入 | 发现能力、读取允许状态、操作、结构化错误、取消、权限、日志；不改变原有界面 |
| D i18n/运行时 | 统一语言资源；状态、事件、任务与必要中间件 | 多语言并发隔离、回退测试、四端结果一致、权限不能被 layer 绕过 |
| E 生态 | 文档、脚手架、适配器模板、真实任务 benchmark | 独立贡献者可复现接入，发布兼容性与性能报告 |

Bridge 首批候选（待选，不是已完成集成）：FFmpeg 命令行或官方 SDK；Blender Python API；Alice in Cradle 工具链已有案例，可优先评估经许可的单机游戏状态/动作接入。完整游戏重写仅在许可允许、接口无法满足且成本合理时考虑。

## 评测而非口号

统一固定任务、软件版本、测试数据、模型及预算；对照 Computer Use、直接 CLI/API、Lilyco 适配器。分别记录成功率、输入/输出 tokens、耗时 P50/P95、调用次数、错误恢复率、接入代码量/人时、人工干预次数和权限违规次数；公布样本数与失败案例，不预设提升倍率。游戏只在授权的离线/测试环境评估。

相关：[API design RFC](API-DESIGN-RFC.md) · [Existing architecture](ARCHITECTURE.md) · [Existing roadmap](ROADMAP.md) · [AI integration](AI-INTEGRATION.md).
