# Lilyco 可移植性审计

基线为 `65ea61c`。重点检查默认特性关闭后的行为、目标依赖、测试隔离和宿主功能边界。没有增加依赖或改动锁文件。

| crate | 关闭默认特性后的能力 | 宿主依赖与限制 | 主机测试通过数 |
|---|---|---|---:|
| lilyco-no_std | heapless 固定容量内核 | 默认无堆，网络和文件适配器需 std | 76 |
| rapid-core | 资源契约与文本校验 | serde 启用 alloc，生成脚本在宿主执行 | 1 |
| lilyco-core | 参数校验、进度、视图和策略 | 需要 alloc，执行器与文件系统检查需 std | 37 |
| lilyco-search | 分词、查询计划和精排 | 需要 alloc，Tantivy 引擎需 std | 33 |
| lilyco-update | 清单解析与校验 | 需要 alloc，文件及网络来源分别由 std 和 http 启用 | 10 |

## 发现与处理

1. 高优先级。原先 `validate_kind` 在没有文件系统时忽略 `must_exist`，导致调用方误以为路径已验证。现在提交这类路径会得到明确错误。可选字段缺省仍放行。需要真实路径检查的应用应启用 std。原有 std 下的存在与不存在两种断言均保留。
2. 中优先级。core 三个测试模块缺少 alloc 的 vec 宏，产生 25 处编译错误。显式导入后可单独运行。search 的 eval 示例和引擎文档依赖 std，现按特性编译，另增加无引擎的分词示例。
3. 低优先级。门面只在 TUI 分支复制默认命令名。SafetyTier 使用 Rust 派生的 Default，保持 ReadOnly 默认值。
4. 持续检查。CI 在 Linux 分别调用 Cargo，防止工作区特性合并引入 std。门面仍使用 CLI、MCP 和线程，关闭默认特性无法将其用于裸机。

## 复现和局限

执行 `.github/workflows/ci.yml` 中的 `Check no_std libraries` 步骤。对每个包用 `cargo check --locked --no-default-features --target thumbv7em-none-eabi -p 包名` 检查目标依赖，再用 `cargo test --locked --no-default-features -p 包名` 运行主机测试。另查 lilyco-no_std/alloc 和 rapid-core/schema。两项原有 core 文档示例标为 ignore。

裸机检查不覆盖最终固件链接、分配器、栈容量和设备运行。rapid-core 在空资源目录启用 schema 时提示 schemars 未使用，保留给生成的资源类型，建议后续增加带资源的编译样例。工作区另有游戏入口不可达语句、测试变量未使用等 Clippy 警告，未全量清理。
