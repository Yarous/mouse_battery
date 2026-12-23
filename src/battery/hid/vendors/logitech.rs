use std::time::Duration;

use hidapi::HidDevice;

use super::{Charge, Result, input};

const NAME: u16 = 0x0005;
const UNIFIED_BATTERY: u16 = 0x1004;
const BATTERY_STATUS: u16 = 0x1000;
const BATTERY_VOLTAGE: u16 = 0x1001;
const SHORT_REPORT: usize = 7;
const LONG_REPORT: usize = 20;

#[derive(Clone, Copy)]
pub(super) enum Connection {
    Receiver,
    Receiver27MHz,
    Nano,
    Cable,
    LegacyCable,
}

impl Connection {
    pub(super) fn interface(self) -> u8 {
        match self {
            Self::Receiver | Self::Cable => 2,
            Self::Nano | Self::Receiver27MHz | Self::LegacyCable => 1,
        }
    }
}

pub(super) fn report_id(product: u16, usage: (u16, u16)) -> Option<u8> {
    match usage {
        (0xff00, 1) => Some(0x10),
        (0xff00, 2) => Some(0x11),
        (0xff43, 0x0301) if matches!(product, 0xc54f | 0xc0a9) => Some(0x10),
        (0xff43, 0x0302) if matches!(product, 0xc54f | 0xc0a9) => Some(0x11),
        _ => None,
    }
}

type MouseBattery = (Option<String>, Charge);

pub(super) fn read(
    device: &HidDevice,
    product: u16,
    connection: Connection,
    report_id: u8,
) -> Result<Option<MouseBattery>> {
    let mut link = Link {
        device,
        report_id,
        software_id: 0x0c,
    };
    match connection {
        Connection::Cable => link.read_features(0xff, true),
        Connection::LegacyCable => Ok(link.read_registers(0xff)?.map(|charge| (None, charge))),
        Connection::Receiver27MHz => read_27mhz(|slot| link.read_registers(slot)),
        Connection::Receiver | Connection::Nano => {
            let slots = match product {
                0xc534 => 2,
                _ if matches!(connection, Connection::Nano) => 1,
                _ => 6,
            };
            for slot in 1..=slots {
                if let Some(reading) = link.read_features(slot, false)? {
                    return Ok(Some(reading));
                }
                if let Some(reading) = link.read_legacy_mouse(slot, product)? {
                    return Ok(Some(reading));
                }
            }
            link.read_features(0xff, false)
        }
    }
}

fn read_27mhz(
    mut read_slot: impl FnMut(u8) -> Result<Option<Charge>>,
) -> Result<Option<MouseBattery>> {
    // These receivers lack pairing registers. Linux's hid-logitech-dj assigns
    // slots 1 and 2 to mice, 3 to a keyboard and 4 to a numpad.
    for slot in 1..=2 {
        if let Some(charge) = read_slot(slot)? {
            return Ok(Some((None, charge)));
        }
    }
    Ok(None)
}

struct Link<'a> {
    device: &'a HidDevice,
    report_id: u8,
    software_id: u8,
}

