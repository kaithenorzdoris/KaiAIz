CREATE TABLE IF NOT EXISTS cooldowns (
    scope TEXT PRIMARY KEY,
    expires_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_cooldowns_expiry
    ON cooldowns(expires_at);
