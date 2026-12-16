# Cloudflare Workers 本地支付核验

这个例子只执行离线测试向量，不接受商户数据或真实订单。用它验证 Rust、WebAssembly、Workers 运行时和支付库的兼容性。不要将样例发布为支付接口。

从工作区根目录执行。需要 Rust 的 wasm32-unknown-unknown 目标、匹配 Cargo.lock 的 wasm-bindgen CLI（本次为 0.2.121）、Node.js 和 Miniflare。可通过 NODE_PATH 指向已安装 Miniflare 的 node_modules。

```sh
cargo build --locked -p lilyco-pay --target wasm32-unknown-unknown --features wechat --example worker_smoke --release
wasm-bindgen --target bundler --out-dir target/worker-smoke target/wasm32-unknown-unknown/release/examples/worker_smoke.wasm
node lilyco-pay/examples/worker_smoke.cjs
```

签名查单和 AES-GCM 通知应各返回 1000 分，故意不匹配的订单应返回 0。示例时间戳、测试公钥与对称密钥仅用于固定向量。生产接入需传入受信任的当前时间、匹配序列号的微信支付公钥（PKCS#1 DER）、原始响应体和实际商户配置。预期金额来自服务端订单。数据库服务负责在同一事务内校验订单状态、按订单号及支付流水去重、登记积分和审计。
