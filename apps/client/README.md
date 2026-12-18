# Lexora NSH 客户端

在仓库根目录启动：

```sh
cargo run -p lexora-client
nsh run apps/client --target web
nsh run apps/client --target ios
nsh run apps/client --target android
nsh package apps/client --target macos --out dist/macos
```

UI、状态和事件处理均为 Rust。`nsh.json` 的 `rust` 和 `root` 指定应用 crate 与根组件。

桌面构建需对应平台依赖，移动端需 SDK。NSH CLI 与 nsh-* crates 使用同一 0.9.0 版本。Rust Headless 交互测试由 `cargo test -p lexora-client` 运行。

详见根目录 [README](../../README.md) 与 [验证记录](../../docs/validation.md)。
