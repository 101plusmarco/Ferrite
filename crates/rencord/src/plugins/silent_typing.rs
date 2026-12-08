//! Port of Vencord's SilentTyping: stops the client from sending typing
//! indicators to Discord.

use crate::{Cx, Plugin, PluginMeta};
use discord::model::Id;

pub struct SilentTyping;

impl Plugin for SilentTyping {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: "SilentTyping",
            name: "SilentTyping",
            description: "Prevents sending typing indicators so others don't see when you're typing.",
            authors: &["Ferrite", "DevModee"],
            vencord_equivalent: Some("SilentTyping"),
            default_enabled: false,
        }
    }

    fn typing(&mut self, _cx: &Cx, _channel: Id) -> bool {
        false
    }
}
