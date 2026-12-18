# 验证记录

环境：2026-12-18，Apple Silicon macOS，Rust 1.100.1，NSH CLI / crates 0.9.0，Laravel Rust 0.1.6。

## 已通过

| 检查 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 通过，无项目警告 |
| `cargo test --workspace --locked` | 9 项集成测试通过 |
| `cargo doc --workspace --no-deps --locked` | 通过 |
| `cargo build -p lexora-client --locked` | macOS 原生客户端构建通过 |
| `nsh package apps/client --target web --out dist/web` | WASM 与静态包生成成功，输出 `dist/web/Lexora` |
| 词库 CLI | 从 JSON 构建 SQLite，重开后查询 `running` 得到 `run` |
| Laravel 实际 HTTP 服务 | `/up`、查询、`demo:very` 词条、词库元数据均返回 200 |

9 项测试覆盖输入标准化、显式词形与拼写建议、来源和包校验、多语言同形词、数据库重开、替换词库不丢个人记录、未来个人库版本保护、HTTP 输入边界，以及真实 NSH Headless 交互。桌面交互测试会写入中文笔记、关闭并重开同一数据目录，验证恢复后再移除；窄屏测试验证义项区分、主题及返回列表。

## 实际界面检查

- macOS：打开原生窗口，确认中文、英文与 IPA 显示，搜索 `running` 后进入 `run`，窗口标题为「Lexora · 词间」。
- Web：通过本地 HTTP 加载正式静态包，搜索 `running` 并按 Enter 打开 `run`；填写中文笔记和来源，保存后刷新，生词本仍保留 1 个义项，内容正确恢复。
- Web 响应式：在 390 × 844 视口检查详情、返回列表、词典与生词本切换，再恢复默认宽屏；本次检查未捕获控制台错误。
- Web 预览站点保留一条明确标记为开发验证的 `run` 笔记。浏览器个人数据和原生个人数据库互相独立。

Web 打包使用 rustup 的编译器及已安装的 LLVM，均只为单次命令指定环境变量，未更改全局工具链。具体命令见根目录 README。NSH 打包报告 1 条依赖构建警告；应用 Workspace 的 Clippy 严格检查已通过。

## 平台边界

| 平台 | 当前范围 |
| --- | --- |
| macOS | 已完成本机构建、运行与界面检查；尚未签名发行 |
| Web | 已完成 WASM 打包、浏览器交互与持久化检查；尚未部署 |
| iOS | 共享代码与 NSH 目标，待 SDK/构建验证 |
| Android | 共享代码与 NSH 目标，待 SDK/构建验证 |
| Windows | 已加入原生 CI，未在本机验证 |
| Linux | 已加入原生 CI，未在本机验证 |

GitHub Actions 只有配置文件，尚未推送运行。跨目标编译通过也不等于已完成真机运行、签名或商店发行。

此记录针对 16 个原创示例词条和 17 个义项。正式词库质量、海量数据检索性能、IndexedDB / Service Worker、移动端输入法与无障碍、账号同步和复习算法仍待后续验证。
