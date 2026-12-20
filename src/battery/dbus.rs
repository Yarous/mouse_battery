use std::{collections::HashMap, time::Duration};

use zbus::{
    blocking::{Connection, Proxy, connection::Builder},
    fdo::ManagedObjects,
    proxy::{CacheProperties, MethodFlags},
    zvariant::{OwnedObjectPath, OwnedValue},
};

use super::Reading;

type Properties = HashMap<String, OwnedValue>;

pub(super) fn system() -> Option<Reading> {
    let bus = connect(Builder::system().ok()?)?;
    upower(&bus).or_else(|| bluez(&bus))
}

fn connect(builder: Builder<'_>) -> Option<Connection> {
    builder.method_timeout(Duration::from_secs(1)).build().ok()
}

fn proxy<'a>(
    bus: &Connection,
    name: &'a str,
    path: &'a str,
    interface: &'a str,
) -> Option<Proxy<'a>> {
    zbus::blocking::proxy::Builder::new(bus)
        .destination(name)
        .ok()?
        .path(path)
        .ok()?
        .interface(interface)
        .ok()?
        .cache_properties(CacheProperties::No)
        .build()
        .ok()
}

const OPENRAZER: &str = "org.razer";
const RAZER_DEVICE: &str = "razer.device.misc";
const RAZER_POWER: &str = "razer.device.power";
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_DEVICE: &str = "org.freedesktop.UPower.Device";
const BLUEZ: &str = "org.bluez";

pub(super) fn openrazer() -> Option<Reading> {
    let bus = connect(Builder::session().ok()?)?;
    let mut serials: Vec<String> = proxy(&bus, OPENRAZER, "/org/razer", "razer.devices")?
        .call("getDevices", &())
        .ok()?;

    serials.sort_unstable();
    serials.iter().find_map(|serial| {
        let path = format!("/org/razer/device/{serial}");
        let misc = proxy(&bus, OPENRAZER, &path, RAZER_DEVICE)?;
        let kind: String = misc.call("getDeviceType", &()).ok()?;
        if kind != "mouse" {
            return None;
        }

        let power = proxy(&bus, OPENRAZER, &path, RAZER_POWER)?;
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
        })
    })
}

fn upower(bus: &Connection) -> Option<Reading> {
    let mut paths: Vec<OwnedObjectPath> = proxy(bus, UPOWER, "/org/freedesktop/UPower", UPOWER)?
        .call("EnumerateDevices", &())
        .ok()?;
    paths.sort_unstable_by(|left, right| left.as_str().cmp(right.as_str()));
    paths.iter().find_map(|path| {
        let properties = proxy(
            bus,
            UPOWER,
            path.as_str(),
            "org.freedesktop.DBus.Properties",
        )?
        .call("GetAll", &(UPOWER_DEVICE,))
        .ok()?;
        upower_reading(&properties)
    })
}

fn upower_reading(properties: &Properties) -> Option<Reading> {
    const MOUSE_KIND: u32 = 5;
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
    let charging = match get::<u32>(properties, "State").ok().flatten() {
        Some(1) => Some(true),
        Some(2..=6) => Some(false),
        _ => None,
    };
    let model = device_name(properties, "Model")
        .or_else(|| device_name(properties, "Vendor").map(|vendor| format!("{vendor} mouse")))
        .unwrap_or_else(|| "Mouse".into());
    Some(Reading {
        model,
        percent,
        charging,
    })
}

fn bluez(bus: &Connection) -> Option<Reading> {
    // A connected mouse already requires a running BlueZ daemon. Trying to
    // start it on machines without Bluetooth can delay every USB poll.
    let devices: ManagedObjects = proxy(bus, BLUEZ, "/", "org.freedesktop.DBus.ObjectManager")?
        .call_with_flags("GetManagedObjects", MethodFlags::NoAutoStart.into(), &())
        .ok()??;
    devices
        .iter()
        .filter_map(|(path, interfaces)| {
            let reading = bluez_reading(
                interfaces.get("org.bluez.Device1")?,
                interfaces.get("org.bluez.Battery1")?,
            )?;
            Some((path.as_str(), reading))
        })
        .min_by_key(|(path, _)| *path)
        .map(|(_, reading)| reading)
}

fn bluez_reading(device: &Properties, battery: &Properties) -> Option<Reading> {
    let appearance = get::<u16>(device, "Appearance").ok()?.unwrap_or(0);
    let class = get::<u32>(device, "Class").ok()?.unwrap_or(0);
    // HID Mouse appearance or a Classic Bluetooth pointing peripheral.
    if get::<bool>(device, "Connected").ok()? != Some(true)
        || !(appearance == 0x03c2 || (appearance == 0 && class & 0x1fc0 == 0x0580))
    {
        return None;
    }

    let percent = get::<u8>(battery, "Percentage").ok()??;
    (percent <= 100).then(|| Reading {
        model: device_name(device, "Alias")
            .or_else(|| device_name(device, "Name"))
            .unwrap_or_else(|| "Bluetooth mouse".into()),
        percent,
        charging: None,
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

        let reading = upower_reading(&properties).unwrap();
        assert_eq!((reading.percent, reading.charging), (50, None));
        properties.insert("State".into(), (1_u32).into());
        assert_eq!(upower_reading(&properties).unwrap().charging, Some(true));
        properties.insert("State".into(), (4_u32).into());
        assert_eq!(upower_reading(&properties).unwrap().charging, Some(false));
    }

    #[test]
    fn skips_other_peripherals_and_coarse_or_invalid_percentages() {
        let mut properties = Properties::new();
        properties.insert("Type".into(), (6_u32).into());
        properties.insert("Vendor".into(), Str::from("Razer USA, Ltd").into());
        properties.insert("Percentage".into(), (50_f64).into());
        assert!(upower_reading(&properties).is_none());

        properties.insert("Type".into(), (5_u32).into());
        properties.insert("BatteryLevel".into(), (6_u32).into());
        assert!(upower_reading(&properties).is_none());

        properties.insert("BatteryLevel".into(), (1_u32).into());
        properties.insert("IsPresent".into(), (false).into());
        assert!(upower_reading(&properties).is_none());
        properties.insert("IsPresent".into(), (true).into());
        properties.insert("Model".into(), Str::from("Mouse").into());
        properties.insert("Vendor".into(), Str::from("Other vendor").into());
        assert_eq!(upower_reading(&properties).unwrap().percent, 50);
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
        let reading = bluez_reading(&device, &battery).unwrap();
        assert_eq!((reading.percent, reading.charging), (73, None));
        device.insert("Appearance".into(), (0x03c1_u16).into());
        assert!(bluez_reading(&device, &battery).is_none());
        device.insert("Appearance".into(), (0_u16).into());
        device.insert("Class".into(), (0x0580_u32).into());
        assert!(bluez_reading(&device, &battery).is_some());
        device.insert("Connected".into(), (false).into());
        assert!(bluez_reading(&device, &battery).is_none());
    }
}
