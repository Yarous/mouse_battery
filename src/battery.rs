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
    match dbus::upower().or_else(dbus::bluez).or_else(dbus::openrazer) {
        Some(reading) => Ok(reading),
        None => hid::read(),
    }
}

pub fn udev_rules() {
    print!("{}", hid::udev_rules());
}

pub fn list_usb() {
    hid::list_usb();
}
