use crate::bbcode::{
    attach_user_context_menu, bold_family, outlined_gender_name, render_bbcode,
    render_bbcode_full, render_bbcode_styled, BbAction, UserMenuAction, UserMenuFlags,
};
use crate::fchat::api::{self, LoginResult, MemoData};
use crate::fchat::protocol::{FChatEvent, WsConnection};
use crate::storage::{self, AppSettings, LogEntry, SavedAccount, ThemeDef};
use crate::video_bg::VideoBgPlayer;
use chrono::Local;
use egui::{Color32, RichText, ScrollArea, Stroke, Vec2};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc;

#[derive(Clone, PartialEq, Eq)]
enum View {
    Login,
    Characters,
    Chat,
}

#[derive(Clone, PartialEq, Eq)]
enum ActiveTab {
    Console,
    Channel(String),
    Pm(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Both,
    Chat,
    Ads,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RightPanelTab {
    Members,
    FriendsBookmarks,
}

#[derive(Clone)]
struct OnlineUser {
    gender: String,
    status: String,
    statusmsg: String,
}

#[derive(Clone)]
struct ChatMessage {
    timestamp: String,
    sender: String,
    message: String,
    msg_type: String,
    mention: bool,
}

struct ChannelState {
    id: String,
    title: String,
    topic: String,
    topic_collapsed: bool,
    sending_ads: bool,
    users: HashSet<String>,
    ops: HashSet<String>,
    messages: Vec<ChatMessage>,
    unread: usize,
    view_mode: ViewMode,
}

struct PmState {
    name: String,
    messages: Vec<ChatMessage>,
    unread: usize,
    typing: String,
}

#[derive(Clone)]
struct ChannelSummary {
    name: String,
    title: String,
    characters: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProfileTab {
    Overview,
    Info,
    Images,
}

enum ModalState {
    Channels {
        tab_open: bool,
        filter: String,
    },
    Profile {
        name: String,
        loading: bool,
        error: Option<String>,
        data: Option<Value>,
        tab: ProfileTab,
        selected_gallery: Option<String>,
        image_index: usize,
        preload_index: usize,
        save_status: Option<String>,
    },
    Status {
        status: String,
        statusmsg: String,
    },
    Settings {
        theme: String,
        font_size: u32,
        panel_opacity: u32,
        bubble_opacity: u32,
        log_history_limit: usize,
        bg_url: String,
        bg_volume: u32,
        show_avatars: bool,
        avatar_size: u32,
        show_eicons: bool,
        eicon_size: u32,
        log_messages: bool,
        highlights: String,
    },
    Memo {
        name: String,
        target_id: Option<String>,
        note: String,
        loading: bool,
        saving: bool,
        error: Option<String>,
    },
    Report {
        target: String,
        tab_label: String,
        tab_name: String,
        log_json: String,
        reason: String,
        submitting: bool,
        error: Option<String>,
    },
}

enum BgResult {
    Login(Result<LoginResult, String>),
    Connected(Result<(), String>),
    Profile(String, Result<Value, String>),
    MemoLoaded(String, Result<MemoData, String>),
    MemoSaved(String, Result<String, String>),
    BookmarkToggled(String, bool, Result<(), String>),
    ImageSaved(String, Result<String, String>),
    Apod(Option<(String, String)>),
    ReportSubmitted {
        target: String,
        tab_name: String,
        report_msg: String,
        res: Result<i64, String>,
    },
}

pub struct SkubChatApp {
    rt: tokio::runtime::Runtime,
    ws: WsConnection,
    event_tx: mpsc::Sender<FChatEvent>,
    event_rx: mpsc::Receiver<FChatEvent>,
    bg_tx: mpsc::Sender<BgResult>,
    bg_rx: mpsc::Receiver<BgResult>,

    view: View,
    account_input: String,
    password_input: String,
    saved_accounts: Vec<SavedAccount>,
    selected_saved_idx: Option<usize>,

    account: String,
    ticket: String,
    characters: Vec<String>,
    selected_character: String,
    last_logged_character: String,
    character: String,
    my_status: String,
    my_statusmsg: String,

    loading: bool,
    connected: bool,
    allow_auto_reconnect: bool,
    reconnect_at: Option<std::time::Instant>,
    reconnect_attempt: u32,
    error: Option<String>,

    online_users: HashMap<String, OnlineUser>,
    account_friends: Vec<api::FriendEntry>,
    friends: HashSet<String>,
    bookmarks: HashSet<String>,
    ignored: HashSet<String>,
    global_ops: HashSet<String>,
    public_channels: Vec<ChannelSummary>,
    private_channels: Vec<ChannelSummary>,
    joined_channels: BTreeMap<String, ChannelState>,
    pm_conversations: BTreeMap<String, PmState>,
    console_messages: Vec<ChatMessage>,

    active_tab: ActiveTab,
    right_tab: RightPanelTab,
    chat_input: String,
    preview_bbcode: bool,
    settings: AppSettings,
    themes: Vec<ThemeDef>,
    active_theme: ThemeDef,
    video_bg: VideoBgPlayer,
    modal: Option<ModalState>,
    pending_forget_urls: Vec<String>,
    pending_forget_all: bool,
    msg_heights: HashMap<u64, f32>,
    known_chat_images: HashMap<String, f64>,
    last_image_gc: f64,
    cached_members: Vec<String>,
    cached_fb_list: Vec<String>,
    cached_list_tab: ActiveTab,
    last_list_rebuild: f64,
    apod_image_url: Option<String>,
    apod_credit: String,
}

impl SkubChatApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);

        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");

        let (event_tx, event_rx) = mpsc::channel();
        let (bg_tx, bg_rx) = mpsc::channel();
        let settings = storage::load_settings();
        let themes = storage::load_themes();
        let active_theme = themes
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(&settings.theme))
            .cloned()
            .unwrap_or_else(|| themes[0].clone());
        let saved_accounts = storage::load_saved_accounts();
        let initial_saved_idx = if saved_accounts.is_empty() {
            None
        } else {
            Some(0)
        };
        let initial_account = saved_accounts
            .first()
            .map(|a| a.account.clone())
            .unwrap_or_default();
        let initial_password = saved_accounts
            .first()
            .map(|a| a.password.clone())
            .unwrap_or_default();

        let app = Self {
            rt,
            ws: WsConnection::new(),
            event_tx,
            event_rx,
            bg_tx,
            bg_rx,
            view: View::Login,
            account_input: initial_account,
            password_input: initial_password,
            saved_accounts,
            selected_saved_idx: initial_saved_idx,
            account: String::new(),
            ticket: String::new(),
            characters: Vec::new(),
            selected_character: String::new(),
            last_logged_character: String::new(),
            character: String::new(),
            my_status: "online".to_string(),
            my_statusmsg: String::new(),
            loading: false,
            connected: false,
            allow_auto_reconnect: false,
            reconnect_at: None,
            reconnect_attempt: 0,
            error: None,
            online_users: HashMap::new(),
            account_friends: Vec::new(),
            friends: HashSet::new(),
            bookmarks: HashSet::new(),
            ignored: HashSet::new(),
            global_ops: HashSet::new(),
            public_channels: Vec::new(),
            private_channels: Vec::new(),
            joined_channels: BTreeMap::new(),
            pm_conversations: BTreeMap::new(),
            console_messages: Vec::new(),
            active_tab: ActiveTab::Console,
            right_tab: RightPanelTab::Members,
            chat_input: String::new(),
            preview_bbcode: false,
            settings,
            themes,
            active_theme,
            video_bg: VideoBgPlayer::new(),
            modal: None,
            pending_forget_urls: Vec::new(),
            pending_forget_all: false,
            msg_heights: HashMap::new(),
            known_chat_images: HashMap::new(),
            last_image_gc: 0.0,
            cached_members: Vec::new(),
            cached_fb_list: Vec::new(),
            cached_list_tab: ActiveTab::Console,
            last_list_rebuild: -10.0,
            apod_image_url: None,
            apod_credit: "Image Credit: NASA Astronomy Picture of the Day".to_string(),
        };

