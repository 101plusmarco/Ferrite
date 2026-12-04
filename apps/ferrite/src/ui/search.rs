//! Discord-style search bar with interactive filter suggestions and query parser.
//! Supports `from:`, `mentions:`, `has:`, `in:`, `before:`, `during:`, `after:`,
//! `pinned:`, and `author_type:`.

use crate::app::RustCord;
use crate::store::Store;
use crate::style::{bold, icon, icon_font, medium};
use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone, Utc};
use discord::model::{channel_kind, Channel, Id, User};
use discord::SearchParams;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, CursorIcon, FontId, Frame, Key, Margin, Order, Rect, RichText, Rounding, Sense, Stroke, TextEdit, Ui};
use std::collections::{HashMap, HashSet};

const HAS_OPTIONS: &[(&str, &str)] = &[
    ("link", "Has a link"),
    ("embed", "Has an embed"),
    ("file", "Has an attachment"),
    ("video", "Has a video"),
    ("image", "Has an image"),
    ("sound", "Has audio"),
    ("sticker", "Has a sticker"),
    ("poll", "Has a poll"),
];

const AUTHOR_TYPES: &[(&str, &str)] = &[
    ("user", "Human accounts"),
    ("bot", "Bot accounts"),
    ("webhook", "Webhooks"),
];

const FILTER_KEYS: &[&str] = &["from", "mentions", "has", "in", "before", "during", "after", "pinned", "author_type"];

/// Split a search query into tokens, keeping `"quoted phrases"` attached to a `key:` prefix.
fn tokenize(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in raw.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Convert a date string (`YYYY-MM-DD`, `YYYY-MM`, `YYYY`, `today`, `yesterday`)
/// to `(start_of_range_ms, end_of_range_exclusive_ms)` in UTC.
fn parse_date_bounds(raw: &str) -> Option<(u64, u64)> {
    let s = raw.trim().to_ascii_lowercase();
    let today = Local::now().date_naive();
    let (start, end) = match s.as_str() {
        "today" => (today, today + Duration::days(1)),
        "yesterday" => (today - Duration::days(1), today),
        _ => {
            let parts: Vec<&str> = s.split('-').collect();
            match parts.as_slice() {
                [y, m, d] => {
                    let date = NaiveDate::from_ymd_opt(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)?;
                    (date, date + Duration::days(1))
                }
                [y, m] => {
                    let year: i32 = y.parse().ok()?;
                    let month: u32 = m.parse().ok()?;
                    let start = NaiveDate::from_ymd_opt(year, month, 1)?;
                    let end = if month == 12 {
                        NaiveDate::from_ymd_opt(year + 1, 1, 1)?
                    } else {
                        NaiveDate::from_ymd_opt(year, month + 1, 1)?
                    };
                    (start, end)
                }
                [y] if y.len() == 4 => {
                    let year: i32 = y.parse().ok()?;
                    (NaiveDate::from_ymd_opt(year, 1, 1)?, NaiveDate::from_ymd_opt(year + 1, 1, 1)?)
                }
                _ => return None,
            }
        }
    };
    let to_ms = |d: NaiveDate| -> Option<u64> {
        let dt = Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0)?);
        u64::try_from(dt.timestamp_millis()).ok()
    };
    Some((to_ms(start)?, to_ms(end)?))
}

