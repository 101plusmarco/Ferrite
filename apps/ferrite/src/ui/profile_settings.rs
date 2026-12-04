//! Edit Profile settings page (`Main Profile` + `Per-server Profiles`)
//! with a live interactive profile card preview.

use super::{paint_avatar, paint_status_dot, profile_theme};
use crate::app::RustCord;
use crate::style::{bold, icon, icon_font, medium, overlay, Theme};
use discord::model::{Id, UserProfile};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Button, Color32, ComboBox, CursorIcon, Frame, Layout, Margin, Rect, RichText, Rounding, Sense, Stroke, TextEdit, Ui,
};
use serde_json::{json, Value};

const BRAND: Color32 = Color32::from_rgb(0x58, 0x65, 0xf2);

const ACCENT_PRESETS: &[u32] = &[
    0x5865F2, // blurple
    0x23A55A, // green
    0xF0B232, // gold
    0xEB459E, // fuchsia
    0xDA373C, // red
    0x1ABC9C, // teal
    0x9B59B6, // purple
    0x1E1F22, // charcoal
];

const THEME_PRESETS: &[(&str, Option<(u32, u32)>)] = &[
    ("Default", None),
    ("Twilight", Some((0x2B2D6E, 0x6C4DF6))),
    ("Forest", Some((0x133827, 0x2EA063))),
    ("Sunset", Some((0x5E2438, 0xE67E45))),
    ("Midnight", Some((0x111521, 0x2A395B))),
];

#[derive(Clone, PartialEq)]
struct ProfileDraft {
    /// Snapshot key so async profile load populates fields once without clobbering edits.
    key: (Id, Option<Id>, bool),
    /// Main: global_name; Per-server: server nickname.
    name: String,
    pronouns: String,
    bio: String,
    accent: Option<u32>,
    accent_hex: String,
    theme: Option<(u32, u32)>,
    theme_a_hex: String,
    theme_b_hex: String,
    /// `None` = unchanged, `Some(None)` = remove, `Some(Some((data_uri, preview_uri)))` = upload.
    pending_avatar: Option<Option<(String, String)>>,
    pending_banner: Option<Option<(String, String)>>,
}

fn rgb(c: u32) -> Color32 {
    Color32::from_rgb(((c >> 16) & 0xff) as u8, ((c >> 8) & 0xff) as u8, (c & 0xff) as u8)
}

fn fmt_hex(c: u32) -> String {
    format!("#{:06X}", c & 0xFFFFFF)
}

fn parse_hex(s: &str) -> Option<u32> {
    let hex = s.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

fn primary_btn(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        Button::new(RichText::new(label).font(medium(14.0)).color(Color32::WHITE))
            .fill(BRAND)
            .rounding(8.0)
            .min_size(vec2(0.0, 34.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

fn subtle_btn(ui: &mut Ui, t: &Theme, label: &str) -> egui::Response {
    let r = ui
        .add(
            Button::new(RichText::new(label).font(medium(14.0)).color(t.text_normal))
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE)
                .rounding(8.0)
                .min_size(vec2(0.0, 34.0)),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    if r.hovered() {
        ui.painter().rect_filled(r.rect, 8.0, overlay(0.08));
    }
    r
}

fn field_heading(ui: &mut Ui, t: &Theme, label: &str) {
    ui.label(bold(label).size(11.5).color(t.header_secondary));
    ui.add_space(6.0);
}

fn section_sep(ui: &mut Ui, t: &Theme) {
    ui.add_space(14.0);
    let y = ui.cursor().top();
    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0_f32, t.border_subtle));
    ui.add_space(16.0);
}

/// Pick an image file, register its bytes in egui for live preview, and return `(data_uri, bytes_uri)`.
fn pick_image(ctx: &egui::Context, kind: &str) -> Option<(String, String)> {
    let path = rfd::FileDialog::new().add_filter("Image", &["png", "jpg", "jpeg", "gif", "webp"]).pick_file()?;
    let bytes = std::fs::read(&path).ok()?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "image/png",
    };
    use base64::Engine;
    let data_uri = format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes));
    let seq = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let preview_uri = format!("bytes://profile-preview-{kind}-{seq}.{ext}");
    ctx.include_bytes(preview_uri.clone(), bytes);
    Some((data_uri, preview_uri))
}

