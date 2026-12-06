mod logitech;

use std::{
    thread,
    time::{Duration, Instant},
};

use hidapi::{BusType, DeviceInfo, HidApi, HidDevice};

use super::super::{Reading, Result};

const NO_REPLY: &str = "No battery response from the receiver";
type Charge = (u8, Option<bool>);

#[derive(Clone, Copy)]
enum Protocol {
    Compx,
    Realtek,
    Feature83,
    Attack83,
    MchoseG7,
    Aerox(u8),
    Rival,
    Inphic,
    Rapoo,
    Vaxee,
    Logitech,
}

impl Protocol {
    fn control(self, device: &DeviceInfo) -> bool {
        let usage = (device.usage_page(), device.usage());
        match self {
            Self::Compx => usage == (0xff02, 2),
            Self::Realtek => device.interface_number() == 2 && usage == (0xff01, 1),
            Self::Feature83 => usage.0 == 0xffff,
            Self::Attack83 => matches!(usage, (0xffff, 0) | (0xff00, 1)),
            Self::MchoseG7 => usage.0 == 0xff01,
            Self::Aerox(_) | Self::Rival => usage == (0xffc0, 1),
            Self::Inphic => usage == (0x000a, 0),
            Self::Rapoo => device.interface_number() == 1 && matches!(usage, (0xff00, 2 | 0x0e)),
            Self::Vaxee => usage.0 == 0xff05,
            Self::Logitech => matches!(usage, (0xff00, 2) | (0xff43, 0x0302)),
        }
    }

    fn interface(self) -> &'static str {
        match self {
            Self::Realtek | Self::Logitech => r#"ATTRS{bInterfaceNumber}=="02""#,
            Self::Rapoo => r#"ATTRS{bInterfaceNumber}=="01""#,
            _ => r#"ATTRS{bInterfaceSubClass}=="00""#,
        }
    }
}

struct Model {
    vendor: u16,
    products: &'static [u16],
    name: &'static str,
    protocol: Protocol,
}

const fn model(
    vendor: u16,
    products: &'static [u16],
    name: &'static str,
    protocol: Protocol,
) -> Model {
    Model {
        vendor,
        products,
        name,
        protocol,
    }
}

use Protocol::*;

