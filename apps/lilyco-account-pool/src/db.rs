use std::path::Path;
use std::sync::{Arc, Mutex};

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::error::{ApiError, Result};

const MIGRATION_SQL: &str = include_str!("../migrations/0001_init.sql");

#[derive(Clone)]
pub struct PoolDb {
    conn: Arc<Mutex<Connection>>,
}

impl PoolDb {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(MIGRATION_SQL)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn health(&self) -> Result<DbHealth> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let users: i64 = conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))?;
        let pools: i64 = conn.query_row("SELECT COUNT(*) FROM user_pools", [], |r| r.get(0))?;
        let accounts: i64 =
            conn.query_row("SELECT COUNT(*) FROM pool_accounts", [], |r| r.get(0))?;
        Ok(DbHealth {
            users,
            pools,
            accounts,
        })
    }

    pub fn ensure_user_and_pool(&self, username: &str) -> Result<(User, Pool)> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let now = now_unix();
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO users(username, created_at, updated_at) VALUES (?1, ?2, ?2)",
            params![username, now],
        )?;
        let user_id: i64 = tx.query_row(
            "SELECT id FROM users WHERE username = ?1",
            params![username],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO user_pools(user_id, name, created_at, updated_at) VALUES (?1, 'default', ?2, ?2)",
            params![user_id, now],
        )?;
        let pool_id: i64 = tx.query_row(
            "SELECT id FROM user_pools WHERE user_id = ?1 AND name = 'default'",
            params![user_id],
            |r| r.get(0),
        )?;
        tx.commit()?;
        Ok((
            User {
                id: user_id,
                username: username.to_string(),
            },
            Pool {
                id: pool_id,
                name: "default".into(),
            },
        ))
    }

    pub fn get_user_by_username(&self, username: &str) -> Result<Option<User>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        Ok(conn
            .query_row(
                "SELECT id, username FROM users WHERE username = ?1",
                params![username],
                map_user,
            )
            .optional()?)
    }

    pub fn get_default_pool(&self, user_id: i64) -> Result<Option<Pool>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        Ok(conn
            .query_row(
                "SELECT id, name FROM user_pools WHERE user_id = ?1 AND name = 'default'",
                params![user_id],
                map_pool,
            )
            .optional()?)
    }

    pub fn list_accounts(
        &self,
        pool_id: i64,
        status: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<Account>, i64)> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let (count_sql, sql) = if status.is_some() && status != Some("all") {
            (
                "SELECT COUNT(*) FROM pool_accounts WHERE pool_id = ?1 AND status = ?2".to_string(),
                "SELECT id, pool_id, provider, label, status, secret_version, last_checkin_at, last_error, created_at, updated_at \
                 FROM pool_accounts WHERE pool_id = ?1 AND status = ?2 ORDER BY id DESC LIMIT ?3 OFFSET ?4"
                    .to_string(),
            )
        } else {
            (
                "SELECT COUNT(*) FROM pool_accounts WHERE pool_id = ?1".to_string(),
                "SELECT id, pool_id, provider, label, status, secret_version, last_checkin_at, last_error, created_at, updated_at \
                 FROM pool_accounts WHERE pool_id = ?1 ORDER BY id DESC LIMIT ?2 OFFSET ?3"
                    .to_string(),
            )
        };
        let total: i64 = if status.is_some() && status != Some("all") {
            conn.query_row(&count_sql, params![pool_id, status.unwrap_or("")], |r| {
                r.get(0)
            })?
        } else {
            conn.query_row(&count_sql, params![pool_id], |r| r.get(0))?
        };
        let mut stmt = conn.prepare(&sql)?;
        let rows = if status.is_some() && status != Some("all") {
            stmt.query_map(
                params![pool_id, status.unwrap_or(""), limit, offset],
                map_account,
            )?
        } else {
            stmt.query_map(params![pool_id, limit, offset], map_account)?
        };
        let items = rows.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok((items, total))
    }

    pub fn get_account(&self, pool_id: i64, account_id: i64) -> Result<Option<AccountWithSecret>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        Ok(conn
            .query_row(
                "SELECT id, pool_id, provider, label, status, secret_ciphertext, nonce, secret_version, \
                 last_checkin_at, last_error, created_at, updated_at \
                 FROM pool_accounts WHERE id = ?1 AND pool_id = ?2",
                params![account_id, pool_id],
                map_account_with_secret,
            )
            .optional()?)
    }

    pub fn create_account(
        &self,
        pool_id: i64,
        provider: &str,
        label: &str,
        ciphertext: &[u8],
        nonce: &[u8],
    ) -> Result<Account> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let now = now_unix();
        conn.execute(
            "INSERT INTO pool_accounts(pool_id, provider, label, status, secret_ciphertext, nonce, secret_version, created_at, updated_at) \
             VALUES (?1, ?2, ?3, 'active', ?4, ?5, 1, ?6, ?6)",
            params![pool_id, provider, label, ciphertext, nonce, now],
        )?;
        let id = conn.last_insert_rowid();
        Ok(Account {
            id,
            pool_id,
            provider: provider.to_string(),
            label: label.to_string(),
            status: "active".into(),
            secret_version: 1,
            last_checkin_at: None,
            last_error: String::new(),
            created_at: now,
            updated_at: now,
        })
    }

    pub fn update_account(
        &self,
        pool_id: i64,
        account_id: i64,
        label: Option<&str>,
        status: Option<&str>,
        ciphertext: Option<&[u8]>,
        nonce: Option<&[u8]>,
    ) -> Result<Option<Account>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let current = conn
            .query_row(
                "SELECT id, pool_id, provider, label, status, secret_version, last_checkin_at, last_error, created_at, updated_at \
                 FROM pool_accounts WHERE id = ?1 AND pool_id = ?2",
                params![account_id, pool_id],
                map_account,
            )
            .optional()?;
        let Some(current) = current else {
            return Ok(None);
        };
        let label = label
            .map(str::to_string)
            .unwrap_or_else(|| current.label.clone());
        let status = status
            .map(str::to_string)
            .unwrap_or_else(|| current.status.clone());
        let now = now_unix();
        if let (Some(cipher), Some(nonce)) = (ciphertext, nonce) {
            conn.execute(
                "UPDATE pool_accounts SET label=?1, status=?2, secret_ciphertext=?3, nonce=?4, secret_version=secret_version+1, updated_at=?5 \
                 WHERE id=?6 AND pool_id=?7",
                params![label, status, cipher, nonce, now, account_id, pool_id],
            )?;
        } else {
            conn.execute(
                "UPDATE pool_accounts SET label=?1, status=?2, updated_at=?3 WHERE id=?4 AND pool_id=?5",
                params![label, status, now, account_id, pool_id],
            )?;
        }
        let mut next = current;
        next.label = label;
        next.status = status;
        if ciphertext.is_some() {
            next.secret_version += 1;
        }
        next.updated_at = now;
        Ok(Some(next))
    }

    pub fn delete_account(&self, pool_id: i64, account_id: i64) -> Result<bool> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let changed = conn.execute(
            "DELETE FROM pool_accounts WHERE id=?1 AND pool_id=?2",
            params![account_id, pool_id],
        )?;
        Ok(changed > 0)
    }

    pub fn list_checkin_runs(&self, pool_id: i64, limit: i64) -> Result<Vec<CheckinRun>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let mut stmt = conn.prepare(
            "SELECT id, run_uuid, pool_id, status, total, succeeded, failed, started_at, finished_at, created_at \
             FROM checkin_runs WHERE pool_id=?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![pool_id, limit], map_checkin_run)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn user_id_for_pool(&self, pool_id: i64) -> Result<i64> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let user_id: i64 = conn.query_row(
            "SELECT user_id FROM user_pools WHERE id=?1",
            params![pool_id],
            |r| r.get(0),
        )?;
        Ok(user_id)
    }

    pub fn mark_account_checkin(
        &self,
        pool_id: i64,
        account_id: i64,
        status: &str,
        error: &str,
    ) -> Result<bool> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let now = now_unix();
        let changed = conn.execute(
            "UPDATE pool_accounts SET last_checkin_at=?1, last_error=?2, status=?3, updated_at=?1 \
             WHERE id=?4 AND pool_id=?5",
            params![now, error, status, account_id, pool_id],
        )?;
        Ok(changed > 0)
    }

    pub fn list_active_accounts(&self) -> Result<Vec<AccountWithSecret>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let mut stmt = conn.prepare(
            "SELECT id, pool_id, provider, label, status, secret_ciphertext, nonce, secret_version, \
             last_checkin_at, last_error, created_at, updated_at \
             FROM pool_accounts WHERE status='active' ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], map_account_with_secret)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn create_run(&self, pool_id: i64, user_id: i64, total: usize) -> Result<i64> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let now = now_unix();
        let uuid = format!("run-{}-{:04x}", now, rand_suffix());
        conn.execute(
            "INSERT INTO checkin_runs(run_uuid, pool_id, triggered_by, status, total, started_at, created_at) \
             VALUES (?1, ?2, ?3, 'running', ?4, ?5, ?5)",
            params![uuid, pool_id, user_id, total as i64, now],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn finish_run(&self, run_id: i64, succeeded: usize, failed: usize) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let now = now_unix();
        let status = if failed == 0 { "completed" } else { "failed" };
        conn.execute(
            "UPDATE checkin_runs SET status=?1, succeeded=?2, failed=?3, finished_at=?4 WHERE id=?5",
            params![status, succeeded as i64, failed as i64, now, run_id],
        )?;
        Ok(())
    }

    pub fn resolve_api_key_pool(&self, token: &str, auth_secret: &str) -> Result<i64> {
        let (_prefix, hash) = crate::crypto::hash_api_key(token, auth_secret)?;
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let found: Option<i64> = conn
            .query_row(
                "SELECT pool_id FROM pool_api_keys WHERE key_hash=?1 AND status='active' AND (expires_at IS NULL OR expires_at > ?2)",
                params![hash, now_unix()],
                |r| r.get(0),
            )
            .optional()?;
        found.ok_or_else(|| ApiError::unauthorized("API Key 无效、已撤销或已过期"))
    }

    pub fn list_api_keys(&self, pool_id: i64) -> Result<Vec<ApiKey>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let mut stmt = conn.prepare(
            "SELECT id, pool_id, name, key_hash, prefix, status, last_used_at, expires_at, created_at, updated_at \
             FROM pool_api_keys WHERE pool_id=?1 ORDER BY id DESC",
        )?;
        let rows = stmt.query_map(params![pool_id], map_api_key)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn create_api_key(
        &self,
        pool_id: i64,
        name: &str,
        hash: &str,
        prefix: &str,
    ) -> Result<ApiKey> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let now = now_unix();
        conn.execute(
            "INSERT INTO pool_api_keys(pool_id, name, key_hash, prefix, status, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, 'active', ?5, ?5)",
            params![pool_id, name, hash, prefix, now],
        )?;
        Ok(ApiKey {
            id: conn.last_insert_rowid(),
            pool_id,
            name: name.to_string(),
            key_hash: hash.to_string(),
            prefix: prefix.to_string(),
            status: "active".into(),
            last_used_at: None,
            expires_at: None,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn revoke_api_key(&self, pool_id: i64, id: i64) -> Result<bool> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let changed = conn.execute(
            "UPDATE pool_api_keys SET status='revoked', updated_at=?1 WHERE id=?2 AND pool_id=?3",
            params![now_unix(), id, pool_id],
        )?;
        Ok(changed > 0)
    }

    pub fn get_schedule_config(&self) -> Result<ScheduleConfig> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        Ok(conn.query_row(
            "SELECT scope, enabled, cron, timezone, max_concurrency, retry_limit, updated_at \
             FROM schedule_configs WHERE scope='global'",
            [],
            map_schedule,
        )?)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_schedule_config(
        &self,
        enabled: bool,
        cron: &str,
        timezone: &str,
        max_concurrency: i64,
        retry_limit: i64,
    ) -> Result<ScheduleConfig> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ApiError::internal("db lock poisoned"))?;
        let now = now_unix();
        conn.execute(
            "UPDATE schedule_configs SET enabled=?1, cron=?2, timezone=?3, max_concurrency=?4, retry_limit=?5, updated_at=?6 WHERE scope='global'",
            params![enabled as i64, cron, timezone, max_concurrency, retry_limit, now],
        )?;
        Ok(conn.query_row(
            "SELECT scope, enabled, cron, timezone, max_concurrency, retry_limit, updated_at \
             FROM schedule_configs WHERE scope='global'",
            [],
            map_schedule,
        )?)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DbHealth {
    pub users: i64,
    pub pools: i64,
    pub accounts: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct User {
    pub id: i64,
    pub username: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Pool {
    pub id: i64,
    pub name: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Account {
    pub id: i64,
    pub pool_id: i64,
    pub provider: String,
    pub label: String,
    pub status: String,
    pub secret_version: i64,
    pub last_checkin_at: Option<i64>,
    pub last_error: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug)]
pub struct AccountWithSecret {
    pub account: Account,
    pub secret_ciphertext: Vec<u8>,
    pub nonce: Vec<u8>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckinRun {
    pub id: i64,
    pub run_uuid: String,
    pub pool_id: i64,
    pub status: String,
    pub total: i64,
    pub succeeded: i64,
    pub failed: i64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ApiKey {
    pub id: i64,
    pub pool_id: i64,
    pub name: String,
    pub key_hash: String,
    pub prefix: String,
    pub status: String,
    pub last_used_at: Option<i64>,
    pub expires_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ScheduleConfig {
    pub scope: String,
    pub enabled: bool,
    pub cron: String,
    pub timezone: String,
    pub max_concurrency: i64,
    pub retry_limit: i64,
    pub updated_at: i64,
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn rand_suffix() -> u16 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    nanos as u16
}

fn map_user(row: &Row<'_>) -> rusqlite::Result<User> {
    Ok(User {
        id: row.get(0)?,
        username: row.get(1)?,
    })
}

fn map_pool(row: &Row<'_>) -> rusqlite::Result<Pool> {
    Ok(Pool {
        id: row.get(0)?,
        name: row.get(1)?,
    })
}

fn map_account(row: &Row<'_>) -> rusqlite::Result<Account> {
    Ok(Account {
        id: row.get(0)?,
        pool_id: row.get(1)?,
        provider: row.get(2)?,
        label: row.get(3)?,
        status: row.get(4)?,
        secret_version: row.get(5)?,
        last_checkin_at: row.get(6)?,
        last_error: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

fn map_account_with_secret(row: &Row<'_>) -> rusqlite::Result<AccountWithSecret> {
    let account = Account {
        id: row.get(0)?,
        pool_id: row.get(1)?,
        provider: row.get(2)?,
        label: row.get(3)?,
        status: row.get(4)?,
        secret_version: row.get(7)?,
        last_checkin_at: row.get(8)?,
        last_error: row.get(9)?,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
    };
    Ok(AccountWithSecret {
        account,
        secret_ciphertext: row.get(5)?,
        nonce: row.get(6)?,
    })
}

fn map_schedule(row: &Row<'_>) -> rusqlite::Result<ScheduleConfig> {
    let enabled: i64 = row.get(1)?;
    Ok(ScheduleConfig {
        scope: row.get(0)?,
        enabled: enabled != 0,
        cron: row.get(2)?,
        timezone: row.get(3)?,
        max_concurrency: row.get(4)?,
        retry_limit: row.get(5)?,
        updated_at: row.get(6)?,
    })
}

fn map_checkin_run(row: &Row<'_>) -> rusqlite::Result<CheckinRun> {
    Ok(CheckinRun {
        id: row.get(0)?,
        run_uuid: row.get(1)?,
        pool_id: row.get(2)?,
        status: row.get(3)?,
        total: row.get(4)?,
        succeeded: row.get(5)?,
        failed: row.get(6)?,
        started_at: row.get(7)?,
        finished_at: row.get(8)?,
        created_at: row.get(9)?,
    })
}

fn map_api_key(row: &Row<'_>) -> rusqlite::Result<ApiKey> {
    Ok(ApiKey {
        id: row.get(0)?,
        pool_id: row.get(1)?,
        name: row.get(2)?,
        key_hash: row.get(3)?,
        prefix: row.get(4)?,
        status: row.get(5)?,
        last_used_at: row.get(6)?,
        expires_at: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

// Trait import isolated here to keep top of file small.
use serde::Serialize;