impl RustCord {
    /// User Settings -> Profiles page.
    pub(super) fn profiles_tab(&mut self, ui: &mut Ui, t: &Theme) {
        super::settings::heading(ui, t, "Profiles");
        let Some(me) = self.store.me.clone() else {
            ui.spinner();
            return;
        };

        let mode_id = egui::Id::new("settings_profile_mode");
        let guild_id_key = egui::Id::new("settings_profile_guild");
        let draft_id = egui::Id::new("settings_profile_draft");

        let mut per_server: bool = ui.data(|d| d.get_temp(mode_id)).unwrap_or(false);
        let mut picked_guild: Option<Id> = ui.data(|d| d.get_temp(guild_id_key));
        if picked_guild.is_none_or(|g| !self.store.guilds.contains_key(&g)) {
            picked_guild = self.current_guild.filter(|g| self.store.guilds.contains_key(g)).or_else(|| self.store.guild_order.first().copied());
        }

        // Top tab strip: Main Profile | Per-server Profiles.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            for (is_srv, label) in [(false, "Main Profile"), (true, "Per-server Profiles")] {
                let active = per_server == is_srv;
                let g = ui.painter().layout_no_wrap(label.into(), medium(15.0), if active { t.header_primary } else { t.text_muted });
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x, 30.0), Sense::click());
                let col = if active || resp.hovered() { t.header_primary } else { t.text_muted };
                ui.painter().text(pos2(r.left(), r.top() + 10.0), Align2::LEFT_CENTER, label, medium(15.0), col);
                if active {
                    ui.painter().rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - 2.0), r.max), 1.0, BRAND);
                }
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    per_server = is_srv;
                }
            }
        });
        let tab_y = ui.cursor().top();
        ui.painter().hline(ui.max_rect().x_range(), tab_y, Stroke::new(1.0_f32, t.border_subtle));
        ui.add_space(18.0);
        ui.data_mut(|d| d.insert_temp(mode_id, per_server));

        let active_guild = if per_server { picked_guild } else { None };
        if per_server && active_guild.is_none() {
            ui.label(RichText::new("You aren't in any servers yet.").size(14.0).color(t.text_muted));
            return;
        }
        if let Some(gid) = active_guild {
            field_heading(ui, t, "CHOOSE A SERVER");
            let current_name = self.store.guilds.get(&gid).map(|gs| gs.guild.name.as_str()).unwrap_or("Select a server");
            let mut chosen = gid;
            ComboBox::from_id_salt("profile_server_picker")
                .width(ui.available_width().min(368.0))
                .selected_text(current_name)
                .show_ui(ui, |ui| {
                    for &g in &self.store.guild_order {
                        if let Some(gs) = self.store.guilds.get(&g) {
                            if ui.selectable_label(chosen == g, &gs.guild.name).clicked() {
                                chosen = g;
                            }
                        }
                    }
                });
            if chosen != gid {
                picked_guild = Some(chosen);
                ui.data_mut(|d| d.insert_temp(guild_id_key, picked_guild));
                ui.data_mut(|d| d.remove::<ProfileDraft>(draft_id));
            } else {
                ui.data_mut(|d| d.insert_temp(guild_id_key, picked_guild));
            }
            ui.add_space(16.0);
        }
        let active_guild = if per_server { picked_guild } else { None };

        self.want_profile(me.id, None);
        if let Some(gid) = active_guild {
            self.want_profile(me.id, Some(gid));
        }
        let profile = self
            .profiles
            .get(&(me.id, active_guild))
            .and_then(|r| r.as_ref().ok())
            .cloned();
        let global_profile = self.profiles.get(&(me.id, None)).and_then(|r| r.as_ref().ok()).cloned();

        let original = self.build_original_draft(&me, active_guild, profile.as_ref());
        let mut draft: ProfileDraft = match ui.data(|d| d.get_temp::<ProfileDraft>(draft_id)) {
            Some(existing) if existing.key.0 == original.key.0 && existing.key.1 == original.key.1 => {
                if !existing.key.2 && original.key.2 && existing.name == original.name && existing.pronouns.is_empty() && existing.bio.is_empty() && existing.pending_avatar.is_none() && existing.pending_banner.is_none() {
                    original.clone()
                } else {
                    existing
                }
            }
            _ => original.clone(),
        };

        let has_nitro = me.premium_type.unwrap_or(0) >= 2;
        let total_w = ui.available_width();
        let preview_w = 300.0_f32.min((total_w * 0.44).max(240.0));
        let editor_w = (total_w - preview_w - 28.0).max(240.0);
        let mut clear_tag = false;

        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(editor_w);
                let text_box = |ui: &mut Ui, label: &str, text: &mut String, hint: &str, max: usize| {
                    field_heading(ui, t, label);
                    Frame::none()
                        .fill(Color32::from_black_alpha(38))
                        .stroke(Stroke::new(1.0_f32, overlay(0.18)))
                        .rounding(8.0)
                        .inner_margin(Margin::symmetric(10.0, 8.0))
                        .show(ui, |ui| {
                            ui.add(
                                TextEdit::singleline(text)
                                    .frame(false)
                                    .hint_text(RichText::new(hint).color(t.text_muted))
                                    .desired_width(ui.available_width())
                                    .char_limit(max),
                            );
                        });
                };

                if per_server {
                    text_box(ui, "SERVER NICKNAME", &mut draft.name, me.display_name(), 32);
                } else {
                    text_box(ui, "DISPLAY NAME", &mut draft.name, &me.username, 32);
                }
                ui.add_space(16.0);
                text_box(ui, "PRONOUNS", &mut draft.pronouns, "Add your pronouns", 40);

                section_sep(ui, t);

                field_heading(ui, t, if per_server { "SERVER AVATAR" } else { "AVATAR" });
                ui.horizontal(|ui| {
                    if primary_btn(ui, if per_server { "Change Server Avatar" } else { "Change Avatar" }).clicked() {
                        if let Some(picked) = pick_image(ui.ctx(), "avatar") {
                            draft.pending_avatar = Some(Some(picked));
                        }
                    }
                    let has_avatar = match &draft.pending_avatar {
                        Some(Some(_)) => true,
                        Some(None) => false,
                        None => me.avatar.is_some(),
                    };
                    if has_avatar && subtle_btn(ui, t, if per_server { "Reset Server Avatar" } else { "Remove Avatar" }).clicked() {
                        draft.pending_avatar = Some(None);
                    }
                });

                if !per_server {
                    section_sep(ui, t);

                    field_heading(ui, t, "BANNER COLOUR");
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        let (dr, dresp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                        let def_col = crate::style::color_for(me.display_name());
                        ui.painter().rect_filled(dr, 6.0, def_col);
                        if draft.accent.is_none() {
                            ui.painter().rect_stroke(dr.expand(1.5), 7.0, Stroke::new(2.0_f32, Color32::WHITE));
                            ui.painter().text(dr.center(), Align2::CENTER_CENTER, icon::CHECK, icon_font(14.0), Color32::WHITE);
                        }
                        if dresp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Default").clicked() {
                            draft.accent = None;
                            draft.accent_hex.clear();
                        }
                        for &c in ACCENT_PRESETS {
                            let (sr, sresp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                            ui.painter().rect_filled(sr, 6.0, rgb(c));
                            if draft.accent == Some(c) {
                                ui.painter().rect_stroke(sr.expand(1.5), 7.0, Stroke::new(2.0_f32, Color32::WHITE));
                                ui.painter().text(sr.center(), Align2::CENTER_CENTER, icon::CHECK, icon_font(14.0), Color32::WHITE);
                            }
                            if sresp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(fmt_hex(c)).clicked() {
                                draft.accent = Some(c);
                                draft.accent_hex = fmt_hex(c);
                            }
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let preview_c = draft.accent.map(rgb).unwrap_or_else(|| crate::style::color_for(me.display_name()));
                        let (sw, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                        ui.painter().rect_filled(sw, 6.0, preview_c);
                        ui.painter().rect_stroke(sw, 6.0, Stroke::new(1.0_f32, overlay(0.25)));
                        Frame::none()
                            .fill(Color32::from_black_alpha(38))
                            .stroke(Stroke::new(1.0_f32, overlay(0.18)))
                            .rounding(6.0)
                            .inner_margin(Margin::symmetric(8.0, 5.0))
                            .show(ui, |ui| {
                                let r = ui.add(
                                    TextEdit::singleline(&mut draft.accent_hex)
                                        .frame(false)
                                        .hint_text(RichText::new("#5865F2").color(t.text_muted))
                                        .desired_width(88.0)
                                        .char_limit(7),
                                );
                                if r.changed() {
                                    if draft.accent_hex.trim().is_empty() {
                                        draft.accent = None;
                                    } else if let Some(parsed) = parse_hex(&draft.accent_hex) {
                                        draft.accent = Some(parsed);
                                    }
                                }
                            });
                    });

                    section_sep(ui, t);

                    field_heading(ui, t, "PROFILE BANNER");
                    ui.horizontal(|ui| {
                        if primary_btn(ui, "Change Banner").clicked() {
                            if let Some(picked) = pick_image(ui.ctx(), "banner") {
                                draft.pending_banner = Some(Some(picked));
                            }
                        }
                        let has_banner = match &draft.pending_banner {
                            Some(Some(_)) => true,
                            Some(None) => false,
                            None => profile.as_ref().and_then(|p| p.banner_url()).is_some() || me.banner.is_some(),
                        };
                        if has_banner && subtle_btn(ui, t, "Remove Banner").clicked() {
                            draft.pending_banner = Some(None);
                        }
                    });
                    if !has_nitro {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Custom banners and profile themes require Discord Nitro.").size(12.0).color(t.text_muted));
                    }

                    section_sep(ui, t);

                    field_heading(ui, t, "PROFILE THEME");
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        for (label, cols) in THEME_PRESETS {
                            let selected = draft.theme == *cols;
                            let (r, resp) = ui.allocate_exact_size(vec2(64.0, 30.0), Sense::click());
                            let fill = match cols {
                                Some((a, _)) => rgb(*a),
                                None => t.bg_secondary,
                            };
                            ui.painter().rect_filled(r, 6.0, fill);
                            if let Some((_, b)) = cols {
                                let right_half = Rect::from_min_max(pos2(r.center().x, r.top()), r.max);
                                ui.painter().rect_filled(right_half, Rounding { ne: 6.0, se: 6.0, nw: 0.0, sw: 0.0 }, rgb(*b));
                            }
                            let stroke = if selected { Stroke::new(2.0_f32, Color32::WHITE) } else { Stroke::new(1.0_f32, overlay(0.25)) };
                            ui.painter().rect_stroke(r, 6.0, stroke);
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, *label, medium(11.5), Color32::WHITE);
                            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                draft.theme = *cols;
                                if let Some((a, b)) = cols {
                                    draft.theme_a_hex = fmt_hex(*a);
                                    draft.theme_b_hex = fmt_hex(*b);
                                } else {
                                    draft.theme_a_hex.clear();
                                    draft.theme_b_hex.clear();
                                }
                            }
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let mut changed_hex = false;
                        for (lbl, hex_str, col_val) in [
                            ("Primary", &mut draft.theme_a_hex, draft.theme.map(|(a, _)| a)),
                            ("Accent", &mut draft.theme_b_hex, draft.theme.map(|(_, b)| b)),
                        ] {
                            ui.label(RichText::new(lbl).size(12.5).color(t.text_muted));
                            let (sw, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                            ui.painter().rect_filled(sw, 4.0, col_val.map(rgb).unwrap_or(t.bg_tertiary));
                            ui.painter().rect_stroke(sw, 4.0, Stroke::new(1.0_f32, overlay(0.25)));
                            Frame::none()
                                .fill(Color32::from_black_alpha(38))
                                .stroke(Stroke::new(1.0_f32, overlay(0.18)))
                                .rounding(6.0)
                                .inner_margin(Margin::symmetric(6.0, 4.0))
                                .show(ui, |ui| {
                                    if ui.add(TextEdit::singleline(hex_str).frame(false).hint_text("#000000").desired_width(68.0).char_limit(7)).changed() {
                                        changed_hex = true;
                                    }
                                });
                            ui.add_space(6.0);
                        }
                        if changed_hex {
                            match (parse_hex(&draft.theme_a_hex), parse_hex(&draft.theme_b_hex)) {
                                (Some(a), Some(b)) => draft.theme = Some((a, b)),
                                (Some(a), None) => {
                                    let b = draft.theme.map(|(_, b)| b).unwrap_or(a);
                                    draft.theme = Some((a, b));
                                }
                                (None, Some(b)) => {
                                    let a = draft.theme.map(|(a, _)| a).unwrap_or(b);
                                    draft.theme = Some((a, b));
                                }
                                (None, None) if draft.theme_a_hex.trim().is_empty() && draft.theme_b_hex.trim().is_empty() => {
                                    draft.theme = None;
                                }
                                _ => {}
                            }
                        }
                    });
                }

                section_sep(ui, t);

                field_heading(ui, t, "ABOUT ME");
                ui.label(RichText::new("You can use markdown and links if you'd like.").size(12.5).color(t.text_muted));
                ui.add_space(6.0);
                Frame::none()
                    .fill(Color32::from_black_alpha(38))
                    .stroke(Stroke::new(1.0_f32, overlay(0.18)))
                    .rounding(8.0)
                    .inner_margin(Margin::same(10.0))
                    .show(ui, |ui| {
                        let w = ui.available_width();
                        ui.add(
                            TextEdit::multiline(&mut draft.bio)
                                .frame(false)
                                .hint_text(RichText::new("Tell everyone a bit about yourself").color(t.text_muted))
                                .desired_rows(4)
                                .desired_width(w)
                                .char_limit(190),
                        );
                        let left = 190isize - draft.bio.chars().count() as isize;
                        let count_col = if left <= 0 {
                            t.danger
                        } else if left <= 20 {
                            Color32::from_rgb(0xf0, 0xb2, 0x32)
                        } else {
                            t.text_muted
                        };
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(format!("{left}")).size(11.5).color(count_col));
                        });
                    });

                if !per_server {
                    if let Some((tag, badge_url)) = me.server_tag() {
                        section_sep(ui, t);
                        field_heading(ui, t, "SERVER TAG");
                        ui.horizontal(|ui| {
                            Frame::none()
                                .fill(overlay(0.08))
                                .stroke(Stroke::new(1.0_f32, overlay(0.16)))
                                .rounding(6.0)
                                .inner_margin(Margin::symmetric(8.0, 5.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        if let Some(u) = badge_url {
                                            ui.add(egui::Image::new(u).fit_to_exact_size(vec2(14.0, 14.0)));
                                        }
                                        ui.label(bold(tag).size(13.0).color(t.header_primary));
                                    });
                                });
                            ui.add_space(6.0);
                            if subtle_btn(ui, t, "Remove Tag").clicked() {
                                clear_tag = true;
                            }
                        });
                    }
                }
            });

            ui.add_space(28.0);

            ui.vertical(|ui| {
                ui.set_width(preview_w);
                let heading_lbl = if let Some(gid) = active_guild {
                    let gname = self.store.guilds.get(&gid).map(|gs| gs.guild.name.as_str()).unwrap_or("Server");
                    format!("PREVIEW FOR {}", gname.to_uppercase())
                } else {
                    "PREVIEW".into()
                };
                field_heading(ui, t, &heading_lbl);
                self.profile_preview_card(ui, t, &me, &draft, profile.as_ref().or(global_profile.as_ref()), preview_w);
            });
        });

        if clear_tag {
            self.api(
                "us:tag-clear",
                reqwest::Method::PUT,
                "/users/@me/clan",
                Some(json!({ "identity_guild_id": Value::Null, "identity_enabled": false })),
            );
        }

        let dirty = draft.name != original.name
            || draft.pronouns != original.pronouns
            || draft.bio != original.bio
            || draft.accent != original.accent
            || draft.theme != original.theme
            || draft.pending_avatar.is_some()
            || draft.pending_banner.is_some();

        if dirty {
            ui.add_space(20.0);
            Frame::none()
                .fill(t.bg_tertiary)
                .stroke(Stroke::new(1.0_f32, t.border_subtle))
                .rounding(8.0)
                .shadow(egui::epaint::Shadow { offset: vec2(0.0, 4.0), blur: 12.0, spread: 0.0, color: Color32::from_black_alpha(90) })
                .inner_margin(Margin::symmetric(14.0, 10.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Careful, you have unsaved changes!").font(medium(14.5)).color(t.header_primary));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let save = ui
                                .add(
                                    Button::new(RichText::new("Save Changes").font(medium(14.0)).color(Color32::WHITE))
                                        .fill(Color32::from_rgb(0x24, 0x80, 0x46))
                                        .rounding(8.0)
                                        .min_size(vec2(0.0, 32.0)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if save.clicked() {
                                self.save_profile_draft(&me, active_guild, &draft, &original);
                            }
                            ui.add_space(8.0);
                            if subtle_btn(ui, t, "Reset").clicked() {
                                draft = original.clone();
                            }
                        });
                    });
                });
        }

        for tag in ["us:me-patch", "us:profile-patch", "us:member-patch", "us:tag-clear"] {
            match self.api_take(tag) {
                Some(Ok(v)) => {
                    if tag == "us:me-patch" || tag == "us:tag-clear" {
                        if let Ok(u) = serde_json::from_value::<discord::model::User>(v.clone()) {
                            if !u.username.is_empty() {
                                self.store.me = Some(u);
                            }
                        }
                    }
                    self.profiles.remove(&(me.id, None));
                    self.profile_requested.remove(&(me.id, None));
                    if let Some(gid) = active_guild {
                        self.profiles.remove(&(me.id, Some(gid)));
                        self.profile_requested.remove(&(me.id, Some(gid)));
                    }
                    self.toast("Profile saved.", false);
                    ui.data_mut(|d| d.remove::<ProfileDraft>(draft_id));
                    return;
                }
                Some(Err(e)) => self.toast(format!("Couldn't save your profile: {e}"), true),
                None => {}
            }
        }

        ui.data_mut(|d| d.insert_temp(draft_id, draft));
    }

    fn build_original_draft(&self, me: &discord::model::User, guild: Option<Id>, profile: Option<&UserProfile>) -> ProfileDraft {
        let loaded = profile.is_some();
        let name = match guild {
            Some(gid) => profile
                .and_then(|p| p.guild_member.as_ref().and_then(|m| m.nick.clone()))
                .or_else(|| self.store.members.get(&(gid, me.id)).and_then(|m| m.nick.clone()))
                .unwrap_or_default(),
            None => me.global_name.clone().unwrap_or_default(),
        };
        let pronouns = match guild {
            Some(_) => profile.and_then(|p| p.guild_member_profile.as_ref().and_then(|m| m.pronouns.clone())).unwrap_or_default(),
            None => profile.and_then(|p| p.pronouns()).unwrap_or("").to_string(),
        };
        let bio = match guild {
            Some(_) => profile.and_then(|p| p.guild_member_profile.as_ref().and_then(|m| m.bio.clone())).unwrap_or_default(),
            None => profile.and_then(|p| p.bio()).unwrap_or("").to_string(),
        };
        let accent = profile.and_then(|p| p.accent_color()).or(me.accent_color);
        let theme = profile.and_then(|p| p.theme_colors());
        ProfileDraft {
            key: (me.id, guild, loaded),
            name,
            pronouns,
            bio,
            accent,
            accent_hex: accent.map(fmt_hex).unwrap_or_default(),
            theme,
            theme_a_hex: theme.map(|(a, _)| fmt_hex(a)).unwrap_or_default(),
            theme_b_hex: theme.map(|(_, b)| fmt_hex(b)).unwrap_or_default(),
            pending_avatar: None,
            pending_banner: None,
        }
    }

    fn save_profile_draft(&mut self, me: &discord::model::User, guild: Option<Id>, draft: &ProfileDraft, original: &ProfileDraft) {
        if let Some(gid) = guild {
            let mut body = serde_json::Map::new();
            if draft.name != original.name {
                let n = draft.name.trim();
                body.insert("nick".into(), if n.is_empty() { Value::Null } else { Value::String(n.to_string()) });
            }
            if draft.bio != original.bio {
                body.insert("bio".into(), Value::String(draft.bio.clone()));
            }
            if draft.pronouns != original.pronouns {
                body.insert("pronouns".into(), Value::String(draft.pronouns.clone()));
            }
            if let Some(av) = &draft.pending_avatar {
                let val = match av {
                    Some((data_uri, _)) => Value::String(data_uri.clone()),
                    None => Value::Null,
                };
                body.insert("avatar".into(), val);
            }
            if !body.is_empty() {
                self.api("us:member-patch", reqwest::Method::PATCH, &format!("/guilds/{gid}/members/@me"), Some(Value::Object(body)));
            }
            return;
        }

        let mut me_body = serde_json::Map::new();
        if draft.name != original.name {
            let n = draft.name.trim();
            me_body.insert("global_name".into(), if n.is_empty() { Value::Null } else { Value::String(n.to_string()) });
        }
        if draft.accent != original.accent {
            me_body.insert("accent_color".into(), draft.accent.map(Value::from).unwrap_or(Value::Null));
        }
        if let Some(av) = &draft.pending_avatar {
            me_body.insert("avatar".into(), av.as_ref().map(|(d, _)| Value::String(d.clone())).unwrap_or(Value::Null));
        }
        if let Some(bn) = &draft.pending_banner {
            me_body.insert("banner".into(), bn.as_ref().map(|(d, _)| Value::String(d.clone())).unwrap_or(Value::Null));
        }
        if !me_body.is_empty() {
            self.api("us:me-patch", reqwest::Method::PATCH, "/users/@me", Some(Value::Object(me_body)));
        }

        let mut prof_body = serde_json::Map::new();
        if draft.pronouns != original.pronouns {
            prof_body.insert("pronouns".into(), Value::String(draft.pronouns.clone()));
        }
        if draft.bio != original.bio {
            prof_body.insert("bio".into(), Value::String(draft.bio.clone()));
        }
        if draft.accent != original.accent {
            prof_body.insert("accent_color".into(), draft.accent.map(Value::from).unwrap_or(Value::Null));
        }
        if draft.theme != original.theme {
            let val = match draft.theme {
                Some((a, b)) => json!([a, b]),
                None => Value::Null,
            };
            prof_body.insert("theme_colors".into(), val);
        }
        if !prof_body.is_empty() {
            self.api("us:profile-patch", reqwest::Method::PATCH, "/users/@me/profile", Some(Value::Object(prof_body)));
        }
        self.profiles.remove(&(me.id, None));
        self.profile_requested.remove(&(me.id, None));
    }

    fn profile_preview_card(&self, ui: &mut Ui, t: &Theme, me: &discord::model::User, draft: &ProfileDraft, profile: Option<&UserProfile>, width: f32) {
        let theme_grad = draft.theme.map(|(primary, secondary)| {
            let dark = profile_theme::is_dark(primary);
            let over = if dark { Color32::BLACK } else { Color32::WHITE };
            let top = rgb(primary).lerp_to_gamma(over, 0.6);
            let bottom = rgb(secondary).lerp_to_gamma(over, 0.6);
            let fg = if dark { Color32::from_rgb(0xf2, 0xf3, 0xf5) } else { Color32::from_rgb(0x06, 0x06, 0x07) };
            let muted = if dark { Color32::from_rgb(0xb5, 0xba, 0xc1) } else { Color32::from_rgb(0x4e, 0x50, 0x58) };
            (rgb(primary), rgb(secondary), top, bottom, fg, muted, profile_theme::button_color(primary))
        });
        let (cutout_bg, card_fg, card_muted, btn_bg) = match theme_grad {
            Some((_, _, top, _, fg, muted, btn)) => (top, fg, muted, btn),
            None => (t.bg_floating, t.header_primary, t.text_muted, BRAND),
        };
        let border_px = if theme_grad.is_some() { 2.0 } else { 0.0 };
        let inner_w = width - border_px * 2.0;

        let bg_slot = ui.painter().add(egui::Shape::Noop);
        let resp = Frame::none()
            .fill(Color32::TRANSPARENT)
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::same(border_px))
            .show(ui, |ui| {
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing.y = 0.0;

                let (banner_rect, _) = ui.allocate_exact_size(vec2(inner_w, 105.0), Sense::hover());
                let banner_r = (8.0 - border_px).max(0.0);
                let banner_round = Rounding { nw: banner_r, ne: banner_r, sw: 0.0, se: 0.0 };
                let banner_fill = draft
                    .theme
                    .map(|(a, _)| a)
                    .or(draft.accent)
                    .map(rgb)
                    .unwrap_or_else(|| crate::style::color_for(me.display_name()));
                ui.painter().rect_filled(banner_rect, banner_round, banner_fill);

                let banner_img = match &draft.pending_banner {
                    Some(Some((_, preview_uri))) => Some(preview_uri.clone()),
                    Some(None) => None,
                    None => profile.and_then(|p| p.banner_url()),
                };
                if let Some(url) = banner_img {
                    egui::Image::new(url).rounding(banner_round).paint_at(ui, banner_rect);
                }

                let av_center = pos2(banner_rect.left() + 56.0, banner_rect.bottom());
                let av_rect = Rect::from_center_size(av_center, vec2(80.0, 80.0));
                ui.painter().circle_filled(av_center, 46.0, cutout_bg);

                let av_url = match &draft.pending_avatar {
                    Some(Some((_, preview_uri))) => Some(preview_uri.clone()),
                    Some(None) => Some(format!("https://cdn.discordapp.com/embed/avatars/{}.png", (me.id.0 >> 22) % 6)),
                    None => Some(me.avatar_or_default(160)),
                };
                paint_avatar(ui, av_rect, av_url, me.display_name());
                if let Some(deco) = me.decoration_url() {
                    egui::Image::new(deco).paint_at(ui, av_rect.expand(8.0));
                }
                let status = self.store.dot_status(me.id);
                paint_status_dot(ui, av_rect.right_bottom() - vec2(11.0, 11.0), 8.5, status, cutout_bg);

                let badges = profile.map(|p| p.badges.as_slice()).unwrap_or(&[]);
                if !badges.is_empty() {
                    let count = badges.len().min(6);
                    let pill_w = count as f32 * 22.0 + 10.0;
                    let pill = Rect::from_min_size(pos2(banner_rect.right() - 16.0 - pill_w, banner_rect.bottom() + 10.0), vec2(pill_w, 26.0));
                    ui.painter().rect_filled(pill, 6.0, Color32::from_black_alpha(64));
                    for (i, b) in badges.iter().take(6).enumerate() {
                        let r = Rect::from_center_size(pos2(pill.left() + 16.0 + i as f32 * 22.0, pill.center().y), vec2(18.0, 18.0));
                        egui::Image::new(b.icon_url()).paint_at(ui, r);
                    }
                }

                Frame::none().inner_margin(Margin { left: 16.0, right: 16.0, top: 52.0, bottom: 16.0 }).show(ui, |ui| {
                    ui.set_width(inner_w - 32.0);
                    let shown_name = if draft.name.trim().is_empty() {
                        if draft.key.1.is_some() { me.display_name().to_string() } else { me.username.clone() }
                    } else {
                        draft.name.clone()
                    };
                    ui.label(bold(shown_name).size(20.0).color(card_fg));
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        ui.label(RichText::new(&me.username).size(13.5).color(card_muted));
                        if !draft.pronouns.trim().is_empty() {
                            ui.label(RichText::new("•").size(13.5).color(card_muted));
                            ui.label(RichText::new(draft.pronouns.trim()).size(13.5).color(card_muted));
                        }
                        if let Some((tag, badge_url)) = me.server_tag() {
                            Frame::none()
                                .fill(overlay(0.12))
                                .rounding(4.0)
                                .inner_margin(Margin::symmetric(5.0, 2.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 3.0;
                                        if let Some(u) = badge_url {
                                            ui.add(egui::Image::new(u).fit_to_exact_size(vec2(12.0, 12.0)));
                                        }
                                        ui.label(bold(tag).size(11.0).color(card_fg));
                                    });
                                });
                        }
                    });

                    if let Some(cs) = self
                        .store
                        .presences
                        .get(&me.id)
                        .and_then(|p| p.activities.iter().find(|a| a.kind == 4))
                        .and_then(|a| a.state.as_deref())
                    {
                        if !cs.is_empty() {
                            ui.add_space(8.0);
                            ui.label(RichText::new(cs).size(13.0).color(card_fg));
                        }
                    }

                    if !draft.bio.trim().is_empty() {
                        ui.add_space(10.0);
                        let y = ui.cursor().top();
                        ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0_f32, overlay(0.14)));
                        ui.add_space(10.0);
                        ui.label(bold("ABOUT ME").size(11.0).color(card_muted));
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(RichText::new(&draft.bio).size(13.5).color(card_fg)).wrap());
                    }

                    ui.add_space(14.0);
                    ui.add(
                        Button::new(RichText::new("Example Button").font(medium(13.5)).color(Color32::WHITE))
                            .fill(btn_bg)
                            .rounding(8.0)
                            .min_size(vec2(ui.available_width(), 34.0)),
                    );
                });
            });

        let card_rect = resp.response.rect;
        let shadow = egui::epaint::Shadow { offset: vec2(0.0, 6.0), blur: 16.0, spread: 0.0, color: Color32::from_black_alpha(100) };
        let mut bg_shapes = vec![egui::Shape::from(shadow.as_shape(card_rect, Rounding::same(8.0)))];
        if let Some((primary, secondary, top, bottom, _, _, _)) = theme_grad {
            preview_gradient_rrect(&mut bg_shapes, card_rect, Rounding::same(8.0), 105.0, primary, secondary);
            preview_gradient_rrect(&mut bg_shapes, card_rect.shrink(border_px), Rounding::same(6.0), 105.0, top, bottom);
        } else {
            bg_shapes.push(egui::Shape::rect_filled(card_rect, Rounding::same(8.0), t.bg_floating));
            bg_shapes.push(egui::Shape::rect_stroke(card_rect, Rounding::same(8.0), Stroke::new(1.0_f32, t.border_subtle)));
        }
        ui.painter().set(bg_slot, egui::Shape::Vec(bg_shapes));
    }
}

fn preview_gradient_rrect(out: &mut Vec<egui::Shape>, rect: Rect, rounding: Rounding, solid: f32, top: Color32, bottom: Color32) {
    out.push(egui::Shape::rect_filled(rect, rounding, top));
    let r = rounding.sw.max(rounding.se);
    let foot = Rect::from_min_max(pos2(rect.left(), rect.bottom() - (2.0 * r).max(1.0)), rect.max);
    out.push(egui::Shape::rect_filled(foot, Rounding { nw: 0.0, ne: 0.0, ..rounding }, bottom));
    let start = (rect.top() + solid).min(rect.bottom() - r);
    let mut mesh = egui::Mesh::default();
    for (y, c) in [(start, top), (rect.bottom() - r, bottom)] {
        mesh.colored_vertex(pos2(rect.left(), y), c);
        mesh.colored_vertex(pos2(rect.right(), y), c);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    out.push(egui::Shape::mesh(mesh));
}
