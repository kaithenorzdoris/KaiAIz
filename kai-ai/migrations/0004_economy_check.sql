-- Rebuild users to guarantee both wallet and bank are non-negative.
BEGIN;

CREATE TABLE IF NOT EXISTS users_v4 (
    user_id INTEGER PRIMARY KEY,
    balance INTEGER NOT NULL DEFAULT 0 CHECK (balance >= 0),
    bank INTEGER NOT NULL DEFAULT 0 CHECK (bank >= 0)
);

INSERT OR REPLACE INTO users_v4(user_id, balance, bank)
SELECT user_id,
       CASE WHEN balance < 0 THEN 0 ELSE balance END,
       CASE WHEN bank < 0 THEN 0 ELSE bank END
FROM users;

DROP TABLE users;
ALTER TABLE users_v4 RENAME TO users;

COMMIT;
