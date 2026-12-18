//! Portable FSRS scheduling, append-only reviews, and versioned personal backups.
use fsrs::{FSRS, MemoryState};
use lexora_domain::{DictionarySource, Lexeme, SavedWord};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use thiserror::Error;

/// Fixed scheduling model. Its version is stored with every review for reproducibility.
pub const ALGORITHM: &str = "FSRS-7 / fsrs-rs 7.0.0";
/// Milliseconds in a UTC day. Due times are absolute instants, independent of local DST.
pub const DAY_MS: u64 = 86_400_000;

/// A learner's self-assessment after revealing the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rating {
    /// Forgot the answer.
    Again,
    /// Recalled with substantial difficulty.
    Hard,
    /// Recalled correctly.
    Good,
    /// Recalled effortlessly.
    Easy,
}

/// A saved meaning's durable memory state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReviewCard {
    /// Stable lexical identifier.
    pub lexeme_id: String,
    /// Stable meaning identifier.
    pub sense_id: String,
    /// Current memory stability in days.
    pub stability: f32,
    /// Fast memory stability used by FSRS-7.
    pub stability_fast: f32,
    /// Memory difficulty.
    pub difficulty: f32,
    /// Absolute next due time in Unix milliseconds.
    pub due_at: u64,
    /// Last completed review time, absent for new cards.
    pub last_review: Option<u64>,
    /// Total number of completed reviews.
    pub repetitions: u32,
    /// Number of Again ratings.
    pub lapses: u32,
}
impl ReviewCard {
    /// Creates a new card due immediately without pretending it has been reviewed.
    #[must_use]
    pub fn new(lexeme: &str, sense: &str, now: u64) -> Self {
        Self {
            lexeme_id: lexeme.into(),
            sense_id: sense.into(),
            stability: 0.0,
            stability_fast: 0.0,
            difficulty: 0.0,
            due_at: now,
            last_review: None,
            repetitions: 0,
            lapses: 0,
        }
    }
}

/// An immutable review and the exact state transition used at that time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReviewEvent {
    /// Idempotency identifier supplied by the device.
    pub id: String,
    /// Learner's rating.
    pub rating: Rating,
    /// Completion time in Unix milliseconds.
    pub reviewed_at: u64,
    /// Algorithm and library version used for this transition.
    pub algorithm: String,
    /// Desired retention, fixed per event.
    pub retention: f32,
    /// State before the review, allowing audit and recovery.
    pub before: ReviewCard,
    /// State after the review.
    pub after: ReviewCard,
}