const MODELS: &[Model] = &[
    model(0x373b, &[0x11b6, 0x11d9], "ATK A9 Ultimate", Compx),
    model(0x373b, &[0x11fe], "ATK A9 Max Ultra 2.0", Compx),
    model(0x373b, &[0x10c9], "ATK A9 SE or VXE R1 SE", Compx),
    model(0x373b, &[0x101a], "ATK X1 Pro", Compx),
    model(0x373b, &[0x101b], "ATK Fire X 8K", Compx),
    model(0x373b, &[0x1286], "ATK X1 Ultimate 2.0+", Compx),
    model(0x3554, &[0xf58f, 0xf58e], "VXE R1 SE+", Compx),
    model(0x373b, &[0x1085], "VXE R1 SE+", Compx),
    model(0x3554, &[0xf58c, 0xf58a], "VXE R1 Pro / Pro Max", Compx),
    model(0x373b, &[0x1273], "VXE R1 Pro Max", Compx),
    model(0x3554, &[0xf506, 0xf505], "VGN Dragonfly 4K", Compx),
    model(
        0x3554,
        &[0xf507, 0xf508, 0xf509],
        "Pulsar X2 V2 family",
        Compx,
    ),
    model(
        0x3710,
        &[0x3414, 0x3510, 0x5406],
        "Pulsar CrazyLight family",
        Compx,
    ),
    model(0x373e, &[0x001c, 0x001e], "LAMZU Maya X", Feature83),
    model(
        0x3554,
        &[0xf50f, 0xf50d, 0xf510],
        "LAMZU Atlantis / Thorn family",
        Compx,
    ),
    model(0x3554, &[0xf57c, 0xf57d], "Kysona M600", Compx),
    model(0x3554, &[0xf526, 0xf527], "Zaopin Z2 4K", Compx),
    model(0x3554, &[0xf520, 0xf523], "Teevolution Terra Pro", Compx),
    model(0x3554, &[0xf5f6, 0xf5f7], "Scyrox 8K mouse", Compx),
    model(
        0x3554,
        &[0xf5de, 0xf5df, 0xf5dc],
        "Cougar Revenger Pro",
        Compx,
    ),
    model(0x3554, &[0xf54b], "GravaStar Mercury X Pro", Compx),
    model(
        0x3770,
        &[0x0100, 0x0200, 0x0300],
        "Hitscan Hyperlight",
        Compx,
    ),
    model(0x33e4, &[0x3854], "G-Wolves 8K mouse", Compx),
    model(0x1b1c, &[0x2b2a], "Corsair Sabre v2 Pro Ultralight", Compx),
    model(
        0x373e,
        &[0x0046, 0x0047],
        "Attack Shark R5 Ultra",
        Feature83,
    ),
    model(0x373e, &[0x0021, 0x0022], "Attack Shark R6", Attack83),
    model(0x373e, &[0x003a, 0x003b], "Attack Shark R8", Attack83),
    model(0x373e, &[0x0051, 0x0050], "Attack Shark M5 Ultra", Attack83),
    model(0x3554, &[0xfb43, 0xfb44], "Attack Shark R11 Ultra", Compx),
    model(0x1d57, &[0xfa60], "Attack Shark mouse", Inphic),
    model(0x1d57, &[0xfa65], "Inphic In9 Pro", Inphic),
    model(
        0x2023,
        &[0xf019, 0xf013, 0xf015],
        "MCHOSE A5 Pro Max",
        Feature83,
    ),
    model(0x5253, &[0x0031, 0x1020], "MCHOSE M7 / L7", Realtek),
    model(0x3837, &[0x4018, 0x100a], "MCHOSE A7 V2 Pro", Realtek),
    model(0x3837, &[0x100b], "MCHOSE A7 V2 Ultra", Realtek),
    model(0xa8a5, &[0x2255], "MCHOSE G7", MchoseG7),
    model(
        0x1038,
        &[0x183a],
        "SteelSeries Aerox 3 Wireless",
        Aerox(0x92),
    ),
    model(
        0x1038,
        &[0x1838, 0x1878],
        "SteelSeries Aerox 3 Wireless",
        Aerox(0xd2),
    ),
    model(
        0x1038,
        &[0x1852, 0x185c, 0x1860],
        "SteelSeries Aerox 5 Wireless",
        Aerox(0xd2),
    ),
    model(
        0x1038,
        &[0x1854, 0x185e, 0x1862],
        "SteelSeries Aerox 5 Wireless",
        Aerox(0x92),
    ),
    model(
        0x1038,
        &[0x1858, 0x1874],
        "SteelSeries Aerox 9 Wireless",
        Aerox(0xd2),
    ),
    model(
        0x1038,
        &[0x185a, 0x1876],
        "SteelSeries Aerox 9 Wireless",
        Aerox(0x92),
    ),
    model(0x1038, &[0x1842], "SteelSeries Prime Wireless", Aerox(0x92)),
    model(0x1038, &[0x1840], "SteelSeries Prime Wireless", Aerox(0xd2)),
    model(
        0x1038,
        &[0x184a],
        "SteelSeries Prime Mini Wireless",
        Aerox(0x92),
    ),
    model(
        0x1038,
        &[0x1848],
        "SteelSeries Prime Mini Wireless",
        Aerox(0xd2),
    ),
    model(0x1038, &[0x1830], "SteelSeries Rival 3 Wireless", Rival),
    model(
        0x1038,
        &[0x1872],
        "SteelSeries Rival 3 Wireless Gen 2",
        Rival,
    ),
    model(0x24ae, &[0x185a], "Rapoo VT9 Pro", Rapoo),
    model(0x36a7, &[0xa887], "WLmouse Beast X", Feature83),
    model(0x36a7, &[0xa868], "WLmouse Beast X Mini Pro", Feature83),
    model(0x36a7, &[0xa881, 0xa880], "WLmouse Beast X Max", Feature83),
    model(
        0x3057,
        &[0x1001, 0x1002, 0x2001, 0x2002],
        "VAXEE mouse",
        Vaxee,
    ),
    model(
        0x046d,
        &[
            0xc548, 0xc52b, 0xc532, 0xc539, 0xc53a, 0xc53d, 0xc53f, 0xc541, 0xc545, 0xc547, 0xc54d,
            0xc54f,
        ],
        "Logitech mouse",
        Logitech,
    ),
];