impl Link<'_> {
    fn read_features(&mut self, slot: u8, known_mouse: bool) -> Result<Option<MouseBattery>> {
        let name_feature = self.feature(slot, NAME)?;
        if !known_mouse {
            let Some(feature) = name_feature else {
                return Ok(None);
            };
            let kind = self.request(slot, feature, 2, &[], first_byte)?;
            if !matches!(kind, Some(3..=5)) {
                return Ok(None);
            }
        }

        let Some(reading) = self.battery(slot)? else {
            return Ok(None);
        };
        let name = name_feature.and_then(|feature| self.name(slot, feature).ok().flatten());
        Ok(Some((name, reading)))
    }

    fn battery(&mut self, slot: u8) -> Result<Option<Charge>> {
        let mut coarse = None;
        for (id, command) in [
            (UNIFIED_BATTERY, 1),
            (BATTERY_STATUS, 0),
            (BATTERY_VOLTAGE, 0),
        ] {
            let Some(feature) = self.feature(slot, id)? else {
                continue;
            };
            let Some(status) = self.request(slot, feature, command, &[], |data| {
                data.first_chunk::<3>().copied()
            })?
            else {
                continue;
            };
            if let Some(reading) = parse_battery(id, &status) {
                return Ok(Some(reading));
            }
            if id == UNIFIED_BATTERY
                && let [0, level @ (1 | 2 | 4 | 8), state @ 0..=4] = status
            {
                coarse = Some((feature, level, state));
            }
        }
        // Ask for capabilities only after exhausting the numeric sources.
        let Some((feature, level, state)) = coarse else {
            return Ok(None);
        };
        self.request(slot, feature, 0, &[], |caps| {
            parse_level(level, state, caps)
        })
    }

    fn read_legacy_mouse(&mut self, slot: u8, product: u16) -> Result<Option<MouseBattery>> {
        let kind = self.exchange(0xff, 0x83, 0xb5, &[0x20 + slot - 1], |data| {
            data.get(7).copied()
        })?;
        let is_mouse = kind.is_some_and(|kind| matches!(kind & 0x0f, 2 | 8));
        let mx_revolution = product == 0xc525 && slot == 1;
        if !is_mouse && !mx_revolution {
            return Ok(None);
        }
        let Some(reading) = self.read_registers(slot)? else {
            return Ok(None);
        };
        let name = self
            .exchange(0xff, 0x83, 0xb5, &[0x40 + slot - 1], parse_codename)
            .ok()
            .flatten()
            .or_else(|| mx_revolution.then(|| "Logitech MX Revolution".into()));
        Ok(Some((name, reading)))
    }

    fn read_registers(&self, slot: u8) -> Result<Option<Charge>> {
        for register in [0x0d, 0x07] {
            if let Some(reading) = self.exchange(slot, 0x81, register, &[], |data| {
                parse_register(register, data)
            })? {
                return Ok(Some(reading));
            }
        }
        Ok(None)
    }

    fn feature(&mut self, slot: u8, id: u16) -> Result<Option<u8>> {
        Ok(self
            .request(slot, 0, 0, &id.to_be_bytes(), first_byte)?
            .filter(|index| *index != 0))
    }

    fn name(&mut self, slot: u8, feature: u8) -> Result<Option<String>> {
        let Some(length) = self
            .request(slot, feature, 0, &[], first_byte)?
            .filter(|len| (1..=64).contains(len))
        else {
            return Ok(None);
        };
        let length = usize::from(length);
        let mut bytes = Vec::with_capacity(length);
        while bytes.len() < length {
            let received = self.request(slot, feature, 1, &[bytes.len() as u8], |chunk| {
                let count = chunk.len().min(length - bytes.len());
                bytes.extend_from_slice(&chunk[..count]);
                (count > 0).then_some(())
            })?;
            if received.is_none() {
                return Ok(None);
            }
        }
        Ok(String::from_utf8(bytes)
            .ok()
            .filter(|name| !name.trim().is_empty() && !name.contains('\0')))
    }

    fn request<T>(
        &mut self,
        slot: u8,
        feature: u8,
        command: u8,
        args: &[u8],
        decode: impl FnMut(&[u8]) -> Option<T>,
    ) -> Result<Option<T>> {
        self.software_id = if self.software_id == 0x0f {
            0x0c
        } else {
            self.software_id + 1
        };
        let selector = command << 4 | self.software_id;
        self.exchange(slot, feature, selector, args, decode)
    }

    fn exchange<T>(
        &self,
        slot: u8,
        index: u8,
        selector: u8,
        args: &[u8],
        mut decode: impl FnMut(&[u8]) -> Option<T>,
    ) -> Result<Option<T>> {
        let mut frame = [0; LONG_REPORT];
        frame[..4].copy_from_slice(&[self.report_id, slot, index, selector]);
        frame[4..4 + args.len()].copy_from_slice(args);
        let frame = if self.report_id == 0x10 {
            &frame[..SHORT_REPORT]
        } else {
            &frame
        };
        if self.device.write(frame)? != frame.len() {
            return Err("Incomplete HID++ request".into());
        }
        Ok(input(self.device, Duration::from_millis(180), |reply| {
            parse_reply(frame, reply).map(|payload| payload.and_then(&mut decode))
        })?
        .flatten())
    }
}

fn first_byte(data: &[u8]) -> Option<u8> {
    data.first().copied()
}

// Ignore unrelated frames (None), but stop waiting on a matching error (Some(None)).
fn parse_reply<'a>(request: &[u8], reply: &'a [u8]) -> Option<Option<&'a [u8]>> {
    let [_, slot, index, selector, args @ ..] = request else {
        return None;
    };
    if !matches!(
        (*reply.first()?, reply.len()),
        (0x10, SHORT_REPORT..) | (0x11, LONG_REPORT..)
    ) {
        return None;
    }
    match reply {
        [0x10, addr, 0x8f, feature, op, ..] | [_, addr, 0xff, feature, op, ..]
            if (addr, feature, op) == (slot, index, selector) =>
        {
            Some(None)
        }
        [_, addr, feature, op, payload @ ..] if (addr, feature, op) == (slot, index, selector) => {
            // Receiver register 0xb5 echoes the pairing slot or name subaddress.
            if (*slot, *index, *selector) == (0xff, 0x83, 0xb5) && payload.first() != args.first() {
                return None;
            }
            Some(Some(payload))
        }
        _ => None,
    }
}

