use jsonc_parser::{
    ParseOptions,
    cst::{CstInputValue, CstObject, CstRootNode},
};
use serde_json::json;

use super::{Position, panel_command_streams, shell_quote};
use crate::Result;

const MODULE: &str = "custom/mouse-battery";
const OUTPUT: &str = " --waybar";

pub struct Config {
    doc: CstRootNode,
    bars: Vec<CstObject>,
}

impl Config {
    pub fn parse(source: &str) -> Result<Self> {
        let doc = CstRootNode::parse(source, &ParseOptions::default())?;
        let bars = if let Some(root) = doc.object_value() {
            vec![root]
        } else if let Some(array) = doc.array_value() {
            array
                .elements()
                .iter()
                .map(|node| node.as_object().ok_or("A Waybar entry is not an object."))
                .collect::<std::result::Result<_, _>>()?
        } else {
            return Err("Expected a Waybar JSONC object or array.".into());
        };
        if bars.is_empty() {
            return Err("The Waybar config has no bar entries.".into());
        }
        Ok(Self { doc, bars })
    }

    pub fn labels(&self) -> Vec<String> {
        self.bars
            .iter()
            .enumerate()
            .map(|(index, bar)| {
                let detail = ["name", "output", "position"]
                    .iter()
                    .filter_map(|key| {
                        let value = bar.get(key)?.value()?.to_string();
                        Some(format!("{key} {value}"))
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                if detail.is_empty() {
                    format!("Bar {}", index + 1)
                } else {
                    format!("Bar {} ({detail})", index + 1)
                }
            })
            .collect()
    }

    pub fn edit(self, indexes: &[usize], position: Position, binary: &str) -> Result<String> {
        let target = position.group();
        for &index in indexes {
            let bar = &self.bars[index];
            check_unique(bar, |name| {
                Position::GROUPS.contains(&name) || name == MODULE
            })?;
            if bar.get("include").is_some() && bar.get(target).is_none() {
                return Err(format!("Bar {} may inherit {target} from an include. Select the included config or add the module there.", index + 1).into());
            }
            if let Some(module) = bar.get(MODULE) {
                let obj = module
                    .object_value()
                    .ok_or("The existing Waybar module is not an object.")?;
                update_module(&obj, binary)?;
            } else {
                bar.append(
                    MODULE,
                    CstInputValue::Object(vec![
                        ("exec".into(), watch_command(binary).into()),
                        ("return-type".into(), "json".into()),
                        ("restart-interval".into(), 5.into()),
                    ]),
                );
            }

            place_module(bar, target, index + 1)?;
        }
        Ok(self.doc.to_string())
    }
}

fn place_module(bar: &CstObject, target: &str, number: usize) -> Result<()> {
    let mut in_target = false;
    for group in Position::GROUPS {
        let Some(property) = bar.get(group) else {
            continue;
        };
        let array = property
            .array_value()
            .ok_or_else(|| format!("Bar {number} has a non-array {group}."))?;
        // Removing a JSONC element can also remove adjacent comments.
        let children = array.children();
        for item in children.iter().filter_map(|node| node.as_string_lit()) {
            if item.decoded_value().ok().as_deref() != Some(MODULE) {
                continue;
            }
            if target == group && !in_target {
                in_target = true;
            } else {
                item.remove();
            }
        }
        if children
            .iter()
            .any(|node| node.is_comment() && node.parent().is_none())
        {
            return Err(format!("Moving the module would remove a comment in bar {number}, {group}. Move it manually.").into());
        }
    }
    if !in_target {
        bar.array_value_or_create(target)
            .ok_or("Expected an array for the selected Waybar section.")?
            .append(CstInputValue::String(MODULE.into()));
    }
    Ok(())
}

// CstObject::get returns the first matching key. With duplicates the bar may
// use a different value, leaving the edited setting ineffective.
fn check_unique(object: &CstObject, relevant: impl Fn(&str) -> bool) -> Result<()> {
    let mut seen = std::collections::HashSet::new();
    for property in object.properties() {
        if let Some(name) = property.decoded_name()
            && relevant(&name)
            && !seen.insert(name.clone())
        {
            return Err(format!("Waybar defines {name} more than once in the same object.").into());
        }
    }
    Ok(())
}

fn watch_command(binary: &str) -> String {
    format!("exec {} --watch{OUTPUT}", shell_quote(binary))
}

fn update_module(module: &CstObject, binary: &str) -> Result<()> {
    check_unique(module, |name| {
        matches!(
            name,
            "exec" | "return-type" | "interval" | "signal" | "restart-interval"
        )
    })?;
    // Waybar waits for the command to finish in interval and signal modes.
    // Keep those modes, even when setup is run again with a new binary path.
    let scheduled = module.get("interval").is_some() || module.get("signal").is_some();
    let restart = module.get("restart-interval").is_some();
    if scheduled && restart {
        return Err("Waybar restart-interval conflicts with interval or signal.".into());
    }
    let watch = if let Some(property) = module.get("exec") {
        let command = property
            .value()
            .and_then(|value| value.as_string_lit()?.decoded_value().ok())
            .ok_or("The Waybar exec setting is not a string.")?;
        panel_command_streams(&command, OUTPUT)? && !scheduled
    } else {
        false
    };
    let command = if watch {
        watch_command(binary)
    } else {
        format!("{}{OUTPUT}", shell_quote(binary))
    };
    for (key, value) in [("exec", command.as_str()), ("return-type", "json")] {
        if let Some(property) = module.get(key) {
            property.set_value(value.into());
        } else {
            module.append(key, value.into());
        }
    }
    if !scheduled && !restart && !watch {
        module.append("interval", 5.into());
    }
    Ok(())
}

pub fn snippet(binary: &str) -> String {
    json!({"modules-right": [MODULE], (MODULE): {
        "exec": watch_command(binary), "return-type": "json", "restart-interval": 5
    }})
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_module_streams_and_stays_continuous_when_moved() {
        let binary = "/tmp/a's bin";
        let edit = |source: &str, position, path| {
            Config::parse(source)
                .unwrap()
                .edit(&[0], position, path)
                .unwrap()
        };
        let edited = edit("{}", Position::Right, binary);
        let config: serde_json::Value = serde_json::from_str(&edited).unwrap();
        assert_eq!(
            config,
            serde_json::from_str::<serde_json::Value>(&snippet(binary)).unwrap()
        );
        assert_eq!(
            config[MODULE]["exec"],
            r"exec '/tmp/a'\''s bin' --watch --waybar"
        );
        assert_eq!(config[MODULE]["restart-interval"], 5);
        assert!(config[MODULE].get("interval").is_none());
        assert_eq!(edit(&edited, Position::Right, binary), edited);
        let moved = edit(&edited, Position::Left, "/new");
        assert!(moved.contains("exec '/new' --watch --waybar"));
        assert!(moved.contains("modules-left"));
    }

    #[test]
    fn leaves_custom_polling_and_signal_modes_in_place() {
        for setting in [
            r#""interval": 45"#,
            r#""interval": "once""#,
            r#""signal": 9"#,
        ] {
            let source = format!(r#"{{"{MODULE}": {{ "exec": "old", {setting} }} }}"#);
            let edited = Config::parse(&source)
                .unwrap()
                .edit(&[0], Position::Right, "/new")
                .unwrap();
            assert!(edited.contains("'/new' --waybar"));
            assert!(edited.contains(setting));
            assert!(!edited.contains("restart-interval"));
            assert_eq!(
                edited.contains("\"interval\""),
                setting.contains("\"interval\"")
            );
        }
    }

    #[test]
    fn preserves_comments_and_moves_the_module_without_duplication() {
        let original = r#"[
          { // Main monitor
            "modules-right": ["clock", "custom/mouse-battery",],
            "custom/mouse-battery": { "format": "{}", "exec": "old" },
          },
          { "name": "secondary", "modules-left": ["sway/workspaces"] },
        ]"#;
        let edited = Config::parse(original)
            .unwrap()
            .edit(&[0], Position::Left, "/home/some one/mouse-battery")
            .unwrap();
        assert!(edited.contains("// Main monitor"));
        assert!(edited.contains(r#"{ "name": "secondary", "modules-left": ["sway/workspaces"] }"#));
        assert!(edited.contains(r#""format": "{}""#));
        assert!(edited.contains("'/home/some one/mouse-battery' --waybar"));
        assert_eq!(edited.matches(MODULE).count(), 2);
        assert_eq!(
            edited,
            Config::parse(&edited)
                .unwrap()
                .edit(&[0], Position::Left, "/home/some one/mouse-battery")
                .unwrap()
        );
    }

    #[test]
    fn does_not_shadow_inherited_groups() {
        let config = Config::parse(r#"{ "include": ["shared.jsonc"] }"#).unwrap();
        assert!(config.edit(&[0], Position::Right, "mouse-battery").is_err());
    }

    #[test]
    fn declines_moves_that_would_delete_inline_comments() {
        let source = r#"{
            "modules-left": [
                "custom/mouse-battery", // This panel is for the laptop
                "clock"
            ]
        }"#;
        let config = Config::parse(source).unwrap();
        assert!(config.edit(&[0], Position::Right, "a").is_err());
        let config = Config::parse(source).unwrap();
        let edited = config.edit(&[0], Position::Left, "a").unwrap();
        assert!(edited.contains("// This panel is for the laptop"));
    }

    #[test]
    fn rejects_duplicate_layout_and_command_keys_in_selected_bars_only() {
        for conflicting in [
            r#"{ "modules-right": [], "modules-right": ["clock"] }"#,
            r#"{ "custom/mouse-battery": { "exec": "a", "exec": "b" } }"#,
            r#"{ "custom/mouse-battery": { "exec": 42 } }"#,
            r#"{ "custom/mouse-battery": { "exec": "old --waybar | jq ." } }"#,
            r#"{ "custom/mouse-battery": { "exec": "'hook' && 'old' --watch --waybar", "interval": 10 } }"#,
            r#"{ "custom/mouse-battery": { "interval": 5, "restart-interval": 5 } }"#,
            r#"{ "custom/mouse-battery": { "restart-interval": 5, "restart-interval": 15 } }"#,
        ] {
            let source = format!("[{{}}, {conflicting}]");
            let config = Config::parse(&source).unwrap();
            let edited = config.edit(&[0], Position::Right, "a").unwrap();
            assert!(edited.contains(conflicting));
            let config = Config::parse(&source).unwrap();
            assert!(config.edit(&[0, 1], Position::Right, "a").is_err());
        }
    }
}