/// Validation or scheduler failures, never silently replaced with a new collection.
#[derive(Debug, Error)]
pub enum LearningError {
    /// Backup format or record invariants failed.
    #[error("invalid learning data: {0}")]
    Invalid(String),
    /// The FSRS implementation rejected the supplied state.
    #[error("scheduler failed: {0}")]
    Schedule(String),
    /// A backup could not be decoded.
    #[error("invalid backup json: {0}")]
    Json(#[from] serde_json::Error),
}

/// Schedules a validated transition with official FSRS-7 defaults and 90% desired retention.
///
/// # Errors
/// Rejects non-finite memory, backward clocks, impossible timestamps or an empty event ID.
pub fn review(
    card: &ReviewCard,
    rating: Rating,
    now: u64,
    id: &str,
) -> Result<ReviewEvent, LearningError> {
    validate_card(card)?;
    if id.is_empty() || card.last_review.is_some_and(|last| now < last) || now > i64::MAX as u64 {
        return Err(LearningError::Invalid(
            "invalid event id or review timestamp".into(),
        ));
    }
    let memory = card.last_review.map(|_| MemoryState {
        stability: card.stability,
        stability_fast: card.stability_fast,
        difficulty: card.difficulty,
    });
    let elapsed = card
        .last_review
        .map(|last| (now - last) as f32 / DAY_MS as f32)
        .unwrap_or(0.0);
    let next = FSRS::default()
        .next_states_with_elapsed_days(memory, 0.9, elapsed)
        .map_err(|e| LearningError::Schedule(e.to_string()))?;
    let state = match rating {
        Rating::Again => next.again,
        Rating::Hard => next.hard,
        Rating::Good => next.good,
        Rating::Easy => next.easy,
    };
    let interval = if rating == Rating::Again {
        60_000
    } else {
        (state.interval.round().clamp(1.0, 36500.0) as u64) * DAY_MS
    };
    let after = ReviewCard {
        lexeme_id: card.lexeme_id.clone(),
        sense_id: card.sense_id.clone(),
        stability: state.memory.stability,
        stability_fast: state.memory.stability_fast,
        difficulty: state.memory.difficulty,
        due_at: now
            .checked_add(interval)
            .filter(|v| *v <= i64::MAX as u64)
            .ok_or_else(|| LearningError::Invalid("due time overflow".into()))?,
        last_review: Some(now),
        repetitions: card.repetitions.saturating_add(1),
        lapses: card
            .lapses
            .saturating_add(u32::from(rating == Rating::Again)),
    };
    Ok(ReviewEvent {
        id: id.into(),
        rating,
        reviewed_at: now,
        algorithm: ALGORITHM.into(),
        retention: 0.9,
        before: card.clone(),
        after,
    })
}

/// Checks one persisted card before feeding it back into the scheduler.
///
/// # Errors
/// Rejects invalid identifiers, memory values and timestamp ranges.
pub fn validate_card(card: &ReviewCard) -> Result<(), LearningError> {
    if card.lexeme_id.is_empty()
        || card.sense_id.is_empty()
        || card.due_at > i64::MAX as u64
        || [card.stability, card.stability_fast, card.difficulty]
            .iter()
            .any(|v| !v.is_finite() || *v < 0.0)
        || card.difficulty > 10.0
        || card.last_review.is_some_and(|v| v > i64::MAX as u64)
        || (card.last_review.is_some()
            && (card.stability <= 0.0 || card.stability_fast <= 0.0 || card.difficulty < 1.0))
    {
        return Err(LearningError::Invalid("invalid card state".into()));
    }
    Ok(())
}

/// All personal data in a portable schema, independent of the installed dictionary version.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    /// Displaced concurrent annotations retained in backups for recovery.
    #[serde(default)]
    pub conflicts: Vec<SavedWord>,
    /// License and attribution of the retained dictionary snapshots.
    #[serde(default)]
    pub sources: BTreeMap<String, DictionarySource>,
    /// Saved meanings and original contexts.
    pub words: Vec<SavedWord>,
    /// Original dictionary entries retained for recovery after a source changes.
    pub snapshots: BTreeMap<String, Lexeme>,
    /// Current per-meaning memory states.
    pub cards: Vec<ReviewCard>,
    /// Immutable review history.
    pub reviews: Vec<ReviewEvent>,
}
impl Collection {
    /// Checks the collection completely before restore or remote merge.
    ///
    /// # Errors
    /// Rejects duplicate meanings/review IDs, corrupt card states and invalid foreign keys.
    pub fn validate(&self) -> Result<(), LearningError> {
        for (id, source) in &self.sources {
            if *id != source.id || source.license.is_empty() || source.attribution.is_empty() {
                return Err(LearningError::Invalid(
                    "snapshot attribution is invalid".into(),
                ));
            }
        }
        let mut words = HashSet::new();
        for w in &self.words {
            if w.lexeme_id.is_empty()
                || w.sense_id.is_empty()
                || w.note.len() > 1_000_000
                || w.created_at > w.updated_at
                || w.updated_at > i64::MAX as u64
                || !words.insert((&w.lexeme_id, &w.sense_id))
            {
                return Err(LearningError::Invalid(
                    "invalid or duplicate saved meaning".into(),
                ));
            }
        }
        let mut cards = HashSet::new();
        for card in &self.cards {
            validate_card(card)?;
            if !words.contains(&(&card.lexeme_id, &card.sense_id))
                || !cards.insert((&card.lexeme_id, &card.sense_id))
            {
                return Err(LearningError::Invalid("orphan or duplicate card".into()));
            }
        }
        let mut reviews = HashSet::new();
        for r in &self.reviews {
            validate_card(&r.before)?;
            validate_card(&r.after)?;
            if r.id.is_empty()
                || !reviews.insert(&r.id)
                || r.before.lexeme_id != r.after.lexeme_id
                || r.before.sense_id != r.after.sense_id
                || r.after.last_review != Some(r.reviewed_at)
                || !r.retention.is_finite()
                || !(0.7..=0.99).contains(&r.retention)
            {
                return Err(LearningError::Invalid(
                    "invalid or duplicate review event".into(),
                ));
            }
        }
        for (id, entry) in &self.snapshots {
            if *id != entry.id || entry.senses.is_empty() {
                return Err(LearningError::Invalid("invalid dictionary snapshot".into()));
            }
        }
        Ok(())
    }
    /// Saves one meaning while preserving creation time and its dictionary snapshot.
    pub fn save(&mut self, word: SavedWord, snapshot: Option<Lexeme>) {
        let mut word = word;
        if let Some(old) = self
            .words
            .iter_mut()
            .find(|w| w.lexeme_id == word.lexeme_id && w.sense_id == word.sense_id)
        {
            word.created_at = old.created_at.min(word.created_at);
            *old = word;
        } else {
            self.cards.push(ReviewCard::new(
                &word.lexeme_id,
                &word.sense_id,
                word.created_at,
            ));
            self.words.push(word);
        }
        if let Some(mut snapshot) = snapshot {
            if let Some(old) = self.snapshots.get(&snapshot.id) {
                for sense in &old.senses {
                    if !snapshot.senses.iter().any(|s| s.id == sense.id) {
                        snapshot.senses.push(sense.clone());
                    }
                }
            }
            self.snapshots.insert(snapshot.id.clone(), snapshot);
        }
        self.words.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.sense_id.cmp(&b.sense_id))
        });
    }
    /// Removes a saved meaning and its due card, retaining immutable review history.
    pub fn remove(&mut self, lexeme: &str, sense: &str) {
        self.words
            .retain(|w| w.lexeme_id != lexeme || w.sense_id != sense);
        self.cards
            .retain(|w| w.lexeme_id != lexeme || w.sense_id != sense);
    }
    /// Adds a review once, rejecting stale states and duplicate-but-different event IDs.
    ///
    /// # Errors
    /// Fails if the card was changed since the answer was displayed.
    pub fn apply_review(&mut self, event: ReviewEvent) -> Result<(), LearningError> {
        if let Some(old) = self.reviews.iter().find(|r| r.id == event.id) {
            return if *old == event {
                Ok(())
            } else {
                Err(LearningError::Invalid("review id collision".into()))
            };
        }
        let card = self
            .cards
            .iter_mut()
            .find(|c| c.lexeme_id == event.before.lexeme_id && c.sense_id == event.before.sense_id)
            .ok_or_else(|| LearningError::Invalid("review card is missing".into()))?;
        if *card != event.before {
            return Err(LearningError::Invalid(
                "review state changed; reload the card".into(),
            ));
        }
        *card = event.after.clone();
        self.reviews.push(event);
        Ok(())
    }
}

