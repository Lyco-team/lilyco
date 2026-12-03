CREATE TABLE IF NOT EXISTS users (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT NOT NULL UNIQUE,
    portal_user_id INTEGER,
    role TEXT NOT NULL DEFAULT 'user',
    status TEXT NOT NULL DEFAULT 'active',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS user_pools (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    name TEXT NOT NULL DEFAULT 'default',
    status TEXT NOT NULL DEFAULT 'active',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(user_id, name),
    FOREIGN KEY(user_id) REFERENCES users(id)
);

CREATE TABLE IF NOT EXISTS pool_accounts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    pool_id INTEGER NOT NULL,
    provider TEXT NOT NULL,
    label TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active',
    secret_ciphertext BLOB NOT NULL,
    nonce BLOB NOT NULL,
    secret_version INTEGER NOT NULL DEFAULT 1,
    last_checkin_at INTEGER,
    last_error TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    FOREIGN KEY(pool_id) REFERENCES user_pools(id)
);

CREATE INDEX IF NOT EXISTS idx_pool_accounts_pool_id ON pool_accounts(pool_id);
CREATE INDEX IF NOT EXISTS idx_pool_accounts_status ON pool_accounts(status);

CREATE TABLE IF NOT EXISTS checkin_runs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_uuid TEXT NOT NULL UNIQUE,
    pool_id INTEGER NOT NULL,
    triggered_by INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'queued',
    total INTEGER NOT NULL DEFAULT 0,
    succeeded INTEGER NOT NULL DEFAULT 0,
    failed INTEGER NOT NULL DEFAULT 0,
    started_at INTEGER,
    finished_at INTEGER,
    created_at INTEGER NOT NULL,
    FOREIGN KEY(pool_id) REFERENCES user_pools(id),
    FOREIGN KEY(triggered_by) REFERENCES users(id)
);

CREATE TABLE IF NOT EXISTS pool_api_keys (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    pool_id INTEGER NOT NULL,
    name TEXT NOT NULL,
    key_hash TEXT NOT NULL UNIQUE,
    prefix TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active',
    last_used_at INTEGER,
    expires_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    FOREIGN KEY(pool_id) REFERENCES user_pools(id)
);

CREATE TABLE IF NOT EXISTS schedule_configs (
    scope TEXT PRIMARY KEY,
    enabled INTEGER NOT NULL DEFAULT 1,
    cron TEXT NOT NULL DEFAULT '0 */6 * * *',
    timezone TEXT NOT NULL DEFAULT 'Asia/Shanghai',
    max_concurrency INTEGER NOT NULL DEFAULT 2,
    retry_limit INTEGER NOT NULL DEFAULT 3,
    updated_at INTEGER NOT NULL
);

INSERT OR IGNORE INTO schedule_configs(scope, updated_at)
VALUES ('global', strftime('%s', 'now'));
