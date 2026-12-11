//! `lgame status` — 查询游戏进程状态（T0 只读）。

use lilyco::prelude::*;

#[derive(App)]
#[app(
    name = "status",
    run = "run_status",
    about = "Check whether a game PID is still running, using the platform process table (read-only, safety T0). Returns { pid, running, name, state }."
)]
pub struct Status {
    /// 游戏进程 PID
    #[arg(about = "Positive numeric PID to inspect")]
    pid: u32,
}

fn run_status(app: &Status, ctx: &Context) -> Result<serde_json::Value, AppError> {
    if app.pid == 0 {
        return Err(AppError::InvalidArg("pid 必须为正整数".into()));
    }
    let (running, name, state) = match process_status(app.pid)? {
        Some((name, state)) => (true, name, state),
        None => (false, String::new(), String::new()),
    };

    let result = serde_json::json!({
        "pid": app.pid,
        "running": running,
        "name": name,
        "state": state,
    });
    ctx.done(result.clone(), 0);
    Ok(result)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn parse_proc_stat(stat: &str) -> Option<(String, String)> {
    let start = stat.find('(')?;
    let end = stat.rfind(')')?;
    let name = stat.get(start..=end)?;
    let state = stat.get(end + 1..)?.split_whitespace().next()?;
    Some((name.to_owned(), state.to_owned()))
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn process_status(pid: u32) -> Result<Option<(String, String)>, AppError> {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => parse_proc_stat(&stat)
            .map(Some)
            .ok_or_else(|| AppError::Runtime("invalid process stat".into())),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(AppError::Runtime(err.to_string())),
    }
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
fn process_status(pid: u32) -> Result<Option<(String, String)>, AppError> {
    let output = std::process::Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "state=", "-o", "comm="])
        .output()
        .map_err(|err| AppError::Runtime(err.to_string()))?;
    if !output.status.success() {
        if output.status.code() == Some(1) && output.stdout.is_empty() && output.stderr.is_empty() {
            return Ok(None);
        }
        return Err(AppError::Runtime(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    let line = String::from_utf8_lossy(&output.stdout);
    let (state, name) = line
        .trim()
        .split_once(char::is_whitespace)
        .ok_or_else(|| AppError::Runtime("invalid ps output".into()))?;
    Ok(Some((name.trim().to_owned(), state.to_owned())))
}

#[cfg(windows)]
fn process_status(pid: u32) -> Result<Option<(String, String)>, AppError> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::{ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    // The snapshot is read-only and does not require opening or modifying the target process.
    let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if handle == INVALID_HANDLE_VALUE {
        return Err(AppError::Runtime(
            std::io::Error::last_os_error().to_string(),
        ));
    }
    // SAFETY: a successful snapshot returns a uniquely owned, closeable Win32 handle.
    let _owned = unsafe { OwnedHandle::from_raw_handle(handle.cast()) };
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut ok = unsafe { Process32FirstW(handle, &mut entry) };
    while ok != 0 {
        if entry.th32ProcessID == pid {
            let end = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
            // Windows process snapshots expose existence, not a Unix scheduler state.
            return Ok(Some((name, String::new())));
        }
        ok = unsafe { Process32NextW(handle, &mut entry) };
    }
    let err = std::io::Error::last_os_error();
    if err.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
        Ok(None)
    } else {
        Err(AppError::Runtime(err.to_string()))
    }
}

#[cfg(not(any(unix, windows)))]
fn process_status(_pid: u32) -> Result<Option<(String, String)>, AppError> {
    Err(AppError::Runtime(
        "process inspection is unsupported on this platform".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_pid_is_running() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let app = Status {
            pid: std::process::id(),
        };
        let r = run_status(&app, &Context::new_test(tx)).unwrap();
        assert_eq!(r["running"], true, "{r}");
        assert!(!r["name"].as_str().unwrap().is_empty(), "{r}");
    }

    #[test]
    fn missing_pid_is_not_running() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let app = Status {
            pid: i32::MAX as u32,
        };
        let r = run_status(&app, &Context::new_test(tx)).unwrap();
        assert_eq!(r["running"], false, "{r}");
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn proc_stat_preserves_names_with_spaces_and_parentheses() {
        assert_eq!(
            parse_proc_stat("123 (a name) here) S 1 2"),
            Some(("(a name) here)".into(), "S".into()))
        );
        assert_eq!(parse_proc_stat("invalid"), None);
    }

    #[test]
    fn rejects_zero_pid() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let app = Status { pid: 0 };
        assert!(run_status(&app, &Context::new_test(tx)).is_err());
    }
}
