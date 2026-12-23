use std::{thread, time::Duration};

use hidapi::HidDevice;

use super::{Charge, Model, Protocol::Pulsefire, Result, model, output};

#[derive(Clone, Copy)]
pub(super) enum Profile {
    Haste,
    Dart,
    Haste2,
    Receiver,
    Haste2S { receiver: bool },
}

impl Profile {
    pub(super) fn interface(self) -> Option<u8> {
        match self {
            Self::Haste2S { .. } => None,
            _ => Some(2),
        }
    }

    pub(super) fn matches(self, usage: (u16, u16)) -> bool {
        match self {
            Self::Haste2S { .. } => usage == (0xff90, 0xff00),
            _ => usage == (0xff00, 1),
        }
    }

    fn check_link(self) -> bool {
        // The Haste 2 Wireless already supports a direct battery query on
        // both transports. A cable can report an inactive wireless link.
        matches!(self, Self::Receiver | Self::Haste2S { receiver: true })
    }
}

pub(super) const HASTE_2: Model = model(
    0x03f0,
    &[0x0d97, 0x0f98],
    "HyperX Pulsefire Haste 2 Wireless",
    Pulsefire(Profile::Haste2),
);

pub(super) const MODELS: &[Model] = &[
    model(
        0x03f0,
        &[0x028e, 0x048e],
        "HyperX Pulsefire Haste Wireless",
        Pulsefire(Profile::Haste),
    ),
    model(
        0x0951,
        &[0x16e1],
        "HyperX Pulsefire Dart",
        Pulsefire(Profile::Dart),
    ),
    model(
        0x03f0,
        &[0x0ab5],
        "HyperX Pulsefire Haste 2 Core Wireless",
        Pulsefire(Profile::Receiver),
    ),
    model(
        0x03f0,
        &[0x0da0],
        "HyperX Pulsefire Haste 2 Mini",
        Pulsefire(Profile::Receiver),
    ),
    model(
        0x03f0,
        &[0x06bf],
        "HyperX Pulsefire Saga Pro",
        Pulsefire(Profile::Receiver),
    ),
    model(
        0x03f0,
        &[0x0ab8],
        "HyperX Pulsefire Haste 2 S",
        Pulsefire(Profile::Haste2S { receiver: false }),
    ),
    model(
        0x03f0,
        &[0x0bb8],
        "HyperX Pulsefire Haste 2 S",
        Pulsefire(Profile::Haste2S { receiver: true }),
    ),
];

pub(super) fn read(device: &HidDevice, profile: Profile) -> Result<Option<Charge>> {
    if matches!(profile, Profile::Haste | Profile::Dart) {
        let mut request = [0; 65];
        request[1] = 0x51;
        // A heartbeat without a level is a complete reply, so don't wait
        // for another packet when the mouse is asleep.
        return output(device, &request, |frame| {
            let frame = frame.strip_prefix(&[0]).unwrap_or(frame);
            frame
                .starts_with(&[0x51])
                .then(|| heartbeat(profile, frame))
        })
        .map(Option::flatten);
    }

    let mut request = [0; 64];
    if profile.check_link() {
        request[..2].copy_from_slice(&[0x52, 1]);
        // After a reconnect the link reply can be lost. Only an explicit
        // disconnect should suppress the battery request.
        if output(device, &request, link)? == Some(false) {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(10));
    }

    request[..2].copy_from_slice(&[0x50, 2]);
    for attempt in 0..4 {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(30));
        }
        match output(device, &request, battery)? {
            Some(Reply::Waking) => continue,
            Some(Reply::Charge(reading)) => return Ok(Some(reading)),
            None => break,
        }
    }
    Ok(None)
}

fn heartbeat(profile: Profile, frame: &[u8]) -> Option<Charge> {
    match (profile, frame) {
        (Profile::Haste, [0x51, _, _, _, level @ 1..=100, state, ..])
        | (Profile::Dart, [0x51, 0, 0, 3, level @ 0..=100, state, ..]) => {
            Some((*level, charging(*state)))
        }
        _ => None,
    }
}

fn link(frame: &[u8]) -> Option<bool> {
    match frame {
        [0x53, 1, state @ 0..=1, ..] => Some(*state != 0),
        _ => None,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Reply {
    Waking,
    Charge(Charge),
}

fn battery(frame: &[u8]) -> Option<Reply> {
    match frame {
        [0x51, 2, level @ 0..=100, state, ..] => Some(Reply::Charge((*level, charging(*state)))),
        // The receiver asks for a retry while waking the mouse over radio.
        [0xff, ..] => Some(Reply::Waking),
        _ => None,
    }
}

fn charging(state: u8) -> Option<bool> {
    match state {
        0 | 2 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unnumbered_reports_distinguish_unavailable_and_empty() {
        let empty = [0x51, 0, 0, 3, 0, 0];
        assert_eq!(heartbeat(Profile::Haste, &empty), None);
        assert_eq!(heartbeat(Profile::Dart, &empty), Some((0, Some(false))));
        assert_eq!(
            heartbeat(Profile::Haste, &[0x51, 0, 0, 0, 100, 2]),
            Some((100, Some(false)))
        );
        assert_eq!(heartbeat(Profile::Haste, &[0x51, 0, 0, 0, 255, 1]), None);
        assert_eq!(
            heartbeat(Profile::Dart, &[0x51, 0, 0, 3, 69, 1]),
            Some((69, Some(true)))
        );
        // The 05 in this observed Dart response is not a percentage.
        assert_eq!(heartbeat(Profile::Dart, &[0x51, 0, 2, 0xec, 5, 0]), None);
        assert_eq!(heartbeat(Profile::Dart, &[0x51, 0, 0, 3, 69]), None);
    }

    #[test]
    fn ngenuity_handles_link_and_wake_reports_separately() {
        let report = [0x51, 2, 0x2f, 0, 0x1c, 0, 0xe8, 0x0e];
        assert_eq!(battery(&report), Some(Reply::Charge((47, Some(false)))));
        assert_eq!(battery(&[0x51, 2, 50, 3]), Some(Reply::Charge((50, None))));
        assert_eq!(battery(&[0x51, 2, 101, 1]), None);
        assert_eq!(battery(&[0x51, 2, 70]), None);
        assert_eq!(battery(&[0xff, 0, 0]), Some(Reply::Waking));
        assert_eq!(battery(&[0x53, 1, 0, 0]), None);
        assert_eq!(link(&report), None);
        assert_eq!(link(&[0x53, 1, 0]), Some(false));
        assert_eq!(link(&[0x53, 1, 1]), Some(true));
    }

    #[test]
    fn haste_2_s_uses_its_own_collection_and_skips_link_on_cable() {
        let receiver = Profile::Haste2S { receiver: true };
        assert!(receiver.matches((0xff90, 0xff00)));
        assert!(!receiver.matches((0xff00, 1)));
        assert!(receiver.check_link());
        assert!(!Profile::Haste2S { receiver: false }.check_link());
        assert!(!Profile::Haste2.check_link());
        assert!(!Profile::Haste2.matches((0xff90, 0xff00)));
        assert!(Profile::Dart.matches((0xff00, 1)));
        assert!(!Profile::Dart.matches((1, 2)));
    }
}
