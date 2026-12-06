use std::{
    cell::Cell,
    sync::atomic::{AtomicU8, Ordering},
    thread,
    time::Duration,
};

use hidapi::{HidDevice, MAX_REPORT_DESCRIPTOR_SIZE};

use super::{Charge, Result, charge, input, output};

pub(super) fn aula_580(device: &HidDevice) -> Result<Option<Charge>> {
    let mut request = [0; 33];
    request[1..4].copy_from_slice(&[0x30, 0, 1]);
    output(device, &request, parse_aula_580)
}

fn parse_aula_580(data: &[u8]) -> Option<Charge> {
    let frame = data.strip_prefix(&[0]).unwrap_or(data).get(..32)?;
    if !frame.starts_with(&[0x30, 0, 1])
        || frame[3] < 11
        || &frame[4..8] != b"M137"
        || frame[14] == 0
        || checksum(&frame[4..31]) != frame[31]
    {
        return None;
    }
    charge_with_full(frame[13], frame[12])
}

pub(super) fn aula_580_se(device: &HidDevice) -> Result<Option<Charge>> {
    let mut request = [0; 33];
    request[..5].copy_from_slice(&[0x0c, 1, 0x20, 0, 1]);
    feature(device, &request, 20, parse_aula_580_se)
}

fn parse_aula_580_se(data: &[u8]) -> Option<Charge> {
    let frame = data.get(..22)?;
    if frame[0] != 0x0c
        || frame[2..4] != [0x20, 0]
        || frame[6] == 0
        || &frame[8..12] != b"M057"
        || frame[21] == 0
    {
        return None;
    }
    charge_with_full(frame[18], frame[19])
}

pub(super) fn aula_590(device: &HidDevice) -> Result<Option<Charge>> {
    static SEQUENCE: AtomicU8 = AtomicU8::new(1);
    let mut request = [0; 41];
    request[0] = 6;
    request[3] = 0x81;
    request[4] = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    request[8] = 3;
    feature(device, &request, 20, |frame| {
        let payload = frame.strip_prefix(&request[..9])?;
        let percent = *payload.get(1)? & 0x7f;
        (percent <= 100 && payload != &request[9..]).then_some((percent, None))
    })
}

pub(super) fn aula_8k(device: &HidDevice, session: bool) -> Result<Option<Charge>> {
    let mut request = [0; 64];
    request[0] = 4;
    let linked = Cell::new(None);
    let observe_link = |r: &[u8]| {
        if let Some(state) = r
            .strip_prefix(&[4, 0xaa, 0, 0xaa, 0, 0, 0, 0])
            .and_then(|r| r.first())
        {
            match *state {
                0 => linked.set(Some(false)),
                0xff => linked.set(Some(true)),
                _ => {}
            }
        }
    };
    let reading = (|| {
        if session {
            request[3] = 1;
            if output(device, &request, |r| {
                observe_link(r);
                r.starts_with(&[4, 0, 0, 1]).then_some(())
            })?
            .is_none()
            {
                return Ok(None);
            }
        }
        request[3] = 0x1a;
        let response = output(device, &request, |r| {
            observe_link(r);
            let r = r.strip_prefix(&[4, 0, 0, 0x1a, 0, 0, 0, 0])?;
            let level = *r.first()?;
            if level == 0 {
                return None;
            }
            charge_with_full(level, *r.get(1)?)
        })?;
        Ok(response.filter(|_| linked.get() != Some(false)))
    })();
    if session {
        request[3] = 2;
        device.write(&request)?;
    }
    reading
}

pub(super) fn asus(device: &HidDevice, report_id: u8, steps: bool) -> Result<Option<Charge>> {
    let mut request = [0; 65];
    request[..3].copy_from_slice(&[report_id, 0x12, 0x07]);
    let len = if report_id == 0 { 65 } else { 64 };
    output(device, &request[..len], |data| {
        let frame = data.strip_prefix(&[report_id]).unwrap_or(data);
        parse_asus(frame, steps)
    })
}

fn parse_asus(data: &[u8], steps: bool) -> Option<Charge> {
    let frame = data.get(..10)?;
    let raw = frame[4];
    let on_power = frame[9] != 0;
    if !frame.starts_with(&[0x12, 0x07]) || (raw == 0 && !on_power) {
        return None;
    }
    let percent = if steps { raw.checked_mul(25)? } else { raw };
    (percent <= 100).then_some((percent, Some(on_power && percent < 100)))
}

