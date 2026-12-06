//! 无自研宏、100% 编译器推导、适合大型项目分模块组织的完整示例。
//!
//! 运行示例：
//! ```bash
//! cargo run -p lilyco --example modular_router -- --schema
//! cargo run -p lilyco --example modular_router -- apk.build --app demo --release
//! cargo run -p lilyco --example modular_router -- media.transcode --input in.mp4 --video '{"codec":"h265","crf":23}' --json
//! ```

use lilyco::prelude::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

mod apk {
    use super::*;

    #[derive(Deserialize, JsonSchema)]
    pub struct BuildReq {
        /// 应用名称
        pub app: String,
        /// 目标架构（默认 arm64-v8a）
        pub abi: Option<String>,
        /// 是否启用 release 优化
        #[serde(default)]
        pub release: bool,
    }

    #[derive(Serialize)]
    pub struct BuildResp {
        pub artifact: String,
        pub abi: String,
        pub release: bool,
    }

    fn build(req: BuildReq, ctx: &Context) -> Result<BuildResp, AppError> {
        let abi = req.abi.unwrap_or_else(|| "arm64-v8a".to_string());
        let artifact = format!("dist/{}-{abi}.apk", req.app);
        ctx.open_ui(
            "build-card",
            format!("root = ResultCard(\"Built {artifact}\", [])"),
            false,
        );
        Ok(BuildResp {
            artifact,
            abi,
            release: req.release,
        })
    }

    pub fn router() -> Router {
        Router::new()
            .action("doctor", "检查本机纯 Rust APK 构建环境", || {
                Ok(serde_json::json!({ "jdk_required": false, "gradle_required": false }))
            })
            .command_ctx("build", "打包签名 Android APK", build)
            .safety("build", SafetyTier::Confirm)
    }
}

mod media {
    use super::*;

    #[derive(Deserialize, JsonSchema)]
    pub struct VideoOpts {
        /// 编码器（如 h264 / h265 / av1）
        pub codec: String,
        /// 画质 CRF（0-51）
        pub crf: Option<u8>,
    }

    #[derive(Deserialize, JsonSchema)]
    pub struct TranscodeReq {
        /// 输入文件
        pub input: String,
        /// 视频编码子选项（嵌套结构体）
        pub video: Option<VideoOpts>,
    }

    fn transcode(req: TranscodeReq) -> Result<serde_json::Value, AppError> {
        let codec = req
            .video
            .as_ref()
            .map(|v| v.codec.as_str())
            .unwrap_or("copy");
        let crf = req.video.as_ref().and_then(|v| v.crf);
        Ok(serde_json::json!({
            "input": req.input,
            "codec": codec,
            "crf": crf,
        }))
    }

    pub fn router() -> Router {
        Router::new().command("transcode", "按嵌套参数转码视频", transcode)
    }
}

fn main() {
    Router::named("lapk")
        .nest("apk", apk::router())
        .nest("media", media::router())
        .run();
}
