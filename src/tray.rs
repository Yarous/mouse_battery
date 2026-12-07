use std::thread;

use ksni::{Icon, OfflineReason, ToolTip, blocking::TrayMethods, menu::StandardItem};
use zbus::{Error, blocking::Connection, fdo::RequestNameFlags};

use crate::{POLL_INTERVAL, bar::Status, battery};

const TITLE: &str = "Mouse Battery";
const INSTANCE: &str = "io.github.Yarous.MouseBattery";

pub fn run() -> battery::Result<()> {
    // The user service and XDG autostart can both launch during an upgrade.
    let bus = Connection::session()?;
    match bus.request_name_with_flags(INSTANCE, RequestNameFlags::DoNotQueue.into()) {
        Ok(_) => {}
        Err(Error::NameTaken) => return Ok(()),
        Err(error) => return Err(error.into()),
    }

    let tray = Tray(Status::read()).assume_sni_available(true).spawn()?;
    while !tray.is_closed() {
        thread::sleep(POLL_INTERVAL);
        let status = Status::read();
        tray.update(|tray| tray.0 = status);
    }
    Ok(())
}

struct Tray(Status);

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "mouse-battery".into()
    }

    fn title(&self) -> String {
        TITLE.into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        [1, 2].map(|scale| percentage_icon(&self.0, scale)).into()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: TITLE.into(),
            description: self.0.detail(),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        vec![
            StandardItem {
                label: self.0.detail(),
                enabled: false,
                ..Default::default()
            }
            .into(),
        ]
    }

    fn watcher_offline(&self, _reason: OfflineReason) -> bool {
        // Let the item register when a tray host starts or restarts.
        true
    }
}

// Five rows of 3-pixel digits. Render at two sizes for standard and HiDPI trays.
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 2, 2, 2],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];
const DASH: [u8; 5] = [0, 0, 7, 0, 0];

fn percentage_icon(status: &Status, scale: usize) -> Icon {
    let width = 22 * scale;
    let mut data = vec![0; width * width * 4];
    let color = match status.class() {
        "charging" => [255, 100, 231, 161],
        "low" => [255, 255, 176, 125],
        "unavailable" => [255, 187, 193, 204],
        _ => [255, 249, 250, 251],
    };
    let digits: Vec<_> = match status.percent() {
        Some(percent) => percent
            .to_string()
            .bytes()
            .map(|digit| DIGITS[(digit - b'0') as usize])
            .collect(),
        None => vec![DASH],
    };
    let text_start = (22 - (digits.len() * 8 - 2)) / 2;
    for y in 0..width {
        for x in 0..width {
            let (lx, ly) = (x / scale, y / scale);
            let pixel = if (7..17).contains(&ly)
                && lx >= text_start
                && digits.get((lx - text_start) / 8).is_some_and(|rows| {
                    let column = ((lx - text_start) / 2) % 4;
                    column < 3 && (rows[(ly - 7) / 2] & (4 >> column)) != 0
                }) {
                color
            } else if (3..21).contains(&ly) && ((1..21).contains(&lx) || (5..19).contains(&ly)) {
                [255, 31, 36, 47]
            } else {
                continue;
            };
            let offset = (y * width + x) * 4;
            data[offset..offset + 4].copy_from_slice(&pixel);
        }
    }
    Icon {
        width: width as i32,
        height: width as i32,
        data,
    }
}
