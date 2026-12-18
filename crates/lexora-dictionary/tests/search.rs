use lexora_dictionary::Dictionary;
use lexora_domain::MatchKind;

#[test]
fn search_handles_input_normalization_inflections_and_misspellings() {
    let dictionary = Dictionary::demo().unwrap();
    for query in ["  RUN  ", "ＲＵＮ"] {
        assert_eq!(dictionary.search(query, 10)[0].kind, MatchKind::Exact);
    }
    assert_eq!(dictionary.search("running", 10)[0].headword, "run");
    assert_eq!(dictionary.search("sere", 10)[0].headword, "serendipity");
    assert_eq!(dictionary.search("语境", 10)[0].headword, "context");
    assert_eq!(
        dictionary.search("serendipty", 10)[0].kind,
        MatchKind::Suggestion
    );
    assert!(dictionary.search("%_' OR 1=1 --", 10).is_empty());
    assert!(dictionary.search("nonexistentword", 10).is_empty());
    assert!(dictionary.search("", 0).is_empty());
    assert_eq!(dictionary.search("", usize::MAX).len(), 16);
}

#[test]
fn package_validation_rejects_ambiguous_or_unattributed_records() {
    let dictionary = Dictionary::demo().unwrap();
    let mut package = dictionary.package().clone();
    package.entries.push(package.entries[0].clone());
    assert!(Dictionary::from_package(package).is_err());
    let mut package = dictionary.package().clone();
    package.entries[0].source_id = "unknown".into();
    assert!(Dictionary::from_package(package).is_err());
    let mut package = dictionary.package().clone();
    package.entries[0].senses[0].id = package.entries[1].senses[0].id.clone();
    assert!(Dictionary::from_package(package).is_err());
    let mut package = dictionary.package().clone();
    package.schema_version = 2;
    assert!(Dictionary::from_package(package).is_err());
}

#[test]
fn simplified_and_traditional_chinese_find_the_same_source_text() {
    let dictionary = Dictionary::bundled().unwrap();
    for query in ["医院", "醫院"] {
        assert!(
            dictionary
                .search(query, 50)
                .iter()
                .any(|hit| hit.headword == "hospital")
        );
    }
    assert_eq!(
        dictionary.entry("wikt:en:hospital").unwrap().senses[0].definition_zh,
        "醫院"
    );
}

#[test]
fn common_word_supplement_retains_its_independent_source() {
    let dictionary = Dictionary::bundled().unwrap();
    for query in ["and", "I", "for", "very", "people"] {
        let hit = &dictionary.search(query, 10)[0];
        assert_eq!(hit.kind, MatchKind::Exact, "query {query}");
        let entry = dictionary.entry(&hit.lexeme_id).unwrap();
        assert_eq!(entry.source_id, "simplewiktionary-en");
        assert!(entry.original_url.contains("simple.wiktionary.org"));
        assert!(!entry.senses[0].definition_en.is_empty());
        assert_eq!(
            dictionary.source_for(&entry.source_id).unwrap().version,
            "2026-12-02"
        );
    }
    let mut bad = dictionary.package().clone();
    bad.additional_sources.push(bad.source.clone());
    assert!(Dictionary::from_package(bad).is_err());
}
