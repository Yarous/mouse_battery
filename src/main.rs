mod battery;

use std::{env, fs, path::Path, process::ExitCode};

use gtk::{gio, glib, prelude::*};
use libappindicator::{AppIndicator, AppIndicatorStatus};

const TITLE: &str = "Mouse Battery";
const ID: &str = "mouse-battery";
const POLL_INTERVAL_SECS: u32 = 30;
const UNAVAILABLE: &str = "Battery unavailable";
const MOUSE_ICON: &str = "input-mouse-symbolic";
const UNAVAILABLE_ICON: &str = "battery-missing-symbolic";

fn main() -> ExitCode {
    let result = match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => run_indicator(),
        [argument] if argument == "--once" => {
            battery::read().map(|reading| println!("{}%", reading.percent))
        }
        [argument] if argument == "--udev-rules" => {
            battery::udev_rules();
            Ok(())
        }
        [argument] if argument == "--list-usb" => {
            battery::list_usb();
            Ok(())
        }
        _ => Err("Usage: mouse-battery [--once | --list-usb | --udev-rules]".into()),
    };

    if let Err(error) = result {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn run_indicator() -> battery::Result<()> {
    gtk::init()?;
    let icons = glib::user_runtime_dir().join(ID);
    write_charging_icons(&icons)?;
    let mut indicator = AppIndicator::new(ID, UNAVAILABLE_ICON);
    indicator.set_title(TITLE);
    indicator.set_icon_full(UNAVAILABLE_ICON, UNAVAILABLE);
    indicator.set_label("—", "100%");

    let mut menu = gtk::Menu::new();
    let battery_item = gtk::MenuItem::with_label(UNAVAILABLE);
    battery_item.set_sensitive(false);
    menu.append(&battery_item);
    menu.show_all();
    indicator.set_menu(&mut menu);
    indicator.set_status(AppIndicatorStatus::Active);

    let poll = glib::MainContext::default().spawn_local(async move {
        let mut previous = None;
        loop {
            let reading = gio::spawn_blocking(battery::read)
                .await
                .unwrap_or_else(|_| Err("Battery polling thread panicked".into()))
                .map_err(|error| error.to_string());
            if previous.as_ref() != Some(&reading) {
                match &reading {
                    Ok(battery) => {
                        let icon = if battery.charging == Some(true) {
                            icons
                                .join(format!("charging-{}.svg", charging_level(battery.percent)))
                                .to_string_lossy()
                                .into_owned()
                        } else {
                            MOUSE_ICON.to_owned()
                        };
                        let detail = battery.description();
                        indicator.set_label(&format!("{}%", battery.percent), "100%");
                        indicator.set_icon_full(&icon, &detail);
                        battery_item.set_label(&detail);
                    }
                    Err(error) => {
                        eprintln!("{error}");
                        indicator.set_label("—", "100%");
                        indicator.set_icon_full(UNAVAILABLE_ICON, UNAVAILABLE);
                        battery_item.set_label(UNAVAILABLE);
                    }
                }
                previous = Some(reading);
            }
            glib::timeout_future_seconds(POLL_INTERVAL_SECS).await;
        }
    });

    gtk::main();
    poll.abort();
    Ok(())
}

fn write_charging_icons(directory: &Path) -> battery::Result<()> {
    fs::create_dir_all(directory)?;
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
        glib::file_set_contents(
            directory.join(format!("charging-{level}.svg")),
            svg.as_bytes(),
        )?;
    }
    Ok(())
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
    use super::charging_level;

    #[test]
    fn charging_icon_tracks_fill_until_the_battery_is_full() {
        for (percent, level) in [(0, 0), (13, 1), (54, 5), (55, 6), (99, 9), (100, 10)] {
            assert_eq!(charging_level(percent), level);
        }
    }
}