fn resolve_user(val: &str, guild: Option<Id>, channel: Id, store: &Store, picked: &HashMap<String, Id>) -> Option<Id> {
    let trimmed = val.trim().trim_start_matches('@');
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(n) = trimmed.parse::<u64>() {
        return Some(Id(n));
    }
    let needle = trimmed.to_ascii_lowercase();
    if let Some(&id) = picked.get(&needle) {
        return Some(id);
    }
    if let Some(me) = &store.me {
        if me.username.eq_ignore_ascii_case(&needle) || me.display_name().eq_ignore_ascii_case(&needle) {
            return Some(me.id);
        }
    }
    if let Some(c) = store.channels.get(&channel) {
        for u in &c.recipients {
            if u.username.eq_ignore_ascii_case(&needle) || u.display_name().eq_ignore_ascii_case(&needle) {
                return Some(u.id);
            }
        }
    }
    if let Some(gid) = guild {
        // Exact match on username, global name, or server nick first.
        for ((g, uid), info) in &store.members {
            if *g != gid {
                continue;
            }
            if info.nick.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(&needle)) {
                return Some(*uid);
            }
            if let Some(u) = store.users.get(uid) {
                if u.username.eq_ignore_ascii_case(&needle) || u.display_name().eq_ignore_ascii_case(&needle) {
                    return Some(*uid);
                }
            }
        }
    }
    // Fall back to any known user (exact, then prefix).
    store
        .users
        .values()
        .find(|u| u.username.eq_ignore_ascii_case(&needle) || u.display_name().eq_ignore_ascii_case(&needle))
        .or_else(|| {
            store
                .users
                .values()
                .find(|u| u.username.to_ascii_lowercase().starts_with(&needle) || u.display_name().to_ascii_lowercase().starts_with(&needle))
        })
        .map(|u| u.id)
}

fn resolve_channel(val: &str, guild: Option<Id>, store: &Store) -> Option<Id> {
    let gid = guild?;
    let trimmed = val.trim().trim_start_matches('#');
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(n) = trimmed.parse::<u64>() {
        return Some(Id(n));
    }
    let needle = trimmed.to_ascii_lowercase();
    store
        .channels
        .values()
        .find(|c| c.guild_id == Some(gid) && c.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(&needle)))
        .or_else(|| {
            store
                .channels
                .values()
                .find(|c| c.guild_id == Some(gid) && c.name.as_deref().is_some_and(|n| n.to_ascii_lowercase().starts_with(&needle)))
        })
        .map(|c| c.id)
}

/// Parse Discord-style search input (`from:user has:image before:2025-01-01 hello`)
/// into API `SearchParams`.
pub fn parse_query(raw: &str, guild: Option<Id>, channel: Id, store: &Store, picked: &HashMap<String, Id>) -> SearchParams {
    let mut params = SearchParams::default();
    let mut content_parts = Vec::new();
    for tok in tokenize(raw) {
        if let Some((k, v)) = tok.split_once(':') {
            let key = k.to_ascii_lowercase();
            match key.as_str() {
                "from" => {
                    if let Some(id) = resolve_user(v, guild, channel, store, picked) {
                        if !params.author_id.contains(&id) {
                            params.author_id.push(id);
                        }
                        continue;
                    }
                }
                "mentions" => {
                    if let Some(id) = resolve_user(v, guild, channel, store, picked) {
                        if !params.mentions.contains(&id) {
                            params.mentions.push(id);
                        }
                        continue;
                    }
                }
                "in" if guild.is_some() => {
                    if let Some(id) = resolve_channel(v, guild, store) {
                        if !params.channel_id.contains(&id) {
                            params.channel_id.push(id);
                        }
                        continue;
                    }
                }
                "has" => {
                    let low = v.trim().to_ascii_lowercase();
                    let norm = match low.as_str() {
                        "url" | "links" => "link",
                        "embeds" => "embed",
                        "attachment" | "attachments" | "files" => "file",
                        "videos" => "video",
                        "images" | "img" | "photo" => "image",
                        "audio" | "sounds" | "voice" => "sound",
                        "stickers" => "sticker",
                        "polls" => "poll",
                        other => other,
                    };
                    if HAS_OPTIONS.iter().any(|(opt, _)| *opt == norm) {
                        if !params.has.iter().any(|h| h == norm) {
                            params.has.push(norm.to_string());
                        }
                        continue;
                    }
                }
                "author_type" => {
                    let norm = v.trim().to_ascii_lowercase();
                    if AUTHOR_TYPES.iter().any(|(opt, _)| *opt == norm) {
                        if !params.author_type.contains(&norm) {
                            params.author_type.push(norm);
                        }
                        continue;
                    }
                }
                "pinned" => match v.trim().to_ascii_lowercase().as_str() {
                    "true" | "yes" | "1" => {
                        params.pinned = Some(true);
                        continue;
                    }
                    "false" | "no" | "0" => {
                        params.pinned = Some(false);
                        continue;
                    }
                    _ => {}
                },
                "before" => {
                    if let Some((start_ms, _)) = parse_date_bounds(v) {
                        params.max_id = Some(Id::from_timestamp_ms(start_ms));
                        continue;
                    }
                }
                "after" => {
                    if let Some((_, end_ms)) = parse_date_bounds(v) {
                        params.min_id = Some(Id::from_timestamp_ms(end_ms));
                        continue;
                    }
                }
                "during" => {
                    if let Some((start_ms, end_ms)) = parse_date_bounds(v) {
                        params.min_id = Some(Id::from_timestamp_ms(start_ms));
                        params.max_id = Some(Id::from_timestamp_ms(end_ms));
                        continue;
                    }
                }
                _ => {}
            }
        }
        content_parts.push(tok);
    }
    params.content = content_parts.join(" ");
    params
}

