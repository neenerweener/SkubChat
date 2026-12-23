use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::OnceLock;
use tokio::sync::Mutex;

const FLIST_API_BASE: &str = "https://www.f-list.net/json/api";
const FLIST_TICKET_URL: &str = "https://www.f-list.net/json/getApiTicket.php";

static MAPPING_CACHE: OnceLock<Mutex<Option<Value>>> = OnceLock::new();

async fn get_mapping_list(client: &reqwest::Client) -> Option<Value> {
    let lock = MAPPING_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().await;
    if let Some(cached) = guard.as_ref() {
        return Some(cached.clone());
    }
    let resp = client
        .get(format!("{FLIST_API_BASE}/mapping-list.php"))
        .send()
        .await
        .ok()?;
    let val: Value = resp.json().await.ok()?;
    if val.get("infotags").is_some() {
        *guard = Some(val.clone());
        Some(val)
    } else {
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiTicketResponse {
    pub ticket: Option<String>,
    pub characters: Option<Vec<String>>,
    pub default_character: Option<String>,
    pub friends: Option<Vec<FriendEntry>>,
    pub bookmarks: Option<Vec<BookmarkEntry>>,
    pub account_id: Option<u64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendEntry {
    pub source_name: String,
    pub dest_name: String,
    pub last_online: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookmarkEntry {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginResult {
    pub ticket: String,
    pub account: String,
    pub characters: Vec<String>,
    pub default_character: String,
    pub friends: Vec<FriendEntry>,
    pub bookmarks: Vec<String>,
}

pub async fn get_api_ticket(account: &str, password: &str) -> Result<LoginResult, String> {
    let client = reqwest::Client::builder()
        .user_agent("SkubChat/1.01a")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let mut form = HashMap::new();
    form.insert("account", account);
    form.insert("password", password);
    form.insert("no_friends", "false");
    form.insert("no_bookmarks", "false");

    let resp = client
        .post(FLIST_TICKET_URL)
        .form(&form)
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;

    let data: ApiTicketResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid JSON response: {e}"))?;

    if let Some(err) = data.error {
        if !err.is_empty() {
            return Err(err);
        }
    }

    let ticket = data.ticket.ok_or_else(|| "Missing ticket in response".to_string())?;
    let characters = data.characters.unwrap_or_default();
    let default_character = data
        .default_character
        .unwrap_or_else(|| characters.first().cloned().unwrap_or_default());

    let friends = data.friends.unwrap_or_default();

    let bookmarks = data
        .bookmarks
        .unwrap_or_default()
        .into_iter()
        .map(|b| b.name)
        .collect();

    Ok(LoginResult {
        ticket,
        account: account.to_string(),
        characters,
        default_character,
        friends,
        bookmarks,
    })
}

pub async fn fetch_character_data(
    account: &str,
    ticket: &str,
    character_name: &str,
) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .user_agent("SkubChat/1.01a")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let mut form = HashMap::new();
    form.insert("account", account);
    form.insert("ticket", ticket);
    form.insert("name", character_name);

    let resp = client
        .post(format!("{FLIST_API_BASE}/character-data.php"))
        .form(&form)
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;

    let mut data: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid JSON: {e}"))?;

    if let Some(err) = data.get("error").and_then(|v| v.as_str()) {
        if !err.is_empty() {
            return Err(err.to_string());
        }
    }

    // Fetch gallery images from character-images.php using character numeric ID
    let char_id_str = data
        .get("id")
        .and_then(|v| {
            v.as_i64()
                .map(|n| n.to_string())
                .or_else(|| v.as_str().map(|s| s.to_string()))
        });

    if let Some(cid) = char_id_str {
        let mut img_form = HashMap::new();
        img_form.insert("account", account);
        img_form.insert("ticket", ticket);
        img_form.insert("id", cid.as_str());

        let mut got_galleries = false;
        if let Ok(img_resp) = client
            .post(format!("{FLIST_API_BASE}/character-images.php"))
            .form(&img_form)
            .send()
            .await
        {
            if let Ok(img_json) = img_resp.json::<Value>().await {
                if let Some(obj) = data.as_object_mut() {
                    if let Some(images) = img_json.get("images").cloned() {
                        obj.insert("images".to_string(), images);
                    }
                    if let Some(galleries) = img_json.get("galleries").cloned() {
                        obj.insert("galleries".to_string(), galleries);
                        got_galleries = true;
                    }
                }
            }
        }

        if !got_galleries {
            let mut prof_img_form = HashMap::new();
            prof_img_form.insert("character_id", cid.as_str());
            if let Ok(prof_resp) = client
                .post("https://www.f-list.net/json/profile-images.json")
                .form(&prof_img_form)
                .send()
                .await
            {
                if let Ok(prof_json) = prof_resp.json::<Value>().await {
                    let has_err = prof_json
                        .get("error")
                        .and_then(|v| v.as_str())
                        .map(|s| !s.is_empty())
                        .unwrap_or(false);
                    if !has_err {
                        if let Some(obj) = data.as_object_mut() {
                            if let Some(images) = prof_json.get("images").cloned() {
                                obj.insert("images".to_string(), images);
                            }
                            if let Some(galleries) = prof_json.get("galleries").cloned() {
                                obj.insert("galleries".to_string(), galleries);
                            }
                        }
                    }
                }
            }
        }
    }

    // Resolve human-readable infotags using cached mapping-list.php
    if let Some(mapping) = get_mapping_list(&client).await {
        let mut resolved = Vec::new();
        if let (Some(char_infotags), Some(map_infotags)) = (
            data.get("infotags").and_then(|v| v.as_object()),
            mapping.get("infotags").and_then(|v| v.as_array()),
        ) {
            let list_items = mapping.get("listitems").and_then(|v| v.as_array());
            for tag_def in map_infotags {
                let Some(tag_id) = tag_def.get("id").and_then(|v| v.as_str()) else {
                    continue;
                };
                let Some(raw_val) = char_infotags.get(tag_id).and_then(|v| v.as_str()) else {
                    continue;
                };
                let trimmed = raw_val.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let tag_name = tag_def
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or(tag_id);
                let tag_type = tag_def
                    .get("type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("text");

                let display_val = if tag_type == "list" {
                    list_items
                        .and_then(|items| {
                            items.iter().find(|it| {
                                it.get("id").and_then(|v| v.as_str()) == Some(trimmed)
                            })
                        })
                        .and_then(|it| it.get("value").and_then(|v| v.as_str()))
                        .unwrap_or(trimmed)
                        .to_string()
                } else {
                    trimmed.to_string()
                };

                resolved.push(json!({
                    "name": tag_name,
                    "value": display_val
                }));
            }
        }
        if let Some(obj) = data.as_object_mut() {
            obj.insert("resolved_infotags".to_string(), Value::Array(resolved));
        }
    }

    Ok(data)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoData {
    pub id: String,
    pub note: String,
}

pub async fn get_character_memo(
    account: &str,
    ticket: &str,
    target_name: &str,
) -> Result<MemoData, String> {
    let val = api_post_simple(
        account,
        ticket,
        "character-memo-get2.php",
        &[("target", target_name)],
    )
    .await?;

    let id = val
        .get("id")
        .and_then(|v| {
            v.as_i64()
                .map(|n| n.to_string())
                .or_else(|| v.as_str().map(String::from))
        })
        .ok_or_else(|| "Missing character ID in memo response".to_string())?;

    let note = val
        .get("note")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    Ok(MemoData { id, note })
}

pub async fn save_character_memo(
    account: &str,
    ticket: &str,
    target_id: &str,
    note: &str,
) -> Result<String, String> {
    let val = api_post_simple(
        account,
        ticket,
        "character-memo-save.php",
        &[("target", target_id), ("note", note)],
    )
    .await?;

    Ok(val
        .get("note")
        .and_then(|v| v.as_str())
        .unwrap_or(note)
        .to_string())
}

pub async fn submit_report(
    account: &str,
    ticket: &str,
    character: &str,
    report_user: &str,
    report_text: &str,
    channel_label: &str,
    log_json: &str,
) -> Result<i64, String> {
    let val = api_post_simple(
        account,
        ticket,
        "report-submit.php",
        &[
            ("character", character),
            ("reportText", report_text),
            ("log", log_json),
            ("channel", channel_label),
            ("text", "true"),
            ("reportUser", report_user),
        ],
    )
    .await?;

    val.get("log_id")
        .and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok()))
        })
        .ok_or_else(|| "Missing log_id in report response".to_string())
}

pub async fn add_bookmark(account: &str, ticket: &str, name: &str) -> Result<Value, String> {
    api_post_simple(account, ticket, "bookmark-add.php", &[("name", name)]).await
}

pub async fn remove_bookmark(account: &str, ticket: &str, name: &str) -> Result<Value, String> {
    api_post_simple(account, ticket, "bookmark-remove.php", &[("name", name)]).await
}

async fn api_post_simple(
    account: &str,
    ticket: &str,
    endpoint: &str,
    extra: &[(&str, &str)],
) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .user_agent("Skub-Chat/1.01a")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let mut form: HashMap<&str, &str> = HashMap::new();
    form.insert("account", account);
    form.insert("ticket", ticket);
    for (k, v) in extra {
        form.insert(*k, *v);
    }

    let resp = client
        .post(format!("{FLIST_API_BASE}/{endpoint}"))
        .form(&form)
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;

    let data: Value = resp
        .json::<Value>()
        .await
        .map_err(|e| format!("Invalid JSON: {e}"))?;

    if let Some(err) = data.get("error").and_then(|v| v.as_str()) {
        if !err.is_empty() {
            return Err(err.to_string());
        }
    }

    Ok(data)
}
