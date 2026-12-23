mod atk;
mod catalog;
mod extra;
mod hyperx;
mod logitech;
mod rapoo;
mod razer;

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    thread,
    time::{Duration, Instant},
};

use hidapi::{BusType, DeviceInfo, HidApi, HidDevice};

use super::{
    super::{Reading, Result},
    append_rule,
};

const NO_REPLY: &str = "No mouse battery reply";
type Charge = (u8, Option<bool>);

#[derive(Clone, Copy)]
enum GWolvesReport {
    Modern,
    Legacy { cable: bool },
}

#[derive(Clone, Copy)]
enum Protocol {
    Compx,
    Atk(atk::Channel),
    Realtek,
    Feature83,
    Attack83,
    MchoseG7,
    Aerox(u8),
    Rival,
    Rival650,
    Inphic,
    Rapoo(rapoo::Report),
    Vaxee,
    Logitech(logitech::Connection),
    GWolves(GWolvesReport),
    Msi,
    MsiPro,
    MsiGm41,
    CoolerMaster,
    Darmoshark,
    NinjaForce,
    ZowieCw,
    CorsairBragi,
    CorsairSlipstreamV2,
    RoyalKludge,
    Ajazz159,
    Aula580,
    Aula580Se,
    Aula590,
    Aula8k(bool),
    Asus(u8, bool),
    AsusOmni,
    Pulsefire(hyperx::Profile),
    Endgame4k,
    EndgameWe,
    Glorious,
    Keychron,
    Ninjutso(bool),
    Nzxt,
    Razer(razer::Profile),
}

// Only these two protocols change the query based on the HID collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Probe {
    Standard,
    Logitech(u8),
    GWolvesWithCompxFallback,
}

impl Protocol {
    fn probe(self, product: u16, usage: (u16, u16)) -> Option<Probe> {
        let supported = match self {
            Self::Atk(channel) => channel.matches(usage),
            Self::Compx => usage == (0xff02, 2),
            Self::Realtek => usage == (0xff01, 1),
            Self::Feature83 => usage.0 == 0xffff,
            Self::Attack83 => matches!(usage, (0xffff, 0) | (0xff00, 1)),
            Self::MchoseG7 => usage.0 == 0xff01,
            Self::Aerox(_) | Self::Rival => usage == (0xffc0, 1),
            Self::Rival650 | Self::Razer(_) => true,
            Self::Inphic => usage == (0x000a, 0),
            Self::Rapoo(report) => report.matches(usage),
            Self::Vaxee => usage.0 == 0xff05,
            Self::Logitech(_) => return logitech::report_id(product, usage).map(Probe::Logitech),
            Self::GWolves(_) if product == 0x3854 && usage == (0xff02, 2) => {
                return Some(Probe::GWolvesWithCompxFallback);
            }
            Self::GWolves(_) => usage.0 >= 0xff00,
            Self::Msi => matches!(usage, (0xff0d, 0x00b0) | (0xff00, 1)),
            Self::MsiPro => usage == (0x00ff, 1),
            Self::MsiGm41 => usage == (0xff10, 6),
            Self::CoolerMaster => usage.0 == 0xff0a,
            Self::Darmoshark => usage == (0xff0a, 1),
            Self::NinjaForce => usage == (0xffa0, 1),
            Self::ZowieCw => usage.0 == 0x00ff || usage.0 >= 0xff00,
            Self::CorsairBragi | Self::CorsairSlipstreamV2 => usage == (0xff42, 1),
            Self::RoyalKludge => matches!(usage, (0xff00 | 0xfff2, 1)),
            Self::Ajazz159 => usage == (0xffff, 2),
            Self::Aula580 => usage.0 == 0xff02,
            Self::Aula580Se => usage == (0xff00, 1),
            Self::Aula590 | Self::Ninjutso(_) => usage == (0xff01, 1),
            Self::Aula8k(_) => usage == (0xff1c, 0x0092),
            Self::Asus(_, _) => usage.0 >= 0xff00,
            Self::AsusOmni => usage == (0xff01, 3),
            Self::Pulsefire(profile) => profile.matches(usage),
            Self::Endgame4k => usage == (0xff01, 2),
            Self::EndgameWe => usage == (0xff02, 2),
            Self::Glorious => matches!(usage.0, 0xffa0 | 0xffff),
            Self::Keychron => usage == (0xffc1, 1),
            Self::Nzxt => usage == (0xffca, 1),
        };
        supported.then_some(Probe::Standard)
    }

