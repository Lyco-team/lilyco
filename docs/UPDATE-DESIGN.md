# lilyco-update 设计 RFC

状态：Draft / 未实现。落地顺序：先在 kuake-studio 验证（v0.5.21 已有 `/api/update/check` 的最小版本），再抽成通用 crate。

## 0. 目标与非目标

**目标**（一个应用接入后就能得到）：

1. 检查更新：比较「当前版本」与「发布源里的最新版本」，给出结构化结果。
2. 可信下载：只从白名单主机下载，校验版本清单里的 sha256 与（可选）ed25519 签名。
3. 按平台的安装策略：把「下载到暂存目录 → 校验 → 交给项目的安装步骤」做成通用流程。
4. 多发布源：GitHub Releases、静态清单 URL（Cloudflare/Gitea/私有镜像）、本机文件（测试）。

**非目标**：

- 不替应用决定 UI（提示、按钮、是否自动装）。模块只返回状态与动作。
- 不做后台静默热更新：进程重启、状态保留、失败回滚各应用不同，出错代价高。
- 不打包各平台的安装器（msi / tar.gz / .app 由项目自己的 CI 产出）。

## 1. 分层

```
Manifest（发布清单）── 是「事实」：版本、资产、校验和、签名
   ▲
   │ 由 Provider 取得
Provider（来源）──── GitHub Releases / 清单 URL / LocalFile
   │
   ▼
Checker / Installer ── 是「动作」：比较版本、下载到暂存、校验、返回安装指令
```

## 2. 核心类型

```rust
/// 发布清单：所有 provider 统一成这个形状。
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub version: String,            // 语义版本，不带 v 前缀
    pub notes_url: Option<String>,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub platform: String,           // "linux-x64" / "windows-x64" / "macos-universal" ...
    pub url: String,                 // 必须是 https，且主机在白名单内
    pub sha256: String,              // 64 位小写十六进制
    pub size: Option<u64>,
}

pub enum UpdateStatus {
    UpToDate { current: String },
    Available { current: String, latest: String, manifest: Manifest },
}

pub enum UpdateError {
    Network(String),
    BadManifest(String),
    UntrustedHost { url: String },
    ChecksumMismatch { expected: String, actual: String },
    SignatureInvalid,
    NoAssetForPlatform { platform: String },
    Io(String),
}
```

## 3. Provider

```rust
pub trait Provider: Send + Sync {
    fn id(&self) -> &str;
    /// 取得最新发布清单（可带 ETag 缓存，见 §6）。
    fn latest(&self) -> Result<Manifest, UpdateError>;
}
```

- `GitHubReleases::new(owner, repo)`：请求 `api.github.com/repos/{owner}/{repo}/releases/latest`，
  把资产按文件名约定（`*-{platform}.{ext}`）或清单资产（`latest.json`）映射成 `Manifest`。
  推荐项目在 Release 里附一个 `latest.json`，provider 优先读它，读不到才按命名推断。
- `ManifestUrl::new(url, trusted_hosts)`：直接 GET 一个 `latest.json`（Cloudflare Worker、
  Gitea、私有镜像都走这条）。
- `LocalFile::new(path)`：测试与离线演示。

## 4. 校验

```rust
pub struct Trust {
    /// 允许的主机（不带 scheme）；下载 URL 的主机必须在这里。
    pub hosts: Vec<String>,
    /// 内嵌公钥；Some 时要求清单带 ed25519 签名。
    pub signing_key: Option<ed25519::VerifyingKey>,
}

pub fn verify_download(path: &Path, asset: &Asset) -> Result<(), UpdateError>;
```

规则：

- URL 必须 `https://`，主机在 `hosts` 里；禁止重定向到白名单外的主机。
- 下载后必须校验 sha256（流式计算，不读进内存）。
- 签名覆盖 `Manifest` 的规范化 JSON（按键排序、无空白），签名放在 Release 的
  `latest.json.sig`。没有签名时只校验 sha256，调用方必须显式选择这种模式。

## 4.1 各平台的安装策略

```rust
pub enum InstallPlan {
    /// 调用项目自己的安装脚本（Linux 的 install.sh、Windows 的 install.ps1、macOS 的 install-macos.sh）
    RunScript { script: PathBuf, args: Vec<String> },
    /// 只下载并解压到目录，交给用户/宿主自己处理
    ExtractTo { archive: PathBuf, dir: PathBuf },
    /// 只返回下载好的文件（移动端 / 宿主 App 自己安装）
    LeaveFile { path: PathBuf },
}

pub trait Installer {
    fn plan(&self, manifest: &Manifest, platform: &str) -> Result<InstallPlan, UpdateError>;
    /// 下载 + 校验到暂存目录；不执行安装。
    fn stage(&self, plan: &InstallPlan) -> Result<PathBuf, UpdateError>;
}
```

暂存目录：`$XDG_CACHE_HOME/<app>/update/`（Windows `%LOCALAPPDATA%\<app>\update\`），
绝不写进安装目录，避免半截升级把可用的旧版弄坏。

## 5. 版本比较

复用 semver 语义（或最小实现：剥掉预发布后缀、逐段数字比较，缺位按 0）。kuake-studio
当前用的是后者（`version_gt`），抽模块时统一换成 semver crate 以免各项目实现不一。

## 6. 缓存与频率

- 清单响应带 ETag / Last-Modified 时存到暂存目录，下次带 `If-None-Match`，304 时复用。
- 默认最小检查间隔 6 小时；应用显式点「检查更新」时忽略间隔。
- 网络错误不缓存，下次重试。

## 7. CLI / App 集成

作为可选命令注册进 Registry：

```
lilyco-update check   → { status: "available" | "up_to_date", current, latest, notes_url }
lilyco-update stage   → { staged: "/path/to/archive" }
```

在 lilyco 框架中只需 `#[derive(App)]`（见 `docs/API-DESIGN-RFC.md` 的 App derive 形态），
项目和 MCP 宿主即可共用同一套命令。

## 8. 安全要点

- 只信内嵌公钥：签名校验不从网络取公钥，也不接受清单里自带的公钥。
- Host 白名单 + 禁止跨主机重定向，防 DNS rebinding / 被劫持的镜像。
- 暂存文件权限 0700/0600；下载完成后才 rename 成最终名字（原子）。
- 安装步骤由项目脚本负责，模块不直接覆盖运行中的二进制。

## 9. 里程碑

1. `lilyco-update-core`：Manifest / Provider / 版本比较 / sha256 校验 + 单测（无网络，LocalFile provider）。
2. 签名校验（ed25519）+ 可信主机检查。
3. GitHub Releases provider + ETag 缓存。
4. kuake-studio 接入：把 v0.5.21 的 `/api/update/check` 换成调用本模块。
5. Installer 的 RunScript 策略（先 Linux / macOS，再 Windows）。

## 10. 待定问题

- 清单命名：`latest.json` 固定名，还是按平台拆多个清单？
- 预发布（rc / beta）是否默认忽略、或者用 channel 区分（stable / beta）？
- 是否给 `lilyco-gui` 提供现成的「检查更新」组件？
