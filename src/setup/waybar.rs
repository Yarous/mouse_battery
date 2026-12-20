use jsonc_parser::{
    ParseOptions,
    cst::{CstInputValue, CstObject, CstRootNode},
};
use serde_json::json;

use super::{Position, shell_quote};
use crate::Result;

const MODULE: &str = "custom/mouse-battery";
const GROUPS: [&str; 3] = ["modules-left", "modules-center", "modules-right"];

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
        let target = GROUPS[position as usize];
        for &index in indexes {
            let bar = &self.bars[index];
            check_unique(bar, |name| GROUPS.contains(&name) || name == MODULE)?;
            for group in GROUPS {
                if bar.get(group).is_some() && bar.array_value(group).is_none() {
                    return Err(format!("Bar {} has a non-array {group}.", index + 1).into());
                }
            }
            if bar.get("include").is_some() && bar.get(target).is_none() {
                return Err(format!("Bar {} may inherit {target} from an include. Select the included config or add the module there.", index + 1).into());
            }
            let command = format!("{} --waybar", shell_quote(binary));
            if let Some(module) = bar.get(MODULE) {
                let obj = module
                    .object_value()
                    .ok_or("The existing Waybar module is not an object.")?;
                check_unique(&obj, |name| {
                    matches!(name, "exec" | "return-type" | "interval")
                })?;
                for (key, value) in settings(&command) {
                    if let Some(property) = obj.get(&key) {
                        if key == "exec" || key == "return-type" {
                            property.set_value(value);
                        }
                    } else {
                        obj.append(&key, value);
                    }
                }
            } else {
                bar.append(MODULE, CstInputValue::Object(settings(&command)));
            }

            let mut in_target = false;
            for group in GROUPS {
                if let Some(array) = bar.array_value(group) {
                    for node in array.elements() {
                        let Some(item) = node.as_string_lit() else {
                            continue;
                        };
                        if item.decoded_value().ok().as_deref() == Some(MODULE) {
                            if target != group || in_target {
                                item.remove();
                            } else {
                                in_target = true;
                            }
                        }
                    }
                }
            }
            if !in_target {
                bar.array_value_or_create(target)
                    .unwrap()
                    .append(CstInputValue::String(MODULE.into()));
            }
        }
        Ok(self.doc.to_string())
    }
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

fn settings(command: &str) -> Vec<(String, CstInputValue)> {
    vec![
        ("exec".into(), CstInputValue::String(command.into())),
        ("return-type".into(), CstInputValue::String("json".into())),
        ("interval".into(), CstInputValue::Number("5".into())),
    ]
}

pub fn snippet(binary: &str) -> String {
    json!({"modules-right": [MODULE], (MODULE): {
        "exec": format!("{} --waybar", shell_quote(binary)), "return-type": "json", "interval": 5
    }})
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn rejects_duplicate_layout_and_command_keys_in_selected_bars_only() {
        for conflicting in [
            r#"{ "modules-right": [], "modules-right": ["clock"] }"#,
            r#"{ "custom/mouse-battery": { "exec": "a", "exec": "b" } }"#,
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
