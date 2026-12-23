use std::time::Duration;

use hidapi::HidDevice;

use super::{Charge, Model, Protocol::Rapoo, Result, input, model};

#[derive(Clone, Copy)]
pub(super) enum Report {
    Nordic,
    Legacy,
    OriginalVt9,
}

impl Report {
    pub(super) fn matches(self, usage: (u16, u16)) -> bool {
        usage == (0xff00, 2) || (matches!(self, Self::OriginalVt9) && usage == (0xff00, 0x0e))
    }
}

pub(super) const ORIGINAL_VT9: Model = model(
    0x24ae,
    &[0x185a, 0x418a],
    "Rapoo VT9 Pro",
    Rapoo(Report::OriginalVt9),
);

const fn nordic(products: &'static [u16], name: &'static str) -> Model {
    model(0x24ae, products, name, Rapoo(Report::Nordic))
}

const fn legacy(products: &'static [u16], name: &'static str) -> Model {
    model(0x24ae, products, name, Rapoo(Report::Legacy))
}

// Receiver first, then the matching cable ID if known. Only the latter
// identifies a paired mouse in a Nordic status report.
pub(super) const MODELS: &[Model] = &[
    legacy(&[0x1233, 0x4433], "Rapoo VT1 Pro Max"),
    legacy(&[0x1215, 0x4415], "Rapoo VT3 Pro"),
    legacy(&[0x1244], "Rapoo VT3 Pro Max"),
    legacy(&[0x1200], "Rapoo VT9 Air"),
    legacy(&[0x1205, 0x4405], "Rapoo VT9 Pro"),
    nordic(&[0x1410, 0x4610], "Rapoo VT0"),
    nordic(&[0x14a1, 0x46a1], "Rapoo VT0 Air Max"),
    nordic(&[0x1420, 0x4620], "Rapoo VT0 Max"),
    nordic(&[0x144a, 0x464a], "Rapoo VT0 Max Master"),
    nordic(&[0x1415, 0x4615], "Rapoo VT1"),
    nordic(&[0x1444, 0x4644], "Rapoo VT1 Max"),
    nordic(&[0x1b0a, 0x4b0a], "Rapoo VT1S Max V2"),
    nordic(&[0x146a, 0x466a], "Rapoo VT1S V2"),
    nordic(&[0x1422, 0x4622], "Rapoo VT2"),
    nordic(&[0x1b12, 0x4b12], "Rapoo VT2 Air Max V2"),
    nordic(&[0x1423, 0x4623], "Rapoo VT2 Max"),
    nordic(&[0x1475, 0x4675], "Rapoo VT2 Max Master V2"),
    nordic(&[0x1b09, 0x4b09], "Rapoo VT2 Max V2"),
    nordic(&[0x1468, 0x4668], "Rapoo VT2 V2"),
    nordic(&[0x14a4, 0x46a4], "Rapoo VT2K Max"),
    nordic(&[0x1b13, 0x4b13], "Rapoo VT2S Air Max V2"),
    nordic(&[0x1476, 0x4676], "Rapoo VT2S Max Master V2"),
    nordic(&[0x1b04, 0x4b04], "Rapoo VT2S Max V2"),
    nordic(&[0x145d, 0x465d], "Rapoo VT2S V2"),
    nordic(&[0x1412, 0x4612], "Rapoo VT3"),
    nordic(&[0x1b0c, 0x4b0c], "Rapoo VT3 Air Max V2"),
    nordic(&[0x1417, 0x4617], "Rapoo VT3 Max"),
    nordic(&[0x146d, 0x466d], "Rapoo VT3 Max Master V2"),
    nordic(&[0x1b06, 0x4b06], "Rapoo VT3 Max V2"),
    nordic(&[0x14a5, 0x46a5], "Rapoo VT3 Pro V2"),
    nordic(&[0x1462, 0x4662], "Rapoo VT3 V2"),
    nordic(&[0x1411, 0x4611], "Rapoo VT3S"),
    nordic(&[0x14a2, 0x46a2], "Rapoo VT3S Air Max"),
    nordic(&[0x1b0d, 0x4b0d], "Rapoo VT3S Air Max V2"),
    nordic(&[0x1421, 0x4621], "Rapoo VT3S Max"),
    nordic(&[0x144b, 0x464b], "Rapoo VT3S Max Master"),
    nordic(&[0x146e, 0x466e], "Rapoo VT3S Max Master V2"),
    nordic(&[0x1b07, 0x4b07], "Rapoo VT3S Max V2"),
    nordic(&[0x14a6, 0x46a6], "Rapoo VT3S Pro V2"),
    nordic(&[0x1464, 0x4664], "Rapoo VT3S V2"),
    nordic(&[0x1b14, 0x4b14], "Rapoo VT4 Air Max V2"),
    nordic(&[0x1477, 0x4677], "Rapoo VT4 Max Master V2"),
    nordic(&[0x1b03, 0x4b03], "Rapoo VT4 Max V2"),
    nordic(&[0x145b, 0x465b], "Rapoo VT4 V2"),
    nordic(&[0x1451, 0x4651], "Rapoo VT6"),
    nordic(&[0x1452, 0x4652], "Rapoo VT6 Max"),
    nordic(&[0x1413, 0x4613], "Rapoo VT7"),
    nordic(&[0x1b0e, 0x4b0e], "Rapoo VT7 Air Max V2"),
    nordic(&[0x1416, 0x4616], "Rapoo VT7 Max"),
    nordic(&[0x1470, 0x4670], "Rapoo VT7 Max Master V2"),
    nordic(&[0x1b05, 0x4b05], "Rapoo VT7 Max V2"),
    nordic(&[0x14a7, 0x46a7], "Rapoo VT7 Pro V2"),
    nordic(&[0x1460, 0x4660], "Rapoo VT7 V2"),
    nordic(&[0x1b0f, 0x4b0f], "Rapoo VT7S Air Max V2"),
    nordic(&[0x1471, 0x4671], "Rapoo VT7S Max Master V2"),
    nordic(&[0x1b02, 0x4b02], "Rapoo VT7S Max V2"),
    nordic(&[0x14a8, 0x46a8], "Rapoo VT7S Pro V2"),
    nordic(&[0x1459, 0x4659], "Rapoo VT7S V2"),
    nordic(&[0x1b15, 0x4b15], "Rapoo VT8 Air Max V2"),
    nordic(&[0x1478, 0x4678], "Rapoo VT8 Max Master V2"),
    nordic(&[0x1b0b, 0x4b0b], "Rapoo VT8 Max V2"),
    nordic(&[0x146c, 0x466c], "Rapoo VT8 V2"),
    nordic(&[0x1414, 0x4614], "Rapoo VT9"),
    nordic(&[0x1b10, 0x4b10], "Rapoo VT9 Air Max V2"),
    nordic(&[0x1418, 0x4618], "Rapoo VT9 Max"),
    nordic(&[0x1473, 0x4673], "Rapoo VT9 Max Master V2"),
    nordic(&[0x1b08, 0x4b08], "Rapoo VT9 Max V2"),
    nordic(&[0x14a9, 0x46a9], "Rapoo VT9 Pro V2"),
    nordic(&[0x1466, 0x4666], "Rapoo VT9 V2"),
    nordic(&[0x1b11, 0x4b11], "Rapoo VT9S Air Max V2"),
    nordic(&[0x1474, 0x4674], "Rapoo VT9S Max Master V2"),
    nordic(&[0x1b01, 0x4b01], "Rapoo VT9S Max V2"),
    nordic(&[0x14aa, 0x46aa], "Rapoo VT9S Pro V2"),
    nordic(&[0x1453, 0x4653], "Rapoo VT9S V2"),
    nordic(&[0x1214], "Rapoo wireless receiver"),
];

