use std::{io, thread, time::Duration};

use hidapi::HidDevice;

use super::{Charge, Model, Protocol::Razer, Result, model};

const VENDOR: u16 = 0x1532;
const REPORT_SIZE: usize = 91;
const GET_BATTERY: u8 = 0x80;
const GET_CHARGING: u8 = 0x84;

#[derive(Clone, Copy)]
pub(super) struct Profile {
    pub(super) interface: u8,
    transaction: u8,
    initial_wait_ms: u16,
    charging: Charging,
}

#[derive(Clone, Copy)]
enum Charging {
    Query,
    Replaceable,
    Unknown,
}

const MODERN: Profile = Profile {
    interface: 0,
    transaction: 0x1f,
    initial_wait_ms: 30,
    charging: Charging::Query,
};
const REPLACEABLE: Profile = Profile {
    charging: Charging::Replaceable,
    ..MODERN
};
// OpenRazer gives the low-power Atheris and Orochi receivers 400 ms,
// longer than the previous entire retry budget.
const LOW_POWER: Profile = Profile {
    initial_wait_ms: 400,
    ..REPLACEABLE
};
const LEVEL_ONLY: Profile = Profile {
    charging: Charging::Unknown,
    ..MODERN
};
const INTERFACE_3: Profile = Profile {
    interface: 3,
    ..MODERN
};
const TRANSACTION_3F: Profile = Profile {
    transaction: 0x3f,
    ..MODERN
};
const LEGACY: Profile = Profile {
    transaction: 0xff,
    ..MODERN
};
// Older wired and dock models need only 600 microseconds in OpenRazer.
// The Viper Ultimate shares the transaction byte, but needs the longer wait.
const CLASSIC: Profile = Profile {
    initial_wait_ms: 1,
    ..LEGACY
};
const LEGACY_REPLACEABLE: Profile = Profile {
    transaction: 0xff,
    ..REPLACEABLE
};

