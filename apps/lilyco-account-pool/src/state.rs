use std::sync::Arc;

use crate::config::Config;
use crate::db::PoolDb;
use crate::providers::BuddyConfig;

pub type AppStateRef = Arc<AppState>;

pub struct AppState {
    pub config: Config,
    pub db: PoolDb,
    pub buddy: BuddyConfig,
}

impl AppState {
    pub fn new(config: Config, db: PoolDb) -> Result<Self, crate::error::ApiError> {
        let buddy = BuddyConfig::from_env();
        Ok(Self { config, db, buddy })
    }
}
