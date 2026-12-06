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
    let (paths,): (Vec<ObjectPath>,) = call(
        &bus,
        UPOWER,
        "/org/freedesktop/UPower",
        UPOWER,
        "EnumerateDevices",
        None,
    )?;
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

    let vendor = properties
        .lookup::<String>("Vendor")
        .ok()?
        .unwrap_or_default();
    let model = properties
        .lookup::<String>("Model")
        .ok()?
        .unwrap_or_default();
    if ![&vendor, &model].iter().any(|name| {
        name.split(|ch: char| !ch.is_ascii_alphanumeric())
            .any(|word| word.eq_ignore_ascii_case("razer"))
    }) {
        return None;
    }

    let percent = percentage(properties.lookup::<f64>("Percentage").ok()??)?;
    let charging = match properties.lookup::<u32>("State").ok().flatten() {
        Some(1) => Some(true),
        Some(2..=6) => Some(false),
        _ => None,
    };
    let model = if model.trim().is_empty() {
        "Razer mouse".into()
    } else {
        model
    };
    Some(Reading {
        model,
        percent,
        charging,
    })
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
        properties.insert("Model", "Razer Basilisk");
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
        assert!(upower_reading(&properties).is_none());
        assert_eq!(percentage(-1.0), None);
        assert_eq!(percentage(f64::NAN), None);
    }
}
