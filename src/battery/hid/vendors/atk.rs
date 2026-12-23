use hidapi::HidDevice;

use super::{
    Charge, Model, Protocol::Atk, Result, extra::check_reports, model, output, read_compx,
};

const VENDOR: u16 = 0x373b;

#[derive(Clone, Copy)]
pub(super) enum Channel {
    Compx,
    NearLinkCable,
    NearLinkReceiver,
}

const fn cable(products: &'static [u16], name: &'static str) -> Model {
    model(VENDOR, products, name, Atk(Channel::NearLinkCable))
}

const fn receiver(products: &'static [u16], name: &'static str) -> Model {
    model(VENDOR, products, name, Atk(Channel::NearLinkReceiver))
}

const fn compx(products: &'static [u16], name: &'static str) -> Model {
    model(VENDOR, products, name, Atk(Channel::Compx))
}

// ATK HUB mouse IDs via OpenMouse's ATK and BITMOUSE tables. The brand
// also sells keyboards, and some mice expose two different report 8 layouts.
// Match the exact channel and descriptor before sending any battery command.
pub(super) const MODELS: &[Model] = &[
    cable(&[0x1223], "ATK A9 2.0 NK"),
    cable(&[0x1305, 0x134e], "ATK A9 3.0 NK"),
    cable(&[0x1343], "ATK A9 Air"),
    cable(&[0x1288], "ATK A9 Air+"),
    cable(&[0x1268], "ATK A9 Mini"),
    cable(&[0x1251], "ATK A9 Mini+"),
    cable(&[0x12d0], "ATK A9 NB Ultra"),
    cable(&[0x1263], "ATK A9 Plus 2.0+"),
    cable(&[0x1337, 0x134f], "ATK A9 Plus 3.0 NK"),
    cable(&[0x1224, 0x1300], "ATK A9 Plus NK"),
    cable(&[0x11db, 0x1264, 0x1301], "ATK A9 Pro Max 2.0 NK"),
    cable(&[0x1338, 0x1350], "ATK A9 Pro Max 3.0 NK"),
    cable(&[0x130f, 0x134d], "ATK A9 SE 3.0 NK"),
    cable(&[0x1222], "ATK A9 SE NK"),
    cable(&[0x1314], "ATK A9 Ultimate"),
    cable(&[0x1211], "ATK A9 Ultimate 3.0"),
    cable(&[0x1287, 0x12f1], "ATK A9 Ultimate+"),
    cable(&[0x128f], "ATK A9 Ultra Max 2.0+"),
    cable(&[0x1344], "ATK F1 V3 Ultimate"),
    cable(&[0x1304, 0x1308, 0x1345], "ATK F1 V3 Ultimate+"),
    cable(&[0x1307], "ATK F1 V3 Ultra Max"),
    cable(&[0x123a], "ATK Ghost Ultimate"),
    cable(&[0x12ce, 0x1312, 0x137e], "ATK Phantom Ultimate"),
    cable(&[0x12e3], "ATK U2 Plus NK"),
    cable(&[0x12ec], "ATK X1 Air+"),
    cable(&[0x130e], "ATK X1 SE NK"),
    cable(&[0x1299], "ATK X1 SE NearLink"),
    cable(&[0x12d9], "ATK X1 Ultimate 2.0+"),
    cable(&[0x12de], "ATK X1 Ultra Max 2.0+ Tri-Mode"),
    cable(&[0x1376], "ATK X1 V3 SE NK"),
    cable(&[0x1154], "ATK Zero"),
    cable(&[0x129e], "ATK Zero+"),
    cable(&[0x1331], "ATK Zero+ Gengar Edition"),
    cable(&[0x124c, 0x1311, 0x135c], "VXE R1 NK"),
    cable(&[0x129a], "VXE R1 Pro Max 2.0 NK"),
    cable(&[0x124d, 0x1310, 0x135b], "VXE R1 S NK"),
    cable(&[0x12dc, 0x1368], "VXE R1 SE+"),
    cable(&[0x12b1], "VXE R2 SE NK"),
    cable(&[0x1213, 0x12d2, 0x135d], "VXE V3 NK"),
    cable(&[0x1215], "VXE V3 Plus"),
    cable(&[0x127b], "VXE V3 Pro Max"),
    cable(&[0x1214, 0x1306], "VXE V3 Pro NK"),
    cable(&[0x1367], "VXE V3 Pro Silent NK"),
    cable(&[0x1366], "VXE V3 Silent NK"),
    receiver(
        &[
            0x11dc, 0x1291, 0x12af, 0x12cd, 0x1315, 0x133e, 0x1347, 0x1348,
        ],
        "ATK / VXE NearLink 8K Nano receiver",
    ),
    receiver(&[0x12d1], "ATK / VXE NearLink 8K Tower receiver"),
    receiver(
        &[
            0x124f, 0x1290, 0x12ea, 0x1302, 0x1332, 0x1346, 0x134b, 0x1375,
        ],
        "ATK / VXE NearLink 8K receiver",
    ),
    receiver(&[0x1216, 0x133f], "ATK / VXE NearLink Nano receiver"),
    receiver(&[0x1155], "ATK Zero"),
    compx(&[0x1157], "ATK A9"),
    compx(&[0x120a], "ATK A9 Air"),
    compx(&[0x127f, 0x1293], "ATK A9 Air+"),
    compx(&[0x1340], "ATK A9 MAG"),
    compx(&[0x1256, 0x125a], "ATK A9 Mini"),
    compx(&[0x133b], "ATK A9 Mini Sprigatito Edition"),
    compx(&[0x1269, 0x128e], "ATK A9 Mini+"),
    compx(&[0x1245], "ATK A9 NB"),
    compx(&[0x11f3], "ATK A9 NB Ultra"),
    compx(&[0x12ab], "ATK A9 NB Ultra+"),
    compx(&[0x1116], "ATK A9 NK"),
    compx(&[0x1115], "ATK A9 Plus NK"),
    compx(&[0x1117], "ATK A9 Pro Max"),
    compx(&[0x1135], "ATK A9 SE NK"),
    compx(&[0x12b3], "ATK A9 Ultimate Silent"),
    compx(&[0x127e, 0x1292], "ATK A9 Ultimate+"),
    compx(&[0x1119], "ATK A9 Ultra"),
    compx(&[0x11dd, 0x126f], "ATK A9 Ultra Max 2.0"),
    compx(&[0x11f2, 0x1270], "ATK A9 Ultra Max 2.0 Tri-Mode"),
    compx(&[0x12c6], "ATK A9 Wireless Charging"),
    compx(&[0x11a0], "ATK A9 X"),
    compx(&[0x114b], "ATK Dragonfly F1 V2 NK"),
    compx(&[0x114a], "ATK Dragonfly F1 V2 Plus NK"),
    compx(&[0x11ab], "ATK Dragonfly F1 V2 Pro Max"),
    compx(&[0x114c], "ATK Dragonfly F1 V2 SE NK"),
    compx(&[0x1230], "ATK Duckbill Extreme"),
    compx(&[0x11a6], "ATK Duckbill Ultra"),
    compx(&[0x1045], "ATK F1 Extreme"),
    compx(&[0x11e3], "ATK F1 Extreme 2.0"),
    compx(&[0x105b], "ATK F1 Leviatan"),
    compx(&[0x11f0], "ATK F1 Leviatan 2.0"),
    compx(&[0x1014], "ATK F1 Pro"),
    compx(&[0x1015], "ATK F1 Pro Max"),
    compx(&[0x102e], "ATK F1 Ultimate"),
    compx(&[0x11e4], "ATK F1 Ultimate 2.0"),
    compx(&[0x129c], "ATK F1 Ultimate 2.0+"),
    compx(&[0x103c], "ATK F1 Ultra"),
    compx(&[0x11ed, 0x126e], "ATK F1 Ultra Max 2.0"),
    compx(&[0x132a], "ATK F1 V3 Pikachu Edition"),
    compx(&[0x12fa], "ATK F1 V3 Ultimate"),
    compx(&[0x12a8, 0x12a9], "ATK F1 V3 Ultimate+"),
    compx(&[0x1030], "ATK Fierce X"),
    compx(&[0x12d7], "ATK Flow 7"),
    compx(&[0x120d], "ATK Ghost Extreme"),
    compx(&[0x128a], "ATK Ghost Extreme+"),
    compx(&[0x120e], "ATK Ghost Ultimate"),
    compx(&[0x128b], "ATK Ghost Ultimate+"),
    compx(&[0x132b], "ATK MAD R"),
    compx(&[0x103e], "ATK MAD R Major"),
    compx(&[0x104c], "ATK MAD R Major+"),
    compx(&[0x1296], "ATK Phantom Ultimate"),
    compx(&[0x11aa], "ATK U2"),
    compx(&[0x1086], "ATK U2 Mini"),
    compx(&[0x11f6], "ATK U2 Mini 2.0"),
    compx(&[0x128d], "ATK U2 Mini 2.0+"),
    compx(&[0x110e], "ATK U2 NK"),
    compx(&[0x110d, 0x126c], "ATK U2 Plus NK"),
    compx(&[0x1158, 0x126d], "ATK U2 Pro Max"),
    compx(&[0x1149], "ATK U2 SE NK"),
    compx(&[0x1087], "ATK U2 Ultimate"),
    compx(&[0x11f5], "ATK U2 Ultimate 2.0"),
    compx(&[0x128c], "ATK U2 Ultimate 2.0+"),
    compx(&[0x10ac], "ATK U2 Ultra"),
    compx(&[0x11f7], "ATK U2 Ultra Max 2.0"),
    compx(&[0x1266], "ATK X Extreme"),
    compx(&[0x127c, 0x12a2], "ATK X1 Air+"),
    compx(&[0x10e9], "ATK X1 Extreme"),
    compx(&[0x11e5], "ATK X1 Extreme 2.0"),
    compx(&[0x1285], "ATK X1 Extreme 2.0+"),
    compx(&[0x120b], "ATK X1 Extreme GT"),
    compx(&[0x113e], "ATK X1 Lite"),
    compx(&[0x1341], "ATK X1 MAG"),
    compx(&[0x1016], "ATK X1 Pro"),
    compx(&[0x1017], "ATK X1 Pro Max"),
    compx(&[0x1106, 0x131a], "ATK X1 S NK"),
    compx(&[0x1107], "ATK X1 SE NK"),
    compx(&[0x103d], "ATK X1 Ultimate"),
    compx(&[0x11e7], "ATK X1 Ultimate 2.0"),
    compx(&[0x12b4], "ATK X1 Ultimate 2.0 Silent"),
    compx(&[0x102f], "ATK X1 Ultra"),
    compx(&[0x11ec, 0x1274, 0x12ff], "ATK X1 Ultra Max 2.0"),
    compx(&[0x113f], "ATK X1E"),
    compx(&[0x115c], "ATK Y9 NK"),
    compx(&[0x115b], "ATK Y9 Plus NK"),
    compx(&[0x10fd], "ATK Y9 Pro Max"),
    compx(&[0x115d], "ATK Y9 SE NK"),
    compx(&[0x11cf], "ATK Y9 Ultimate"),
    compx(&[0x1018], "ATK Z1 Pro"),
    compx(&[0x1019], "ATK Z1 Pro Max"),
    compx(&[0x1201], "ATK Z1 Ultimate 2.0"),
    compx(&[0x12b0], "ATK Z1 Ultimate 2.0+"),
    compx(&[0x104a], "ATK Z1 Ultra"),
    compx(&[0x124e], "ATK Zero"),
    compx(&[0x11cc], "ATK Zero EX"),
    compx(&[0x1289], "ATK Zero EX+"),
    compx(&[0x1271], "VXE R1"),
    compx(&[0x1272], "VXE R1 Pro"),
    compx(&[0x1065, 0x1066, 0x10c7, 0x10c8], "VXE R1 NK"),
    compx(&[0x121f], "VXE R1 S NK"),
    compx(&[0x1358], "VXE R1 SE+"),
    compx(&[0x12bf, 0x1359], "VXE R1 SE+ Silent"),
    compx(&[0x11d2, 0x11f9], "VXE R1 Ultra"),
    compx(&[0x1084], "VXE R1S+"),
    compx(&[0x1248], "VXE X3"),
    compx(&[0x1249], "VXE X3 Pro"),
    compx(&[0x124a], "VXE X3 Turbo"),
];

