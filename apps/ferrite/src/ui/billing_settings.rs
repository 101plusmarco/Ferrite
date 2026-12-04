//! Billing settings tabs: Server Boosts, Subscriptions, Gift Inventory, and Billing.
//! Manages Boost slots, subscriptions, payment sources, gift codes, and receipts
//! directly through Discord's billing API.

use super::settings::{
    danger_outline_button, danger_solid_button, long_date, money, note, plan_name, primary_button,
    secondary_button, section, status_pill, subheading,
};
use crate::app::{RustCord, SettingsTab};
use crate::style::{bold, medium, overlay, Theme};
use discord::model::Id;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CursorIcon, Frame, Grid, Key, Layout, Margin,
    RichText, Rounding, Sense, Stroke, TextEdit, Ui,
};
use serde_json::{json, Value};

const BOOST_PINK: Color32 = Color32::from_rgb(0xf4, 0x7f, 0xff);
const NITRO_BLURPLE: Color32 = Color32::from_rgb(0x58, 0x65, 0xf2);
const GREEN: Color32 = Color32::from_rgb(0x23, 0xa5, 0x5a);
const AMBER: Color32 = Color32::from_rgb(0xf0, 0xb2, 0x32);

/// Known Nitro plans that can be switched between in-client.
const SWITCHABLE_PLANS: &[(&str, &str, &str)] = &[
    ("511651880837840896", "Nitro Monthly", "Full Nitro perks, 2 Server Boosts, billed monthly"),
    ("511651885459963904", "Nitro Yearly", "Full Nitro perks, 2 Server Boosts, billed yearly"),
    ("978380692553465866", "Nitro Basic Monthly", "Custom emoji, 50 MB uploads, billed monthly"),
    ("1024422698568122368", "Nitro Basic Yearly", "Custom emoji, 50 MB uploads, billed yearly"),
];

fn card_frame(t: &Theme) -> Frame {
    Frame::none()
        .fill(overlay(0.04))
        .stroke(Stroke::new(1.0_f32, t.border_subtle))
        .rounding(8.0)
        .inner_margin(Margin::symmetric(16.0, 14.0))
}

fn format_payment_source(src: &Value) -> (String, String) {
    let kind = src["type"].as_u64().unwrap_or(0);
    match kind {
        1 => {
            let brand = src["brand"].as_str().unwrap_or("Card");
            let brand_fmt = match brand.to_ascii_lowercase().as_str() {
                "visa" => "Visa",
                "mastercard" => "Mastercard",
                "amex" => "American Express",
                "discover" => "Discover",
                "jcb" => "JCB",
                "diners" => "Diners Club",
                "unionpay" => "UnionPay",
                _ => brand,
            };
            let last4 = src["last_4"].as_str().unwrap_or("••••");
            let title = format!("{brand_fmt} •••• {last4}");
            let exp_m = src["expires_month"].as_u64();
            let exp_y = src["expires_year"].as_u64();
            let sub = match (exp_m, exp_y) {
                (Some(m), Some(y)) => format!("Expires {m:02}/{y}"),
                _ => "Credit / Debit Card".into(),
            };
            (title, sub)
        }
        2 => {
            let email = src["email"].as_str().unwrap_or("Linked account");
            ("PayPal".into(), email.to_string())
        }
        3 => ("GiroPay".into(), "Bank transfer".into()),
        4 => ("Paysafecard".into(), "Prepaid voucher".into()),
        5 => ("GCash".into(), "Digital wallet".into()),
        6 => ("GrabPay".into(), "Digital wallet".into()),
        7 => ("MoMo".into(), "Digital wallet".into()),
        8 => ("Venmo".into(), src["username"].as_str().unwrap_or("Linked account").to_string()),
        9 => ("GoPay".into(), "Digital wallet".into()),
        10 => ("KakaoPay".into(), "Digital wallet".into()),
        11 => ("Bancontact".into(), "Bank card".into()),
        12 => ("EPS".into(), "Bank transfer".into()),
        13 => ("iDEAL".into(), "Bank transfer".into()),
        14 => ("Cash App Pay".into(), src["username"].as_str().unwrap_or("Linked account").to_string()),
        15 => ("Apple Pay".into(), "Apple account".into()),
        16 => ("Google Pay".into(), "Google account".into()),
        17 => ("SEPA Direct Debit".into(), "Bank account".into()),
        _ => ("Payment Method".into(), String::new()),
    }
}

