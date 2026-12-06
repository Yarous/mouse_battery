use std::time::Duration;

use hidapi::HidDevice;

use super::{Charge, Result, input};

const NAME: u16 = 0x0005;
const UNIFIED_BATTERY: u16 = 0x1004;
const BATTERY_STATUS: u16 = 0x1000;

pub(super) fn read(device: &HidDevice) -> Result<Option<(Option<String>, Charge)>> {
    let mut link = Link {
        device,
        software_id: 0x0c,
    };

    for slot in (1..=6).chain([0xff]) {
        let Some(name_feature) = link.feature(slot, NAME)? else {
            continue;
        };
        let kind = link
            .request(slot, name_feature, 2, &[])?
            .and_then(|data| data.first().copied());
        if !matches!(kind, Some(3..=5)) {
            continue;
        }

        for (id, command) in [(UNIFIED_BATTERY, 1), (BATTERY_STATUS, 0)] {
            let Some(feature) = link.feature(slot, id)? else {
                continue;
            };
            let data = link.request(slot, feature, command, &[])?;
            if let Some(reading) = data.as_deref().and_then(parse_battery) {
                return Ok(Some((
                    link.name(slot, name_feature).ok().flatten(),
                    reading,
                )));
            }
        }
    }
    Ok(None)
}

struct Link<'a> {
    device: &'a HidDevice,
    software_id: u8,
}

impl Link<'_> {
    fn feature(&mut self, slot: u8, id: u16) -> Result<Option<u8>> {
        let reply = self.request(slot, 0, 0, &id.to_be_bytes())?;
        Ok(reply
            .and_then(|data| data.first().copied())
            .filter(|index| *index != 0))
    }

    fn name(&mut self, slot: u8, feature: u8) -> Result<Option<String>> {
        let Some(length) = self
            .request(slot, feature, 0, &[])?
            .and_then(|data| data.first().copied())
            .filter(|len| (1..=64).contains(len))
        else {
            return Ok(None);
        };
        let mut bytes = Vec::with_capacity(usize::from(length));
        while bytes.len() < usize::from(length) {
            let Some(chunk) = self.request(slot, feature, 1, &[bytes.len() as u8])? else {
                return Ok(None);
            };
            if chunk.is_empty() {
                return Ok(None);
            }
            bytes.extend_from_slice(&chunk);
        }
        bytes.truncate(usize::from(length));
        Ok(String::from_utf8(bytes)
            .ok()
            .filter(|name| !name.trim().is_empty() && !name.contains('\0')))
    }

    fn request(
        &mut self,
        slot: u8,
        feature: u8,
        command: u8,
        args: &[u8],
    ) -> Result<Option<Vec<u8>>> {
        self.software_id = if self.software_id == 0x0f {
            0x0c
        } else {
            self.software_id + 1
        };
        let selector = command << 4 | self.software_id;
        let mut frame = [0; 20];
        frame[..4].copy_from_slice(&[0x11, slot, feature, selector]);
        frame[4..4 + args.len()].copy_from_slice(args);
        if self.device.write(&frame)? != frame.len() {
            return Err("Incomplete HID++ request".into());
        }
        Ok(input(self.device, Duration::from_millis(180), |reply| {
            if matches!(reply, [0x10 | 0x11, addr, 0xff, index, op, ..] if (*addr, *index, *op) == (slot, feature, selector)) {
                return Some(None);
            }
            if matches!(reply, [0x10, addr, 0x8f, index, op, ..] if (*addr, *index, *op) == (slot, feature, selector)) {
                return Some(None);
            }
            let [0x10 | 0x11, addr, index, op, payload @ ..] = reply else { return None; };
            ((*addr, *index, *op) == (slot, feature, selector)).then(|| Some(payload.to_vec()))
        })?.flatten())
    }
}

fn parse_battery(data: &[u8]) -> Option<Charge> {
    let [percent @ 1..=100, _, state, ..] = data else {
        return None;
    };
    let charging = match state {
        0 | 3 => Some(false),
        1 | 2 | 4 => Some(true),
        _ => None,
    };
    Some((*percent, charging))
}

#[cfg(test)]
mod tests {
    use super::parse_battery;

    #[test]
    fn only_uses_numeric_hidpp_readings() {
        assert_eq!(parse_battery(&[62, 2, 1]), Some((62, Some(true))));
        assert_eq!(parse_battery(&[100, 1, 3]), Some((100, Some(false))));
        assert_eq!(parse_battery(&[0, 4, 0]), None);
        assert_eq!(parse_battery(&[255, 0, 0]), None);
    }
}
