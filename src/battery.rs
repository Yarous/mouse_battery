mod dbus;
mod hid;

use std::error::Error;

pub type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

#[derive(PartialEq, Eq)]
pub struct Reading {
    pub model: String,
    pub percent: u8,
    pub charging: Option<bool>,
}

impl Reading {
    pub fn description(&self) -> String {
        let status = match self.charging {
            Some(true) => "charging",
            Some(false) => "not charging",
            None => "charging status unknown",
        };
        format!("{} ({}%, {status})", self.model, self.percent)
    }
}

pub fn read() -> Result<Reading> {
    match dbus::openrazer().or_else(dbus::upower) {
        Some(reading) => Ok(reading),
        None => hid::read_viper_v3_pro(),
    }
}