pub(super) fn read(api: &HidApi) -> Option<Result<Reading>> {
    let mut last_error = None;
    for spec in MODELS {
        for &product in spec.products {
            for info in api.device_list().filter(|info| {
                matches!(info.bus_type(), BusType::Usb)
                    && (info.vendor_id(), info.product_id()) == (spec.vendor, product)
                    && spec.protocol.control(info)
            }) {
                let result = info
                    .open_device(api)
                    .map_err(Into::into)
                    .and_then(|device| read_model(&device, spec, product));
                match result {
                    Ok(reading) => return Some(Ok(reading)),
                    Err(error) => last_error = Some(error),
                }
            }
        }
    }
    last_error.map(Err)
}

pub(super) fn udev_rules() {
    for spec in MODELS {
        let products = spec
            .products
            .iter()
            .map(|id| format!("{id:04x}"))
            .collect::<Vec<_>>()
            .join("|");
        let vendor = spec.vendor;
        let interface = spec.protocol.interface();
        println!(
            r#"SUBSYSTEM=="hidraw", ENV{{ID_VENDOR_ID}}=="{vendor:04x}", ENV{{ID_MODEL_ID}}=="{products}", {interface}, TAG+="uaccess""#
        );
    }
}

pub(super) fn list_usb() {
    for spec in MODELS {
        for product in spec.products {
            println!("{:04x}:{product:04x}\t{}", spec.vendor, spec.name);
        }
    }
}

fn read_model(device: &HidDevice, spec: &Model, product: u16) -> Result<Reading> {
    let mut name = spec.name.into();
    let result = match spec.protocol {
        Compx => {
            let mut request = [0; 17];
            request[..2].copy_from_slice(&[8, 4]);
            request[16] = 0x49;
            output(device, &request, parse_compx)?
        }
        Realtek => read_realtek(device)?,
        Feature83 | Attack83 => feature83(device)?,
        MchoseG7 => {
            let mut request = [0; 65];
            request[..9].copy_from_slice(&[0, 0x55, 0x30, 0xa5, 0x0b, 0x2e, 1, 1, 1]);
            output(device, &request, |data| {
                if !data.starts_with(&[0xaa, 0x30]) {
                    return None;
                }
                charge(*data.get(8)?, *data.get(9)?)
            })?
        }
        Aerox(command) => {
            let mut request = [0; 64];
            request[1] = command;
            output(device, &request, |frame| parse_aerox(frame, command))?
        }
        Rival => {
            let mut request = [0; 64];
            request[1..3].copy_from_slice(&[0xaa, 1]);
            output(device, &request, parse_rival)?
        }
        Inphic => {
            let ((percent, charging), model_name) =
                input(device, Duration::from_millis(2500), |data| {
                    parse_inphic(data, product)
                })?
                .ok_or(NO_REPLY)?;
            return Ok(Reading {
                percent,
                charging,
                model: model_name.into(),
            });
        }
        Rapoo => input(device, Duration::from_millis(2500), parse_rapoo)?,
        Vaxee => read_vaxee(device)?,
        Logitech => {
            let (model_name, reading) = logitech::read(device)?.ok_or(NO_REPLY)?;
            if let Some(model_name) = model_name {
                name = model_name;
            }
            Some(reading)
        }
    };
    let (percent, charging) = result.ok_or(NO_REPLY)?;
    Ok(Reading {
        model: name,
        percent,
        charging,
    })
}

fn output<T>(
    device: &HidDevice,
    request: &[u8],
    parse: impl Fn(&[u8]) -> Option<T>,
) -> Result<Option<T>> {
    let written = device.write(request)?;
    if written != request.len() {
        return Err("Incomplete HID request".into());
    }
    input(device, Duration::from_millis(400), parse)
}

