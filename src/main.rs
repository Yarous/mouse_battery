mod bar;
mod battery;
mod setup;
mod tray;

use std::{env, io, process::ExitCode};

const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);

const HELP: &str = "Mouse Battery for Linux

Usage: mouse-battery [OPTION]
  --tray                  Show a StatusNotifier tray item (default)
  --once                  Print the percentage, or return an error
  --text                  Print a bar label
  --json                  Print one JSON status object
  --watch                 Stream JSON status for custom widgets
  --waybar                Print Waybar custom-module JSON
  --i3bar                 Stream standalone i3bar/swaybar status
  --i3bar-wrap SIDE CMD   Add a block to an existing status command (left/right)
  --setup                 Set up or change your panel integration
  --list-usb              List direct USB device IDs
  --udev-rules            Print Linux USB access rules
  --version               Print the version";

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let result = match args.as_slice() {
        [] => tray::run(),
        [arg] => match arg.as_str() {
            "--tray" => tray::run(),
            "--once" => battery::read().map(|reading| println!("{}%", reading.percent)),
            "--text" => bar::once(bar::Format::Text),
            "--json" => bar::once(bar::Format::Json),
            "--waybar" => bar::once(bar::Format::Waybar),
            "--watch" => bar::watch(bar::Format::Json),
            "--i3bar" => bar::watch(bar::Format::I3),
            "--setup" => setup::run(),
            "--udev-rules" => {
                battery::udev_rules();
                Ok(())
            }
            "--list-usb" => {
                battery::list_usb();
                Ok(())
            }
            "--help" | "-h" => {
                println!("{HELP}");
                Ok(())
            }
            "--version" | "-V" => {
                println!("mouse-battery {}", env!("CARGO_PKG_VERSION"));
                Ok(())
            }
            _ => Err(format!("Unknown option: {arg}. See mouse-battery --help.").into()),
        },
        [flag, side, command] if flag == "--i3bar-wrap" => bar::wrap_i3bar(side, command),
        _ => Err("Invalid arguments. See mouse-battery --help.".into()),
    };

    if let Err(error) = result {
        if error
            .downcast_ref::<io::Error>()
            .is_some_and(|error| error.kind() == io::ErrorKind::BrokenPipe)
        {
            return ExitCode::SUCCESS;
        }
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