pub(super) fn hyperx(device: &HidDevice) -> Result<Option<Charge>> {
    let mut request = [0; 64];
    request[..2].copy_from_slice(&[0x50, 2]);
    output(device, &request, |r| {
        let payload = r.strip_prefix(&[0x51, 2])?;
        let percent = *payload.first()?;
        let charging = match payload.get(1)? {
            0 | 2 => Some(false),
            1 => Some(true),
            _ => None,
        };
        (percent <= 100).then_some((percent, charging))
    })
}

pub(super) fn endgame_4k(device: &HidDevice) -> Result<Option<Charge>> {
    let mut request = [0; 64];
    request[..2].copy_from_slice(&[0xa1, 0xb4]);
    feature(device, &request, 150, |r| {
        let frame = r.strip_prefix(&[0xa1, 1])?;
        let percent = *frame.get(14)?;
        (percent <= 100).then_some((percent, None))
    })
}

pub(super) fn endgame_we(device: &HidDevice) -> Result<Option<Charge>> {
    fn query(device: &HidDevice, command: u8) -> Result<Option<(u8, u8)>> {
        let mut request = [0; 17];
        request[..2].copy_from_slice(&[8, command]);
        request[16] = 0x55_u8.wrapping_sub(checksum(&request[..16]));
        device.send_feature_report(&request)?;
        input(device, Duration::from_millis(350), |r| {
            let frame = r.get(..17)?;
            (frame.starts_with(&[9, command, 0]) && checksum(frame) == 0x55)
                .then_some((frame[6], frame[7]))
        })
    }

    let Some((percent, state)) = query(device, 4)? else {
        return Ok(None);
    };
    if state == 0 && !matches!(query(device, 3)?, Some((1, _))) {
        return Ok(None);
    }
    Ok(charge(percent, state))
}

pub(super) fn keychron(device: &HidDevice) -> Result<Option<Charge>> {
    let mut request = [0; 64];
    request[..2].copy_from_slice(&[0xb3, 6]);
    let decode = |r: &[u8]| {
        let frame = r.strip_prefix(&[0xb4, 6])?;
        let value = *frame.get(18)?;
        charge(value & 0x7f, value >> 7)
    };
    if device.send_feature_report(&request).is_ok() {
        if let Some(reading) = input(device, Duration::from_millis(200), decode)? {
            return Ok(Some(reading));
        }
    }
    output(device, &request, decode)
}

pub(super) fn nzxt(device: &HidDevice) -> Result<Option<Charge>> {
    let mut request = [0; 64];
    request[..5].copy_from_slice(&[0x4e, 2, 0x81, 0, 0xb0]);
    output(device, &request, |r| {
        let frame = r.strip_prefix(&[0x4e, 2, 0x97])?;
        let percent = u16::from_le_bytes([*frame.get(14)?, *frame.get(15)?]);
        charge(u8::try_from(percent).ok()?, frame.get(19)? & 1)
    })
}

pub(super) fn ninjutso(device: &HidDevice, online: bool) -> Result<Option<Charge>> {
    fn query(device: &HidDevice, command: u8) -> Result<Option<u8>> {
        let mut request = [0; 16];
        request[..5].copy_from_slice(&[6, command, 0, 0, 1]);
        feature(device, &request, 30, |r| {
            r.strip_prefix(&[6, command, 0, 0, 1, 0, 1, 0])?
                .first()
                .copied()
        })
    }
    if online && query(device, 0x13)? != Some(1) {
        return Ok(None);
    }
    let Some(percent @ 1..=100) = query(device, 0x12)? else {
        return Ok(None);
    };
    let charging = query(device, 0x11)
        .ok()
        .flatten()
        .filter(|value| *value <= 1)
        .map(|value| value == 1);
    Ok(Some((percent, charging)))
}

pub(super) fn glorious(device: &HidDevice) -> Result<Option<Charge>> {
    let mut request = [0; 65];
    request[3..7].copy_from_slice(&[2, 2, 0, 0x83]);
    feature(device, &request, 100, |r| {
        let frame = r.strip_prefix(&[0]).unwrap_or(r);
        if frame.first() != Some(&0xa1) || frame.get(4..6) != Some(&[0, 0x83]) {
            return None;
        }
        charge(*frame.get(7)?, u8::from(*frame.get(6)? != 0))
    })
}

