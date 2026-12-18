//! Conservative streaming adapter for Kaikki's Chinese Wiktionary extraction.
use anyhow::{Context, Result};
use flate2::read::GzDecoder;
use lexora_dictionary::normalize;
use lexora_domain::{DictionarySource, Example, Lexeme, Sense};
use lexora_storage::DictionaryImport;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Report {
    pub records: usize,
    pub english_records: usize,
    pub headwords: usize,
    pub senses: usize,
    pub empty_senses_skipped: usize,
    pub external_quotes_excluded: usize,
    pub records_without_ipa: usize,
    pub unlicensed_recordings_excluded: usize,
    pub sha256: String,
    pub source: Option<DictionarySource>,
}

fn strings(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

pub fn source(version: &str) -> DictionarySource {
    DictionarySource{
        id:"zhwiktionary-en".into(), name:"中文维基词典 · 英语".into(), version:version.into(),license:"CC-BY-SA-4.0".into(),
        attribution:"Chinese Wiktionary contributors; extracted by Tatu Ylonen's Wiktextract via Kaikki.org. Lexora filters non-English records, excludes quoted examples and unverified audio, merges normalized headwords and generates content-addressed sense IDs. Adapted text remains CC BY-SA 4.0. Original pages and author histories are linked per entry.".into(),
        url:"https://kaikki.org/zhwiktionary/rawdata.html".into(),license_url:"https://creativecommons.org/licenses/by-sa/4.0/".into()
    }
}

fn encode(text: &str) -> String {
    text.as_bytes()
        .iter()
        .map(|&b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

pub fn adapt(raw: &Value, report: &mut Report) -> Option<Lexeme> {
    if raw.get("lang_code")?.as_str()? != "en" {
        return None;
    }
    report.english_records += 1;
    let word = raw.get("word")?.as_str()?.trim();
    if word.is_empty() {
        return None;
    }
    let id = format!("wikt:en:{}", encode(&normalize(word)));
    let pos = raw.get("pos").and_then(Value::as_str).unwrap_or("unknown");
    let mut senses = Vec::new();
    for sense in raw
        .get("senses")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let glosses = strings(sense, "glosses");
        let gloss = glosses.join("；").trim().to_owned();
        if gloss.is_empty() {
            report.empty_senses_skipped += 1;
            continue;
        }
        let digest = Sha256::digest(format!("{pos}\0{gloss}").as_bytes());
        let fingerprint = digest[..12]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let mut examples = Vec::new();
        for example in sense
            .get("examples")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if example
                .get("ref")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty())
            {
                report.external_quotes_excluded += 1;
                continue;
            }
            let en = example
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned();
            if en.is_empty() {
                continue;
            }
            let zh = example
                .get("translation")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            examples.push(Example { en, zh });
        }
        let usage = strings(sense, "tags")
            .into_iter()
            .chain(strings(sense, "raw_tags"))
            .collect::<Vec<_>>()
            .join(" · ");
        let next = Sense {
            id: format!("{id}:{fingerprint}"),
            part_of_speech: pos.to_owned(),
            definition_en: String::new(),
            definition_zh: gloss,
            examples,
            usage: (!usage.is_empty()).then_some(usage),
        };
        if !senses.iter().any(|s: &Sense| s.id == next.id) {
            senses.push(next);
            report.senses += 1;
        }
    }
    if senses.is_empty() {
        return None;
    }
    let sounds = raw.get("sounds").and_then(Value::as_array);
    let ipa = sounds
        .into_iter()
        .flatten()
        .filter_map(|s| s.get("ipa").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join(" · ");
    if ipa.is_empty() {
        report.records_without_ipa += 1;
    }
    report.unlicensed_recordings_excluded += sounds
        .into_iter()
        .flatten()
        .filter(|s| s.get("audio").is_some())
        .count();
    let forms = raw
        .get("forms")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|f| f.get("form").and_then(Value::as_str))
        .filter(|f| !f.is_empty() && *f != "-")
        .map(str::to_owned)
        .collect();
    let related = ["related", "synonyms", "antonyms"]
        .into_iter()
        .flat_map(|key| raw.get(key).and_then(Value::as_array).into_iter().flatten())
        .filter_map(|r| r.get("word").and_then(Value::as_str))
        .take(20)
        .map(str::to_owned)
        .collect();
    let etymology = strings(raw, "etymology_texts").join("\n");
    Some(Lexeme {
        id,
        headword: word.to_owned(),
        language: "en".into(),
        ipa,
        source_id: "zhwiktionary-en".into(),
        senses,
        forms,
        related,
        etymology: (!etymology.is_empty()).then_some(etymology),
        original_url: format!("https://zh.wiktionary.org/wiki/{}#英語", encode(word)),
        pronunciations: Vec::new(),
    })
}

pub fn run(input: &Path, output: &Path, version: &str) -> Result<Report> {
    let mut report = Report {
        source: Some(source(version)),
        ..Report::default()
    };
    let mut file = File::open(input)?;
    let mut hash = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    report.sha256 = format!("{:x}", hash.finalize());
    let reader: Box<dyn Read> = if input.extension().is_some_and(|x| x == "gz") {
        Box::new(GzDecoder::new(File::open(input)?))
    } else {
        Box::new(File::open(input)?)
    };
    let stage = DictionaryImport::begin(output, source(version))?;
    let mut reader = BufReader::new(reader);
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        report.records += 1;
        let raw: Value = serde_json::from_str(&line)
            .with_context(|| format!("source line {}", report.records))?;
        if let Some(mut entry) = adapt(&raw, &mut report) {
            lexora_dictionary::attach_recordings(&mut entry);
            stage
                .merge(&entry)
                .with_context(|| format!("importing {}", entry.headword))?;
        }
    }
    report.headwords = stage.finish()?;
    Ok(report)
}
