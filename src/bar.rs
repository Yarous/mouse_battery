mod i3;

pub use i3::wrap_i3bar;

use std::{
    io::{self, Write},
    thread,
};

use serde_json::{Value, json};

use crate::{POLL_INTERVAL, Result, battery};

pub enum Format {
    Text,
    Json,
    Waybar,
    I3,
}

#[derive(Default, PartialEq, Eq)]
pub struct Status(Option<battery::Reading>);

impl From<battery::Reading> for Status {
    fn from(reading: battery::Reading) -> Self {
        Self(Some(reading))
    }
}

impl Status {
    pub fn read() -> Self {
        battery::read().map(Self::from).unwrap_or_default()
    }

    pub fn percent(&self) -> Option<u8> {
        self.0.as_ref().map(|reading| reading.percent)
    }

    pub fn charging(&self) -> Option<bool> {
        self.0.as_ref().and_then(|reading| reading.charging)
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

    fn class(&self) -> &'static str {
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
            "tooltip": if waybar { escape_markup(&tooltip) } else { tooltip },
            "class": self.class(),
            "available": self.0.is_some(),
            "percent": self.percent(),
            "charging": self.charging(),
            "model": self.0.as_ref().map(|reading| &reading.model),
        })
    }

    fn block(&self) -> Value {
        json!({"name": "mouse-battery", "full_text": self.label()})
    }
}

pub fn escape_markup(text: &str) -> String {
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

pub fn once(format: Format) -> Result<()> {
    format.print(&mut io::stdout().lock(), &Status::read(), true)?;
    Ok(())
}

pub fn watch(format: Format) -> Result<()> {
    let mut out = io::stdout().lock();
    let mut first = true;
    loop {
        format.print(&mut out, &Status::read(), first)?;
        first = false;
        thread::sleep(POLL_INTERVAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_reports_missing_values_and_escapes_only_waybar_markup() {
        let unavailable = Status::default().json(false);
        assert_eq!(unavailable["available"], false);
        assert!(unavailable["percent"].is_null());

        let status = Status::from(battery::Reading {
            percent: 93,
            charging: None,
            model: "<Model & name>".into(),
        });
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
}
