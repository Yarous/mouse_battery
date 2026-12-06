use std::collections::BTreeMap;

use glib::{
    Variant, VariantDict,
    variant::{FromVariant, ObjectPath, ToVariant},
};
use gtk::{gio, glib};

use super::Reading;

const OPENRAZER: &str = "org.razer";
const RAZER_DEVICE: &str = "razer.device.misc";
const RAZER_POWER: &str = "razer.device.power";
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_DEVICE: &str = "org.freedesktop.UPower.Device";
const BLUEZ: &str = "org.bluez";

pub(super) fn openrazer() -> Option<Reading> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
    let (mut serials,): (Vec<String>,) = call(
        &bus,
        OPENRAZER,
        "/org/razer",
        "razer.devices",
        "getDevices",
        None,
    )?;

    serials.sort_unstable();
    serials.iter().find_map(|serial| {
        let path = ObjectPath::try_from(format!("/org/razer/device/{serial}")).ok()?;
        let (kind,): (String,) = call(&bus, OPENRAZER, &path, RAZER_DEVICE, "getDeviceType", None)?;
        if kind != "mouse" {
            return None;
        }

        let (value,): (f64,) = call(&bus, OPENRAZER, &path, RAZER_POWER, "getBattery", None)?;
        let percent = percentage(value)?;
        let model = call::<(String,)>(&bus, OPENRAZER, &path, RAZER_DEVICE, "getDeviceName", None)
            .map(|(model,)| model)
            .filter(|model| !model.trim().is_empty())
            .unwrap_or_else(|| "Razer mouse".into());
        let charging = call::<(bool,)>(&bus, OPENRAZER, &path, RAZER_POWER, "isCharging", None)
            .map(|(charging,)| charging);
        Some(Reading {
            model,
            percent,
            charging,
        })
    })
}

pub(super) fn upower() -> Option<Reading> {
    let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).ok()?;
    let (mut paths,): (Vec<ObjectPath>,) = call(
        &bus,
        UPOWER,
        "/org/freedesktop/UPower",
        UPOWER,
        "EnumerateDevices",
        None,
    )?;
    paths.sort_unstable();
    paths.iter().find_map(|path| {
        let (properties,): (VariantDict,) = call(
            &bus,
            UPOWER,
            path,
            "org.freedesktop.DBus.Properties",
            "GetAll",
            Some(&(UPOWER_DEVICE,).to_variant()),
        )?;
        upower_reading(&properties)
    })
}

