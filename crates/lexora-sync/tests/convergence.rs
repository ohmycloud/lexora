use lexora_domain::SavedWord;
use lexora_learning::{Collection, Rating, review};
use lexora_sync::{Change, PullResponse, RemoteEvent, Replica};

fn word(note: &str) -> SavedWord {
    SavedWord {
        lexeme_id: "source:run".into(),
        sense_id: "source:run:verb".into(),
        context: None,
        note: note.into(),
        created_at: 100,
        updated_at: 100,
    }
}
fn page(events: &[lexora_sync::Event]) -> PullResponse {
    PullResponse {
        events: events
            .iter()
            .enumerate()
            .map(|(i, e)| RemoteEvent {
                cursor: i as u64 + 1,
                event: e.clone(),
            })
            .collect(),
        next_cursor: events.len() as u64,
        has_more: false,
    }
}

#[test]
fn concurrent_edits_converge_with_retained_conflicts_and_tombstones_block_resurrection() {
    let mut a = Replica::default();
    let mut b = Replica::default();
    let mut ac = Collection::default();
    let mut bc = Collection::default();
    ac.save(word("A"), None);
    bc.save(word("B"), None);
    let ae = a
        .enqueue(Change::Save {
            word: word("A"),
            snapshot: None,
            source: None,
        })
        .unwrap();
    let be = b
        .enqueue(Change::Save {
            word: word("B"),
            snapshot: None,
            source: None,
        })
        .unwrap();
    let both = page(&[ae.clone(), be.clone()]);
    a.apply(&mut ac, &both).unwrap();
    b.apply(&mut bc, &both).unwrap();
    assert_eq!(ac.words, bc.words);
    assert!(!ac.conflicts.is_empty() || !bc.conflicts.is_empty());
    let removed = a
        .enqueue(Change::Remove {
            lexeme_id: "source:run".into(),
            sense_id: "source:run:verb".into(),
        })
        .unwrap();
    ac.remove("source:run", "source:run:verb");
    let next = PullResponse {
        events: vec![RemoteEvent {
            cursor: 3,
            event: removed,
        }],
        next_cursor: 3,
        has_more: false,
    };
    b.apply(&mut bc, &next).unwrap();
    assert!(bc.words.is_empty());
    // Reinstalling a device and replaying all events still ends at the deletion.
    let mut fresh = Replica::default();
    let mut empty = Collection::default();
    let mut all = both;
    all.events.extend(next.events);
    all.next_cursor = 3;
    fresh.apply(&mut empty, &all).unwrap();
    assert!(empty.words.is_empty());
    assert!(a.acknowledge(&["unknown-id".into()]).is_err());
    a.acknowledge(&[ae.id]).unwrap();
}

#[test]
fn concurrent_reviews_are_unioned_and_scheduled_in_the_same_order() {
    let mut a = Replica::default();
    let mut b = Replica::default();
    let mut initial = Collection::default();
    initial.save(word("note"), None);
    let save = a
        .enqueue(Change::Save {
            word: word("note"),
            snapshot: None,
            source: None,
        })
        .unwrap();
    let first = review(&initial.cards[0], Rating::Good, 200, "rating-a").unwrap();
    let second = review(&initial.cards[0], Rating::Hard, 300, "rating-b").unwrap();
    let ra = a
        .enqueue(Change::Review {
            event: Box::new(first),
        })
        .unwrap();
    let rb = b
        .enqueue(Change::Review {
            event: Box::new(second),
        })
        .unwrap();
    let mut left = initial.clone();
    let mut right = initial;
    a.apply(&mut left, &page(&[save.clone(), ra.clone(), rb.clone()]))
        .unwrap();
    b.apply(&mut right, &page(&[rb, save, ra])).unwrap();
    assert_eq!(left.cards, right.cards);
    assert_eq!(left.cards[0].repetitions, 2);
}

#[test]
fn failed_pull_does_not_advance_cursor_or_partially_apply() {
    let mut device = Replica::default();
    let mut collection = Collection::default();
    let valid = device
        .enqueue(Change::Save {
            word: word("note"),
            snapshot: None,
            source: None,
        })
        .unwrap();
    let mut receiver = Replica::default();
    let mut bad = valid.clone();
    bad.id = "bad-id".into();
    assert!(
        receiver
            .apply(&mut collection, &page(&[valid, bad]))
            .is_err()
    );
    assert_eq!(receiver.cursor, 0);
    assert!(collection.words.is_empty());
}

#[test]
fn independently_saved_meanings_keep_the_earliest_creation_time_across_devices() {
    let mut early = word("early device");
    early.created_at = 100;
    early.updated_at = 200;
    let mut late = word("later device");
    late.created_at = 300;
    late.updated_at = 400;
    let mut a = Replica::default();
    let mut b = Replica::default();
    // Higher Lamport version can win even with an older wall clock.
    a.clock = 5;
    let ae = a
        .enqueue(Change::Save {
            word: early.clone(),
            snapshot: None,
            source: None,
        })
        .unwrap();
    let be = b
        .enqueue(Change::Save {
            word: late.clone(),
            snapshot: None,
            source: None,
        })
        .unwrap();
    let mut ac = Collection::default();
    let mut bc = Collection::default();
    ac.save(early, None);
    bc.save(late, None);
    a.apply(&mut ac, &page(&[ae.clone(), be.clone()])).unwrap();
    b.apply(&mut bc, &page(&[ae, be])).unwrap();
    assert_eq!(ac.words, bc.words);
    assert_eq!(bc.words[0].created_at, 100);
    assert_eq!(bc.words[0].note, "early device");
}

#[test]
fn losing_earlier_creation_survives_reversed_pages_and_tombstones() {
    let mut early = word("earlier");
    let mut late = word("winning later");
    late.created_at = 300;
    late.updated_at = 400;
    let mut sender = Replica::default();
    let old = sender
        .enqueue(Change::Save {
            word: early.clone(),
            snapshot: None,
            source: None,
        })
        .unwrap();
    let winner = sender
        .enqueue(Change::Save {
            word: late.clone(),
            snapshot: None,
            source: None,
        })
        .unwrap();
    for events in [
        vec![old.clone(), winner.clone()],
        vec![winner.clone(), old.clone()],
    ] {
        let mut receiver = Replica::default();
        let mut collection = Collection::default();
        receiver.apply(&mut collection, &page(&events)).unwrap();
        assert_eq!(collection.words[0].created_at, 100);
        assert_eq!(collection.words[0].note, "winning later");
        let removed = sender
            .enqueue(Change::Remove {
                lexeme_id: early.lexeme_id.clone(),
                sense_id: early.sense_id.clone(),
            })
            .unwrap();
        early.created_at = 100;
        let mut later_page = page(&[removed]);
        later_page.events[0].cursor = 3;
        later_page.next_cursor = 3;
        receiver.apply(&mut collection, &later_page).unwrap();
        assert!(collection.words.is_empty());
        assert_eq!(receiver.creation_times.values().copied().next(), Some(100));
    }
}
