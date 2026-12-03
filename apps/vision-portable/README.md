# Lilyco Vision 便携裁剪

同一个离线裁剪页面运行于 Windows、Linux、Android 和 HarmonyOS，支持选图、按像素裁剪和导出 PNG。桌面启动器交给系统默认浏览器打开，Android 和 HarmonyOS 使用系统 WebView 与原生文件选择器。四端的页面和 Cortex-M4 固件使用同一个 `lilyco-vision-core` 像素裁剪实现。固件运行固定像素样本并通过半主机接口报告结果。

## 构建

从仓库根目录执行。首次构建需要本机 Rust 的 `wasm32-unknown-unknown` 与 `thumbv7em-none-eabi` 目标。桌面构建使用本机 C 编译器和 Zig，移动端使用本机 JDK、Android SDK 与 HarmonyOS 命令行工具。

```sh
python3 apps/vision-portable/build_web.py
bash apps/vision-portable/desktop/build.sh linux
bash apps/vision-portable/desktop/build.sh windows
bash apps/vision-portable/android/build.sh
bash apps/vision-portable/harmony/build.sh
cargo build --offline --locked --release --target thumbv7em-none-eabi \
  --manifest-path apps/vision-portable/firmware/Cargo.toml \
  --target-dir target/vision-portable/firmware
```

产物位于 `target/vision-portable/`。可以通过 `ANDROID_HOME` 或 `ANDROID_SDK_ROOT` 指定 Android SDK，通过 `VISION_HARMONY_TOOLS` 指定 HarmonyOS 命令行工具。HarmonyOS 构建生成未签名 HAP，模拟器安装时默认尝试该包，也可以传入目标设备要求的签名包。

## 验证

```sh
cargo test --offline --locked -p lilyco-vision-core -p lilyco-vision
nu apps/vision-portable/verify.nu
```

Nushell 入口运行实际 WASM 像素断言并列出已有产物。运行时使用下面的命令启动各端。Android 要先启动 Waydroid 会话，HarmonyOS 要先启动模拟器并使设备出现在 `hdc list targets`，MCU 使用 QEMU 的 `mps2-an386`。

```sh
bash apps/vision-portable/run_platform.sh linux
bash apps/vision-portable/run_platform.sh windows
bash apps/vision-portable/run_platform.sh android
bash apps/vision-portable/run_platform.sh harmony
bash apps/vision-portable/run_platform.sh mcu
```

页面可用内置样本验证裁剪与保存，也可从设备选图验证文件选择器和 PNG 导出。MCU 测试要收到 `LILYCO MCU PASS` 并正常退出。

桌面启动器的 `--check-bundle` 可以检查旁边的 `index.html`，便于在无窗口的本机或 Wine 会话里验证解包结果。

## GitHub 发布

`vision-portable-vX.Y.Z` 标签会触发 Vision Portable 工作流。它构建 Windows、Linux、Android、Web 和 Cortex-M4，运行 Rust、WASM 和 QEMU 测试，并核对各端包内的离线页面。产物附带 `SHA256SUMS.txt`。

仓库同时设置 `VISION_HARMONY_SDK_URL` 和 `VISION_HARMONY_SDK_SHA256` 时，工作流也会构建 HAP 并发布 GitHub 预发行版。未配置 SDK 时，HAP 从同一标签在已装好 SDK 的宿主构建，经同样的包内容与校验和检查后加入 Release。APK 使用调试签名，HAP 为模拟器测试包。
