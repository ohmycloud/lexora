# 发行准备

当前版本为 0.1.0 工程预览，macOS 构建号 5（Web / iOS 本机预览仍为 build 4），应用 ID `app.lexora.dictionary`。开发仓库为 [ohmycloud/lexora](https://github.com/ohmycloud/lexora)。2026-12-19 用户决定暂不发布；当前交付止于可复现开发预览，不创建正式 Release、不提交商店，也不部署公开服务。

## 可交付产物

- macOS：`dist/macos/Lexora.app`，本机 ad hoc 签名预览，尚未完成 Developer ID 签名及公证。
- Web：`dist/web/Lexora`，包含首装词包和 Service Worker；部署到 HTTPS 或本机 loopback。认证与云端 API 不进静态缓存。
- iOS Simulator：`dist/ios-simulator/Lexora.app`，用于 Apple Silicon 模拟器，不能用于真机或 App Store。
- Windows、Linux、Android：已由 `Preview packages` 工作流生成，仍需对应系统人工运行验证。
- 发行包必须同时带上 `tools/third_party.py` 生成的 `dist/legal`，其中包含已收集的 NSH 运行时许可文件；正式发行前复核完整依赖和嵌入资源覆盖。

## 本机可下载预览

`dist/delivery/` 包含：

| 文件 | 大小 | 用途 |
| --- | --- | --- |
| `lexora-0.1.0-macos-arm64-preview.zip` | 11.8 MiB | Apple Silicon macOS 应用与许可清单 |
| `lexora-0.1.0-web-preview.zip` | 11.9 MiB | 可本地托管的离线 Web 静态站点与许可清单 |
| `lexora-0.1.0-ios-simulator-arm64-preview.zip` | 13.4 MiB | Apple Silicon iOS 模拟器应用与许可清单 |
| `lexora-dictionary-20261201-multi.zip` | 51.8 MiB | 86,243 词 / 125,458 义项的 SQLite 完整词库、来源与质量报告 |

`manifest.json` 按产物分别记录构建号、应用源码提交、包大小和 SHA-256，`SHA256SUMS` 记录四个归档校验值。macOS 本轮为 build 5，源码 `54ee02c`，补充 Books / WebKit 选区读取、手动浮窗焦点和当前系统授权说明；开发预览授权已通过重新添加已安装应用恢复，Books 自动弹窗的实际显示仍待验收。Web / iOS 保留 build 4、源码 `08b1b02`，词库包不变。跨应用取词需系统授权，普通单击不会建立选区；整句翻译需登录已配置 Provider 的服务器并主动触发。macOS 归档解压后的严格签名校验通过。详见 [验证记录](validation.md)、[本机 build 5 交付记录](reports/local-delivery-build5.json) 和 [build 4 历史交付记录](reports/local-delivery-build4.json)。

## 六端 CI 预览下载

以下历史六端 build 2 预览不包含本轮词库显示和界面修复；当前功能请使用上方本机预览。历史预览均来自同一源码提交 `2275fbd` 的成功构建。GitHub 产物可能需要登录，有效期至 2027-03-19；完整校验值见 [CI 交付记录](reports/ci-validation.json)。

| 平台 | 预览产物 | 大小 |
| --- | --- | --- |
| macOS Intel | [下载](https://github.com/ohmycloud/lexora/actions/runs/50463372977/artifacts/17300094693) | 12.3 MiB |
| Linux | [下载](https://github.com/ohmycloud/lexora/actions/runs/50463372977/artifacts/17299104959) | 23.3 MiB |
| Web | [下载](https://github.com/ohmycloud/lexora/actions/runs/50463372977/artifacts/17299883624) | 9.3 MiB |
| Android ARM64 debug | [下载](https://github.com/ohmycloud/lexora/actions/runs/50463372977/artifacts/17299947909) | 12.4 MiB |
| iOS Intel 模拟器 | [下载](https://github.com/ohmycloud/lexora/actions/runs/50463372977/artifacts/17301406363) | 13.4 MiB |
| Windows | [下载](https://github.com/ohmycloud/lexora/actions/runs/50463372977/artifacts/17300572117) | 57.7 MiB |

## 商店文案草案

名称：Lexora · 词间

简述：在语境里理解单词，离线查词与间隔复习。

描述：离线搜索英文单词和中文释义，按义项保存原句、来源与笔记。使用本地 FSRS 复习计划，导出包含评分历史的备份。账号同步和 AI 语境讲解由你主动开启；离线查词与复习无需注册。首装包包含 2,037 个词头，可安装经过校验的更大词包。100 个常用词覆盖样本已全部可检索；不宣称完整覆盖，也不替代语言审校。

支持：英文词头、中文释义、IPA；系统字体；浅色与深色主题。录音仅在有核验授权的词条提供，点击后联网播放。

## 恢复正式发行时所需配置

Apple 团队 ID、开发/发行签名配置及 provisioning profile；Google Play 发布账号和应用签名方案；支持邮箱、隐私政策公开地址、运营主体与云端数据保留/删除规则。无需在聊天或仓库中提交密码、私钥和服务端密钥。

数据申报应以最终部署的服务器和 Provider 为准：当前可选同步包含账号、笔记、语境和复习日志；AI 语境讲解仅发送当前词、释义和语境，浮窗翻译仅发送明确选中文字与目标语言；录音请求连到 Wikimedia。没有广告、分析或后台剪贴板监控。对外内容授权和软件许可说明尚需所有者确认，源代码暂未指定开放许可证。

## 发行前验收门槛

- 六端 CI 构建绿灯，所有目标系统实际运行；移动模拟器及真机完成输入法、辅助技术、文件选择与网络切换检查。
- 词库常用词缺口补齐，逐义项语言审校；逐来源和录音许可核验完成。
- 备份、断网、更新、配额不足、损坏恢复与并发资料写入验证通过；同步重试不丢资料。
- 正式 HTTPS 部署、运营与隐私信息补全；真实 Provider 由运营方配置并完成受控验收。
- macOS 签名/公证、Windows 发行签名、iOS/Android 发行签名、商店截图与隐私表单完成。

这些门槛未通过前，工作流产物仅为工程预览，不标记正式发行完成。

逐设备操作步骤和结果模板见 [目标系统交互验收](device-validation.md)。
