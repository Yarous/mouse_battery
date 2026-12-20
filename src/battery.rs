mod dbus;
mod hid;

use crate::Result;

pub use hid::{udev_rules, usb_devices};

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
    match dbus::system().or_else(dbus::openrazer) {
        Some(reading) => Ok(reading),
        None => hid::read(),
    }
}
