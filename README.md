# Razer Battery

See your Razer mouse's battery percentage in the GNOME top bar. The reading updates every 30 seconds. Click the indicator for the mouse model and charging status.

| Icon | Meaning |
| --- | --- |
| White battery with a lightning bolt | The mouse is charging. The fill shows the approximate charge in 10% steps. |
| Mouse | A reading is available. Charging is off or unknown. |
| Missing battery | The panel shows `—` when it can't read the charge. |

## Supported mice

Any Razer mouse that reports a battery percentage through [OpenRazer](https://openrazer.github.io/) can use the indicator. [UPower](https://upower.freedesktop.org/docs/Device.html) also works when it identifies the device as a Razer mouse and reports a percentage. That includes some Bluetooth connections. The Viper V3 Pro has a direct USB option.

The panel shows one mouse at a time. It uses the first reading it finds, checking OpenRazer before UPower and trying direct USB last. Mice without batteries and mice that report only levels such as "low" and "high" have no percentage to show.

## Install on Ubuntu

You'll need Rust 1.85 or newer, GTK 3, and the [AppIndicator extension](https://github.com/ubuntu/gnome-shell-extension-appindicator). The standard Ubuntu GNOME session includes the extension.

```sh
sudo apt install build-essential pkg-config libgtk-3-dev libayatana-appindicator3-1
```

If UPower already shows a percentage for your mouse, you can go straight to the build. For other models, check the [OpenRazer installation instructions](https://openrazer.github.io/#download). For a Viper V3 Pro, see [the USB setup below](#viper-v3-pro-over-usb).

Run these commands from the repository directory. They also update a previous installation and restart its service.

```sh
cargo build --release --locked
install -Dm755 target/release/razer-battery "$HOME/.local/bin/razer-battery"
install -Dm644 razer-battery.service "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/razer-battery.service"
systemctl --user daemon-reload
systemctl --user enable razer-battery.service
systemctl --user restart razer-battery.service
```

### Viper V3 Pro over USB

The udev rule gives the active desktop user access to the Viper V3 Pro's USB interface 0. It covers the receiver (`1532:00c1`) and cable (`1532:00c0`) and works without OpenRazer.

```sh
sudo install -m 644 70-razer-viper-battery.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
```

Unplug and reconnect the receiver or cable to apply the rule.

## Check the reading

`--once` prints the current percentage in the terminal. If it returns an error, wake the mouse and try again. Check whether OpenRazer or UPower sees the mouse. For direct USB on the Viper V3 Pro, reconnect the receiver or cable after installing the rule.

```sh
~/.local/bin/razer-battery --once
journalctl --user -u razer-battery.service -n 20
```

## Uninstall

```sh
systemctl --user disable --now razer-battery.service
rm "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/razer-battery.service" "$HOME/.local/bin/razer-battery"
systemctl --user daemon-reload
```

If you installed the optional udev rule, remove it and reconnect the receiver or cable.

```sh
sudo rm /etc/udev/rules.d/70-razer-viper-battery.rules
sudo udevadm control --reload-rules
```

The USB requests use the battery commands documented in the [OpenRazer driver](https://github.com/openrazer/openrazer/blob/master/driver/razerchromacommon.c).

## License

Razer Battery is licensed under the [GNU General Public License, version 3](LICENSE).
