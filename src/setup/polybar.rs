use super::{Position, shell_quote};
use crate::Result;

const MODULE: &str = "mouse-battery";
const GROUPS: [&str; 3] = ["modules-left", "modules-center", "modules-right"];

pub struct Config<'a> {
    lines: Vec<&'a str>,
    bars: Vec<(&'a str, usize, usize)>,
    module_exec: Option<usize>,
}

impl<'a> Config<'a> {
    pub fn parse(source: &'a str) -> Result<Self> {
        let lines: Vec<_> = source.split_inclusive('\n').collect();
        let sections: Vec<_> = lines
            .iter()
            .enumerate()
            .filter_map(|(line, text)| {
                let (name, _) = text.trim().strip_prefix('[')?.split_once(']')?;
                Some((line, name))
            })
            .collect();
        let mut bars = Vec::new();
        let mut module_exec = None;
        for (index, &(line, name)) in sections.iter().enumerate() {
            let end = sections
                .get(index + 1)
                .map_or(lines.len(), |(line, _)| *line);
            if let Some(name) = name.strip_prefix("bar/") {
                bars.push((name, line + 1, end));
            } else if name.strip_prefix("module/") == Some(MODULE) {
                if module_exec.is_some() {
                    return Err("More than one [module/mouse-battery] section was found.".into());
                }
                let mut commands = (line + 1..end)
                    .filter(|&i| setting(lines[i]).is_some_and(|(key, _)| key == "exec"));
                module_exec = commands.next();
                if module_exec.is_none() || commands.next().is_some() {
                    return Err(
                        "The existing Polybar mouse-battery section needs a single exec setting."
                            .into(),
                    );
                }
            }
        }
        if bars.is_empty() {
            return Err("No [bar/...] section found in this Polybar file.".into());
        }
        Ok(Self {
            lines,
            bars,
            module_exec,
        })
    }

    pub fn labels(&self) -> Vec<String> {
        self.bars
            .iter()
            .map(|(name, _, _)| (*name).into())
            .collect()
    }

    pub fn edit(&self, index: usize, position: Position, binary: &str) -> Result<String> {
        let (name, start, end) = self.bars[index];
        let target = GROUPS[position as usize];
        let mut result: Vec<String> = self.lines.iter().map(|line| (*line).into()).collect();
        let newline = if self.lines.iter().any(|line| line.ends_with("\r\n")) {
            "\r\n"
        } else {
            "\n"
        };
        let mut target_seen = false;
        let mut inherits = false;
        for (line, text) in result.iter_mut().enumerate().take(end).skip(start) {
            let Some((key, value)) = setting(self.lines[line]) else {
                continue;
            };
            if key == "inherit" || matches!(key, "include-file" | "include-directory") {
                inherits = true;
            }
            if !GROUPS.contains(&key) {
                continue;
            }
            if value.contains(['$', '\\', ';', '#', '"', '\'']) {
                if key == target || value.contains(MODULE) {
                    return Err(format!("Bar {name} uses a reference or inline syntax in {key}. Add the module beside the actual list.").into());
                }
                continue;
            }
            let mut modules: Vec<_> = value.split_whitespace().collect();
            let original_len = modules.len();
            let mut seen = false;
            modules.retain(|module| {
                if *module != MODULE {
                    return true;
                }
                let keep = key == target && !seen;
                seen = true;
                keep
            });
            if key == target {
                if target_seen {
                    return Err(format!("Bar {name} defines {target} more than once.").into());
                }
                target_seen = true;
                if !seen {
                    modules.push(MODULE);
                }
            }
            if original_len != modules.len() {
                update_setting(text, &modules.join(" "));
            }
        }
        if !target_seen && inherits {
            return Err(format!("Bar {name} can inherit {target}. Add the module in the file that defines that list.").into());
        }
        if let Some(line) = self.module_exec {
            update_setting(
                &mut result[line],
                &format!("{} --text", shell_quote(binary)),
            );
        }
        if !target_seen {
            result.insert(start, format!("{target} = {MODULE}{newline}"));
            if !result[start - 1].ends_with('\n') {
                result[start - 1].push_str(newline);
            }
        }

        if self.module_exec.is_some() {
            return Ok(result.concat());
        }
        Ok(format!(
            "{}{newline}{newline}{}",
            result.concat().trim_end_matches(['\r', '\n']),
            snippet(binary).replace('\n', newline)
        ))
    }
}

fn update_setting(line: &mut String, value: &str) {
    let (_, rest) = line.split_once('=').expect("already parsed as a setting");
    let start = line.len() - rest.trim_start_matches([' ', '\t']).len();
    let end = line.trim_end().len().max(start);
    line.replace_range(start..end, value);
}

fn setting(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.starts_with([';', '#']) {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.trim()))
}

pub fn snippet(binary: &str) -> String {
    format!(
        "[module/{MODULE}]\ntype = custom/script\nexec = {} --text\ninterval = 5\n",
        shell_quote(binary)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_a_single_existing_section_without_reformatting_other_lines() {
        let original = "[bar/main]\r\n[module/mouse-battery] ; widget\r\n  exec=old";
        let edited = Config::parse(original)
            .unwrap()
            .edit(0, Position::Center, "/tmp/a")
            .unwrap();
        assert_eq!(
            edited,
            "[bar/main]\r\nmodules-center = mouse-battery\r\n[module/mouse-battery] ; widget\r\n  exec='/tmp/a' --text"
        );
        assert_eq!(
            edited,
            Config::parse(&edited)
                .unwrap()
                .edit(0, Position::Center, "/tmp/a")
                .unwrap()
        );
    }

    #[test]
    fn rejects_ambiguous_module_definitions_and_unsafe_moves() {
        for module in [
            "[module/mouse-battery]\nexec=a\nexec=b",
            "[module/mouse-battery]\nexec=a\n[module/mouse-battery]\nexec=b",
            "[module/mouse-battery]\n[module/other]\nexec=b",
        ] {
            assert!(Config::parse(&format!("[bar/main]\n{module}")).is_err());
        }
        let source = "[bar/main]\nmodules-left = mouse-battery ${other.modules}";
        assert!(
            Config::parse(source)
                .unwrap()
                .edit(0, Position::Right, "a")
                .is_err()
        );
    }

    #[test]
    fn moves_a_module_in_only_the_selected_bar() {
        let original = "; Comment\n[bar/main]\nmodules-left = first mouse-battery\nmodules-right = clock\n[bar/second]\nmodules-right = other\n";
        let edited = Config::parse(original)
            .unwrap()
            .edit(0, Position::Right, "/tmp/a b")
            .unwrap();
        assert!(edited.starts_with("; Comment\n[bar/main]\nmodules-left = first\nmodules-right = clock mouse-battery\n[bar/second]\nmodules-right = other\n"));
        assert_eq!(
            edited,
            Config::parse(&edited)
                .unwrap()
                .edit(0, Position::Right, "/tmp/a b")
                .unwrap()
        );
    }
}