impl Channel {
    pub(super) fn matches(self, usage: (u16, u16)) -> bool {
        match self {
            Self::Compx => usage == (0xff02, 2),
            Self::NearLinkCable | Self::NearLinkReceiver => usage == (0xff05, 1),
        }
    }

    fn payload_bits(self) -> u32 {
        match self {
            Self::Compx => 16 * 8,
            Self::NearLinkCable | Self::NearLinkReceiver => 63 * 8,
        }
    }
}

pub(super) fn read(device: &HidDevice, channel: Channel) -> Result<Option<Charge>> {
    let bits = channel.payload_bits();
    if !check_reports(device, 8, bits, bits, 0)? {
        return Ok(None);
    }
    let target = match channel {
        Channel::Compx => return read_compx(device),
        Channel::NearLinkCable => 0,
        Channel::NearLinkReceiver => 1,
    };
    let query = |command| {
        output(device, &request(target, command), |frame| {
            response(frame, command)
        })
    };
    let Some(level @ 0..=100) = query(LEVEL)? else {
        return Ok(None);
    };
    let charging = match query(CHARGING) {
        Ok(Some(0)) => Some(false),
        Ok(Some(1)) => Some(true),
        _ => None,
    };
    Ok(Some((level, charging)))
}

const LEVEL: u8 = 0x07;
const CHARGING: u8 = 0x0f;

