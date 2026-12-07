use super::{Position, shell_quote};
use crate::battery;

const MODULE: &str = "mouse-battery";
const GROUPS: [&str; 3] = ["modules-left", "modules-center", "modules-right"];

pub struct Config<'a> {
    lines: Vec<&'a str>,
    bars: Vec<(&'a str, usize, usize)>,
}

impl<'a> Config<'a> {
    pub fn parse(source: &'a str) -> battery::Result<Self> {
        let lines: Vec<_> = source.split_inclusive('\n').collect();
        let sections: Vec<_> = lines
            .iter()
            .enumerate()
            .filter_map(|(line, text)| {
                let (name, _) = text.trim().strip_prefix('[')?.split_once(']')?;
                Some((line, name))
            })
            .collect();
        let bars: Vec<_> = sections
            .iter()
            .enumerate()
            .filter_map(|(index, &(line, name))| {
                let end = sections
                    .get(index + 1)
                    .map_or(lines.len(), |(line, _)| *line);
                Some((name.strip_prefix("bar/")?, line + 1, end))
            })
            .collect();
        if bars.is_empty() {
            return Err("No [bar/...] section found in this Polybar file.".into());
        }
        Ok(Self { lines, bars })
    }

    pub fn labels(&self) -> Vec<String> {
        self.bars
            .iter()
            .map(|(name, _, _)| (*name).into())
            .collect()
    }

    pub fn edit(&self, index: usize, position: Position, binary: &str) -> battery::Result<String> {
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
            if value.contains('$')
                || value.contains('\\')
                || value.contains(';')
                || value.contains('#')
            {
                if key == target {
                    return Err(format!("Bar {name} uses a reference or inline syntax in {target}. Add the module beside the actual list.").into());
                }
                continue;
            }
            let mut modules: Vec<_> = value.split_whitespace().collect();
            let present = modules.contains(&MODULE);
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
                if !present {
                    modules.push(MODULE);
                }
            }
            if present || key == target {
                let (leading, _) = self.lines[line].split_once('=').unwrap();
                let eol = if self.lines[line].ends_with('\n') {
                    newline
                } else {
                    ""
                };
                *text = format!("{leading}= {}{eol}", modules.join(" "));
            }
        }
        if !target_seen && inherits {
            return Err(format!("Bar {name} can inherit {target}. Add the module in the file that defines that list.").into());
        }
        if !target_seen {
            result.insert(start, format!("{target} = {MODULE}{newline}"));
            if !result[start - 1].ends_with('\n') {
                result[start - 1].push_str(newline);
            }
        }

        let module_header = format!("[module/{MODULE}]");
        if let Some(index) = self
            .lines
            .iter()
            .position(|line| line.trim() == module_header)
        {
            let shift = usize::from(!target_seen && start <= index);
            let section = result[index + shift + 1..]
                .iter_mut()
                .take_while(|line| !line.trim_start().starts_with('['));
            for line in section {
                if setting(line).is_some_and(|(key, _)| key == "exec") {
                    *line = format!("exec = {} --text{newline}", shell_quote(binary));
                    return Ok(result.concat());
                }
            }
            return Err(
                "Existing Polybar mouse-battery section has no editable exec setting.".into(),
            );
        }
        Ok(format!(
            "{}{newline}{newline}{}",
            result.concat().trim_end_matches(['\r', '\n']),
            snippet(binary).replace('\n', newline)
        ))
    }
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
