use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tracing::warn;

use crate::error::Result;
use crate::state::AppStateRef;

static LAST_SCHEDULER_TRIGGER: Mutex<Option<(String, i64, u64)>> = Mutex::new(None);

pub fn spawn_scheduler(state: AppStateRef) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(30));
        loop {
            ticker.tick().await;
            if let Err(e) = run_once(&state) {
                warn!(error = %e, "pool scheduler tick failed");
            }
        }
    });
}

pub fn run_once(state: &AppStateRef) -> Result<()> {
    let cfg = state.db.get_schedule_config()?;
    if !cfg.enabled {
        return Ok(());
    }
    let (hour, minute) = local_hm(&cfg.timezone);
    if !matches!(
        (hour, minute),
        (9, 0) | (9, 10) | (10, 5) | (10, 20) | (21, 0) | (21, 10) | (21, 20)
    ) {
        return Ok(());
    }
    let day_minute = (hour * 60 + minute) as i64;
    let day_index = current_day_index(&cfg.timezone);
    {
        let mut last = LAST_SCHEDULER_TRIGGER
            .lock()
            .map_err(|_| crate::error::ApiError::internal("scheduler lock poisoned"))?;
        if last.as_ref() == Some(&(cfg.timezone.clone(), day_minute, day_index)) {
            return Ok(());
        }
        *last = Some((cfg.timezone.clone(), day_minute, day_index));
    }
    let accounts = state.db.list_active_accounts()?;
    if accounts.is_empty() {
        return Ok(());
    }
    for account in &accounts {
        let user_id = state.db.user_id_for_pool(account.account.pool_id)?;
        let run_id = state.db.create_run(account.account.pool_id, user_id, 1)?;
        let result = crate::providers::checkin_account(
            &state.db,
            &state.config,
            &state.buddy,
            account,
            false,
        );
        let (succeeded, failed, status, message) = match &result {
            Ok(r) if r.status == "ok" => (1, 0, r.status.clone(), r.message.clone()),
            Ok(r) => (0, 1, r.status.clone(), r.message.clone()),
            Err(e) => (0, 1, "failed".to_string(), e.to_string()),
        };
        let _ = state.db.mark_account_checkin(
            account.account.pool_id,
            account.account.id,
            &status,
            &message,
        );
        state.db.finish_run(run_id, succeeded, failed)?;
    }
    Ok(())
}

fn local_hm(timezone: &str) -> (u32, u32) {
    let offset_hours = timezone_offset_hours(timezone);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let local = ts + offset_hours * 3600;
    (((local / 3600) % 24) as u32, ((local / 60) % 60) as u32)
}

fn current_day_index(timezone: &str) -> u64 {
    let offset_hours = timezone_offset_hours(timezone);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    (ts + offset_hours * 3600) / 86400
}

fn timezone_offset_hours(timezone: &str) -> u64 {
    if timezone == "UTC" {
        0
    } else {
        8
    }
}
