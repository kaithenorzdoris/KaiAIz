-- Persistent confirmation actions and account reset support.
CREATE TABLE IF NOT EXISTS pending_actions (
    id TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL,
    kind TEXT NOT NULL,
    nonce_hash TEXT NOT NULL,
    snapshot_hash TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    consumed_at INTEGER,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_pending_actions_user_kind
    ON pending_actions(user_id, kind, expires_at);

CREATE TABLE IF NOT EXISTS reset_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    n INTEGER NOT NULL,
    at_ms INTEGER NOT NULL,
    net_worth_before INTEGER NOT NULL,
    snapshot_json TEXT NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_reset_history_user_n
    ON reset_history(user_id, n);
CREATE INDEX IF NOT EXISTS idx_reset_history_user_at
    ON reset_history(user_id, at_ms);

CREATE TABLE IF NOT EXISTS reset_cooldowns (
    user_id INTEGER PRIMARY KEY,
    available_at INTEGER NOT NULL,
    reset_count INTEGER NOT NULL DEFAULT 0
);

-- Feature tables used by utility and community commands.
CREATE TABLE IF NOT EXISTS reminders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    guild_id INTEGER NOT NULL,
    channel_id INTEGER NOT NULL,
    message TEXT NOT NULL,
    remind_at INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_reminders_due
    ON reminders(status, remind_at);

CREATE TABLE IF NOT EXISTS giveaways (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    guild_id INTEGER NOT NULL,
    channel_id INTEGER NOT NULL,
    host_id INTEGER NOT NULL,
    prize TEXT NOT NULL,
    winner_count INTEGER NOT NULL DEFAULT 1,
    ends_at INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'active',
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS giveaway_entries (
    giveaway_id INTEGER NOT NULL,
    user_id INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY(giveaway_id, user_id)
);

CREATE TABLE IF NOT EXISTS tickets (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    guild_id INTEGER NOT NULL,
    channel_id INTEGER NOT NULL,
    owner_id INTEGER NOT NULL,
    topic TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open',
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS reset_matrix (
    table_name TEXT PRIMARY KEY,
    owner_column TEXT NOT NULL,
    action TEXT NOT NULL
);

INSERT OR IGNORE INTO reset_matrix(table_name, owner_column, action) VALUES
('users','user_id','update'),
('transactions','user_id','keep_insert_reset'),
('reset_history','user_id','keep_insert'),
('pending_actions','user_id','consume_or_keep'),
('reset_cooldowns','user_id','update'),
('user_profiles','user_id','reset_level_xp'),
('love_profiles','user_id','reset_love'),
('afk_status','user_id','delete'),
('user_game_profiles','user_id','delete'),
('user_education','user_id','delete'),
('user_career','user_id','delete'),
('user_pantry','user_id','delete'),
('user_savings','user_id','delete'),
('user_life','user_id','delete'),
('companies','owner_id','liquidate_or_block'),
('shares','user_id','delete'),
('biz_staff','user_id','delete'),
('biz_board','user_id','delete'),
('biz_votes','user_id','delete'),
('biz_preferred','user_id','delete'),
('biz_esop','user_id','delete'),
('ai_session_turns','user_id','delete'),
('ai_user_memories','user_id','delete'),
('ai_memory_maintenance','user_id','delete'),
('ai_memory_usage','user_id','delete'),
('ai_pending_actions','owner_id','delete'),
('ai_plans','owner_id','delete'),
('ai_schedules','owner_id','delete');

INSERT OR IGNORE INTO reset_matrix(table_name, owner_column, action) VALUES
('reminders','user_id','delete'),
('giveaways','host_id','keep_or_delete'),
('giveaway_entries','user_id','delete'),
('tickets','owner_id','delete'),
('jobs','id','keep'),
('audit_log','actor_id','keep_append');

