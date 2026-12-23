use std::{
    env, fs, io, os::unix::fs::PermissionsExt, path::PathBuf, sync::OnceLock, thread,
    time::Duration,
};

use ksni::{ToolTip, TrayMethods, menu::StandardItem};
use tempfile::TempDir;
use zbus::{Error, fdo::RequestNameFlags};

use crate::{
    POLL_INTERVAL, Result,
    bar::{Monitor, Status, escape_markup},
    bus,
};

const MOUSE_ICON: &str = "input-mouse-symbolic";
const UNAVAILABLE_ICON: &str = "battery-missing-symbolic";
const UNAVAILABLE: &str = "Battery unavailable";
const TITLE: &str = "Mouse Battery";
const INSTANCE: &str = "io.github.Yarous.MouseBattery";
const TRAY_TIMEOUT: Duration = Duration::from_secs(5);

pub fn run() -> Result<()> {
    // The user service and XDG autostart can both launch during an upgrade.
    let bus = bus::session()?;
    match bus.request_name_with_flags(INSTANCE, RequestNameFlags::DoNotQueue.into()) {
        Ok(_) => {}
        Err(Error::NameTaken) => return Ok(()),
        Err(error) => return Err(error.into()),
    }

    let mut monitor = Monitor::new(crate::battery::Reader::with_session(bus));
    let mut displayed = monitor.read();
    let item = Tray {
        status: displayed.clone(),
        icons: OnceLock::new(),
    };
    // ksni opens its own connection to the desktop's tray watcher.
    let tray = bus::wait(TRAY_TIMEOUT, item.assume_sni_available(true).spawn())??;
    while !tray.is_closed() {
        thread::sleep(POLL_INTERVAL);
        let status = monitor.read();
        if status != displayed {
            displayed = status.clone();
            bus::wait(TRAY_TIMEOUT, tray.update(|tray| tray.status = status))?;
        }
    }
    Ok(())
}

struct Tray {
    status: Status,
    icons: OnceLock<Option<TempDir>>,
}

impl Tray {
    fn detail(&self) -> String {
        if self.status.percent().is_some() {
            self.status.detail()
        } else {
            UNAVAILABLE.into()
        }
    }

    fn charging_icon(&self, percent: u8) -> String {
        let level = charging_level(percent);
        let icons = self.icons.get_or_init(|| {
            create_charging_icons()
                .inspect_err(|error| eprintln!("Could not create charging icons: {error}"))
                .ok()
        });
        match icons.as_ref().and_then(|dir| dir.path().to_str()) {
            Some(path) => format!("{path}/charging-{level}.svg"),
            None if level == 10 => "battery-level-100-charged-symbolic".into(),
            None => format!("battery-level-{}-charging-symbolic", level * 10),
        }
    }
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "mouse-battery".into()
    }

    fn title(&self) -> String {
        TITLE.into()
    }

    fn icon_name(&self) -> String {
        match self.status.percent() {
            Some(percent) if self.status.charging() == Some(true) => self.charging_icon(percent),
            Some(_) => MOUSE_ICON.into(),
            None => UNAVAILABLE_ICON.into(),
        }
    }

    fn icon_accessible_desc(&self) -> String {
        self.detail()
    }

    fn x_ayatana_label(&self) -> String {
        self.status
            .percent()
            .map_or_else(|| "—".into(), |percent| format!("{percent}%"))
    }

    fn x_ayatana_label_guide(&self) -> String {
        "100%".into()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: TITLE.into(),
            description: escape_markup(&self.detail()),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        vec![
            StandardItem {
                label: self.detail(),
                enabled: false,
                ..Default::default()
            }
            .into(),
        ]
    }
}

fn create_charging_icons() -> io::Result<TempDir> {
    let mut builder = tempfile::Builder::new();
    builder
        .prefix("mouse-battery-")
        .permissions(fs::Permissions::from_mode(0o700));
    let runtime_dir = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let directory = match runtime_dir.filter(|path| path.is_absolute() && path.is_dir()) {
        Some(path) => builder.tempdir_in(path)?,
        None => builder.tempdir()?,
    };
    for level in 0..=10 {
        let fill_top = 13 - level;
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <g fill="#fff">
    <rect x="1.75" y="2.5" width="8.5" height="12" rx="1.25" fill="none" stroke="#fff" stroke-width="1.25"/>
    <rect x="4.5" y="0.75" width="3" height="1.75" rx="0.5"/>
    <rect x="3.25" y="{fill_top}.5" width="5.5" height="{level}"/>
    <path d="M14.1 4.2 10.9 9.2h2l-.6 3.9 3.3-5.1h-2.1z"/>
  </g>
</svg>"##
        );
        fs::write(
            directory.path().join(format!("charging-{level}.svg")),
            svg.as_bytes(),
        )?;
    }
    Ok(directory)
}

fn charging_level(percent: u8) -> u8 {
    if percent >= 100 {
        10
    } else {
        ((percent + 5) / 10).min(9)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battery::Reading;
    use ksni::Tray as _;

    #[test]
    fn uses_theme_icons_when_temporary_storage_is_unavailable() {
        let tray = Tray {
            status: Status::default(),
            icons: OnceLock::from(None),
        };
        assert_eq!(tray.charging_icon(7), "battery-level-10-charging-symbolic");
        assert_eq!(
            tray.charging_icon(100),
            "battery-level-100-charged-symbolic"
        );
    }

    #[test]
    fn escapes_model_only_in_tooltip_and_creates_icons_only_when_charging() {
        let reading = |charging| {
            Status::from(Reading {
                percent: 53,
                charging,
                model: "Mouse <A&B>".into(),
                ..Default::default()
            })
        };
        let mut tray = Tray {
            status: Status::default(),
            icons: OnceLock::new(),
        };
        assert_eq!(tray.icon_name(), UNAVAILABLE_ICON);
        assert_eq!(tray.x_ayatana_label(), "—");
        tray.status = reading(Some(false));
        assert_eq!(tray.icon_name(), MOUSE_ICON);
        assert_eq!(tray.x_ayatana_label(), "53%");
        assert!(tray.icons.get().is_none());
        assert!(
            tray.tool_tip()
                .description
                .starts_with("Mouse &lt;A&amp;B&gt;")
        );
        assert!(tray.icon_accessible_desc().starts_with("Mouse <A&B>"));

        tray.status = reading(Some(true));
        let path = PathBuf::from(tray.icon_name());
        assert!(path.ends_with("charging-5.svg"));
        assert!(path.is_file());
        drop(tray);
        assert!(!path.exists());
    }

    #[test]
    fn charging_icon_tracks_fill_until_the_battery_is_full() {
        for (percent, level) in [(0, 0), (13, 1), (54, 5), (55, 6), (99, 9), (100, 10)] {
            assert_eq!(charging_level(percent), level);
        }
    }
}
