//! 邀请裂变与 VPN 会员分销数据层（幂等分润账本 + 防自推/防循环 + 提现/转积分原子扣减）。

use serde::{Deserialize, Serialize};
use turso::Value;

use crate::membership::{compute_commission_cents, load_config, resolve_user_tier, tier_for_product};

use super::{DbError, PortalDb};

/// 用户分销档案（DTO 镜像，对应 referral_profiles 表）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferralProfile {
    pub user_id: i64,
    pub invite_code: String,
    pub referrer_user_id: Option<i64>,
    pub commission_balance_cents: i64,
    pub total_earned_cents: i64,
    pub total_withdrawn_cents: i64,
    pub created_unix: i64,
}

/// 单笔分销返佣明细（DTO 镜像，对应 referral_commissions 表）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferralCommission {
    pub id: i64,
    pub order_no: String,
    pub referrer_user_id: i64,
    pub buyer_user_id: i64,
    pub buyer_username: String,
    pub product_code: String,
    pub membership_tier: String,
    pub order_amount_cents: i64,
    pub commission_bps: i64,
    pub commission_cents: i64,
    pub status: String,
    pub created_unix: i64,
}

/// 分销提现/转积分申请记录（DTO 镜像，对应 referral_payouts 表）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferralPayout {
    pub id: i64,
    pub user_id: i64,
    pub username: String,
    pub amount_cents: i64,
    pub payout_method: String,
    pub payout_account: String,
    pub status: String,
    pub admin_note: String,
    pub created_unix: i64,
    pub updated_unix: i64,
}

/// 邀请下级简要信息（≤ 4 字段）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvitedUserSummary {
    pub username: String,
    pub joined_unix: i64,
    pub orders_count: i64,
    pub commission_cents: i64,
}

/// 分润结算入参（≤ 4 字段封装）。
#[derive(Debug, Clone)]
pub struct CommissionInput {
    pub order_no: String,
    pub buyer_user_id: i64,
    pub product_code: String,
    pub paid_amount_cents: i64,
}

/// 提现/转积分入参（≤ 4 字段封装）。
#[derive(Debug, Clone)]
pub struct PayoutInput {
    pub user_id: i64,
    pub amount_cents: i64,
    pub payout_method: String,
    pub payout_account: String,
}

/// 用户分销中心聚合视图（API 响应 DTO）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferralDashboard {
    pub username: String,
    pub membership_tier: String,
    pub active_products: Vec<String>,
    pub profile: ReferralProfile,
    pub share_url: String,
    pub referrer_username: Option<String>,
    pub invited_count: i64,
    pub invited_users: Vec<InvitedUserSummary>,
    pub commissions: Vec<ReferralCommission>,
    pub payouts: Vec<ReferralPayout>,
}

/// 管理后台分销总览（API 响应 DTO）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminReferralOverview {
    pub total_promoters: i64,
    pub total_bound_users: i64,
    pub total_commission_cents: i64,
    pub pending_payout_cents: i64,
    pub recent_commissions: Vec<ReferralCommission>,
    pub payouts: Vec<ReferralPayout>,
}

fn col_i64(row: &turso::Row, idx: usize) -> i64 {
    match row.get_value(idx) {
        Ok(Value::Integer(n)) => n,
        Ok(Value::Real(f)) => f as i64,
        _ => 0,
    }
}

fn col_opt_i64(row: &turso::Row, idx: usize) -> Option<i64> {
    match row.get_value(idx) {
        Ok(Value::Integer(n)) => Some(n),
        _ => None,
    }
}

fn col_str(row: &turso::Row, idx: usize) -> String {
    match row.get_value(idx) {
        Ok(Value::Text(s)) => s,
        _ => String::new(),
    }
}

fn make_invite_code(user_id: i64, username: &str) -> String {
    let prefix: String = username
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(4)
        .collect::<String>()
        .to_ascii_uppercase();
    let tag = if prefix.is_empty() {
        "VIP".to_string()
    } else {
        prefix
    };
    let hash = (user_id as u64)
        .wrapping_mul(2654435761u64)
        .wrapping_add(0x42A1);
    format!("L42{tag}{:04X}", hash & 0xFFFF)
}