        // Load Windows Unicode, Emoji, and true Bold fonts (drop duplicate built-in emoji fonts)
        let mut fonts = egui::FontDefinitions::default();
        for dup in ["NotoEmoji-Regular", "emoji-icon-font"] {
            fonts.font_data.remove(dup);
            for fam in fonts.families.values_mut() {
                fam.retain(|f| f != dup);
            }
        }
        let mut bold_chain = Vec::new();
        if let Ok(bold_bytes) = std::fs::read("C:\\Windows\\Fonts\\segoeuib.ttf") {
            fonts
                .font_data
                .insert("segoeui_bold".to_string(), egui::FontData::from_owned(bold_bytes));
            bold_chain.push("segoeui_bold".to_string());
        }
        for (idx, path) in [
            "C:\\Windows\\Fonts\\segoeui.ttf",
            "C:\\Windows\\Fonts\\seguisym.ttf",
            "C:\\Windows\\Fonts\\seguiemj.ttf",
        ]
        .iter()
        .enumerate()
        {
            if let Ok(bytes) = std::fs::read(path) {
                let name = format!("win_fallback_{idx}");
                fonts
                    .font_data
                    .insert(name.clone(), egui::FontData::from_owned(bytes));
                if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                    fam.push(name.clone());
                }
                bold_chain.push(name);
            }
        }
        if let Some(prop_default) = fonts.families.get(&egui::FontFamily::Proportional).cloned() {
            for f in prop_default {
                if !bold_chain.contains(&f) {
                    bold_chain.push(f);
                }
            }
        }
        fonts.families.insert(bold_family(), bold_chain);
        cc.egui_ctx.set_fonts(fonts);
        app.apply_theme(&cc.egui_ctx, &app.active_theme);
        app.apply_font_size_val(&cc.egui_ctx, app.settings.font_size);

        let apod_tx = app.bg_tx.clone();
        let apod_ctx = cc.egui_ctx.clone();
        app.rt.spawn(async move {
            let res = Self::fetch_nasa_apod().await;
            let _ = apod_tx.send(BgResult::Apod(res));
            apod_ctx.request_repaint();
        });

        app
    }

    async fn fetch_nasa_apod() -> Option<(String, String)> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .ok()?;

        // 1. Official NASA APOD API
        if let Ok(resp) = client
            .get("https://api.nasa.gov/planetary/apod?api_key=DEMO_KEY")
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<Value>().await {
                    let is_img = v.get("media_type").and_then(|x| x.as_str()) == Some("image");
                    if is_img {
                        if let Some(url) = v
                            .get("hdurl")
                            .or_else(|| v.get("url"))
                            .and_then(|x| x.as_str())
                        {
                            let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
                            let credit = if title.is_empty() {
                                "Image Credit: NASA APOD".to_string()
                            } else {
                                format!("Image Credit: NASA APOD — {title}")
                            };
                            return Some((url.to_string(), credit));
                        }
                    }
                }
            }
        }

        // 2. Fallback: NASA Science APOD page
        if let Ok(resp) = client.get("https://science.nasa.gov/apod/").send().await {
            if resp.status().is_success() {
                if let Ok(html) = resp.text().await {
                    let prefix = "https://assets.science.nasa.gov/dynamicimage/assets/science/cds/apod/";
                    if let Some(start) = html.find(prefix) {
                        let rest = &html[start..];
                        let end = rest
                            .find(|c: char| c == '"' || c == '\'' || c == '?' || c.is_whitespace())
                            .unwrap_or(rest.len());
                        let url = rest[..end].to_string();
                        if !url.is_empty() {
                            return Some((
                                url,
                                "Image Credit: NASA Astronomy Picture of the Day".to_string(),
                            ));
                        }
                    }
                }
            }
        }
        None
    }

    fn find_theme(&self, name: &str) -> ThemeDef {
        self.themes
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(name))
            .cloned()
            .unwrap_or_else(|| self.themes[0].clone())
    }

    fn apply_theme(&self, ctx: &egui::Context, theme: &ThemeDef) {
        let mut visuals = if theme.is_dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        let to_c = |rgb: [u8; 3]| Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        let bg = to_c(theme.bg_color);
        let panel = to_c(theme.panel_color);
        let input_bg = to_c(theme.input_bg_color);
        let text = to_c(theme.text_color);
        let accent = to_c(theme.accent_color);

        visuals.panel_fill = panel;
        visuals.window_fill = panel;
        visuals.extreme_bg_color = input_bg;
        visuals.faint_bg_color = bg;
        visuals.override_text_color = Some(text);
        visuals.hyperlink_color = accent;
        visuals.selection.bg_fill = accent;
        visuals.widgets.noninteractive.bg_fill = bg;
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, text);
        visuals.widgets.inactive.bg_fill = input_bg;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, text);
        visuals.widgets.hovered.bg_fill = accent.gamma_multiply(0.35);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, text);
        visuals.widgets.active.bg_fill = accent;
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, text);
        visuals.widgets.inactive.rounding = egui::Rounding::same(6.0);
        visuals.widgets.hovered.rounding = egui::Rounding::same(6.0);
        visuals.widgets.active.rounding = egui::Rounding::same(6.0);
        ctx.set_visuals(visuals);
    }

    fn apply_font_size_val(&self, ctx: &egui::Context, font_size: u32) {
        let mut style = (*ctx.style()).clone();
        let base = font_size.clamp(10, 24) as f32;
        style.text_styles.insert(
            egui::TextStyle::Body,
            egui::FontId::proportional(base),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            egui::FontId::proportional(base),
        );
        style.text_styles.insert(
            egui::TextStyle::Monospace,
            egui::FontId::monospace(base),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            egui::FontId::proportional((base * 0.82).max(8.0)),
        );
        style.text_styles.insert(
            egui::TextStyle::Heading,
            egui::FontId::proportional(base * 1.45),
        );
        ctx.set_style(style);
    }

    fn now_time() -> String {
        Local::now().format("%H:%M").to_string()
    }

    fn gender_color(gender: &str) -> Color32 {
        match gender {
            "Male" => Color32::from_rgb(102, 153, 255),
            "Female" => Color32::from_rgb(255, 102, 153),
            "Herm" => Color32::from_rgb(155, 89, 182),
            "Male-Herm" => Color32::from_rgb(0, 127, 255),
            "Shemale" => Color32::from_rgb(204, 102, 255),
            "Cunt-boy" => Color32::from_rgb(51, 204, 153),
            "Transgender" => Color32::from_rgb(255, 153, 51),
            _ => Color32::from_rgb(190, 190, 190),
        }
    }

    fn parse_timeout_args(rest: &str) -> Option<(String, u64)> {
        if let Some((left, right)) = rest.rsplit_once(',') {
            let target = left.trim();
            let mins = right.trim().parse::<u64>().ok()?;
            if !target.is_empty() && mins > 0 {
                return Some((target.to_string(), mins));
            }
        } else if let Some((left, right)) = rest.rsplit_once(char::is_whitespace) {
            let target = left.trim();
            let mins = right.trim().parse::<u64>().ok()?;
            if !target.is_empty() && mins > 0 {
                return Some((target.to_string(), mins));
            }
        }
        None
    }

    fn status_color(status: &str) -> Color32 {
        match status {
            "online" => Color32::from_rgb(59, 165, 93),
            "looking" => Color32::from_rgb(88, 101, 242),
            "busy" => Color32::from_rgb(250, 166, 26),
            "away" => Color32::from_rgb(235, 69, 158),
            "dnd" => Color32::from_rgb(237, 66, 69),
            "idle" => Color32::from_rgb(240, 178, 50),
            "crown" => Color32::from_rgb(255, 215, 0),
            _ => Color32::from_rgb(116, 127, 141),
        }
    }

    fn avatar_url(name: &str) -> String {
        format!(
            "https://static.f-list.net/images/avatar/{}.png",
            name.trim().to_lowercase().replace(' ', "%20")
        )
    }

    fn browser_profile_url(name: &str) -> String {
        let mut u = url::Url::parse("https://www.f-list.net/c/").expect("valid base url");
        if let Ok(mut segs) = u.path_segments_mut() {
            segs.pop_if_empty();
            segs.push(name.trim());
        }
        let mut s = u.to_string();
        if !s.ends_with('/') {
            s.push('/');
        }
        s
    }

    fn is_user_ads_hidden(&self, name: &str) -> bool {
        self.settings
            .hidden_ads_users
            .iter()
            .any(|u| u.eq_ignore_ascii_case(name))
    }

    fn is_user_ignored(&self, name: &str) -> bool {
        self.ignored.iter().any(|u| u.eq_ignore_ascii_case(name))
    }

    fn is_user_bookmarked(&self, name: &str) -> bool {
        self.bookmarks.contains(&name.to_lowercase())
    }

    fn user_menu_flags(&self, name: &str) -> UserMenuFlags {
        UserMenuFlags {
            is_bookmarked: self.is_user_bookmarked(name),
            is_ignored: self.is_user_ignored(name),
            is_ads_hidden: self.is_user_ads_hidden(name),
        }
    }

    fn ensure_pm_open(&mut self, peer: &str, switch_to: bool) {
        let trimmed = peer.trim();
        if trimmed.is_empty() {
            return;
        }
        if !self.pm_conversations.contains_key(trimmed) {
            let history: Vec<ChatMessage> =
                if self.settings.log_messages && !self.character.is_empty() {
                    storage::read_logs(
                        &self.character,
                        trimmed,
                        self.settings.log_history_limit.max(20),
                    )
                    .into_iter()
                    .map(|e| ChatMessage {
                        timestamp: e.timestamp,
                        sender: e.sender,
                        message: e.message,
                        msg_type: e.msg_type,
                        mention: false,
                    })
                    .collect()
                } else {
                    Vec::new()
                };
            self.pm_conversations.insert(
                trimmed.to_string(),
                PmState {
                    name: trimmed.to_string(),
                    messages: history,
                    unread: 0,
                    typing: String::new(),
                },
            );
        }
        if switch_to {
            if let Some(pm) = self.pm_conversations.get_mut(trimmed) {
                pm.unread = 0;
            }
            self.active_tab = ActiveTab::Pm(trimmed.to_string());
        }
    }

    fn execute_user_menu_action(&mut self, ctx: &egui::Context, act: UserMenuAction) {
        match act {
            UserMenuAction::ViewConversation(user) => {
                self.ensure_pm_open(&user, true);
            }
            UserMenuAction::OpenConversation(user) => {
                self.ensure_pm_open(&user, false);
            }
            UserMenuAction::OpenBrowserProfile(user) => {
                let url = Self::browser_profile_url(&user);
                ctx.open_url(egui::OpenUrl::new_tab(url));
            }
            UserMenuAction::ViewMemo(user) => {
                self.modal = Some(ModalState::Memo {
                    name: user.clone(),
                    target_id: None,
                    note: String::new(),
                    loading: true,
                    saving: false,
                    error: None,
                });
                let tx = self.bg_tx.clone();
                let account = self.account.clone();
                let ticket = self.ticket.clone();
                let ctx_c = ctx.clone();
                self.rt.spawn(async move {
                    let res = api::get_character_memo(&account, &ticket, &user).await;
                    let _ = tx.send(BgResult::MemoLoaded(user, res));
                    ctx_c.request_repaint();
                });
            }
            UserMenuAction::ToggleBookmark(user) => {
                let currently_bookmarked = self.is_user_bookmarked(&user);
                let new_state = !currently_bookmarked;
                if new_state {
                    self.bookmarks.insert(user.to_lowercase());
                } else {
                    self.bookmarks.remove(&user.to_lowercase());
                }
                let tx = self.bg_tx.clone();
                let account = self.account.clone();
                let ticket = self.ticket.clone();
                let ctx_c = ctx.clone();
                self.rt.spawn(async move {
                    let res = if new_state {
                        api::add_bookmark(&account, &ticket, &user).await.map(|_| ())
                    } else {
                        api::remove_bookmark(&account, &ticket, &user).await.map(|_| ())
                    };
                    let _ = tx.send(BgResult::BookmarkToggled(user, new_state, res));
                    ctx_c.request_repaint();
                });
            }
            UserMenuAction::ToggleHideAds(user) => {
                if self.is_user_ads_hidden(&user) {
                    self.settings
                        .hidden_ads_users
                        .retain(|u| !u.eq_ignore_ascii_case(&user));
                    self.add_console(format!("Unhid roleplay ads from {user}."));
                } else {
                    self.settings.hidden_ads_users.push(user.clone());
                    self.add_console(format!("Hid roleplay ads from {user}."));
                }
                let _ = storage::save_settings(&self.settings);
            }
            UserMenuAction::ToggleIgnore(user) => {
                if self.is_user_ignored(&user) {
                    self.ignored.retain(|u| !u.eq_ignore_ascii_case(&user));
                    self.send_cmd("IGN", Some(json!({ "action": "delete", "character": user })));
                } else {
                    self.ignored.insert(user.clone());
                    self.send_cmd("IGN", Some(json!({ "action": "add", "character": user })));
                }
            }
            UserMenuAction::ReportUser(user) => {
                let (tab_label, tab_name, msgs): (String, String, Vec<String>) =
                    match &self.active_tab {
                        ActiveTab::Channel(id) => {
                            let title = self
                                .joined_channels
                                .get(id)
                                .map(|c| c.title.clone())
                                .unwrap_or_else(|| id.clone());
                            let lines = self
                                .joined_channels
                                .get(id)
                                .map(|c| {
                                    c.messages
                                        .iter()
                                        .map(|m| format!("[{}] {}: {}", m.timestamp, m.sender, m.message))
                                        .collect()
                                })
                                .unwrap_or_default();
                            (format!("{title} ({id})"), title, lines)
                        }
                        ActiveTab::Pm(peer) => {
                            let lines = self
                                .pm_conversations
                                .get(peer)
                                .map(|p| {
                                    p.messages
                                        .iter()
                                        .map(|m| format!("[{}] {}: {}", m.timestamp, m.sender, m.message))
                                        .collect()
                                })
                                .unwrap_or_default();
                            (format!("Conversation with {peer}"), peer.clone(), lines)
                        }
                        ActiveTab::Console => (
                            "Console".to_string(),
                            "Console".to_string(),
                            self.console_messages
                                .iter()
                                .map(|m| format!("[{}] {}: {}", m.timestamp, m.sender, m.message))
                                .collect(),
                        ),
                    };
                let log_json = serde_json::to_string(&msgs).unwrap_or_else(|_| "[]".to_string());
                self.modal = Some(ModalState::Report {
                    target: user,
                    tab_label,
                    tab_name,
                    log_json,
                    reason: String::new(),
                    submitting: false,
                    error: None,
                });
            }
        }
    }

    fn add_console(&mut self, msg: impl Into<String>) {
        self.console_messages.push(ChatMessage {
            timestamp: Self::now_time(),
            sender: "System".to_string(),
            message: msg.into(),
            msg_type: "system".to_string(),
            mention: false,
        });
        if self.console_messages.len() > 200 {
            self.console_messages.remove(0);
        }
    }

    fn check_mention(&self, text: &str) -> bool {
        let lower = text.to_lowercase();
        if !self.character.is_empty() && lower.contains(&self.character.to_lowercase()) {
            return true;
        }
        self.settings
            .highlight_words
            .iter()
            .any(|w| !w.is_empty() && lower.contains(&w.to_lowercase()))
    }

    fn push_channel_msg(&mut self, ch_id: &str, msg: ChatMessage) {
        let is_active = self.active_tab == ActiveTab::Channel(ch_id.to_string());
        if self.settings.log_messages && !self.character.is_empty() {
            let _ = storage::append_log(
                &self.character,
                ch_id,
                &LogEntry {
                    timestamp: msg.timestamp.clone(),
                    sender: msg.sender.clone(),
                    message: msg.message.clone(),
                    msg_type: msg.msg_type.clone(),
                },
            );
        }
        let limit = self.settings.log_history_limit.max(20);
        if let Some(ch) = self.joined_channels.get_mut(ch_id) {
            ch.messages.push(msg);
            while ch.messages.len() > limit {
                ch.messages.remove(0);
            }
            if !is_active {
                ch.unread += 1;
            }
        }
    }

    fn push_pm_msg(&mut self, peer: &str, msg: ChatMessage) {
        let is_active = self.active_tab == ActiveTab::Pm(peer.to_string());
        if self.settings.log_messages && !self.character.is_empty() {
            let _ = storage::append_log(
                &self.character,
                peer,
                &LogEntry {
                    timestamp: msg.timestamp.clone(),
                    sender: msg.sender.clone(),
                    message: msg.message.clone(),
                    msg_type: msg.msg_type.clone(),
                },
            );
        }
        let pm = self
            .pm_conversations
            .entry(peer.to_string())
            .or_insert_with(|| PmState {
                name: peer.to_string(),
                messages: Vec::new(),
                unread: 0,
                typing: String::new(),
            });
        let limit = self.settings.log_history_limit.max(20);
        pm.typing.clear();
        pm.messages.push(msg);
        while pm.messages.len() > limit {
            pm.messages.remove(0);
        }
        if !is_active {
            pm.unread += 1;
        }
    }

    fn send_cmd(&self, cmd: &str, data: Option<Value>) {
        let ws = self.ws.clone();
        let cmd = cmd.to_string();
        self.rt.spawn(async move {
            let _ = ws.send_raw(&cmd, data).await;
        });
    }

    fn start_login(&mut self, account: String, password: String) {
        self.loading = true;
        self.error = None;
        let tx = self.bg_tx.clone();
        self.rt.spawn(async move {
            let res = api::get_api_ticket(&account, &password).await;
            let _ = tx.send(BgResult::Login(res));
        });
    }

    fn start_connect(&mut self, ctx: &egui::Context, char_name: String) {
        self.loading = true;
        self.connected = false;
        self.allow_auto_reconnect = true;
        self.reconnect_at = None;
        self.error = None;
        self.character = char_name.clone();
        self.last_logged_character = char_name.clone();
        let _ = storage::save_account(SavedAccount {
            account: self.account.clone(),
            password: self.password_input.clone(),
            last_character: Some(char_name.clone()),
        });
        self.saved_accounts = storage::load_saved_accounts();
        let ws = self.ws.clone();
        let event_tx = self.event_tx.clone();
        let bg_tx = self.bg_tx.clone();
        let ctx = ctx.clone();
        let account = self.account.clone();
        let ticket = self.ticket.clone();
        self.rt.spawn(async move {
            let res = ws.connect(event_tx, ctx.clone(), account, ticket, char_name).await;
            let _ = bg_tx.send(BgResult::Connected(res));
            ctx.request_repaint();
        });
    }

    fn collect_modal_profile_urls(&self) -> Vec<String> {
        let mut urls = Vec::new();
        if let Some(ModalState::Profile {
            data: Some(prof), ..
        }) = &self.modal
        {
            if let Some(imgs) = prof.get("images").and_then(|v| v.as_array()) {
                for im in imgs {
                    if let Some(u) = im.get("url").and_then(|v| v.as_str()) {
                        urls.push(u.to_string());
                    } else if let Some(iid) = im
                        .get("id")
                        .or_else(|| im.get("image_id"))
                        .and_then(|v| {
                            v.as_str()
                                .map(String::from)
                                .or_else(|| v.as_u64().map(|n| n.to_string()))
                        })
                    {
                        let ext = im.get("extension").and_then(|v| v.as_str()).unwrap_or("png");
                        urls.push(format!("https://static.f-list.net/images/charimage/{iid}.{ext}"));
                    }
                }
            }
            if let Some(inlines) = prof.get("inlines").and_then(|v| v.as_object()) {
                for (id, info) in inlines {
                    let hash = info.get("hash").and_then(|v| v.as_str()).unwrap_or("");
                    let ext = info.get("extension").and_then(|v| v.as_str()).unwrap_or("png");
                    if !hash.is_empty() && hash.len() >= 4 {
                        urls.push(format!(
                            "https://static.f-list.net/images/charinline/{}/{}/{}.{}",
                            &hash[0..2],
                            &hash[2..4],
                            hash,
                            ext
                        ));
                    } else if !id.is_empty() {
                        urls.push(format!("https://static.f-list.net/images/charinline/{id}.{ext}"));
                    }
                }
            }
        }
        urls
    }

    fn open_profile(&mut self, name: String) {
        if name.is_empty() || name == "System" || name == "Dice" {
            return;
        }
        self.pending_forget_urls.extend(self.collect_modal_profile_urls());
        self.modal = Some(ModalState::Profile {
            name: name.clone(),
            loading: true,
            error: None,
            data: None,
            tab: ProfileTab::Overview,
            selected_gallery: None,
            image_index: 0,
            preload_index: 0,
            save_status: None,
        });
        let tx = self.bg_tx.clone();
        let account = self.account.clone();
        let ticket = self.ticket.clone();
        self.rt.spawn(async move {
            let res = api::fetch_character_data(&account, &ticket, &name).await;
            let _ = tx.send(BgResult::Profile(name, res));
        });
    }

    fn poll_async(&mut self) {
        while let Ok(msg) = self.bg_rx.try_recv() {
            match msg {
                BgResult::Login(Ok(res)) => {
                    self.loading = false;
                    self.account = res.account.clone();
                    self.ticket = res.ticket;
                    self.characters = res.characters;
                    self.account_friends = res.friends;
                    self.friends.clear();
                    self.bookmarks = res
                        .bookmarks
                        .into_iter()
                        .map(|b| b.to_lowercase())
                        .collect();
                    let prev_last_char = self
                        .saved_accounts
                        .iter()
                        .find(|a| a.account.eq_ignore_ascii_case(&res.account))
                        .and_then(|a| a.last_character.clone())
                        .filter(|c| self.characters.contains(c));
                    self.last_logged_character = prev_last_char.clone().unwrap_or_default();
                    self.selected_character = if !self.last_logged_character.is_empty() {
                        self.last_logged_character.clone()
                    } else if !res.default_character.is_empty() {
                        res.default_character.clone()
                    } else {
                        self.characters.first().cloned().unwrap_or_default()
                    };
                    let _ = storage::save_account(SavedAccount {
                        account: res.account,
                        password: self.password_input.clone(),
                        last_character: prev_last_char,
                    });
                    self.saved_accounts = storage::load_saved_accounts();
                    self.view = View::Characters;
                }
                BgResult::Login(Err(err)) => {
                    self.loading = false;
                    self.error = Some(err);
                }
                BgResult::Connected(Ok(())) => {
                    self.loading = false;
                }
                BgResult::Connected(Err(err)) => {
                    self.loading = false;
                    self.connected = false;
                    self.error = Some(err.clone());
                    if self.view == View::Chat
                        && self.allow_auto_reconnect
                        && !self.character.is_empty()
                    {
                        self.reconnect_at =
                            Some(std::time::Instant::now() + std::time::Duration::from_secs(30));
                        self.add_console(format!("Reconnect failed ({err}). Retrying in 30s..."));
                    }
                }
                BgResult::Profile(name, res) => {
                    if let Some(ModalState::Profile {
                        name: cur_name,
                        loading,
                        error,
                        data,
                        ..
                    }) = &mut self.modal
                    {
                        if *cur_name == name {
                            *loading = false;
                            match res {
                                Ok(val) => *data = Some(val),
                                Err(e) => *error = Some(e),
                            }
                        }
                    }
                }
                BgResult::MemoLoaded(name, res) => {
                    if let Some(ModalState::Memo {
                        name: cur_name,
                        target_id,
                        note,
                        loading,
                        error,
                        ..
                    }) = &mut self.modal
                    {
                        if *cur_name == name {
                            *loading = false;
                            match res {
                                Ok(memo) => {
                                    *target_id = Some(memo.id);
                                    *note = memo.note;
                                }
                                Err(e) => *error = Some(e),
                            }
                        }
                    }
                }
                BgResult::MemoSaved(name, res) => {
                    let mut saved_ok = false;
                    if let Some(ModalState::Memo {
                        name: cur_name,
                        saving,
                        error,
                        ..
                    }) = &mut self.modal
                    {
                        if *cur_name == name {
                            *saving = false;
                            match res {
                                Ok(_) => saved_ok = true,
                                Err(e) => *error = Some(e),
                            }
                        }
                    }
                    if saved_ok {
                        self.modal = None;
                        self.add_console(format!("Saved memo for {name}."));
                    }
                }
                BgResult::BookmarkToggled(user, added, res) => match res {
                    Ok(()) => {
                        self.add_console(format!(
                            "{} {}.",
                            if added { "Bookmarked" } else { "Unbookmarked" },
                            user
                        ));
                    }
                    Err(err) => {
                        if added {
                            self.bookmarks.remove(&user.to_lowercase());
                        } else {
                            self.bookmarks.insert(user.to_lowercase());
                        }
                        self.add_console(format!("Bookmark error for {user}: {err}"));
                    }
                },
                BgResult::ImageSaved(char_name, res) => {
                    let msg = match &res {
                        Ok(path) => format!("Saved image to {path}"),
                        Err(err) => format!("Save failed: {err}"),
                    };
                    if let Some(ModalState::Profile {
                        name: cur_name,
                        save_status,
                        ..
                    }) = &mut self.modal
                    {
                        if *cur_name == char_name {
                            *save_status = Some(msg.clone());
                        }
                    }
                    self.add_console(msg);
                }
                BgResult::Apod(Some((url, credit))) => {
                    self.apod_image_url = Some(url);
                    self.apod_credit = credit;
                }
                BgResult::Apod(None) => {}
                BgResult::ReportSubmitted {
                    target,
                    tab_name,
                    report_msg,
                    res,
                } => match res {
                    Ok(log_id) => {
                        self.send_cmd(
                            "SFC",
                            Some(json!({
                                "action": "report",
                                "logid": log_id,
                                "report": report_msg,
                                "tab": tab_name
                            })),
                        );
                        self.modal = None;
                        self.add_console(format!("Submitted moderator report for {target}."));
                    }
                    Err(err) => {
                        if let Some(ModalState::Report {
                            target: cur_t,
                            submitting,
                            error,
                            ..
                        }) = &mut self.modal
                        {
                            if *cur_t == target {
                                *submitting = false;
                                *error = Some(err);
                            }
                        }
                    }
                },
            }
        }

        while let Ok(ev) = self.event_rx.try_recv() {
            self.handle_fchat_event(ev);
        }
    }

    fn handle_fchat_event(&mut self, ev: FChatEvent) {
        let data = ev.data;
        match ev.cmd.as_str() {
            "IDN" => {
                self.view = View::Chat;
                self.connected = true;
                self.allow_auto_reconnect = true;
                self.reconnect_at = None;
                self.reconnect_attempt = 0;
                let char_name = data
                    .get("character")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&self.character)
                    .to_string();
                self.friends = self
                    .account_friends
                    .iter()
                    .filter(|f| f.source_name.eq_ignore_ascii_case(&char_name))
                    .map(|f| f.dest_name.to_lowercase())
                    .collect();
                self.add_console(format!("Identified as {char_name}"));
                self.send_cmd("CHA", None);
                self.send_cmd("ORS", None);
                for ch_id in self.settings.pinned_channels.clone() {
                    self.send_cmd("JCH", Some(json!({ "channel": ch_id })));
                }
                for peer in self.settings.pinned_pms.clone() {
                    self.ensure_pm_open(&peer, false);
                }
            }
            "CON" => {
                let count = data.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
                self.add_console(format!("Connected. {count} users online."));
            }
            "NLN" => {
                if let Some(id) = data.get("identity").and_then(|v| v.as_str()) {
                    let gender = data.get("gender").and_then(|v| v.as_str()).unwrap_or("None").to_string();
                    let status = data.get("status").and_then(|v| v.as_str()).unwrap_or("online").to_string();
                    self.online_users.insert(
                        id.to_string(),
                        OnlineUser {
                            gender,
                            status,
                            statusmsg: String::new(),
                        },
                    );
                }
            }
            "FLN" => {
                if let Some(ch) = data.get("character").and_then(|v| v.as_str()) {
                    self.online_users.remove(ch);
                    for room in self.joined_channels.values_mut() {
                        room.users.remove(ch);
                    }
                }
            }
            "STA" => {
                if let Some(ch) = data.get("character").and_then(|v| v.as_str()) {
                    let status = data.get("status").and_then(|v| v.as_str()).unwrap_or("online").to_string();
                    let statusmsg = data.get("statusmsg").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let entry = self.online_users.entry(ch.to_string()).or_insert(OnlineUser {
                        gender: "None".to_string(),
                        status: status.clone(),
                        statusmsg: statusmsg.clone(),
                    });
                    entry.status = status.clone();
                    entry.statusmsg = statusmsg.clone();
                    if ch == self.character {
                        self.my_status = status;
                        self.my_statusmsg = statusmsg;
                    }
                }
            }
            "LIS" => {
                if let Some(arr) = data.get("characters").and_then(|v| v.as_array()) {
                    for item in arr {
                        if let Some(row) = item.as_array() {
                            let name = row.first().and_then(|v| v.as_str()).unwrap_or_default();
                            let gender = row.get(1).and_then(|v| v.as_str()).unwrap_or("None");
                            let status = row.get(2).and_then(|v| v.as_str()).unwrap_or("online");
                            let statusmsg = row.get(3).and_then(|v| v.as_str()).unwrap_or("");
                            if !name.is_empty() {
                                self.online_users.insert(
                                    name.to_string(),
                                    OnlineUser {
                                        gender: gender.to_string(),
                                        status: status.to_string(),
                                        statusmsg: statusmsg.to_string(),
                                    },
                                );
                            }
                        }
                    }
                }
            }
            "IGN" => {
                let action = data.get("action").and_then(|v| v.as_str()).unwrap_or("");
                if action == "init" {
                    if let Some(chars) = data.get("characters").and_then(|v| v.as_array()) {
                        self.ignored = chars
                            .iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect();
                    }
                } else if action == "add" {
                    if let Some(c) = data.get("character").and_then(|v| v.as_str()) {
                        self.ignored.insert(c.to_string());
                    }
                } else if action == "delete" {
                    if let Some(c) = data.get("character").and_then(|v| v.as_str()) {
                        self.ignored.remove(c);
                    }
                }
            }
            "ADL" => {
                if let Some(ops) = data.get("ops").and_then(|v| v.as_array()) {
                    self.global_ops = ops
                        .iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_lowercase()))
                        .collect();
                }
            }
            "FRL" => {
                if let Some(chars) = data.get("characters").and_then(|v| v.as_array()) {
                    for c in chars.iter().filter_map(|v| v.as_str()) {
                        self.friends.insert(c.to_lowercase());
                    }
                }
            }
            "COL" => {
                let id = data.get("channel").and_then(|v| v.as_str()).unwrap_or("");
                if let Some(ch) = self.joined_channels.get_mut(id) {
                    if let Some(oplist) = data.get("oplist").and_then(|v| v.as_array()) {
                        ch.ops = oplist
                            .iter()
                            .filter_map(|v| v.as_str().map(|s| s.to_lowercase()))
                            .collect();
                    }
                }
            }
            "COA" => {
                let id = data.get("channel").and_then(|v| v.as_str()).unwrap_or("");
                if let (Some(ch), Some(who)) = (
                    self.joined_channels.get_mut(id),
                    data.get("character").and_then(|v| v.as_str()),
                ) {
                    ch.ops.insert(who.to_lowercase());
                }
            }
            "COR" => {
                let id = data.get("channel").and_then(|v| v.as_str()).unwrap_or("");
                if let (Some(ch), Some(who)) = (
                    self.joined_channels.get_mut(id),
                    data.get("character").and_then(|v| v.as_str()),
                ) {
                    ch.ops.remove(&who.to_lowercase());
                }
            }
            "CBL" => {
                let id = data.get("channel").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let list: Vec<String> = data
                    .get("banlist")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                    .unwrap_or_default();
                let msg = if list.is_empty() {
                    "Channel banlist is empty.".to_string()
                } else {
                    format!("Channel banlist: {}", list.join(", "))
                };
                self.push_channel_msg(
                    &id,
                    ChatMessage {
                        timestamp: Self::now_time(),
                        sender: "System".to_string(),
                        message: msg,
                        msg_type: "system".to_string(),
                        mention: false,
                    },
                );
            }
            "CKU" | "CBU" | "CTU" => {
                let id = data.get("channel").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let who = data.get("character").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let op = data.get("operator").and_then(|v| v.as_str()).unwrap_or("Moderator");
                if let Some(ch) = self.joined_channels.get_mut(&id) {
                    ch.users.remove(&who);
                }
                let action_text = match ev.cmd.as_str() {
                    "CKU" => format!("{who} was kicked from the channel by {op}."),
                    "CBU" => format!("{who} was banned from the channel by {op}."),
                    _ => {
                        let len = data.get("length").and_then(|v| v.as_u64()).unwrap_or(0);
                        format!("{who} was timed out for {len} minute(s) by {op}.")
                    }
                };
                if !who.is_empty() {
                    self.push_channel_msg(
                        &id,
                        ChatMessage {
                            timestamp: Self::now_time(),
                            sender: "System".to_string(),
                            message: action_text,
                            msg_type: "system".to_string(),
                            mention: false,
                        },
                    );
                }
            }
            "CSO" => {
                let id = data.get("channel").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let who = data.get("character").and_then(|v| v.as_str()).unwrap_or("");
                if !who.is_empty() {
                    self.push_channel_msg(
                        &id,
                        ChatMessage {
                            timestamp: Self::now_time(),
                            sender: "System".to_string(),
                            message: format!("{who} is now the channel owner."),
                            msg_type: "system".to_string(),
                            mention: false,
                        },
                    );
                }
            }
            "CHA" => {
                self.public_channels = Self::parse_channel_list(&data);
            }
            "ORS" => {
                self.private_channels = Self::parse_channel_list(&data);
            }
            "JCH" => {
                let id = data.get("channel").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if !id.is_empty() {
                    let title = data.get("title").and_then(|v| v.as_str()).unwrap_or(&id).to_string();
                    if !self.joined_channels.contains_key(&id) {
                        let history: Vec<ChatMessage> = if self.settings.log_messages && !self.character.is_empty() {
                            storage::read_logs(&self.character, &id, self.settings.log_history_limit.max(20))
                                .into_iter()
                                .map(|e| ChatMessage {
                                    timestamp: e.timestamp,
                                    sender: e.sender,
                                    message: e.message,
                                    msg_type: e.msg_type,
                                    mention: false,
                                })
                                .collect()
                        } else {
                            Vec::new()
                        };
                        self.joined_channels.insert(
                            id.clone(),
                            ChannelState {
                                id: id.clone(),
                                title,
                                topic: String::new(),
                                topic_collapsed: false,
                                sending_ads: false,
                                users: HashSet::new(),
                                ops: HashSet::new(),
                                messages: history,
                                unread: 0,
                                view_mode: ViewMode::Both,
                            },
                        );
                        self.active_tab = ActiveTab::Channel(id.clone());
                    }
                    if let Some(who) = data
                        .get("character")
                        .and_then(|c| c.get("identity"))
                        .and_then(|v| v.as_str())
                    {
                        if let Some(ch) = self.joined_channels.get_mut(&id) {
                            ch.users.insert(who.to_string());
                        }
                    }
                }
            }
            "LCH" => {
                let id = data.get("channel").and_then(|v| v.as_str()).unwrap_or("");
                let who = data.get("character").and_then(|v| v.as_str()).unwrap_or("");
                if who == self.character {
                    self.joined_channels.remove(id);
                    if self.active_tab == ActiveTab::Channel(id.to_string()) {
                        self.active_tab = ActiveTab::Console;
                    }
                } else if let Some(ch) = self.joined_channels.get_mut(id) {
                    ch.users.remove(who);
                }
            }
            "ICH" => {
                let id = data.get("channel").and_then(|v| v.as_str()).unwrap_or("");
                if let Some(ch) = self.joined_channels.get_mut(id) {
                    if let Some(users) = data.get("users").and_then(|v| v.as_array()) {
                        ch.users = users
                            .iter()
                            .filter_map(|u| u.get("identity").and_then(|v| v.as_str()).map(String::from))
                            .collect();
                    }
                }
            }
            "CDS" => {
                let id = data.get("channel").and_then(|v| v.as_str()).unwrap_or("");
                if let Some(ch) = self.joined_channels.get_mut(id) {
                    ch.topic = data.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string();
                }
            }
            "MSG" => {
                let sender = data.get("character").and_then(|v| v.as_str()).unwrap_or("");
                if self.ignored.contains(sender) {
                    return;
                }
                let ch_id = data.get("channel").and_then(|v| v.as_str()).unwrap_or("");
                let text = data.get("message").and_then(|v| v.as_str()).unwrap_or("");
                let mention = self.check_mention(text);
                self.push_channel_msg(
                    ch_id,
                    ChatMessage {
                        timestamp: Self::now_time(),
                        sender: sender.to_string(),
                        message: text.to_string(),
                        msg_type: "chat".to_string(),
                        mention,
                    },
                );
            }
            "LRP" => {
                let sender = data.get("character").and_then(|v| v.as_str()).unwrap_or("");
                if self.ignored.contains(sender) {
                    return;
                }
                let ch_id = data.get("channel").and_then(|v| v.as_str()).unwrap_or("");
                let text = data.get("message").and_then(|v| v.as_str()).unwrap_or("");
                self.push_channel_msg(
                    ch_id,
                    ChatMessage {
                        timestamp: Self::now_time(),
                        sender: sender.to_string(),
                        message: text.to_string(),
                        msg_type: "ad".to_string(),
                        mention: false,
                    },
                );
            }
            "PRI" => {
                let sender = data.get("character").and_then(|v| v.as_str()).unwrap_or("");
                if self.ignored.contains(sender) {
                    return;
                }
                let text = data.get("message").and_then(|v| v.as_str()).unwrap_or("");
                self.push_pm_msg(
                    sender,
                    ChatMessage {
                        timestamp: Self::now_time(),
                        sender: sender.to_string(),
                        message: text.to_string(),
                        msg_type: "chat".to_string(),
                        mention: false,
                    },
                );
            }
            "TPN" => {
                let sender = data.get("character").and_then(|v| v.as_str()).unwrap_or("");
                let st = data.get("status").and_then(|v| v.as_str()).unwrap_or("");
                if let Some(pm) = self.pm_conversations.get_mut(sender) {
                    pm.typing = match st {
                        "typing" => "typing...".to_string(),
                        "paused" => "paused".to_string(),
                        _ => String::new(),
                    };
                }
            }
            "ERR" => {
                let num = data.get("number").and_then(|v| v.as_i64()).unwrap_or(0);
                let msg = data.get("message").and_then(|v| v.as_str()).unwrap_or("Error");
                if matches!(num, 2 | 9 | 30 | 31 | 33 | 39 | 40) {
                    self.allow_auto_reconnect = false;
                    self.reconnect_at = None;
                }
                self.add_console(format!("Error ({num}): {msg}"));
            }
            "SYS" => {
                let msg = data.get("message").and_then(|v| v.as_str()).unwrap_or("");
                if let Some(ch_id) = data.get("channel").and_then(|v| v.as_str()) {
                    self.push_channel_msg(
                        ch_id,
                        ChatMessage {
                            timestamp: Self::now_time(),
                            sender: "System".to_string(),
                            message: msg.to_string(),
                            msg_type: "system".to_string(),
                            mention: false,
                        },
                    );
                } else {
                    self.add_console(msg);
                }
            }
            "RTB" => {
                let rtb_type = data.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if rtb_type == "trackadd" {
                    if let Some(name) = data.get("name").and_then(|v| v.as_str()) {
                        self.bookmarks.insert(name.to_lowercase());
                    }
                } else if rtb_type == "trackrem" {
                    if let Some(name) = data.get("name").and_then(|v| v.as_str()) {
                        self.bookmarks.remove(&name.to_lowercase());
                    }
                }
            }
            "DISCONNECTED" => {
                self.connected = false;
                if self.view == View::Chat
                    && self.allow_auto_reconnect
                    && !self.character.is_empty()
                {
                    let delay = if self.reconnect_attempt == 0 { 10 } else { 30 };
                    self.reconnect_at =
                        Some(std::time::Instant::now() + std::time::Duration::from_secs(delay));
                    self.add_console(format!(
                        "Disconnected from F-Chat server. Reconnecting in {delay}s..."
                    ));
                } else {
                    self.add_console("Disconnected from F-Chat server.");
                }
            }
            _ => {}
        }
    }

    fn parse_channel_list(data: &Value) -> Vec<ChannelSummary> {
        data.get("channels")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let name = item.get("name").and_then(|v| v.as_str())?.to_string();
                        let title = item
                            .get("title")
                            .and_then(|v| v.as_str())
                            .unwrap_or(&name)
                            .to_string();
                        let characters = item.get("characters").and_then(|v| v.as_u64()).unwrap_or(0);
                        Some(ChannelSummary {
                            name,
                            title,
                            characters,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn send_chat_input(&mut self) {
        let text = self.chat_input.trim().to_string();
        if text.is_empty() {
            return;
        }
        self.chat_input.clear();

        if let Some(stripped) = text.strip_prefix('/') {
            let mut parts = stripped.splitn(2, char::is_whitespace);
            let cmd = parts.next().unwrap_or("").to_lowercase();
            let rest = parts.next().unwrap_or("").trim();

            match cmd.as_str() {
                "join" if !rest.is_empty() => {
                    self.send_cmd("JCH", Some(json!({ "channel": rest })));
                    return;
                }
                "priv" if !rest.is_empty() => {
                    self.pm_conversations
                        .entry(rest.to_string())
                        .or_insert_with(|| PmState {
                            name: rest.to_string(),
                            messages: Vec::new(),
                            unread: 0,
                            typing: String::new(),
                        });
                    self.active_tab = ActiveTab::Pm(rest.to_string());
                    return;
                }
                "status" if !rest.is_empty() => {
                    let mut sp = rest.splitn(2, char::is_whitespace);
                    let st = sp.next().unwrap_or("online").to_lowercase();
                    let sm = sp.next().unwrap_or("").trim().to_string();
                    self.my_status = st.clone();
                    self.my_statusmsg = sm.clone();
                    self.send_cmd("STA", Some(json!({ "status": st, "statusmsg": sm })));
                    return;
                }
                "ad" if !rest.is_empty() => {
                    if let ActiveTab::Channel(ch_id) = self.active_tab.clone() {
                        self.send_cmd("LRP", Some(json!({ "channel": ch_id, "message": rest })));
                        self.push_channel_msg(
                            &ch_id,
                            ChatMessage {
                                timestamp: Self::now_time(),
                                sender: self.character.clone(),
                                message: rest.to_string(),
                                msg_type: "ad".to_string(),
                                mention: false,
                            },
                        );
                    }
                    return;
                }
                "roll" => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        let dice = if rest.is_empty() { "1d20" } else { rest };
                        self.send_cmd("RLL", Some(json!({ "channel": ch_id, "dice": dice })));
                    }
                    return;
                }
                "ignore" if !rest.is_empty() => {
                    self.send_cmd("IGN", Some(json!({ "action": "add", "character": rest })));
                    return;
                }
                "unignore" if !rest.is_empty() => {
                    self.send_cmd("IGN", Some(json!({ "action": "delete", "character": rest })));
                    return;
                }
                "clear" => {
                    match &self.active_tab {
                        ActiveTab::Console => self.console_messages.clear(),
                        ActiveTab::Channel(id) => {
                            if let Some(ch) = self.joined_channels.get_mut(id) {
                                ch.messages.clear();
                            }
                        }
                        ActiveTab::Pm(peer) => {
                            if let Some(pm) = self.pm_conversations.get_mut(peer) {
                                pm.messages.clear();
                            }
                        }
                    }
                    return;
                }
                "kick" if !rest.is_empty() => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        self.send_cmd("CKU", Some(json!({ "channel": ch_id, "character": rest })));
                    }
                    return;
                }
                "ban" if !rest.is_empty() => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        self.send_cmd("CBU", Some(json!({ "channel": ch_id, "character": rest })));
                    }
                    return;
                }
                "unban" if !rest.is_empty() => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        self.send_cmd("CUB", Some(json!({ "channel": ch_id, "character": rest })));
                    }
                    return;
                }
                "timeout" if !rest.is_empty() => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        if let Some((target, mins)) = Self::parse_timeout_args(rest) {
                            self.send_cmd(
                                "CTU",
                                Some(json!({ "channel": ch_id, "character": target, "length": mins })),
                            );
                        } else {
                            self.add_console("Usage: /timeout <character>, <minutes>");
                        }
                    }
                    return;
                }
                "op" if !rest.is_empty() => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        self.send_cmd("COA", Some(json!({ "channel": ch_id, "character": rest })));
                    }
                    return;
                }
                "deop" if !rest.is_empty() => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        self.send_cmd("COR", Some(json!({ "channel": ch_id, "character": rest })));
                    }
                    return;
                }
                "setowner" if !rest.is_empty() => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        self.send_cmd("CSO", Some(json!({ "channel": ch_id, "character": rest })));
                    }
                    return;
                }
                "setdescription" => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        self.send_cmd("CDS", Some(json!({ "channel": ch_id, "description": rest })));
                    }
                    return;
                }
                "setmode" if !rest.is_empty() => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        let mode = rest.to_lowercase();
                        if matches!(mode.as_str(), "chat" | "ads" | "both") {
                            self.send_cmd("RMO", Some(json!({ "channel": ch_id, "mode": mode })));
                        } else {
                            self.add_console("Usage: /setmode <chat|ads|both>");
                        }
                    }
                    return;
                }
                "makeroom" if !rest.is_empty() => {
                    self.send_cmd("CCR", Some(json!({ "channel": rest })));
                    return;
                }
                "openroom" => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        self.send_cmd("RST", Some(json!({ "channel": ch_id, "status": "public" })));
                    }
                    return;
                }
                "closeroom" => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        self.send_cmd("RST", Some(json!({ "channel": ch_id, "status": "private" })));
                    }
                    return;
                }
                "banlist" => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        self.send_cmd("CBL", Some(json!({ "channel": ch_id })));
                    }
                    return;
                }
                "oplist" => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        self.send_cmd("COL", Some(json!({ "channel": ch_id })));
                    }
                    return;
                }
                "invite" if !rest.is_empty() => {
                    if let ActiveTab::Channel(ch_id) = &self.active_tab {
                        self.send_cmd("CIU", Some(json!({ "channel": ch_id, "character": rest })));
                    }
                    return;
                }
                "help" => {
                    self.add_console("User commands: /join <channel>, /priv <char>, /ad <msg>, /me <action>, /status <online|looking|busy|away|dnd> [msg], /roll [dice], /ignore <char>, /unignore <char>, /clear");
                    self.add_console("Channel admin commands: /kick <char>, /ban <char>, /unban <char>, /timeout <char>, <mins>, /op <char>, /deop <char>, /setowner <char>, /setdescription <text>, /setmode <chat|ads|both>, /makeroom <title>, /openroom, /closeroom, /banlist, /oplist, /invite <char>");
                    return;
                }
                _ => {}
            }
        }

        match self.active_tab.clone() {
            ActiveTab::Channel(ch_id) => {
                let is_ad = self
                    .joined_channels
                    .get(&ch_id)
                    .is_some_and(|c| c.sending_ads);
                if is_ad {
                    self.send_cmd("LRP", Some(json!({ "channel": ch_id, "message": text })));
                    self.push_channel_msg(
                        &ch_id,
                        ChatMessage {
                            timestamp: Self::now_time(),
                            sender: self.character.clone(),
                            message: text,
                            msg_type: "ad".to_string(),
                            mention: false,
                        },
                    );
                } else {
                    self.send_cmd("MSG", Some(json!({ "channel": ch_id, "message": text })));
                    self.push_channel_msg(
                        &ch_id,
                        ChatMessage {
                            timestamp: Self::now_time(),
                            sender: self.character.clone(),
                            message: text,
                            msg_type: "chat".to_string(),
                            mention: false,
                        },
                    );
                }
            }
            ActiveTab::Pm(peer) => {
                self.send_cmd("PRI", Some(json!({ "recipient": peer, "message": text })));
                self.push_pm_msg(
                    &peer,
                    ChatMessage {
                        timestamp: Self::now_time(),
                        sender: self.character.clone(),
                        message: text,
                        msg_type: "chat".to_string(),
                        mention: false,
                    },
                );
            }
            ActiveTab::Console => {}
        }
    }

    fn render_login(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(url) = &self.apod_image_url {
                let rect = ui.max_rect();
                egui::Image::new(url.as_str())
                    .tint(Color32::from_white_alpha(210))
                    .paint_at(ui, rect);
            }
        });
        egui::Area::new(egui::Id::new("login_card"))
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add(
                        egui::Image::new(egui::include_image!("../assets/icon.png"))
                            .fit_to_exact_size(Vec2::splat(112.0)),
                    );
                    ui.add_space(10.0);
                    let pc = self.active_theme.panel_color;
                    egui::Frame::group(ui.style())
                        .fill(Color32::from_rgba_unmultiplied(pc[0], pc[1], pc[2], 232))
                        .inner_margin(24.0)
                        .rounding(10.0)
                        .show(ui, |ui| {
                            ui.set_width(360.0);
                            ui.heading("Skub-Chat (Pure Rust)");
                            ui.label(RichText::new("Zero-WebView Native Edition").weak());
                            ui.add_space(12.0);

                            if let Some(err) = &self.error {
                                ui.colored_label(Color32::from_rgb(255, 110, 110), err);
                                ui.add_space(8.0);
                            }

                            if !self.saved_accounts.is_empty() {
                                let current_label = self
                                    .selected_saved_idx
                                    .and_then(|idx| self.saved_accounts.get(idx))
                                    .map(|a| a.account.as_str())
                                    .unwrap_or("-- Select saved account --");
                                egui::ComboBox::from_label("Saved Accounts")
                                    .selected_text(current_label)
                                    .show_ui(ui, |ui| {
                                        for (idx, acc) in self.saved_accounts.iter().enumerate() {
                                            if ui
                                                .selectable_label(
                                                    self.selected_saved_idx == Some(idx),
                                                    &acc.account,
                                                )
                                                .clicked()
                                            {
                                                self.selected_saved_idx = Some(idx);
                                                self.account_input = acc.account.clone();
                                                self.password_input = acc.password.clone();
                                            }
                                        }
                                    });
                                ui.add_space(8.0);
                            }

                            ui.label("Account");
                            ui.add(egui::TextEdit::singleline(&mut self.account_input).desired_width(f32::INFINITY));
                            ui.add_space(6.0);
                            ui.label("Password");
                            let pwd_resp = ui.add(
                                egui::TextEdit::singleline(&mut self.password_input)
                                    .password(true)
                                    .desired_width(f32::INFINITY),
                            );
                            ui.add_space(12.0);

                            let submit_enter =
                                pwd_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let clicked = ui
                                .add_enabled(
                                    !self.loading && !self.account_input.is_empty(),
                                    egui::Button::new(if self.loading { "Logging in..." } else { "Log In" }),
                                )
                                .clicked();
                            if (clicked || submit_enter) && !self.loading {
                                self.start_login(self.account_input.clone(), self.password_input.clone());
                            }
                        });
                });
            });

        egui::Area::new(egui::Id::new("nasa_apod_credit"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-12.0, -10.0))
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_black_alpha(165))
                    .rounding(6.0)
                    .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                    .show(ui, |ui| {
                        ui.hyperlink_to(
                            RichText::new(&self.apod_credit)
                                .small()
                                .color(Color32::from_rgb(230, 236, 245)),
                            "https://science.nasa.gov/apod/",
                        );
                    });
            });
    }

    fn render_characters(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |_ui| {});
        egui::Area::new(egui::Id::new("char_select_card"))
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Frame::group(ui.style())
                    .inner_margin(24.0)
                    .rounding(10.0)
                    .show(ui, |ui| {
                        ui.set_width(580.0);
                        ui.heading("Select Character");
                        ui.label(RichText::new(format!("Logged in as {}", self.account)).weak());
                        ui.add_space(8.0);

                        if let Some(err) = &self.error {
                            ui.colored_label(Color32::from_rgb(255, 110, 110), err);
                            ui.add_space(6.0);
                        }

                        if !self.last_logged_character.is_empty() {
                            ctx.request_repaint_after(std::time::Duration::from_millis(33));
                        }
                        let glow_pulse = (ctx.input(|i| i.time) * 2.4).sin() as f32 * 0.5 + 0.5;

                        let mut connect_now: Option<String> = None;
                        ScrollArea::vertical().id_salt("char_select_scroll").max_height(360.0).show(ui, |ui| {
                            egui::Grid::new("char_select_grid")
                                .num_columns(2)
                                .spacing([16.0, 12.0])
                                .show(ui, |ui| {
                                    for (idx, ch) in self.characters.iter().enumerate() {
                                        let selected = self.selected_character == *ch;
                                        let is_last_logged = !self.last_logged_character.is_empty()
                                            && *ch == self.last_logged_character;

                                        let mut card_frame = egui::Frame::none()
                                            .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                                            .rounding(10.0);
                                        if is_last_logged {
                                            let fill_a = (20.0 + glow_pulse * 14.0) as u8;
                                            let border_a = (195.0 + glow_pulse * 60.0) as u8;
                                            card_frame = card_frame
                                                .fill(Color32::from_rgba_unmultiplied(255, 195, 50, fill_a))
                                                .stroke(Stroke::new(
                                                    1.6_f32,
                                                    Color32::from_rgba_unmultiplied(255, 215, 85, border_a),
                                                ));
                                        }

                                        let frame_resp = card_frame.show(ui, |ui| {
                                            ui.set_width(248.0);
                                            ui.horizontal(|ui| {
                                                let img_resp = ui.add(
                                                    egui::Image::new(Self::avatar_url(ch))
                                                        .fit_to_exact_size(Vec2::splat(56.0))
                                                        .rounding(8.0)
                                                        .sense(egui::Sense::click()),
                                                );
                                                let name_rt = if is_last_logged {
                                                    RichText::new(ch)
                                                        .family(bold_family())
                                                        .strong()
                                                        .color(Color32::from_rgb(255, 224, 125))
                                                } else {
                                                    RichText::new(ch).family(bold_family()).strong()
                                                };
                                                let lbl_resp = ui.selectable_label(selected, name_rt);
                                                if img_resp.clicked() || lbl_resp.clicked() {
                                                    self.selected_character = ch.clone();
                                                }
                                                if img_resp.double_clicked() || lbl_resp.double_clicked() {
                                                    self.selected_character = ch.clone();
                                                    connect_now = Some(ch.clone());
                                                }
                                            });
                                        });

                                        if is_last_logged {
                                            let rect = frame_resp.response.rect;
                                            let painter = ui.painter();
                                            for (expand, base_a) in [(6.5_f32, 16.0_f32), (4.0, 32.0), (2.0, 58.0)] {
                                                let alpha = (base_a + glow_pulse * (base_a * 0.45)).min(255.0) as u8;
                                                painter.rect_stroke(
                                                    rect.expand(expand),
                                                    10.0 + expand * 0.6,
                                                    Stroke::new(
                                                        2.2_f32,
                                                        Color32::from_rgba_unmultiplied(255, 200, 55, alpha),
                                                    ),
                                                );
                                            }
                                        }

                                        if idx % 2 == 1 {
                                            ui.end_row();
                                        }
                                    }
                                });
                        });
                        if let Some(chosen) = connect_now {
                            if !self.loading {
                                self.start_connect(ctx, chosen);
                            }
                        }

                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Back").clicked() {
                                self.view = View::Login;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add_enabled(
                                        !self.selected_character.is_empty() && !self.loading,
                                        egui::Button::new(if self.loading {
                                            "Connecting..."
                                        } else {
                                            "Go Chat"
                                        }),
                                    )
                                    .clicked()
                                {
                                    let chosen = self.selected_character.clone();
                                    self.start_connect(ctx, chosen);
                                }
                            });
                        });
                    });
            });
    }

    fn render_chat(&mut self, ctx: &egui::Context) {
        let mut pending_open_profile: Option<String> = None;
        let mut pending_join_channel: Option<String> = None;
        let mut pending_user_menu: Option<UserMenuAction> = None;

        // Left Sidebar
        egui::SidePanel::left("hz_sidebar")
            .exact_width(230.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Image::new(Self::avatar_url(&self.character))
                            .fit_to_exact_size(Vec2::splat(32.0))
                            .rounding(5.0),
                    );
                    ui.vertical(|ui| {
                        let self_resp = ui
                            .link(
                                RichText::new(&self.character)
                                    .family(bold_family())
                                    .strong(),
                            )
                            .on_hover_text("Click to change status (Right-click for menu)");
                        attach_user_context_menu(
                            &self_resp,
                            &self.character,
                            &self.character,
                            self.user_menu_flags(&self.character),
                            &mut pending_user_menu,
                        );
                        if self_resp.clicked() {
                            self.modal = Some(ModalState::Status {
                                status: self.my_status.clone(),
                                statusmsg: self.my_statusmsg.clone(),
                            });
                        }
                        let st_text = if self.my_statusmsg.is_empty() {
                            self.my_status.clone()
                        } else {
                            format!("{} — {}", self.my_status, self.my_statusmsg)
                        };
                        ui.label(RichText::new(st_text).small().weak());
                        if self.connected {
                            ui.label(
                                RichText::new("● Connected")
                                    .small()
                                    .color(Color32::from_rgb(70, 210, 110)),
                            );
                        } else if self.loading {
                            ui.label(
                                RichText::new("● Connecting...")
                                    .small()
                                    .color(Color32::from_rgb(245, 195, 65)),
                            );
                        } else {
                            let wait_secs = self.reconnect_at.map(|at| {
                                at.saturating_duration_since(std::time::Instant::now())
                                    .as_secs()
                            });
                            let label = match wait_secs {
                                Some(s) => format!("● Reconnecting in {s}s"),
                                None => "● Disconnected".to_string(),
                            };
                            ui.label(
                                RichText::new(label)
                                    .small()
                                    .color(Color32::from_rgb(255, 105, 105)),
                            );
                            if ui.small_button("Reconnect Now").clicked() && !self.character.is_empty() {
                                let ch = self.character.clone();
                                self.start_connect(ctx, ch);
                            }
                        }
                    });
                });
                ui.separator();

                ScrollArea::vertical().id_salt("sidebar_scroll").max_height(ui.available_height() - 40.0).show(ui, |ui| {
                    if ui
                        .selectable_label(self.active_tab == ActiveTab::Console, "Console")
                        .clicked()
                    {
                        self.active_tab = ActiveTab::Console;
                    }

                    ui.add_space(6.0);
                    ui.label(RichText::new("PMs").small().strong());
                    let pms: Vec<(String, usize)> = self
                        .pm_conversations
                        .values()
                        .map(|p| (p.name.clone(), p.unread))
                        .collect();
                    let mut toggle_pin_pm: Option<String> = None;
                    let mut close_pm: Option<String> = None;
                    for (peer, unread) in pms {
                        let is_active = self.active_tab == ActiveTab::Pm(peer.clone());
                        let is_pinned = self
                            .settings
                            .pinned_pms
                            .iter()
                            .any(|x| x.eq_ignore_ascii_case(&peer));
                        let row_fill = if is_active {
                            Color32::from_rgb(20, 82, 185)
                        } else {
                            Color32::from_rgb(32, 34, 40)
                        };
                        egui::Frame::none()
                            .fill(row_fill)
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(52, 55, 64)))
                            .rounding(3.0)
                            .inner_margin(egui::Margin::symmetric(4.0, 4.0))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let av_resp = ui.add(
                                        egui::Image::new(Self::avatar_url(&peer))
                                            .fit_to_exact_size(Vec2::splat(36.0))
                                            .rounding(3.0)
                                            .sense(egui::Sense::click()),
                                    );
                                    attach_user_context_menu(
                                        &av_resp,
                                        &peer,
                                        &self.character,
                                        self.user_menu_flags(&peer),
                                        &mut pending_user_menu,
                                    );
                                    if av_resp.clicked() {
                                        if let Some(pm) = self.pm_conversations.get_mut(&peer) {
                                            pm.unread = 0;
                                        }
                                        self.active_tab = ActiveTab::Pm(peer.clone());
                                    }

                                    ui.vertical(|ui| {
                                        let label = if unread > 0 {
                                            format!("{peer} ({unread})")
                                        } else {
                                            peer.clone()
                                        };
                                        let resp = ui.selectable_label(
                                            false,
                                            RichText::new(label).family(bold_family()).strong(),
                                        );
                                        attach_user_context_menu(
                                            &resp,
                                            &peer,
                                            &self.character,
                                            self.user_menu_flags(&peer),
                                            &mut pending_user_menu,
                                        );
                                        if resp.clicked() {
                                            if let Some(pm) = self.pm_conversations.get_mut(&peer) {
                                                pm.unread = 0;
                                            }
                                            self.active_tab = ActiveTab::Pm(peer.clone());
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if ui.small_button("✖").on_hover_text("Close PM").clicked() {
                                                close_pm = Some(peer.clone());
                                            }
                                            let pin_icon = if is_pinned { "🟢" } else { "🔴" };
                                            if ui
                                                .small_button(pin_icon)
                                                .on_hover_text(if is_pinned { "Pinned (click to unpin)" } else { "Unpinned (click to pin)" })
                                                .clicked()
                                            {
                                                toggle_pin_pm = Some(peer.clone());
                                            }
                                        });
                                    });
                                });
                            });
                        ui.add_space(2.0);
                    }
                    if let Some(pin_peer) = toggle_pin_pm {
                        if self.settings.pinned_pms.iter().any(|x| x.eq_ignore_ascii_case(&pin_peer)) {
                            self.settings.pinned_pms.retain(|x| !x.eq_ignore_ascii_case(&pin_peer));
                        } else {
                            self.settings.pinned_pms.push(pin_peer);
                        }
                        let _ = storage::save_settings(&self.settings);
                    }
                    if let Some(rm_peer) = close_pm {
                        self.pm_conversations.remove(&rm_peer);
                        if self.active_tab == ActiveTab::Pm(rm_peer) {
                            self.active_tab = ActiveTab::Console;
                        }
                    }

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("☰ Channels").small().strong());
                        if ui.small_button("+").clicked() {
                            self.modal = Some(ModalState::Channels {
                                tab_open: false,
                                filter: String::new(),
                            });
                            self.send_cmd("CHA", None);
                            self.send_cmd("ORS", None);
                        }
                    });

                    let ch_ids: Vec<(String, String, usize)> = self
                        .joined_channels
                        .values()
                        .map(|c| (c.id.clone(), c.title.clone(), c.unread))
                        .collect();
                    let mut toggle_pin_ch: Option<String> = None;
                    let mut leave_ch: Option<String> = None;
                    for (id, title, unread) in ch_ids {
                        let is_active = self.active_tab == ActiveTab::Channel(id.clone());
                        let pinned = self.settings.pinned_channels.contains(&id);
                        let row_fill = if is_active {
                            Color32::from_rgb(20, 82, 185)
                        } else {
                            Color32::from_rgb(32, 34, 40)
                        };
                        let label = if unread > 0 {
                            format!("{title} ({unread})")
                        } else {
                            title.clone()
                        };
                        let frame_resp = egui::Frame::none()
                            .fill(row_fill)
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(52, 55, 64)))
                            .rounding(3.0)
                            .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let row_w = ui.available_width();
                                    let btn_reserve = 46.0_f32;
                                    let label_w = (row_w - btn_reserve).max(60.0);
                                    let (lbl_rect, lbl_resp) = ui.allocate_exact_size(
                                        Vec2::new(label_w, 20.0),
                                        egui::Sense::click(),
                                    );
                                    let mut child = ui.new_child(
                                        egui::UiBuilder::new()
                                            .max_rect(lbl_rect)
                                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                    );
                                    let text_resp = child.add(
                                        egui::Label::new(RichText::new(label))
                                            .truncate()
                                            .selectable(false)
                                            .sense(egui::Sense::click()),
                                    );
                                    let row_resp = lbl_resp.union(text_resp);
                                    if row_resp.hovered() {
                                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if row_resp.clicked() {
                                        if let Some(ch) = self.joined_channels.get_mut(&id) {
                                            ch.unread = 0;
                                        }
                                        self.active_tab = ActiveTab::Channel(id.clone());
                                        ctx.request_repaint();
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("✖").on_hover_text("Leave channel").clicked() {
                                            leave_ch = Some(id.clone());
                                        }
                                        let icon = if pinned { "🟢" } else { "🔴" };
                                        if ui
                                            .small_button(icon)
                                            .on_hover_text(if pinned { "Pinned (click to unpin)" } else { "Unpinned (click to pin)" })
                                            .clicked()
                                        {
                                            toggle_pin_ch = Some(id.clone());
                                        }
                                    });
                                });
                            });
                        let _ = frame_resp;
                        ui.add_space(2.0);
                    }
                    if let Some(pin_id) = toggle_pin_ch {
                        if self.settings.pinned_channels.contains(&pin_id) {
                            self.settings.pinned_channels.retain(|x| x != &pin_id);
                        } else {
                            self.settings.pinned_channels.push(pin_id);
                        }
                        let _ = storage::save_settings(&self.settings);
                    }
                    if let Some(lch_id) = leave_ch {
                        self.send_cmd("LCH", Some(json!({ "channel": lch_id })));
                    }
                });

                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Settings").clicked() {
                        self.modal = Some(ModalState::Settings {
                            theme: self.settings.theme.clone(),
                            font_size: self.settings.font_size,
                            panel_opacity: self.settings.chat_panel_opacity,
                            bubble_opacity: self.settings.chat_bubble_opacity,
                            log_history_limit: self.settings.log_history_limit,
                            bg_url: self.settings.chat_bg_url.clone(),
                            bg_volume: self.settings.chat_bg_volume,
                            show_avatars: self.settings.show_avatars,
                            avatar_size: self.settings.avatar_size.clamp(20, 100),
                            show_eicons: self.settings.show_eicons,
                            eicon_size: self.settings.eicon_size.clamp(50, 250),
                            log_messages: self.settings.log_messages,
                            highlights: self.settings.highlight_words.join(", "),
                        });
                    }
                    if ui.button("Logout").clicked() {
                        self.video_bg.stop();
                        self.pending_forget_all = true;
                        self.connected = false;
                        self.allow_auto_reconnect = false;
                        self.reconnect_at = None;
                        self.reconnect_attempt = 0;
                        let ws = self.ws.clone();
                        self.rt.spawn(async move {
                            ws.disconnect().await;
                        });
                        self.view = View::Characters;
                        self.modal = None;
                        self.active_tab = ActiveTab::Console;
                        self.console_messages.clear();
                        self.online_users.clear();
                        self.joined_channels.clear();
                        self.pm_conversations.clear();
                    }
                });
            });

        // Right Member List (sorted: Channel Mods -> Friends -> Bookmarks -> Others)
        let ch_ops_set: HashSet<String> = match &self.active_tab {
            ActiveTab::Channel(id) => self
                .joined_channels
                .get(id)
                .map(|c| c.ops.clone())
                .unwrap_or_default(),
            _ => HashSet::new(),
        };

        let now_list_t = ctx.input(|i| i.time);
        if self.cached_list_tab != self.active_tab || now_list_t - self.last_list_rebuild > 0.75 {
            self.cached_list_tab = self.active_tab.clone();
            self.last_list_rebuild = now_list_t;

            self.cached_members = match &self.active_tab {
                ActiveTab::Channel(id) => self
                    .joined_channels
                    .get(id)
                    .map(|c| {
                        let mut v: Vec<String> = c.users.iter().cloned().collect();
                        v.sort_by_cached_key(|name| {
                            let low = name.to_lowercase();
                            let rank = if ch_ops_set.contains(&low) || self.global_ops.contains(&low) {
                                0u8
                            } else if self.friends.contains(&low) {
                                1
                            } else if self.bookmarks.contains(&low) {
                                2
                            } else {
                                3
                            };
                            (rank, low)
                        });
                        v
                    })
                    .unwrap_or_default(),
                ActiveTab::Pm(peer) => vec![peer.clone(), self.character.clone()],
                ActiveTab::Console => Vec::new(),
            };

            if self.right_tab == RightPanelTab::FriendsBookmarks || self.cached_fb_list.is_empty() {
                let mut fb_map: BTreeMap<String, String> = BTreeMap::new();
                for f in &self.friends {
                    fb_map.insert(f.clone(), f.clone());
                }
                for b in &self.bookmarks {
                    fb_map.entry(b.clone()).or_insert_with(|| b.clone());
                }
                for online_name in self.online_users.keys() {
                    let low = online_name.to_lowercase();
                    if fb_map.contains_key(&low) {
                        fb_map.insert(low, online_name.clone());
                    }
                }
                let mut fb_list: Vec<String> = fb_map.into_values().collect();
                fb_list.sort_by_cached_key(|name| {
                    let is_on = self.online_users.contains_key(name);
                    let low = name.to_lowercase();
                    let is_f = self.friends.contains(&low);
                    (!is_on, !is_f, low)
                });
                self.cached_fb_list = fb_list;
            }
        }

        egui::SidePanel::right("hz_members")
            .exact_width(250.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(
                            self.right_tab == RightPanelTab::Members,
                            format!("Members ({})", self.cached_members.len()),
                        )
                        .clicked()
                    {
                        self.right_tab = RightPanelTab::Members;
                    }
                    if ui
                        .selectable_label(
                            self.right_tab == RightPanelTab::FriendsBookmarks,
                            format!("Friends ({})", self.cached_fb_list.len()),
                        )
                        .clicked()
                    {
                        self.right_tab = RightPanelTab::FriendsBookmarks;
                    }
                });
                ui.separator();

                let row_h = (self.settings.font_size.clamp(10, 24) as f32 + 10.0).max(24.0);
                let name_font = egui::FontId::new(
                    self.settings.font_size.clamp(10, 24) as f32,
                    bold_family(),
                );
                match self.right_tab {
                    RightPanelTab::Members => {
                        ScrollArea::vertical()
                            .id_salt("members_scroll")
                            .auto_shrink([false, false])
                            .show_rows(
                            ui,
                            row_h,
                            self.cached_members.len(),
                            |ui, row_range| {
                                for name in &self.cached_members[row_range] {
                                    let low = name.to_lowercase();
                                    let is_op = ch_ops_set.contains(&low) || self.global_ops.contains(&low);
                                    let is_friend = self.friends.contains(&low);
                                    let is_bookmark = self.bookmarks.contains(&low);
                                    let u = self.online_users.get(name);
                                    let gender = u.map(|x| x.gender.as_str()).unwrap_or("None");
                                    let status = u.map(|x| x.status.as_str()).unwrap_or("online");
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        ui.colored_label(Self::status_color(status), "●");
                                        if is_op {
                                            ui.colored_label(Color32::from_rgb(255, 215, 0), "🛡")
                                                .on_hover_text("Channel Moderator");
                                        }
                                        if is_friend {
                                            ui.colored_label(Color32::from_rgb(255, 105, 180), "♥")
                                                .on_hover_text("Friend");
                                        }
                                        if is_bookmark {
                                            ui.colored_label(Color32::from_rgb(255, 215, 0), "★")
                                                .on_hover_text("Bookmarked");
                                        }
                                        let resp = outlined_gender_name(
                                            ui,
                                            name,
                                            name_font.clone(),
                                            Self::gender_color(gender),
                                            false,
                                        );
                                        attach_user_context_menu(
                                            &resp,
                                            name,
                                            &self.character,
                                            self.user_menu_flags(name),
                                            &mut pending_user_menu,
                                        );
                                        if resp.clicked() {
                                            pending_open_profile = Some(name.clone());
                                        }
                                    });
                                }
                            },
                        );
                    }
                    RightPanelTab::FriendsBookmarks => {
                        ScrollArea::vertical()
                            .id_salt("friends_bookmarks_scroll")
                            .auto_shrink([false, false])
                            .show_rows(
                            ui,
                            row_h,
                            self.cached_fb_list.len(),
                            |ui, row_range| {
                                for name in &self.cached_fb_list[row_range] {
                                    let low = name.to_lowercase();
                                    let is_friend = self.friends.contains(&low);
                                    let is_bookmark = self.bookmarks.contains(&low);
                                    let u = self.online_users.get(name);
                                    let gender = u.map(|x| x.gender.as_str()).unwrap_or("None");
                                    let status = u.map(|x| x.status.as_str()).unwrap_or("offline");
                                    let color = if u.is_some() {
                                        Self::gender_color(gender)
                                    } else {
                                        Color32::from_rgb(130, 134, 142)
                                    };
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        ui.colored_label(Self::status_color(status), "●");
                                        if is_friend {
                                            ui.colored_label(Color32::from_rgb(255, 105, 180), "♥")
                                                .on_hover_text("Friend");
                                        }
                                        if is_bookmark {
                                            ui.colored_label(Color32::from_rgb(255, 215, 0), "★")
                                                .on_hover_text("Bookmarked");
                                        }
                                        let resp = outlined_gender_name(ui, name, name_font.clone(), color, false);
                                        attach_user_context_menu(
                                            &resp,
                                            name,
                                            &self.character,
                                            self.user_menu_flags(name),
                                            &mut pending_user_menu,
                                        );
                                        if resp.clicked() {
                                            pending_open_profile = Some(name.clone());
                                        }
                                    });
                                }
                            },
                        );
                    }
                }
            });

        // Bottom Chat Input Bar (always pinned at the bottom between left & right sidebars)
        egui::TopBottomPanel::bottom("chat_input_panel")
            .frame(egui::Frame::side_top_panel(&ctx.style()).inner_margin(egui::Margin::symmetric(8.0, 6.0)))
            .show(ctx, |ui| {
                let is_channel = matches!(self.active_tab, ActiveTab::Channel(_));
                let mut cur_sending_ads = match &self.active_tab {
                    ActiveTab::Channel(id) => self.joined_channels.get(id).is_some_and(|c| c.sending_ads),
                    _ => false,
                };
                let max_chars = if cur_sending_ads { 50000 } else { 4096 };
                let char_count = self.chat_input.chars().count();

                let chat_edit_id = egui::Id::new("chat_input_edit");
                let mut insert_tags: Option<(&str, &str)> = None;

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if ui.small_button("B").on_hover_text("Bold [b]").clicked() {
                        insert_tags = Some(("[b]", "[/b]"));
                    }
                    if ui.small_button("I").on_hover_text("Italic [i]").clicked() {
                        insert_tags = Some(("[i]", "[/i]"));
                    }
                    if ui.small_button("U").on_hover_text("Underline [u]").clicked() {
                        insert_tags = Some(("[u]", "[/u]"));
                    }
                    if ui.small_button("S").on_hover_text("Strikethrough [s]").clicked() {
                        insert_tags = Some(("[s]", "[/s]"));
                    }
                    if ui.small_button("🎨").on_hover_text("Color [color]").clicked() {
                        insert_tags = Some(("[color=red]", "[/color]"));
                    }
                    if ui.small_button("x²").on_hover_text("Superscript [sup]").clicked() {
                        insert_tags = Some(("[sup]", "[/sup]"));
                    }
                    if ui.small_button("x₂").on_hover_text("Subscript [sub]").clicked() {
                        insert_tags = Some(("[sub]", "[/sub]"));
                    }
                    if ui.small_button("🔗").on_hover_text("URL [url]").clicked() {
                        insert_tags = Some(("[url=]", "[/url]"));
                    }
                    if ui.small_button("👤").on_hover_text("User [user]").clicked() {
                        insert_tags = Some(("[user]", "[/user]"));
                    }
                    if ui.small_button("🖼").on_hover_text("Icon [icon]").clicked() {
                        insert_tags = Some(("[icon]", "[/icon]"));
                    }
                    if ui.small_button("😀").on_hover_text("Eicon [eicon]").clicked() {
                        insert_tags = Some(("[eicon]", "[/eicon]"));
                    }
                    if ui.small_button("👁‍🗨").on_hover_text("Spoiler [spoiler]").clicked() {
                        insert_tags = Some(("[spoiler]", "[/spoiler]"));
                    }
                    if ui.small_button("⊘").on_hover_text("Noparse [noparse]").clicked() {
                        insert_tags = Some(("[noparse]", "[/noparse]"));
                    }
                    if ui.small_button("?").on_hover_text("Show /help in Console").clicked() {
                        self.add_console("Commands: /join <channel>, /priv <char>, /ad <msg>, /me <action>, /status <online|looking|busy|away|dnd> [msg], /roll [dice], /ignore <char>, /unignore <char>, /clear");
                    }
                    if ui
                        .selectable_label(self.preview_bbcode, "👁")
                        .on_hover_text("Toggle BBCode Preview")
                        .clicked()
                    {
                        self.preview_bbcode = !self.preview_bbcode;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if is_channel {
                            if ui.selectable_label(cur_sending_ads, "Ads").clicked() {
                                cur_sending_ads = true;
                            }
                            if ui.selectable_label(!cur_sending_ads, "Chat").clicked() {
                                cur_sending_ads = false;
                            }
                        }
                        let count_color = if char_count > max_chars {
                            Color32::from_rgb(255, 100, 100)
                        } else {
                            ui.visuals().weak_text_color()
                        };
                        ui.label(RichText::new(format!("{char_count} / {max_chars}")).small().color(count_color));
                    });
                });

                if let Some((open_tag, close_tag)) = insert_tags {
                    let chars: Vec<char> = self.chat_input.chars().collect();
                    let total_chars = chars.len();
                    let mut start_idx = total_chars;
                    let mut end_idx = total_chars;
                    if let Some(te_state) = egui::TextEdit::load_state(ctx, chat_edit_id) {
                        if let Some(range) = te_state.cursor.char_range() {
                            let a = range.primary.index.min(total_chars);
                            let b = range.secondary.index.min(total_chars);
                            start_idx = a.min(b);
                            end_idx = a.max(b);
                        }
                    }

                    let before: String = chars[..start_idx].iter().collect();
                    let selected: String = chars[start_idx..end_idx].iter().collect();
                    let after: String = chars[end_idx..].iter().collect();
                    self.chat_input = format!("{before}{open_tag}{selected}{close_tag}{after}");

                    let new_cursor_pos = if start_idx == end_idx {
                        start_idx + open_tag.chars().count()
                    } else {
                        end_idx + open_tag.chars().count() + close_tag.chars().count()
                    };
                    if let Some(mut te_state) = egui::TextEdit::load_state(ctx, chat_edit_id) {
                        let c = egui::text::CCursor::new(new_cursor_pos);
                        te_state.cursor.set_char_range(Some(egui::text::CCursorRange::one(c)));
                        te_state.store(ctx, chat_edit_id);
                    }
                    ctx.memory_mut(|m| m.request_focus(chat_edit_id));
                }

                if let ActiveTab::Channel(id) = &self.active_tab {
                    if let Some(ch) = self.joined_channels.get_mut(id) {
                        ch.sending_ads = cur_sending_ads;
                    }
                }

                if self.preview_bbcode && !self.chat_input.trim().is_empty() {
                    egui::Frame::group(ui.style())
                        .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                        .show(ui, |ui| {
                            let _ = render_bbcode(
                                ui,
                                &self.chat_input,
                                self.settings.show_eicons,
                                self.settings.eicon_size.clamp(50, 250) as f32,
                                &self.character,
                                &|u| self.user_menu_flags(u),
                            );
                        });
                }

                ui.add_space(4.0);
                // Auto-wrap pasted URL into [url=LINK][/url] with cursor placed before [/url]
                let pasted_url: Option<String> = if ctx.memory(|m| m.has_focus(chat_edit_id)) {
                    ctx.input(|i| {
                        i.events.iter().find_map(|ev| {
                            if let egui::Event::Paste(text) = ev {
                                let t = text.trim();
                                if (t.starts_with("http://") || t.starts_with("https://"))
                                    && !t.contains(char::is_whitespace)
                                {
                                    return Some(t.to_string());
                                }
                            }
                            None
                        })
                    })
                } else {
                    None
                };

                let mut pre_paste_range: Option<(usize, usize)> = None;
                if pasted_url.is_some() {
                    let total_chars = self.chat_input.chars().count();
                    if let Some(te_state) = egui::TextEdit::load_state(ctx, chat_edit_id) {
                        if let Some(range) = te_state.cursor.char_range() {
                            let a = range.primary.index.min(total_chars);
                            let b = range.secondary.index.min(total_chars);
                            pre_paste_range = Some((a.min(b), a.max(b)));
                        }
                    }
                }

                ui.horizontal(|ui| {
                    let enter_only = ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
                    let edit = ui.add_sized(
                        [ui.available_width() - 68.0, 56.0],
                        egui::TextEdit::multiline(&mut self.chat_input)
                            .id(chat_edit_id)
                            .hint_text(if cur_sending_ads {
                                "Write a roleplay ad or /help..."
                            } else {
                                "Message or /help... (Shift+Enter for newline)"
                            }),
                    );

                    if let Some(url_str) = pasted_url {
                        let chars: Vec<char> = self.chat_input.chars().collect();
                        let (start_idx, end_idx) = pre_paste_range.unwrap_or((chars.len(), chars.len()));
                        // TextEdit already inserted `url_str` at `start_idx`; replace that raw URL with [url=LINK][/url]
                        let url_len = url_str.chars().count();
                        let after_start = (start_idx + url_len).min(chars.len());
                        let before: String = chars[..start_idx].iter().collect();
                        let after: String = chars[after_start..].iter().collect();
                        let _ = end_idx;
                        let open = format!("[url={url_str}]");
                        let close = "[/url]";
                        self.chat_input = format!("{before}{open}{close}{after}");
                        let new_pos = start_idx + open.chars().count();
                        if let Some(mut te_state) = egui::TextEdit::load_state(ctx, chat_edit_id) {
                            let c = egui::text::CCursor::new(new_pos);
                            te_state.cursor.set_char_range(Some(egui::text::CCursorRange::one(c)));
                            te_state.store(ctx, chat_edit_id);
                        }
                    }

                    let send_enter = edit.has_focus() && enter_only;
                    if ui.add_sized([60.0, 56.0], egui::Button::new("Send")).clicked() || send_enter {
                        if self.chat_input.ends_with('\n') {
                            self.chat_input.pop();
                        }
                        self.send_chat_input();
                        edit.request_focus();
                    }
                });
            });

        // Center Chat Panel
        let (active_bg_url, active_bg_vol, active_panel_opacity, active_bubble_opacity) =
            match &self.modal {
                Some(ModalState::Settings {
                    bg_url,
                    bg_volume,
                    panel_opacity,
                    bubble_opacity,
                    ..
                }) => (
                    bg_url.trim().to_string(),
                    *bg_volume,
                    *panel_opacity,
                    *bubble_opacity,
                ),
                _ => (
                    self.settings.chat_bg_url.trim().to_string(),
                    self.settings.chat_bg_volume,
                    self.settings.chat_panel_opacity,
                    self.settings.chat_bubble_opacity,
                ),
            };

        egui::CentralPanel::default().show(ctx, |ui| {
            if !active_bg_url.is_empty() {
                let bg_alpha = 255u8.saturating_sub(((active_panel_opacity.min(100) * 255) / 100) as u8);
                if VideoBgPlayer::is_video_url(&active_bg_url) {
                    self.video_bg
                        .update_and_paint(ctx, ui, &active_bg_url, active_bg_vol, bg_alpha);
                } else {
                    self.video_bg.stop();
                    let rect = ui.max_rect();
                    egui::Image::new(active_bg_url)
                        .tint(Color32::from_white_alpha(bg_alpha))
                        .paint_at(ui, rect);
                }
            } else {
                self.video_bg.stop();
            }

            // Header
            ui.horizontal(|ui| {
                match &self.active_tab {
                    ActiveTab::Console => {
                        ui.heading("Console");
                    }
                    ActiveTab::Channel(id) => {
                        let id_clone = id.clone();
                        let ch_info = self
                            .joined_channels
                            .get(&id_clone)
                            .map(|ch| (ch.title.clone(), ch.view_mode));
                        if let Some((title, mut vm)) = ch_info {
                            ui.heading(format!("# {title}"));
                            let mut do_leave = false;
                            let mut toggle_pin = false;
                            let is_pinned = self.settings.pinned_channels.contains(&id_clone);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Leave").clicked() {
                                    do_leave = true;
                                }
                                if ui.button(if is_pinned { "Unpin" } else { "Pin" }).clicked() {
                                    toggle_pin = true;
                                }
                                if ui.selectable_label(vm == ViewMode::Ads, "Ads").clicked() {
                                    vm = ViewMode::Ads;
                                }
                                if ui.selectable_label(vm == ViewMode::Chat, "Chat").clicked() {
                                    vm = ViewMode::Chat;
                                }
                                if ui.selectable_label(vm == ViewMode::Both, "Both").clicked() {
                                    vm = ViewMode::Both;
                                }
                            });
                            if let Some(ch) = self.joined_channels.get_mut(&id_clone) {
                                ch.view_mode = vm;
                            }
                            if do_leave {
                                self.send_cmd("LCH", Some(json!({ "channel": id_clone })));
                            }
                            if toggle_pin {
                                if is_pinned {
                                    self.settings.pinned_channels.retain(|x| x != &id_clone);
                                } else {
                                    self.settings.pinned_channels.push(id_clone.clone());
                                }
                                let _ = storage::save_settings(&self.settings);
                            }
                        }
                    }
                    ActiveTab::Pm(peer) => {
                        let typing = self
                            .pm_conversations
                            .get(peer)
                            .map(|p| p.typing.as_str())
                            .unwrap_or("");
                        let title = if typing.is_empty() {
                            format!("@ {peer}")
                        } else {
                            format!("@ {peer} ({typing})")
                        };
                        ui.heading(title);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Profile").clicked() {
                                pending_open_profile = Some(peer.clone());
                            }
                        });
                    }
                }
            });

            if let ActiveTab::Channel(id) = &self.active_tab {
                let id_clone = id.clone();
                let topic_data = self
                    .joined_channels
                    .get(&id_clone)
                    .filter(|ch| !ch.topic.is_empty())
                    .map(|ch| (ch.topic.clone(), ch.topic_collapsed));
                if let Some((topic, collapsed)) = topic_data {
                    ui.separator();
                    let mut toggle = false;
                    ui.horizontal(|ui| {
                        if ui
                            .small_button(if collapsed { "▶ Room Description" } else { "▼ Room Description" })
                            .clicked()
                        {
                            toggle = true;
                        }
                    });
                    if toggle {
                        if let Some(ch) = self.joined_channels.get_mut(&id_clone) {
                            ch.topic_collapsed = !ch.topic_collapsed;
                        }
                    } else if !collapsed {
                        let my_char = self.character.clone();
                        ScrollArea::vertical().id_salt("room_topic_scroll").max_height(80.0).show(ui, |ui| {
                            if let Some(act) = render_bbcode(
                                ui,
                                &topic,
                                self.settings.show_eicons,
                                self.settings.eicon_size.clamp(50, 250) as f32,
                                &my_char,
                                &|u| self.user_menu_flags(u),
                            ) {
                                match act {
                                    BbAction::OpenProfile(p) => pending_open_profile = Some(p),
                                    BbAction::JoinChannel(c) => pending_join_channel = Some(c),
                                    BbAction::UserMenu(m) => pending_user_menu = Some(m),
                                }
                            }
                        });
                    }
                }
            }
            ui.separator();

            let msgs: Vec<ChatMessage> = match &self.active_tab {
                ActiveTab::Console => self.console_messages.clone(),
                ActiveTab::Channel(id) => self
                    .joined_channels
                    .get(id)
                    .map(|c| {
                        c.messages
                            .iter()
                            .filter(|m| {
                                if m.msg_type == "ad" && self.is_user_ads_hidden(&m.sender) {
                                    return false;
                                }
                                match c.view_mode {
                                    ViewMode::Both => true,
                                    ViewMode::Chat => m.msg_type != "ad",
                                    ViewMode::Ads => m.msg_type == "ad" || m.msg_type == "system",
                                }
                            })
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default(),
                ActiveTab::Pm(peer) => self
                    .pm_conversations
                    .get(peer)
                    .map(|p| p.messages.clone())
                    .unwrap_or_default(),
            };

            let alpha = ((active_bubble_opacity.min(100) as f32 / 100.0) * 255.0) as u8;
            let pc = self.active_theme.panel_color;
            let bubble_fill = Color32::from_rgba_unmultiplied(pc[0], pc[1], pc[2], alpha);
            let bubble_stroke = if self.active_theme.is_dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 24)
            } else {
                Color32::from_rgba_unmultiplied(0, 0, 0, 28)
            };

            let mut new_heights: Vec<(u64, f32)> = Vec::new();
            let mut visible_img_urls: Vec<String> = Vec::new();
            let avail_w = ui.available_width();
            let show_avatars = self.settings.show_avatars;
            let show_eicons = self.settings.show_eicons;

            ScrollArea::vertical()
                .id_salt("messages_scroll")
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show_viewport(ui, |ui, viewport| {
                    ui.set_min_width(avail_w);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let mut cur_y = 0.0_f32;
                    let total_msgs = msgs.len();
                    for (msg_idx, m) in msgs.iter().enumerate() {
                        let key = {
                            use std::hash::{Hash, Hasher};
                            let mut h = std::collections::hash_map::DefaultHasher::new();
                            m.timestamp.hash(&mut h);
                            m.sender.hash(&mut h);
                            m.message.hash(&mut h);
                            m.msg_type.hash(&mut h);
                            h.finish()
                        };
                        let can_virtualize = msg_idx < total_msgs.saturating_sub(20);
                        if can_virtualize {
                            if let Some(&cached_h) = self.msg_heights.get(&key) {
                                if cur_y + cached_h < viewport.min.y - 500.0
                                    || cur_y > viewport.max.y + 500.0
                                {
                                    ui.allocate_space(Vec2::new(1.0, cached_h));
                                    cur_y += cached_h + 4.0;
                                    continue;
                                }
                            }
                        }

                        if show_avatars && m.msg_type != "system" && !m.sender.is_empty() {
                            visible_img_urls.push(Self::avatar_url(&m.sender));
                        }
                        if show_eicons {
                            let lower = m.message.to_lowercase();
                            let mut pos = 0;
                            while let Some(s) = lower[pos..].find("[eicon]") {
                                let start = pos + s + 7;
                                if let Some(e) = lower[start..].find("[/eicon]") {
                                    let ename = m.message[start..start + e].trim().to_lowercase();
                                    if !ename.is_empty() {
                                        visible_img_urls.push(format!(
                                            "https://static.f-list.net/images/eicon/{ename}.gif"
                                        ));
                                    }
                                    pos = start + e + 8;
                                } else {
                                    break;
                                }
                            }
                        }

                        let fill = if m.mention {
                            Color32::from_rgba_unmultiplied(70, 58, 22, alpha.max(180))
                        } else {
                            bubble_fill
                        };
                        let frame_resp = egui::Frame::none()
                            .fill(fill)
                            .stroke(Stroke::new(1.0_f32, bubble_stroke))
                            .rounding(12.0)
                            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width() - 20.0);
                                let gender = self
                                    .online_users
                                    .get(&m.sender)
                                    .map(|u| u.gender.as_str())
                                    .unwrap_or("None");
                                let is_action = m.message.starts_with("/me ");
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let sender_flags = self.user_menu_flags(&m.sender);
                                    if self.settings.show_avatars
                                        && m.msg_type != "system"
                                        && !m.sender.is_empty()
                                    {
                                        let av_size = self.settings.avatar_size.clamp(20, 100) as f32;
                                        let av_resp = ui.add(
                                            egui::Image::new(Self::avatar_url(&m.sender))
                                                .fit_to_exact_size(Vec2::splat(av_size))
                                                .rounding(4.0)
                                                .sense(egui::Sense::click()),
                                        );
                                        attach_user_context_menu(
                                            &av_resp,
                                            &m.sender,
                                            &self.character,
                                            sender_flags,
                                            &mut pending_user_menu,
                                        );
                                        if av_resp.clicked() {
                                            pending_open_profile = Some(m.sender.clone());
                                        }
                                    }
                                    if !m.timestamp.is_empty() {
                                        ui.label(RichText::new(format!("[{}]", m.timestamp)).small().weak());
                                    }
                                    let name_font = egui::FontId::new(
                                        self.settings.font_size.clamp(10, 24) as f32,
                                        bold_family(),
                                    );
                                    if is_action {
                                        let sender_resp = outlined_gender_name(
                                            ui,
                                            &format!("*{}", m.sender),
                                            name_font,
                                            Self::gender_color(gender),
                                            true,
                                        );
                                        attach_user_context_menu(
                                            &sender_resp,
                                            &m.sender,
                                            &self.character,
                                            sender_flags,
                                            &mut pending_user_menu,
                                        );
                                        if sender_resp.clicked() {
                                            pending_open_profile = Some(m.sender.clone());
                                        }
                                        let body = &m.message[4..];
                                        if let Some(act) = render_bbcode_styled(
                                            ui,
                                            body,
                                            self.settings.show_eicons,
                                            self.settings.eicon_size.clamp(50, 250) as f32,
                                            true,
                                            &self.character,
                                            &|u| self.user_menu_flags(u),
                                        ) {
                                            match act {
                                                BbAction::OpenProfile(p) => pending_open_profile = Some(p),
                                                BbAction::JoinChannel(c) => pending_join_channel = Some(c),
                                                BbAction::UserMenu(um) => pending_user_menu = Some(um),
                                            }
                                        }
                                    } else {
                                        if !m.sender.is_empty() {
                                            let sender_resp = outlined_gender_name(
                                                ui,
                                                &format!("{}:", m.sender),
                                                name_font,
                                                Self::gender_color(gender),
                                                false,
                                            );
                                            attach_user_context_menu(
                                                &sender_resp,
                                                &m.sender,
                                                &self.character,
                                                sender_flags,
                                                &mut pending_user_menu,
                                            );
                                            if sender_resp.clicked() {
                                                pending_open_profile = Some(m.sender.clone());
                                            }
                                        }
                                        if let Some(act) = render_bbcode(
                                            ui,
                                            &m.message,
                                            self.settings.show_eicons,
                                            self.settings.eicon_size.clamp(50, 250) as f32,
                                            &self.character,
                                            &|u| self.user_menu_flags(u),
                                        ) {
                                            match act {
                                                BbAction::OpenProfile(p) => pending_open_profile = Some(p),
                                                BbAction::JoinChannel(c) => pending_join_channel = Some(c),
                                                BbAction::UserMenu(um) => pending_user_menu = Some(um),
                                            }
                                        }
                                    }
                                });
                            });
                        let actual_h = frame_resp.response.rect.height();
                        new_heights.push((key, actual_h));
                        cur_y += actual_h + 4.0;
                    }
                });
            if self.msg_heights.len() > 1200 {
                self.msg_heights.clear();
            }
            for (k, h) in new_heights {
                self.msg_heights.insert(k, h);
            }
            let now_t = ctx.input(|i| i.time);
            for u in visible_img_urls {
                self.known_chat_images.insert(u, now_t);
            }
        });

        if let Some(p) = pending_open_profile {
            self.open_profile(p);
        }
        if let Some(c) = pending_join_channel {
            self.send_cmd("JCH", Some(json!({ "channel": c })));
        }
        if let Some(um) = pending_user_menu {
            self.execute_user_menu_action(ctx, um);
        }

        self.render_modal(ctx);
    }

    fn render_modal(&mut self, ctx: &egui::Context) {
        if self.modal.is_none() {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if matches!(self.modal, Some(ModalState::Settings { .. })) {
                self.apply_font_size_val(ctx, self.settings.font_size);
                self.apply_theme(ctx, &self.active_theme);
            }
            for u in self.collect_modal_profile_urls() {
                ctx.forget_image(&u);
            }
            self.modal = None;
            return;
        }

        let mut close_modal = false;
        let mut join_ch: Option<String> = None;
        let mut open_pm: Option<String> = None;
        let mut save_status: Option<(String, String)> = None;
        let mut save_settings: Option<AppSettings> = None;
        let mut preview_font: Option<u32> = None;
        let mut preview_theme: Option<String> = None;
        let mut reload_themes = false;
        let mut restore_preview = false;
        let mut trigger_save_memo: Option<(String, String, String)> = None;
        let mut trigger_save_image: Option<(String, String, String)> = None;
        let mut trigger_submit_report: Option<(String, String, String, String, String)> = None;
        let mut modal_bb_action: Option<BbAction> = None;

        let my_char_snap = self.character.clone();
        let bookmarks_snap = self.bookmarks.clone();
        let ignored_snap = self.ignored.clone();
        let hidden_ads_snap = self.settings.hidden_ads_users.clone();
        let show_eicons_snap = self.settings.show_eicons;
        let eicon_size_snap = self.settings.eicon_size.clamp(50, 250) as f32;
        let themes_snap = self.themes.clone();

        match &mut self.modal {
            Some(ModalState::Channels { tab_open, filter }) => {
                egui::Window::new("Channel Browser")
                    .collapsible(false)
                    .resizable(true)
                    .default_size([520.0, 440.0])
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(!*tab_open, format!("Public ({})", self.public_channels.len()))
                                .clicked()
                            {
                                *tab_open = false;
                            }
                            if ui
                                .selectable_label(*tab_open, format!("Open Rooms ({})", self.private_channels.len()))
                                .clicked()
                            {
                                *tab_open = true;
                            }
                            ui.add(egui::TextEdit::singleline(filter).hint_text("Filter..."));
                            if ui.button("Close").clicked() {
                                close_modal = true;
                            }
                        });
                        ui.separator();

                        let list = if *tab_open {
                            &self.private_channels
                        } else {
                            &self.public_channels
                        };
                        let f = filter.to_lowercase();
                        let mut filtered: Vec<&ChannelSummary> = list
                            .iter()
                            .filter(|c| {
                                f.is_empty()
                                    || c.title.to_lowercase().contains(&f)
                                    || c.name.to_lowercase().contains(&f)
                            })
                            .collect();
                        filtered.sort_by(|a, b| b.characters.cmp(&a.characters));

                        ScrollArea::vertical().id_salt("channel_browser_scroll").show(ui, |ui| {
                            for ch in filtered.into_iter().take(200) {
                                let already_joined = self.joined_channels.contains_key(&ch.name);
                                ui.horizontal(|ui| {
                                    if ui
                                        .selectable_label(already_joined, &ch.title)
                                        .clicked()
                                    {
                                        if !already_joined {
                                            join_ch = Some(ch.name.clone());
                                        }
                                    }
                                    ui.label(RichText::new(format!("{} users", ch.characters)).weak());
                                    if already_joined {
                                        ui.colored_label(Color32::from_rgb(59, 165, 93), "✓");
                                    }
                                });
                            }
                        });
                    });
            }
            Some(ModalState::Profile {
                name,
                loading,
                error,
                data,
                tab,
                selected_gallery,
                image_index,
                preload_index,
                save_status,
            }) => {
                let title = format!("Profile: {name}");
                let max_prof_w = (ctx.screen_rect().width() * 0.75).max(520.0);
                egui::Window::new(title)
                    .collapsible(false)
                    .resizable(true)
                    .max_width(max_prof_w)
                    .default_size([max_prof_w.min(840.0), 580.0])
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(*tab == ProfileTab::Overview, "Overview")
                                .clicked()
                            {
                                *tab = ProfileTab::Overview;
                            }
                            if ui
                                .selectable_label(*tab == ProfileTab::Info, "Info")
                                .clicked()
                            {
                                *tab = ProfileTab::Info;
                            }
                            let img_count = data
                                .as_ref()
                                .and_then(|d| d.get("images"))
                                .and_then(|v| v.as_array())
                                .map(|a| a.len())
                                .unwrap_or(0);
                            if ui
                                .selectable_label(*tab == ProfileTab::Images, format!("Images ({img_count})"))
                                .clicked()
                            {
                                *tab = ProfileTab::Images;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Close").clicked() {
                                    close_modal = true;
                                }
                            });
                        });
                        ui.separator();

                        if *loading {
                            ui.label("Loading profile...");
                        } else if let Some(err) = error {
                            ui.colored_label(Color32::from_rgb(255, 110, 110), err);
                        } else if let Some(prof) = data {
                            match *tab {
                                ProfileTab::Images => {
                                    let val_id_str = |v: &Value| -> Option<String> {
                                        v.as_str()
                                            .map(String::from)
                                            .or_else(|| v.as_u64().map(|n| n.to_string()))
                                            .or_else(|| v.as_i64().map(|n| n.to_string()))
                                    };
                                    let all_imgs = prof
                                        .get("images")
                                        .and_then(|v| v.as_array())
                                        .cloned()
                                        .unwrap_or_default();
                                    let galleries = prof
                                        .get("galleries")
                                        .and_then(|v| v.as_array())
                                        .cloned()
                                        .unwrap_or_default();

                                    let mut gallery_entries: Vec<(String, String, usize)> = Vec::new();
                                    for g in &galleries {
                                        if let Some(gid) = g.get("gallery_id").and_then(&val_id_str) {
                                            let gname = g
                                                .get("name")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("Gallery")
                                                .to_string();
                                            let gcount = g
                                                .get("count")
                                                .and_then(|v| {
                                                    v.as_u64().or_else(|| {
                                                        v.as_str().and_then(|s| s.parse::<u64>().ok())
                                                    })
                                                })
                                                .map(|n| n as usize)
                                                .unwrap_or_else(|| {
                                                    all_imgs
                                                        .iter()
                                                        .filter(|im| {
                                                            im.get("gallery_id")
                                                                .and_then(&val_id_str)
                                                                .as_deref()
                                                                == Some(gid.as_str())
                                                        })
                                                        .count()
                                                });
                                            gallery_entries.push((gid, gname, gcount));
                                        }
                                    }

                                    let active_gid: Option<String> = if !gallery_entries.is_empty() {
                                        let valid = selected_gallery.as_ref().is_some_and(|sg| {
                                            gallery_entries.iter().any(|(gid, _, _)| gid == sg)
                                        });
                                        if !valid {
                                            *selected_gallery = Some(gallery_entries[0].0.clone());
                                            *image_index = 0;
                                            *preload_index = 0;
                                            *save_status = None;
                                        }
                                        selected_gallery.clone()
                                    } else {
                                        None
                                    };

                                    if gallery_entries.len() > 1 {
                                        ui.horizontal_wrapped(|ui| {
                                            for (gid, gname, gcount) in &gallery_entries {
                                                let is_sel = active_gid.as_deref() == Some(gid.as_str());
                                                if ui
                                                    .selectable_label(is_sel, format!("{gname} ({gcount})"))
                                                    .clicked()
                                                    && !is_sel
                                                {
                                                    *selected_gallery = Some(gid.clone());
                                                    *image_index = 0;
                                                    *preload_index = 0;
                                                    *save_status = None;
                                                }
                                            }
                                        });
                                        ui.separator();
                                    }

                                    let imgs: Vec<Value> = if let Some(ref gid) = active_gid {
                                        all_imgs
                                            .into_iter()
                                            .filter(|im| {
                                                im.get("gallery_id")
                                                    .and_then(&val_id_str)
                                                    .as_deref()
                                                    == Some(gid.as_str())
                                            })
                                            .collect()
                                    } else {
                                        all_imgs
                                    };

                                    if imgs.is_empty() {
                                        if gallery_entries.len() > 1 {
                                            ui.label("No images in this gallery tab.");
                                        } else {
                                            ui.label("No images on this profile.");
                                        }
                                    } else {
                                        let img_url_for = |cur: &Value| -> (String, String) {
                                            let iid = cur
                                                .get("id")
                                                .or_else(|| cur.get("image_id"))
                                                .and_then(&val_id_str)
                                                .unwrap_or_else(|| "0".to_string());
                                            let ext = cur
                                                .get("extension")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("png");
                                            let url = cur
                                                .get("url")
                                                .and_then(|v| v.as_str())
                                                .map(String::from)
                                                .unwrap_or_else(|| {
                                                    format!("https://static.f-list.net/images/charimage/{iid}.{ext}")
                                                });
                                            let fname = format!(
                                                "{}_{}.{}",
                                                name.chars()
                                                    .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                                                    .collect::<String>(),
                                                iid,
                                                ext
                                            );
                                            (url, fname)
                                        };

                                        // Sequential preloading: load image 0 first, then 1, 2, ... one by one
                                        if *preload_index < imgs.len() {
                                            let (pre_url, _) = img_url_for(&imgs[*preload_index]);
                                            match ctx.try_load_texture(
                                                &pre_url,
                                                egui::TextureOptions::LINEAR,
                                                egui::SizeHint::default(),
                                            ) {
                                                Ok(egui::load::TexturePoll::Ready { .. }) | Err(_) => {
                                                    *preload_index += 1;
                                                    ctx.request_repaint();
                                                }
                                                Ok(egui::load::TexturePoll::Pending { .. }) => {}
                                            }
                                        }

                                        if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                                            *image_index = (*image_index + imgs.len() - 1) % imgs.len();
                                            *save_status = None;
                                        }
                                        if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                                            *image_index = (*image_index + 1) % imgs.len();
                                            *save_status = None;
                                        }
                                        let idx = (*image_index).min(imgs.len() - 1);
                                        let (url, fname) = img_url_for(&imgs[idx]);
                                        let desc = imgs[idx]
                                            .get("description")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("")
                                            .trim();

                                        ui.horizontal(|ui| {
                                            if ui.button("◀").clicked() {
                                                *image_index = (idx + imgs.len() - 1) % imgs.len();
                                                *save_status = None;
                                            }
                                            ui.label(format!("Image {} of {}", idx + 1, imgs.len()));
                                            if ui.button("▶").clicked() {
                                                *image_index = (idx + 1) % imgs.len();
                                                *save_status = None;
                                            }
                                            if ui.button("Save Image").clicked() {
                                                *save_status = Some("Saving...".to_string());
                                                trigger_save_image = Some((name.clone(), url.clone(), fname));
                                            }
                                            if *preload_index < imgs.len() {
                                                ui.label(
                                                    RichText::new(format!("Preloading {}/{}...", *preload_index + 1, imgs.len()))
                                                        .small()
                                                        .weak(),
                                                );
                                            }
                                        });
                                        if let Some(st) = save_status {
                                            ui.label(RichText::new(st.as_str()).small().weak());
                                        }
                                        if !desc.is_empty() {
                                            ui.label(RichText::new(desc).small().weak());
                                        }
                                        ui.add(
                                            egui::Image::new(url)
                                                .fit_to_exact_size(Vec2::new(780.0, 440.0))
                                                .rounding(8.0),
                                        );
                                    }
                                }
                                ProfileTab::Info => {
                                    ScrollArea::vertical().id_salt("profile_info_tab_scroll").show(ui, |ui| {
                                        if let Some(tags) = prof.get("resolved_infotags").and_then(|v| v.as_array()) {
                                            if tags.is_empty() {
                                                ui.label("No info tags set.");
                                            } else {
                                                egui::Grid::new("profile_infotags_grid")
                                                    .num_columns(2)
                                                    .spacing([16.0, 6.0])
                                                    .striped(true)
                                                    .show(ui, |ui| {
                                                        for t in tags {
                                                            let tn = t.get("name").and_then(|v| v.as_str()).unwrap_or("");
                                                            let tv = t.get("value").and_then(|v| v.as_str()).unwrap_or("");
                                                            ui.label(RichText::new(tn).family(bold_family()).strong());
                                                            ui.label(tv);
                                                            ui.end_row();
                                                        }
                                                    });
                                            }
                                        } else {
                                            ui.label("No info tags set.");
                                        }
                                    });
                                }
                                ProfileTab::Overview => {
                                    let avail_h = ui.available_height().max(320.0);
                                    let total_w = ui.available_width();
                                    let left_w = 230.0_f32;
                                    let right_w = (total_w - left_w - 36.0).max(260.0);
                                    ui.horizontal_top(|ui| {
                                        // Left base info box
                                        egui::Frame::group(ui.style())
                                            .inner_margin(10.0)
                                            .rounding(8.0)
                                            .show(ui, |ui| {
                                                ui.set_width(left_w);
                                                ui.set_min_height(avail_h - 24.0);
                                                ScrollArea::vertical()
                                                    .id_salt("profile_base_info_scroll")
                                                    .max_width(left_w)
                                                    .max_height(avail_h - 24.0)
                                                    .show(ui, |ui| {
                                                        ui.vertical(|ui| {
                                                            ui.set_width(left_w - 8.0);
                                                            ui.horizontal(|ui| {
                                                                ui.add(
                                                                    egui::Image::new(Self::avatar_url(name))
                                                                        .fit_to_exact_size(Vec2::splat(56.0))
                                                                        .rounding(8.0),
                                                                );
                                                                ui.vertical(|ui| {
                                                                    ui.heading(RichText::new(name.as_str()).family(bold_family()).strong());
                                                                    if let Some(ct) = prof.get("custom_title").and_then(|v| v.as_str()) {
                                                                        if !ct.is_empty() {
                                                                            ui.label(RichText::new(ct).small().weak());
                                                                        }
                                                                    }
                                                                });
                                                            });
                                                            ui.add_space(6.0);
                                                            if ui.button("Send PM").clicked() {
                                                                open_pm = Some(name.clone());
                                                                close_modal = true;
                                                            }
                                                            ui.separator();

                                                            let base_keys = [
                                                                "Gender",
                                                                "Age",
                                                                "Species",
                                                                "Orientation",
                                                                "Furry preference",
                                                                "Desired RP length",
                                                                "Dom/Sub Role",
                                                                "Position",
                                                                "Height/Size",
                                                                "Build",
                                                            ];
                                                            if let Some(tags) = prof.get("resolved_infotags").and_then(|v| v.as_array()) {
                                                                let mut shown_any = false;
                                                                for key in base_keys {
                                                                    if let Some(found) = tags.iter().find(|t| {
                                                                        t.get("name")
                                                                            .and_then(|v| v.as_str())
                                                                            .is_some_and(|n| n.eq_ignore_ascii_case(key))
                                                                    }) {
                                                                        let tn = found.get("name").and_then(|v| v.as_str()).unwrap_or("");
                                                                        let tv = found.get("value").and_then(|v| v.as_str()).unwrap_or("");
                                                                        ui.label(RichText::new(format!("{tn}:")).small().weak());
                                                                        ui.label(RichText::new(tv).family(bold_family()).strong());
                                                                        ui.add_space(4.0);
                                                                        shown_any = true;
                                                                    }
                                                                }
                                                                if !shown_any {
                                                                    for t in tags.iter().take(8) {
                                                                        let tn = t.get("name").and_then(|v| v.as_str()).unwrap_or("");
                                                                        let tv = t.get("value").and_then(|v| v.as_str()).unwrap_or("");
                                                                        ui.label(RichText::new(format!("{tn}:")).small().weak());
                                                                        ui.label(RichText::new(tv).family(bold_family()).strong());
                                                                        ui.add_space(4.0);
                                                                    }
                                                                }
                                                            }
                                                        });
                                                    });
                                            });

                                        // Right profile description with all BBCode + inline images
                                        egui::Frame::group(ui.style())
                                            .inner_margin(10.0)
                                            .rounding(8.0)
                                            .show(ui, |ui| {
                                                ui.set_width(right_w);
                                                ui.set_min_height(avail_h - 24.0);
                                                ScrollArea::vertical()
                                                    .id_salt("profile_info_scroll")
                                                    .max_width(right_w)
                                                    .max_height(avail_h - 24.0)
                                                    .show(ui, |ui| {
                                                        ui.vertical(|ui| {
                                                            ui.set_width(right_w - 8.0);
                                                            let desc = prof
                                                                .get("description")
                                                                .and_then(|v| v.as_str())
                                                                .unwrap_or("No description.");
                                                            let inlines_val = prof.get("inlines");
                                                            if let Some(act) = render_bbcode_full(
                                                                ui,
                                                                desc,
                                                                show_eicons_snap,
                                                                eicon_size_snap,
                                                                false,
                                                                inlines_val,
                                                                &my_char_snap,
                                                                &|u| UserMenuFlags {
                                                                    is_bookmarked: bookmarks_snap
                                                                        .contains(&u.to_lowercase()),
                                                                    is_ignored: ignored_snap
                                                                        .iter()
                                                                        .any(|x| x.eq_ignore_ascii_case(u)),
                                                                    is_ads_hidden: hidden_ads_snap
                                                                        .iter()
                                                                        .any(|x| x.eq_ignore_ascii_case(u)),
                                                                },
                                                            ) {
                                                                modal_bb_action = Some(act);
                                                            }
                                                        });
                                                    });
                                            });
                                    });
                                }
                            }
                        }
                    });
            }
            Some(ModalState::Status { status, statusmsg }) => {
                egui::Window::new("Set Status")
                    .collapsible(false)
                    .resizable(false)
                    .show(ctx, |ui| {
                        egui::ComboBox::from_label("Status")
                            .selected_text(status.as_str())
                            .show_ui(ui, |ui| {
                                for st in ["online", "looking", "away", "busy", "dnd"] {
                                    ui.selectable_value(status, st.to_string(), st);
                                }
                            });
                        ui.label("Custom Status Message");
                        ui.text_edit_singleline(statusmsg);
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("Update Status").clicked() {
                                save_status = Some((status.clone(), statusmsg.trim().to_string()));
                                close_modal = true;
                            }
                            if ui.button("Close").clicked() {
                                close_modal = true;
                            }
                        });
                    });
            }
            Some(ModalState::Settings {
                theme,
                font_size,
                panel_opacity,
                bubble_opacity,
                log_history_limit,
                bg_url,
                bg_volume,
                show_avatars,
                avatar_size,
                show_eicons,
                eicon_size,
                log_messages,
                highlights,
            }) => {
                let has_bg = !bg_url.trim().is_empty();
                let is_vid = VideoBgPlayer::is_video_url(bg_url);
                let vid_loading = self.video_bg.is_loading();
                let vid_has_audio = self.video_bg.has_audio();
                let vid_err = self.video_bg.last_error();

                egui::Window::new("Settings")
                    .collapsible(false)
                    .resizable(false)
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_label("Theme")
                                .selected_text(theme.as_str())
                                .show_ui(ui, |ui| {
                                    for t in &themes_snap {
                                        let is_sel = t.name.eq_ignore_ascii_case(theme);
                                        if ui.selectable_label(is_sel, &t.name).clicked() {
                                            *theme = t.name.clone();
                                            preview_theme = Some(t.name.clone());
                                        }
                                    }
                                });
                            if ui.button("Open Folder").clicked() {
                                let dir = storage::get_themes_dir();
                                let _ = std::process::Command::new("explorer").arg(dir).spawn();
                            }
                            if ui.button("Reload").clicked() {
                                reload_themes = true;
                            }
                        });
                        ui.add_space(6.0);

                        if ui
                            .add(egui::Slider::new(font_size, 10..=24).text("Font Size (px)"))
                            .changed()
                        {
                            preview_font = Some(*font_size);
                        }
                        ui.add_space(4.0);
                        ui.add(egui::Slider::new(log_history_limit, 50..=2000).text("Chatlog History (msgs)"));
                        ui.add_space(8.0);

                        ui.label("Chat Background URL (image, .gif, .webp, .mp4, .webm)");
                        ui.text_edit_singleline(bg_url);
                        if has_bg {
                            ui.add_space(4.0);
                            ui.add(egui::Slider::new(panel_opacity, 0..=100).text("Chat Opacity (%)"));
                            ui.add(egui::Slider::new(bubble_opacity, 0..=100).text("Bubble Opacity (%)"));
                        }
                        if is_vid {
                            if vid_loading {
                                ui.label(RichText::new("Loading video...").small().weak());
                            } else if let Some(err) = &vid_err {
                                ui.colored_label(
                                    Color32::from_rgb(255, 110, 110),
                                    format!("Video error: {err}"),
                                );
                            } else if vid_has_audio {
                                if ui
                                    .add(egui::Slider::new(bg_volume, 0..=100).text("Video Volume (%)"))
                                    .changed()
                                {
                                    self.video_bg.set_volume(*bg_volume);
                                }
                            }
                        }
                        ui.add_space(8.0);

                        ui.checkbox(show_avatars, "Show Avatars");
                        if *show_avatars {
                            ui.add(
                                egui::Slider::new(avatar_size, 20..=100)
                                    .step_by(10.0)
                                    .text("Avatar Size (px)"),
                            );
                        }
                        ui.add_space(6.0);

                        ui.checkbox(show_eicons, "Show Eicons");
                        if *show_eicons {
                            ui.add(
                                egui::Slider::new(eicon_size, 50..=250)
                                    .step_by(50.0)
                                    .text("E-icon Size (px)"),
                            );
                        }
                        ui.add_space(6.0);

                        ui.checkbox(log_messages, "Log Messages");
                        ui.add_space(6.0);

                        ui.label("Highlight Words (comma-separated)");
                        ui.text_edit_singleline(highlights);
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Save Settings").clicked() {
                                let mut next = self.settings.clone();
                                next.theme = theme.clone();
                                next.font_size = *font_size;
                                next.chat_panel_opacity = *panel_opacity;
                                next.chat_bubble_opacity = *bubble_opacity;
                                next.log_history_limit = *log_history_limit;
                                next.chat_bg_url = bg_url.trim().to_string();
                                next.chat_bg_volume = *bg_volume;
                                next.chat_bg_muted = *bg_volume == 0;
                                next.show_avatars = *show_avatars;
                                next.avatar_size = (*avatar_size).clamp(20, 100);
                                next.show_eicons = *show_eicons;
                                next.eicon_size = (*eicon_size).clamp(50, 250);
                                next.log_messages = *log_messages;
                                next.highlight_words = highlights
                                    .split(',')
                                    .map(|w| w.trim().to_string())
                                    .filter(|w| !w.is_empty())
                                    .collect();
                                save_settings = Some(next);
                                close_modal = true;
                            }
                            if ui.button("Close").clicked() {
                                restore_preview = true;
                                close_modal = true;
                            }
                        });
                    });
            }
            Some(ModalState::Memo {
                name,
                target_id,
                note,
                loading,
                saving,
                error,
            }) => {
                egui::Window::new(format!("Memo: {name}"))
                    .collapsible(false)
                    .resizable(true)
                    .default_size([420.0, 260.0])
                    .show(ctx, |ui| {
                        if let Some(err) = error {
                            ui.colored_label(Color32::from_rgb(255, 110, 110), err.as_str());
                            ui.add_space(4.0);
                        }
                        if *loading {
                            ui.label("Loading memo from F-List...");
                        } else {
                            ui.add(
                                egui::TextEdit::multiline(note)
                                    .desired_rows(6)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Write a private memo about this character..."),
                            );
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let can_save = !*loading && !*saving && target_id.is_some();
                            if ui
                                .add_enabled(
                                    can_save,
                                    egui::Button::new(if *saving { "Saving..." } else { "Save Memo" }),
                                )
                                .clicked()
                            {
                                if let Some(tid) = target_id.clone() {
                                    *saving = true;
                                    *error = None;
                                    trigger_save_memo = Some((name.clone(), tid, note.clone()));
                                }
                            }
                            if ui.button("Close").clicked() {
                                close_modal = true;
                            }
                        });
                    });
            }
            Some(ModalState::Report {
                target,
                tab_label,
                tab_name,
                log_json,
                reason,
                submitting,
                error,
            }) => {
                egui::Window::new(format!("Report User: {target}"))
                    .collapsible(false)
                    .resizable(true)
                    .default_size([460.0, 300.0])
                    .show(ctx, |ui| {
                        ui.label(RichText::new(format!("Context: {tab_label}")).small().weak());
                        ui.add_space(4.0);
                        if let Some(err) = error {
                            ui.colored_label(Color32::from_rgb(255, 110, 110), err.as_str());
                            ui.add_space(4.0);
                        }
                        ui.label("Reason for report:");
                        ui.add(
                            egui::TextEdit::multiline(reason)
                                .desired_rows(6)
                                .desired_width(f32::INFINITY)
                                .hint_text("Describe what happened for F-Chat moderators..."),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let can_submit = !*submitting && !reason.trim().is_empty();
                            if ui
                                .add_enabled(
                                    can_submit,
                                    egui::Button::new(if *submitting {
                                        "Submitting..."
                                    } else {
                                        "Submit Report"
                                    }),
                                )
                                .clicked()
                            {
                                *submitting = true;
                                *error = None;
                                trigger_submit_report = Some((
                                    target.clone(),
                                    tab_label.clone(),
                                    tab_name.clone(),
                                    log_json.clone(),
                                    reason.trim().to_string(),
                                ));
                            }
                            if ui.button("Close").clicked() {
                                close_modal = true;
                            }
                        });
                    });
            }
            None => {}
        }

        if close_modal {
            for u in self.collect_modal_profile_urls() {
                ctx.forget_image(&u);
            }
            self.modal = None;
        }
        if let Some(ch_id) = join_ch {
            self.send_cmd("JCH", Some(json!({ "channel": ch_id })));
        }
        if let Some(peer) = open_pm {
            self.ensure_pm_open(&peer, true);
        }
        if let Some((st, sm)) = save_status {
            self.my_status = st.clone();
            self.my_statusmsg = sm.clone();
            self.send_cmd("STA", Some(json!({ "status": st, "statusmsg": sm })));
        }
        if reload_themes {
            self.themes = storage::load_themes();
        }
        if let Some(fsz) = preview_font {
            self.apply_font_size_val(ctx, fsz);
        }
        if let Some(tname) = preview_theme {
            let t = self.find_theme(&tname);
            self.active_theme = t.clone();
            self.apply_theme(ctx, &t);
        }
        if restore_preview {
            self.apply_font_size_val(ctx, self.settings.font_size);
            let t = self.find_theme(&self.settings.theme);
            self.active_theme = t.clone();
            self.apply_theme(ctx, &t);
        }
        if let Some(next_settings) = save_settings {
            let old_bg = self.settings.chat_bg_url.trim().to_string();
            let new_bg = next_settings.chat_bg_url.trim().to_string();
            if !old_bg.is_empty() && old_bg != new_bg {
                ctx.forget_image(&old_bg);
            }
            if !next_settings.show_eicons && self.settings.show_eicons {
                ctx.forget_all_images();
            }
            self.msg_heights.clear();
            self.settings = next_settings;
            let _ = storage::save_settings(&self.settings);
            self.apply_font_size_val(ctx, self.settings.font_size);
            let t = self.find_theme(&self.settings.theme);
            self.active_theme = t.clone();
            self.apply_theme(ctx, &t);
        }
        if let Some((name, tid, note)) = trigger_save_memo {
            let tx = self.bg_tx.clone();
            let account = self.account.clone();
            let ticket = self.ticket.clone();
            let ctx_c = ctx.clone();
            self.rt.spawn(async move {
                let res = api::save_character_memo(&account, &ticket, &tid, &note).await;
                let _ = tx.send(BgResult::MemoSaved(name, res));
                ctx_c.request_repaint();
            });
        }
        if let Some((char_name, img_url, fname)) = trigger_save_image {
            let tx = self.bg_tx.clone();
            let ctx_c = ctx.clone();
            self.rt.spawn(async move {
                let res = async {
                    let resp = reqwest::get(&img_url)
                        .await
                        .map_err(|e| format!("Download failed: {e}"))?;
                    if !resp.status().is_success() {
                        return Err(format!("HTTP {}", resp.status()));
                    }
                    let bytes = resp
                        .bytes()
                        .await
                        .map_err(|e| format!("Read failed: {e}"))?;
                    let dir = dirs::download_dir()
                        .unwrap_or_else(|| storage::get_data_dir().join("saved_images"));
                    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                    let out_path = dir.join(fname);
                    std::fs::write(&out_path, &bytes).map_err(|e| e.to_string())?;
                    Ok(out_path.to_string_lossy().to_string())
                }
                .await;
                let _ = tx.send(BgResult::ImageSaved(char_name, res));
                ctx_c.request_repaint();
            });
        }
        if let Some((target, tab_label, tab_name, log_json, reason)) = trigger_submit_report {
            let tx = self.bg_tx.clone();
            let account = self.account.clone();
            let ticket = self.ticket.clone();
            let my_char = self.character.clone();
            let ctx_c = ctx.clone();
            let report_msg = format!("Reporting user: [user]{target}[/user] | {reason}");
            self.rt.spawn(async move {
                let res = api::submit_report(
                    &account, &ticket, &my_char, &target, &reason, &tab_label, &log_json,
                )
                .await;
                let _ = tx.send(BgResult::ReportSubmitted {
                    target,
                    tab_name,
                    report_msg,
                    res,
                });
                ctx_c.request_repaint();
            });
        }
        if let Some(act) = modal_bb_action {
            match act {
                BbAction::OpenProfile(p) => self.open_profile(p),
                BbAction::JoinChannel(c) => self.send_cmd("JCH", Some(json!({ "channel": c }))),
                BbAction::UserMenu(um) => self.execute_user_menu_action(ctx, um),
            }
        }
    }
}

