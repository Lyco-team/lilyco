//! Read-only account projection and revocation ledger for Rapid services.
//!
//! Business tables should reference `(identity.issuer, identity.subject)` as an
//! immutable foreign key and read display metadata from this projection instead
//! of duplicating mutable credentials or billing balances.
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use moka::sync::Cache;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::Identity;

#[derive(Debug, thiserror::Error)]
pub enum StoreSyncError {
    #[error("account sync sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("account sync serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("account sync task failed: {0}")]
    Task(String),
}

/// Projected account state stored locally per `(issuer, subject)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountRecord {
    pub identity: Identity,
    pub synced_at: i64,
    pub revoked_before: i64,
    #[serde(default)]
    pub deleted: bool,
}

#[async_trait]
pub trait AccountStore: Send + Sync {
    async fn upsert(&self, identity: &Identity, synced_at: i64) -> Result<(), StoreSyncError>;
    async fn get(
        &self,
        issuer: &str,
        subject: &str,
    ) -> Result<Option<AccountRecord>, StoreSyncError>;
    async fn revoke(
        &self,
        issuer: &str,
        subject: &str,
        revoked_before: i64,
    ) -> Result<(), StoreSyncError>;
    async fn delete(
        &self,
        issuer: &str,
        subject: &str,
        revoked_before: i64,
    ) -> Result<(), StoreSyncError>;
    async fn revoked_before(&self, issuer: &str, subject: &str) -> Result<i64, StoreSyncError>;

    async fn is_revoked(
        &self,
        issuer: &str,
        subject: &str,
        issued_at: i64,
    ) -> Result<bool, StoreSyncError> {
        let floor = self.revoked_before(issuer, subject).await?;
        Ok(floor > 0 && issued_at <= floor)
    }
}

/// Bounded in-memory account projection store (default when no SQLite path is configured).
pub struct MemoryAccountStore {
    records: Cache<(String, String), AccountRecord>,
}

impl Default for MemoryAccountStore {
    fn default() -> Self {
        Self::new(65_536)
    }
}

impl MemoryAccountStore {
    pub fn new(max_capacity: u64) -> Self {
        Self {
            records: Cache::builder().max_capacity(max_capacity).build(),
        }
    }
}

#[async_trait]
impl AccountStore for MemoryAccountStore {
    async fn upsert(&self, identity: &Identity, synced_at: i64) -> Result<(), StoreSyncError> {
        let key = (identity.issuer.clone(), identity.subject.clone());
        let revoked_before = self
            .records
            .get(&key)
            .map_or(0, |existing| existing.revoked_before);
        let stored = identity.clone();
        self.records.insert(
            key,
            AccountRecord {
                identity: stored,
                synced_at,
                revoked_before,
                deleted: false,
            },
        );
        Ok(())
    }

    async fn get(
        &self,
        issuer: &str,
        subject: &str,
    ) -> Result<Option<AccountRecord>, StoreSyncError> {
        Ok(self
            .records
            .get(&(issuer.to_owned(), subject.to_owned()))
            .filter(|record| !record.deleted))
    }

    async fn revoke(
        &self,
        issuer: &str,
        subject: &str,
        revoked_before: i64,
    ) -> Result<(), StoreSyncError> {
        let key = (issuer.to_owned(), subject.to_owned());
        let mut record = self.records.get(&key).unwrap_or_else(|| AccountRecord {
            identity: Identity::minimal(issuer, subject),
            synced_at: 0,
            revoked_before: 0,
            deleted: false,
        });
        record.revoked_before = record.revoked_before.max(revoked_before);
        self.records.insert(key, record);
        Ok(())
    }

    async fn delete(
        &self,
        issuer: &str,
        subject: &str,
        revoked_before: i64,
    ) -> Result<(), StoreSyncError> {
        let key = (issuer.to_owned(), subject.to_owned());
        let floor = self
            .records
            .get(&key)
            .map_or(0, |existing| existing.revoked_before)
            .max(revoked_before);
        self.records.insert(
            key,
            AccountRecord {
                identity: Identity::minimal(issuer, subject),
                synced_at: 0,
                revoked_before: floor,
                deleted: true,
            },
        );
        Ok(())
    }

    async fn revoked_before(&self, issuer: &str, subject: &str) -> Result<i64, StoreSyncError> {
        Ok(self
            .records
            .get(&(issuer.to_owned(), subject.to_owned()))
            .map_or(0, |record| record.revoked_before))
    }
}

