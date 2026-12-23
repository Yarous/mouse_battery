use std::collections::HashMap;

use zbus::{
    blocking::Connection,
    fdo::ManagedObjects,
    proxy::MethodFlags,
    zvariant::{ObjectPath, OwnedValue},
};

use super::Reading;
use crate::bus::{self, proxy};

type Properties = HashMap<String, OwnedValue>;

#[derive(Default)]
pub(super) struct Reader {
    system: Option<Connection>,
    session: Option<Connection>,
}

impl Reader {
    pub(super) fn with_session(session: Connection) -> Self {
        Self {
            session: Some(session),
            ..Self::default()
        }
    }

    pub(super) fn read(&mut self) -> Option<Reading> {
        connection(&mut self.system, bus::system)
            .and_then(|bus| upower(bus).or_else(|| bluez(bus)))
            .or_else(|| openrazer(connection(&mut self.session, bus::session)?))
    }
}

fn connection(
    slot: &mut Option<Connection>,
    connect: fn() -> zbus::Result<Connection>,
) -> Option<&Connection> {
    if slot.as_ref().is_none_or(Connection::is_closed) {
        *slot = connect().ok();
    }
    slot.as_ref()
}

const OPENRAZER: &str = "org.razer";
const RAZER_DEVICE: &str = "razer.device.misc";
const RAZER_POWER: &str = "razer.device.power";
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_DEVICE: &str = "org.freedesktop.UPower.Device";
const MOUSE_PATH_PREFIX: &str = "/org/freedesktop/UPower/devices/mouse_";
const MOUSE_KIND: u32 = 5;
const BLUEZ: &str = "org.bluez";

fn openrazer(bus: &Connection) -> Option<Reading> {
    let devices = proxy(bus, OPENRAZER, "/org/razer", "razer.devices")?
        .call_method("getDevices", &())
        .ok()?
        .body();
    let mut serials: Vec<&str> = devices.deserialize().ok()?;

    serials.sort_unstable();
    serials.iter().find_map(|serial| {
        let path = format!("/org/razer/device/{serial}");
        let misc = proxy(bus, OPENRAZER, &path, RAZER_DEVICE)?;
        let kind = misc.call_method("getDeviceType", &()).ok()?.body();
        if kind.deserialize::<&str>().ok()? != "mouse" {
            return None;
        }

        let power = proxy(bus, OPENRAZER, &path, RAZER_POWER)?;
        let percent = percentage(power.call("getBattery", &()).ok()?)?;
        let model = misc
            .call::<_, _, String>("getDeviceName", &())
            .ok()
            .filter(|model| !model.trim().is_empty())
            .unwrap_or_else(|| "Razer mouse".into());
        let charging = power.call("isCharging", &()).ok();
        Some(Reading {
            model,
            percent,
            charging,
            device_id: path.clone(),
            minutes_to_full: None,
            minutes_to_empty: None,
        })
    })
}

fn upower(bus: &Connection) -> Option<Reading> {
    let devices = proxy(bus, UPOWER, "/org/freedesktop/UPower", UPOWER)?
        .call_method("EnumerateDevices", &())
        .ok()?
        .body();
    let mut paths: Vec<ObjectPath<'_>> = devices.deserialize().ok()?;
    paths.sort_unstable();
    paths.iter().find_map(|path| {
        let properties = proxy(
            bus,
            UPOWER,
            path.as_str(),
            "org.freedesktop.DBus.Properties",
        )?;
        // UPower normally names devices <kind>_<native path>. Use that only
        // as a hint to request just Type on likely non-mice. A reclassified
        // device can still be a mouse even if its path says "battery".
        if !path.as_str().starts_with(MOUSE_PATH_PREFIX) {
            let kind: OwnedValue = properties.call("Get", &(UPOWER_DEVICE, "Type")).ok()?;
            if u32::try_from(kind).ok()? != MOUSE_KIND {
                return None;
            }
        }
        upower_reading(
            path.as_str(),
            &properties.call("GetAll", &(UPOWER_DEVICE,)).ok()?,
        )
    })
}

