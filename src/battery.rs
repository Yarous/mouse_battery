mod dbus;
mod hid;

use crate::Result;
use zbus::blocking::Connection;

pub use hid::{udev_rules, usb_devices};

#[derive(Clone, PartialEq, Eq)]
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

/// A poller owns its connections and device inventory, never a battery level.
#[derive(Default)]
pub struct Reader {
    dbus: dbus::Reader,
    hid: hid::Reader,
}

impl Reader {
    pub fn with_session(session: Connection) -> Self {
        Self {
            dbus: dbus::Reader::with_session(session),
            ..Self::default()
        }
    }

    pub fn read(&mut self) -> Result<Reading> {
        self.dbus.read().map_or_else(|| self.hid.read(), Ok)
    }
}
