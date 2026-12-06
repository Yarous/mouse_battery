mod battery;

use std::{env, process::ExitCode};

use gtk::{gio, glib, prelude::*};
use libappindicator::{AppIndicator, AppIndicatorStatus};

const TITLE: &str = "Razer mouse battery";
const ID: &str = "razer-mouse-battery";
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
        _ => Err("Usage: razer-battery [--once]".into()),
    };

    if let Err(error) = result {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn run_indicator() -> battery::Result<()> {
    gtk::init()?;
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
                            charging_icon(battery.percent)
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

fn charging_icon(percent: u8) -> String {
    if percent == 100 {
        return "battery-level-100-charged-symbolic".into();
    }

    let fill = ((percent + 5) / 10).min(9) * 10;
    format!("battery-level-{fill}-charging-symbolic")
}

#[cfg(test)]
mod tests {
    use super::charging_icon;

    #[test]
    fn charging_icon_tracks_fill_until_the_battery_is_full() {
        for (percent, fill) in [(0, 0), (13, 10), (54, 50), (55, 60), (99, 90)] {
            assert_eq!(
                charging_icon(percent),
                format!("battery-level-{fill}-charging-symbolic")
            );
        }
        assert_eq!(charging_icon(100), "battery-level-100-charged-symbolic");
    }
}