/// If the user is currently typing a `key:value` filter at the end of `input`,
/// returns `(key, value_so_far, byte_start_of_token)`.
fn active_filter(input: &str) -> Option<(&'static str, &str, usize)> {
    if input.is_empty() || input.ends_with(char::is_whitespace) {
        return None;
    }
    // Find start of last token (don't split inside an open quote).
    let mut start = 0usize;
    let mut in_quotes = false;
    for (i, ch) in input.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => start = i + c.len_utf8(),
            _ => {}
        }
    }
    let tail = &input[start..];
    let (k, v) = tail.split_once(':')?;
    let key = FILTER_KEYS.iter().copied().find(|&fk| fk.eq_ignore_ascii_case(k))?;
    Some((key, v.trim_start_matches('"'), start))
}

/// Candidate users for `from:` / `mentions:` autocomplete in the current channel/server.
fn user_suggestions(store: &Store, guild: Option<Id>, channel: Id, partial: &str) -> Vec<(User, Option<String>)> {
    let needle = partial.trim().trim_start_matches('@').to_ascii_lowercase();
    let mut seen = HashSet::new();
    let mut candidates: Vec<(User, Option<String>)> = Vec::new();
    let mut push = |u: &User, nick: Option<String>| {
        if !seen.insert(u.id) {
            return;
        }
        let matches = needle.is_empty()
            || u.username.to_ascii_lowercase().contains(&needle)
            || u.display_name().to_ascii_lowercase().contains(&needle)
            || nick.as_deref().is_some_and(|n| n.to_ascii_lowercase().contains(&needle));
        if matches {
            candidates.push((u.clone(), nick));
        }
    };

    if let Some(me) = &store.me {
        let nick = guild.and_then(|g| store.members.get(&(g, me.id)).and_then(|m| m.nick.clone()));
        push(me, nick);
    }
    if let Some(c) = store.channels.get(&channel) {
        for u in &c.recipients {
            push(u, None);
        }
    }
    if let Some(cm) = store.messages.get(&channel) {
        for m in cm.list.iter().rev() {
            let nick = guild.and_then(|g| store.members.get(&(g, m.author.id)).and_then(|info| info.nick.clone()));
            push(&m.author, nick);
        }
    }
    if let Some(gid) = guild {
        for ((g, uid), info) in &store.members {
            if *g == gid {
                if let Some(u) = store.users.get(uid) {
                    push(u, info.nick.clone());
                }
            }
        }
    }
    candidates.truncate(8);
    candidates
}

fn channel_suggestions(store: &Store, guild: Id, partial: &str) -> Vec<(Id, String)> {
    let needle = partial.trim().trim_start_matches('#').to_ascii_lowercase();
    let mut out: Vec<(Id, String)> = store
        .channels
        .values()
        .filter(|c| {
            c.guild_id == Some(guild)
                && (channel_kind::is_text(c.kind) || channel_kind::is_voice(c.kind))
                && store.can_view(c)
        })
        .filter_map(|c| {
            let name = c.name.as_deref()?;
            if needle.is_empty() || name.to_ascii_lowercase().contains(&needle) {
                Some((c.id, name.to_string()))
            } else {
                None
            }
        })
        .collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out.truncate(8);
    out
}

