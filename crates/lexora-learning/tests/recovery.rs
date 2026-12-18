use lexora_domain::SavedWord;
use lexora_learning::{Backup, Collection, DAY_MS, Rating, ReviewCard, review};

fn word() -> SavedWord {
    SavedWord {
        lexeme_id: "source:run".into(),
        sense_id: "source:run:verb".into(),
        context: None,
        note: "运行程序".into(),
        created_at: 100,
        updated_at: 100,
    }
}

#[test]
fn fsrs_matches_official_new_card_state_and_records_reproducible_transitions() {
    let card = ReviewCard::new("source:run", "source:run:verb", 100);
    let good = review(&card, Rating::Good, 100, "review-1").unwrap();
    assert!((good.after.stability - 3.9221).abs() < 0.0001);
    assert!((good.after.difficulty - 3.5307243).abs() < 0.0001);
    assert_eq!(good.after.due_at, 100 + 5 * DAY_MS);
    assert_eq!(good.before.repetitions, 0);
    assert_eq!(good.after.repetitions, 1);
    let again = review(&good.after, Rating::Again, good.after.due_at, "review-2").unwrap();
    assert_eq!(again.after.lapses, 1);
    assert_eq!(again.after.due_at, again.reviewed_at + 60_000);
    assert!(review(&again.after, Rating::Good, 0, "bad-clock").is_err());
}

#[test]
fn backups_detect_tampering_and_review_replays_are_idempotent() {
    let mut collection = Collection::default();
    collection.save(word(), None);
    let event = review(&collection.cards[0], Rating::Good, 100, "r1").unwrap();
    collection.apply_review(event.clone()).unwrap();
    collection.apply_review(event.clone()).unwrap();
    assert_eq!(collection.reviews.len(), 1);
    let mut collision = event;
    collision.after.due_at += 1;
    assert!(collection.apply_review(collision).is_err());
    let backup = Backup::new(collection.clone(), 200).unwrap();
    let json = serde_json::to_string(&backup).unwrap();
    assert_eq!(Backup::from_json(&json).unwrap().collection, collection);
    let mut damaged: serde_json::Value = serde_json::from_str(&json).unwrap();
    damaged["collection"]["words"][0]["note"] = "tampered".into();
    assert!(Backup::from_json(&damaged.to_string()).is_err());
    damaged["schema_version"] = 999.into();
    assert!(Backup::from_json(&damaged.to_string()).is_err());
}

#[test]
fn merge_preserves_newer_local_notes_and_retains_deleted_cards_history() {
    let mut local = Collection::default();
    local.save(word(), None);
    let mut remote = local.clone();
    let mut updated = word();
    updated.note = "较新的笔记".into();
    updated.updated_at = 300;
    local.save(updated, None);
    let event = review(&remote.cards[0], Rating::Easy, 200, "remote-r1").unwrap();
    remote.apply_review(event).unwrap();
    lexora_learning::merge(&mut local, &remote).unwrap();
    assert_eq!(local.words[0].note, "较新的笔记");
    assert_eq!(local.reviews.len(), 1);
    local.remove("source:run", "source:run:verb");
    assert!(local.cards.is_empty());
    assert_eq!(local.reviews.len(), 1);
    local.validate().unwrap();
}

#[test]
fn saving_a_new_dictionary_revision_keeps_previously_saved_senses() {
    let package: lexora_domain::DictionaryPackage =
        serde_json::from_str(include_str!("../../../data/demo.json")).unwrap();
    let original = package
        .entries
        .into_iter()
        .find(|e| e.headword == "run")
        .unwrap();
    let mut revised = original.clone();
    revised.senses[0].id = "revised:run:new-sense".into();
    let mut collection = Collection::default();
    let mut saved = word();
    saved.lexeme_id = original.id.clone();
    saved.sense_id = original.senses[0].id.clone();
    collection.save(saved.clone(), Some(original.clone()));
    saved.sense_id = revised.senses[0].id.clone();
    collection.save(saved, Some(revised));
    let snapshot = &collection.snapshots[&original.id];
    assert!(
        snapshot
            .senses
            .iter()
            .any(|s| s.id == original.senses[0].id)
    );
    assert!(
        snapshot
            .senses
            .iter()
            .any(|s| s.id == "revised:run:new-sense")
    );
    assert_eq!(collection.cards.len(), 2);
    collection.validate().unwrap();
}