/// Persistent SQLite account projection & revocation store (survives restarts
/// and shares state across workers pointing at the same database).
pub struct SqliteAccountStore {
    conn: Arc<Mutex<Connection>>,
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS rapid_accounts (
    issuer TEXT NOT NULL,
    subject TEXT NOT NULL,
    username TEXT,
    email TEXT,
    name TEXT,
    picture TEXT,
    plan TEXT,
    expire_at INTEGER,
    roles_json TEXT NOT NULL DEFAULT '[]',
    synced_at INTEGER NOT NULL DEFAULT 0,
    revoked_before INTEGER NOT NULL DEFAULT 0,
    deleted INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (issuer, subject)
) WITHOUT ROWID;
"#;

impl SqliteAccountStore {
    pub fn open(path: &Path) -> Result<Self, StoreSyncError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|err| StoreSyncError::Task(format!("create db dir: {err}")))?;
        }
        let conn = Connection::open(path)?;
        configure_connection(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn open_in_memory() -> Result<Self, StoreSyncError> {
        let conn = Connection::open_in_memory()?;
        configure_connection(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    async fn run<T, F>(&self, f: F) -> Result<T, StoreSyncError>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T, StoreSyncError> + Send + 'static,
    {
        let conn = self.conn.clone();
        tokio::task::spawn_blocking(move || {
            let guard = conn
                .lock()
                .map_err(|_| StoreSyncError::Task("sqlite mutex poisoned".into()))?;
            f(&guard)
        })
        .await
        .map_err(|err| StoreSyncError::Task(err.to_string()))?
    }
}

fn configure_connection(conn: &Connection) -> Result<(), StoreSyncError> {
    conn.busy_timeout(Duration::from_millis(5_000))?;
    let _ = conn.pragma_update(None, "journal_mode", "WAL");
    let _ = conn.pragma_update(None, "synchronous", "NORMAL");
    conn.execute_batch(SCHEMA)?;
    Ok(())
}

#[async_trait]
impl AccountStore for SqliteAccountStore {
    async fn upsert(&self, identity: &Identity, synced_at: i64) -> Result<(), StoreSyncError> {
        let identity = identity.clone();
        let roles_json = serde_json::to_string(&identity.roles)?;
        self.run(move |conn| {
            conn.execute(
                "INSERT INTO rapid_accounts
                    (issuer, subject, username, email, name, picture, plan, expire_at, roles_json, synced_at, revoked_before, deleted)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, 0)
                 ON CONFLICT(issuer, subject) DO UPDATE SET
                    username = excluded.username,
                    email = excluded.email,
                    name = excluded.name,
                    picture = excluded.picture,
                    plan = excluded.plan,
                    expire_at = excluded.expire_at,
                    roles_json = excluded.roles_json,
                    synced_at = excluded.synced_at,
                    deleted = 0",
                params![
                    identity.issuer,
                    identity.subject,
                    identity.username,
                    identity.email,
                    identity.name,
                    identity.picture,
                    identity.plan,
                    identity.expire_at,
                    roles_json,
                    synced_at,
                ],
            )?;
            Ok(())
        })
        .await
    }

    async fn get(
        &self,
        issuer: &str,
        subject: &str,
    ) -> Result<Option<AccountRecord>, StoreSyncError> {
        let issuer = issuer.to_owned();
        let subject = subject.to_owned();
        self.run(move |conn| {
            let row = conn
                .query_row(
                    "SELECT issuer, subject, username, email, name, picture, plan, expire_at,
                            roles_json, synced_at, revoked_before, deleted
                     FROM rapid_accounts
                     WHERE issuer = ?1 AND subject = ?2 AND deleted = 0",
                    params![issuer, subject],
                    |row| {
                        let roles_json: String = row.get(8)?;
                        let roles: Vec<String> =
                            serde_json::from_str(&roles_json).unwrap_or_default();
                        let synced_at: i64 = row.get(9)?;
                        let mut identity = Identity {
                            issuer: row.get(0)?,
                            subject: row.get(1)?,
                            username: row.get(2)?,
                            email: row.get(3)?,
                            name: row.get(4)?,
                            picture: row.get(5)?,
                            plan: row.get(6)?,
                            expire_at: row.get(7)?,
                            roles,
                            synced_at: None,
                        };
                        if synced_at > 0 && identity.has_profile() {
                            identity.synced_at = Some(synced_at);
                        }
                        Ok(AccountRecord {
                            identity,
                            synced_at,
                            revoked_before: row.get(10)?,
                            deleted: row.get::<_, i64>(11)? != 0,
                        })
                    },
                )
                .optional()?;
            Ok(row)
        })
        .await
    }

    async fn revoke(
        &self,
        issuer: &str,
        subject: &str,
        revoked_before: i64,
    ) -> Result<(), StoreSyncError> {
        let issuer = issuer.to_owned();
        let subject = subject.to_owned();
        self.run(move |conn| {
            conn.execute(
                "INSERT INTO rapid_accounts (issuer, subject, revoked_before)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(issuer, subject) DO UPDATE SET
                    revoked_before = MAX(rapid_accounts.revoked_before, excluded.revoked_before)",
                params![issuer, subject, revoked_before],
            )?;
            Ok(())
        })
        .await
    }

    async fn delete(
        &self,
        issuer: &str,
        subject: &str,
        revoked_before: i64,
    ) -> Result<(), StoreSyncError> {
        let issuer = issuer.to_owned();
        let subject = subject.to_owned();
        self.run(move |conn| {
            conn.execute(
                "INSERT INTO rapid_accounts (issuer, subject, revoked_before, deleted)
                 VALUES (?1, ?2, ?3, 1)
                 ON CONFLICT(issuer, subject) DO UPDATE SET
                    username = NULL,
                    email = NULL,
                    name = NULL,
                    picture = NULL,
                    plan = NULL,
                    expire_at = NULL,
                    roles_json = '[]',
                    synced_at = 0,
                    deleted = 1,
                    revoked_before = MAX(rapid_accounts.revoked_before, excluded.revoked_before)",
                params![issuer, subject, revoked_before],
            )?;
            Ok(())
        })
        .await
    }

    async fn revoked_before(&self, issuer: &str, subject: &str) -> Result<i64, StoreSyncError> {
        let issuer = issuer.to_owned();
        let subject = subject.to_owned();
        self.run(move |conn| {
            let floor = conn
                .query_row(
                    "SELECT revoked_before FROM rapid_accounts WHERE issuer = ?1 AND subject = ?2",
                    params![issuer, subject],
                    |row| row.get::<_, i64>(0),
                )
                .optional()?
                .unwrap_or(0);
            Ok(floor)
        })
        .await
    }
}
