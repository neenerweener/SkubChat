use egui::{Align, Color32, FontFamily, FontId, RichText, TextFormat, Ui, Vec2};
use serde_json::Value;

pub fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BbSegment {
    Text {
        text: String,
        bold: bool,
        italic: bool,
        underline: bool,
        strike: bool,
        sup: bool,
        sub: bool,
        big: bool,
        small: bool,
        color: Option<Color32>,
    },
    Link {
        label: String,
        url: String,
    },
    User(String),
    Session {
        title: String,
        channel_id: String,
    },
    Icon(String),
    Eicon(String),
    InlineImage {
        id_or_url: String,
        alt: String,
    },
    Collapse {
        title: String,
        body: String,
    },
    Quote(String),
    Spoiler(String),
}

pub enum BbAction {
    OpenProfile(String),
    JoinChannel(String),
    UserMenu(UserMenuAction),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UserMenuFlags {
    pub is_bookmarked: bool,
    pub is_ignored: bool,
    pub is_ads_hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserMenuAction {
    ViewConversation(String),
    OpenConversation(String),
    OpenBrowserProfile(String),
    ViewMemo(String),
    ToggleBookmark(String),
    ToggleHideAds(String),
    ToggleIgnore(String),
    ReportUser(String),
}

pub fn attach_user_context_menu(
    resp: &egui::Response,
    target_user: &str,
    my_character: &str,
    flags: UserMenuFlags,
    out_action: &mut Option<UserMenuAction>,
) {
    if target_user.is_empty() || target_user == "System" || target_user == "Dice" {
        return;
    }
    let user = target_user.to_string();
    let is_self = !my_character.is_empty() && target_user.eq_ignore_ascii_case(my_character);

    resp.context_menu(|ui| {
        ui.set_min_width(175.0);
        ui.label(RichText::new(&user).family(bold_family()).strong());
        ui.separator();

        if ui.button("View Conversation").clicked() {
            *out_action = Some(UserMenuAction::ViewConversation(user.clone()));
            ui.close_menu();
        }
        if ui.button("Open Conversation").clicked() {
            *out_action = Some(UserMenuAction::OpenConversation(user.clone()));
            ui.close_menu();
        }
        if ui.button("Profile").clicked() {
            *out_action = Some(UserMenuAction::OpenBrowserProfile(user.clone()));
            ui.close_menu();
        }
        if ui.button("View Memo").clicked() {
            *out_action = Some(UserMenuAction::ViewMemo(user.clone()));
            ui.close_menu();
        }
        if ui
            .button(if flags.is_bookmarked {
                "Unbookmark"
            } else {
                "Bookmark"
            })
            .clicked()
        {
            *out_action = Some(UserMenuAction::ToggleBookmark(user.clone()));
            ui.close_menu();
        }
        if !is_self {
            if ui
                .button(if flags.is_ads_hidden {
                    "Unhide Ads"
                } else {
                    "Hide Ads"
                })
                .clicked()
            {
                *out_action = Some(UserMenuAction::ToggleHideAds(user.clone()));
                ui.close_menu();
            }
            ui.separator();
            if ui
                .button(if flags.is_ignored {
                    "Unignore"
                } else {
                    "Ignore"
                })
                .clicked()
            {
                *out_action = Some(UserMenuAction::ToggleIgnore(user.clone()));
                ui.close_menu();
            }
            if ui.button("Report user").clicked() {
                *out_action = Some(UserMenuAction::ReportUser(user.clone()));
                ui.close_menu();
            }
        }
    });
}

pub fn decode_entities(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

pub fn parse_color(name: &str) -> Option<Color32> {
    let lower = name.trim().to_lowercase();
    if let Some(hex) = lower.strip_prefix('#') {
        if hex.len() == 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some(Color32::from_rgb(r, g, b));
        }
    }
    match lower.as_str() {
        "red" => Some(Color32::from_rgb(235, 77, 75)),
        "blue" => Some(Color32::from_rgb(72, 149, 239)),
        "green" => Some(Color32::from_rgb(59, 165, 93)),
        "yellow" => Some(Color32::from_rgb(250, 176, 5)),
        "pink" => Some(Color32::from_rgb(255, 102, 153)),
        "purple" => Some(Color32::from_rgb(165, 94, 234)),
        "orange" => Some(Color32::from_rgb(255, 159, 67)),
        "cyan" => Some(Color32::from_rgb(34, 211, 238)),
        "white" => Some(Color32::WHITE),
        "black" => Some(Color32::from_rgb(30, 30, 30)),
        "gray" | "grey" => Some(Color32::GRAY),
        "brown" => Some(Color32::from_rgb(165, 105, 79)),
        _ => None,
    }
}

#[derive(Clone, Default)]
struct StyleState {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    sup: bool,
    sub: bool,
    big: bool,
    small: bool,
    color: Option<Color32>,
}

fn find_matching_close_tag(rest: &str, open_prefix: &str, close_tag: &str) -> Option<usize> {
    let lower = rest.to_lowercase();
    let mut depth = 1usize;
    let mut pos = 0usize;
    while pos < lower.len() {
        let next_open = lower[pos..].find(open_prefix).map(|p| pos + p);
        let next_close = lower[pos..].find(close_tag).map(|p| pos + p);
        match (next_open, next_close) {
            (Some(o), Some(c)) if o < c => {
                depth += 1;
                pos = o + open_prefix.len();
            }
            (_, Some(c)) => {
                depth -= 1;
                if depth == 0 {
                    return Some(c);
                }
                pos = c + close_tag.len();
            }
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
pub fn parse_bbcode(raw: &str) -> Vec<BbSegment> {
    parse_bbcode_styled(raw, false)
}

pub fn parse_bbcode_styled(raw: &str, base_italic: bool) -> Vec<BbSegment> {
    let input = decode_entities(raw);
    let mut out = Vec::new();
    let mut style = StyleState {
        italic: base_italic,
        ..StyleState::default()
    };
    let mut i = 0;
    let bytes = input.as_bytes();
    let mut buf = String::new();

    let flush = |buf: &mut String, out: &mut Vec<BbSegment>, st: &StyleState| {
        if !buf.is_empty() {
            out.push(BbSegment::Text {
                text: std::mem::take(buf),
                bold: st.bold,
                italic: st.italic,
                underline: st.underline,
                strike: st.strike,
                sup: st.sup,
                sub: st.sub,
                big: st.big,
                small: st.small,
                color: st.color,
            });
        }
    };

    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(rel_end) = input[i..].find(']') {
                let tag_raw = &input[i + 1..i + rel_end];
                let tag_lower = tag_raw.to_lowercase();

                if tag_lower == "noparse" {
                    if let Some(close_rel) = input[i + rel_end + 1..].to_lowercase().find("[/noparse]") {
                        flush(&mut buf, &mut out, &style);
                        let inner = &input[i + rel_end + 1..i + rel_end + 1 + close_rel];
                        out.push(BbSegment::Text {
                            text: inner.to_string(),
                            bold: style.bold,
                            italic: style.italic,
                            underline: style.underline,
                            strike: style.strike,
                            sup: style.sup,
                            sub: style.sub,
                            big: style.big,
                            small: style.small,
                            color: style.color,
                        });
                        i = i + rel_end + 1 + close_rel + "[/noparse]".len();
                        continue;
                    }
                }

                if tag_lower == "icon" {
                    if let Some(close_rel) = input[i + rel_end + 1..].to_lowercase().find("[/icon]") {
                        flush(&mut buf, &mut out, &style);
                        let name = input[i + rel_end + 1..i + rel_end + 1 + close_rel].trim();
                        out.push(BbSegment::Icon(name.to_string()));
                        i = i + rel_end + 1 + close_rel + "[/icon]".len();
                        continue;
                    }
                }

                if tag_lower == "img" {
                    if let Some(close_rel) = input[i + rel_end + 1..].to_lowercase().find("[/img]") {
                        flush(&mut buf, &mut out, &style);
                        let url = input[i + rel_end + 1..i + rel_end + 1 + close_rel].trim().to_string();
                        out.push(BbSegment::InlineImage {
                            id_or_url: url,
                            alt: String::new(),
                        });
                        i = i + rel_end + 1 + close_rel + "[/img]".len();
                        continue;
                    }
                }

                if let Some(img_id) = tag_raw.strip_prefix("img=").or_else(|| tag_raw.strip_prefix("IMG=")) {
                    if let Some(close_rel) = input[i + rel_end + 1..].to_lowercase().find("[/img]") {
                        flush(&mut buf, &mut out, &style);
                        let alt = input[i + rel_end + 1..i + rel_end + 1 + close_rel].trim().to_string();
                        out.push(BbSegment::InlineImage {
                            id_or_url: img_id.trim().to_string(),
                            alt,
                        });
                        i = i + rel_end + 1 + close_rel + "[/img]".len();
                        continue;
                    }
                }

                if let Some(col_title) = tag_raw.strip_prefix("collapse=").or_else(|| tag_raw.strip_prefix("COLLAPSE=")) {
                    if let Some(close_rel) = find_matching_close_tag(&input[i + rel_end + 1..], "[collapse=", "[/collapse]") {
                        flush(&mut buf, &mut out, &style);
                        let body = input[i + rel_end + 1..i + rel_end + 1 + close_rel].to_string();
                        out.push(BbSegment::Collapse {
                            title: col_title.trim().to_string(),
                            body,
                        });
                        i = i + rel_end + 1 + close_rel + "[/collapse]".len();
                        continue;
                    }
                }

                if tag_lower == "quote" {
                    if let Some(close_rel) = find_matching_close_tag(&input[i + rel_end + 1..], "[quote]", "[/quote]") {
                        flush(&mut buf, &mut out, &style);
                        let body = input[i + rel_end + 1..i + rel_end + 1 + close_rel].to_string();
                        out.push(BbSegment::Quote(body));
                        i = i + rel_end + 1 + close_rel + "[/quote]".len();
                        continue;
                    }
                }

                if tag_lower == "eicon" {
                    if let Some(close_rel) = input[i + rel_end + 1..].to_lowercase().find("[/eicon]") {
                        flush(&mut buf, &mut out, &style);
                        let name = input[i + rel_end + 1..i + rel_end + 1 + close_rel].trim();
                        out.push(BbSegment::Eicon(name.to_string()));
                        i = i + rel_end + 1 + close_rel + "[/eicon]".len();
                        continue;
                    }
                }

                if tag_lower == "user" {
                    if let Some(close_rel) = input[i + rel_end + 1..].to_lowercase().find("[/user]") {
                        flush(&mut buf, &mut out, &style);
                        let name = input[i + rel_end + 1..i + rel_end + 1 + close_rel].trim();
                        out.push(BbSegment::User(name.to_string()));
                        i = i + rel_end + 1 + close_rel + "[/user]".len();
                        continue;
                    }
                }

                if tag_lower == "spoiler" {
                    if let Some(close_rel) = input[i + rel_end + 1..].to_lowercase().find("[/spoiler]") {
                        flush(&mut buf, &mut out, &style);
                        let inner = input[i + rel_end + 1..i + rel_end + 1 + close_rel].to_string();
                        out.push(BbSegment::Spoiler(inner));
                        i = i + rel_end + 1 + close_rel + "[/spoiler]".len();
                        continue;
                    }
                }

                if tag_lower == "url" {
                    if let Some(close_rel) = input[i + rel_end + 1..].to_lowercase().find("[/url]") {
                        flush(&mut buf, &mut out, &style);
                        let url = input[i + rel_end + 1..i + rel_end + 1 + close_rel].trim().to_string();
                        out.push(BbSegment::Link {
                            label: url.clone(),
                            url,
                        });
                        i = i + rel_end + 1 + close_rel + "[/url]".len();
                        continue;
                    }
                }

                if let Some(url_val) = tag_raw.strip_prefix("url=").or_else(|| tag_raw.strip_prefix("URL=")) {
                    if let Some(close_rel) = input[i + rel_end + 1..].to_lowercase().find("[/url]") {
                        flush(&mut buf, &mut out, &style);
                        let raw_label = &input[i + rel_end + 1..i + rel_end + 1 + close_rel];
                        let clean_url = url_val.trim().to_string();
                        let label = if raw_label.trim().is_empty() {
                            clean_url.clone()
                        } else {
                            raw_label.to_string()
                        };
                        out.push(BbSegment::Link {
                            label,
                            url: clean_url,
                        });
                        i = i + rel_end + 1 + close_rel + "[/url]".len();
                        continue;
                    }
                }

                if let Some(title) = tag_raw.strip_prefix("session=").or_else(|| tag_raw.strip_prefix("SESSION=")) {
                    if let Some(close_rel) = input[i + rel_end + 1..].to_lowercase().find("[/session]") {
                        flush(&mut buf, &mut out, &style);
                        let ch_id = input[i + rel_end + 1..i + rel_end + 1 + close_rel].trim().to_string();
                        out.push(BbSegment::Session {
                            title: title.trim().to_string(),
                            channel_id: ch_id,
                        });
                        i = i + rel_end + 1 + close_rel + "[/session]".len();
                        continue;
                    }
                }

                let handled = match tag_lower.as_str() {
                    "b" | "heading" => {
                        flush(&mut buf, &mut out, &style);
                        style.bold = true;
                        true
                    }
                    "/b" | "/heading" => {
                        flush(&mut buf, &mut out, &style);
                        style.bold = false;
                        true
                    }
                    "i" => {
                        flush(&mut buf, &mut out, &style);
                        style.italic = true;
                        true
                    }
                    "/i" => {
                        flush(&mut buf, &mut out, &style);
                        style.italic = base_italic;
                        true
                    }
                    "u" => {
                        flush(&mut buf, &mut out, &style);
                        style.underline = true;
                        true
                    }
                    "/u" => {
                        flush(&mut buf, &mut out, &style);
                        style.underline = false;
                        true
                    }
                    "s" => {
                        flush(&mut buf, &mut out, &style);
                        style.strike = true;
                        true
                    }
                    "/s" => {
                        flush(&mut buf, &mut out, &style);
                        style.strike = false;
                        true
                    }
                    "sup" => {
                        flush(&mut buf, &mut out, &style);
                        style.sup = true;
                        true
                    }
                    "/sup" => {
                        flush(&mut buf, &mut out, &style);
                        style.sup = false;
                        true
                    }
                    "sub" => {
                        flush(&mut buf, &mut out, &style);
                        style.sub = true;
                        true
                    }
                    "/sub" => {
                        flush(&mut buf, &mut out, &style);
                        style.sub = false;
                        true
                    }
                    "big" => {
                        flush(&mut buf, &mut out, &style);
                        style.big = true;
                        true
                    }
                    "/big" => {
                        flush(&mut buf, &mut out, &style);
                        style.big = false;
                        true
                    }
                    "small" => {
                        flush(&mut buf, &mut out, &style);
                        style.small = true;
                        true
                    }
                    "/small" => {
                        flush(&mut buf, &mut out, &style);
                        style.small = false;
                        true
                    }
                    "left" | "/left" | "center" | "/center" | "right" | "/right" | "justify"
                    | "/justify" | "indent" | "/indent" => {
                        flush(&mut buf, &mut out, &style);
                        buf.push('\n');
                        true
                    }
                    "/color" => {
                        flush(&mut buf, &mut out, &style);
                        style.color = None;
                        true
                    }
                    _ if tag_lower.starts_with("color=") => {
                        flush(&mut buf, &mut out, &style);
                        style.color = parse_color(&tag_raw[6..]);
                        true
                    }
                    "hr" => {
                        flush(&mut buf, &mut out, &style);
                        buf.push('\n');
                        true
                    }
                    _ => false,
                };

                if handled {
                    i = i + rel_end + 1;
                    continue;
                }
            }
        }

        if let Some(ch) = input[i..].chars().next() {
            buf.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    flush(&mut buf, &mut out, &style);
    out
}

pub fn outlined_gender_name(
    ui: &mut Ui,
    text: &str,
    font_id: egui::FontId,
    color: Color32,
    italics: bool,
) -> egui::Response {
    let make_job = |c: Color32| {
        let mut job = egui::text::LayoutJob::default();
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: font_id.clone(),
                color: c,
                italics,
                ..Default::default()
            },
        );
        job
    };
    let fg_galley = ui.fonts(|f| f.layout_job(make_job(color)));
    let outline_galley = ui.fonts(|f| f.layout_job(make_job(Color32::BLACK)));
    let pad = egui::vec2(5.0, 3.0);
    let (rect, resp) = ui.allocate_exact_size(fg_galley.size() + pad * 2.0, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let pos = rect.min + pad;
        let painter = ui.painter();
        for (radius, steps) in [(5.0_f32, 8usize), (2.5_f32, 4usize)] {
            for step in 0..steps {
                let angle = (step as f32) * std::f32::consts::TAU / (steps as f32);
                let offset = egui::vec2(angle.cos() * radius, angle.sin() * radius);
                painter.galley(pos + offset, outline_galley.clone(), Color32::BLACK);
            }
        }
        painter.galley(pos, fg_galley, color);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            let y = pos.y + rect.height() - pad.y * 2.0 + 1.0;
            painter.line_segment(
                [egui::pos2(pos.x, y), egui::pos2(rect.max.x - pad.x, y)],
                egui::Stroke::new(1.0_f32, color),
            );
        }
    }
    resp
}

pub fn render_bbcode(
    ui: &mut Ui,
    raw: &str,
    show_eicons: bool,
    eicon_size: f32,
    my_character: &str,
    flags_lookup: &dyn Fn(&str) -> UserMenuFlags,
) -> Option<BbAction> {
    render_bbcode_styled(ui, raw, show_eicons, eicon_size, false, my_character, flags_lookup)
}

pub fn render_bbcode_styled(
    ui: &mut Ui,
    raw: &str,
    show_eicons: bool,
    eicon_size: f32,
    base_italic: bool,
    my_character: &str,
    flags_lookup: &dyn Fn(&str) -> UserMenuFlags,
) -> Option<BbAction> {
    render_bbcode_full(
        ui,
        raw,
        show_eicons,
        eicon_size,
        base_italic,
        None,
        my_character,
        flags_lookup,
    )
}

pub fn render_bbcode_full(
    ui: &mut Ui,
    raw: &str,
    show_eicons: bool,
    eicon_size: f32,
    base_italic: bool,
    inlines: Option<&Value>,
    my_character: &str,
    flags_lookup: &dyn Fn(&str) -> UserMenuFlags,
) -> Option<BbAction> {
    let segments = parse_bbcode_styled(raw, base_italic);
    let mut action = None;
    let mut menu_action = None;

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for seg in segments {
            match seg {
                BbSegment::Text {
                    text,
                    bold,
                    italic,
                    underline,
                    strike,
                    sup,
                    sub,
                    big,
                    small,
                    color,
                } => {
                    if sup || sub {
                        let base_size = ui.text_style_height(&egui::TextStyle::Body) * 0.72;
                        let family = if bold { bold_family() } else { FontFamily::Proportional };
                        let mut job = egui::text::LayoutJob::default();
                        job.append(
                            &text,
                            0.0,
                            TextFormat {
                                font_id: FontId::new(base_size.max(9.0), family),
                                color: color.unwrap_or_else(|| ui.visuals().text_color()),
                                italics: italic,
                                underline: if underline {
                                    egui::Stroke::new(1.0_f32, color.unwrap_or_else(|| ui.visuals().text_color()))
                                } else {
                                    egui::Stroke::NONE
                                },
                                strikethrough: if strike {
                                    egui::Stroke::new(1.0_f32, color.unwrap_or_else(|| ui.visuals().text_color()))
                                } else {
                                    egui::Stroke::NONE
                                },
                                valign: if sup { Align::TOP } else { Align::BOTTOM },
                                ..Default::default()
                            },
                        );
                        ui.label(job);
                    } else {
                        let mut rt = RichText::new(text);
                        if bold {
                            rt = rt.family(bold_family()).strong();
                        }
                        if italic {
                            rt = rt.italics();
                        }
                        if underline {
                            rt = rt.underline();
                        }
                        if strike {
                            rt = rt.strikethrough();
                        }
                        if big {
                            rt = rt.size(ui.text_style_height(&egui::TextStyle::Body) * 1.28);
                        } else if small {
                            rt = rt.small();
                        }
                        if let Some(c) = color {
                            rt = rt.color(c);
                        }
                        ui.label(rt);
                    }
                }
                BbSegment::Link { label, url } => {
                    let mut rt = RichText::new(label);
                    if base_italic {
                        rt = rt.italics();
                    }
                    ui.hyperlink_to(rt, url);
                }
                BbSegment::User(name) => {
                    let mut rt = RichText::new(format!("@{name}"))
                        .family(bold_family())
                        .strong();
                    if base_italic {
                        rt = rt.italics();
                    }
                    let resp = ui.link(rt);
                    attach_user_context_menu(
                        &resp,
                        &name,
                        my_character,
                        flags_lookup(&name),
                        &mut menu_action,
                    );
                    if resp.clicked() {
                        action = Some(BbAction::OpenProfile(name));
                    }
                }
                BbSegment::Session { title, channel_id } => {
                    if ui
                        .link(RichText::new(format!("#{title}")).strong())
                        .clicked()
                    {
                        action = Some(BbAction::JoinChannel(channel_id));
                    }
                }
                BbSegment::Icon(name) => {
                    let url = format!(
                        "https://static.f-list.net/images/avatar/{}.png",
                        name.to_lowercase().replace(' ', "%20")
                    );
                    let resp = ui
                        .add(
                            egui::Image::new(url)
                                .fit_to_exact_size(Vec2::splat(24.0))
                                .rounding(3.0)
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text(&name);
                    attach_user_context_menu(
                        &resp,
                        &name,
                        my_character,
                        flags_lookup(&name),
                        &mut menu_action,
                    );
                    if resp.clicked() {
                        action = Some(BbAction::OpenProfile(name));
                    }
                }
                BbSegment::Eicon(name) => {
                    if show_eicons {
                        let url = format!(
                            "https://static.f-list.net/images/eicon/{}.gif",
                            name.to_lowercase()
                        );
                        ui.add(
                            egui::Image::new(url)
                                .fit_to_exact_size(egui::vec2(eicon_size, eicon_size))
                                .rounding(4.0),
                        )
                        .on_hover_text(format!(":{name}:"));
                    } else {
                        ui.label(format!(":{name}:"));
                    }
                }
                BbSegment::InlineImage { id_or_url, alt } => {
                    let resolved_url = inlines
                        .and_then(|map| map.get(&id_or_url))
                        .and_then(|entry| {
                            let h = entry.get("hash").and_then(|v| v.as_str())?;
                            let ext = entry.get("extension").and_then(|v| v.as_str())?;
                            if h.len() >= 4 {
                                Some(format!(
                                    "https://static.f-list.net/images/charinline/{}/{}/{}.{}",
                                    &h[0..2],
                                    &h[2..4],
                                    h,
                                    ext
                                ))
                            } else {
                                None
                            }
                        })
                        .or_else(|| {
                            if id_or_url.starts_with("http://") || id_or_url.starts_with("https://") {
                                Some(id_or_url.clone())
                            } else {
                                None
                            }
                        });

                    if let Some(url) = resolved_url {
                        let resp = ui.add(
                            egui::Image::new(url)
                                .max_width(460.0)
                                .max_height(380.0)
                                .rounding(6.0),
                        );
                        if !alt.is_empty() {
                            resp.on_hover_text(alt);
                        }
                    } else if !alt.is_empty() {
                        ui.label(format!("[Image: {alt}]"));
                    }
                }
                BbSegment::Collapse { title, body } => {
                    ui.end_row();
                    egui::CollapsingHeader::new(RichText::new(title).strong())
                        .default_open(false)
                        .show(ui, |ui| {
                            if let Some(act) = render_bbcode_full(
                                ui,
                                &body,
                                show_eicons,
                                eicon_size,
                                base_italic,
                                inlines,
                                my_character,
                                flags_lookup,
                            ) {
                                action = Some(act);
                            }
                        });
                }
                BbSegment::Quote(body) => {
                    ui.end_row();
                    egui::Frame::group(ui.style())
                        .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                        .show(ui, |ui| {
                            if let Some(act) = render_bbcode_full(
                                ui,
                                &body,
                                show_eicons,
                                eicon_size,
                                base_italic,
                                inlines,
                                my_character,
                                flags_lookup,
                            ) {
                                action = Some(act);
                            }
                        });
                }
                BbSegment::Spoiler(inner) => {
                    ui.label(RichText::new(format!("[Spoiler: {inner}]")).weak())
                        .on_hover_text(inner);
                }
            }
        }
    });

    if let Some(ma) = menu_action {
        return Some(BbAction::UserMenu(ma));
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_html_entities() {
        assert_eq!(decode_entities("Jazz. &lt;3 &amp; &gt;"), "Jazz. <3 & >");
    }

    #[test]
    fn parses_color_and_bold() {
        let segs = parse_bbcode("[b][color=red]Hi[/color][/b]");
        assert_eq!(
            segs,
            vec![BbSegment::Text {
                text: "Hi".to_string(),
                bold: true,
                italic: false,
                underline: false,
                strike: false,
                sup: false,
                sub: false,
                big: false,
                small: false,
                color: Some(Color32::from_rgb(235, 77, 75)),
            }]
        );
    }

    #[test]
    fn empty_url_label_falls_back_to_url() {
        let segs = parse_bbcode("[url=Website.com][/url]");
        assert_eq!(
            segs,
            vec![BbSegment::Link {
                label: "Website.com".to_string(),
                url: "Website.com".to_string(),
            }]
        );
    }

    #[test]
    fn parses_sup_and_sub() {
        let segs = parse_bbcode("[sup]sub[/sup] [sub]Sup[/sub]");
        assert!(matches!(&segs[0], BbSegment::Text { text, sup: true, sub: false, .. } if text == "sub"));
        assert!(matches!(&segs[2], BbSegment::Text { text, sup: false, sub: true, .. } if text == "Sup"));
    }

    #[test]
    fn parses_inline_img_and_collapse() {
        let segs = parse_bbcode("[img=123]My Pic[/img] [collapse=Details]Hi[/collapse]");
        assert_eq!(
            segs[0],
            BbSegment::InlineImage {
                id_or_url: "123".to_string(),
                alt: "My Pic".to_string(),
            }
        );
        assert_eq!(
            segs[2],
            BbSegment::Collapse {
                title: "Details".to_string(),
                body: "Hi".to_string(),
            }
        );
    }

    #[test]
    fn parses_nested_collapses() {
        let segs = parse_bbcode("[collapse=A][collapse=B]Inner[/collapse][/collapse]");
        assert_eq!(
            segs,
            vec![BbSegment::Collapse {
                title: "A".to_string(),
                body: "[collapse=B]Inner[/collapse]".to_string(),
            }]
        );
    }

    #[test]
    fn parses_session_and_eicon() {
        let segs = parse_bbcode("[session=Lounge]ADH-123[/session] [eicon]skub[/eicon]");
        assert_eq!(
            segs[0],
            BbSegment::Session {
                title: "Lounge".to_string(),
                channel_id: "ADH-123".to_string(),
            }
        );
        assert_eq!(segs[2], BbSegment::Eicon("skub".to_string()));
    }

    #[test]
    fn base_italic_keeps_action_text_italicized() {
        let segs = parse_bbcode_styled("waves [color=pink]hello[/color]", true);
        assert!(matches!(&segs[0], BbSegment::Text { italic: true, .. }));
        assert!(matches!(&segs[1], BbSegment::Text { italic: true, .. }));
    }
}