fn parse_battery(feature: u16, data: &[u8]) -> Option<Charge> {
    if feature == BATTERY_VOLTAGE {
        return parse_voltage(data);
    }
    let [percent @ 0..=100, _, state, ..] = *data else {
        return None;
    };
    // Feature 0x1000 can report an unknown capacity even when charging is complete.
    if feature == BATTERY_STATUS && state == 3 {
        return Some((100, Some(false)));
    }
    if percent == 0 {
        return None;
    }
    let charging = match (feature, state) {
        (_, 0 | 3) => Some(false),
        (_, 1 | 2) => Some(true),
        // State 4 means slow charging for 0x1000 and a charging error for 0x1004.
        (BATTERY_STATUS, 4) => Some(true),
        (UNIFIED_BATTERY, 4) | (BATTERY_STATUS, 5..=7) => Some(false),
        _ => None,
    };
    Some((percent, charging))
}

fn parse_codename(data: &[u8]) -> Option<String> {
    let length = usize::from(*data.get(1)?);
    let name = std::str::from_utf8(data.get(2..2 + length)?).ok()?;
    (!name.trim().is_empty() && !name.contains('\0')).then(|| name.to_owned())
}

// HID++ 0x1004 devices without state-of-charge support can report one of
// four levels instead. Use Solaar's estimates only for advertised levels.
fn parse_level(level: u8, state: u8, caps: &[u8]) -> Option<Charge> {
    let [supported, flags, ..] = *caps else {
        return None;
    };
    if flags & 2 != 0 || supported & level == 0 {
        return None;
    }
    let percent = match level {
        1 => 5,
        2 => 20,
        4 => 50,
        8 => 90,
        _ => return None,
    };
    parse_battery(UNIFIED_BATTERY, &[percent, level, state])
}

fn parse_register(register: u8, data: &[u8]) -> Option<Charge> {
    match (register, data) {
        (0x0d, [0, 0, 0, ..]) => None,
        // The two high bits encode charging status. The rest belong to battery mileage.
        (0x0d, [percent @ 0..=100, _, state, ..]) => Some((*percent, Some(state >> 6 == 1))),
        (0x07, [level, state, ..]) => {
            let percent = match level {
                1 | 2 => 5,
                3 | 4 => 20,
                5 | 6 => 50,
                7 => 90,
                _ => return None,
            };
            let charging = match state {
                0 | 0x22 | 0x23 | 0x26 => Some(false),
                0x21 | 0x24 | 0x25 => Some(true),
                _ => None,
            };
            Some((percent, charging))
        }
        _ => None,
    }
}

fn parse_voltage(data: &[u8]) -> Option<Charge> {
    let [high, low, flags, ..] = *data else {
        return None;
    };
    let millivolts = u16::from_be_bytes([high, low]);
    if !(3000..4500).contains(&millivolts) {
        return None;
    }
    let charging = match (flags & 0x80 != 0, flags & 7) {
        (true, 0) => Some(true),
        (true, 1) => return Some((100, Some(false))),
        (false, _) | (true, 2) => Some(false),
        _ => None,
    };
    let percent = voltage_percent(millivolts);
    Some((percent, charging))
}

