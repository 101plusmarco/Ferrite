//! Port of Vencord's NoReplyMention: turns off reply pings by default, with an
//! optional exception list of user IDs.

use crate::{Entry, Plugin, PluginMeta, SettingDef};
use discord::model::Id;

pub struct NoReplyMention;

/// Whether replying to `author` should default to pinging them.
pub fn should_mention(entry: &Entry, author: Id) -> bool {
    let listed = entry.settings.list("userList").iter().any(|s| s.parse::<u64>().ok() == Some(author.0));
    let ping_listed = entry.settings.bool("shouldPingListed");
    if ping_listed { listed } else { !listed }
}

impl Plugin for NoReplyMention {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: "NoReplyMention",
            name: "NoReplyMention",
            description: "Replies start with \"@\" off, so they don't ping the author unless you turn it on.",
            authors: &["Ferrite", "DevModee"],
            vencord_equivalent: Some("NoReplyMention"),
            default_enabled: false,
        }
    }

    fn settings(&self) -> Vec<SettingDef> {
        vec![
            SettingDef::text(
                "userList",
                "User IDs",
                "Comma or newline separated user IDs to make an exception for.",
                "123456789012345678",
                true,
            ),
            SettingDef::bool(
                "shouldPingListed",
                "Ping listed users",
                "When on, listed users are still pinged while everyone else isn't. When off, only listed users have pings disabled.",
                true,
            ),
        ]
    }
}
