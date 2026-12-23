use super::{Position, panel_command_streams, shell_quote};
use crate::Result;

const MODULE: &str = "mouse-battery";
const OUTPUT: &str = " --text";

struct ModuleCommand {
    line: usize,
    watch: bool,
}

pub struct Config<'a> {
    lines: Vec<&'a str>,
    bars: Vec<(&'a str, usize, usize)>,
    module_exec: Option<ModuleCommand>,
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
                module_exec = Some(module_command(&lines, line + 1..end)?);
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
        if self.bars.iter().filter(|bar| bar.0 == name).count() > 1 {
            return Err(format!("More than one [bar/{name}] section was found.").into());
        }
        let target = position.group();
        let mut result: Vec<String> = self.lines.iter().map(|line| (*line).into()).collect();
        let newline = if self.lines.iter().any(|line| line.ends_with("\r\n")) {
            "\r\n"
        } else {
            "\n"
        };
        let mut groups = std::collections::HashSet::new();
        let mut inherits = false;
        for (line, text) in result.iter_mut().enumerate().take(end).skip(start) {
            let Some((key, value)) = setting(self.lines[line]) else {
                continue;
            };
            if key == "inherit" || matches!(key, "include-file" | "include-directory") {
                inherits = true;
            }
            if !Position::GROUPS.contains(&key) {
                continue;
            }
            if !groups.insert(key) {
                return Err(format!("Bar {name} defines {key} more than once.").into());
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
            if key == target && !seen {
                modules.push(MODULE);
            }
            if original_len != modules.len() {
                update_setting(text, &modules.join(" "));
            }
        }
        if let Some(module) = &self.module_exec {
            update_setting(&mut result[module.line], &command(binary, module.watch));
        }
        if !groups.contains(target) {
            if inherits {
                return Err(format!("Bar {name} can inherit {target}. Add the module in the file that defines that list.").into());
            }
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

fn module_command(lines: &[&str], section: std::ops::Range<usize>) -> Result<ModuleCommand> {
    let mut command = None;
    let mut tail = None;
    let mut has_type = false;
    for line in section {
        match setting(lines[line]) {
            Some(("exec", value)) if command.is_none() => command = Some((line, value)),
            Some(("tail", value)) if tail.is_none() => tail = Some(value),
            Some(("type", "custom/script" | "\"custom/script\"")) if !has_type => has_type = true,
            Some(("exec" | "type" | "tail", _)) => {
                return Err("Conflicting settings in [module/mouse-battery]. Expected one custom/script module with a single exec setting.".into());
            }
            _ => {}
        }
    }
    let (line, value) = command.ok_or("Missing exec setting in [module/mouse-battery].")?;
    // Without tail, Polybar waits for exit. Don't turn a polling module into a stream.
    let tail = tail
        .unwrap_or("false")
        .trim_matches('"')
        .to_ascii_lowercase();
    if tail.contains('$') {
        return Err("The Polybar tail setting is a reference. Set the command manually.".into());
    }
    let command = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(value)
        .replace("\\\\", "\\");
    let watch = panel_command_streams(&command, OUTPUT)?
        && matches!(tail.as_str(), "true" | "yes" | "on" | "1");
    Ok(ModuleCommand { line, watch })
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

fn command(binary: &str, watch: bool) -> String {
    // Polybar consumes a level of backslash escaping before invoking the shell.
    let quoted = shell_quote(binary).replace('\\', "\\\\");
    if watch {
        format!("exec {quoted} --watch{OUTPUT}")
    } else {
        format!("{quoted}{OUTPUT}")
    }
}

pub fn snippet(binary: &str) -> String {
    format!(
        "[module/{MODULE}]\ntype = custom/script\nexec = {}\ntail = true\ninterval = 5\n",
        command(binary, true)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_module_streams_and_stays_continuous_when_moved() {
        let binary = "/tmp/a's bin";
        let source = "[bar/main]\r\n";
        let edited = Config::parse(source)
            .unwrap()
            .edit(0, Position::Right, binary)
            .unwrap();
        assert!(edited.ends_with(&snippet(binary).replace('\n', "\r\n")));
        assert!(edited.contains(r"exec = exec '/tmp/a'\\''s bin' --watch --text"));
        assert!(edited.contains("tail = true\r\ninterval = 5\r\n"));
        let config = Config::parse(&edited).unwrap();
        assert_eq!(config.edit(0, Position::Right, binary).unwrap(), edited);
        let moved = config.edit(0, Position::Left, "/new").unwrap();
        assert!(moved.contains("exec = exec '/new' --watch --text"));
        assert!(moved.contains("modules-left = mouse-battery"));
    }

    #[test]
    fn preserves_custom_polling_and_never_streams_without_tail() {
        for command in ["old --text", "old --watch --text"] {
            let source = format!(
                "[bar/main]\nmodules-left = mouse-battery\n[module/mouse-battery]\nexec = {command}\ntail = false\ninterval = 45\nexec-if = check\n"
            );
            let edited = Config::parse(&source)
                .unwrap()
                .edit(0, Position::Left, "/new")
                .unwrap();
            assert_eq!(edited, source.replace(command, "'/new' --text"));
        }
    }

    #[test]
    fn preserves_tail_settings_when_updating_the_executable() {
        let source = "[bar/main]\nmodules-left = mouse-battery\n[module/mouse-battery]\nexec = exec '/old' --watch --text\ntail = \"Yes\"\ninterval = 30\n";
        let edited = Config::parse(source)
            .unwrap()
            .edit(0, Position::Left, "/new")
            .unwrap();
        assert_eq!(edited, source.replace("/old", "/new"));
    }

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
            "[module/mouse-battery]\ntype=custom/ipc\nexec=a",
            "[module/mouse-battery]\ntype=custom/script\ntype=custom/script\nexec=a",
            "[module/mouse-battery]\ntail=true\ntail=false\nexec=a",
            "[module/mouse-battery]\nexec=${other.command}",
            "[module/mouse-battery]\nexec=old --text | sed s/Mouse/M/",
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
    fn rejects_repeated_sections_and_lists_only_in_the_selected_bar() {
        for conflict in [
            "[bar/main]\n[bar/main]\n",
            "[bar/main]\nmodules-left = mouse-battery\nmodules-left = clock\n",
        ] {
            let source = format!("{conflict}[bar/other]\n");
            let config = Config::parse(&source).unwrap();
            assert!(config.edit(0, Position::Right, "a").is_err());
            let last = config.labels().len() - 1;
            let edited = config.edit(last, Position::Right, "a").unwrap();
            assert!(edited.starts_with(conflict));
        }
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
