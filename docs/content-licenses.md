# 内容与第三方声明

## 开放词库

首装词包来自中文维基词典的英语条目，由 Tatu Ylonen 的 Wiktextract 经 Kaikki.org 提取。版本、快照哈希、转换说明见 [来源清单](../data/source-manifest.json)。原始内容、作者历史链接保留在每个词条中。

文本以 [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) 提供。Lexora 对数据做了英语筛选、词头合并、稳定义项 ID、引用例句排除、未核验音频排除及索引处理；改编文本继续遵守相同许可。上游同时提供其他许可选项；本项目的分发选择以上许可。许可不意味着维基媒体基金会或原作者认可本应用。

[Kaikki 原始数据说明](https://kaikki.org/zhwiktionary/rawdata.html)与[维基词典版权说明](https://en.wiktionary.org/wiki/Wiktionary:Copyrights)为来源说明。外部引用和录音可能有独立权利，因此本导入器不按词典文本许可推定这些资源可分发。

当前结构检查不能证明译文准确或覆盖完整；[质量报告](reports/dictionary-quality.json)保留缺词与人工复核状态。`data/demo.json` 的 16 条原创示例按 CC0-1.0 提供，仅用于测试。

## 已核验的录音

`hospital` 美式录音：Dvortygirl，[Wikimedia Commons 原始文件](https://commons.wikimedia.org/wiki/File:En-us-hospital.ogg)，[CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/)。应用逐条保留署名、文件页与许可；其余词没有录音时明确显示缺失。文件通过用户点击后联网播放，未声称已覆盖所有单词。

## 软件、字体与图标

FSRS 使用 `fsrs` 7.0.0（BSD-3-Clause）；依赖锁定见 Cargo.lock。发行时运行 `tools/third_party.py` 收集实际 Rust 依赖的许可元数据与许可文件，并将输出随平台包分发。NSH 预编译运行时与其嵌入资源也必须附带其发行声明；Rust 依赖扫描不涵盖运行时二进制全部内容。

应用字体使用操作系统字体及字体族回退；没有重新分发 Georgia 或平台中文字体。应用图标是本项目绘制的几何书页图形。

项目源代码的对外许可尚待所有者确定，当前 Cargo workspace 设置 `publish = false`；不将数据的 CC BY-SA 许可扩展解释为源代码许可。

检索字符归一化与默认简体显示使用 [OpenCC 1.1.9 的 TSCharacters 表](https://github.com/BYVoid/OpenCC/tree/ver.1.1.9)（Apache-2.0）。原表、许可证、来源与哈希保存在 `data/opencc` 并纳入发行声明；显示时转换字符并清理残留的维基翻译结构，不改写存储的原始释义、义项 ID 或收藏快照，不宣称完整的短语繁简转换。词条来源详情可展开原始义项与署名；设置默认显示中文来源说明，完整署名、改编说明、数据来源和许可入口仍保留在可展开详情内。

## Simple English 常用词补充

中文源缺失的 37 个常用词使用 [Simple English Wiktionary 的 Kaikki 原始快照](https://kaikki.org/simplewiktionary/rawdata.html)（2026-12-02 dump，2026-12-14 提取）。按该站 [CC BY-SA 4.0 许可](https://simple.wiktionary.org/wiki/Wiktionary:Copyrights)分发，保留独立 `simplewiktionary-en` 来源、版本、作者署名、稳定义项 ID 与每条作者历史链接。转换仅选择词头、合并词性和生成义项 ID，排除例句和录音；不生成缺失中文释义。完整 SHA-256 与词表见 `data/supplement-manifest.json`。
