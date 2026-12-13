//! 邮箱验证码与账号邮箱字段的数据层（注册验证、改绑邮箱、找回密码）。

use super::{as_i64, as_str, DbError, PortalDb};

/// 一条未消费的验证码记录。
pub(crate) struct EmailCodeRow {
    pub id: i64,
    pub code_hash: String,
    pub attempts: i64,
}

impl PortalDb {
    pub async fn init_email_schema(&self) -> Result<(), DbError> {
        self.conn
            .execute(
                "CREATE TABLE IF NOT EXISTS studio_email_codes (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    email TEXT NOT NULL,
                    purpose TEXT NOT NULL,
                    code_hash TEXT NOT NULL,
                    expires_unix INTEGER NOT NULL,
                    consumed INTEGER NOT NULL DEFAULT 0,
                    attempts INTEGER NOT NULL DEFAULT 0,
                    created_unix INTEGER NOT NULL
                )",
                (),
            )
            .await?;
        let _ = self
            .conn
            .execute(
                "ALTER TABLE studio_users ADD COLUMN email_verified INTEGER NOT NULL DEFAULT 0",
                (),
            )
            .await;
        self.conn
            .execute(
                "CREATE INDEX IF NOT EXISTS idx_studio_email_codes ON studio_email_codes (email, purpose, created_unix)",
                (),
            )
            .await?;
        Ok(())
    }

    /// 最近一次发码时间（用于 60s 频控）。
    pub async fn email_last_issued_unix(
        &self,
        email: &str,
        purpose: &str,
    ) -> Result<Option<i64>, DbError> {
        let mut rows = self
            .conn
            .query(
                "SELECT created_unix FROM studio_email_codes
                 WHERE email = ?1 AND purpose = ?2 ORDER BY id DESC LIMIT 1",
                (email, purpose),
            )
            .await?;
        match rows.next().await? {
            Some(r) => Ok(Some(as_i64(r.get_value(0)?)?)),
            None => Ok(None),
        }
    }

    pub async fn email_issue_code(
        &self,
        email: &str,
        purpose: &str,
        code_hash: &str,
        expires_unix: i64,
        now: i64,
    ) -> Result<(), DbError> {
        self.conn
            .execute(
                "INSERT INTO studio_email_codes (email, purpose, code_hash, expires_unix, consumed, attempts, created_unix)
                 VALUES (?1, ?2, ?3, ?4, 0, 0, ?5)",
                (email, purpose, code_hash, expires_unix, now),
            )
            .await?;
        Ok(())
    }

    /// 取该邮箱该用途下最新一条未消费且未过期的验证码。
    pub async fn email_latest_code(
        &self,
        email: &str,
        purpose: &str,
        now: i64,
    ) -> Result<Option<EmailCodeRow>, DbError> {
        let mut rows = self
            .conn
            .query(
                "SELECT id, code_hash, attempts FROM studio_email_codes
                 WHERE email = ?1 AND purpose = ?2 AND consumed = 0 AND expires_unix >= ?3
                 ORDER BY id DESC LIMIT 1",
                (email, purpose, now),
            )
            .await?;
        match rows.next().await? {
            Some(r) => Ok(Some(EmailCodeRow {
                id: as_i64(r.get_value(0)?)?,
                code_hash: as_str(r.get_value(1)?)?,
                attempts: as_i64(r.get_value(2)?)?,
            })),
            None => Ok(None),
        }
    }

    pub async fn email_mark_consumed(&self, id: i64) -> Result<(), DbError> {
        self.conn
            .execute(
                "UPDATE studio_email_codes SET consumed = 1 WHERE id = ?1",
                (id,),
            )
            .await?;
        Ok(())
    }

    pub async fn email_bump_attempts(&self, id: i64) -> Result<(), DbError> {
        self.conn
            .execute(
                "UPDATE studio_email_codes SET attempts = attempts + 1 WHERE id = ?1",
                (id,),
            )
            .await?;
        Ok(())
    }

    /// 账号当前绑定的邮箱与验证状态。
    pub async fn studio_email_of(&self, username: &str) -> Result<Option<(String, bool)>, DbError> {
        let mut rows = self
            .conn
            .query(
                "SELECT email, email_verified FROM studio_users WHERE username = ?1",
                [username.to_ascii_lowercase().as_str()],
            )
            .await?;
        match rows.next().await? {
            Some(r) => Ok(Some((
                as_str(r.get_value(0)?)?,
                as_i64(r.get_value(1)?).unwrap_or(0) != 0,
            ))),
            None => Ok(None),
        }
    }

    pub async fn studio_username_by_email(&self, email: &str) -> Result<Option<String>, DbError> {
        let mut rows = self
            .conn
            .query(
                "SELECT username FROM studio_users WHERE lower(email) = ?1 LIMIT 1",
                [email.to_ascii_lowercase().as_str()],
            )
            .await?;
        match rows.next().await? {
            Some(r) => Ok(Some(as_str(r.get_value(0)?)?)),
            None => Ok(None),
        }
    }

    pub async fn studio_set_email(
        &self,
        username: &str,
        email: &str,
        verified: bool,
    ) -> Result<(), DbError> {
        self.conn
            .execute(
                "UPDATE studio_users SET email = ?1, email_verified = ?2 WHERE username = ?3",
                (
                    email.to_ascii_lowercase().as_str(),
                    if verified { 1i64 } else { 0i64 },
                    username.to_ascii_lowercase().as_str(),
                ),
            )
            .await?;
        Ok(())
    }

    pub async fn studio_set_email_verified(
        &self,
        username: &str,
        verified: bool,
    ) -> Result<(), DbError> {
        self.conn
            .execute(
                "UPDATE studio_users SET email_verified = ?1 WHERE username = ?2",
                (
                    if verified { 1i64 } else { 0i64 },
                    username.to_ascii_lowercase().as_str(),
                ),
            )
            .await?;
        Ok(())
    }

    pub async fn studio_set_password_hash(
        &self,
        username: &str,
        password_hash: &str,
    ) -> Result<(), DbError> {
        self.conn
            .execute(
                "UPDATE studio_users SET password_hash = ?1 WHERE username = ?2",
                (password_hash, username.to_ascii_lowercase().as_str()),
            )
            .await?;
        Ok(())
    }
}
