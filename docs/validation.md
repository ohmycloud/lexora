# 验证记录

更新：2026-12-19。环境为 Apple Silicon macOS、Rust 1.100.1、NSH CLI / crates 0.9.0、Laravel Rust 0.4.0。用户已选择暂不发布；下列产物均为开发预览。

## 自动化检查

| 检查 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 通过 |
| `cargo test --workspace --locked` | 29 项通过；2 项需要 PostgreSQL 的测试默认忽略，已另行运行 |
| `cargo test -p lexora-server --test cloud -- --include-ignored` | 独立 PostgreSQL 上 3 项通过 |
| `cargo doc --workspace --no-deps --locked` | 通过 |
| Web WASM / macOS / iOS Simulator 打包 | 本机构建通过；iOS 模拟器安装并启动成功 |
| 完整 SQLite 校验、词形 / 中文 / 简繁检索 | 通过；86,243 词头、125,458 个去重义项 |
| 常用词覆盖样本 | 100 个样本全部可检索；不代表所有日常词汇完整覆盖 |

回归覆盖源与义项身份、独立来源署名、旧收藏快照、数据库重开和迁移、未来版本保护、失败导入不破坏现用词库、FSRS 评分重放、备份篡改与合并、损坏恢复、并发保存、同步幂等与删除墓碑、跨设备创建时间和评分收敛。5 项 NSH Headless 交互测试覆盖真实界面的搜索、中文笔记、按义项收藏、重新打开、窄屏导航、复习计划和仅英文释义的标题/生词本。

服务端测试包含实际 HTTP 路由与中间件、认证与账号隔离、空字符串及私人笔记空白保留、事件重试冲突、账号删除级联、分页边界、并发首次迁移，以及本地模拟 AI Provider 与重定向拒绝。Laravel Rust 从 0.1.6 升级到 0.4.0 后已重跑这些检查。

## 实际界面与持久化

- macOS 安装包：中文和 IPA 正常；`running` 打开 `run`；简体 `医院` 找到原文为 `醫院` 的 `hospital`；`very` 显示独立的 Simple English Wiktionary 来源。点击 hospital 的已核验录音后，界面报告「发音播放完毕」。
- Web IndexedDB：填写语境和中文笔记，保存、刷新后恢复；复习评分后计划和日志保留。原 M0 示例收藏与当前开放词库同时保留。
- 完整词库安装：在原生文件选择器选取 86,243 词 SQLite，完整校验并复制到应用资料目录，重启后显示完整规模；原 run 语境及双行笔记保持不变。
- 备份：通过设置导出实际 JSON 文件，选择该文件后预览收藏及日志数量，再显式合并恢复成功。
- 多标签页：第一标签页写入后，第二标签页旧修订保存被拒绝，界面提示刷新，并保留第二页未提交草稿。
- Service Worker：实际停止本地 HTTP 预览服务，刷新后仍可查词、读取笔记；离线修改保存后再次离线刷新，内容仍在。重新联网并接受更新后个人资料保留。
- 双端同步：macOS 保存的中文笔记被 Web 拉取；Web 离线追加的第二行笔记联网上传后，新打包的 macOS 应用成功拉取。两端达到游标 37、待上传 0；重复同步上传 0 条。Web 的并发冲突副本保留在设置和完整备份。
- 阅读摘录：输入自有测试文本 `I feel very happy today. The sun is warm.`，查 `very` 后只摘录所在句，来源标为「阅读器摘录」，保存成功。
- AI 界面：仅连接本机模拟 Provider，点击主动生成后显示「AI 生成」、Provider 名称和模型；原词典与私人笔记未改写。实际请求检查为 `store=false`，用户载荷仅有当前词、释义与语境，不含私人笔记或整个生词本。此验收不证明真实模型质量，完成后已关闭模拟 Provider。
- 390 × 844 视口：检查四个底部导航入口、详情/返回列表与中文输入；检查后恢复默认视口。

所有账号、笔记和文本均为本地开发验收夹具。真实付费 AI Provider、桌面全局快捷键授权、移动系统权限及无障碍未在本次界面验收中启用。

