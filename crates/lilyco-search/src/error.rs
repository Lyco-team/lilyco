//! 错误类型。
//!
//! 用 `thiserror` 而不是裸 `anyhow`：这是库，调用方需要能**匹配**错误来决定
//! 怎么处理（索引不存在 → 让用户先建索引；schema 不匹配 → 必须重建）。

use thiserror::Error;

pub type Result<T> = std::result::Result<T, SearchError>;

#[derive(Debug, Error)]
pub enum SearchError {
    #[error("索引目录不存在：{0}\n  提示：先调用 Engine::create 建索引")]
    IndexMissing(String),

    #[error("索引已存在：{0}\n  提示：要重建请先删除该目录，或用 Engine::open 复用")]
    IndexExists(String),

    /// schema 不匹配是最容易踩的坑：索引里存的是旧字段集，新代码按新字段读，
    /// 表现是「查询返回空」而不是崩溃，极难排查。所以必须显式报错。
    #[error("索引 schema 与当前声明不一致（缺失字段：{missing:?}）。\n  提示：schema 改动后必须重建索引")]
    SchemaMismatch { missing: Vec<String> },

    #[error("查询词为空")]
    EmptyQuery,

    #[error("tantivy: {0}")]
    Tantivy(#[from] tantivy::TantivyError),

    #[error("io: {0}")]
    Io(#[from] std::io::Error),

    #[error("json: {0}")]
    Json(#[from] serde_json::Error),

    #[error("{0}")]
    Other(String),
}

impl From<tantivy::query::QueryParserError> for SearchError {
    fn from(e: tantivy::query::QueryParserError) -> Self {
        SearchError::Other(format!("查询解析失败: {e}"))
    }
}