fn request(target: u8, command: u8) -> [u8; 64] {
    let mut frame = [0; 64];
    frame[..8].copy_from_slice(&[8, 0, 0x72, 2, 0, target, command, 1]);
    frame[1] = frame[2..8].iter().sum();
    frame
}

fn response(frame: &[u8], command: u8) -> Option<u8> {
    // Both transports reply as target 0. Sequence bytes vary by firmware.
    // Ignore bytes beyond the announced payload, which can contain stale data.
    match frame {
        [8, 0x72, 0, _, 0, echo, 1, value, ..] if *echo == command => Some(*value),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_compx_and_nearlink_collections() {
        for channel in [Channel::NearLinkCable, Channel::NearLinkReceiver] {
            assert!(channel.matches((0xff05, 1)));
            assert!(!channel.matches((0xff02, 2)));
            assert_eq!(channel.payload_bits(), 504);
        }
        assert!(!Channel::Compx.matches((0xff05, 1)));
        assert!(Channel::Compx.matches((0xff02, 2)));
        assert_eq!(Channel::Compx.payload_bits(), 128);
    }

    #[test]
    fn queries_the_mouse_on_its_cable_or_behind_a_receiver() {
        assert_eq!(request(0, LEVEL)[..8], [8, 0x7c, 0x72, 2, 0, 0, 7, 1]);
        assert_eq!(request(1, CHARGING)[..8], [8, 0x85, 0x72, 2, 0, 1, 15, 1]);
        assert_eq!(response(&[8, 0x72, 0, 5, 0, 7, 1, 45], LEVEL), Some(45));
        assert_eq!(
            response(&[8, 0x72, 0, 0x3a, 0, 15, 1, 1, 88], CHARGING),
            Some(1)
        );
        for data in [
            &[8, 0x72, 0, 5, 0, 7, 1][..],
            &[8, 0x72, 0xff, 5, 0, 7, 1, 45],
            &[8, 0x72, 0, 5, 0, 7, 0, 45],
            &[8, 0x72, 0, 5, 0, 15, 1, 1],
            &request(1, LEVEL),
        ] {
            assert_eq!(response(data, LEVEL), None);
        }
    }
}