fn input<T>(
    device: &HidDevice,
    timeout: Duration,
    parse: impl Fn(&[u8]) -> Option<T>,
) -> Result<Option<T>> {
    let until = Instant::now() + timeout;
    let mut frame = [0; 128];
    while let Some(remaining) = until.checked_duration_since(Instant::now()) {
        let size = device.read_timeout(&mut frame, remaining.as_millis().max(1) as i32)?;
        if let Some(result) = parse(&frame[..size]) {
            return Ok(Some(result));
        }
        if size == 0 {
            break;
        }
    }
    Ok(None)
}

fn parse_compx(data: &[u8]) -> Option<Charge> {
    let frame = data.get(..17)?;
    if !frame.starts_with(&[8, 4]) || frame.iter().copied().fold(0u8, u8::wrapping_add) != 0x55 {
        return None;
    }
    (frame[6] <= 100).then_some((
        frame[6],
        match frame[7] {
            0 | 2 => Some(false),
            1 => Some(true),
            _ => None,
        },
    ))
}

fn read_realtek(device: &HidDevice) -> Result<Option<Charge>> {
    for (report_id, size) in [(0x11, 21), (0x12, 65)] {
        let mut request = [0xff; 65];
        request[..2].copy_from_slice(&[report_id, 0xf9]);
        for _ in 0..2 {
            if device.send_feature_report(&request[..size]).is_err() {
                break;
            }
            thread::sleep(Duration::from_millis(90));
            let mut response = [0; 65];
            response[0] = report_id;
            if let Ok(len) = device.get_feature_report(&mut response[..size]) {
                if let Some(reading) = parse_realtek(&response[..len], report_id) {
                    return Ok(Some(reading));
                }
            }
        }
    }
    Ok(None)
}

fn parse_realtek(data: &[u8], report_id: u8) -> Option<Charge> {
    if !data.starts_with(&[report_id, 0xf9]) {
        return None;
    }
    let payload = data.get(2..13)?;
    if !matches!(
        u16::from_le_bytes([!payload[0], !payload[1]]),
        0x5253 | 0x3837
    ) {
        return None;
    }
    charge(!payload[9], !payload[10])
}

fn feature83(device: &HidDevice) -> Result<Option<Charge>> {
    let mut request = [0; 65];
    request[3..7].copy_from_slice(&[2, 2, 0, 0x83]);
    device.send_feature_report(&request)?;
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(30));
        let mut response = [0; 65];
        let length = device.get_feature_report(&mut response)?;
        if let Some(result) = parse_feature83(&response[..length]) {
            return Ok(Some(result));
        }
    }
    Ok(None)
}

fn parse_feature83(data: &[u8]) -> Option<Charge> {
    let frame = data.strip_prefix(&[0]).unwrap_or(data);
    if !matches!(frame.first(), Some(0xa1 | 0xa2)) || frame.get(3..6) != Some(&[2, 0, 0x83]) {
        return None;
    }
    charge(*frame.get(7)?, frame[6])
}

fn read_vaxee(device: &HidDevice) -> Result<Option<Charge>> {
    let Some(level @ 0..=20) = vaxee_value(device, 0x0b)? else {
        return Ok(None);
    };
    let charging = vaxee_value(device, 0x10)
        .ok()
        .flatten()
        .map(|value| value != 0);
    Ok(Some((level * 5, charging)))
}

fn vaxee_value(device: &HidDevice, command: u8) -> Result<Option<u8>> {
    let mut request = [0; 64];
    let header = [0x0e, 0xa5, command];
    request[..3].copy_from_slice(&header);
    request[3..5].copy_from_slice(&[1, 1]);
    device.send_feature_report(&request)?;
    thread::sleep(Duration::from_millis(100));
    let mut response = [0; 65];
    response[0] = header[0];
    let len = device.get_feature_report(&mut response)?;
    let data = &response[..len];
    Ok(data
        .strip_prefix(&header)
        .and_then(|payload| payload.get(2))
        .copied())
}

