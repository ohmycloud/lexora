# Lexora · 词间

离线优先的英语词典与语境学习应用。客户端为纯 Rust NSH 0.9，服务端为 Laravel Rust 0.4.0。查词、按义项收藏、笔记、备份和 FSRS 复习不依赖账号。

M0–M3 工程功能及 M4 六端开发预览已交付，已验证范围和后续发行事项见 [里程碑](docs/roadmap.md)，检查结果见 [验证记录](docs/validation.md)。用户已选择暂不发布；当前交付为开发预览。

## 本机运行

需要 Rust 1.99+、[NSH 0.9 工具链](https://nsh.dev/docs/installation/)及对应平台工具。

```sh
cargo run -p lexora-client
APP_URL=http://localhost:8000 cargo run -p lexora-server -- serve --host 127.0.0.1 --port 8000
```

服务端使用 `http://localhost:8000` 访问。更换访问域名时同步设置 `APP_URL`，框架会校验请求 Host。

默认首装包含 2,037 个英语词头的开放词包。数据来自中文维基词典，另补充 37 个 Simple English Wiktionary 常用词并分别署名；主要提供中文释义，补充词保留英文释义；不会编造缺失的英文释义、IPA、例句或录音。来源存在覆盖缺口，见 [内容质量报告](docs/reports/dictionary-quality.json)。

完整的本机开放词库位于 `.local/dictionary.sqlite`，包含 86,243 个词头和 125,458 个去重义项。可从应用设置安装 SQLite 文件，或开发时指定：

```sh
LEXORA_DICTIONARY="$PWD/.local/dictionary.sqlite" cargo run -p lexora-client
```

个人 SQLite 与词库独立存放在 NSH 应用资料目录。Web 个人资料使用 IndexedDB；旧预览的 localStorage 收藏会迁移并保留原始记录。收藏保留词条快照和来源署名，换词库后仍能复习旧义项。

## Web 与离线安装

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked --root .local/tooling
python3 tools/package_web.py
python3 -m http.server 4173 --bind 127.0.0.1 --directory dist/web/Lexora
```

打开 `http://127.0.0.1:4173/`。离线缓存需要 HTTPS 或 localhost。首轮安装必须联网成功；新版本先等待，点击提示更新前应保存草稿。Service Worker 不缓存私人 API。JSON 离线词包可以安装到 IndexedDB，刷新后启用。请定期从设置导出完整备份。

macOS 下 Web 脚本会优先使用 rustup 的 stable rustc 和 Homebrew LLVM 的 wasm32 C 编译器，仅影响构建子进程。若系统没有相应 LLVM，请自行设置 `CC_wasm32_unknown_unknown` 和 `AR_wasm32_unknown_unknown`。

## 词库工具

```sh
python3 tools/import_dictionary.py
cargo run --release -p lexora-cli -- verify .local/dictionary.sqlite
cargo run --release -p lexora-cli -- search .local/dictionary.sqlite running
cargo run --release -p lexora-cli -- reindex .local/dictionary.sqlite
cargo run --release -p lexora-cli -- rollback .local/dictionary.sqlite
python3 tools/quality_report.py .local/dictionary.sqlite
```

下载地址的内容可能更新；导入脚本会检查已记录 SHA-256，身份不符时停止。导入在旁边的临时数据库内完成，验证后原子替换并保留上一版。旧格式词库可读；个人数据不会随词库替换。

## 取词与划词翻译

设置中的「阅读与语境摘录」支持划选单词或句子，先显示左侧搜索、右侧更多选项的小工具条。悬停搜索图标（触屏可点击）展开本地释义，默认英汉互译；大头针固定当前词与浮窗位置，标题区域可拖动。移开鼠标后收起未固定的卡片，取消选区后关闭工具条。「更多设置」直接进入取词设置。浮窗沿用当前浅色或深色主题，可带入词典并摘录文字；顶部「取词」与显式剪贴板入口保留手动查询。

桌面设置可启用 `Ctrl+Alt+D`（选区优先，macOS/Windows 无选区时尝试鼠标下的词）及本次会话的自动系统划词。macOS 需在系统设置 → 隐私与安全性中允许词间控制和读取其他应用（当前系统为 Device Control and Data Access，其他版本可能位于辅助功能）；部分应用、图片和扫描 PDF 不支持系统取词。Linux 仅支持 X11 主选区，Wayland 请用阅读器或剪贴板。Web 和移动端支持应用内阅读区划词。

整句翻译需点击浮窗的「联网翻译所选文字」，支持简体中文和英语，使用下方配置的服务端 Provider 与登录账号。接口为 `POST /api/v1/ai/translate`，JSON 仅包含 `text` 和 `target_language`（`zh-CN` / `en`）；最多 2,000 字符、8,192 字节，沿用认证、限流和 Provider 超时。未配置服务时本地查词仍可使用，不自动发送阅读内容。

## 可选云端与 AI

设置 `LEXORA_DATABASE_URL` 指向 PostgreSQL 后启动服务端。生产部署必须配置 HTTPS、`APP_DEBUG=false`、`APP_URL`、来源限制、数据库备份、日志脱敏和服务运营信息。客户端设置服务器根地址后可注册、登录并主动同步。账号命名空间和服务器绑定，不能直接混用另一个账号；令牌仅保存在会话内存。

同步使用事务 Outbox、幂等事件、Lamport 排序、删除墓碑和服务器游标。并发笔记有确定性胜出顺序，冲突副本留在本地和备份；评分日志合并后按固定顺序重算 FSRS 计划。Web 多标签页冲突会中止保存并要求刷新，不静默覆盖。

可选 AI Provider 使用 Chat Completions 兼容接口，配置服务端环境变量：`LEXORA_AI_ENDPOINT`（完整端点）、`LEXORA_AI_NAME`、`LEXORA_AI_MODEL` 和可选 `LEXORA_AI_KEY`。密钥只在服务端。每次主动生成才发送当前单词、释义和语境；结果标识 AI 生成，保留原释义。适配协议参见 [官方 API 文档](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create)。未接入真实付费 Provider 的测试不能证明模型输出质量。

## 验证与打包

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo doc --workspace --no-deps
cargo check -p lexora-client --lib --target wasm32-unknown-unknown
```

macOS 同时安装 Homebrew Rust 和 rustup 时，rustup 下载的 WASM 标准库只供对应的 rustup 编译器使用。若默认 `rustc` 来自 Homebrew，可显式选择编译器并隔离构建缓存；`tools/package_web.py` 已处理该选择：

```sh
RUSTC="$(rustup which --toolchain stable rustc)" cargo check -p lexora-client --lib --target wasm32-unknown-unknown --target-dir .local/wasm-check --locked
```

PostgreSQL 集成测试需独立数据库：

```sh
LEXORA_TEST_DATABASE_URL='postgres://…' cargo test -p lexora-server --test cloud -- --include-ignored
```

macOS 取词依赖系统 Swift 运行时；仓库的 Cargo 配置已为直接运行和测试加入搜索路径。NSH 打包时也显式传入，以兼容 Intel macOS：

```sh
RUSTFLAGS='-C link-arg=-Wl,-rpath,/usr/lib/swift' nsh package apps/client --target macos --out dist/macos
```

`.github/workflows/release-preview.yml` 提供六端预览构建工作流，已在 GitHub 仓库实际执行，结果与运行边界见验证记录。本地平台包在 `dist/`，可下载归档和六端 CI 入口见 [预览交付](docs/release.md)。正式发布暂缓。

[架构](docs/architecture.md) · [数据与隐私](docs/privacy.md) · [内容与第三方许可](docs/content-licenses.md)