fn compact_btn(ui: &mut Ui, t: &Theme, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).font(medium(13.0)).color(t.header_primary))
            .fill(overlay(0.12))
            .rounding(6.0)
            .min_size(vec2(0.0, 30.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

fn compact_primary_btn(ui: &mut Ui, label: &str, fill: Color32) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).font(medium(13.0)).color(Color32::WHITE))
            .fill(fill)
            .rounding(6.0)
            .min_size(vec2(0.0, 30.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

impl RustCord {
    fn billing_list(&mut self, ui: &mut Ui, t: &Theme, tag: &str, path: &str) -> Option<Vec<Value>> {
        if self.demo {
            return Some(Vec::new());
        }
        self.api_get_once(tag, path);
        match self.api_results.get(tag) {
            Some(Ok(Value::Array(a))) => Some(a.clone()),
            Some(Ok(_)) => Some(Vec::new()),
            Some(Err(e)) => {
                let err = e.clone();
                let mut retry = false;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Couldn't load this: {err}")).color(t.danger));
                    retry = compact_btn(ui, t, "Try again").clicked();
                });
                if retry {
                    self.api(tag, reqwest::Method::GET, path, None);
                }
                None
            }
            None => {
                ui.spinner();
                None
            }
        }
    }

    fn sorted_guilds_for_picker(&self) -> Vec<(Id, String, u8)> {
        let mut out: Vec<(Id, String, u8)> = self
            .store
            .guilds
            .iter()
            .map(|(id, gs)| (*id, gs.guild.name.clone(), gs.guild.premium_tier.unwrap_or(0)))
            .collect();
        out.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        out
    }

    // ---- Server Boosts ------------------------------------------------------

    pub(super) fn boost_tab(&mut self, ui: &mut Ui, t: &Theme) {
        let pending_transfer_id = egui::Id::new("boost_pending_transfer");
        let active_picker_id = egui::Id::new("boost_picker_slot");
        let chosen_guild_id = egui::Id::new("boost_picker_guild");
        let confirm_id = egui::Id::new("boost_confirm_action");

        // Handle completed boost mutations.
        match self.api_take("us:boost-apply") {
            Some(Ok(_)) => {
                self.toast("Server Boost applied!", false);
                ui.data_mut(|d| {
                    d.remove::<String>(active_picker_id);
                    d.remove::<(String, Id)>(pending_transfer_id);
                });
                self.api("us:boost-slots", reqwest::Method::GET, "/users/@me/guilds/premium/subscription-slots", None);
            }
            Some(Err(e)) => self.toast(format!("Couldn't apply Boost: {e}"), true),
            None => {}
        }
        match self.api_take("us:boost-transfer-del") {
            Some(Ok(_)) => {
                if let Some((slot_id, target_gid)) = ui.data(|d| d.get_temp::<(String, Id)>(pending_transfer_id)) {
                    self.api(
                        "us:boost-apply",
                        reqwest::Method::PUT,
                        format!("/guilds/{target_gid}/premium/subscriptions"),
                        Some(json!({ "user_premium_guild_subscription_slot_ids": [slot_id] })),
                    );
                } else {
                    self.api("us:boost-slots", reqwest::Method::GET, "/users/@me/guilds/premium/subscription-slots", None);
                }
            }
            Some(Err(e)) => {
                ui.data_mut(|d| d.remove::<(String, Id)>(pending_transfer_id));
                self.toast(format!("Couldn't move Boost: {e}"), true);
            }
            None => {}
        }
        match self.api_take("us:boost-remove") {
            Some(Ok(_)) => {
                self.toast("Boost removed from server.", false);
                ui.data_mut(|d| d.remove::<(String, String)>(confirm_id));
                self.api("us:boost-slots", reqwest::Method::GET, "/users/@me/guilds/premium/subscription-slots", None);
            }
            Some(Err(e)) => self.toast(format!("Couldn't remove Boost: {e}"), true),
            None => {}
        }
        match self.api_take("us:boost-slot-cancel") {
            Some(Ok(_)) => {
                self.toast("Boost slot updated.", false);
                ui.data_mut(|d| d.remove::<(String, String)>(confirm_id));
                self.api("us:boost-slots", reqwest::Method::GET, "/users/@me/guilds/premium/subscription-slots", None);
            }
            Some(Err(e)) => self.toast(format!("Couldn't update Boost slot: {e}"), true),
            None => {}
        }

        section(ui, t, 0, "Server Boost");
        ui.horizontal(|ui| {
            ui.label(RichText::new("Boost your favourite servers to unlock perks for everyone in them.").size(14.0).color(t.text_muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.demo && compact_btn(ui, t, "Refresh").clicked() {
                    self.api("us:boost-slots", reqwest::Method::GET, "/users/@me/guilds/premium/subscription-slots", None);
                }
            });
        });
        ui.add_space(12.0);

        let slots = self.billing_list(ui, t, "us:boost-slots", "/users/@me/guilds/premium/subscription-slots");
        if let Some(slots) = slots {
            let active_count = slots.iter().filter(|s| Id::from_value(&s["premium_guild_subscription"]["guild_id"]).is_some()).count();
            let unused_count = slots.len().saturating_sub(active_count);

            // Summary banner card.
            Frame::none()
                .fill(Color32::from_rgba_unmultiplied(0xf4, 0x7f, 0xff, 16))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0xf4, 0x7f, 0xff, 55)))
                .rounding(10.0)
                .inner_margin(Margin::symmetric(16.0, 14.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(bold(format!("{} Server Boost{}", slots.len(), if slots.len() == 1 { "" } else { "s" })).size(17.0).color(t.header_primary));
                            ui.add_space(2.0);
                            let summary = if slots.is_empty() {
                                "Nitro includes 2 free Server Boosts, plus 30% off extra Boosts.".to_string()
                            } else {
                                format!("{active_count} active · {unused_count} available to assign")
                            };
                            ui.label(RichText::new(summary).size(13.5).color(t.text_muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if compact_primary_btn(ui, "Manage Subscription", NITRO_BLURPLE).clicked() {
                                self.settings_tab = SettingsTab::Subscriptions;
                            }
                        });
                    });
                });

            ui.add_space(16.0);
            subheading(ui, t, "Your Server Boosts");

            if slots.is_empty() {
                card_frame(t).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("You don't have any Server Boosts yet.").font(medium(15.0)).color(t.header_primary));
                    ui.add_space(4.0);
                    ui.label(RichText::new("Subscribe to Nitro to get 2 free Boosts, or purchase standalone Boosts on discord.com.").size(13.5).color(t.text_muted));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if primary_button(ui, "Explore Nitro").clicked() {
                            self.settings_open = false;
                            self.select_guild(None);
                            self.open_store_page(crate::features::StorePage::Nitro);
                        }
                        if secondary_button(ui, t, "Buy Boosts on discord.com").clicked() {
                            self.open_discord(ui, "buy Server Boosts");
                        }
                    });
                });
            } else {
                let busy = self.api_busy("us:boost-apply")
                    || self.api_busy("us:boost-transfer-del")
                    || self.api_busy("us:boost-remove")
                    || self.api_busy("us:boost-slot-cancel");
                if busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Updating Server Boost…").size(13.0).color(t.text_muted));
                    });
                    ui.add_space(6.0);
                }

                let guilds = self.sorted_guilds_for_picker();
                let mut open_picker: Option<String> = ui.data(|d| d.get_temp(active_picker_id));
                let mut chosen_guild: Option<Id> = ui.data(|d| d.get_temp(chosen_guild_id));
                let mut confirm_action: Option<(String, String)> = ui.data(|d| d.get_temp(confirm_id));

                let mut do_apply: Option<(String, Id)> = None;
                let mut do_transfer: Option<(String, Id, String, Id)> = None;
                let mut do_remove: Option<(Id, String)> = None;
                let mut do_cancel_slot: Option<(String, bool)> = None;

                for slot in &slots {
                    let slot_id = slot["id"].as_str().unwrap_or("").to_string();
                    let sub_obj = &slot["premium_guild_subscription"];
                    let sub_id = sub_obj["id"].as_str().unwrap_or("").to_string();
                    let guild_id = Id::from_value(&sub_obj["guild_id"]);
                    let guild_info = guild_id.and_then(|g| self.store.guilds.get(&g).map(|gs| (gs.guild.name.clone(), gs.guild.icon_url(64))));
                    let title = match (&guild_id, &guild_info) {
                        (Some(_), Some((name, _))) => name.clone(),
                        (Some(_), None) => "A server you're no longer in".to_string(),
                        (None, _) => "Unused Server Boost".to_string(),
                    };
                    let canceled = slot["canceled"].as_bool() == Some(true);
                    let cooldown = slot["cooldown_ends_at"]
                        .as_str()
                        .and_then(|c| chrono::DateTime::parse_from_rfc3339(c).ok())
                        .filter(|c| *c > chrono::Utc::now());

                    let (pill_lbl, pill_col) = if canceled {
                        ("Cancelled", AMBER)
                    } else if cooldown.is_some() {
                        ("Cooldown", AMBER)
                    } else if guild_id.is_some() {
                        ("Active", GREEN)
                    } else {
                        ("Available", BOOST_PINK)
                    };

                    let subtitle = match (guild_id.is_some(), cooldown) {
                        (_, Some(c)) => format!("On cooldown until {}", long_date(&c.to_rfc3339())),
                        (true, None) => "Boosting this server · Can be transferred".to_string(),
                        (false, None) => "Ready to assign to any of your servers".to_string(),
                    };

                    card_frame(t).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            // Server icon or boost badge circle.
                            let (icon_r, _) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
                            if let Some((_, Some(url))) = &guild_info {
                                egui::Image::new(url.as_str()).rounding(Rounding::same(19.0)).paint_at(ui, icon_r);
                            } else {
                                let fill = if guild_id.is_some() { overlay(0.18) } else { Color32::from_rgba_unmultiplied(0xf4, 0x7f, 0xff, 34) };
                                ui.painter().circle_filled(icon_r.center(), 19.0, fill);
                                let initials = if guild_id.is_some() {
                                    title.chars().next().unwrap_or('S').to_ascii_uppercase().to_string()
                                } else {
                                    "✦".to_string()
                                };
                                ui.painter().text(
                                    icon_r.center(),
                                    Align2::CENTER_CENTER,
                                    initials,
                                    egui::FontId::new(16.0, egui::FontFamily::Name(crate::style::BOLD.into())),
                                    if guild_id.is_some() { t.header_primary } else { BOOST_PINK },
                                );
                            }
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&title).font(medium(15.5)).color(t.header_primary));
                                    ui.add_space(6.0);
                                    status_pill(ui, pill_lbl, pill_col);
                                });
                                ui.label(RichText::new(&subtitle).size(13.0).color(t.text_muted));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if !busy && !slot_id.is_empty() {
                                    if canceled {
                                        if compact_primary_btn(ui, "Re-enable", GREEN).clicked() {
                                            do_cancel_slot = Some((slot_id.clone(), false));
                                        }
                                    } else {
                                        if compact_btn(ui, t, "Cancel Slot").clicked() {
                                            confirm_action = Some((slot_id.clone(), "cancel_slot".into()));
                                        }
                                    }
                                    if cooldown.is_none() {
                                        if guild_id.is_some() {
                                            if !sub_id.is_empty() && compact_btn(ui, t, "Unboost").clicked() {
                                                confirm_action = Some((slot_id.clone(), "unboost".into()));
                                            }
                                            let picking_this = open_picker.as_deref() == Some(slot_id.as_str());
                                            if compact_primary_btn(ui, if picking_this { "Close" } else { "Transfer" }, NITRO_BLURPLE).clicked() {
                                                open_picker = if picking_this { None } else { Some(slot_id.clone()) };
                                                chosen_guild = None;
                                            }
                                        } else {
                                            let picking_this = open_picker.as_deref() == Some(slot_id.as_str());
                                            if compact_primary_btn(ui, if picking_this { "Close" } else { "Boost a Server" }, BOOST_PINK.lerp_to_gamma(NITRO_BLURPLE, 0.45)).clicked() {
                                                open_picker = if picking_this { None } else { Some(slot_id.clone()) };
                                                chosen_guild = None;
                                            }
                                        }
                                    }
                                }
                            });
                        });

                        // Inline server picker for applying or transferring this Boost.
                        if open_picker.as_deref() == Some(slot_id.as_str()) {
                            ui.add_space(10.0);
                            Frame::none()
                                .fill(Color32::from_black_alpha(40))
                                .stroke(Stroke::new(1.0_f32, overlay(0.16)))
                                .rounding(8.0)
                                .inner_margin(Margin::same(12.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    let is_transfer = guild_id.is_some();
                                    let heading = if is_transfer {
                                        "Choose a server to transfer this Boost to (starts a 7-day cooldown):"
                                    } else {
                                        "Choose a server to boost:"
                                    };
                                    ui.label(RichText::new(heading).size(13.0).color(t.text_normal));
                                    ui.add_space(8.0);
                                    let eligible: Vec<&(Id, String, u8)> = guilds
                                        .iter()
                                        .filter(|(gid, _, _)| Some(*gid) != guild_id)
                                        .collect();
                                    let sel_label = chosen_guild
                                        .and_then(|gid| eligible.iter().find(|(id, _, _)| *id == gid))
                                        .map(|(_, n, tier)| format!("{n} (Level {tier})"))
                                        .unwrap_or_else(|| "Select a server…".to_string());
                                    ui.horizontal(|ui| {
                                        egui::ComboBox::from_id_salt(("boost_srv_pick", &slot_id))
                                            .width(280.0)
                                            .selected_text(sel_label)
                                            .show_ui(ui, |ui| {
                                                for (gid, gname, tier) in &eligible {
                                                    ui.selectable_value(&mut chosen_guild, Some(*gid), format!("{gname} (Level {tier})"));
                                                }
                                            });
                                        ui.add_space(6.0);
                                        if let Some(target_gid) = chosen_guild {
                                            let btn_lbl = if is_transfer { "Confirm Transfer" } else { "Apply Boost" };
                                            if compact_primary_btn(ui, btn_lbl, GREEN).clicked() {
                                                if let Some(old_gid) = guild_id {
                                                    if !sub_id.is_empty() {
                                                        do_transfer = Some((slot_id.clone(), old_gid, sub_id.clone(), target_gid));
                                                    }
                                                } else {
                                                    do_apply = Some((slot_id.clone(), target_gid));
                                                }
                                            }
                                        }
                                    });
                                });
                        }

                        // Inline confirmation for Unboost or Cancel Slot.
                        if let Some((cid, kind)) = confirm_action.clone() {
                            if cid == slot_id {
                                ui.add_space(10.0);
                                Frame::none()
                                    .fill(Color32::from_rgba_unmultiplied(0xda, 0x37, 0x3c, 24))
                                    .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0xda, 0x37, 0x3c, 110)))
                                    .rounding(8.0)
                                    .inner_margin(Margin::same(12.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        let msg = if kind == "unboost" {
                                            format!("Remove this Boost from {title}? It will go on a 7-day cooldown before you can assign it elsewhere.")
                                        } else {
                                            "Cancel this Server Boost slot? If it's a paid add-on slot, it won't renew at the end of your billing period.".to_string()
                                        };
                                        ui.label(RichText::new(msg).size(13.0).color(t.header_primary));
                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            if danger_solid_button(ui, if kind == "unboost" { "Remove Boost" } else { "Confirm Cancel" }).clicked() {
                                                if kind == "unboost" {
                                                    if let Some(gid) = guild_id {
                                                        if !sub_id.is_empty() {
                                                            do_remove = Some((gid, sub_id.clone()));
                                                        }
                                                    }
                                                } else {
                                                    do_cancel_slot = Some((slot_id.clone(), true));
                                                }
                                            }
                                            if secondary_button(ui, t, "Never mind").clicked() {
                                                confirm_action = None;
                                            }
                                        });
                                    });
                            }
                        }
                    });
                    ui.add_space(8.0);
                }

                ui.data_mut(|d| {
                    match open_picker {
                        Some(v) => d.insert_temp(active_picker_id, v),
                        None => d.remove::<String>(active_picker_id),
                    }
                    match chosen_guild {
                        Some(v) => d.insert_temp(chosen_guild_id, v),
                        None => d.remove::<Id>(chosen_guild_id),
                    }
                    match confirm_action {
                        Some(v) => d.insert_temp(confirm_id, v),
                        None => d.remove::<(String, String)>(confirm_id),
                    }
                });

                if let Some((slot_id, target_gid)) = do_apply {
                    self.api(
                        "us:boost-apply",
                        reqwest::Method::PUT,
                        format!("/guilds/{target_gid}/premium/subscriptions"),
                        Some(json!({ "user_premium_guild_subscription_slot_ids": [slot_id] })),
                    );
                } else if let Some((slot_id, old_gid, sub_id, target_gid)) = do_transfer {
                    ui.data_mut(|d| d.insert_temp(pending_transfer_id, (slot_id, target_gid)));
                    self.api(
                        "us:boost-transfer-del",
                        reqwest::Method::DELETE,
                        format!("/guilds/{old_gid}/premium/subscriptions/{sub_id}"),
                        None,
                    );
                } else if let Some((gid, sub_id)) = do_remove {
                    self.api(
                        "us:boost-remove",
                        reqwest::Method::DELETE,
                        format!("/guilds/{gid}/premium/subscriptions/{sub_id}"),
                        None,
                    );
                } else if let Some((slot_id, cancel)) = do_cancel_slot {
                    let ep = if cancel { "cancel" } else { "uncancel" };
                    self.api(
                        "us:boost-slot-cancel",
                        reqwest::Method::POST,
                        format!("/users/@me/guilds/premium/subscription-slots/{slot_id}/{ep}"),
                        Some(json!({})),
                    );
                }
            }
        }

        ui.add_space(16.0);
        subheading(ui, t, "Server Boost Perks");
        let perks: &[(&str, [&str; 3])] = &[
            ("Emoji Slots", ["100", "150", "250"]),
            ("Sticker Slots", ["15", "30", "60"]),
            ("Soundboard Slots", ["24", "36", "48"]),
            ("Stream Quality", ["720p & 60 fps", "1080p & 60 fps", "1080p & 60 fps"]),
            ("Audio Quality", ["128 kbps", "256 kbps", "384 kbps"]),
            ("Upload Size Limit", ["10 MB", "50 MB", "100 MB"]),
            ("Video Stage Seats", ["50", "150", "300"]),
            ("Custom Invite / Banner", ["Animated Icon & Invite BG", "Server Banner & Role Icons", "Custom Invite URL"]),
        ];
        card_frame(t).show(ui, |ui| {
            ui.set_width(ui.available_width());
            Grid::new("boost_perks").num_columns(4).spacing(vec2(24.0, 10.0)).striped(true).show(ui, |ui| {
                ui.label(bold("Perk").size(13.0).color(t.text_muted));
                for (level, boosts) in [("Level 1", "2 Boosts"), ("Level 2", "7 Boosts"), ("Level 3", "14 Boosts")] {
                    ui.vertical(|ui| {
                        ui.label(bold(level).size(14.0).color(t.header_primary));
                        ui.label(RichText::new(boosts).size(11.5).color(BOOST_PINK));
                    });
                }
                ui.end_row();
                for (name, levels) in perks {
                    ui.label(RichText::new(*name).size(13.5).color(t.header_primary));
                    for v in levels {
                        ui.label(RichText::new(*v).size(13.0).color(t.text_normal));
                    }
                    ui.end_row();
                }
            });
        });
    }

    // ---- Subscriptions ------------------------------------------------------

    pub(super) fn subscriptions_tab(&mut self, ui: &mut Ui, t: &Theme) {
        let cancel_id = egui::Id::new("sub_confirm_cancel");
        let switch_id = egui::Id::new("sub_switch_plan");
        let switch_target_id = egui::Id::new("sub_switch_target");
        let pay_pick_id = egui::Id::new("sub_pay_pick");
        let pay_choice_id = egui::Id::new("sub_pay_choice");

        // Handle completed subscription mutations.
        match self.api_take("us:sub-mutate") {
            Some(Ok(_)) => {
                self.toast("Subscription updated.", false);
                ui.data_mut(|d| {
                    d.remove::<String>(cancel_id);
                    d.remove::<String>(switch_id);
                    d.remove::<String>(pay_pick_id);
                });
                self.api("us:subscriptions", reqwest::Method::GET, "/users/@me/billing/subscriptions?sync_level=1&with_gift_subscription=true", None);
                self.api("us:boost-slots", reqwest::Method::GET, "/users/@me/guilds/premium/subscription-slots", None);
            }
            Some(Err(e)) => self.toast(format!("Couldn't update subscription: {e}"), true),
            None => {}
        }

        section(ui, t, 0, "Subscriptions");
        ui.horizontal(|ui| {
            ui.label(RichText::new("Manage your active Nitro plans, billing cycle, and payment method.").size(14.0).color(t.text_muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.demo && compact_btn(ui, t, "Refresh").clicked() {
                    self.api("us:subscriptions", reqwest::Method::GET, "/users/@me/billing/subscriptions?sync_level=1&with_gift_subscription=true", None);
                    self.api("us:payment-sources", reqwest::Method::GET, "/users/@me/billing/payment-sources", None);
                    self.api("us:nitro-credits", reqwest::Method::GET, "/users/@me/applications/521842831262875670/entitlements?exclude_consumed=true", None);
                }
            });
        });
        ui.add_space(12.0);

        if !self.demo {
            self.api_get_once("us:payment-sources", "/users/@me/billing/payment-sources");
            self.api_get_once("us:nitro-credits", "/users/@me/applications/521842831262875670/entitlements?exclude_consumed=true");
        }
        let payment_sources: Vec<Value> = match self.api_results.get("us:payment-sources") {
            Some(Ok(Value::Array(a))) => a.clone(),
            _ => Vec::new(),
        };

        let busy = self.api_busy("us:sub-mutate");
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Updating subscription…").size(13.0).color(t.text_muted));
            });
            ui.add_space(6.0);
        }

        if let Some(subs) = self.billing_list(ui, t, "us:subscriptions", "/users/@me/billing/subscriptions?sync_level=1&with_gift_subscription=true") {
            if subs.is_empty() {
                card_frame(t).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(bold("No Active Subscriptions").size(16.0).color(t.header_primary));
                    ui.add_space(4.0);
                    ui.label(RichText::new("Upgrade your Discord experience with Nitro: custom emoji anywhere, HD streaming, bigger uploads, and 2 Server Boosts.").size(13.5).color(t.text_muted));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if primary_button(ui, "Explore Nitro").clicked() {
                            self.settings_open = false;
                            self.select_guild(None);
                            self.open_store_page(crate::features::StorePage::Nitro);
                        }
                        if secondary_button(ui, t, "Redeem a Gift Code").clicked() {
                            self.settings_tab = SettingsTab::GiftInventory;
                        }
                    });
                });
            } else {
                let mut confirm_cancel: Option<String> = ui.data(|d| d.get_temp(cancel_id));
                let mut switch_open: Option<String> = ui.data(|d| d.get_temp(switch_id));
                let mut switch_target: String = ui.data(|d| d.get_temp(switch_target_id)).unwrap_or_default();
                let mut pay_open: Option<String> = ui.data(|d| d.get_temp(pay_pick_id));
                let mut pay_choice: String = ui.data(|d| d.get_temp(pay_choice_id)).unwrap_or_default();

                let mut do_cancel: Option<String> = None;
                let mut do_resub: Option<String> = None;
                let mut do_switch: Option<(String, Value)> = None;
                let mut do_pay_change: Option<(String, String)> = None;

                for sub in &subs {
                    let sub_id = sub["id"].as_str().unwrap_or("").to_string();
                    let items = sub["items"].as_array().cloned().unwrap_or_default();
                    let plans: Vec<String> = items
                        .iter()
                        .map(|item| {
                            let name = plan_name(item["plan_id"].as_str().unwrap_or(""));
                            match item["quantity"].as_u64().unwrap_or(1) {
                                0 | 1 => name.to_string(),
                                n => format!("{n} × {name}"),
                            }
                        })
                        .collect();
                    let title = if plans.is_empty() { "Subscription".to_string() } else { plans.join(" + ") };
                    let status_code = sub["status"].as_u64().unwrap_or(1);
                    let (state, color) = match status_code {
                        1 => ("Active", GREEN),
                        2 => ("Past Due", t.danger),
                        3 => ("Cancelled", AMBER),
                        4 => ("Ended", t.text_muted),
                        6 => ("Paused", AMBER),
                        _ => ("Inactive", t.text_muted),
                    };
                    let end = sub["current_period_end"].as_str().map(long_date).unwrap_or_default();
                    let since = sub["created_at"].as_str().map(long_date).unwrap_or_default();
                    let when = match status_code {
                        1 if !end.is_empty() => format!("Renews on {end}"),
                        3 if !end.is_empty() => format!("Ends on {end}"),
                        6 if !end.is_empty() => format!("Paused until {end}"),
                        _ => String::new(),
                    };
                    let pay_src_id = sub["payment_source_id"].as_str().unwrap_or("");
                    let pay_label = payment_sources
                        .iter()
                        .find(|p| p["id"].as_str() == Some(pay_src_id))
                        .map(|p| format_payment_source(p).0)
                        .unwrap_or_else(|| if pay_src_id.is_empty() { "Account Credit / Gift".into() } else { "Saved Payment Method".into() });

                    // Identify the base Nitro item in this subscription (if any) for plan switching.
                    let base_nitro_item = items.iter().find(|it| {
                        let pid = it["plan_id"].as_str().unwrap_or("");
                        SWITCHABLE_PLANS.iter().any(|(id, _, _)| *id == pid)
                            || pid == "511651871736201216"
                            || pid == "511651876987469824"
                    });

                    card_frame(t).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(bold(&title).size(16.5).color(t.header_primary));
                            ui.add_space(6.0);
                            status_pill(ui, state, color);
                        });
                        ui.add_space(6.0);
                        Grid::new(("sub_meta", &sub_id)).num_columns(2).spacing(vec2(24.0, 4.0)).show(ui, |ui| {
                            if !when.is_empty() {
                                ui.label(RichText::new("Billing Cycle").size(13.0).color(t.text_muted));
                                ui.label(RichText::new(&when).size(13.5).color(t.text_normal));
                                ui.end_row();
                            }
                            if !since.is_empty() {
                                ui.label(RichText::new("Subscribed Since").size(13.0).color(t.text_muted));
                                ui.label(RichText::new(&since).size(13.5).color(t.text_normal));
                                ui.end_row();
                            }
                            ui.label(RichText::new("Payment Method").size(13.0).color(t.text_muted));
                            ui.label(RichText::new(&pay_label).size(13.5).color(t.text_normal));
                            ui.end_row();
                        });

                        if !busy && !sub_id.is_empty() && status_code != 4 {
                            ui.add_space(12.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                                if base_nitro_item.is_some() && status_code == 1 {
                                    let open = switch_open.as_deref() == Some(sub_id.as_str());
                                    if compact_primary_btn(ui, if open { "Close Plans" } else { "Switch Plan" }, NITRO_BLURPLE).clicked() {
                                        if open {
                                            switch_open = None;
                                        } else {
                                            switch_open = Some(sub_id.clone());
                                            switch_target = base_nitro_item
                                                .and_then(|it| it["plan_id"].as_str())
                                                .unwrap_or("")
                                                .to_string();
                                        }
                                    }
                                }
                                if !payment_sources.is_empty() && (status_code == 1 || status_code == 2) {
                                    let open = pay_open.as_deref() == Some(sub_id.as_str());
                                    if compact_btn(ui, t, if open { "Close Payment" } else { "Change Payment Method" }).clicked() {
                                        if open {
                                            pay_open = None;
                                        } else {
                                            pay_open = Some(sub_id.clone());
                                            pay_choice = pay_src_id.to_string();
                                        }
                                    }
                                }
                                if compact_btn(ui, t, "Manage Boosts").clicked() {
                                    self.settings_tab = SettingsTab::ServerBoost;
                                }
                                if status_code == 3 {
                                    if compact_primary_btn(ui, "Resubscribe", GREEN).clicked() {
                                        do_resub = Some(sub_id.clone());
                                    }
                                } else if status_code == 1 || status_code == 2 {
                                    if danger_outline_button(ui, "Cancel").clicked() {
                                        confirm_cancel = Some(sub_id.clone());
                                    }
                                }
                            });
                        }

                        // Inline plan switcher.
                        if switch_open.as_deref() == Some(sub_id.as_str()) {
                            let current_pid = base_nitro_item.and_then(|it| it["plan_id"].as_str()).unwrap_or("");
                            ui.add_space(10.0);
                            Frame::none()
                                .fill(Color32::from_black_alpha(40))
                                .stroke(Stroke::new(1.0_f32, overlay(0.16)))
                                .rounding(8.0)
                                .inner_margin(Margin::same(12.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(bold("Choose a new plan").size(13.5).color(t.header_primary));
                                    ui.add_space(6.0);
                                    for (pid, pname, pdesc) in SWITCHABLE_PLANS {
                                        let selected = switch_target == *pid;
                                        let is_current = current_pid == *pid;
                                        let stroke = if selected {
                                            Stroke::new(1.5_f32, NITRO_BLURPLE)
                                        } else {
                                            Stroke::new(1.0_f32, overlay(0.14))
                                        };
                                        let fill = if selected {
                                            Color32::from_rgba_unmultiplied(0x58, 0x65, 0xf2, 26)
                                        } else {
                                            overlay(0.03)
                                        };
                                        let r = Frame::none()
                                            .fill(fill)
                                            .stroke(stroke)
                                            .rounding(6.0)
                                            .inner_margin(Margin::symmetric(10.0, 8.0))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    ui.label(RichText::new(*pname).font(medium(14.0)).color(t.header_primary));
                                                    if is_current {
                                                        ui.add_space(6.0);
                                                        status_pill(ui, "Current", GREEN);
                                                    }
                                                });
                                                ui.label(RichText::new(*pdesc).size(12.0).color(t.text_muted));
                                            })
                                            .response
                                            .interact(Sense::click())
                                            .on_hover_cursor(CursorIcon::PointingHand);
                                        if r.clicked() {
                                            switch_target = (*pid).to_string();
                                        }
                                        ui.add_space(4.0);
                                    }
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        let changed = !switch_target.is_empty() && switch_target != current_pid;
                                        if changed && compact_primary_btn(ui, "Confirm Plan Switch", GREEN).clicked() {
                                            let new_items: Vec<Value> = items
                                                .iter()
                                                .map(|it| {
                                                    let pid = it["plan_id"].as_str().unwrap_or("");
                                                    let next_pid = if pid == current_pid { switch_target.as_str() } else { pid };
                                                    let mut obj = json!({
                                                        "plan_id": next_pid,
                                                        "quantity": it["quantity"].as_u64().unwrap_or(1),
                                                    });
                                                    if let Some(id) = it["id"].as_str() {
                                                        obj["id"] = json!(id);
                                                    }
                                                    obj
                                                })
                                                .collect();
                                            do_switch = Some((sub_id.clone(), Value::Array(new_items)));
                                        }
                                        if compact_btn(ui, t, "Cancel").clicked() {
                                            switch_open = None;
                                        }
                                    });
                                });
                        }

                        // Inline payment method switcher.
                        if pay_open.as_deref() == Some(sub_id.as_str()) {
                            ui.add_space(10.0);
                            Frame::none()
                                .fill(Color32::from_black_alpha(40))
                                .stroke(Stroke::new(1.0_f32, overlay(0.16)))
                                .rounding(8.0)
                                .inner_margin(Margin::same(12.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(bold("Select payment method for this subscription").size(13.5).color(t.header_primary));
                                    ui.add_space(8.0);
                                    let sel_text = payment_sources
                                        .iter()
                                        .find(|p| p["id"].as_str() == Some(pay_choice.as_str()))
                                        .map(|p| format_payment_source(p).0)
                                        .unwrap_or_else(|| "Choose payment method…".into());
                                    ui.horizontal(|ui| {
                                        egui::ComboBox::from_id_salt(("sub_pay_combo", &sub_id))
                                            .width(260.0)
                                            .selected_text(sel_text)
                                            .show_ui(ui, |ui| {
                                                for src in &payment_sources {
                                                    let sid = src["id"].as_str().unwrap_or("").to_string();
                                                    let (lbl, _) = format_payment_source(src);
                                                    ui.selectable_value(&mut pay_choice, sid, lbl);
                                                }
                                            });
                                        if !pay_choice.is_empty() && pay_choice != pay_src_id {
                                            if compact_primary_btn(ui, "Save", GREEN).clicked() {
                                                do_pay_change = Some((sub_id.clone(), pay_choice.clone()));
                                            }
                                        }
                                    });
                                });
                        }

                        // Inline cancel confirmation.
                        if confirm_cancel.as_deref() == Some(sub_id.as_str()) {
                            ui.add_space(10.0);
                            Frame::none()
                                .fill(Color32::from_rgba_unmultiplied(0xda, 0x37, 0x3c, 24))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0xda, 0x37, 0x3c, 110)))
                                .rounding(8.0)
                                .inner_margin(Margin::same(12.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    let until = if end.is_empty() {
                                        "the end of your billing period".to_string()
                                    } else {
                                        end.clone()
                                    };
                                    ui.label(RichText::new(format!("Cancel {title}? You'll keep all perks until {until}.")).size(13.5).color(t.header_primary));
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        if danger_solid_button(ui, "Confirm Cancel").clicked() {
                                            do_cancel = Some(sub_id.clone());
                                        }
                                        if secondary_button(ui, t, "Keep Subscription").clicked() {
                                            confirm_cancel = None;
                                        }
                                    });
                                });
                        }
                    });
                    ui.add_space(10.0);
                }

                ui.data_mut(|d| {
                    match confirm_cancel {
                        Some(v) => d.insert_temp(cancel_id, v),
                        None => d.remove::<String>(cancel_id),
                    }
                    match switch_open {
                        Some(v) => d.insert_temp(switch_id, v),
                        None => d.remove::<String>(switch_id),
                    }
                    d.insert_temp(switch_target_id, switch_target);
                    match pay_open {
                        Some(v) => d.insert_temp(pay_pick_id, v),
                        None => d.remove::<String>(pay_pick_id),
                    }
                    d.insert_temp(pay_choice_id, pay_choice);
                });

                if let Some(sub_id) = do_cancel {
                    self.api("us:sub-mutate", reqwest::Method::DELETE, format!("/users/@me/billing/subscriptions/{sub_id}"), None);
                } else if let Some(sub_id) = do_resub {
                    self.api("us:sub-mutate", reqwest::Method::PATCH, format!("/users/@me/billing/subscriptions/{sub_id}"), Some(json!({ "status": 1 })));
                } else if let Some((sub_id, new_items)) = do_switch {
                    self.api("us:sub-mutate", reqwest::Method::PATCH, format!("/users/@me/billing/subscriptions/{sub_id}"), Some(json!({ "items": new_items })));
                } else if let Some((sub_id, source_id)) = do_pay_change {
                    self.api("us:sub-mutate", reqwest::Method::PATCH, format!("/users/@me/billing/subscriptions/{sub_id}"), Some(json!({ "payment_source_id": source_id })));
                }
            }
        }

        // Account credit from Nitro gifts (if any).
        if let Some(Ok(Value::Array(credits))) = self.api_results.get("us:nitro-credits") {
            let active_credits: Vec<&Value> = credits
                .iter()
                .filter(|c| c["consumed"].as_bool() != Some(true))
                .collect();
            if !active_credits.is_empty() {
                ui.add_space(8.0);
                subheading(ui, t, "Account Credit");
                card_frame(t).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let count = active_credits.len();
                    ui.label(bold(format!("{count} Nitro credit{} waiting on your account", if count == 1 { "" } else { "s" })).size(15.0).color(t.header_primary));
                    ui.add_space(4.0);
                    ui.label(RichText::new("Account credit automatically covers matching Nitro billing cycles before charging your payment method.").size(13.0).color(t.text_muted));
                });
            }
        }
    }

    // ---- Gift Inventory -----------------------------------------------------

    pub(super) fn gifts_tab(&mut self, ui: &mut Ui, t: &Theme) {
        match self.api_take("us:gift-link-create") {
            Some(Ok(v)) => {
                if let Some(code) = v["code"].as_str() {
                    let link = format!("https://discord.gift/{code}");
                    ui.ctx().copy_text(link);
                    self.toast("Gift link created and copied to clipboard!", false);
                } else {
                    self.toast("Gift link created.", false);
                }
                self.api("us:gifts", reqwest::Method::GET, "/users/@me/entitlements/gifts", None);
                self.api("us:gift-codes", reqwest::Method::GET, "/users/@me/entitlements/gift-codes", None);
            }
            Some(Err(e)) => self.toast(format!("Couldn't create gift link: {e}"), true),
            None => {}
        }
        match self.api_take("us:gift-link-revoke") {
            Some(Ok(_)) => {
                self.toast("Gift link revoked.", false);
                self.api("us:gifts", reqwest::Method::GET, "/users/@me/entitlements/gifts", None);
                self.api("us:gift-codes", reqwest::Method::GET, "/users/@me/entitlements/gift-codes", None);
            }
            Some(Err(e)) => self.toast(format!("Couldn't revoke gift link: {e}"), true),
            None => {}
        }

        section(ui, t, 0, "Redeem Codes");
        note(ui, t, "Received a code for Nitro or a game? Enter the code or paste a discord.gift link below.");
        let code_id = egui::Id::new("settings_gift_code");
        let mut text: String = ui.data(|d| d.get_temp(code_id)).unwrap_or_default();
        let code: String = text.trim().trim_end_matches('/').rsplit('/').next().unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let mut look_up = false;
        ui.horizontal(|ui| {
            Frame::none()
                .fill(Color32::from_black_alpha(38))
                .stroke(Stroke::new(1.0_f32, overlay(0.2)))
                .rounding(8.0)
                .inner_margin(Margin::symmetric(10.0, 8.0))
                .show(ui, |ui| {
                    let r = ui.add(TextEdit::singleline(&mut text).frame(false).hint_text("WUMP-USWU-MPUS-WUMP").desired_width((ui.available_width() - 130.0).max(160.0)));
                    look_up |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                });
            look_up |= primary_button(ui, "Check Code").clicked();
        });
        ui.data_mut(|d| d.insert_temp(code_id, text));
        if look_up && !code.is_empty() && !self.demo {
            self.api_results.remove("us:gift-redeem");
            self.api("us:gift-code", reqwest::Method::GET, format!("/entitlements/gift-codes/{code}?with_application=false&with_subscription_plan=true"), None);
        }
        ui.add_space(8.0);
        if self.api_busy("us:gift-code") || self.api_busy("us:gift-redeem") {
            ui.spinner();
        }
        match self.api_results.get("us:gift-redeem") {
            Some(Ok(_)) => {
                ui.label(RichText::new("Redeemed! It's on your account now.").font(medium(15.0)).color(GREEN));
            }
            Some(Err(e)) => {
                ui.label(RichText::new(format!("Couldn't redeem that code: {e}")).color(t.danger));
            }
            None => {}
        }
        let found = match self.api_results.get("us:gift-code") {
            Some(Ok(v)) => Some(Ok(v.clone())),
            Some(Err(e)) => Some(Err(e.clone())),
            None => None,
        };
        match found {
            Some(Ok(gift)) if !matches!(self.api_results.get("us:gift-redeem"), Some(Ok(_))) => {
                let what = gift["subscription_plan"]["name"].as_str().or(gift["store_listing"]["sku"]["name"].as_str()).unwrap_or("A gift").to_string();
                let used = gift["redeemed"].as_bool() == Some(true) || (gift["max_uses"].as_u64().is_some_and(|m| m > 0 && gift["uses"].as_u64().unwrap_or(0) >= m));
                let expired = gift["expires_at"].as_str().and_then(|e| chrono::DateTime::parse_from_rfc3339(e).ok()).is_some_and(|e| e < chrono::Utc::now());
                let from = gift["user"]["global_name"].as_str().or(gift["user"]["username"].as_str()).map(|u| format!("From {u}")).unwrap_or_default();
                let gift_code = gift["code"].as_str().unwrap_or("").to_string();
                let mut redeem = false;
                card_frame(t).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&what).font(medium(16.0)).color(t.header_primary));
                            if !from.is_empty() {
                                ui.label(RichText::new(&from).size(13.0).color(t.text_muted));
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if used {
                                status_pill(ui, "Already Redeemed", t.text_muted);
                            } else if expired {
                                status_pill(ui, "Expired", t.danger);
                            } else {
                                redeem = primary_button(ui, "Redeem").clicked();
                            }
                        });
                    });
                });
                if redeem && !gift_code.is_empty() {
                    self.api(
                        "us:gift-redeem",
                        reqwest::Method::POST,
                        format!("/entitlements/gift-codes/{gift_code}/redeem"),
                        Some(json!({ "channel_id": null, "payment_source_id": null })),
                    );
                    self.api_results.remove("us:subscriptions");
                    self.api_results.remove("us:boost-slots");
                }
            }
            Some(Err(e)) => {
                let text = if e.contains("404") || e.contains("10038") {
                    "That code isn't valid. Check it and try again.".to_string()
                } else {
                    format!("Couldn't check that code: {e}")
                };
                ui.label(RichText::new(text).color(t.danger));
            }
            _ => {}
        }
        if self.demo {
            note(ui, t, "You're in demo mode: codes aren't checked.");
        }

        section(ui, t, 1, "The Gifting Badge");
        card_frame(t).show(ui, |ui| {
            ui.set_width(ui.available_width());
            Grid::new("gifting_badge").num_columns(2).spacing(vec2(32.0, 8.0)).show(ui, |ui| {
                for (name, n) in [("Patron", "Gifted 1×"), ("Champion", "Gifted 2×"), ("Luminary", "Gifted 3×"), ("Icon", "Gifted 6×"), ("Hero", "Gifted 10×"), ("Legend", "Gifted 20×")] {
                    ui.label(RichText::new(name).font(medium(14.5)).color(t.header_primary));
                    ui.label(RichText::new(n).size(13.5).color(t.text_muted));
                    ui.end_row();
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new("Your badge evolves as you send gifts. Refunded or fraudulent gifts don't count towards progression.").size(12.5).color(t.text_muted));
        });

        section(ui, t, 2, "Gifts I Purchased");
        ui.horizontal(|ui| {
            ui.label(RichText::new("Unclaimed gifts and active gift links you've created.").size(13.5).color(t.text_muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.demo && compact_btn(ui, t, "Refresh").clicked() {
                    self.api("us:gifts", reqwest::Method::GET, "/users/@me/entitlements/gifts", None);
                    self.api("us:gift-codes", reqwest::Method::GET, "/users/@me/entitlements/gift-codes", None);
                }
            });
        });
        ui.add_space(8.0);

        let gifts = self.billing_list(ui, t, "us:gifts", "/users/@me/entitlements/gifts");
        let codes = self.billing_list(ui, t, "us:gift-codes", "/users/@me/entitlements/gift-codes");
        let mut create_link: Option<(String, Option<String>)> = None;
        let mut revoke_code: Option<String> = None;

        if let Some(codes) = &codes {
            for gc in codes {
                let gcode = gc["code"].as_str().unwrap_or("").to_string();
                let plan = gc["subscription_plan"]["name"]
                    .as_str()
                    .or_else(|| gc["subscription_plan_id"].as_str().map(plan_name))
                    .unwrap_or("Gift Link");
                let uses = gc["uses"].as_u64().unwrap_or(0);
                let max_uses = gc["max_uses"].as_u64().unwrap_or(1);
                let exp = gc["expires_at"].as_str().map(long_date).unwrap_or_default();
                let link = format!("https://discord.gift/{gcode}");
                card_frame(t).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(bold(plan).size(15.0).color(t.header_primary));
                            ui.label(RichText::new(&link).size(13.0).color(t.text_link));
                            let sub = if exp.is_empty() {
                                format!("Uses: {uses}/{max_uses}")
                            } else {
                                format!("Uses: {uses}/{max_uses} · Expires {exp}")
                            };
                            ui.label(RichText::new(sub).size(12.5).color(t.text_muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !gcode.is_empty() {
                                if danger_outline_button(ui, "Revoke").clicked() {
                                    revoke_code = Some(gcode.clone());
                                }
                                if compact_primary_btn(ui, "Copy Link", NITRO_BLURPLE).clicked() {
                                    ui.ctx().copy_text(link.clone());
                                    self.toast("Gift link copied!", false);
                                }
                            }
                        });
                    });
                });
                ui.add_space(8.0);
            }
        }

        if let Some(gifts) = &gifts {
            let mut any_shown = codes.as_ref().is_some_and(|c| !c.is_empty());
            for gift in gifts {
                any_shown = true;
                let name = gift["sku"]["name"].as_str().or(gift["subscription_plan"]["name"].as_str()).unwrap_or("A gift");
                let sku_id = gift["sku_id"].as_str().or(gift["sku"]["id"].as_str()).unwrap_or("").to_string();
                let plan_id = gift["subscription_plan_id"].as_str().map(str::to_string);
                card_frame(t).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(name).font(medium(15.5)).color(t.header_primary));
                            ui.label(RichText::new("Unclaimed gift in your inventory").size(13.0).color(t.text_muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !sku_id.is_empty() && compact_primary_btn(ui, "Generate Gift Link", NITRO_BLURPLE).clicked() {
                                create_link = Some((sku_id.clone(), plan_id.clone()));
                            }
                        });
                    });
                });
                ui.add_space(8.0);
            }
            if !any_shown {
                note(ui, t, "You have no gifts waiting to be given.");
            }
        }

        if let Some((sku_id, plan_id)) = create_link {
            let mut body = json!({ "sku_id": sku_id });
            if let Some(pid) = plan_id {
                body["subscription_plan_id"] = json!(pid);
            }
            self.api("us:gift-link-create", reqwest::Method::POST, "/users/@me/entitlements/gift-codes", Some(body));
        } else if let Some(gcode) = revoke_code {
            self.api("us:gift-link-revoke", reqwest::Method::DELETE, format!("/users/@me/entitlements/gift-codes/{gcode}"), None);
        }
    }

    // ---- Billing (Payment Methods & Transaction History) --------------------

    pub(super) fn billing_tab(&mut self, ui: &mut Ui, t: &Theme) {
        let del_src_id = egui::Id::new("billing_del_source");
        let expanded_pay_id = egui::Id::new("billing_expanded_payment");

        match self.api_take("us:pay-src-mutate") {
            Some(Ok(_)) => {
                self.toast("Payment methods updated.", false);
                ui.data_mut(|d| d.remove::<String>(del_src_id));
                self.api("us:payment-sources", reqwest::Method::GET, "/users/@me/billing/payment-sources", None);
            }
            Some(Err(e)) => self.toast(format!("Couldn't update payment method: {e}"), true),
            None => {}
        }

        section(ui, t, 0, "Payment Methods");
        ui.horizontal(|ui| {
            ui.label(RichText::new("Manage saved cards and payment methods on your account.").size(14.0).color(t.text_muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.demo && compact_btn(ui, t, "Refresh").clicked() {
                    self.api("us:payment-sources", reqwest::Method::GET, "/users/@me/billing/payment-sources", None);
                }
            });
        });
        ui.add_space(10.0);

        let busy = self.api_busy("us:pay-src-mutate");
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Updating payment method…").size(13.0).color(t.text_muted));
            });
            ui.add_space(6.0);
        }

        let mut confirm_del: Option<String> = ui.data(|d| d.get_temp(del_src_id));
        let mut do_set_default: Option<String> = None;
        let mut do_delete: Option<String> = None;

        let sources = self.billing_list(ui, t, "us:payment-sources", "/users/@me/billing/payment-sources");
        if let Some(sources) = &sources {
            if sources.is_empty() {
                card_frame(t).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("No payment methods saved.").font(medium(15.0)).color(t.header_primary));
                    ui.label(RichText::new("Add a card or PayPal account to manage subscriptions or Server Boosts.").size(13.0).color(t.text_muted));
                });
                ui.add_space(8.0);
            }
            for src in sources {
                let sid = src["id"].as_str().unwrap_or("").to_string();
                let is_default = src["default"].as_bool() == Some(true);
                let invalid = src["invalid"].as_bool() == Some(true);
                let (title, sub) = format_payment_source(src);
                card_frame(t).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(bold(&title).size(15.0).color(t.header_primary));
                                if is_default {
                                    ui.add_space(6.0);
                                    status_pill(ui, "Default", GREEN);
                                }
                                if invalid {
                                    ui.add_space(6.0);
                                    status_pill(ui, "Invalid", t.danger);
                                }
                            });
                            if !sub.is_empty() {
                                ui.label(RichText::new(&sub).size(13.0).color(t.text_muted));
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !busy && !sid.is_empty() {
                                if danger_outline_button(ui, "Remove").clicked() {
                                    confirm_del = Some(sid.clone());
                                }
                                if !is_default && !invalid && compact_btn(ui, t, "Set as Default").clicked() {
                                    do_set_default = Some(sid.clone());
                                }
                            }
                        });
                    });
                    if confirm_del.as_deref() == Some(sid.as_str()) {
                        ui.add_space(10.0);
                        Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(0xda, 0x37, 0x3c, 24))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0xda, 0x37, 0x3c, 110)))
                            .rounding(8.0)
                            .inner_margin(Margin::same(12.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new(format!("Remove {title} from your account?")).size(13.5).color(t.header_primary));
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    if danger_solid_button(ui, "Remove Payment Method").clicked() {
                                        do_delete = Some(sid.clone());
                                    }
                                    if secondary_button(ui, t, "Cancel").clicked() {
                                        confirm_del = None;
                                    }
                                });
                            });
                    }
                });
                ui.add_space(8.0);
            }
        }

        ui.data_mut(|d| match confirm_del {
            Some(v) => d.insert_temp(del_src_id, v),
            None => d.remove::<String>(del_src_id),
        });

        if let Some(sid) = do_set_default {
            self.api("us:pay-src-mutate", reqwest::Method::PATCH, format!("/users/@me/billing/payment-sources/{sid}"), Some(json!({ "default": true })));
        } else if let Some(sid) = do_delete {
            self.api("us:pay-src-mutate", reqwest::Method::DELETE, format!("/users/@me/billing/payment-sources/{sid}"), None);
        }

        ui.add_space(4.0);
        if secondary_button(ui, t, "Add Payment Method on discord.com").clicked() {
            self.open_discord(ui, "add a payment method");
        }

        section(ui, t, 1, "Transaction History");
        ui.horizontal(|ui| {
            ui.label(RichText::new("Click any transaction to view receipt details.").size(13.5).color(t.text_muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.demo && compact_btn(ui, t, "Refresh").clicked() {
                    self.api("us:payments", reqwest::Method::GET, "/users/@me/billing/payments?limit=30", None);
                }
            });
        });
        ui.add_space(8.0);

        let mut expanded: Option<String> = ui.data(|d| d.get_temp(expanded_pay_id));
        if let Some(payments) = self.billing_list(ui, t, "us:payments", "/users/@me/billing/payments?limit=30") {
            if payments.is_empty() {
                note(ui, t, "You have no past payments.");
            } else {
                Frame::none()
                    .fill(overlay(0.03))
                    .stroke(Stroke::new(1.0_f32, t.border_subtle))
                    .rounding(8.0)
                    .inner_margin(Margin::symmetric(14.0, 6.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (idx, pay) in payments.iter().enumerate() {
                            let pid = pay["id"].as_str().unwrap_or("").to_string();
                            let what = pay["description"]
                                .as_str()
                                .filter(|d| !d.is_empty())
                                .or(pay["sku"]["name"].as_str())
                                .unwrap_or("Payment");
                            let date = pay["created_at"].as_str().map(long_date).unwrap_or_default();
                            let currency = pay["currency"].as_str().unwrap_or("");
                            let amount_minor = pay["amount"].as_i64().unwrap_or(0);
                            let tax_minor = pay["tax"].as_i64().unwrap_or(0);
                            let refunded_minor = pay["amount_refunded"].as_i64().unwrap_or(0);
                            let amount = money(amount_minor, currency);
                            let (state, color) = match pay["status"].as_u64().unwrap_or(1) {
                                0 => ("Pending", t.text_muted),
                                1 if refunded_minor > 0 => ("Refunded", AMBER),
                                1 => ("", GREEN),
                                2 => ("Failed", t.danger),
                                3 => ("Reversed", AMBER),
                                4 => ("Refunded", AMBER),
                                _ => ("Cancelled", t.text_muted),
                            };
                            let is_open = !pid.is_empty() && expanded.as_deref() == Some(pid.as_str());

                            let row_resp = ui
                                .horizontal(|ui| {
                                    ui.set_height(46.0);
                                    ui.vertical(|ui| {
                                        ui.add_space(5.0);
                                        ui.label(RichText::new(what).font(medium(14.5)).color(t.header_primary));
                                        ui.label(RichText::new(&date).size(12.5).color(t.text_muted));
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(RichText::new(if is_open { "▾" } else { "▸" }).size(12.0).color(t.text_muted));
                                        ui.add_space(6.0);
                                        ui.label(RichText::new(&amount).font(medium(14.5)).color(t.header_primary));
                                        if !state.is_empty() {
                                            ui.add_space(8.0);
                                            status_pill(ui, state, color);
                                        }
                                    });
                                })
                                .response
                                .interact(Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if row_resp.clicked() && !pid.is_empty() {
                                expanded = if is_open { None } else { Some(pid.clone()) };
                            }

                            if is_open {
                                Frame::none()
                                    .fill(Color32::from_black_alpha(32))
                                    .rounding(6.0)
                                    .inner_margin(Margin::symmetric(12.0, 10.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        let src_label = pay["payment_source"]
                                            .as_object()
                                            .map(|_| format_payment_source(&pay["payment_source"]).0)
                                            .or_else(|| {
                                                let sid = pay["payment_source_id"].as_str()?;
                                                sources.as_ref()?.iter().find(|s| s["id"].as_str() == Some(sid)).map(|s| format_payment_source(s).0)
                                            })
                                            .unwrap_or_else(|| "Account / Other".into());
                                        Grid::new(("pay_det", &pid)).num_columns(2).spacing(vec2(24.0, 4.0)).show(ui, |ui| {
                                            ui.label(RichText::new("Payment ID").size(12.5).color(t.text_muted));
                                            ui.label(RichText::new(&pid).size(12.5).color(t.text_normal));
                                            ui.end_row();
                                            ui.label(RichText::new("Payment Method").size(12.5).color(t.text_muted));
                                            ui.label(RichText::new(&src_label).size(12.5).color(t.text_normal));
                                            ui.end_row();
                                            if tax_minor > 0 {
                                                ui.label(RichText::new("Subtotal").size(12.5).color(t.text_muted));
                                                ui.label(RichText::new(money(amount_minor - tax_minor, currency)).size(12.5).color(t.text_normal));
                                                ui.end_row();
                                                ui.label(RichText::new("Tax").size(12.5).color(t.text_muted));
                                                ui.label(RichText::new(money(tax_minor, currency)).size(12.5).color(t.text_normal));
                                                ui.end_row();
                                            }
                                            if refunded_minor > 0 {
                                                ui.label(RichText::new("Refunded").size(12.5).color(t.text_muted));
                                                ui.label(RichText::new(money(refunded_minor, currency)).size(12.5).color(AMBER));
                                                ui.end_row();
                                            }
                                        });
                                        ui.add_space(6.0);
                                        if compact_btn(ui, t, "Copy Payment ID").clicked() {
                                            ui.ctx().copy_text(pid.clone());
                                            self.toast("Payment ID copied.", false);
                                        }
                                    });
                                ui.add_space(6.0);
                            }

                            if idx + 1 < payments.len() {
                                let y = ui.cursor().top();
                                ui.painter().hline(pos2(ui.max_rect().left(), y).x..=ui.max_rect().right(), y, Stroke::new(1.0_f32, t.border_subtle));
                            }
                        }
                    });
            }
        }
        ui.data_mut(|d| match expanded {
            Some(v) => d.insert_temp(expanded_pay_id, v),
            None => d.remove::<String>(expanded_pay_id),
        });
    }
}