fn parse_aerox(data: &[u8], command: u8) -> Option<Charge> {
    let frame = data
        .strip_prefix(&[0])
        .unwrap_or(data)
        .strip_prefix(&[command])?;
    let flags = *frame.first()?;
    let level = flags & 0x7f;
    let percent = match level {
        1..=21 => (level - 1) * 5,
        22..=100 => level,
        _ => return None,
    };
    Some((percent, Some(flags & 0x80 != 0)))
}

fn parse_rival(data: &[u8]) -> Option<Charge> {
    let frame = if data.len() > 3 {
        data.strip_prefix(&[0]).unwrap_or(data)
    } else {
        data
    };
    let frame = frame.strip_prefix(&[0xaa]).unwrap_or(frame);
    charge(*frame.first()?, *frame.get(2)?)
}

fn parse_inphic(data: &[u8], product: u16) -> Option<(Charge, &'static str)> {
    let [3, model_id, 0x40, state, level, ..] = data else {
        return None;
    };
    let name = match (product, model_id) {
        (0xfa60, 0x10) => "Attack Shark R1 / X6",
        (0xfa60, 0x55) => "Attack Shark X11",
        (0xfa60, 0x4e) => "Attack Shark X3 Max",
        (0xfa65, 0x95 | 0x90 | 0x93 | 0x99) => "Inphic In9 Pro",
        _ => return None,
    };
    let level = if *model_id == 0x10 {
        level.checked_mul(10)?
    } else {
        *level
    };
    let reading = match state {
        1 => charge(level, 0)?,
        3 => charge(level, 1)?,
        2 if !matches!(model_id, 0x10 | 0x4e) => (100, Some(false)),
        _ => return None,
    };
    Some((reading, name))
}

fn parse_rapoo(data: &[u8]) -> Option<Charge> {
    let [0xbb, 0xb0, 0x42, 0x20, 0x03, state @ (1 | 2), level, ..] = data else {
        return None;
    };
    charge(*level, state - 1)
}

fn charge(percent: u8, state: u8) -> Option<Charge> {
    (percent <= 100 && state <= 1).then_some((percent, Some(state == 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_compx_checksum_and_decodes_reported_charge() {
        let mut response = [
            8, 4, 0, 0, 0, 2, 0x23, 0, 0x0e, 0x94, 0, 0, 0, 0, 0, 0, 0x82,
        ];
        assert_eq!(parse_compx(&response), Some((35, Some(false))));
        response[7] = 1;
        assert_eq!(parse_compx(&response), None);
        response[16] -= 1;
        assert_eq!(parse_compx(&response), Some((35, Some(true))));
    }

    #[test]
    fn decodes_mchose_records_and_rejects_echoes() {
        let response = [
            0x11, 0xf9, 0xc8, 0xc7, 0xe7, 0xbf, 0xfa, 0xd5, 0xfd, 0xfb, 0xff, 0xaa, 0xfe, 0xaa,
            0xff, 0xff,
        ];
        assert_eq!(parse_realtek(&response, 0x11), Some((85, Some(true))));
        assert_eq!(parse_realtek(&[0xff; 21], 0x11), None);
    }

    #[test]
    fn decodes_captured_reports_from_other_receivers() {
        assert_eq!(
            parse_feature83(&[0, 0xa1, 0, 2, 2, 0, 0x83, 1, 91]),
            Some((91, Some(true)))
        );
        assert_eq!(parse_aerox(&[0xd2, 4], 0xd2), Some((15, Some(false))));
        assert_eq!(parse_aerox(&[0xd2, 0], 0xd2), None);
        assert_eq!(parse_rival(&[0xaa, 69, 0, 1]), Some((69, Some(true))));
        assert_eq!(
            parse_inphic(&[3, 0x10, 0x40, 3, 7], 0xfa60),
            Some(((70, Some(true)), "Attack Shark R1 / X6"))
        );
        assert!(parse_inphic(&[3, 0x10, 0x50, 3, 7], 0xfa60).is_none());
        assert_eq!(
            parse_rapoo(&[0xbb, 0xb0, 0x42, 0x20, 3, 1, 100]),
            Some((100, Some(false)))
        );
    }
}
