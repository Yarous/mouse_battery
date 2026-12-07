use std::{
    io::{self, BufRead, BufReader, Write},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    thread,
};

use serde_json::{Value, json};

use crate::{POLL_INTERVAL, battery};

pub enum Format {
    Text,
    Json,
    Waybar,
    I3,
}

#[derive(Default, PartialEq, Eq)]
pub struct Status(Option<battery::Reading>);

impl Status {
    pub fn read() -> Self {
        Self(battery::read().ok())
    }

    pub fn percent(&self) -> Option<u8> {
        self.0.as_ref().map(|reading| reading.percent)
    }

    pub fn label(&self) -> String {
        match &self.0 {
            Some(reading) if reading.charging == Some(true) => {
                format!("Mouse {}% ⚡", reading.percent)
            }
            Some(reading) => format!("Mouse {}%", reading.percent),
            None => "Mouse —".into(),
        }
    }

    pub fn detail(&self) -> String {
        self.0.as_ref().map_or_else(
            || "Mouse battery unavailable".into(),
            battery::Reading::description,
        )
    }

    pub fn class(&self) -> &'static str {
        match &self.0 {
            None => "unavailable",
            Some(reading) if reading.charging == Some(true) => "charging",
            Some(reading) if reading.percent <= 15 => "low",
            Some(_) => "normal",
        }
    }

    fn json(&self, waybar: bool) -> Value {
        let tooltip = self.detail();
        json!({
            "text": self.label(),
            "tooltip": if waybar { pango_text(&tooltip) } else { tooltip },
            "class": self.class(),
            "available": self.0.is_some(),
            "percent": self.percent(),
            "charging": self.0.as_ref().and_then(|reading| reading.charging),
            "model": self.0.as_ref().map(|reading| &reading.model),
        })
    }

    fn block(&self) -> Value {
        json!({"name": "mouse-battery", "full_text": self.label()})
    }
}

fn pango_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

impl Format {
    fn print(&self, out: &mut impl Write, status: &Status, first: bool) -> io::Result<()> {
        match self {
            Self::Text => writeln!(out, "{}", status.label()),
            Self::Json => writeln!(out, "{}", status.json(false)),
            Self::Waybar => writeln!(out, "{}", status.json(true)),
            Self::I3 => {
                if first {
                    writeln!(out, "{{\"version\":1}}\n[")?;
                }
                let separator = if first { "" } else { "," };
                writeln!(out, "{separator}[{}]", status.block())
            }
        }?;
        out.flush()
    }
}

pub fn once(format: Format) -> battery::Result<()> {
    format.print(&mut io::stdout().lock(), &Status::read(), true)?;
    Ok(())
}

pub fn watch(format: Format) -> battery::Result<()> {
    let mut out = io::stdout().lock();
    let mut first = true;
    loop {
        format.print(&mut out, &Status::read(), first)?;
        first = false;
        thread::sleep(POLL_INTERVAL);
    }
}

pub fn wrap_i3bar(side: &str, command: &str) -> battery::Result<()> {
    let left = match side {
        "left" => true,
        "right" => false,
        _ => return Err("i3bar block position must be left or right.".into()),
    };
    let status = Arc::new(Mutex::new(Status::read()));
    let poll_status = status.clone();
    thread::spawn(move || {
        loop {
            thread::sleep(POLL_INTERVAL);
            let reading = Status::read();
            *poll_status.lock().unwrap() = reading;
        }
    });

    let mut child = Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .spawn()?;
    let result = forward_status(
        BufReader::new(child.stdout.take().unwrap()),
        &mut io::stdout().lock(),
        left,
        || status.lock().unwrap().block(),
    );
    if result.is_err() {
        let _ = child.kill();
    }
    let exit = child.wait()?;
    result?;
    if !exit.success() {
        return Err(format!("The original status command exited with {exit}.").into());
    }
    Ok(())
}