pub(super) fn read(
    device: &HidDevice,
    report: Report,
    spec: &Model,
) -> Result<Option<(&'static str, Charge)>> {
    // Awake receivers broadcast roughly every three seconds. A cable can be
    // quieter, so leave the level unavailable until we see a fresh report.
    let wait_ms = if matches!(report, Report::OriginalVt9) {
        2500
    } else {
        3200
    };
    input(device, Duration::from_millis(wait_ms), |frame| {
        parse(report, spec, frame)
    })
}

fn parse(report: Report, spec: &Model, frame: &[u8]) -> Option<(&'static str, Charge)> {
    match (report, frame) {
        // The mode and DPI bytes vary. The original receiver can pad this report.
        (Report::OriginalVt9, [0xbb, 0xb0, _, _, 3, state @ (1 | 2), level @ 0..=100, ..]) => {
            Some((spec.name, (*level, Some(*state == 2))))
        }
        // Some older devices expose another collection with ten-byte reports.
        (Report::Legacy, [0xbb, 0xb0, _, _, _, state @ (1 | 2), level @ 1..=100]) => {
            Some((spec.name, (*level, Some(*state == 2))))
        }
        (Report::Nordic, [7, flags, _, _, _, _, _, state @ 1..=3, level @ 1..=100, ..])
            if (13..=19).contains(&frame.len()) =>
        {
            let charging = *state != 1;
            let mouse = match flags & 0x0f {
                // The long RF report retains the last level after disconnection.
                0 if frame.len() == 19 && frame[18] & 0x80 == 0 => return None,
                0 => paired_mouse(frame).unwrap_or(spec),
                // A powered-off VT9 reports a spurious 1% while on USB power.
                2 if charging && *level == 1 && spec.products.contains(&0x4614) => return None,
                1 | 2 => spec,
                _ => return None,
            };
            Some((mouse.name, (*level, Some(charging))))
        }
        _ => None,
    }
}