fn upower_reading(properties: &VariantDict) -> Option<Reading> {
    const MOUSE_KIND: u32 = 5;
    const EXACT_PERCENTAGE: u32 = 1;

    if properties.lookup::<u32>("Type").ok()? != Some(MOUSE_KIND)
        || properties
            .lookup::<u32>("BatteryLevel")
            .ok()?
            .is_some_and(|level| level != EXACT_PERCENTAGE)
        || properties.lookup::<bool>("IsPresent").ok()? == Some(false)
    {
        return None;
    }

    let percent = percentage(properties.lookup::<f64>("Percentage").ok()??)?;
    let charging = match properties.lookup::<u32>("State").ok().flatten() {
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

pub(super) fn bluez() -> Option<Reading> {
    type Interfaces = BTreeMap<String, VariantDict>;

    let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).ok()?;
    let (devices,): (BTreeMap<ObjectPath, Interfaces>,) = call(
        &bus,
        BLUEZ,
        "/",
        "org.freedesktop.DBus.ObjectManager",
        "GetManagedObjects",
        None,
    )?;
    devices.values().find_map(|interfaces| {
        bluez_reading(
            interfaces.get("org.bluez.Device1")?,
            interfaces.get("org.bluez.Battery1")?,
        )
    })
}

fn bluez_reading(device: &VariantDict, battery: &VariantDict) -> Option<Reading> {
    let appearance = device.lookup::<u16>("Appearance").ok()?.unwrap_or(0);
    let class = device.lookup::<u32>("Class").ok()?.unwrap_or(0);
    // HID Mouse appearance or a Classic Bluetooth pointing peripheral.
    if device.lookup::<bool>("Connected").ok()? != Some(true)
        || !(appearance == 0x03c2 || (appearance == 0 && class & 0x1fc0 == 0x0580))
    {
        return None;
    }

    let percent = battery.lookup::<u8>("Percentage").ok()??;
    (percent <= 100).then(|| Reading {
        model: device_name(device, "Alias")
            .or_else(|| device_name(device, "Name"))
            .unwrap_or_else(|| "Bluetooth mouse".into()),
        percent,
        charging: None,
    })
}

fn device_name(properties: &VariantDict, key: &str) -> Option<String> {
    properties
        .lookup::<String>(key)
        .ok()?
        .filter(|name| !name.trim().is_empty())
}

fn percentage(value: f64) -> Option<u8> {
    (0.0..=100.0).contains(&value).then(|| value.round() as u8)
}

fn call<T: FromVariant>(
    bus: &gio::DBusConnection,
    name: &str,
    path: &str,
    interface: &str,
    method: &str,
    args: Option<&Variant>,
) -> Option<T> {
    bus.call_sync(
        Some(name),
        path,
        interface,
        method,
        args,
        None,
        gio::DBusCallFlags::NONE,
        1_000,
        gio::Cancellable::NONE,
    )
    .ok()?
    .get()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_exact_percentages_and_keeps_unknown_charging_state() {
        let properties = VariantDict::new(None);
        properties.insert("Type", 5_u32);
        properties.insert("Model", "Logitech MX Master 3S");
        properties.insert("BatteryLevel", 1_u32);
        properties.insert("Percentage", 49.8_f64);

        let reading = upower_reading(&properties).unwrap();
        assert_eq!((reading.percent, reading.charging), (50, None));
        properties.insert("State", 1_u32);
        assert_eq!(upower_reading(&properties).unwrap().charging, Some(true));
        properties.insert("State", 4_u32);
        assert_eq!(upower_reading(&properties).unwrap().charging, Some(false));
    }

    #[test]
    fn skips_other_peripherals_and_coarse_or_invalid_percentages() {
        let properties = VariantDict::new(None);
        properties.insert("Type", 6_u32);
        properties.insert("Vendor", "Razer USA, Ltd");
        properties.insert("Percentage", 50_f64);
        assert!(upower_reading(&properties).is_none());

        properties.insert("Type", 5_u32);
        properties.insert("BatteryLevel", 6_u32);
        assert!(upower_reading(&properties).is_none());

        properties.insert("BatteryLevel", 1_u32);
        properties.insert("IsPresent", false);
        assert!(upower_reading(&properties).is_none());
        properties.insert("IsPresent", true);
        properties.insert("Model", "Mouse");
        properties.insert("Vendor", "Other vendor");
        assert_eq!(upower_reading(&properties).unwrap().percent, 50);
        assert_eq!(percentage(-1.0), None);
        assert_eq!(percentage(f64::NAN), None);
    }

    #[test]
    fn bluez_uses_the_battery_of_connected_mice() {
        let device = VariantDict::new(None);
        let battery = VariantDict::new(None);
        device.insert("Connected", true);
        device.insert("Appearance", 0x03c2_u16);
        battery.insert("Percentage", 73_u8);
        let reading = bluez_reading(&device, &battery).unwrap();
        assert_eq!((reading.percent, reading.charging), (73, None));
        device.insert("Appearance", 0x03c1_u16);
        assert!(bluez_reading(&device, &battery).is_none());
        device.insert("Appearance", 0_u16);
        device.insert("Class", 0x0580_u32);
        assert!(bluez_reading(&device, &battery).is_some());
        device.insert("Connected", false);
        assert!(bluez_reading(&device, &battery).is_none());
    }
}
