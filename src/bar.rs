mod i3;

pub use i3::wrap_i3bar;

use std::{
    io::{self, Write},
    os::fd::AsFd,
    time::Duration,
};

use rustix::event::{PollFd, PollFlags, poll};
use serde_json::{Value, json};

use crate::{POLL_INTERVAL, Result, battery};

pub enum Format {
    Text,
    Json,
    Waybar,
    I3,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Status(Option<battery::Reading>);

impl From<battery::Reading> for Status {
    fn from(reading: battery::Reading) -> Self {
        Self(Some(reading))
    }
}

impl Status {
    pub fn read(reader: &mut battery::Reader) -> Self {
        reader.read().map(Self::from).unwrap_or_default()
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
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

impl Format {
    fn render(&self, status: &Status) -> String {
        match self {
            Self::Text => status.label(),
            Self::Json => status.json(false).to_string(),
            Self::Waybar => status.json(true).to_string(),
            Self::I3 => format!("[{}]", status.block()),
        }
    }
}

pub fn once(format: Format) -> Result<()> {
    let status = Status::read(&mut battery::Reader::default());
    writeln!(io::stdout(), "{}", format.render(&status))?;
    Ok(())
}

// Sleep until the next poll or a panel disconnect. This also covers quiet
// i3bar streams that might never issue another write to a closed pipe.
fn wait_for_poll(output: &impl AsFd, interval: Duration) -> io::Result<()> {
    let mut fds = [PollFd::new(output, PollFlags::empty())];
    let timeout = interval.try_into().expect("short battery poll interval");
    rustix::io::retry_on_intr(|| poll(&mut fds, Some(&timeout)))?;
    if fds[0].revents().contains(PollFlags::NVAL) {
        return Err(rustix::io::Errno::BADF.into());
    }
    if fds[0].revents().intersects(PollFlags::HUP | PollFlags::ERR) {
        return Err(io::ErrorKind::BrokenPipe.into());
    }
    Ok(())
}

pub fn watch(format: Format) -> Result<()> {
    let mut out = io::stdout().lock();
    let mut reader = battery::Reader::default();
    let mut previous = None;
    let mut line = String::new();
    let mut separator = "";
    if matches!(format, Format::I3) {
        writeln!(out, "{{\"version\":1}}\n[")?;
    }
    loop {
        let status = Status::read(&mut reader);
        // Keep the heartbeat for quiet panels, reusing unchanged output.
        if previous.as_ref() != Some(&status) {
            line = format.render(&status);
            previous = Some(status);
        }
        writeln!(out, "{separator}{line}")?;
        out.flush()?;
        if matches!(format, Format::I3) {
            separator = ",";
        }
        wait_for_poll(&out, POLL_INTERVAL)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_output_detects_a_disconnected_panel_without_writing() {
        let (reader, writer) = io::pipe().unwrap();
        wait_for_poll(&writer, Duration::ZERO).unwrap();
        drop(reader);
        assert_eq!(
            wait_for_poll(&writer, Duration::ZERO).unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
    }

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
