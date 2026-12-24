//! Canonical 4-layer Commerce domain model, deterministic pricing/promotion engine,
//! and declarative TOML batch catalog validator for Lilyco Rapid services.
//!
//! Layers:
//! 1. `ProductSpec` (SPU) — display & categorization
//! 2. `SkuSpec` (SKU) — pricing, time-bounded promo price, stock, and fulfillment recipe
//! 3. `PromotionSpec` — automatic threshold discounts, coupons, and channel attribution codes
//! 4. `FulfillmentRecipe` — typed post-payment fulfillment actions (points, entitlement, VPN, bundle, manual)

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProductCategory {
    Vpn,
    Ai,
    Music,
    Comic,
    Points,
    Bundle,
    Manual,
    #[default]
    General,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShelfStatus {
    Draft,
    #[default]
    Active,
    Archived,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FulfillmentType {
    GrantPoints,
    GrantEntitlement,
    GrantVpn,
    DeliverCode,
    Bundle,
    ManualFulfill,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PromotionKind {
    #[default]
    Coupon,
    AutoPercent,
    AutoFixed,
    ThresholdMinus,
    Channel,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DiscountType {
    #[default]
    Percent,
    FixedCny,
    BonusPoints,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
pub struct ProductSpec {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub category: ProductCategory,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub status: ShelfStatus,
    #[serde(default = "default_sort")]
    pub sort_order: i32,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
pub struct SkuSpec {
    pub sku_code: String,
    pub product_slug: String,
    pub name: String,
    #[serde(default)]
    pub badge: String,
    pub price_cny: f64,
    #[serde(default)]
    pub promo_price_cny: Option<f64>,
    #[serde(default)]
    pub promo_starts_at: Option<i64>,
    #[serde(default)]
    pub promo_ends_at: Option<i64>,
    #[serde(default)]
    pub points_price: Option<u64>,
    #[serde(default)]
    pub stock_limit: Option<u64>,
    pub fulfillment_type: FulfillmentType,
    #[serde(default)]
    pub fulfillment: serde_json::Value,
    #[serde(default)]
    pub status: ShelfStatus,
    #[serde(default = "default_sort")]
    pub sort_order: i32,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
pub struct PromotionSpec {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub code: Option<String>,
    pub name: String,
    #[serde(default)]
    pub kind: PromotionKind,
    #[serde(default)]
    pub discount_type: DiscountType,
    pub discount_value: f64,
    #[serde(default)]
    pub min_amount_cny: f64,
    #[serde(default)]
    pub max_discount_cny: Option<f64>,
    #[serde(default)]
    pub applicable_categories: Vec<ProductCategory>,
    #[serde(default)]
    pub applicable_skus: Vec<String>,
    #[serde(default)]
    pub first_order_only: bool,
    #[serde(default)]
    pub per_user_limit: u32,
    #[serde(default)]
    pub max_uses: u32,
    #[serde(default)]
    pub used_count: u32,
    #[serde(default)]
    pub channel_tag: String,
    #[serde(default)]
    pub starts_at: Option<i64>,
    #[serde(default)]
    pub ends_at: Option<i64>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct CatalogBatch {
    #[serde(default)]
    pub products: Vec<ProductSpec>,
    #[serde(default)]
    pub skus: Vec<SkuSpec>,
    #[serde(default)]
    pub promotions: Vec<PromotionSpec>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct AppliedPromotion {
    pub code: String,
    pub name: String,
    pub discount_cny: f64,
    pub bonus_points: u64,
    pub channel_tag: String,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct QuoteBreakdown {
    pub sku_code: String,
    pub quantity: u32,
    pub list_price_cny: f64,
    pub promo_price_cny: f64,
    pub auto_discount_cny: f64,
    pub coupon_discount_cny: f64,
    pub discount_cny: f64,
    pub final_price_cny: f64,
    pub final_points: u64,
    pub bonus_points: u64,
    pub coupon_code: String,
    pub channel_tag: String,
    pub coupon_error: Option<String>,
    pub applied_promotions: Vec<AppliedPromotion>,
}

#[derive(Clone, Debug)]
pub struct QuoteContext<'a> {
    pub product: &'a ProductSpec,
    pub sku: &'a SkuSpec,
    pub quantity: u32,
    pub promotions: &'a [PromotionSpec],
    pub coupon_code: &'a str,
    pub user_redemptions_by_promo_id: &'a BTreeMap<i64, u32>,
    pub user_prior_order_count: u32,
    pub points_per_cny: u64,
    pub now_unix: i64,
}

fn default_sort() -> i32 {
    100
}

fn default_true() -> bool {
    true
}

fn round_cny(v: f64) -> f64 {
    if !v.is_finite() || v <= 0.0 {
        0.0
    } else {
        (v * 100.0).round() / 100.0
    }
}

pub fn is_window_active(starts_at: Option<i64>, ends_at: Option<i64>, now_unix: i64) -> bool {
    if let Some(start) = starts_at
        && start > 0
        && now_unix < start
    {
        return false;
    }
    if let Some(end) = ends_at
        && end > 0
        && now_unix > end
    {
        return false;
    }
    true
}

pub fn active_unit_price_cny(sku: &SkuSpec, now_unix: i64) -> (f64, f64, bool) {
    let list = round_cny(sku.price_cny);
    if let Some(promo) = sku.promo_price_cny
        && promo >= 0.0
        && promo < list
        && is_window_active(sku.promo_starts_at, sku.promo_ends_at, now_unix)
    {
        return (list, round_cny(promo), true);
    }
    (list, list, false)
}

fn promo_matches(promo: &PromotionSpec, sku: &SkuSpec, category: &ProductCategory) -> bool {
    if !promo.applicable_categories.is_empty() && !promo.applicable_categories.contains(category) {
        return false;
    }
    if !promo.applicable_skus.is_empty()
        && !promo.applicable_skus.iter().any(|s| s == &sku.sku_code)
    {
        return false;
    }
    true
}

fn compute_delta(promo: &PromotionSpec, subtotal: f64) -> (f64, u64) {
    let mut discount = 0.0;
    let mut bonus = 0_u64;
    match promo.discount_type {
        DiscountType::Percent => {
            let pct = promo.discount_value.clamp(0.0, 95.0);
            discount = round_cny(subtotal * pct / 100.0);
        }
        DiscountType::FixedCny => {
            discount = round_cny(promo.discount_value.max(0.0).min(subtotal));
        }
        DiscountType::BonusPoints => {
            bonus = promo.discount_value.max(0.0).round() as u64;
        }
    }
    if let Some(cap) = promo.max_discount_cny
        && cap > 0.0
    {
        discount = round_cny(discount.min(cap));
    }
    (discount, bonus)
}

/// Deterministic pricing pipeline mirroring `lilyco-account-serverless/src/commerce.js`.
pub fn calculate_quote(ctx: &QuoteContext<'_>) -> QuoteBreakdown {
    let qty = ctx.quantity.clamp(1, 99);
    let (unit_list, unit_eff, _) = active_unit_price_cny(ctx.sku, ctx.now_unix);
    let list_price = round_cny(unit_list * f64::from(qty));
    let promo_price = round_cny(unit_eff * f64::from(qty));

    let mut running = promo_price;
    let mut auto_discount = 0.0;
    let mut coupon_discount = 0.0;
    let mut bonus_points = 0_u64;
    let mut applied = Vec::new();

    // 1. Best automatic promotion (no code)
    let mut best_auto: Option<(&PromotionSpec, f64, u64, f64)> = None;
    for p in ctx.promotions {
        let has_code = p.code.as_deref().is_some_and(|c| !c.trim().is_empty());
        if !p.enabled || has_code {
            continue;
        }
        if !is_window_active(p.starts_at, p.ends_at, ctx.now_unix) {
            continue;
        }
        if p.max_uses > 0 && p.used_count >= p.max_uses {
            continue;
        }
        if p.first_order_only && ctx.user_prior_order_count > 0 {
            continue;
        }
        if p.per_user_limit > 0
            && ctx
                .user_redemptions_by_promo_id
                .get(&p.id)
                .copied()
                .unwrap_or(0)
                >= p.per_user_limit
        {
            continue;
        }
        if running < p.min_amount_cny || !promo_matches(p, ctx.sku, &ctx.product.category) {
            continue;
        }
        let (disc, bonus) = compute_delta(p, running);
        let score = disc * (ctx.points_per_cny as f64) + (bonus as f64);
        if score > 0.0 && best_auto.as_ref().is_none_or(|b| score > b.3) {
            best_auto = Some((p, disc, bonus, score));
        }
    }
    if let Some((p, disc, bonus, _)) = best_auto {
        auto_discount = disc;
        bonus_points = bonus_points.saturating_add(bonus);
        running = round_cny(running - disc);
        applied.push(AppliedPromotion {
            code: String::new(),
            name: p.name.clone(),
            discount_cny: disc,
            bonus_points: bonus,
            channel_tag: p.channel_tag.clone(),
        });
    }

    // 2. Explicit coupon / channel code
    let norm_code = ctx.coupon_code.trim().to_ascii_uppercase();
    let mut coupon_error = None;
    let mut matched_code = String::new();
    let mut channel_tag = String::new();
    if !norm_code.is_empty() {
        let found = ctx.promotions.iter().find(|p| {
            p.code
                .as_deref()
                .is_some_and(|c| c.trim().eq_ignore_ascii_case(&norm_code))
        });
        match found {
            None => coupon_error = Some("优惠码不存在或已停用".to_owned()),
            Some(p) if !p.enabled => coupon_error = Some("优惠码不存在或已停用".to_owned()),
            Some(p) if !is_window_active(p.starts_at, p.ends_at, ctx.now_unix) => {
                coupon_error = Some("该优惠码不在有效期内".to_owned());
            }
            Some(p) if p.max_uses > 0 && p.used_count >= p.max_uses => {
                coupon_error = Some("该优惠码已领完".to_owned());
            }
            Some(p) if p.first_order_only && ctx.user_prior_order_count > 0 => {
                coupon_error = Some("该优惠码仅限新客首单使用".to_owned());
            }
            Some(p)
                if p.per_user_limit > 0
                    && ctx
                        .user_redemptions_by_promo_id
                        .get(&p.id)
                        .copied()
                        .unwrap_or(0)
                        >= p.per_user_limit =>
            {
                coupon_error = Some(format!("每位用户最多使用 {} 次", p.per_user_limit));
            }
            Some(p) if running < p.min_amount_cny => {
                coupon_error = Some(format!("订单需满 ¥{} 方可使用", p.min_amount_cny));
            }
            Some(p) if !promo_matches(p, ctx.sku, &ctx.product.category) => {
                coupon_error = Some("该优惠码不适用于当前商品".to_owned());
            }
            Some(p) => {
                let (disc, bonus) = compute_delta(p, running);
                coupon_discount = disc;
                bonus_points = bonus_points.saturating_add(bonus);
                running = round_cny(running - disc);
                matched_code = norm_code;
                channel_tag = p.channel_tag.clone();
                applied.push(AppliedPromotion {
                    code: matched_code.clone(),
                    name: p.name.clone(),
                    discount_cny: disc,
                    bonus_points: bonus,
                    channel_tag: channel_tag.clone(),
                });
            }
        }
    }

    let total_discount = round_cny(auto_discount + coupon_discount);
    let final_price = round_cny(running);
    let final_points = (final_price * (ctx.points_per_cny as f64)).round().max(0.0) as u64;

    QuoteBreakdown {
        sku_code: ctx.sku.sku_code.clone(),
        quantity: qty,
        list_price_cny: list_price,
        promo_price_cny: promo_price,
        auto_discount_cny: auto_discount,
        coupon_discount_cny: coupon_discount,
        discount_cny: total_discount,
        final_price_cny: final_price,
        final_points,
        bonus_points,
        coupon_code: matched_code,
        channel_tag,
        coupon_error,
        applied_promotions: applied,
    }
}

impl CatalogBatch {
    pub fn from_toml_str(input: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(input)
    }

    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        let mut slugs = BTreeSet::new();
        for (i, p) in self.products.iter().enumerate() {
            if p.slug.trim().is_empty() || p.name.trim().is_empty() {
                errors.push(format!("products[{i}]: slug and name are required"));
            }
            if !slugs.insert(p.slug.trim().to_ascii_lowercase()) {
                errors.push(format!("products[{i}]: duplicate slug {:?}", p.slug));
            }
        }
        let mut sku_codes = BTreeSet::new();
        for (i, s) in self.skus.iter().enumerate() {
            if s.sku_code.trim().is_empty() || s.name.trim().is_empty() {
                errors.push(format!("skus[{i}]: sku_code and name are required"));
            }
            if !sku_codes.insert(s.sku_code.trim().to_owned()) {
                errors.push(format!("skus[{i}]: duplicate sku_code {:?}", s.sku_code));
            }
            if !slugs.contains(&s.product_slug.trim().to_ascii_lowercase()) {
                errors.push(format!(
                    "skus[{i}]: unknown product_slug {:?}",
                    s.product_slug
                ));
            }
            if !s.price_cny.is_finite() || s.price_cny < 0.0 {
                errors.push(format!("skus[{i}]: price_cny must be >= 0"));
            }
            if let Some(promo) = s.promo_price_cny
                && (!promo.is_finite() || promo < 0.0 || promo > s.price_cny)
            {
                errors.push(format!(
                    "skus[{i}]: promo_price_cny must be in [0, price_cny]"
                ));
            }
        }
        for (i, pr) in self.promotions.iter().enumerate() {
            if pr.name.trim().is_empty() {
                errors.push(format!("promotions[{i}]: name is required"));
            }
            if !pr.discount_value.is_finite() || pr.discount_value < 0.0 {
                errors.push(format!("promotions[{i}]: discount_value must be >= 0"));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_TOML: &str = r#"
[[products]]
slug = "draw-nano"
name = "Nano Banana AI 绘图点数包"
category = "ai"

[[skus]]
sku_code = "draw_nano_60"
product_slug = "draw-nano"
name = "60 张创作者包"
price_cny = 120.0
promo_price_cny = 60.0
promo_starts_at = 1000
promo_ends_at = 2000
fulfillment_type = "grant_points"
fulfillment = { points = 600 }

[[promotions]]
id = 1
name = "全站满 ¥50 自动立减 ¥5"
kind = "threshold_minus"
discount_type = "fixed_cny"
discount_value = 5.0
min_amount_cny = 50.0
starts_at = 1000
ends_at = 3000

[[promotions]]
id = 2
code = "XHS20"
name = "小红书粉丝 8 折"
kind = "channel"
discount_type = "percent"
discount_value = 20.0
min_amount_cny = 10.0
max_discount_cny = 30.0
applicable_categories = ["ai", "bundle"]
per_user_limit = 1
max_uses = 500
channel_tag = "xiaohongshu"
starts_at = 1000
ends_at = 3000
"#;

    #[test]
    fn toml_batch_parses_validates_and_quotes_identically_to_worker() {
        let batch = CatalogBatch::from_toml_str(SAMPLE_TOML).expect("parse toml catalog");
        batch.validate().expect("valid catalog");
        let empty = BTreeMap::new();
        let quote = calculate_quote(&QuoteContext {
            product: &batch.products[0],
            sku: &batch.skus[0],
            quantity: 1,
            promotions: &batch.promotions,
            coupon_code: "xhs20",
            user_redemptions_by_promo_id: &empty,
            user_prior_order_count: 0,
            points_per_cny: 10,
            now_unix: 1500,
        });
        assert_eq!(quote.list_price_cny, 120.0);
        assert_eq!(quote.promo_price_cny, 60.0);
        assert_eq!(quote.auto_discount_cny, 5.0);
        assert_eq!(quote.coupon_discount_cny, 11.0);
        assert_eq!(quote.final_price_cny, 44.0);
        assert_eq!(quote.final_points, 440);
        assert_eq!(quote.channel_tag, "xiaohongshu");
        assert!(quote.coupon_error.is_none());
    }

    #[test]
    fn rejects_expired_promo_and_exceeded_per_user_limit() {
        let batch = CatalogBatch::from_toml_str(SAMPLE_TOML).expect("parse");
        let used = BTreeMap::from([(2_i64, 1_u32)]);
        let quote = calculate_quote(&QuoteContext {
            product: &batch.products[0],
            sku: &batch.skus[0],
            quantity: 1,
            promotions: &batch.promotions,
            coupon_code: "XHS20",
            user_redemptions_by_promo_id: &used,
            user_prior_order_count: 1,
            points_per_cny: 10,
            now_unix: 2500, // promo_ends_at=2000 expired -> list_price 120 applies
        });
        assert_eq!(quote.promo_price_cny, 120.0);
        assert_eq!(quote.auto_discount_cny, 5.0);
        assert_eq!(quote.coupon_discount_cny, 0.0);
        assert_eq!(quote.final_price_cny, 115.0);
        assert!(
            quote
                .coupon_error
                .as_deref()
                .unwrap_or("")
                .contains("最多使用 1 次")
        );
    }
}
