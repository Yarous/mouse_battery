mod battery_time;
mod i3;

pub use i3::wrap_i3bar;

use std::{
    io::{self, Write},
    os::fd::AsFd,
    time::{Duration, Instant},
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

#[derive(Default)]
pub struct Monitor {
    reader: battery::Reader,
    battery_time: battery_time::BatteryTime,
}

impl Monitor {
    pub fn new(reader: battery::Reader) -> Self {
        Self {
            reader,
            ..Self::default()
        }
    }

    pub fn read(&mut self) -> Status {
        Status::new(self.reader.read().ok(), &mut self.battery_time)
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Status {
    reading: Option<battery::Reading>,
    estimate: Option<battery_time::Estimate>,
}

#[cfg(test)]
impl From<battery::Reading> for Status {
    fn from(reading: battery::Reading) -> Self {
        Self::new(Some(reading), &mut battery_time::BatteryTime::default())
    }
}

impl Status {
    fn new(reading: Option<battery::Reading>, timer: &mut battery_time::BatteryTime) -> Self {
        let estimate = timer.estimate(reading.as_ref(), Instant::now());
        Self { reading, estimate }
    }

    pub fn percent(&self) -> Option<u8> {
        self.reading.as_ref().map(|reading| reading.percent)
    }

    pub fn charging(&self) -> Option<bool> {
        self.reading.as_ref().and_then(|reading| reading.charging)
    }

    pub fn label(&self) -> String {
        match &self.reading {
            Some(reading) if reading.charging == Some(true) => {
                format!("Mouse {}% ⚡", reading.percent)
            }
            Some(reading) => format!("Mouse {}%", reading.percent),
            None => "Mouse —".into(),
        }
    }

    pub fn detail(&self) -> String {
        let Some(reading) = &self.reading else {
            return "Mouse battery unavailable".into();
        };
        let status = match reading.charging {
            Some(true) => "charging",
            Some(false) => "not charging",
            None => "charging status unknown",
        };
        let estimate = match self.estimate {
            Some(time) => format!(", {time}"),
            None => String::new(),
        };
        format!(
            "{} ({}%, {status}{estimate})",
            reading.model, reading.percent
        )
    }

    fn class(&self) -> &'static str {
        match &self.reading {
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
            "available": self.reading.is_some(),
            "percent": self.percent(),
            "charging": self.charging(),
            "model": self.reading.as_ref().map(|reading| &reading.model),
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
    let status = Monitor::default().read();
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
    let mut monitor = Monitor::default();
    let mut previous = None;
    let mut line = String::new();
    let mut separator = "";
    if matches!(format, Format::I3) {
        writeln!(out, "{{\"version\":1}}\n[")?;
    }
    loop {
        let status = monitor.read();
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
            ..Default::default()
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
