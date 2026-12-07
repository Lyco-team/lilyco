//! 会员体系与 VPN 邀请裂变分销领域配置（TOML 外部化 + 优雅回退）。

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

const EMBEDDED_CONFIG: &str = include_str!("../config/membership_referral.toml");

/// 分销提现与分享配置（TOML 配置结构）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayoutRule {
    pub min_payout_cents: i64,
    pub points_per_yuan: i64,
    pub share_base_url: String,
}

/// 单个会员等级定义（TOML 配置/DTO 镜像，含中英双语与结构化卡权益字段）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TierSpec {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub name_en: String,
    pub badge: String,
    #[serde(default)]
    pub badge_en: String,
    pub split_label: String,
    #[serde(default)]
    pub split_label_en: String,
    pub commission_bps: i64,
    pub platform_bps: i64,
    pub monthly_price_cny: i64,
    pub recommended_product: String,
    #[serde(default)]
    pub quota_label: String,
    #[serde(default)]
    pub quota_label_en: String,
    #[serde(default)]
    pub devices_label: String,
    #[serde(default)]
    pub devices_label_en: String,
    #[serde(default)]
    pub ip_type_label: String,
    #[serde(default)]
    pub ip_type_label_en: String,
    pub product_codes: Vec<String>,
    pub highlights: Vec<String>,
    #[serde(default)]
    pub highlights_en: Vec<String>,
}

/// 会员生态福利入口（TOML 配置/DTO 镜像，含中英双语）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerkSpec {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub title_en: String,
    pub subtitle: String,
    #[serde(default)]
    pub subtitle_en: String,
    pub url: String,
    pub min_tier: String,
    pub badge: String,
    #[serde(default)]
    pub badge_en: String,
    pub external: bool,
}

/// 会员与分销总配置（≤ 4 字段）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MembershipConfig {
    pub payout: PayoutRule,
    pub tiers: Vec<TierSpec>,
    pub perks: Vec<PerkSpec>,
}

static CACHED_CONFIG: OnceLock<MembershipConfig> = OnceLock::new();

pub fn load_config() -> &'static MembershipConfig {
    CACHED_CONFIG.get_or_init(load_config_uncached)
}

pub fn load_config_uncached() -> MembershipConfig {
    if let Ok(path) = std::env::var("LAIN_MEMBERSHIP_CONFIG") {
        let trimmed = path.trim();
        if !trimmed.is_empty() {
            if let Ok(raw) = std::fs::read_to_string(trimmed) {
                if let Ok(cfg) = toml::from_str::<MembershipConfig>(&raw) {
                    return cfg;
                }
            }
        }
    }
    toml::from_str::<MembershipConfig>(EMBEDDED_CONFIG).unwrap_or_else(|_| MembershipConfig {
        payout: PayoutRule {
            min_payout_cents: 1000,
            points_per_yuan: 10,
            share_base_url: "https://dev.lain42.top".to_string(),
        },
        tiers: Vec::new(),
        perks: Vec::new(),
    })
}

/// 根据商品编码匹配会员等级与分成比例（优先精准匹配，其次按前缀回退）。
pub fn tier_for_product<'a>(cfg: &'a MembershipConfig, product_code: &str) -> Option<&'a TierSpec> {
    let code = product_code.trim().to_ascii_lowercase();
    if code.is_empty() {
        return None;
    }
    if let Some(exact) = cfg.tiers.iter().find(|t| {
        t.product_codes
            .iter()
            .any(|p| p.eq_ignore_ascii_case(&code))
    }) {
        return Some(exact);
    }
    if code.starts_with("proxy_pro") || code.starts_with("ultra_") {
        return cfg.tiers.iter().find(|t| t.id == "ultra");
    }
    if code.starts_with("proxy_1m_220g")
        || code.starts_with("proxy_3m")
        || code.starts_with("proxy_1y")
        || code.starts_with("proxy_3y")
        || code.starts_with("pro_")
    {
        return cfg.tiers.iter().find(|t| t.id == "pro");
    }
    if code.starts_with("proxy_") || code.starts_with("vpn_") || code.starts_with("plus_") {
        return cfg.tiers.iter().find(|t| t.id == "plus");
    }
    None
}

/// 精确整数分润计算（基点 10000 = 100%），杜绝浮点误差。
pub fn compute_commission_cents(order_amount_cents: i64, commission_bps: i64) -> i64 {
    if order_amount_cents <= 0 || commission_bps <= 0 {
        return 0;
    }
    (order_amount_cents.saturating_mul(commission_bps)) / 10_000
}

/// 根据用户有效权益商品列表推断当前最高会员等级（ultra > pro > plus > free）。
pub fn resolve_user_tier(cfg: &MembershipConfig, active_products: &[String]) -> String {
    let mut rank = 0u8;
    for prod in active_products {
        let Some(tier) = tier_for_product(cfg, prod) else {
            continue;
        };
        let next = match tier.id.as_str() {
            "ultra" => 3,
            "pro" => 2,
            "plus" => 1,
            _ => 0,
        };
        if next > rank {
            rank = next;
        }
    }
    match rank {
        3 => "ultra".to_string(),
        2 => "pro".to_string(),
        1 => "plus".to_string(),
        _ => "free".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_toml_has_three_tiers_with_expected_splits() {
        let cfg = load_config_uncached();
        assert_eq!(cfg.tiers.len(), 3);
        let plus = tier_for_product(&cfg, "proxy_1m").expect("plus tier");
        let pro = tier_for_product(&cfg, "proxy_1m_220g").expect("pro tier");
        let ultra = tier_for_product(&cfg, "proxy_pro_1m").expect("ultra tier");
        assert_eq!(plus.id, "plus");
        assert_eq!(plus.commission_bps, 1000);
        assert_eq!(pro.id, "pro");
        assert_eq!(pro.commission_bps, 2000);
        assert_eq!(ultra.id, "ultra");
        assert_eq!(ultra.commission_bps, 4000);
    }

    #[test]
    fn commission_math_is_exact_integer_cents() {
        assert_eq!(compute_commission_cents(1500, 1000), 150);
        assert_eq!(compute_commission_cents(3000, 2000), 600);
        assert_eq!(compute_commission_cents(12000, 4000), 4800);
        assert_eq!(compute_commission_cents(0, 4000), 0);
        assert_eq!(compute_commission_cents(-100, 4000), 0);
    }

    #[test]
    fn resolves_highest_membership_tier() {
        let cfg = load_config_uncached();
        assert_eq!(resolve_user_tier(&cfg, &[]), "free");
        assert_eq!(resolve_user_tier(&cfg, &["proxy_1m".into()]), "plus");
        assert_eq!(
            resolve_user_tier(&cfg, &["proxy_1m".into(), "proxy_1m_220g".into()]),
            "pro"
        );
        assert_eq!(
            resolve_user_tier(&cfg, &["proxy_1m_220g".into(), "proxy_pro_1m".into()]),
            "ultra"
        );
    }
}
