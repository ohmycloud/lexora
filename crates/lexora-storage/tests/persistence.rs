use lexora_dictionary::Dictionary;
use lexora_domain::{Context, SavedWord};
use lexora_storage::{DictionaryStore, Wordbook};

#[test]
fn different_languages_can_share_a_headword_without_colliding() {
    let dir = tempfile::tempdir().unwrap();
    let mut package = Dictionary::demo().unwrap().package().clone();
    let mut second = package.entries[0].clone();
    second.id = "demo:second-language".into();
    second.language = "fr".into();
    second.senses[0].id = "demo:second-language:1".into();
    package.entries.push(second);
    let dictionary = Dictionary::from_package(package).unwrap();
    let path = dir.path().join("multilingual.sqlite");
    DictionaryStore::install(&path, &dictionary).unwrap();
    let store = DictionaryStore::open(&path).unwrap();
    assert_eq!(
        store
            .entry("demo:second-language")
            .unwrap()
            .unwrap()
            .language,
        "fr"
    );
}

#[test]
fn future_personal_schema_is_rejected_without_downgrading_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("future.sqlite");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.pragma_update(None, "user_version", 99).unwrap();
    assert!(Wordbook::open(&path).is_err());
    let version: u32 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 99);
}

#[test]
fn installed_dictionary_and_personal_meanings_survive_reopen_and_reinstall() {
    let dir = tempfile::tempdir().unwrap();
    let dictionary_path = dir.path().join("dictionary.sqlite");
    let personal_path = dir.path().join("personal.sqlite");
    let dictionary = Dictionary::demo().unwrap();
    DictionaryStore::install(&dictionary_path, &dictionary).unwrap();
    let store = DictionaryStore::open(&dictionary_path).unwrap();
    assert_eq!(store.entry("demo:very").unwrap().unwrap().senses.len(), 2);
    assert!(store.entry("' OR 1=1 --").unwrap().is_none());
    assert_eq!(
        store.search("running", 3).unwrap(),
        dictionary.search("running", 3)
    );
    let mut word = SavedWord {
        lexeme_id: "demo:very".into(),
        sense_id: "demo:very:2".into(),
        context: Some(Context {
            sentence: "The very reason".into(),
            source: Some("My reading".into()),
        }),
        note: "强调对象，不是程度。".into(),
        created_at: 10,
        updated_at: 10,
    };
    {
        let book = Wordbook::open(&personal_path).unwrap();
        book.save(&word).unwrap();
        word.created_at = 20;
        word.updated_at = 20;
        word.note = "Updated note".into();
        book.save(&word).unwrap();
        word.sense_id = "demo:very:1".into();
        book.save(&word).unwrap();
        assert_eq!(book.list().unwrap().len(), 2);
    }
    drop(store);
    DictionaryStore::install(&dictionary_path, &dictionary).unwrap();
    let book = Wordbook::open(&personal_path).unwrap();
    let saved = book.find("demo:very", "demo:very:2").unwrap().unwrap();
    assert_eq!(saved.created_at, 10);
    assert_eq!(saved.updated_at, 20);
    assert_eq!(saved.note, "Updated note");
    assert_eq!(saved.context.unwrap().sentence, "The very reason");
    book.remove("demo:very", "demo:very:2").unwrap();
    assert_eq!(book.list().unwrap().len(), 1);
}

#[test]
fn disk_indexes_escape_input_and_staged_replacement_can_roll_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dictionary.sqlite");
    let old = Dictionary::demo().unwrap();
    DictionaryStore::install(&path, &old).unwrap();
    let store = DictionaryStore::open(&path).unwrap();
    for (query, word) in [
        ("ＲＵＮ", "run"),
        ("running", "run"),
        ("sere", "serendipity"),
        ("语境", "context"),
        ("serendipty", "serendipity"),
    ] {
        assert_eq!(store.search(query, 20).unwrap()[0].headword, word);
    }
    assert!(store.search("%_' OR 1=1 --", 20).unwrap().is_empty());
    drop(store);
    {
        let stage =
            lexora_storage::DictionaryImport::begin(&path, old.package().source.clone()).unwrap();
        stage.insert(&old.package().entries[0]).unwrap();
        assert!(stage.insert(&old.package().entries[0]).is_err());
    }
    assert_eq!(DictionaryStore::open(&path).unwrap().len(), 16);
    let mut next = old.package().clone();
    next.source.version = "next".into();
    next.entries.pop();
    DictionaryStore::install(&path, &Dictionary::from_package(next).unwrap()).unwrap();
    assert_eq!(DictionaryStore::open(&path).unwrap().len(), 15);
    DictionaryStore::rollback(&path).unwrap();
    assert_eq!(DictionaryStore::open(&path).unwrap().len(), 16);
}