fn upower_reading(path: &str, properties: &Properties) -> Option<Reading> {
    const EXACT_PERCENTAGE: u32 = 1;

    if get::<u32>(properties, "Type").ok()? != Some(MOUSE_KIND)
        || get::<u32>(properties, "BatteryLevel")
            .ok()?
            .is_some_and(|level| level != EXACT_PERCENTAGE)
        || get::<bool>(properties, "IsPresent").ok()? == Some(false)
    {
        return None;
    }

    let percent = percentage(get::<f64>(properties, "Percentage").ok()??)?;
    // UPower reports signed seconds. Ignore stale times from other states.
    let minutes = |key| {
        get::<i64>(properties, key)
            .ok()
            .flatten()
            .filter(|&seconds| seconds > 0)
            .map(|seconds| (seconds as u64).div_ceil(60))
    };
    let state = get::<u32>(properties, "State").ok().flatten();
    let (charging, minutes_to_full, minutes_to_empty) = match state {
        Some(1) => (Some(true), minutes("TimeToFull"), None),
        Some(2) => (Some(false), None, minutes("TimeToEmpty")),
        Some(3..=6) => (Some(false), None, None),
        _ => (None, None, None),
    };
    let model = device_name(properties, "Model")
        .or_else(|| device_name(properties, "Vendor").map(|vendor| format!("{vendor} mouse")))
        .unwrap_or_else(|| "Mouse".into());
    Some(Reading {
        model,
        percent,
        charging,
        device_id: path.to_owned(),
        minutes_to_full,
        minutes_to_empty,
    })
}

fn bluez(bus: &Connection) -> Option<Reading> {
    // A connected mouse already requires a running BlueZ daemon. Trying to
    // start it on machines without Bluetooth can delay every USB poll.
    let manager = proxy(bus, BLUEZ, "/", "org.freedesktop.DBus.ObjectManager")?;
    let devices: ManagedObjects = bus::request(manager.inner().call_with_flags(
        "GetManagedObjects",
        MethodFlags::NoAutoStart.into(),
        &(),
    ))
    .ok()??;
    devices
        .iter()
        .filter_map(|(path, interfaces)| {
            let reading = bluez_reading(
                path.as_str(),
                interfaces.get("org.bluez.Device1")?,
                interfaces.get("org.bluez.Battery1")?,
            )?;
            Some((path.as_str(), reading))
        })
        .min_by_key(|(path, _)| *path)
        .map(|(_, reading)| reading)
}

fn bluez_reading(path: &str, device: &Properties, battery: &Properties) -> Option<Reading> {
    let appearance = get::<u16>(device, "Appearance").ok()?.unwrap_or(0);
    let class = get::<u32>(device, "Class").ok()?.unwrap_or(0);
    // A dual-mode mouse can advertise generic HID over LE and identify
    // itself as a pointing device only in its Classic Bluetooth class.
    // Check the minor class too so digitizer tablets don't match.
    let mouse = match appearance {
        0x03c2 => true,
        0 | 0x03c0 => class & 0x1ffc == 0x0580,
        _ => false,
    };
    if !mouse || get::<bool>(device, "Connected").ok()? != Some(true) {
        return None;
    }

    let percent = get::<u8>(battery, "Percentage").ok()??;
    (percent <= 100).then(|| Reading {
        model: device_name(device, "Alias")
            .or_else(|| device_name(device, "Name"))
            .unwrap_or_else(|| "Bluetooth mouse".into()),
        percent,
        charging: None,
        device_id: path.to_owned(),
        ..Reading::default()
    })
}

fn get<'a, T: TryFrom<&'a OwnedValue>>(
    properties: &'a Properties,
    key: &str,
) -> std::result::Result<Option<T>, T::Error> {
    properties.get(key).map(T::try_from).transpose()
}

fn device_name(properties: &Properties, key: &str) -> Option<String> {
    get::<&str>(properties, key)
        .ok()?
        .filter(|name| !name.trim().is_empty())
        .map(str::to_owned)
}