## 检索基线与内容范围

完整词库的 release CLI 共测 240 次混合查询：打开数据库 6.617 ms，查询 P50 0.114 ms、P95 26.826 ms，最大 118.571 ms；进程峰值常驻内存 9,748,480 字节（约 9.3 MiB）。本轮同时有打包编译负载。数字来自本机进程测量，未清理操作系统磁盘缓存，不代表所有设备或磁盘冷启动性能。机器可读结果见 [检索报告](reports/search-benchmark.json)。

首装包为 2,037 词：中文维基词典 2,000 词及 Simple English Wiktionary 补充的 37 个常用词。补充词保留英文释义和独立来源，不自动生成中文释义。完整包分别保留两源版本、许可、原文与作者历史链接；原文简繁不改写，OpenCC 字符表仅用于检索归一化。结构与许可字段校验通过不能替代逐义项语言审校，见 [质量报告](reports/dictionary-quality.json)。

## 跨平台 CI 与运行边界

最新 [Rust checks](https://github.com/ohmycloud/lexora/actions/runs/50344628810) 已全部通过：macOS、Windows、Linux 的格式、严格 Clippy、测试和文档检查，以及 WASM 编译。测试提交为 `6593b5f`。

六端预览产物来自 [基础构建](https://github.com/ohmycloud/lexora/actions/runs/50339526567)、[iOS 模拟器成功重跑](https://github.com/ohmycloud/lexora/actions/runs/50341079952) 和 [Windows 成功重跑](https://github.com/ohmycloud/lexora/actions/runs/50344629896)。基础构建保留最初 iOS/Windows 失败记录，对应目标由定向重跑替代；应用实现与 `360d879` 相同。后续改动只涉及工作流、Python 工具的 UTF-8 编码，以及 Headless 测试启动时等待搜索框就绪。

本轮修复了 Linux/Android 的 GTK 构建依赖、Web 的 LLVM 工具缺失、PostgreSQL 并发迁移、Intel iOS 模拟器目标选择和 Windows 许可清单的 CP1252 写入失败。编码错误先在 C/ASCII locale 下复现，修正后许可清单、补充词包、质量报告及 Web 打包均通过；词包内容不变，Web 缓存版本仍为 `d2e6a52e193ddc7e`。云端因 ARM runner 容量问题改用 Intel macOS，本机 Apple Silicon 另行验收。

| 平台 | 已有证据 | 运行边界 |
| --- | --- | --- |
| macOS | 本机 ARM 构建、安装包与实际界面；云端 Intel 严格检查、测试、文档与打包通过 | ad hoc 预览，未做正式签名/公证 |
| Web | 最新源码 CI 打包通过；本机浏览器端到端、离线、更新、备份、并发和同步验收 | localhost 预览，未公开部署 |
| iOS | 本机 Apple Silicon 模拟器 `.app` 构建、安装和进程启动；CI Intel 模拟器打包通过 | 未进行模拟器视觉验收或真机验收 |
| Android | 最新源码 CI 已生成 ARM64 debug APK 及许可清单 | 未进行模拟器或真机交互验收 |
| Linux | 最新源码 CI 已通过严格检查、测试、文档与打包 | 无对应桌面会话的人工交互验收 |
| Windows | 最新源码 CI 已通过严格检查、测试、文档与打包 | 无对应桌面会话的人工交互验收 |

六端预览产物均已生成，最新检查工作流全部通过。基础预览工作流保留了最初 iOS/Windows 的失败记录，对应目标由修正后的独立成功重跑替代；不把该次基础工作流整体记为绿灯。全部 11 项必要检查、源提交、产物链接、大小、SHA-256 和有效期见 [CI 交付记录](reports/ci-validation.json)。构建成功不能替代目标系统的输入法、辅助技术、文件选择和网络切换验证。签名、商店提交、线上运营和真实设备矩阵按用户「暂不发布」决定延后，不作为本次开发预览已完成的事实。
