//! 商品目录对外接口（26 款真实商品，数据源 `data/products.json`）。
//!
use axum::Json;
use serde_json::Value;

use super::*;

pub(crate) async fn get_products() -> Json<Value> {
    Json(catalog_json())
}