impl PortalDb {
    pub(super) async fn init_referral_schema(&self) -> Result<(), DbError> {
        let stmts = [
            "CREATE TABLE IF NOT EXISTS referral_profiles (
                user_id INTEGER PRIMARY KEY,
                invite_code TEXT UNIQUE NOT NULL,
                referrer_user_id INTEGER,
                commission_balance_cents INTEGER NOT NULL DEFAULT 0,
                total_earned_cents INTEGER NOT NULL DEFAULT 0,
                total_withdrawn_cents INTEGER NOT NULL DEFAULT 0,
                created_unix INTEGER NOT NULL DEFAULT 0
            )",
            "CREATE INDEX IF NOT EXISTS idx_referral_profiles_referrer ON referral_profiles(referrer_user_id)",
            "CREATE TABLE IF NOT EXISTS referral_commissions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                order_no TEXT UNIQUE NOT NULL,
                referrer_user_id INTEGER NOT NULL,
                buyer_user_id INTEGER NOT NULL,
                product_code TEXT NOT NULL,
                membership_tier TEXT NOT NULL,
                order_amount_cents INTEGER NOT NULL,
                commission_bps INTEGER NOT NULL,
                commission_cents INTEGER NOT NULL,
                status TEXT NOT NULL DEFAULT 'settled',
                created_unix INTEGER NOT NULL DEFAULT 0
            )",
            "CREATE INDEX IF NOT EXISTS idx_referral_commissions_referrer ON referral_commissions(referrer_user_id, created_unix DESC)",
            "CREATE TABLE IF NOT EXISTS referral_payouts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL,
                amount_cents INTEGER NOT NULL,
                payout_method TEXT NOT NULL,
                payout_account TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'pending',
                admin_note TEXT NOT NULL DEFAULT '',
                created_unix INTEGER NOT NULL DEFAULT 0,
                updated_unix INTEGER NOT NULL DEFAULT 0
            )",
            "CREATE INDEX IF NOT EXISTS idx_referral_payouts_user ON referral_payouts(user_id, created_unix DESC)",
            "CREATE TABLE IF NOT EXISTS email_verification_codes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL,
                email TEXT NOT NULL,
                purpose TEXT NOT NULL,
                code_hash TEXT NOT NULL,
                attempts INTEGER NOT NULL DEFAULT 0,
                created_unix INTEGER NOT NULL DEFAULT 0,
                expires_unix INTEGER NOT NULL DEFAULT 0
            )",
            "CREATE INDEX IF NOT EXISTS idx_email_codes_lookup ON email_verification_codes(user_id, purpose, created_unix DESC)",
        ];
        for sql in stmts {
            self.conn.execute(sql, ()).await?;
        }
        Ok(())
    }

    pub async fn ensure_referral_profile(
        &self,
        user_id: i64,
        username: &str,
    ) -> Result<ReferralProfile, DbError> {
        if let Some(existing) = self.fetch_referral_profile(user_id).await? {
            return Ok(existing);
        }
        let now = lilyco_license::current_unix_secs() as i64;
        let base_code = make_invite_code(user_id, username);
        let code = match self
            .conn
            .execute(
                "INSERT OR IGNORE INTO referral_profiles (user_id, invite_code, created_unix) VALUES (?1, ?2, ?3)",
                (user_id, base_code.as_str(), now),
            )
            .await
        {
            Ok(_) => base_code,
            Err(_) => {
                let fallback = format!("L42U{user_id:06X}");
                self.conn
                    .execute(
                        "INSERT OR IGNORE INTO referral_profiles (user_id, invite_code, created_unix) VALUES (?1, ?2, ?3)",
                        (user_id, fallback.as_str(), now),
                    )
                    .await?;
                fallback
            }
        };
        let _ = code;
        self.fetch_referral_profile(user_id)
            .await?
            .ok_or_else(|| DbError::Decode("创建分销档案失败，请重试".into()))
    }

    async fn fetch_referral_profile(&self, user_id: i64) -> Result<Option<ReferralProfile>, DbError> {
        let mut rows = self
            .conn
            .query(
                "SELECT user_id, invite_code, referrer_user_id, commission_balance_cents, total_earned_cents, total_withdrawn_cents, created_unix
                 FROM referral_profiles WHERE user_id = ?1 LIMIT 1",
                (user_id,),
            )
            .await?;
        let Some(r) = rows.next().await? else {
            return Ok(None);
        };
        Ok(Some(ReferralProfile {
            user_id: col_i64(&r, 0),
            invite_code: col_str(&r, 1),
            referrer_user_id: col_opt_i64(&r, 2),
            commission_balance_cents: col_i64(&r, 3),
            total_earned_cents: col_i64(&r, 4),
            total_withdrawn_cents: col_i64(&r, 5),
            created_unix: col_i64(&r, 6),
        }))
    }

    pub async fn bind_referrer(
        &self,
        user_id: i64,
        username: &str,
        invite_code: &str,
    ) -> Result<String, DbError> {
        let normalized = invite_code.trim().to_ascii_uppercase();
        if normalized.len() < 4 || normalized.len() > 32 {
            return Err(DbError::Decode("邀请码格式不正确".into()));
        }
        let me = self.ensure_referral_profile(user_id, username).await?;
        if me.referrer_user_id.is_some() {
            return Err(DbError::Decode("当前账号已绑定推荐人，不可重复更改".into()));
        }
        let mut rows = self
            .conn
            .query(
                "SELECT rp.user_id, su.username, rp.referrer_user_id
                 FROM referral_profiles rp
                 JOIN studio_users su ON su.id = rp.user_id
                 WHERE UPPER(rp.invite_code) = ?1 LIMIT 1",
                (normalized.as_str(),),
            )
            .await?;
        let Some(ref_row) = rows.next().await? else {
            return Err(DbError::Decode("邀请码不存在，请核对后重试".into()));
        };
        let referrer_id = col_i64(&ref_row, 0);
        let referrer_username = col_str(&ref_row, 1);
        let referrer_parent = col_opt_i64(&ref_row, 2);

        if referrer_id == user_id {
            return Err(DbError::Decode("不能绑定自己的邀请码".into()));
        }
        if referrer_parent == Some(user_id) {
            return Err(DbError::Decode("检测到循环推荐关系，无法绑定".into()));
        }
        self.conn
            .execute(
                "UPDATE referral_profiles SET referrer_user_id = ?1 WHERE user_id = ?2 AND referrer_user_id IS NULL",
                (referrer_id, user_id),
            )
            .await?;
        Ok(referrer_username)
    }

    /// 实付订单结算分销返佣（幂等：同一 order_no 仅结算一次；0 实付不结算）。
    pub async fn settle_referral_commission(
        &self,
        input: CommissionInput,
    ) -> Result<Option<ReferralCommission>, DbError> {
        if input.paid_amount_cents <= 0 || input.order_no.trim().is_empty() {
            return Ok(None);
        }
        let cfg = load_config();
        let Some(tier) = tier_for_product(cfg, &input.product_code) else {
            return Ok(None);
        };
        let Some(buyer_profile) = self.fetch_referral_profile(input.buyer_user_id).await? else {
            return Ok(None);
        };
        let Some(referrer_id) = buyer_profile.referrer_user_id else {
            return Ok(None);
        };
        if referrer_id == input.buyer_user_id {
            return Ok(None);
        }
        let commission_cents = compute_commission_cents(input.paid_amount_cents, tier.commission_bps);
        if commission_cents <= 0 {
            return Ok(None);
        }

        let mut dup = self
            .conn
            .query(
                "SELECT id FROM referral_commissions WHERE order_no = ?1 LIMIT 1",
                (input.order_no.as_str(),),
            )
            .await?;
        if dup.next().await?.is_some() {
            return Ok(None);
        }

        let now = lilyco_license::current_unix_secs() as i64;
        self.conn
            .execute(
                "INSERT INTO referral_commissions
                 (order_no, referrer_user_id, buyer_user_id, product_code, membership_tier, order_amount_cents, commission_bps, commission_cents, status, created_unix)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'settled', ?9)",
                (
                    input.order_no.as_str(),
                    referrer_id,
                    input.buyer_user_id,
                    input.product_code.as_str(),
                    tier.id.as_str(),
                    input.paid_amount_cents,
                    tier.commission_bps,
                    commission_cents,
                    now,
                ),
            )
            .await?;
        self.conn
            .execute(
                "UPDATE referral_profiles
                 SET commission_balance_cents = commission_balance_cents + ?1,
                     total_earned_cents = total_earned_cents + ?1
                 WHERE user_id = ?2",
                (commission_cents, referrer_id),
            )
            .await?;

        let buyer_name = self.lookup_username(input.buyer_user_id).await?;
        Ok(Some(ReferralCommission {
            id: 0,
            order_no: input.order_no,
            referrer_user_id: referrer_id,
            buyer_user_id: input.buyer_user_id,
            buyer_username: buyer_name,
            product_code: input.product_code,
            membership_tier: tier.id.clone(),
            order_amount_cents: input.paid_amount_cents,
            commission_bps: tier.commission_bps,
            commission_cents,
            status: "settled".to_string(),
            created_unix: now,
        }))
    }

    async fn lookup_username(&self, user_id: i64) -> Result<String, DbError> {
        let mut rows = self
            .conn
            .query(
                "SELECT username FROM studio_users WHERE id = ?1 LIMIT 1",
                (user_id,),
            )
            .await?;
        Ok(rows
            .next()
            .await?
            .map(|r| col_str(&r, 0))
            .unwrap_or_default())
    }

    async fn active_products_for_user(&self, username: &str) -> Result<Vec<String>, DbError> {
        let mut rows = self
            .conn
            .query(
                "SELECT product FROM studio_entitlements WHERE username = ?1 AND status = 'active'",
                (username,),
            )
            .await?;
        let mut items = Vec::new();
        while let Some(r) = rows.next().await? {
            let p = col_str(&r, 0);
            if !p.is_empty() {
                items.push(p);
            }
        }
        Ok(items)
    }

    pub async fn referral_dashboard(
        &self,
        user_id: i64,
        username: &str,
    ) -> Result<ReferralDashboard, DbError> {
        let cfg = load_config();
        let profile = self.ensure_referral_profile(user_id, username).await?;
        let active_products = self.active_products_for_user(username).await?;
        let membership_tier = resolve_user_tier(cfg, &active_products);
        let referrer_username = match profile.referrer_user_id {
            Some(rid) => {
                let name = self.lookup_username(rid).await?;
                if name.is_empty() { None } else { Some(name) }
            }
            None => None,
        };

        let mut invited_rows = self
            .conn
            .query(
                "SELECT su.username, rp.created_unix,
                        COUNT(rc.id),
                        COALESCE(SUM(rc.commission_cents), 0)
                 FROM referral_profiles rp
                 JOIN studio_users su ON su.id = rp.user_id
                 LEFT JOIN referral_commissions rc
                   ON rc.buyer_user_id = rp.user_id AND rc.referrer_user_id = ?1
                 WHERE rp.referrer_user_id = ?1
                 GROUP BY rp.user_id, su.username, rp.created_unix
                 ORDER BY rp.created_unix DESC LIMIT 50",
                (user_id,),
            )
            .await?;
        let mut invited_users = Vec::new();
        while let Some(r) = invited_rows.next().await? {
            invited_users.push(InvitedUserSummary {
                username: col_str(&r, 0),
                joined_unix: col_i64(&r, 1),
                orders_count: col_i64(&r, 2),
                commission_cents: col_i64(&r, 3),
            });
        }

        let mut cnt_rows = self
            .conn
            .query(
                "SELECT COUNT(*) FROM referral_profiles WHERE referrer_user_id = ?1",
                (user_id,),
            )
            .await?;
        let invited_count = cnt_rows.next().await?.map(|r| col_i64(&r, 0)).unwrap_or(0);

        let commissions = self.list_user_commissions(user_id, 50).await?;
        let payouts = self.list_user_payouts(user_id, 30).await?;
        let share_base = cfg.payout.share_base_url.trim_end_matches('/');
        let share_url = format!("{share_base}/?ref={}", profile.invite_code);

        Ok(ReferralDashboard {
            username: username.to_string(),
            membership_tier,
            active_products,
            profile,
            share_url,
            referrer_username,
            invited_count,
            invited_users,
            commissions,
            payouts,
        })
    }

    async fn list_user_commissions(
        &self,
        referrer_user_id: i64,
        limit: i64,
    ) -> Result<Vec<ReferralCommission>, DbError> {
        let mut rows = self
            .conn
            .query(
                "SELECT rc.id, rc.order_no, rc.referrer_user_id, rc.buyer_user_id, COALESCE(su.username, ''),
                        rc.product_code, rc.membership_tier, rc.order_amount_cents, rc.commission_bps,
                        rc.commission_cents, rc.status, rc.created_unix
                 FROM referral_commissions rc
                 LEFT JOIN studio_users su ON su.id = rc.buyer_user_id
                 WHERE rc.referrer_user_id = ?1
                 ORDER BY rc.created_unix DESC, rc.id DESC LIMIT ?2",
                (referrer_user_id, limit),
            )
            .await?;
        let mut out = Vec::new();
        while let Some(r) = rows.next().await? {
            out.push(ReferralCommission {
                id: col_i64(&r, 0),
                order_no: col_str(&r, 1),
                referrer_user_id: col_i64(&r, 2),
                buyer_user_id: col_i64(&r, 3),
                buyer_username: col_str(&r, 4),
                product_code: col_str(&r, 5),
                membership_tier: col_str(&r, 6),
                order_amount_cents: col_i64(&r, 7),
                commission_bps: col_i64(&r, 8),
                commission_cents: col_i64(&r, 9),
                status: col_str(&r, 10),
                created_unix: col_i64(&r, 11),
            });
        }
        Ok(out)
    }

    async fn list_user_payouts(
        &self,
        user_id: i64,
        limit: i64,
    ) -> Result<Vec<ReferralPayout>, DbError> {
        let mut rows = self
            .conn
            .query(
                "SELECT rp.id, rp.user_id, COALESCE(su.username, ''), rp.amount_cents,
                        rp.payout_method, rp.payout_account, rp.status, rp.admin_note,
                        rp.created_unix, rp.updated_unix
                 FROM referral_payouts rp
                 LEFT JOIN studio_users su ON su.id = rp.user_id
                 WHERE rp.user_id = ?1
                 ORDER BY rp.created_unix DESC, rp.id DESC LIMIT ?2",
                (user_id, limit),
            )
            .await?;
        let mut out = Vec::new();
        while let Some(r) = rows.next().await? {
            out.push(ReferralPayout {
                id: col_i64(&r, 0),
                user_id: col_i64(&r, 1),
                username: col_str(&r, 2),
                amount_cents: col_i64(&r, 3),
                payout_method: col_str(&r, 4),
                payout_account: col_str(&r, 5),
                status: col_str(&r, 6),
                admin_note: col_str(&r, 7),
                created_unix: col_i64(&r, 8),
                updated_unix: col_i64(&r, 9),
            });
        }
        Ok(out)
    }

    /// 申请提现或秒转实付积分（原子余额校验，杜绝负数透支）。
    pub async fn request_referral_payout(
        &self,
        input: PayoutInput,
    ) -> Result<ReferralPayout, DbError> {
        let cfg = load_config();
        let method = input.payout_method.trim().to_ascii_lowercase();
        if !matches!(method.as_str(), "points" | "alipay" | "usdt" | "bank") {
            return Err(DbError::Decode(
                "提现方式仅支持 points / alipay / usdt / bank".into(),
            ));
        }
        let min_cents = if method == "points" {
            100
        } else {
            cfg.payout.min_payout_cents.max(100)
        };
        if input.amount_cents < min_cents {
            return Err(DbError::Decode(format!(
                "提现金额不足，最低 ¥{:.2}",
                (min_cents as f64) / 100.0
            )));
        }
        let account = input.payout_account.trim().to_string();
        if method != "points" && account.len() < 4 {
            return Err(DbError::Decode("请填写有效的收款账号或钱包地址".into()));
        }
        let username = self.lookup_username(input.user_id).await?;
        let profile = self.ensure_referral_profile(input.user_id, &username).await?;
        if profile.commission_balance_cents < input.amount_cents {
            return Err(DbError::Decode("可提现佣金余额不足".into()));
        }

        let now = lilyco_license::current_unix_secs() as i64;
        self.conn
            .execute(
                "UPDATE referral_profiles
                 SET commission_balance_cents = commission_balance_cents - ?1,
                     total_withdrawn_cents = total_withdrawn_cents + ?1
                 WHERE user_id = ?2 AND commission_balance_cents >= ?1",
                (input.amount_cents, input.user_id),
            )
            .await?;

        let (status, note, final_account) = if method == "points" {
            let points_add = (input.amount_cents * cfg.payout.points_per_yuan) / 100;
            self.conn
                .execute(
                    "UPDATE studio_users SET points_balance = points_balance + ?1 WHERE id = ?2",
                    (points_add, input.user_id),
                )
                .await?;
            (
                "paid".to_string(),
                format!("已自动转入实付积分 +{points_add}"),
                format!("站内实付积分（{username}）"),
            )
        } else {
            ("pending".to_string(), "等待管理员打款".to_string(), account)
        };

        self.conn
            .execute(
                "INSERT INTO referral_payouts
                 (user_id, amount_cents, payout_method, payout_account, status, admin_note, created_unix, updated_unix)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                (
                    input.user_id,
                    input.amount_cents,
                    method.as_str(),
                    final_account.as_str(),
                    status.as_str(),
                    note.as_str(),
                    now,
                ),
            )
            .await?;

        let payouts = self.list_user_payouts(input.user_id, 1).await?;
        payouts
            .into_iter()
            .next()
            .ok_or_else(|| DbError::Decode("创建提现记录失败".into()))
    }

    pub async fn admin_referral_overview(&self) -> Result<AdminReferralOverview, DbError> {
        let mut r1 = self
            .conn
            .query("SELECT COUNT(*) FROM referral_profiles", ())
            .await?;
        let total_promoters = r1.next().await?.map(|r| col_i64(&r, 0)).unwrap_or(0);

        let mut r2 = self
            .conn
            .query(
                "SELECT COUNT(*) FROM referral_profiles WHERE referrer_user_id IS NOT NULL",
                (),
            )
            .await?;
        let total_bound_users = r2.next().await?.map(|r| col_i64(&r, 0)).unwrap_or(0);

        let mut r3 = self
            .conn
            .query(
                "SELECT COALESCE(SUM(commission_cents), 0) FROM referral_commissions WHERE status = 'settled'",
                (),
            )
            .await?;
        let total_commission_cents = r3.next().await?.map(|r| col_i64(&r, 0)).unwrap_or(0);

        let mut r4 = self
            .conn
            .query(
                "SELECT COALESCE(SUM(amount_cents), 0) FROM referral_payouts WHERE status = 'pending'",
                (),
            )
            .await?;
        let pending_payout_cents = r4.next().await?.map(|r| col_i64(&r, 0)).unwrap_or(0);

        let mut c_rows = self
            .conn
            .query(
                "SELECT rc.id, rc.order_no, rc.referrer_user_id, rc.buyer_user_id, COALESCE(su.username, ''),
                        rc.product_code, rc.membership_tier, rc.order_amount_cents, rc.commission_bps,
                        rc.commission_cents, rc.status, rc.created_unix
                 FROM referral_commissions rc
                 LEFT JOIN studio_users su ON su.id = rc.buyer_user_id
                 ORDER BY rc.created_unix DESC, rc.id DESC LIMIT 40",
                (),
            )
            .await?;
        let mut recent_commissions = Vec::new();
        while let Some(r) = c_rows.next().await? {
            recent_commissions.push(ReferralCommission {
                id: col_i64(&r, 0),
                order_no: col_str(&r, 1),
                referrer_user_id: col_i64(&r, 2),
                buyer_user_id: col_i64(&r, 3),
                buyer_username: col_str(&r, 4),
                product_code: col_str(&r, 5),
                membership_tier: col_str(&r, 6),
                order_amount_cents: col_i64(&r, 7),
                commission_bps: col_i64(&r, 8),
                commission_cents: col_i64(&r, 9),
                status: col_str(&r, 10),
                created_unix: col_i64(&r, 11),
            });
        }

        let mut p_rows = self
            .conn
            .query(
                "SELECT rp.id, rp.user_id, COALESCE(su.username, ''), rp.amount_cents,
                        rp.payout_method, rp.payout_account, rp.status, rp.admin_note,
                        rp.created_unix, rp.updated_unix
                 FROM referral_payouts rp
                 LEFT JOIN studio_users su ON su.id = rp.user_id
                 ORDER BY CASE WHEN rp.status = 'pending' THEN 0 ELSE 1 END, rp.created_unix DESC LIMIT 40",
                (),
            )
            .await?;
        let mut payouts = Vec::new();
        while let Some(r) = p_rows.next().await? {
            payouts.push(ReferralPayout {
                id: col_i64(&r, 0),
                user_id: col_i64(&r, 1),
                username: col_str(&r, 2),
                amount_cents: col_i64(&r, 3),
                payout_method: col_str(&r, 4),
                payout_account: col_str(&r, 5),
                status: col_str(&r, 6),
                admin_note: col_str(&r, 7),
                created_unix: col_i64(&r, 8),
                updated_unix: col_i64(&r, 9),
            });
        }

        Ok(AdminReferralOverview {
            total_promoters,
            total_bound_users,
            total_commission_cents,
            pending_payout_cents,
            recent_commissions,
            payouts,
        })
    }

    pub async fn admin_update_payout_status(
        &self,
        payout_id: i64,
        next_status: &str,
        admin_note: &str,
    ) -> Result<ReferralPayout, DbError> {
        let status = next_status.trim().to_ascii_lowercase();
        if !matches!(status.as_str(), "paid" | "rejected") {
            return Err(DbError::Decode("状态仅支持 paid 或 rejected".into()));
        }
        let mut rows = self
            .conn
            .query(
                "SELECT user_id, amount_cents, status FROM referral_payouts WHERE id = ?1 LIMIT 1",
                (payout_id,),
            )
            .await?;
        let Some(r) = rows.next().await? else {
            return Err(DbError::Decode("提现单不存在".into()));
        };
        let user_id = col_i64(&r, 0);
        let amount_cents = col_i64(&r, 1);
        let cur_status = col_str(&r, 2);
        if cur_status != "pending" {
            return Err(DbError::Decode("仅 pending 状态的提现单允许审核".into()));
        }
        let now = lilyco_license::current_unix_secs() as i64;
        self.conn
            .execute(
                "UPDATE referral_payouts SET status = ?1, admin_note = ?2, updated_unix = ?3 WHERE id = ?4",
                (status.as_str(), admin_note.trim(), now, payout_id),
            )
            .await?;
        if status == "rejected" {
            self.conn
                .execute(
                    "UPDATE referral_profiles
                     SET commission_balance_cents = commission_balance_cents + ?1,
                         total_withdrawn_cents = CASE WHEN total_withdrawn_cents >= ?1 THEN total_withdrawn_cents - ?1 ELSE 0 END
                     WHERE user_id = ?2",
                    (amount_cents, user_id),
                )
                .await?;
        }
        let mut out = self
            .conn
            .query(
                "SELECT rp.id, rp.user_id, COALESCE(su.username, ''), rp.amount_cents,
                        rp.payout_method, rp.payout_account, rp.status, rp.admin_note,
                        rp.created_unix, rp.updated_unix
                 FROM referral_payouts rp
                 LEFT JOIN studio_users su ON su.id = rp.user_id
                 WHERE rp.id = ?1 LIMIT 1",
                (payout_id,),
            )
            .await?;
        let row = out
            .next()
            .await?
            .ok_or_else(|| DbError::Decode("读取提现单失败".into()))?;
        Ok(ReferralPayout {
            id: col_i64(&row, 0),
            user_id: col_i64(&row, 1),
            username: col_str(&row, 2),
            amount_cents: col_i64(&row, 3),
            payout_method: col_str(&row, 4),
            payout_account: col_str(&row, 5),
            status: col_str(&row, 6),
            admin_note: col_str(&row, 7),
            created_unix: col_i64(&row, 8),
            updated_unix: col_i64(&row, 9),
        })
    }

    pub async fn store_email_code(
        &self,
        user_id: i64,
        email: &str,
        purpose: &str,
        code_hash: &str,
    ) -> Result<(), DbError> {
        let now = lilyco_license::current_unix_secs() as i64;
        let mut recent = self
            .conn
            .query(
                "SELECT created_unix FROM email_verification_codes
                 WHERE user_id = ?1 AND purpose = ?2
                 ORDER BY created_unix DESC LIMIT 1",
                (user_id, purpose),
            )
            .await?;
        if let Some(r) = recent.next().await? {
            let last = col_i64(&r, 0);
            if now - last < 75 {
                return Err(DbError::Decode("发送过于频繁，请 75 秒后再试".into()));
            }
        }
        self.conn
            .execute(
                "DELETE FROM email_verification_codes WHERE user_id = ?1 AND purpose = ?2",
                (user_id, purpose),
            )
            .await?;
        self.conn
            .execute(
                "INSERT INTO email_verification_codes
                 (user_id, email, purpose, code_hash, attempts, created_unix, expires_unix)
                 VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6)",
                (user_id, email, purpose, code_hash, now, now + 900),
            )
            .await?;
        Ok(())
    }

    pub async fn verify_email_code(
        &self,
        user_id: i64,
        purpose: &str,
        expected_hash: &str,
    ) -> Result<String, DbError> {
        let now = lilyco_license::current_unix_secs() as i64;
        let mut rows = self
            .conn
            .query(
                "SELECT id, email, code_hash, attempts, expires_unix
                 FROM email_verification_codes
                 WHERE user_id = ?1 AND purpose = ?2
                 ORDER BY created_unix DESC LIMIT 1",
                (user_id, purpose),
            )
            .await?;
        let Some(r) = rows.next().await? else {
            return Err(DbError::Decode("验证码无效或已过期".into()));
        };
        let id = col_i64(&r, 0);
        let email = col_str(&r, 1);
        let stored_hash = col_str(&r, 2);
        let attempts = col_i64(&r, 3);
        let expires = col_i64(&r, 4);
        if expires < now || attempts >= 5 {
            return Err(DbError::Decode("验证码已过期或尝试次数过多，请重新获取".into()));
        }
        if stored_hash != expected_hash {
            self.conn
                .execute(
                    "UPDATE email_verification_codes SET attempts = attempts + 1 WHERE id = ?1",
                    (id,),
                )
                .await?;
            return Err(DbError::Decode("验证码错误".into()));
        }
        self.conn
            .execute("DELETE FROM email_verification_codes WHERE id = ?1", (id,))
            .await?;
        Ok(email)
    }

    pub async fn find_user_by_email(
        &self,
        email: &str,
    ) -> Result<Option<super::StudioUser>, DbError> {
        let mut rows = self
            .conn
            .query(
                "SELECT id, username, email, points_balance, bonus_points
                 FROM studio_users WHERE LOWER(email) = LOWER(?1) LIMIT 1",
                (email.trim(),),
            )
            .await?;
        let Some(r) = rows.next().await? else {
            return Ok(None);
        };
        Ok(Some(super::StudioUser {
            id: col_i64(&r, 0),
            username: col_str(&r, 1),
            email: col_str(&r, 2),
            points_balance: col_i64(&r, 3),
            bonus_points: col_i64(&r, 4),
        }))
    }

    pub async fn list_bound_emails(&self, limit: usize) -> Result<Vec<String>, DbError> {
        let mut rows = self
            .conn
            .query(
                "SELECT DISTINCT email FROM studio_users WHERE email != '' AND email LIKE '%@%' LIMIT ?1",
                (limit as i64,),
            )
            .await?;
        let mut out = Vec::new();
        while let Some(r) = rows.next().await? {
            let e = col_str(&r, 0);
            if !e.is_empty() {
                out.push(e);
            }
        }
        Ok(out)
    }
}
