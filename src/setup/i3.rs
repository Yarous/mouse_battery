use super::{Position, shell_quote};
use crate::Result;

pub struct Config<'a> {
    source: &'a str,
    commands: Vec<(usize, &'a str, &'a str)>,
}

impl<'a> Config<'a> {
    pub fn parse(source: &'a str) -> Self {
        let mut commands = Vec::new();
        let mut bar = None;
        let mut depth = 0;
        for (index, line) in source.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with('#') {
                continue;
            }
            if let Some(name) = bar {
                if depth == 1
                    && let Some(command) = trimmed
                        .strip_prefix("status_command")
                        .filter(|rest| rest.starts_with(char::is_whitespace))
                {
                    commands.push((index, name, command.trim()));
                }
                if trimmed.ends_with('{') {
                    depth += 1;
                } else if trimmed == "}" {
                    depth -= 1;
                    if depth == 0 {
                        bar = None;
                    }
                }
            } else if let Some(name) =
                trimmed
                    .strip_suffix('{')
                    .map(str::trim)
                    .and_then(|opening| {
                        if opening == "bar" {
                            Some("")
                        } else {
                            opening.strip_prefix("bar ")
                        }
                    })
                && name.split_whitespace().count() <= 1
            {
                bar = Some(name);
                depth = 1;
            }
        }
        Self { source, commands }
    }

    pub fn labels(&self) -> Vec<String> {
        self.commands
            .iter()
            .map(|(line, name, command)| {
                let name = if name.is_empty() { "bar" } else { name };
                format!("{name} (line {}, {command})", line + 1)
            })
            .collect()
    }

    pub fn edit(&self, index: usize, position: Position, binary: &str) -> Result<String> {
        let (line, _, command) = self.commands[index];
        let side = position.name();
        let quoted = shell_quote(binary);
        let prefix = format!("{quoted} --i3bar-wrap ");
        let standalone = format!("{quoted} --i3bar");
        let next = if let Some(wrapped) = command.strip_prefix(&prefix) {
            let (_, existing_command) = wrapped
                .split_once(' ')
                .filter(|(side, cmd)| matches!(*side, "left" | "right") && !cmd.trim().is_empty())
                .ok_or("Malformed Mouse Battery status command.")?;
            format!("{prefix}{side} {existing_command}")
        } else if command == "-" || command.is_empty() {
            standalone
        } else if command == standalone
            || command == format!("{binary} --i3bar")
            || command == "mouse-battery --i3bar"
        {
            return Ok(self.source.into());
        } else if command.contains("--i3bar-wrap")
            || (command.contains("mouse-battery") && command.contains("--i3bar"))
        {
            return Err(
                "This bar already has an i3bar command. Check the command and path manually."
                    .into(),
            );
        } else {
            if command.contains(['\\', '$', '#', '{', '}']) {
                return Err("This status command contains config variables, escapes or inline syntax. Use the manual example for this bar.".into());
            }
            format!("{prefix}{side} {}", shell_quote(command))
        };
        if next == command {
            return Ok(self.source.into());
        }

        let mut lines: Vec<_> = self
            .source
            .split_inclusive('\n')
            .map(str::to_owned)
            .collect();
        let original = &lines[line];
        let indent = original.len() - original.trim_start().len();
        let newline = if original.ends_with("\r\n") {
            "\r\n"
        } else if original.ends_with('\n') {
            "\n"
        } else {
            ""
        };
        lines[line] = format!("{}status_command {next}{newline}", &original[..indent]);
        Ok(lines.concat())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_status_is_not_wrapped_on_a_second_run() {
        let binary = "/tmp/path a/mouse-battery";
        let source = "bar {\r\n\tstatus_command -\r\n}\r\n";
        let edited = Config::parse(source)
            .edit(0, Position::Left, binary)
            .unwrap();
        assert_eq!(
            edited,
            source.replace(" -", " '/tmp/path a/mouse-battery' --i3bar")
        );
        assert_eq!(
            Config::parse(&edited)
                .edit(0, Position::Right, binary)
                .unwrap(),
            edited
        );
        assert!(
            Config::parse(&edited)
                .edit(0, Position::Right, "/other")
                .is_err()
        );
    }

    #[test]
    fn wraps_only_the_selected_bar_and_keeps_its_original_command() {
        let original = "# sway\nbar main {\n    colors {\n        statusline #efefef\n    }\n    status_command i3status -c 'my config'\n}\nbar extra {\n    status_command i3blocks\n}\n";
        let edited = Config::parse(original)
            .edit(0, Position::Left, "/tmp/path a")
            .unwrap();
        assert!(edited.contains(
            "    status_command '/tmp/path a' --i3bar-wrap left 'i3status -c '\\''my config'\\'''"
        ));
        assert!(edited.contains("    status_command i3blocks\n"));
        let moved = Config::parse(&edited)
            .edit(0, Position::Right, "/tmp/path a")
            .unwrap();
        assert_eq!(
            moved,
            edited.replace("--i3bar-wrap left", "--i3bar-wrap right")
        );
    }
}
