//! Read-only corpus checks for the same text projection used by the client.

use std::path::Path;

use anyhow::Result;
use lexora_dictionary::definition_for_display;
use lexora_storage::DictionaryStore;
use serde_json::{Value, json};

pub fn audit(path: &Path) -> Result<Value> {
    let store = DictionaryStore::open(path)?;
    let package = store.package(store.len())?;
    let mut senses = 0;
    let mut unclassified = 0;
    let mut wiki_before = 0;
    let mut wiki_after = 0;
    let mut changed = 0;
    let mut unusable = Vec::new();
    for entry in &package.entries {
        for sense in &entry.senses {
            senses += 1;
            unclassified += usize::from(sense.part_of_speech == "unknown");
            let raw = if sense.definition_zh.is_empty() {
                &sense.definition_en
            } else {
                &sense.definition_zh
            };
            let display = definition_for_display(raw);
            wiki_before += usize::from(raw.contains("===="));
            wiki_after += usize::from(display.contains("===="));
            changed += usize::from(display != *raw);
            if display.is_empty() || display == "来源尚无可用释义" {
                unusable.push(json!({"headword":entry.headword,"sense_id":sense.id}));
            }
        }
    }
    Ok(json!({
        "schema_version":1,
        "source_version":package.source.version,
        "headwords":package.entries.len(),
        "senses":senses,
        "unclassified_source_senses":unclassified,
        "wiki_heading_senses_before":wiki_before,
        "wiki_heading_senses_after":wiki_after,
        "changed_display_senses":changed,
        "unusable_display_senses":unusable,
        "scope":"Read-only display projection check; not a linguistic accuracy or completeness assessment. Source text and IDs are unchanged."
    }))
}
