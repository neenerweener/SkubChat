use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: String,
    pub sound_theme: String,
    pub play_sounds: bool,
    pub notifications: bool,
    pub show_avatars: bool,
    pub show_eicons: bool,
    pub log_messages: bool,
    pub font_size: u32,
    pub idle_after_minutes: u32,
    pub highlight_words: Vec<String>,
    pub hidden_ads_users: Vec<String>,
    pub pinned_channels: Vec<String>,
    pub pinned_pms: Vec<String>,
    pub auto_join_channels: Vec<String>,
    pub chat_bg_url: String,
    pub chat_bg_muted: bool,
    pub chat_bg_volume: u32,
    pub chat_panel_opacity: u32,
    pub chat_bubble_opacity: u32,
    pub log_history_limit: usize,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            sound_theme: "default".to_string(),
            play_sounds: true,
            notifications: true,
            show_avatars: true,
            show_eicons: true,
            log_messages: true,
            font_size: 14,
            idle_after_minutes: 15,
            highlight_words: Vec::new(),
            hidden_ads_users: Vec::new(),
            pinned_channels: Vec::new(),
            pinned_pms: Vec::new(),
            auto_join_channels: Vec::new(),
            chat_bg_url: String::new(),
            chat_bg_muted: true,
            chat_bg_volume: 50,
            chat_panel_opacity: 50,
            chat_bubble_opacity: 85,
            log_history_limit: 200,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedAccount {
    pub account: String,
    pub password: String,
    pub last_character: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp: String,
    pub sender: String,
    pub message: String,
    pub msg_type: String,
}

pub fn get_data_dir() -> PathBuf {
    // Support portable mode if horizon-data exists next to executable or cwd
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let portable = parent.join("horizon-data");
            if portable.exists() {
                return portable;
            }
        }
    }
    let cwd_portable = PathBuf::from("horizon-data");
    if cwd_portable.exists() {
        return cwd_portable;
    }

    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("horizon-rust");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn load_settings() -> AppSettings {
    let path = get_data_dir().join("settings.json");
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(settings) = serde_json::from_str::<AppSettings>(&content) {
            return settings;
        }
    }
    AppSettings::default()
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    let dir = get_data_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("settings.json");
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

pub fn load_saved_accounts() -> Vec<SavedAccount> {
    let path = get_data_dir().join("accounts.json");
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(accounts) = serde_json::from_str::<Vec<SavedAccount>>(&content) {
            return accounts;
        }
    }
    Vec::new()
}

pub fn save_account(entry: SavedAccount) -> Result<(), String> {
    let dir = get_data_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut accounts = load_saved_accounts();
    accounts.retain(|a| a.account.to_lowercase() != entry.account.to_lowercase());
    accounts.insert(0, entry);
    let path = dir.join("accounts.json");
    let json = serde_json::to_string_pretty(&accounts).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

pub fn append_log(character: &str, conversation: &str, entry: &LogEntry) -> Result<(), String> {
    let dir = get_data_dir()
        .join("logs")
        .join(sanitize_filename(character));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let date = Local::now().format("%Y-%m-%d").to_string();
    let file_path = dir.join(format!("{}_{}.jsonl", sanitize_filename(conversation), date));

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(file_path)
        .map_err(|e| e.to_string())?;

    let line = serde_json::to_string(entry).map_err(|e| e.to_string())?;
    writeln!(file, "{line}").map_err(|e| e.to_string())
}

pub fn read_logs(character: &str, conversation: &str, limit: usize) -> Vec<LogEntry> {
    let dir = get_data_dir()
        .join("logs")
        .join(sanitize_filename(character));
    let date = Local::now().format("%Y-%m-%d").to_string();
    let file_path = dir.join(format!("{}_{}.jsonl", sanitize_filename(conversation), date));

    let Ok(content) = fs::read_to_string(file_path) else {
        return Vec::new();
    };

    let mut entries: Vec<LogEntry> = content
        .lines()
        .filter_map(|line| serde_json::from_str::<LogEntry>(line).ok())
        .collect();

    if entries.len() > limit {
        entries.drain(0..entries.len() - limit);
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_are_valid() {
        let s = AppSettings::default();
        assert_eq!(s.theme, "dark");
        assert_eq!(s.chat_bubble_opacity, 85);
        assert!(s.chat_bg_muted);
        assert!(s.log_messages);
    }

    #[test]
    fn sanitize_filename_replaces_unsafe_chars() {
        assert_eq!(sanitize_filename("Skub/Test:1*2"), "Skub_Test_1_2");
        assert_eq!(sanitize_filename("valid_name-1"), "valid_name-1");
    }
}
