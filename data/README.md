# 词库数据

`starter.json` 是默认首装词包：2,037 个英语词头，来自中文维基词典的英语条目，按 CC BY-SA 4.0 分发。原始快照、SHA-256、版本、处理说明和来源链接见 [source-manifest.json](source-manifest.json)。每条词位保留原始页面及作者历史入口。

`tools/import_dictionary.py` 可重建完整 SQLite 词库，本次快照得到 86,243 个词头、125,458 个不同义项；原始压缩文件与生成数据库保存在被 Git 忽略的 `.local` 中。中文源缺少的 37 个常用词已按独立来源补齐，100 词样本均可查到；样本覆盖不代表所有常用词或所有义项完整，见 [质量报告](../docs/reports/dictionary-quality.json)。

`pronunciations.json` 只包含逐条核验署名和许可的录音；不能把所有远程音频视作词典文本许可的一部分。

`demo.json` 保留 16 词、17 义项的原创工程样本，按 [CC0-1.0](https://creativecommons.org/publicdomain/zero/1.0/) 提供，用于回归测试及旧资料兼容，不是正式默认词包。

包 schema 版本为 1。词位 ID、义项 ID 唯一，同一包中 `(language, normalized headword)` 唯一，每条来源必须与主来源或 `additional_sources` 中的独立来源相符。SQLite 检索格式为 2，个人资料格式独立为 2；更新词库不替换个人数据库。

补充数据的快照、哈希和筛选词表见 [supplement-manifest.json](supplement-manifest.json)。`python3 tools/supplement_common.py` 可重建这 37 词；完整导入脚本会把它们以独立来源补入 SQLite。原始中文与英文字典的义项不混作同一来源。

客户端默认以简体显示中文释义，清理旧抽取数据中的翻译标题、语言标签和重复简繁翻译。来源没有提供词性时显示「词性未标注」。转换只发生在显示层；原记录、义项 ID、收藏快照保持不变，详情可展开原始文本与署名。OpenCC 仅做字符转换，不替代短语审校。

可运行 `cargo run -p lexora-cli -- audit-presentation .local/dictionary.sqlite` 复核完整词库的显示投影；导入脚本也会执行此检查，遇到残留标题或无法提取有效释义时失败。当前 [显示质量报告](../docs/reports/presentation-quality.json) 记录了 2,080 个带维基标题义项的处理结果；这不是逐义项语言准确性或完整性认证。
