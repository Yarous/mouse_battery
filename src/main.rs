#![forbid(unsafe_code)]

mod bar;
mod battery;
mod bus;
mod setup;
mod tray;

use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);

const HELP: &str = "Mouse Battery for Linux

Usage: mouse-battery [OPTION]
  --tray                  Show a StatusNotifier tray item (default)
  --once                  Print the percentage, or return an error
  --text                  Print a bar label
  --json                  Print one JSON status object
  --watch                 Stream JSON status for custom widgets
  --watch --waybar        Stream Waybar custom-module JSON
  --watch --text          Stream a label for text panels
  --waybar                Print Waybar custom-module JSON
  --i3bar                 Stream standalone i3bar/swaybar status
  --i3bar-wrap SIDE CMD   Add a block to an existing status command (left/right)
  --setup                 Set up or change your panel integration
  --list-usb              List direct USB device IDs
  --udev-rules            Print Linux USB access rules
  --version, -V           Print the version
  --help, -h              Show this help";

fn run() -> Result<()> {
    let args = env::args_os()
        .skip(1)
        .map(|arg| {
            arg.into_string()
                .map_err(|_| "Arguments must be valid UTF-8.")
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    match args.as_slice() {
        [] => tray::run(),
        [arg] => match arg.as_str() {
            "--tray" => tray::run(),
            "--once" => {
                writeln!(
                    io::stdout(),
                    "{}%",
                    battery::Reader::default().read()?.percent
                )?;
                Ok(())
            }
            "--text" => bar::once(bar::Format::Text),
            "--json" => bar::once(bar::Format::Json),
            "--waybar" => bar::once(bar::Format::Waybar),
            "--watch" => bar::watch(bar::Format::Json),
            "--i3bar" => bar::watch(bar::Format::I3),
            "--setup" => setup::run(),
            "--udev-rules" => {
                write!(io::stdout(), "{}", battery::udev_rules())?;
                Ok(())
            }
            "--list-usb" => {
                let mut out = io::stdout().lock();
                for (vendor, product, name) in battery::usb_devices() {
                    writeln!(out, "{vendor:04x}:{product:04x}\t{name}")?;
                }
                Ok(())
            }
            "--help" | "-h" => {
                writeln!(io::stdout(), "{HELP}")?;
                Ok(())
            }
            "--version" | "-V" => {
                writeln!(io::stdout(), "mouse-battery {}", env!("CARGO_PKG_VERSION"))?;
                Ok(())
            }
            _ => Err(format!("Unknown option: {arg}. See mouse-battery --help.").into()),
        },
        [flag, format] if flag == "--watch" => match format.as_str() {
            "--waybar" => bar::watch(bar::Format::Waybar),
            "--text" => bar::watch(bar::Format::Text),
            _ => Err("Use --watch alone or with --waybar or --text.".into()),
        },
        [flag, side, command] if flag == "--i3bar-wrap" => bar::wrap_i3bar(side, command),
        _ => Err("Invalid arguments. See mouse-battery --help.".into()),
    }
}

fn main() -> ExitCode {
    if let Err(error) = run() {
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
