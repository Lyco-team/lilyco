mod commands;
mod error;

use std::collections::BTreeMap;

pub use error::AppError;

type Messages = BTreeMap<String, BTreeMap<String, String>>;

#[tauri::command]
fn office_messages() -> Result<Messages, String> {
    toml::from_str(include_str!("../frontend/i18n/messages.toml"))
        .map_err(|error| error.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::office_commands,
            commands::office_run,
            office_messages
        ])
        .run(tauri::generate_context!())
        .expect("lilyco office 起不来");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn office_messages_cover_the_same_controls_and_commands() {
        let messages = office_messages().unwrap();
        let chinese = &messages["zh-CN"];
        let english = &messages["en"];
        assert!(chinese.keys().eq(english.keys()));
        for command in commands::office_commands() {
            assert!(chinese.contains_key(&command.name));
        }
        for entry in include_str!("../frontend/index.html")
            .split("data-i18n=\"")
            .skip(1)
        {
            let key = entry.split('"').next().unwrap();
            assert!(chinese.contains_key(key), "missing message: {key}");
        }
    }
}