pub(super) const MODELS: &[Model] = &[
    model(
        VENDOR,
        &[0x00c0, 0x00c1],
        "Razer Viper V3 Pro",
        Razer(MODERN),
    ),
    model(VENDOR, &[0x0062], "Razer Atheris", Razer(LOW_POWER)),
    model(
        VENDOR,
        &[0x00d3, 0x00d4],
        "Razer Basilisk Mobile",
        Razer(LEVEL_ONLY),
    ),
    model(
        VENDOR,
        &[0x0086, 0x0088],
        "Razer Basilisk Ultimate",
        Razer(MODERN),
    ),
    model(
        VENDOR,
        &[0x00aa, 0x00ab],
        "Razer Basilisk V3 Pro",
        Razer(MODERN),
    ),
    model(
        VENDOR,
        &[0x00cc, 0x00cd],
        "Razer Basilisk V3 Pro 35K",
        Razer(MODERN),
    ),
    model(
        VENDOR,
        &[0x00d6, 0x00d7],
        "Razer Basilisk V3 Pro 35K Phantom Green Edition",
        Razer(MODERN),
    ),
    model(
        VENDOR,
        &[0x00b9],
        "Razer Basilisk V3 X HyperSpeed",
        Razer(REPLACEABLE),
    ),
    model(
        VENDOR,
        &[0x00eb, 0x00ea],
        "Razer Basilisk V4 HyperSpeed",
        Razer(INTERFACE_3),
    ),
    model(
        VENDOR,
        &[0x00e2, 0x00e3],
        "Razer Basilisk V4 Pro",
        Razer(INTERFACE_3),
    ),
    model(
        VENDOR,
        &[0x0083],
        "Razer Basilisk X HyperSpeed",
        Razer(LEGACY_REPLACEABLE),
    ),
    model(
        VENDOR,
        &[0x00da, 0x00db],
        "Razer Cobra HyperSpeed",
        Razer(MODERN),
    ),
    model(VENDOR, &[0x00af, 0x00b0], "Razer Cobra Pro", Razer(MODERN)),
    model(
        VENDOR,
        &[0x007c, 0x007d],
        "Razer DeathAdder V2 Pro",
        Razer(TRANSACTION_3F),
    ),
    model(
        VENDOR,
        &[0x009c],
        "Razer DeathAdder V2 X HyperSpeed",
        Razer(REPLACEABLE),
    ),
    model(
        VENDOR,
        &[0x00c4, 0x00c5],
        "Razer DeathAdder V3 HyperSpeed",
        Razer(MODERN),
    ),
    model(
        VENDOR,
        &[0x00b6, 0x00c2, 0x00b7, 0x00c3],
        "Razer DeathAdder V3 Pro",
        Razer(MODERN),
    ),
    model(
        VENDOR,
        &[0x00be, 0x00bf, 0x00ef, 0x00f0],
        "Razer DeathAdder V4 Pro",
        Razer(MODERN),
    ),
    model(
        VENDOR,
        &[0x00b3],
        "Razer HyperPolling Wireless Dongle",
        Razer(MODERN),
    ),
    model(
        VENDOR,
        &[0x0059, 0x005a],
        "Razer Lancehead",
        Razer(TRANSACTION_3F),
    ),
    model(
        VENDOR,
        &[0x0070, 0x006f],
        "Razer Lancehead Wireless",
        Razer(MODERN),
    ),
    model(
        VENDOR,
        &[0x0024, 0x0025],
        "Razer Mamba (2012)",
        Razer(CLASSIC),
    ),
    model(
        VENDOR,
        &[0x0044, 0x0045],
        "Razer Mamba Chroma",
        Razer(CLASSIC),
    ),
    model(
        VENDOR,
        &[0x0073, 0x0072],
        "Razer Mamba Wireless (2018)",
        Razer(TRANSACTION_3F),
    ),
    model(VENDOR, &[0x001f], "Razer Naga Epic", Razer(CLASSIC)),
    model(
        VENDOR,
        &[0x003e, 0x003f],
        "Razer Naga Epic Chroma",
        Razer(CLASSIC),
    ),
    model(VENDOR, &[0x008f, 0x0090], "Razer Naga Pro", Razer(MODERN)),
    model(
        VENDOR,
        &[0x00b4],
        "Razer Naga V2 HyperSpeed",
        Razer(REPLACEABLE),
    ),
    model(
        VENDOR,
        &[0x00a7, 0x00a8],
        "Razer Naga V2 Pro",
        Razer(MODERN),
    ),
    model(VENDOR, &[0x00e7], "Razer Naga V3 Pro", Razer(MODERN)),
    model(
        VENDOR,
        &[0x00e8],
        "Razer Naga V3 Pro",
        Razer(Profile {
            initial_wait_ms: 100,
            ..INTERFACE_3
        }),
    ),
    model(VENDOR, &[0x0094], "Razer Orochi V2", Razer(LOW_POWER)),
    model(
        VENDOR,
        &[0x00e0],
        "Razer Orochi V2 (2026)",
        Razer(LOW_POWER),
    ),
    model(VENDOR, &[0x0032], "Razer Ouroboros", Razer(CLASSIC)),
    model(VENDOR, &[0x0080, 0x0077], "Razer Pro Click", Razer(MODERN)),
    model(
        VENDOR,
        &[0x009a],
        "Razer Pro Click Mini",
        Razer(REPLACEABLE),
    ),
    model(
        VENDOR,
        &[0x00d0, 0x00d1],
        "Razer Pro Click V2",
        Razer(MODERN),
    ),
    model(
        VENDOR,
        &[0x00c7, 0x00c8],
        "Razer Pro Click V2 Vertical Edition",
        Razer(MODERN),
    ),
    model(
        VENDOR,
        &[0x009e, 0x009f],
        "Razer Viper Mini Signature Edition",
        Razer(MODERN),
    ),
    model(
        VENDOR,
        &[0x007a, 0x007b],
        "Razer Viper Ultimate",
        Razer(LEGACY),
    ),
    model(
        VENDOR,
        &[0x00a5, 0x00a6],
        "Razer Viper V2 Pro",
        Razer(MODERN),
    ),
    model(
        VENDOR,
        &[0x00b8],
        "Razer Viper V3 HyperSpeed",
        Razer(REPLACEABLE),
    ),
    model(
        VENDOR,
        &[0x00de, 0x00df],
        "Razer Viper V3 Pro SE",
        Razer(MODERN),
    ),
    model(
        VENDOR,
        &[0x00e5, 0x00e6],
        "Razer Viper V4 Pro",
        Razer(INTERFACE_3),
    ),
];