fn date_suggestions(partial: &str) -> Vec<(String, String)> {
    let today = Local::now().date_naive();
    let yesterday = today - Duration::days(1);
    let week = today - Duration::days(7);
    let month = today - Duration::days(30);
    let all = vec![
        (today.format("%Y-%m-%d").to_string(), "Today".to_string()),
        (yesterday.format("%Y-%m-%d").to_string(), "Yesterday".to_string()),
        (week.format("%Y-%m-%d").to_string(), "7 days ago".to_string()),
        (month.format("%Y-%m-%d").to_string(), "30 days ago".to_string()),
        (format!("{}-{:02}", today.year(), today.month()), "This month".to_string()),
        (format!("{}", today.year()), "This year".to_string()),
    ];
    let needle = partial.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return all;
    }
    all.into_iter()
        .filter(|(val, desc)| val.starts_with(&needle) || desc.to_ascii_lowercase().contains(&needle))
        .collect()
}

fn set_cursor_end(ctx: &egui::Context, id: egui::Id, text: &str) {
    if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
        let end = egui::text::CCursor::new(text.chars().count());
        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
        state.store(ctx, id);
    }
}

impl RustCord {
    /// Header search input with Discord's Search Options / Filter dropdown.
    /// Returns `true` when the user presses Enter to run a search.
    pub(super) fn search_box(&mut self, ui: &mut Ui, channel: &Channel, ch: Id, place: &str) -> bool {
        let t = self.theme.clone();
        let input_id = egui::Id::new("header_search_input");
        let open_id = egui::Id::new("header_search_open");
        let pop_rect_id = egui::Id::new("header_search_pop_rect");
        let query_req_id = egui::Id::new("header_search_member_req");

        let was_open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
        let box_w = if was_open || !self.search_input.is_empty() { 268.0 } else { 244.0 };
        let (sr, _) = ui.allocate_exact_size(vec2(box_w, 32.0), Sense::hover());
        ui.painter().rect_filled(sr, 8.0, t.bg_tertiary.gamma_multiply(0.55));
        let stroke_col = if was_open { t.accent } else { crate::style::rgba(145, 145, 150, 51) };
        ui.painter().rect_stroke(sr, 8.0, Stroke::new(1.0_f32, stroke_col));

        let icon_r = Rect::from_min_size(pos2(sr.right() - 25.0, sr.top() + 4.0), vec2(24.0, 24.0));
        if self.search_input.is_empty() {
            ui.painter().text(icon_r.center(), Align2::CENTER_CENTER, icon::SEARCH, icon_font(14.0), t.interactive_normal);
        } else {
            let clear = ui.interact(icon_r, egui::Id::new("header_search_clear"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().text(
                icon_r.center(),
                Align2::CENTER_CENTER,
                icon::CLOSE,
                icon_font(11.0),
                if clear.hovered() { t.header_primary } else { t.interactive_normal },
            );
            if clear.on_hover_text("Clear search").clicked() {
                self.search_input.clear();
                self.search = None;
            }
        }

        let text_r = Rect::from_min_max(pos2(sr.left() + 7.0, sr.top() + 1.0), pos2(icon_r.left() - 2.0, sr.bottom() - 1.0));
        let hint_color = Color32::from_rgb(166, 166, 174);
        let mut hint = format!("Search {place}");
        let fits = |s: &str| ui.painter().layout_no_wrap(s.to_string(), medium(14.0), hint_color).size().x <= text_r.width() - 2.0;
        if !fits(&hint) {
            while hint.chars().count() > 8 && !fits(&format!("{hint}…")) {
                hint.pop();
            }
            hint = format!("{}…", hint.trim_end());
        }

        let search = ui.put(
            text_r,
            TextEdit::singleline(&mut self.search_input)
                .id(input_id)
                .frame(false)
                .font(medium(14.0))
                .hint_text(RichText::new(hint).font(medium(14.0)).color(hint_color))
                .desired_width(text_r.width())
                .vertical_align(Align::Center)
                .margin(vec2(0.0, 0.0)),
        );

        let pressed_enter = (search.lost_focus() || search.has_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
        let pressed_esc = ui.input(|i| i.key_pressed(Key::Escape));

        if pressed_enter && !self.search_input.trim().is_empty() {
            ui.data_mut(|d| d.insert_temp(open_id, false));
            return true;
        }
        if pressed_esc && was_open {
            ui.data_mut(|d| d.insert_temp(open_id, false));
            ui.memory_mut(|m| m.surrender_focus(input_id));
            return false;
        }

        let last_pop: Option<Rect> = ui.data(|d| d.get_temp(pop_rect_id));
        let mut is_open = if search.has_focus() {
            true
        } else if was_open {
            // Stay open across hover/press/release inside the popup; close on any press outside.
            let pressed_outside = ui.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !sr.contains(p) && last_pop.is_none_or(|r| !r.contains(p)))
            });
            !pressed_outside
        } else {
            false
        };

        let mut insert_text: Option<(usize, String)> = None;
        let mut remember_user: Option<(String, Id)> = None;

        if is_open {
            let pop_w = 320.0;
            let pop_pos = pos2((sr.right() - pop_w).max(8.0), sr.bottom() + 6.0);
            let active = active_filter(&self.search_input).map(|(k, v, s)| (k, v.to_string(), s));

            // Ask gateway for matching guild members when typing `from:` / `mentions:` with >= 2 chars.
            if let (Some(gid), Some((key, partial, _))) = (channel.guild_id, active.as_ref()) {
                if matches!(*key, "from" | "mentions") {
                    let q = partial.trim().trim_start_matches('@');
                    if q.len() >= 2 {
                        let last_req: Option<(Id, String)> = ui.data(|d| d.get_temp(query_req_id));
                        if last_req.as_ref().is_none_or(|(g, s)| *g != gid || s != q) {
                            ui.data_mut(|d| d.insert_temp(query_req_id, (gid, q.to_string())));
                            self.backend.send(crate::backend::Command::SearchMembers { guild: gid, query: q.to_string() });
                        }
                    }
                }
            }

            let area = egui::Area::new(egui::Id::new("search_options_popup"))
                .order(Order::Foreground)
                .fixed_pos(pop_pos)
                .show(ui.ctx(), |ui| {
                    Frame::none()
                        .fill(t.bg_floating)
                        .rounding(Rounding::same(8.0))
                        .stroke(Stroke::new(1.0_f32, t.border_subtle))
                        .shadow(egui::epaint::Shadow { offset: vec2(0.0, 6.0), blur: 16.0, spread: 0.0, color: Color32::from_black_alpha(110) })
                        .inner_margin(Margin::symmetric(10.0, 10.0))
                        .show(ui, |ui| {
                            ui.set_width(pop_w - 20.0);
                            ui.spacing_mut().item_spacing.y = 2.0;

                            let option_row = |ui: &mut Ui, left: &str, right: &str| -> bool {
                                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                                if resp.hovered() {
                                    ui.painter().rect_filled(r, 4.0, t.bg_hover);
                                }
                                let g_left = ui.painter().layout_no_wrap(left.to_string(), medium(13.5), t.header_primary);
                                let lx = r.left() + 8.0;
                                let lw = g_left.size().x;
                                ui.painter().galley(pos2(lx, r.center().y - g_left.size().y / 2.0), g_left, t.header_primary);
                                ui.painter().text(
                                    pos2(lx + lw + 6.0, r.center().y),
                                    Align2::LEFT_CENTER,
                                    right,
                                    FontId::proportional(13.0),
                                    t.text_muted,
                                );
                                resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                            };

                            match active {
                                None => {
                                    ui.label(bold("SEARCH OPTIONS").size(11.0).color(t.text_muted));
                                    ui.add_space(4.0);
                                    let mut opts: Vec<(&str, &str)> = vec![
                                        ("from:", "user"),
                                        ("mentions:", "user"),
                                        ("has:", "link, embed or file"),
                                        ("before:", "specific date"),
                                        ("during:", "specific date"),
                                        ("after:", "specific date"),
                                        ("pinned:", "true or false"),
                                    ];
                                    if channel.guild_id.is_some() {
                                        opts.insert(3, ("in:", "channel"));
                                    }
                                    let end = self.search_input.len();
                                    let needs_space = !self.search_input.is_empty() && !self.search_input.ends_with(' ');
                                    for (k, desc) in opts {
                                        if option_row(ui, k, desc) {
                                            let prefix = if needs_space { format!(" {k}") } else { k.to_string() };
                                            insert_text = Some((end, prefix));
                                        }
                                    }
                                }
                                Some((key, partial, start)) => {
                                    let heading = match key {
                                        "from" => "FROM USER",
                                        "mentions" => "MENTIONS USER",
                                        "has" => "MESSAGE CONTAINS",
                                        "in" => "IN CHANNEL",
                                        "pinned" => "PINNED MESSAGES",
                                        "before" => "BEFORE DATE (YYYY-MM-DD)",
                                        "during" => "DURING DATE (YYYY-MM-DD)",
                                        "after" => "AFTER DATE (YYYY-MM-DD)",
                                        "author_type" => "AUTHOR TYPE",
                                        _ => "FILTER",
                                    };
                                    ui.label(bold(heading).size(11.0).color(t.text_muted));
                                    ui.add_space(4.0);

                                    match key {
                                        "from" | "mentions" => {
                                            let users = user_suggestions(&self.store, channel.guild_id, ch, &partial);
                                            if users.is_empty() {
                                                ui.label(RichText::new("Type a username or user ID").size(12.5).color(t.text_muted));
                                            }
                                            for (u, nick) in users {
                                                let display = nick.as_deref().unwrap_or_else(|| u.display_name());
                                                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                                                if resp.hovered() {
                                                    ui.painter().rect_filled(r, 4.0, t.bg_hover);
                                                }
                                                super::paint_avatar(
                                                    ui,
                                                    Rect::from_center_size(pos2(r.left() + 18.0, r.center().y), vec2(22.0, 22.0)),
                                                    u.avatar_url(32),
                                                    display,
                                                );
                                                let g_name = ui.painter().layout_no_wrap(display.to_string(), medium(13.5), t.header_primary);
                                                let nx = r.left() + 36.0;
                                                let nw = g_name.size().x;
                                                ui.painter().galley(pos2(nx, r.center().y - g_name.size().y / 2.0), g_name, t.header_primary);
                                                ui.painter().text(
                                                    pos2(nx + nw + 6.0, r.center().y),
                                                    Align2::LEFT_CENTER,
                                                    format!("@{}", u.username),
                                                    FontId::proportional(12.0),
                                                    t.text_muted,
                                                );
                                                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                                    remember_user = Some((u.username.to_ascii_lowercase(), u.id));
                                                    insert_text = Some((start, format!("{key}:@{} ", u.username)));
                                                }
                                            }
                                        }
                                        "has" => {
                                            let needle = partial.trim().to_ascii_lowercase();
                                            for (val, desc) in HAS_OPTIONS {
                                                if needle.is_empty() || val.starts_with(&needle) || desc.to_ascii_lowercase().contains(&needle) {
                                                    if option_row(ui, val, desc) {
                                                        insert_text = Some((start, format!("has:{val} ")));
                                                    }
                                                }
                                            }
                                        }
                                        "in" => {
                                            if let Some(gid) = channel.guild_id {
                                                let list = channel_suggestions(&self.store, gid, &partial);
                                                if list.is_empty() {
                                                    ui.label(RichText::new("No matching channels").size(12.5).color(t.text_muted));
                                                }
                                                for (_cid, cname) in list {
                                                    if option_row(ui, &format!("#{cname}"), "") {
                                                        insert_text = Some((start, format!("in:{cname} ")));
                                                    }
                                                }
                                            }
                                        }
                                        "pinned" => {
                                            let needle = partial.trim().to_ascii_lowercase();
                                            for (val, desc) in [("true", "Only pinned messages"), ("false", "Exclude pinned messages")] {
                                                if needle.is_empty() || val.starts_with(&needle) {
                                                    if option_row(ui, val, desc) {
                                                        insert_text = Some((start, format!("pinned:{val} ")));
                                                    }
                                                }
                                            }
                                        }
                                        "author_type" => {
                                            let needle = partial.trim().to_ascii_lowercase();
                                            for (val, desc) in AUTHOR_TYPES {
                                                if needle.is_empty() || val.starts_with(&needle) {
                                                    if option_row(ui, val, desc) {
                                                        insert_text = Some((start, format!("author_type:{val} ")));
                                                    }
                                                }
                                            }
                                        }
                                        "before" | "during" | "after" => {
                                            for (val, desc) in date_suggestions(&partial) {
                                                if option_row(ui, &val, &desc) {
                                                    insert_text = Some((start, format!("{key}:{val} ")));
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        });
                });

            ui.data_mut(|d| d.insert_temp(pop_rect_id, area.response.rect));
            if ui.input(|i| i.pointer.any_pressed()) {
                if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
                    if !area.response.rect.contains(p) && !sr.contains(p) {
                        is_open = false;
                    }
                }
            }
        }

        if let Some((uname, uid)) = remember_user {
            self.search_users.insert(uname, uid);
        }
        if let Some((start, replacement)) = insert_text {
            self.search_input.truncate(start);
            self.search_input.push_str(&replacement);
            ui.memory_mut(|m| m.request_focus(input_id));
            set_cursor_end(ui.ctx(), input_id, &self.search_input);
            is_open = true;
        }

        ui.data_mut(|d| d.insert_temp(open_id, is_open));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_filters_and_content() {
        let mut store = Store::default();
        store.users.insert(Id(42), User { id: Id(42), username: "alice".into(), ..Default::default() });
        store.users.insert(Id(99), User { id: Id(99), username: "bob".into(), ..Default::default() });
        store.channels.insert(Id(500), Channel { id: Id(500), guild_id: Some(Id(10)), name: Some("general".into()), ..Default::default() });
        let picked = HashMap::new();

        let p = parse_query("from:@alice mentions:bob has:image has:link in:#general pinned:true before:2025-06-01 hello world", Some(Id(10)), Id(500), &store, &picked);
        assert_eq!(p.author_id, vec![Id(42)]);
        assert_eq!(p.mentions, vec![Id(99)]);
        assert_eq!(p.channel_id, vec![Id(500)]);
        assert_eq!(p.has, vec!["image".to_string(), "link".to_string()]);
        assert_eq!(p.pinned, Some(true));
        assert!(p.max_id.is_some());
        assert_eq!(p.content, "hello world");
    }

    #[test]
    fn parses_during_and_filter_only_search() {
        let store = Store::default();
        let picked = HashMap::new();
        let p = parse_query("during:2025-03-15 has:file", None, Id(1), &store, &picked);
        assert!(!p.is_empty());
        assert_eq!(p.content, "");
        assert_eq!(p.has, vec!["file".to_string()]);
        assert!(p.min_id.is_some() && p.max_id.is_some());
        assert!(p.max_id.unwrap() > p.min_id.unwrap());
    }

    #[test]
    fn active_filter_detects_trailing_token() {
        assert_eq!(active_filter("from:ali"), Some(("from", "ali", 0)));
        assert_eq!(active_filter("hello has:im"), Some(("has", "im", 6)));
        assert_eq!(active_filter("from:alice "), None);
        assert_eq!(active_filter("plain text"), None);
    }
}