    fn interface(self) -> Option<u8> {
        match self {
            Self::Razer(profile) => Some(profile.interface),
            Self::Asus(0, _) | Self::Rival650 => Some(0),
            Self::Realtek | Self::Asus(_, _) | Self::AsusOmni | Self::Glorious | Self::Ajazz159 => {
                Some(2)
            }
            Self::Pulsefire(profile) => profile.interface(),
            Self::Rapoo(_)
            | Self::Aula8k(_)
            | Self::EndgameWe
            | Self::Msi
            | Self::MsiPro
            | Self::MsiGm41 => Some(1),
            Self::CoolerMaster => Some(3),
            Self::Logitech(connection) => Some(connection.interface()),
            _ => None,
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
use catalog::MODELS;

fn models() -> impl Iterator<Item = &'static Model> {
    razer::MODELS
        .iter()
        .chain(MODELS)
        .chain(hyperx::MODELS)
        .chain(atk::MODELS)
        .chain(rapoo::MODELS)
}

fn products() -> impl Iterator<Item = (&'static Model, u16)> {
    models().flat_map(|spec| spec.products.iter().map(move |&product| (spec, product)))
}

pub(super) struct Devices {
    api: HidApi,
    candidates: Vec<(DeviceInfo, &'static Model, Probe)>,
}

// Group once by USB ID, retaining both catalog priority and the order of
// devices with identical IDs. Each supported USB ID has one catalog entry.
fn in_catalog_order<T>(
    devices: impl Iterator<Item = ((u16, u16), T)>,
) -> impl Iterator<Item = (&'static Model, T)> {
    let mut by_id = HashMap::new();
    for (id, device) in devices {
        by_id.entry(id).or_insert_with(Vec::new).push(device);
    }
    products().flat_map(move |(spec, product)| {
        by_id
            .remove(&(spec.vendor, product))
            .into_iter()
            .flatten()
            .map(move |device| (spec, device))
    })
}

impl Devices {
    pub(super) fn discover() -> Result<Self> {
        let mut api = HidApi::new()?;
        let mut candidates = Vec::new();
        let mut seen = HashSet::new();
        let usb = api
            .device_list()
            .filter(|info| matches!(info.bus_type(), BusType::Usb))
            .map(|info| ((info.vendor_id(), info.product_id()), info));
        for (spec, info) in in_catalog_order(usb) {
            if spec
                .protocol
                .interface()
                .is_some_and(|number| info.interface_number() != i32::from(number))
            {
                continue;
            }
            let Some(probe) = spec
                .protocol
                .probe(info.product_id(), (info.usage_page(), info.usage()))
            else {
                continue;
            };
            // hidapi lists one entry per usage, often sharing a single hidraw path.
            if seen.insert((info.path(), probe)) {
                candidates.push((info.clone(), spec, probe));
            }
        }
        api.reset_devices()?;
        Ok(Self { api, candidates })
    }

    pub(super) fn read(&self) -> Result<Reading> {
        let mut last_error = None;
        for (info, spec, probe) in &self.candidates {
            let result = info
                .open_device(&self.api)
                .map_err(Into::into)
                .and_then(|device| read_model(&device, spec, info, *probe));
            match result {
                Ok(reading) => return Ok(reading),
                Err(error) => last_error = Some(error),
            }
        }
        Err(last_error.unwrap_or_else(|| "No mouse is reporting battery data".into()))
    }
}

pub(super) fn append_rules(rules: &mut String) {
    // Group only IDs with identical permissions. Bound line length even for
    // vendors with hundreds of products.
    let mut groups = BTreeMap::new();
    for spec in models() {
        groups
            .entry((spec.vendor, spec.protocol.interface()))
            .or_insert_with(Vec::new)
            .extend_from_slice(spec.products);
    }
    for ((vendor, interface), mut products) in groups {
        products.sort_unstable();
        for chunk in products.chunks(32) {
            append_rule(rules, vendor, chunk, interface);
        }
    }
}

pub(super) fn usb_devices() -> impl Iterator<Item = (u16, u16, &'static str)> {
    products().map(|(spec, product)| (spec.vendor, product, spec.name))
}

fn read_model(
    device: &HidDevice,
    spec: &Model,
    info: &DeviceInfo,
    probe: Probe,
) -> Result<Reading> {
    let product = info.product_id();
    let mut name = None;
    let result = match spec.protocol {
        Compx => {
            if (spec.vendor, product) == (0x3554, 0xfb40)
                && !extra::check_reports(device, 8, 128, 128, 0)?
            {
                return Err("The USB interface does not expose the mouse battery report".into());
            }
            read_compx(device)?
        }
        Atk(channel) => atk::read(device, channel)?,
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
        Rival650 => output(device, &[0, 0xaa, 1], |frame| match frame {
            [level @ 0..=100, _, charging] => Some((*level, Some(*charging != 0))),
            _ => None,
        })?,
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
                device_id: info.path().to_string_lossy().into_owned(),
                minutes_to_full: None,
                minutes_to_empty: None,
            });
        }
        Rapoo(report) => {
            let (model_name, reading) = rapoo::read(device, report, spec)?.ok_or(NO_REPLY)?;
            name = Some(model_name.into());
            Some(reading)
        }
        Aula580 if extra::check_reports(device, 0, 256, 256, 0)? => extra::aula_580(device)?,
        Aula580Se if extra::check_reports(device, 0x0c, 0, 0, 256)? => extra::aula_580_se(device)?,
        Aula590 if extra::check_reports(device, 6, 0, 0, 320)? => extra::aula_590(device)?,
        Aula580 | Aula580Se | Aula590 => None,
        Aula8k(session)
            if info
                .product_string()
                .and_then(|name| name.get(..4))
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("aula"))
                && extra::check_reports(device, 4, 504, 504, 0)? =>
        {
            extra::aula_8k(device, session)?
        }
        Aula8k(_) => None,
        Asus(report_id, steps) => extra::asus(device, report_id, steps)?,
        AsusOmni => extra::asus(device, 3, false)?,
        Pulsefire(profile) => hyperx::read(device, profile)?,
        Endgame4k => extra::endgame_4k(device)?,
        EndgameWe => extra::endgame_we(device)?,
        Glorious => extra::glorious(device)?,
        Keychron => extra::keychron(device)?,
        Ninjutso(online) => extra::ninjutso(device, online)?,
        Nzxt => extra::nzxt(device)?,
        Vaxee => read_vaxee(device)?,
        Razer(profile) => Some(razer::read(device, profile)?),
        GWolves(report) => {
            let reading = if extra::check_reports(device, 0, 0, 0, 512)? {
                match report {
                    GWolvesReport::Legacy { cable } => extra::gwolves_legacy(device, cable),
                    GWolvesReport::Modern => feature83(device),
                }
            } else {
                Ok(None)
            };
            if !matches!(reading, Ok(Some(_))) && probe == Probe::GWolvesWithCompxFallback {
                read_compx(device)?
            } else {
                reading?
            }
        }
        Msi => extra::msi(device, false)?,
        MsiPro => extra::msi(device, true)?,
        MsiGm41 => input(device, Duration::from_millis(1500), |data| match data {
            [0xa0, raw, 7, ..] => {
                let percent = ((u16::from(*raw) * 51 + 1810) / 100).min(100) as u8;
                Some((percent, None))
            }
            _ => None,
        })?,
        CoolerMaster => {
            let (model_name, reading) = extra::cooler_master(device, product)?.ok_or(NO_REPLY)?;
            name = Some(model_name.into());
            Some(reading)
        }
        Darmoshark => extra::darmoshark(device, product == 0x0723)?,
        NinjaForce => extra::ninja_force(device, product)?,
        ZowieCw => extra::zowie_cw(device)?,
        CorsairBragi => extra::corsair_bragi(device, product)?,
        CorsairSlipstreamV2 => extra::corsair_slipstream_v2(device, product == 0x2b43)?,
        RoyalKludge => extra::royal_kludge(device)?,
        Ajazz159 => extra::ajazz_159(device)?,
        Logitech(connection) => {
            let Probe::Logitech(report) = probe else {
                return Err(NO_REPLY.into());
            };
            let (model_name, reading) =
                logitech::read(device, product, connection, report)?.ok_or(NO_REPLY)?;
            name = model_name;
            Some(reading)
        }
    };
    let (percent, charging) = result.ok_or(NO_REPLY)?;
    Ok(Reading {
        model: name.unwrap_or_else(|| {
            product_name(spec, info.product_string().unwrap_or_default()).into()
        }),
        percent,
        charging,
        device_id: info.path().to_string_lossy().into_owned(),
        minutes_to_full: None,
        minutes_to_empty: None,
    })
}