pub(super) fn read(device: &HidDevice, profile: Profile) -> Result<Charge> {
    let level = percent(query(device, profile, GET_BATTERY)?);
    let charging = match profile.charging {
        Charging::Query => match query(device, profile, GET_CHARGING) {
            Ok(0) => Some(false),
            Ok(1) => Some(true),
            _ => None,
        },
        Charging::Replaceable => Some(false),
        Charging::Unknown => None,
    };
    Ok((level, charging))
}

fn query(device: &HidDevice, profile: Profile, command: u8) -> Result<u8> {
    let request = request(profile.transaction, command);
    device.send_feature_report(&request)?;

    let mut delay = profile.initial_wait_ms;
    let mut retried = false;
    for attempt in 0..5 {
        thread::sleep(Duration::from_millis(delay.into()));
        delay = 30;
        let mut report = [0; REPORT_SIZE];
        let size = device.get_feature_report(&mut report)?;
        match response(&report[..size], command)? {
            Reply::Value(value) => return Ok(value),
            Reply::Pending => continue,
            // A sleeping receiver can time out on the first radio exchange.
            // Only resend on an explicit timeout, never while it is busy.
            Reply::Timeout if !retried && attempt < 4 => {
                retried = true;
                thread::sleep(Duration::from_millis(10));
                device.send_feature_report(&request)?;
                delay = profile.initial_wait_ms.max(60);
            }
            Reply::Timeout => break,
        }
    }

    Err(format!("No response to Razer battery command {command:#04x}").into())
}

fn request(transaction: u8, command: u8) -> [u8; REPORT_SIZE] {
    // hidraw prefixes the 90-byte payload with a report ID.
    let mut report = [0; REPORT_SIZE];
    report[2] = transaction;
    report[6..9].copy_from_slice(&[2, 7, command]);
    report[89] = report[3..89].iter().fold(0, |crc, byte| crc ^ byte);
    report
}

#[derive(Debug, PartialEq, Eq)]
enum Reply {
    Pending,
    Timeout,
    Value(u8),
}

fn response(report: &[u8], command: u8) -> Result<Reply> {
    if report.len() != REPORT_SIZE {
        return Err(
            io::Error::new(io::ErrorKind::InvalidData, "Incomplete Razer HID response").into(),
        );
    }
    if report[3..5] != [0, 0] || report[7..9] != [7, command] {
        return Ok(Reply::Pending);
    }
    match report[1] {
        0x00 | 0x01 => Ok(Reply::Pending),
        0x02 if report[6] >= 2 => Ok(Reply::Value(report[10])),
        0x04 => Ok(Reply::Timeout),
        status => Err(format!(
            "Razer battery command {command:#04x} returned status {status:#04x}"
        )
        .into()),
    }
}

fn percent(raw: u8) -> u8 {
    ((u16::from(raw) * 100 + 127) / 255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_battery_commands_for_each_transaction() {
        for transaction in [0x1f, 0x3f, 0xff] {
            for (command, checksum) in [(GET_BATTERY, 0x85), (GET_CHARGING, 0x81)] {
                let report = request(transaction, command);
                assert_eq!(&report[..9], &[0, 0, transaction, 0, 0, 0, 2, 7, command]);
                assert_eq!(&report[89..], &[checksum, 0]);
            }
        }
    }

    #[test]
    fn reads_only_successful_replies_for_the_requested_command() {
        let mut report = request(0x3f, GET_BATTERY);
        assert_eq!(response(&report, GET_BATTERY).unwrap(), Reply::Pending);
        report[1] = 1;
        assert_eq!(response(&report, GET_BATTERY).unwrap(), Reply::Pending);
        report[1] = 2;
        report[10] = 0x1d;
        assert_eq!(response(&report, GET_BATTERY).unwrap(), Reply::Value(0x1d));
        assert_eq!(percent(0x1d), 11);
        assert_eq!([0, 127, 186, 255].map(percent), [0, 50, 73, 100]);
        assert_eq!(response(&report, GET_CHARGING).unwrap(), Reply::Pending);
        report[1] = 4;
        assert_eq!(response(&report, GET_BATTERY).unwrap(), Reply::Timeout);
        assert_eq!(response(&report, GET_CHARGING).unwrap(), Reply::Pending);
        report[1] = 5;
        assert!(response(&report, GET_BATTERY).is_err());
        assert!(response(&report[..90], GET_BATTERY).is_err());
    }
}
