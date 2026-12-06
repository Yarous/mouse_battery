# Mouse Battery

Mouse Battery shows a mouse's charge in the GNOME top bar. It checks for a new reading every 30 seconds. Click the indicator to see the model and charging status.

| Icon | Meaning |
| --- | --- |
| White battery with a lightning bolt | Charging. The fill shows the level in 10% steps. |
| Mouse | The battery level is available. Charging is off or unknown. |
| Missing battery | A reading is unavailable. The panel shows `—`. |

## Which mice work

If [UPower](https://upower.freedesktop.org/docs/Device.html) reports a mouse's battery percentage, the indicator can display it. It can also read connected Bluetooth mice through [BlueZ](https://github.com/bluez/bluez/blob/master/doc/org.bluez.Battery.rst) and supported Razer models through [OpenRazer](https://openrazer.github.io/).

Some receivers send battery data over a vendor HID interface. These families have a built-in USB reader. Check `--list-usb` for the receiver and cable IDs, since revisions of the same model can use different hardware.

| Models and families | USB reader |
| --- | --- |
| Logitech Bolt, Unifying and listed LIGHTSPEED receivers | HID++ 2.0 percentage reports from paired mice |
| SteelSeries Aerox 3, 5 and 9 Wireless, Prime and Prime Mini Wireless, Rival 3 Wireless and Gen 2 | SteelSeries battery reports |
| ATK A9 and X1 variants, VXE R1 variants, VGN Dragonfly 4K, Pulsar X2 and CrazyLight variants | CompX battery reports |
| MCHOSE A5 Pro Max, A7 V2, G7 and M7/L7 variants | MCHOSE feature or input reports |
| Attack Shark R5 Ultra, R6, R8, M5 Ultra, R11 Ultra, R1, X6, X11 and X3 Max | Feature, CompX or receiver status reports |
| Razer Viper V3 Pro, LAMZU Maya X and Atlantis or Thorn variants, WLmouse Beast X variants, and listed VAXEE, Rapoo and other receivers | Model-specific battery reports |

One mouse appears in the panel. The indicator takes the first available percentage from UPower, BlueZ, OpenRazer or direct USB, in that order. A model needs to report a numeric battery level. Some models report only a low-battery warning, and some have no accessible battery data on Linux.

## Install on Ubuntu

You'll need Rust 1.85 or newer and the [AppIndicator extension](https://github.com/ubuntu/gnome-shell-extension-appindicator). The standard Ubuntu GNOME session includes the extension.

```sh
sudo apt install build-essential pkg-config libgtk-3-dev libayatana-appindicator3-1
cargo build --release --locked
```

### Enable direct USB reads

This step is optional if the mouse already reports its percentage through UPower, BlueZ or OpenRazer. Run `lsusb` and compare the receiver or cable ID with the first column of the USB list.

```sh
target/release/mouse-battery --list-usb
target/release/mouse-battery --udev-rules | sudo tee /etc/udev/rules.d/70-mouse-battery.rules >/dev/null
sudo udevadm control --reload-rules
```

Unplug and reconnect the receiver or cable after installing the rule. The rule gives the active desktop user access to the listed USB interfaces. The Viper V3 Pro rule from earlier releases is still enough for that mouse.

### Start the indicator

If you're upgrading from Razer Battery, disable `razer-battery.service` with `systemctl --user disable --now razer-battery.service` before starting the new service.

```sh
install -Dm755 target/release/mouse-battery "$HOME/.local/bin/mouse-battery"
install -Dm644 mouse-battery.service "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/mouse-battery.service"
systemctl --user daemon-reload
systemctl --user enable mouse-battery.service
systemctl --user restart mouse-battery.service
```

## Check the reading

`--once` prints the current percentage in the terminal. Wake the mouse if its receiver stopped reporting while idle. If the USB ID is listed but the terminal reports a permission error, check that you installed the udev rule and reconnected the receiver.

```sh
~/.local/bin/mouse-battery --once
journalctl --user -u mouse-battery.service -n 20
```

## Uninstall

```sh
systemctl --user disable --now mouse-battery.service
rm "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/mouse-battery.service" "$HOME/.local/bin/mouse-battery"
systemctl --user daemon-reload
```

If you installed the USB rule, remove it and reconnect your receiver or cable.

```sh
sudo rm /etc/udev/rules.d/70-mouse-battery.rules
sudo udevadm control --reload-rules
```

## Protocol sources

The USB readers follow the battery commands documented by [OpenRazer](https://github.com/openrazer/openrazer/blob/master/driver/razerchromacommon.c), [Solaar](https://github.com/pwr-Solaar/Solaar/blob/master/lib/logitech_receiver/hidpp20.py), [Rivalcfg](https://github.com/flozz/rivalcfg/tree/master/rivalcfg/devices), [HaloBattery](https://github.com/HeyOkay/HaloBattery/blob/main/docs/protocols.md) and the [Attack Shark R5 Ultra Linux bridge](https://github.com/maxboeer/attackshark-battery-bridge). For the CompX and VAXEE device lists, see [BatteryHub](https://github.com/ferloom/Wireless-Device-Battery-Monitor) and [mousebatt](https://github.com/ryanlewis/mousebatt).

## License

Mouse Battery is licensed under the [GNU General Public License, version 3](LICENSE).