#[test]
fn learning_migration_backup_restore_and_review_transactions_survive_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("personal.sqlite");
    let dictionary = Dictionary::demo().unwrap();
    let entry = dictionary.entry("demo:run").unwrap();
    let word = SavedWord {
        lexeme_id: entry.id.clone(),
        sense_id: entry.senses[0].id.clone(),
        context: None,
        note: "持久化笔记".into(),
        created_at: 100,
        updated_at: 100,
    };
    {
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE saved_words(lexeme_id TEXT,sense_id TEXT,record TEXT,created_at INTEGER,updated_at INTEGER,PRIMARY KEY(lexeme_id,sense_id));PRAGMA user_version=1;").unwrap();
        db.execute(
            "INSERT INTO saved_words VALUES(?1,?2,?3,100,100)",
            rusqlite::params![
                word.lexeme_id,
                word.sense_id,
                serde_json::to_string(&word).unwrap()
            ],
        )
        .unwrap();
    }
    let book = Wordbook::open(&path).unwrap();
    book.save_with_snapshot(&word, Some(entry)).unwrap();
    let due = book.due(100, 10).unwrap();
    assert_eq!(due.len(), 1);
    let event =
        lexora_learning::review(&due[0], lexora_learning::Rating::Good, 100, "review-1").unwrap();
    book.apply_review(&event).unwrap();
    book.apply_review(&event).unwrap();
    assert!(book.due(101, 10).unwrap().is_empty());
    assert_eq!(book.reviews_since(0).unwrap(), 1);
    let backup = dir.path().join("backup.json");
    book.export(&backup, 200).unwrap();
    drop(book);
    let fresh = Wordbook::open(&dir.path().join("restored.sqlite")).unwrap();
    let backup =
        lexora_learning::Backup::from_json(&std::fs::read_to_string(backup).unwrap()).unwrap();
    fresh.restore(&backup).unwrap();
    fresh.restore(&backup).unwrap();
    assert_eq!(fresh.list().unwrap(), vec![word]);
    assert_eq!(fresh.collection().unwrap().reviews.len(), 1);
    assert!(fresh.snapshot("demo:run").unwrap().is_some());
}

#[test]
fn disk_search_folds_chinese_without_changing_the_licensed_definition() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dictionary.sqlite");
    DictionaryStore::install(&path, &Dictionary::bundled().unwrap()).unwrap();
    let store = DictionaryStore::open(&path).unwrap();
    for query in ["医院", "醫院"] {
        assert!(
            store
                .search(query, 50)
                .unwrap()
                .iter()
                .any(|hit| hit.headword == "hospital")
        );
    }
    assert_eq!(
        store.entry("wikt:en:hospital").unwrap().unwrap().senses[0].definition_zh,
        "醫院"
    );
}

#[test]
fn supplemental_source_survives_disk_reopen_export_and_reindex() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dictionary.sqlite");
    let dictionary = Dictionary::bundled().unwrap();
    DictionaryStore::install(&path, &dictionary).unwrap();
    DictionaryStore::rebuild(&path).unwrap();
    let store = DictionaryStore::open(&path).unwrap();
    store.verify().unwrap();
    let entry = store.entry("simple:en:and").unwrap().unwrap();
    assert_eq!(
        store.source_for(&entry.source_id).unwrap().id,
        "simplewiktionary-en"
    );
    let exported = Dictionary::from_package(store.package(usize::MAX).unwrap()).unwrap();
    assert_eq!(exported.entry(&entry.id).unwrap(), &entry);
    assert!(DictionaryStore::supplement(&path, &dictionary).is_err());
    assert_eq!(
        DictionaryStore::open(&path).unwrap().len(),
        dictionary.package().entries.len()
    );
}
