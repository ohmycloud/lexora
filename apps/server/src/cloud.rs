//! Authenticated PostgreSQL event storage. Tokens are hashed; private payloads are account scoped.
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use lexora_sync::{PullResponse, PushRequest, PushResponse, RemoteEvent};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row, postgres::PgPoolOptions};
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{OnceCell, Semaphore};
use uuid::Uuid;

/// Credentials are deliberately not Debug, logged, or included in error messages.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Credentials {
    pub username: String,
    pub password: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Account {
    pub id: String,
    pub username: String,
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Session {
    pub account: Account,
    pub token: String,
    pub expires_at: u64,
}

#[derive(Debug)]
pub(crate) enum CloudError {
    Unavailable,
    Invalid,
    Unauthorized,
    Conflict,
    RateLimited,
    Internal,
}
impl CloudError {
    pub fn code(&self) -> (&'static str, u16) {
        match self {
            Self::Unavailable => ("cloud_not_configured", 503),
            Self::Invalid => ("invalid_request", 422),
            Self::Unauthorized => ("invalid_credentials", 401),
            Self::Conflict => ("record_conflict", 409),
            Self::RateLimited => ("too_many_attempts", 429),
            Self::Internal => ("cloud_unavailable", 503),
        }
    }
}

pub(crate) struct Cloud {
    url: Option<String>,
    pool: OnceCell<PgPool>,
    hashing: Semaphore,
    attempts: Mutex<HashMap<String, (Instant, u32)>>,
}
impl Cloud {
    pub fn new(url: Option<String>) -> Self {
        Self {
            url,
            pool: OnceCell::new(),
            hashing: Semaphore::new(4),
            attempts: Mutex::new(HashMap::new()),
        }
    }

    async fn pool(&self) -> Result<&PgPool, CloudError> {
        self.pool
            .get_or_try_init(|| async {
                let url = self.url.as_ref().ok_or(CloudError::Unavailable)?;
                let pool = PgPoolOptions::new()
                    .max_connections(8)
                    .acquire_timeout(Duration::from_secs(5))
                    .connect(url)
                    .await
                    .map_err(|_| CloudError::Internal)?;
                // PostgreSQL IF NOT EXISTS alone races when separate server
                // instances create the same table/type in an empty database.
                let mut migration = pool.begin().await.map_err(|_| CloudError::Internal)?;
                sqlx::query("SELECT pg_advisory_xact_lock(780984305541)")
                    .execute(&mut *migration)
                    .await
                    .map_err(|_| CloudError::Internal)?;
                sqlx::raw_sql(include_str!("../migrations/0001_cloud.sql"))
                    .execute(&mut *migration)
                    .await
                    .map_err(|_| CloudError::Internal)?;
                migration.commit().await.map_err(|_| CloudError::Internal)?;
                Ok(pool)
            })
            .await
    }

    pub(crate) fn attempt(&self, key: &str) -> Result<(), CloudError> {
        let mut attempts = self.attempts.lock().expect("auth attempt mutex poisoned");
        if attempts.len() > 10_000 {
            attempts.retain(|_, (time, _)| time.elapsed() < Duration::from_secs(60));
        }
        if attempts.len() > 10_000 {
            return Err(CloudError::RateLimited);
        }
        let item = attempts
            .entry(key.to_owned())
            .or_insert((Instant::now(), 0));
        if item.0.elapsed() >= Duration::from_secs(60) {
            *item = (Instant::now(), 0);
        }
        item.1 += 1;
        if item.1 > 5 {
            Err(CloudError::RateLimited)
        } else {
            Ok(())
        }
    }

    pub async fn register(&self, input: Credentials, peer: &str) -> Result<Session, CloudError> {
        let pool = self.pool().await?;
        self.attempt(&format!("register:{peer}"))?;
        let username = validate(&input)?;
        let _permit = self
            .hashing
            .acquire()
            .await
            .map_err(|_| CloudError::Internal)?;
        let password_hash = tokio::task::spawn_blocking(move || hash(&input.password))
            .await
            .map_err(|_| CloudError::Internal)??;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO lexora_users(id,username,password_hash,created_at) VALUES($1,$2,$3,$4)",
        )
        .bind(id)
        .bind(&username)
        .bind(password_hash)
        .bind(now() as i64)
        .execute(pool)
        .await
        .map_err(|e| {
            if e.as_database_error()
                .is_some_and(|e| e.is_unique_violation())
            {
                CloudError::Conflict
            } else {
                CloudError::Internal
            }
        })?;
        self.issue(Account {
            id: id.to_string(),
            username,
        })
        .await
    }

    pub async fn login(&self, input: Credentials) -> Result<Session, CloudError> {
        let pool = self.pool().await?;
        let username = validate(&input)?;
        self.attempt(&format!("login:{username}"))?;
        let row = sqlx::query("SELECT id,password_hash FROM lexora_users WHERE username=$1")
            .bind(&username)
            .fetch_optional(pool)
            .await
            .map_err(|_| CloudError::Internal)?;
        let _permit = self
            .hashing
            .acquire()
            .await
            .map_err(|_| CloudError::Internal)?;
        let Some(row) = row else {
            tokio::task::spawn_blocking(move || hash(&input.password))
                .await
                .map_err(|_| CloudError::Internal)??;
            return Err(CloudError::Unauthorized);
        };
        let password_hash: String = row.get("password_hash");
        let valid = tokio::task::spawn_blocking(move || {
            let parsed = PasswordHash::new(&password_hash).map_err(|_| CloudError::Internal)?;
            Ok::<_, CloudError>(
                Argon2::default()
                    .verify_password(input.password.as_bytes(), &parsed)
                    .is_ok(),
            )
        })
        .await
        .map_err(|_| CloudError::Internal)??;
        if !valid {
            return Err(CloudError::Unauthorized);
        }
        let id: Uuid = row.get("id");
        self.issue(Account {
            id: id.to_string(),
            username,
        })
        .await
    }

    async fn issue(&self, account: Account) -> Result<Session, CloudError> {
        let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let expires_at = now() + 30 * 86_400_000;
        sqlx::query("INSERT INTO lexora_tokens(token_hash,user_id,expires_at) VALUES($1,$2,$3)")
            .bind(token_hash(&token))
            .bind(Uuid::parse_str(&account.id).map_err(|_| CloudError::Internal)?)
            .bind(expires_at as i64)
            .execute(self.pool().await?)
            .await
            .map_err(|_| CloudError::Internal)?;
        Ok(Session {
            account,
            token,
            expires_at,
        })
    }

    pub async fn authenticate(&self, token: Option<&str>) -> Result<Account, CloudError> {
        let token = token
            .filter(|t| t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or(CloudError::Unauthorized)?;
        let row=sqlx::query("SELECT u.id,u.username FROM lexora_tokens t JOIN lexora_users u ON u.id=t.user_id WHERE t.token_hash=$1 AND t.expires_at>$2").bind(token_hash(token)).bind(now() as i64).fetch_optional(self.pool().await?).await.map_err(|_|CloudError::Internal)?.ok_or(CloudError::Unauthorized)?;
        let id: Uuid = row.get("id");
        Ok(Account {
            id: id.to_string(),
            username: row.get("username"),
        })
    }

    pub async fn logout(&self, token: Option<&str>) -> Result<(), CloudError> {
        self.authenticate(token).await?;
        sqlx::query("DELETE FROM lexora_tokens WHERE token_hash=$1")
            .bind(token_hash(token.ok_or(CloudError::Unauthorized)?))
            .execute(self.pool().await?)
            .await
            .map_err(|_| CloudError::Internal)?;
        Ok(())
    }

    pub async fn push(
        &self,
        account: &Account,
        input: PushRequest,
    ) -> Result<PushResponse, CloudError> {
        if input.events.len() > 100 {
            return Err(CloudError::Invalid);
        }
        for event in &input.events {
            event.validate().map_err(|_| CloudError::Invalid)?;
        }
        let user = Uuid::parse_str(&account.id).map_err(|_| CloudError::Unauthorized)?;
        let mut tx = self
            .pool()
            .await?
            .begin()
            .await
            .map_err(|_| CloudError::Internal)?;
        let mut accepted = Vec::new();
        for event in input.events {
            let id = Uuid::parse_str(&event.id).map_err(|_| CloudError::Invalid)?;
            let payload = serde_json::to_string(&event).map_err(|_| CloudError::Invalid)?;
            let result=sqlx::query("INSERT INTO lexora_events(user_id,event_id,payload) VALUES($1,$2,$3) ON CONFLICT(user_id,event_id) DO NOTHING").bind(user).bind(id).bind(&payload).execute(&mut *tx).await.map_err(|_|CloudError::Internal)?;
            if result.rows_affected() == 0 {
                let old: String = sqlx::query_scalar(
                    "SELECT payload FROM lexora_events WHERE user_id=$1 AND event_id=$2",
                )
                .bind(user)
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|_| CloudError::Internal)?;
                if old != payload {
                    return Err(CloudError::Conflict);
                }
            }
            accepted.push(event.id);
        }
        tx.commit().await.map_err(|_| CloudError::Internal)?;
        Ok(PushResponse { accepted })
    }

    pub async fn delete_account(
        &self,
        token: Option<&str>,
        input: Credentials,
    ) -> Result<(), CloudError> {
        let account = self.authenticate(token).await?;
        self.attempt(&format!("delete:{}", account.id))?;
        if validate(&input)? != account.username {
            return Err(CloudError::Unauthorized);
        }
        let id = Uuid::parse_str(&account.id).map_err(|_| CloudError::Unauthorized)?;
        let encoded: String =
            sqlx::query_scalar("SELECT password_hash FROM lexora_users WHERE id=$1")
                .bind(id)
                .fetch_one(self.pool().await?)
                .await
                .map_err(|_| CloudError::Internal)?;
        let _permit = self
            .hashing
            .acquire()
            .await
            .map_err(|_| CloudError::Internal)?;
        let verified = tokio::task::spawn_blocking(move || {
            PasswordHash::new(&encoded).ok().is_some_and(|hash| {
                Argon2::default()
                    .verify_password(input.password.as_bytes(), &hash)
                    .is_ok()
            })
        })
        .await
        .map_err(|_| CloudError::Internal)?;
        if !verified {
            return Err(CloudError::Unauthorized);
        }
        sqlx::query("DELETE FROM lexora_users WHERE id=$1")
            .bind(id)
            .execute(self.pool().await?)
            .await
            .map_err(|_| CloudError::Internal)?;
        Ok(())
    }
    pub async fn pull(&self, account: &Account, cursor: u64) -> Result<PullResponse, CloudError> {
        let cursor = i64::try_from(cursor).map_err(|_| CloudError::Invalid)?;
        let user = Uuid::parse_str(&account.id).map_err(|_| CloudError::Unauthorized)?;
        let mut rows=sqlx::query("SELECT sequence,payload FROM lexora_events WHERE user_id=$1 AND sequence>$2 ORDER BY sequence LIMIT 101").bind(user).bind(cursor).fetch_all(self.pool().await?).await.map_err(|_|CloudError::Internal)?;
        let mut has_more = rows.len() > 100;
        rows.truncate(100);
        let mut events = Vec::new();
        let mut bytes = 0;
        for row in rows {
            let sequence: i64 = row.get("sequence");
            let payload: String = row.get("payload");
            if bytes + payload.len() > 1_500_000 {
                has_more = true;
                break;
            }
            bytes += payload.len();
            events.push(RemoteEvent {
                cursor: sequence as u64,
                event: serde_json::from_str(&payload).map_err(|_| CloudError::Internal)?,
            });
        }
        let next_cursor = events.last().map(|e| e.cursor).unwrap_or(cursor as u64);
        Ok(PullResponse {
            events,
            next_cursor,
            has_more,
        })
    }
}
fn validate(input: &Credentials) -> Result<String, CloudError> {
    let name = input.username.trim().to_ascii_lowercase();
    if !(3..=64).contains(&name.len())
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_.".contains(&b))
        || !(12..=256).contains(&input.password.len())
    {
        return Err(CloudError::Invalid);
    }
    Ok(name)
}
fn hash(password: &str) -> Result<String, CloudError> {
    Argon2::default()
        .hash_password(
            password.as_bytes(),
            &SaltString::encode_b64(uuid::Uuid::new_v4().as_bytes())
                .map_err(|_| CloudError::Internal)?,
        )
        .map(|h| h.to_string())
        .map_err(|_| CloudError::Internal)
}
fn token_hash(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is after Unix epoch")
        .as_millis() as u64
}