impl eframe::App for SkubChatApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.pending_forget_all {
            self.pending_forget_all = false;
            self.pending_forget_urls.clear();
            ctx.forget_all_images();
        } else if !self.pending_forget_urls.is_empty() {
            for u in self.pending_forget_urls.drain(..) {
                ctx.forget_image(&u);
            }
        }
        let now_t = ctx.input(|i| i.time);
        if now_t - self.last_image_gc > 15.0 {
            self.last_image_gc = now_t;
            let stale: Vec<String> = self
                .known_chat_images
                .iter()
                .filter(|(_, &last)| now_t - last > 25.0)
                .map(|(u, _)| u.clone())
                .collect();
            for u in stale {
                self.known_chat_images.remove(&u);
                ctx.forget_image(&u);
            }
        }
        self.poll_async();
        if self.view == View::Chat
            && !self.connected
            && self.allow_auto_reconnect
            && !self.loading
        {
            if let Some(at) = self.reconnect_at {
                if std::time::Instant::now() >= at {
                    self.reconnect_at = None;
                    self.reconnect_attempt += 1;
                    let ch = self.character.clone();
                    self.add_console(format!(
                        "Attempting reconnect (attempt #{})...",
                        self.reconnect_attempt
                    ));
                    self.start_connect(ctx, ch);
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_secs(1));
                }
            }
        }
        if self.view != View::Chat {
            self.video_bg.stop();
        }
        match self.view {
            View::Login => self.render_login(ctx),
            View::Characters => self.render_characters(ctx),
            View::Chat => self.render_chat(ctx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_profile_url_encodes_character_names() {
        assert_eq!(
            SkubChatApp::browser_profile_url("Skub"),
            "https://www.f-list.net/c/Skub/"
        );
        assert_eq!(
            SkubChatApp::browser_profile_url("Skub The Second"),
            "https://www.f-list.net/c/Skub%20The%20Second/"
        );
    }

    #[test]
    fn parses_timeout_arguments() {
        assert_eq!(
            SkubChatApp::parse_timeout_args("Skub The Second, 15"),
            Some(("Skub The Second".to_string(), 15))
        );
        assert_eq!(
            SkubChatApp::parse_timeout_args("Skub 30"),
            Some(("Skub".to_string(), 30))
        );
        assert_eq!(SkubChatApp::parse_timeout_args("Skub, 0"), None);
    }
}
