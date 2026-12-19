//! Builds and queries an offline dictionary without running the UI or HTTP service.

use std::{env, fs, path::Path};

use anyhow::{Context, Result, bail};
use lexora_dictionary::Dictionary;
use lexora_storage::DictionaryStore;
mod import;
mod presentation;

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [command, source, output] if command == "build" => {
            let dictionary = Dictionary::from_json(
                &fs::read_to_string(source).context("reading source package")?,
            )?;
            if let Some(parent) = Path::new(output)
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
            {
                fs::create_dir_all(parent)?;
            }
            DictionaryStore::install(Path::new(output), &dictionary)?;
            println!(
                "Built {} entries → {output}",
                dictionary.package().entries.len()
            );
        }
        [command, database, supplement] if command == "supplement" => {
            let package = Dictionary::from_json(&fs::read_to_string(supplement)?)?;
            let count = DictionaryStore::supplement(Path::new(database), &package)?;
            println!("Supplemented {count} headwords with independent source attribution");
        }
        [command, database, query] if command == "search" => {
            let dictionary = DictionaryStore::open(Path::new(database))?;
            for hit in dictionary.search(query, 20)? {
                println!("{}  [{:?}]  {}", hit.headword, hit.kind, hit.summary);
            }
        }
        [command, input, output, version] if command == "import-wiktionary" => {
            let report = import::run(Path::new(input), Path::new(output), version)?;
            let report_path = format!("{output}.report.json");
            fs::write(&report_path, serde_json::to_string_pretty(&report)?)?;
            println!(
                "Imported {} headwords, {} source senses → {output}\nReport: {report_path}",
                report.headwords, report.senses
            );
        }
        [command, database] if command == "verify" => {
            let dictionary = DictionaryStore::open(Path::new(database))?;
            dictionary.verify()?;
            println!(
                "OK: {} headwords · {} · {}",
                dictionary.len(),
                dictionary.source().name,
                dictionary.source().version
            );
        }
        [command, database] if command == "audit-presentation" => {
            let report = presentation::audit(Path::new(database))?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            if report["wiki_heading_senses_after"].as_u64() != Some(0)
                || report["unusable_display_senses"]
                    .as_array()
                    .is_some_and(|items| !items.is_empty())
            {
                bail!("dictionary has unresolved display defects; inspect the audit report");
            }
        }
        [command, database] if command == "reindex" => {
            println!(
                "Rebuilt {} headwords",
                DictionaryStore::rebuild(Path::new(database))?
            );
        }
        [command, database] if command == "rollback" => {
            DictionaryStore::rollback(Path::new(database))?;
            println!("Restored the previous dictionary package");
        }
        [command, database, output, count] if command == "export-package" => {
            let dictionary = DictionaryStore::open(Path::new(database))?;
            fs::write(
                output,
                serde_json::to_string(&dictionary.package(count.parse()?)?)?,
            )?;
        }
        [command, database] if command == "benchmark" => {
            let start = std::time::Instant::now();
            let dictionary = DictionaryStore::open(Path::new(database))?;
            let cold = start.elapsed();
            let queries = [
                "hospital",
                "run",
                "running",
                "context",
                "dictionary",
                "lang",
                "语境",
                "醫院",
                "serendipty",
                "resilience",
                "word",
                "nonexistentword",
            ];
            let mut timings = Vec::new();
            for _ in 0..20 {
                for query in queries {
                    let start = std::time::Instant::now();
                    std::hint::black_box(dictionary.search(query, 20)?);
                    timings.push(start.elapsed().as_micros());
                }
            }
            timings.sort();
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &serde_json::json!({"headwords":dictionary.len(),"open_ms":cold.as_secs_f64()*1000.0,"samples":timings.len(),"query_p50_us":timings[timings.len()/2],"query_p95_us":timings[timings.len()*95/100],"query_max_us":timings.last()})
                )?
            );
        }
        [command, query] if command == "demo" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&Dictionary::demo()?.search(query, 20))?
            );
        }
        _ => bail!(
            "usage: lexora-cli build <package.json> <dictionary.sqlite> | import-wiktionary <raw.jsonl[.gz]> <dictionary.sqlite> <version> | search <dictionary.sqlite> <query> | verify <database> | audit-presentation <database> | rollback <database> | export-package <database> <output.json> <count> | benchmark <database> | demo <query>"
        ),
    }
    Ok(())
}
