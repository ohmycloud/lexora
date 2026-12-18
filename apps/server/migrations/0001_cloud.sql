CREATE TABLE IF NOT EXISTS lexora_users (
    id UUID PRIMARY KEY,
    username VARCHAR(64) NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    created_at BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS lexora_tokens (
    token_hash VARCHAR(64) PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES lexora_users(id) ON DELETE CASCADE,
    expires_at BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS lexora_tokens_user ON lexora_tokens(user_id);
CREATE TABLE IF NOT EXISTS lexora_events (
    sequence BIGSERIAL PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES lexora_users(id) ON DELETE CASCADE,
    event_id UUID NOT NULL,
    payload TEXT NOT NULL,
    UNIQUE(user_id,event_id)
);
CREATE INDEX IF NOT EXISTS lexora_events_cursor ON lexora_events(user_id,sequence);
