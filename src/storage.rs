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
    pub avatar_size: u32,
    pub show_eicons: bool,
    pub eicon_size: u32,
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
            avatar_size: 20,
            show_eicons: true,
            eicon_size: 100,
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
pub struct ThemeDef {
    pub name: String,
    pub is_dark: bool,
    pub bg_color: [u8; 3],
    pub panel_color: [u8; 3],
    pub input_bg_color: [u8; 3],
    pub text_color: [u8; 3],
    pub muted_text_color: [u8; 3],
    pub accent_color: [u8; 3],
}

pub fn builtin_themes() -> Vec<ThemeDef> {
    vec![
        ThemeDef {
            name: "Dark".to_string(),
            is_dark: true,
            bg_color: [10, 10, 14],
            panel_color: [20, 20, 26],
            input_bg_color: [28, 28, 36],
            text_color: [244, 244, 248],
            muted_text_color: [160, 165, 175],
            accent_color: [59, 130, 246],
        },
        ThemeDef {
            name: "Light".to_string(),
            is_dark: false,
            bg_color: [255, 255, 255],
            panel_color: [240, 242, 246],
            input_bg_color: [228, 232, 238],
            text_color: [18, 18, 22],
            muted_text_color: [92, 98, 108],
            accent_color: [37, 99, 235],
        },
        ThemeDef {
            name: "Matrix".to_string(),
            is_dark: true,
            bg_color: [24, 26, 24],
            panel_color: [16, 18, 16],
            input_bg_color: [10, 13, 10],
            text_color: [57, 255, 20],
            muted_text_color: [42, 175, 55],
            accent_color: [0, 210, 75],
        },
        ThemeDef {
            name: "Girly".to_string(),
            is_dark: false,
            bg_color: [255, 214, 231],
            panel_color: [255, 194, 220],
            input_bg_color: [255, 232, 242],
            text_color: [43, 36, 41],
            muted_text_color: [108, 82, 96],
            accent_color: [225, 65, 135],
        },
        ThemeDef {
            name: "Oceanic".to_string(),
            is_dark: true,
            bg_color: [11, 25, 44],
            panel_color: [17, 34, 64],
            input_bg_color: [23, 45, 82],
            text_color: [214, 228, 255],
            muted_text_color: [136, 146, 176],
            accent_color: [100, 220, 218],
        },
        ThemeDef {
            name: "Sunset".to_string(),
            is_dark: true,
            bg_color: [35, 20, 38],
            panel_color: [48, 27, 52],
            input_bg_color: [62, 35, 66],
            text_color: [255, 232, 214],
            muted_text_color: [205, 155, 155],
            accent_color: [255, 126, 95],
        },
        ThemeDef {
            name: "Cyberpunk".to_string(),
            is_dark: true,
            bg_color: [18, 11, 36],
            panel_color: [28, 18, 54],
            input_bg_color: [38, 24, 72],
            text_color: [102, 247, 255],
            muted_text_color: [180, 130, 225],
            accent_color: [255, 46, 151],
        },
        ThemeDef {
            name: "Forest".to_string(),
            is_dark: true,
            bg_color: [19, 31, 23],
            panel_color: [26, 43, 32],
            input_bg_color: [34, 56, 42],
            text_color: [217, 234, 211],
            muted_text_color: [140, 172, 144],
            accent_color: [106, 168, 79],
        },
    ]
}

pub fn get_themes_dir() -> PathBuf {
    let dir = get_data_dir().join("themes");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn ensure_default_themes() {
    let dir = get_themes_dir();
    let readme_path = dir.join("README.txt");
    if !readme_path.exists() {
        let _ = fs::write(
            &readme_path,
            "SkubChat Custom Themes\r\n\
            ======================\r\n\
            To create your own theme:\r\n\
            1. Copy any .json file in this folder and rename it (e.g. MyTheme.json).\r\n\
            2. Change \"name\" to your theme's display name.\r\n\
            3. Edit the [R, G, B] color values (0-255) and \"is_dark\" (true/false).\r\n\
            4. Click \"Reload Themes\" in SkubChat Settings.\r\n",
        );
    }
    for t in builtin_themes() {
        let file_path = dir.join(format!("{}.json", sanitize_filename(&t.name)));
        if !file_path.exists() {
            if let Ok(json) = serde_json::to_string_pretty(&t) {
                let _ = fs::write(file_path, json);
            }
        }
    }
}

pub fn load_themes() -> Vec<ThemeDef> {
    ensure_default_themes();
    let dir = get_themes_dir();
    let mut loaded: Vec<ThemeDef> = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(content) = fs::read_to_string(&path) {
                    if let Ok(theme) = serde_json::from_str::<ThemeDef>(&content) {
                        if !theme.name.trim().is_empty() {
                            loaded.push(theme);
                        }
                    }
                }
            }
        }
    }
    if loaded.is_empty() {
        return builtin_themes();
    }
    loaded.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    loaded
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
    // Support portable mode if skubchat-data exists next to executable or cwd
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let portable = parent.join("skubchat-data");
            if portable.exists() {
                return portable;
            }
        }
    }
    let cwd_portable = PathBuf::from("skubchat-data");
    if cwd_portable.exists() {
        return cwd_portable;
    }

    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("SkubChat");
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
