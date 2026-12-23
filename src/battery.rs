mod dbus;
mod hid;

use crate::Result;
use zbus::blocking::Connection;

pub use hid::{udev_rules, usb_devices};

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Reading {
    pub model: String,
    pub percent: u8,
    pub charging: Option<bool>,
    pub minutes_to_full: Option<u64>,
    pub minutes_to_empty: Option<u64>,
    /// Local source path to keep charge measurements from different mice separate.
    pub device_id: String,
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