/// A checksummed, versioned backup. Checksums detect damage; they do not encrypt private notes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Backup {
    /// Application identifier, checked on restore.
    pub format: String,
    /// Backup schema, currently one.
    pub schema_version: u32,
    /// Export time in Unix milliseconds.
    pub exported_at: u64,
    /// SHA-256 of canonical serialized collection data.
    pub sha256: String,
    /// Personal records, snapshots and review history.
    pub collection: Collection,
}
impl Backup {
    /// Creates a validated backup ready to write to a file.
    ///
    /// # Errors
    /// Rejects invalid collections and serialization failures.
    pub fn new(collection: Collection, exported_at: u64) -> Result<Self, LearningError> {
        collection.validate()?;
        let sha256 = format!("{:x}", Sha256::digest(serde_json::to_vec(&collection)?));
        Ok(Self {
            format: "lexora-backup".into(),
            schema_version: 1,
            exported_at,
            sha256,
            collection,
        })
    }
    /// Parses and validates a backup fully before any personal database is modified.
    ///
    /// # Errors
    /// Rejects unknown schemas, checksum mismatches, invalid references and oversized input.
    pub fn from_json(json: &str) -> Result<Self, LearningError> {
        if json.len() > 64 * 1024 * 1024 {
            return Err(LearningError::Invalid("backup exceeds 64 MiB".into()));
        }
        let backup: Self = serde_json::from_str(json)?;
        if backup.format != "lexora-backup" || backup.schema_version != 1 {
            return Err(LearningError::Invalid("unsupported backup format".into()));
        }
        backup.collection.validate()?;
        let digest = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&backup.collection)?)
        );
        if digest != backup.sha256 {
            return Err(LearningError::Invalid("backup checksum mismatch".into()));
        }
        Ok(backup)
    }
}

/// Merges an exported collection without overwriting newer local annotations or losing review logs.
///
/// # Errors
/// Rejects invalid collections and review ID collisions before replacing `local`.
pub fn merge(local: &mut Collection, remote: &Collection) -> Result<(), LearningError> {
    local.validate()?;
    remote.validate()?;
    let mut merged = local.clone();
    for (id, source) in &remote.sources {
        merged
            .sources
            .entry(id.clone())
            .or_insert_with(|| source.clone());
    }
    for word in &remote.words {
        match merged
            .words
            .iter_mut()
            .find(|w| w.lexeme_id == word.lexeme_id && w.sense_id == word.sense_id)
        {
            Some(old) if old.updated_at < word.updated_at => *old = word.clone(),
            None => merged.words.push(word.clone()),
            _ => {}
        }
    }
    for (id, entry) in &remote.snapshots {
        if let Some(old) = merged.snapshots.get_mut(id) {
            for sense in &entry.senses {
                if !old.senses.iter().any(|s| s.id == sense.id) {
                    old.senses.push(sense.clone());
                }
            }
        } else {
            merged.snapshots.insert(id.clone(), entry.clone());
        }
    }
    for card in &remote.cards {
        match merged
            .cards
            .iter_mut()
            .find(|c| c.lexeme_id == card.lexeme_id && c.sense_id == card.sense_id)
        {
            Some(old) if old.last_review < card.last_review => *old = card.clone(),
            None => merged.cards.push(card.clone()),
            _ => {}
        }
    }
    for event in &remote.reviews {
        match merged.reviews.iter().find(|r| r.id == event.id) {
            Some(old) if old != event => {
                return Err(LearningError::Invalid("review id collision".into()));
            }
            None => merged.reviews.push(event.clone()),
            _ => {}
        }
    }
    for word in &remote.conflicts {
        if !merged.conflicts.contains(word) {
            merged.conflicts.push(word.clone());
        }
    }
    merged.words.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| a.sense_id.cmp(&b.sense_id))
    });
    merged.validate()?;
    *local = merged;
    Ok(())
}