fn percentage(value: f64) -> Option<u8> {
    (0.0..=100.0).contains(&value).then(|| value.round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Str;

    #[test]
    fn reads_exact_percentages_and_keeps_unknown_charging_state() {
        let mut properties = Properties::new();
        properties.insert("Type".into(), (5_u32).into());
        properties.insert("Model".into(), Str::from("Logitech MX Master 3S").into());
        properties.insert("BatteryLevel".into(), (1_u32).into());
        properties.insert("Percentage".into(), (49.8_f64).into());

        let reading = upower_reading("/mouse", &properties).unwrap();
        assert_eq!((reading.percent, reading.charging), (50, None));
        properties.insert("State".into(), (1_u32).into());
        assert_eq!(
            upower_reading("/mouse", &properties).unwrap().charging,
            Some(true)
        );
        properties.insert("State".into(), (4_u32).into());
        assert_eq!(
            upower_reading("/mouse", &properties).unwrap().charging,
            Some(false)
        );
    }

    #[test]
    fn upower_uses_only_valid_times_for_the_current_state() {
        let mut properties = Properties::from([
            ("Type".into(), MOUSE_KIND.into()),
            ("Percentage".into(), 50_f64.into()),
        ]);
        let times = |properties: &Properties| {
            let reading = upower_reading("/mouse", properties).unwrap();
            (reading.minutes_to_full, reading.minutes_to_empty)
        };
        for (state, key) in [(1_u32, "TimeToFull"), (2, "TimeToEmpty")] {
            properties.insert("State".into(), state.into());
            assert_eq!(times(&properties), (None, None));
            for value in [0_i64.into(), (-1_i64).into(), 3600_u32.into()] {
                properties.insert(key.into(), value);
                assert_eq!(times(&properties), (None, None));
            }
        }
        properties.insert("TimeToFull".into(), (61_i64).into());
        properties.insert("TimeToEmpty".into(), (4500_i64).into());
        assert_eq!(times(&properties), (None, Some(75)));
        properties.insert("State".into(), (1_u32).into());
        assert_eq!(times(&properties), (Some(2), None));
        for state in [0_u32, 3, 4, 5, 6, 7] {
            properties.insert("State".into(), state.into());
            assert_eq!(times(&properties), (None, None));
        }
        properties.remove("State");
        assert_eq!(times(&properties), (None, None));
    }

    #[test]
    fn skips_other_peripherals_and_coarse_or_invalid_percentages() {
        let mut properties = Properties::new();
        properties.insert("Type".into(), (6_u32).into());
        properties.insert("Vendor".into(), Str::from("Razer USA, Ltd").into());
        properties.insert("Percentage".into(), (50_f64).into());
        assert!(upower_reading("/mouse", &properties).is_none());

        properties.insert("Type".into(), (5_u32).into());
        properties.insert("BatteryLevel".into(), (6_u32).into());
        assert!(upower_reading("/mouse", &properties).is_none());

        properties.insert("BatteryLevel".into(), (1_u32).into());
        properties.insert("IsPresent".into(), (false).into());
        assert!(upower_reading("/mouse", &properties).is_none());
        properties.insert("IsPresent".into(), (true).into());
        properties.insert("Model".into(), Str::from("Mouse").into());
        properties.insert("Vendor".into(), Str::from("Other vendor").into());
        assert_eq!(upower_reading("/mouse", &properties).unwrap().percent, 50);
        assert_eq!(percentage(-1.0), None);
        assert_eq!(percentage(f64::NAN), None);
    }

    #[test]
    fn bluez_uses_the_battery_of_connected_mice() {
        let mut device = Properties::new();
        let mut battery = Properties::new();
        device.insert("Connected".into(), (true).into());
        device.insert("Appearance".into(), (0x03c2_u16).into());
        battery.insert("Percentage".into(), (73_u8).into());
        let reading = bluez_reading("/mouse", &device, &battery).unwrap();
        assert_eq!((reading.percent, reading.charging), (73, None));
        assert_eq!(reading.device_id, "/mouse");
        device.insert("Appearance".into(), (0x03c1_u16).into());
        assert!(bluez_reading("/mouse", &device, &battery).is_none());
        device.insert("Appearance".into(), (0_u16).into());
        device.insert("Class".into(), (0x0580_u32).into());
        assert!(bluez_reading("/mouse", &device, &battery).is_some());
        device.insert("Connected".into(), (false).into());
        assert!(bluez_reading("/mouse", &device, &battery).is_none());
    }

    #[test]
    fn generic_hid_appearance_needs_a_mouse_class() {
        let mut device = Properties::from([
            ("Connected".into(), true.into()),
            ("Appearance".into(), 0x03c0_u16.into()),
        ]);
        let battery = Properties::from([("Percentage".into(), 64_u8.into())]);
        assert!(bluez_reading("/mouse", &device, &battery).is_none());
        for class in [0x0540_u32, 0x0594, 0x05c0] {
            // Keyboard, digitizer tablet and combined keyboard/pointing device.
            device.insert("Class".into(), class.into());
            assert!(bluez_reading("/mouse", &device, &battery).is_none());
        }
        device.insert("Class".into(), 0x002580_u32.into());
        assert_eq!(
            bluez_reading("/mouse", &device, &battery).unwrap().percent,
            64
        );
        device.insert("Appearance".into(), 0x03c1_u16.into());
        assert!(bluez_reading("/mouse", &device, &battery).is_none());
        device.remove("Appearance");
        device.insert("Class".into(), 0x0594_u32.into());
        assert!(bluez_reading("/mouse", &device, &battery).is_none());
    }
}