fn product_name(spec: &Model, product: &str) -> &'static str {
    if spec.vendor == 0x3554 && spec.products.first() == Some(&0xfb09) {
        let product = product.to_ascii_lowercase();
        if product.contains("novus se") {
            return "Dark Project Novus SE";
        }
        if product.contains("io aurora") {
            return "IO Aurora";
        }
    }
    spec.name
}

fn output<T>(
    device: &HidDevice,
    request: &[u8],
    parse: impl Fn(&[u8]) -> Option<T>,
) -> Result<Option<T>> {
    output_with_timeout(device, request, Duration::from_millis(400), parse)
}

fn output_with_timeout<T>(
    device: &HidDevice,
    request: &[u8],
    timeout: Duration,
    parse: impl Fn(&[u8]) -> Option<T>,
) -> Result<Option<T>> {
    let written = device.write(request)?;
    if written != request.len() {
        return Err("Incomplete HID request".into());
    }
    input(device, timeout, parse)
}

fn input<T>(
    device: &HidDevice,
    timeout: Duration,
    mut parse: impl FnMut(&[u8]) -> Option<T>,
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

fn read_compx(device: &HidDevice) -> Result<Option<Charge>> {
    let mut request = [0; 17];
    request[..2].copy_from_slice(&[8, 4]);
    request[16] = 0x49;
    output(device, &request, parse_compx)
}

fn parse_compx(data: &[u8]) -> Option<Charge> {
    let frame = data.get(..17)?;
    if !frame.starts_with(&[8, 4])
        || frame[2..16].iter().all(|byte| *byte == 0)
        || frame.iter().copied().fold(0u8, u8::wrapping_add) != 0x55
    {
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
            if let Ok(len) = device.get_feature_report(&mut response[..size])
                && let Some(reading) = parse_realtek(&response[..len], report_id)
            {
                return Ok(Some(reading));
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
    feature(device, &request, 30, parse_feature83)
}

fn feature<T, const N: usize>(
    device: &HidDevice,
    request: &[u8; N],
    delay_ms: u64,
    decode: impl Fn(&[u8]) -> Option<T>,
) -> Result<Option<T>> {
    device.send_feature_report(request)?;
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(delay_ms));
        let mut response = [0; N];
        response[0] = request[0];
        let len = device.get_feature_report(&mut response)?;
        if let Some(decoded) = decode(&response[..len]) {
            return Ok(Some(decoded));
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
        (0xfa65, 0x3f) => "Delux M900 Pro",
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

fn charge(percent: u8, state: u8) -> Option<Charge> {
    (percent <= 100 && state <= 1).then_some((percent, Some(state == 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_priority_is_stable_across_models_products_and_identical_devices() {
        let devices = [
            ((0x046d, 0xc548), "receiver"),
            ((0x1532, 0x00c1), "second product"),
            ((0x0000, 0xffff), "unlisted"),
            ((0x1532, 0x00c0), "first"),
            ((0x1532, 0x00c0), "second"),
        ];
        let ordered: Vec<_> = in_catalog_order(devices.into_iter())
            .map(|(_, name)| name)
            .collect();
        assert_eq!(ordered, ["first", "second", "second product", "receiver"]);
    }

    #[test]
    fn shared_hidraw_collections_only_need_distinct_queries() {
        let receiver = Logitech(logitech::Connection::Receiver);
        let probes: HashSet<_> = [(0xff00, 1), (0xff43, 0x0301), (0xff00, 2), (1, 2)]
            .into_iter()
            .filter_map(|usage| receiver.probe(0xc54f, usage))
            .collect();
        assert_eq!(
            probes,
            HashSet::from([Probe::Logitech(0x10), Probe::Logitech(0x11)])
        );
        let gwolves = GWolves(GWolvesReport::Modern);
        assert_eq!(
            gwolves.probe(0x3854, (0xff02, 2)),
            Some(Probe::GWolvesWithCompxFallback)
        );
        assert_eq!(gwolves.probe(0x3854, (0xff01, 1)), Some(Probe::Standard));
        assert_eq!(gwolves.probe(0x3850, (0xff02, 2)), Some(Probe::Standard));
        assert_eq!(gwolves.probe(0x3850, (1, 2)), None);
    }

    #[test]
    fn validates_compx_checksum_and_decodes_reported_charge() {
        let mut echoed = [0; 17];
        echoed[..2].copy_from_slice(&[8, 4]);
        echoed[16] = 0x49;
        assert_eq!(parse_compx(&echoed), None);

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
        assert_eq!(
            parse_inphic(&[3, 0x3f, 0x40, 1, 74], 0xfa65),
            Some(((74, Some(false)), "Delux M900 Pro"))
        );
        assert!(parse_inphic(&[3, 0x10, 0x50, 3, 7], 0xfa60).is_none());
    }
}
