//! Port of Vencord's TextReplace: replaces text or regex patterns in your
//! outgoing messages before they're sent.

use crate::{Cx, Plugin, PluginMeta, SettingDef};
use discord::model::{Id, OutgoingMessage};
use regex::RegexBuilder;

pub struct TextReplace;

fn parse_rule(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with("//") {
        return None;
    }
    let (find, replace) = line.split_once("=>")?;
    let find = find.trim();
    if find.is_empty() {
        return None;
    }
    // strip one leading space after `=>` so `foo => bar` replaces with `bar`
    let replace = replace.strip_prefix(' ').unwrap_or(replace);
    Some((find, replace))
}

fn apply_rules(mut text: String, string_rules: &str, regex_rules: &str) -> String {
    for line in string_rules.lines() {
        if let Some((find, replace)) = parse_rule(line) {
            text = text.replace(find, replace);
        }
    }
    for line in regex_rules.lines() {
        if let Some((pattern, replace)) = parse_rule(line) {
            if let Ok(re) = RegexBuilder::new(pattern).size_limit(256 * 1024).build() {
                text = re.replace_all(&text, replace).into_owned();
            }
        }
    }
    text
}

impl Plugin for TextReplace {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: "TextReplace",
            name: "TextReplace",
            description: "Automatically replaces text in your messages before they're sent using custom rules.",
            authors: &["Ferrite", "DevModee"],
            vencord_equivalent: Some("TextReplace"),
            default_enabled: false,
        }
    }

    fn settings(&self) -> Vec<SettingDef> {
        vec![
            SettingDef::text(
                "stringRules",
                "String rules",
                "One per line: `find => replace`.",
                "shrug => ¯\\_(ツ)_/¯",
                true,
            ),
            SettingDef::text(
                "regexRules",
                "Regex rules",
                "One per line: `pattern => replacement` (supports $1, $2 capture groups).",
                "\\b(teh)\\b => the",
                true,
            ),
            SettingDef::bool(
                "replaceEdits",
                "Apply to edits",
                "Also run replacement rules when editing a message.",
                false,
            ),
        ]
    }

    fn before_send(&mut self, cx: &Cx, msg: &mut OutgoingMessage) -> bool {
        let s = cx.settings.text("stringRules");
        let r = cx.settings.text("regexRules");
        if !s.is_empty() || !r.is_empty() {
            msg.content = apply_rules(std::mem::take(&mut msg.content), &s, &r);
        }
        true
    }

    fn before_edit(&mut self, cx: &Cx, _channel: Id, content: &mut String) -> bool {
        if cx.settings.bool("replaceEdits") {
            let s = cx.settings.text("stringRules");
            let r = cx.settings.text("regexRules");
            if !s.is_empty() || !r.is_empty() {
                *content = apply_rules(std::mem::take(content), &s, &r);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_strings_and_regex() {
        let out = apply_rules(
            "shrug teh cat".into(),
            "shrug => ¯\\_(ツ)_/¯",
            r"\bteh\b => the",
        );
        assert_eq!(out, "¯\\_(ツ)_/¯ the cat");
    }

    #[test]
    fn ignores_comments_and_invalid_regex() {
        let out = apply_rules(
            "hello world".into(),
            "// comment\nworld => ferrite",
            "[unclosed => nope",
        );
        assert_eq!(out, "hello ferrite");
    }
}