fn voltage_percent(millivolts: u16) -> u8 {
    // Solaar's Li-ion curve, interpolated between voltage readings.
    const CURVE: &[(u16, u16)] = &[
        (3500, 0),
        (3579, 2),
        (3646, 5),
        (3671, 10),
        (3717, 20),
        (3751, 30),
        (3778, 40),
        (3811, 50),
        (3859, 60),
        (3922, 70),
        (3989, 80),
        (4067, 90),
        (4186, 100),
    ];
    let voltage = millivolts.max(CURVE[0].0);
    for window in CURVE.windows(2) {
        let (low, low_percent) = window[0];
        let (high, high_percent) = window[1];
        if voltage <= high {
            let span = high - low;
            return (low_percent
                + ((voltage - low) * (high_percent - low_percent) + span / 2) / span)
                as u8;
        }
    }
    100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_receivers_only_poll_mouse_slots() {
        assert_eq!(Connection::Receiver27MHz.interface(), 1);
        let mut visited = Vec::new();
        let reading = read_27mhz(|slot| {
            visited.push(slot);
            Ok(None)
        })
        .unwrap();
        assert_eq!(visited, [1, 2]);
        assert_eq!(reading, None);
        let reading = read_27mhz(|slot| {
            assert_eq!(slot, 1);
            Ok(parse_register(0x07, &[5, 0, 0]))
        })
        .unwrap();
        assert_eq!(reading, Some((None, (50, Some(false)))));
    }

    #[test]
    fn estimates_levels_only_when_advertised_instead_of_percentages() {
        for (level, percent) in [(1, 5), (2, 20), (4, 50), (8, 90)] {
            assert_eq!(
                parse_level(level, 0, &[15, 0]),
                Some((percent, Some(false)))
            );
        }
        assert_eq!(parse_level(4, 2, &[4, 1]), Some((50, Some(true))));
        assert_eq!(parse_level(4, 0, &[4, 2]), None);
        assert_eq!(parse_level(4, 0, &[3, 1]), None);
        assert_eq!(parse_level(3, 0, &[3, 0]), None);
        assert_eq!(parse_level(1, 0, &[1]), None);
    }

    #[test]
    fn pairs_legacy_receiver_replies_with_the_requested_slot_and_register() {
        let request = [0x10, 0xff, 0x83, 0xb5, 0x21, 0, 0];
        let mut reply = [0; LONG_REPORT];
        reply[..5].copy_from_slice(&[0x11, 0xff, 0x83, 0xb5, 0x21]);
        assert_eq!(parse_reply(&request, &reply), Some(Some(&reply[4..])));
        assert_eq!(parse_reply(&request, &reply[..12]), None);
        reply[4] = 0x20;
        assert_eq!(parse_reply(&request, &reply), None);
        reply[4] = 0x41;
        assert_eq!(parse_reply(&request, &reply), None);
    }

    #[test]
    fn ignores_unrelated_hidpp_frames_and_stops_on_matching_errors() {
        let request = [0x10, 2, 3, 0x1c, 0, 0, 0];
        let reply = [0x10, 2, 3, 0x1c, 62, 0, 1];
        assert_eq!(parse_reply(&request, &reply), Some(Some(&reply[4..])));
        assert_eq!(parse_reply(&request, &reply[..6]), None);
        let mut error = [0x10, 1, 0x8f, 3, 0x1c, 1, 0];
        assert_eq!(parse_reply(&request, &error), None);
        error[1] = 2;
        assert_eq!(parse_reply(&request, &error), Some(None));
        error[2] = 0xff;
        assert_eq!(parse_reply(&request, &error), Some(None));
    }

    #[test]
    fn only_uses_numeric_hidpp_readings() {
        for feature in [UNIFIED_BATTERY, BATTERY_STATUS] {
            assert_eq!(parse_battery(feature, &[62, 2, 1]), Some((62, Some(true))));
            assert_eq!(
                parse_battery(feature, &[100, 1, 3]),
                Some((100, Some(false)))
            );
            assert_eq!(parse_battery(feature, &[0, 4, 0]), None);
            assert_eq!(parse_battery(feature, &[255, 0, 0]), None);
        }
    }

    #[test]
    fn decodes_charge_status_by_hidpp_feature() {
        let data = [62, 0, 4];
        assert_eq!(
            parse_battery(UNIFIED_BATTERY, &data),
            Some((62, Some(false)))
        );
        assert_eq!(parse_battery(BATTERY_STATUS, &data), Some((62, Some(true))));
        assert_eq!(
            parse_battery(BATTERY_STATUS, &[0, 0, 3]),
            Some((100, Some(false)))
        );
        assert_eq!(parse_battery(UNIFIED_BATTERY, &[0, 0, 3]), None);
    }

    #[test]
    fn reads_old_registers_and_estimates_charge_from_voltage() {
        assert_eq!(parse_register(0x0d, &[42, 0, 0x50]), Some((42, Some(true))));
        assert_eq!(parse_register(0x0d, &[42, 0, 0x7f]), Some((42, Some(true))));
        assert_eq!(
            parse_register(0x0d, &[42, 0, 0x08]),
            Some((42, Some(false)))
        );
        assert_eq!(parse_register(0x0d, &[0, 0, 0]), None);
        assert_eq!(parse_register(0x07, &[3, 0]), Some((20, Some(false))));
        assert_eq!(parse_register(0x07, &[4, 0x24]), Some((20, Some(true))));
        assert_eq!(parse_register(0x07, &[6, 0x25]), Some((50, Some(true))));
        assert_eq!(parse_register(0x07, &[0, 0x21]), None);
        assert_eq!(parse_voltage(&[0x0e, 0xe3, 0x80]), Some((50, Some(true))));
        assert_eq!(parse_voltage(&[0x10, 0x40, 0x81]), Some((100, Some(false))));
        assert_eq!(parse_voltage(&[0, 0, 0x80]), None);
    }

    #[test]
    fn scopes_alternate_collections_to_superstrike() {
        assert_eq!(report_id(0xc54f, (0xff43, 0x0302)), Some(0x11));
        assert_eq!(report_id(0xc0a9, (0xff43, 0x0301)), Some(0x10));
        assert_eq!(report_id(0xc54d, (0xff43, 0x0302)), None);
    }
}
