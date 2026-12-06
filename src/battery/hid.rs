mod vendors;

use std::{fmt::Write, io, thread, time::Duration};

use hidapi::{HidApi, HidDevice};

use super::{Reading, Result};

const RAZER: u16 = 0x1532;
const REPORT_SIZE: usize = 91;
const TRANSACTION: u8 = 0x1f;
const GET_BATTERY: u8 = 0x80;
const GET_CHARGING: u8 = 0x84;
const VIPER_V3_PRO_PRODUCTS: [u16; 2] = [0x00c0, 0x00c1];
const VIPER_V3_PRO_INTERFACE: u8 = 0;

pub(super) fn read() -> Result<Reading> {
    let api = HidApi::new()?;
    let mut last_error = None;

    // Prefer the cable when the receiver is still plugged in.
    for product in VIPER_V3_PRO_PRODUCTS {
        for device in api.device_list().filter(|device| {
            device.vendor_id() == RAZER
                && device.product_id() == product
                && device.interface_number() == i32::from(VIPER_V3_PRO_INTERFACE)
        }) {
            match device
                .open_device(&api)
                .map_err(Into::into)
                .and_then(read_device)
            {
                Ok(reading) => return Ok(reading),
                Err(error) => last_error = Some(error),
            }
        }
    }

    vendors::read(&api).unwrap_or_else(|| {
        Err(last_error.unwrap_or_else(|| "No mouse is reporting battery data".into()))
    })
}

pub(super) fn udev_rules() -> String {
    let mut rules = String::from("# Mouse Battery USB access for the active desktop user.\n");
    append_rule(
        &mut rules,
        RAZER,
        &VIPER_V3_PRO_PRODUCTS,
        &format!(r#"ATTRS{{bInterfaceNumber}}=="{VIPER_V3_PRO_INTERFACE:02x}""#),
    );
    vendors::append_rules(&mut rules);
    rules
}

fn append_rule(rules: &mut String, vendor: u16, products: &[u16], interface: &str) {
    let products = products
        .iter()
        .map(|id| format!("{id:04x}"))
        .collect::<Vec<_>>()
        .join("|");
    writeln!(
        rules,
        r#"SUBSYSTEM=="hidraw", ENV{{ID_VENDOR_ID}}=="{vendor:04x}", ENV{{ID_MODEL_ID}}=="{products}", {interface}, TAG+="uaccess""#
    )
    .unwrap();
}

pub(super) fn list_usb() {
    for (vendor, product, name) in usb_devices() {
        println!("{vendor:04x}:{product:04x}\t{name}");
    }
}

fn usb_devices() -> impl Iterator<Item = (u16, u16, &'static str)> {
    VIPER_V3_PRO_PRODUCTS
        .into_iter()
        .map(|product| (RAZER, product, "Razer Viper V3 Pro"))
        .chain(vendors::usb_devices())
}

fn read_device(device: HidDevice) -> Result<Reading> {
    let percent = percent(query(&device, GET_BATTERY)?);
    let charging = match query(&device, GET_CHARGING) {
        Ok(0) => Some(false),
        Ok(1) => Some(true),
        _ => None,
    };
    Ok(Reading {
        model: "Razer Viper V3 Pro".into(),
        percent,
        charging,
    })
}

fn query(device: &HidDevice, command: u8) -> Result<u8> {
    device.send_feature_report(&request(command))?;

    for _ in 0..3 {
        thread::sleep(Duration::from_millis(30));
        let mut report = [0; REPORT_SIZE];
        let size = device.get_feature_report(&mut report)?;
        if let Some(value) = response(&report[..size], command)? {
            return Ok(value);
        }
    }

    Err(format!("No response to HID command {command:#04x}").into())
}

fn request(command: u8) -> [u8; REPORT_SIZE] {
    // The hidraw buffer starts with a report ID, followed by the 90-byte payload.
    let mut report = [0; REPORT_SIZE];
    report[2] = TRANSACTION;
    report[6..9].copy_from_slice(&[2, 7, command]);
    report[89] = report[3..89].iter().fold(0, |crc, byte| crc ^ byte);
    report
}

fn response(report: &[u8], command: u8) -> Result<Option<u8>> {
    if report.len() != REPORT_SIZE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Incomplete HID response").into());
    }

    match report[1] {
        0x00 | 0x01 => Ok(None),
        0x02 if report[2] == TRANSACTION && report[7..9] == [7, command] && report[6] >= 2 => {
            Ok(Some(report[10]))
        }
        status => Err(format!(
            "Unexpected response to HID command {command:#04x} (status {status:#04x})"
        )
        .into()),
    }
}

fn percent(raw: u8) -> u8 {
    ((u16::from(raw) * 100 + 127) / 255) as u8
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn shipped_udev_rules_match_usb_catalog() {
        assert_eq!(include_str!("../../70-mouse-battery.rules"), udev_rules());
    }

    #[test]
    fn readme_covers_supported_usb_ids_with_unique_model_rows() {
        let readme = include_str!("../../README.md");
        let (_, section) = readme.split_once("### Direct USB models\n").unwrap();
        let (table, _) = section.split_once("\n## ").unwrap();
        let mut documented = BTreeSet::new();
        let mut names = BTreeSet::new();
        for line in table.lines() {
            let Some((name, ids)) = line
                .strip_prefix("| ")
                .and_then(|row| row.strip_suffix(" |"))
                .and_then(|row| row.split_once(" | "))
                .filter(|(_, ids)| ids.starts_with('`'))
            else {
                continue;
            };
            assert!(names.insert(name), "Repeated README row for {name}");
            for id in ids.split(", ") {
                documented.insert(id.trim_matches('`').to_owned());
            }
        }

        let mut supported: Vec<_> = usb_devices()
            .map(|(vendor, product, _)| format!("{vendor:04x}:{product:04x}"))
            .collect();
        supported.sort_unstable();
        assert!(supported.windows(2).all(|pair| pair[0] != pair[1]));
        assert_eq!(documented.into_iter().collect::<Vec<_>>(), supported);
    }

    #[test]
    fn encodes_unnumbered_feature_reports() {
        for (command, checksum) in [(GET_BATTERY, 0x85), (GET_CHARGING, 0x81)] {
            let report = request(command);
            assert_eq!(&report[..9], &[0, 0, 0x1f, 0, 0, 0, 2, 7, command]);
            assert_eq!(&report[89..], &[checksum, 0]);
        }
    }

    #[test]
    fn parses_battery_and_charging_responses() {
        let mut report = [0; REPORT_SIZE];
        report[..11].copy_from_slice(&[0, 2, 0x1f, 0, 0, 0, 2, 7, 0x80, 0, 0x1d]);
        assert_eq!(
            response(&report, GET_BATTERY).unwrap().map(percent),
            Some(11)
        );
        assert_eq!([0, 127, 186, 255].map(percent), [0, 50, 73, 100]);
        report[8] = GET_CHARGING;
        report[10] = 1;
        assert_eq!(response(&report, GET_CHARGING).unwrap(), Some(1));
    }

    #[test]
    fn retries_pending_responses_and_rejects_errors() {
        let mut report = request(GET_BATTERY);
        assert_eq!(response(&report, GET_BATTERY).unwrap(), None);
        report[1] = 0x04;
        assert!(response(&report, GET_BATTERY).is_err());
        report[1] = 0x02;
        assert!(response(&report, GET_CHARGING).is_err());
        assert!(response(&report[..90], GET_BATTERY).is_err());
    }
}