fn forward_status(
    mut input: impl BufRead,
    out: &mut impl Write,
    left: bool,
    block: impl Fn() -> Value,
) -> battery::Result<()> {
    let mut header = String::new();
    if input.read_line(&mut header)? == 0 {
        return Ok(());
    }
    let i3_header = serde_json::from_str::<Value>(&header)
        .ok()
        .is_some_and(|value| value["version"].as_u64() == Some(1));
    if !i3_header {
        write_plain_line(out, &header, &block(), left)?;
        for line in input.lines() {
            write_plain_line(out, &line?, &block(), left)?;
        }
        return Ok(());
    }

    skip_stream_bytes(&mut input, |byte| byte.is_ascii_whitespace())?;
    if input.fill_buf()?.first() != Some(&b'[') {
        return Err("Expected an i3bar array after the status command header.".into());
    }
    input.consume(1);
    writeln!(out, "{}\n[", header.trim_end())?;

    let mut first = true;
    loop {
        skip_stream_bytes(&mut input, |byte| {
            byte.is_ascii_whitespace() || byte == b','
        })?;
        match input.fill_buf()?.first() {
            None => break,
            Some(b']') => {
                writeln!(out, "]")?;
                out.flush()?;
                break;
            }
            _ => {}
        }
        let mut values: Vec<Value> = serde_json::Deserializer::from_reader(&mut input)
            .into_iter()
            .next()
            .transpose()?
            .ok_or("Expected an i3bar status update.")?;
        let position = if left { 0 } else { values.len() };
        values.insert(position, block());
        let separator = if first { "" } else { "," };
        writeln!(out, "{separator}{}", Value::Array(values))?;
        out.flush()?;
        first = false;
    }
    Ok(())
}

fn skip_stream_bytes(input: &mut impl BufRead, skip: impl Fn(u8) -> bool) -> io::Result<()> {
    loop {
        let bytes = input.fill_buf()?;
        let count = bytes.iter().take_while(|&&byte| skip(byte)).count();
        let done = bytes.is_empty() || count < bytes.len();
        input.consume(count);
        if done {
            return Ok(());
        }
    }
}

fn write_plain_line(out: &mut impl Write, line: &str, block: &Value, left: bool) -> io::Result<()> {
    let label = block["full_text"].as_str().unwrap_or_default();
    let line = line.trim_end_matches(['\r', '\n']);
    if line.is_empty() {
        writeln!(out, "{label}")?;
    } else if left {
        writeln!(out, "{label} | {line}")?;
    } else {
        writeln!(out, "{line} | {label}")?;
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_reports_missing_values_and_escapes_only_waybar_markup() {
        let unavailable = Status::default().json(false);
        assert_eq!(unavailable["available"], false);
        assert!(unavailable["percent"].is_null());

        let status = Status(Some(battery::Reading {
            percent: 93,
            charging: None,
            model: "<Model & name>".into(),
        }));
        assert_eq!(status.json(false)["percent"], 93);
        assert!(status.json(false)["charging"].is_null());
        assert!(
            status.json(false)["tooltip"]
                .as_str()
                .unwrap()
                .starts_with("<Model & name>")
        );
        assert!(
            status.json(true)["tooltip"]
                .as_str()
                .unwrap()
                .starts_with("&lt;Model &amp; name&gt;")
        );
    }

    #[test]
    fn i3bar_wrapper_preserves_header_and_streams_multiline_updates() {
        let input =
            b"{\"version\":1,\"click_events\":true}\n[\n[\n{\"full_text\":\"Clock\"}\n], []\n]";
        let mut output = Vec::new();
        forward_status(&input[..], &mut output, false, || Status::default().block()).unwrap();

        let output = String::from_utf8(output).unwrap();
        let (header, updates) = output.split_once('\n').unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(header).unwrap()["click_events"],
            true
        );
        let updates = serde_json::from_str::<Value>(updates).unwrap();
        assert_eq!(updates[0][0]["full_text"], "Clock");
        assert_eq!(updates[0][1]["name"], "mouse-battery");
        assert_eq!(updates[1][0]["name"], "mouse-battery");
    }
}