fn paired_mouse(frame: &[u8]) -> Option<&'static Model> {
    let cable = u16::from_le_bytes(frame.get(13..15)?.try_into().ok()?);
    MODELS.iter().find(|candidate| {
        matches!(candidate.protocol, Rapoo(Report::Nordic))
            && candidate.products.get(1) == Some(&cable)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // VT3 Max and VT9 receiver captures published in BatteryHub's Rapoo notes.
    const VT3: [u8; 19] = [
        7, 0x20, 3, 0x20, 3, 0x20, 3, 1, 25, 0, 4, 0x84, 0, 0x17, 0x46, 0, 2, 3, 0xbc,
    ];
    const VT9: [u8; 16] = [
        7, 0x10, 3, 0x40, 6, 0x40, 6, 1, 100, 0, 3, 1, 0, 0x14, 0x46, 1,
    ];

    fn decode(product: u16, frame: &[u8]) -> Option<(&'static str, Charge)> {
        let spec = MODELS
            .iter()
            .find(|m| m.products.contains(&product))
            .unwrap();
        let Rapoo(report) = spec.protocol else {
            unreachable!()
        };
        parse(report, spec, frame)
    }

    #[test]
    fn original_vt9_accepts_dpi_changes_and_padded_reports() {
        let report = Report::OriginalVt9;
        assert!(report.matches((0xff00, 0x0e)));
        assert!(!Report::Nordic.matches((0xff00, 0x0e)));
        for frame in [
            &[0xbb, 0xb0, 0x42, 0x20, 3, 1, 100][..],
            &[0xbb, 0xb0, 0x51, 0x84, 3, 1, 100, 0, 0],
        ] {
            assert_eq!(
                parse(report, &ORIGINAL_VT9, frame),
                Some(("Rapoo VT9 Pro", (100, Some(false))))
            );
        }
    }

    #[test]
    fn recognizes_only_paired_nordic_cable_ids() {
        assert_eq!(
            decode(0x1214, &VT3),
            Some(("Rapoo VT3 Max", (25, Some(false))))
        );
        assert_eq!(
            decode(0x1417, &VT9),
            Some(("Rapoo VT9", (100, Some(false))))
        );
        let default = Some(("Rapoo VT3 Max", (100, Some(false))));
        assert_eq!(decode(0x1417, &VT9[..13]), default);
        for id in [0, 0x1414, 0x4405, 0xffff_u16] {
            let mut frame = VT9;
            frame[13..15].copy_from_slice(&id.to_le_bytes());
            assert_eq!(decode(0x1417, &frame), default);
        }
    }

    #[test]
    fn discards_stale_and_incomplete_nordic_reports() {
        for len in 0..13 {
            assert_eq!(decode(0x1417, &VT3[..len]), None);
        }
        for (offset, value) in [
            (0, 8),
            (1, 0x23),
            (7, 0),
            (7, 4),
            (8, 0),
            (8, 101),
            (18, 0x3c),
        ] {
            let mut frame = VT3;
            frame[offset] = value;
            assert_eq!(decode(0x1417, &frame), None);
        }
        let mut oversized = VT3.to_vec();
        oversized.push(0);
        assert_eq!(decode(0x1417, &oversized), None);
    }

    #[test]
    fn cable_needs_no_rf_link_and_handles_both_charging_states() {
        let mut cable = VT3;
        cable[1] = 0x22;
        cable[18] = 0;
        for state in [2, 3] {
            cable[7] = state;
            assert_eq!(
                decode(0x4617, &cable),
                Some(("Rapoo VT3 Max", (25, Some(true))))
            );
        }
        cable[8] = 1;
        cable[13] = 0x14;
        assert_eq!(decode(0x4614, &cable), None);
        let mut receiver = VT9;
        receiver[8] = 1;
        assert_eq!(
            decode(0x1414, &receiver),
            Some(("Rapoo VT9", (1, Some(false))))
        );
    }

    #[test]
    fn legacy_reports_are_scoped_to_seven_bytes_and_known_devices() {
        let mut frame = [0xbb, 0xb0, 0x71, 0x84, 3, 2, 95];
        assert_eq!(
            decode(0x4433, &frame),
            Some(("Rapoo VT1 Pro Max", (95, Some(true))))
        );
        assert_eq!(decode(0x1417, &frame), None);
        assert_eq!(decode(0x1205, &VT3), None);
        assert_eq!(
            decode(0x1205, &[0xbb, 0xb0, 0x51, 0x20, 3, 1, 98]),
            Some(("Rapoo VT9 Pro", (98, Some(false))))
        );
        assert_eq!(decode(0x4433, &frame[..6]), None);
        let mut other = [0; 10];
        other[..7].copy_from_slice(&frame);
        assert_eq!(decode(0x4433, &other), None);
        for invalid in [0, 101, 0x7f] {
            frame[6] = invalid;
            assert_eq!(decode(0x4433, &frame), None);
        }
    }
}
