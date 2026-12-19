//! Readable projections of source text; stored records and meaning identities stay intact.

use std::{collections::HashMap, sync::OnceLock};

/// Converts traditional characters using OpenCC's character table, preserving case and punctuation.
/// This is character conversion, not translation or regional vocabulary substitution.
#[must_use]
pub fn simplify_chinese(text: &str) -> String {
    static CHARACTERS: OnceLock<HashMap<char, char>> = OnceLock::new();
    let characters = CHARACTERS.get_or_init(|| {
        include_str!("../../../data/opencc/TSCharacters.txt")
            .lines()
            .filter_map(|line| {
                let (from, to) = line.split_once('\t')?;
                Some((from.chars().next()?, to.chars().next()?))
            })
            .collect()
    });
    text.chars()
        .map(|c| characters.get(&c).copied().unwrap_or(c))
        .collect()
}

/// Removes leaked Wiktionary translation structure and deduplicates simplified Chinese variants.
/// Only explicit Chinese translation bullets and numbered definitions are used in Wiki blocks;
/// headwords, section titles, synonyms and embedded quotations are not definitions.
/// The input is never modified, so source snapshots and content-derived IDs remain usable.
#[must_use]
pub fn definition_for_display(raw: &str) -> String {
    let text = simplify_chinese(raw);
    let heading = |line: &str| line.starts_with("==") && line.ends_with("==");
    let structured = text
        .lines()
        .any(|line| heading(line.trim()) || translation(line).is_some());
    let numbered = text.lines().any(|line| line.trim_start().starts_with("# "));
    if !structured && !numbered {
        return text.trim().to_owned();
    }
    let mut definitions = Vec::new();
    for line in text.lines().map(str::trim) {
        let value = translation(line).or_else(|| {
            let definition = line.strip_prefix('#')?.trim_start_matches('#').trim();
            (!definition.starts_with(['*', ':']) && !definition.is_empty()).then_some(definition)
        });
        // Some old glosses start with an unnumbered definition followed by numbered ones.
        let value = value.or_else(|| (!structured && !line.starts_with('#')).then_some(line));
        if let Some(value) = value.filter(|v| !v.is_empty())
            && !definitions.contains(&value)
        {
            definitions.push(value);
        }
    }
    if definitions.is_empty() {
        "来源尚无可用释义".to_owned()
    } else {
        definitions.join("；")
    }
}

fn translation(line: &str) -> Option<&str> {
    let bullet = line.trim_start().strip_prefix('*')?.trim();
    let (language, value) = bullet.split_once(['：', ':'])?;
    matches!(
        language.trim(),
        "汉语" | "中文" | "简体中文" | "正体中文" | "繁体中文" | "正体"
    )
    .then_some(value.trim())
}

/// Labels source part-of-speech codes without inventing a classification for missing values.
#[must_use]
pub fn part_of_speech_label(code: &str) -> &'static str {
    match code {
        "noun" => "名词",
        "verb" => "动词",
        "name" => "专有名词",
        "adj" | "adjective" => "形容词",
        "adv" | "adverb" => "副词",
        "abbrev" | "abbreviation" => "缩略语",
        "intj" | "interjection" => "感叹词",
        "phrase" => "短语",
        "suffix" => "后缀",
        "prefix" => "前缀",
        "prep" | "preposition" => "介词",
        "pron" | "pronoun" => "代词",
        "prep_phrase" => "介词短语",
        "num" | "numeral" => "数词",
        "proverb" => "谚语",
        "contraction" => "缩约形式",
        "conj" | "conjunction" => "连词",
        "det" | "determiner" => "限定词",
        "symbol" => "符号",
        "particle" => "小品词",
        "article" => "冠词",
        "character" => "字符",
        "interfix" => "连接成分",
        "punct" => "标点符号",
        "postp" => "后置词",
        "infix" => "中缀",
        _ => "词性未标注",
    }
}