fn feature<T>(
    device: &HidDevice,
    request: &[u8],
    delay_ms: u64,
    decode: impl Fn(&[u8]) -> Option<T>,
) -> Result<Option<T>> {
    device.send_feature_report(request)?;
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(delay_ms));
        let mut response = [0; 128];
        response[0] = request[0];
        let len = device.get_feature_report(&mut response[..request.len()])?;
        if let Some(decoded) = decode(&response[..len]) {
            return Ok(Some(decoded));
        }
    }
    Ok(None)
}

fn charge_with_full(percent: u8, state: u8) -> Option<Charge> {
    (percent <= 100 && state <= 2).then_some((percent, Some(state == 1)))
}

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().copied().fold(0, u8::wrapping_add)
}

pub(super) fn check_reports(
    device: &HidDevice,
    id: u32,
    input_bits: u32,
    output_bits: u32,
    feature_bits: u32,
) -> Result<bool> {
    let mut descriptor = [0; MAX_REPORT_DESCRIPTOR_SIZE];
    let size = device.get_report_descriptor(&mut descriptor)?;
    let Some(bits) = report_bits(&descriptor[..size], id) else {
        return Ok(false);
    };
    Ok([
        (bits[0], input_bits),
        (bits[1], output_bits),
        (bits[2], feature_bits),
    ]
    .into_iter()
    .all(|(actual, expected)| expected == 0 || actual == expected))
}

fn report_bits(mut items: &[u8], id: u32) -> Option<[u32; 3]> {
    let mut bits = [0u32; 3];
    let mut state = [0u32; 3];
    let mut stack = Vec::new();
    while let Some((&tag, rest)) = items.split_first() {
        if tag == 0xfe {
            items = rest.get(2 + usize::from(*rest.first()?)..)?;
            continue;
        }
        let length = [0, 1, 2, 4][usize::from(tag & 3)];
        let (value, rest) = rest.split_at_checked(length)?;
        items = rest;
        let mut le_bytes = [0; 4];
        le_bytes[..length].copy_from_slice(value);
        let value = u32::from_le_bytes(le_bytes);
        match tag & 0xfc {
            0x74 => state[0] = value,
            0x94 => state[1] = value,
            0x84 => state[2] = value,
            0xa4 => stack.push(state),
            0xb4 => state = stack.pop()?,
            kind @ (0x80 | 0x90 | 0xb0) if state[2] == id => {
                let index = match kind {
                    0x80 => 0,
                    0x90 => 1,
                    _ => 2,
                };
                bits[index] = bits[index].checked_add(state[0].checked_mul(state[1])?)?;
            }
            _ => {}
        }
    }
    Some(bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_mouse_report_size_on_a_shared_usb_id() {
        let mouse = [0x85, 8, 0x75, 8, 0x95, 16, 0x81, 2, 0x91, 2];
        let keyboard = [0x85, 8, 0x75, 8, 0x95, 19, 0x81, 2, 0x91, 2];
        assert_eq!(report_bits(&mouse, 8), Some([128, 128, 0]));
        assert_eq!(report_bits(&keyboard, 8), Some([152, 152, 0]));
        assert_eq!(report_bits(&[0x86, 8], 8), None);
    }

    #[test]
    fn aula_checks_model_and_checksum() {
        let mut response = [0; 32];
        response[..15].copy_from_slice(&[
            0x30, 0, 1, 11, b'M', b'1', b'3', b'7', 1, 0x16, 0x11, 0xaa, 0, 72, 1,
        ]);
        response[31] = checksum(&response[4..31]);
        assert_eq!(parse_aula_580(&response), Some((72, Some(false))));
        response[13] += 1;
        assert_eq!(parse_aula_580(&response), None);

        let mut frame = [0; 33];
        frame[..12].copy_from_slice(&[12, 1, 32, 0, 1, 1, 16, 0, b'M', b'0', b'5', b'7']);
        frame[18..22].copy_from_slice(&[76, 1, 0xff, 1]);
        assert_eq!(parse_aula_580_se(&frame), Some((76, Some(true))));
        frame[8] = b'X';
        assert_eq!(parse_aula_580_se(&frame), None);
    }

    #[test]
    fn asus_respects_the_models_battery_scale() {
        assert_eq!(
            parse_asus(&[0x12, 7, 0, 0, 53, 0, 0, 0xfd, 0x0e, 1], false),
            Some((53, Some(true)))
        );
        assert_eq!(parse_asus(&[0x12, 7, 0, 0, 0, 0, 0, 0, 0, 0], false), None);
        assert_eq!(
            parse_asus(&[0x12, 7, 0, 0, 3, 0, 0, 0, 0, 0], true),
            Some((75, Some(false)))
        );
    }
}
