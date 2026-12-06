# Mouse Battery

Mouse Battery shows a mouse's charge in the GNOME top bar. It checks for a new reading every 30 seconds. Click the indicator to see the model and charging status.

| Icon | Meaning |
| --- | --- |
| White battery with a lightning bolt | Charging. The fill shows the level in 10% steps. |
| Mouse | The battery level is available. Charging is off or unknown. |
| Missing battery | A reading is unavailable. The panel shows `—`. |

## Which mice work

If [UPower](https://upower.freedesktop.org/docs/Device.html) reports a mouse's battery percentage, the indicator can display it. It can also read connected Bluetooth mice through [BlueZ](https://github.com/bluez/bluez/blob/master/doc/org.bluez.Battery.rst) and supported Razer models through [OpenRazer](https://openrazer.github.io/).

One mouse appears in the panel. The indicator takes the first available level from UPower, BlueZ, OpenRazer or direct USB, in that order. Those system services discover their own devices. Their coverage depends on the installed driver and the way the mouse is connected.

### Direct USB models

Look up your mouse by name, then compare its receiver or cable ID with `lsusb`. A USB ID can appear in more than one row when models share hardware. Rows named for a receiver cover compatible paired mice. Logitech receivers need a paired mouse that reports a percentage through HID++ 2.0. The direct readers are based on device reports and upstream protocol work. Local hardware testing covers the Viper V3 Pro.

| Mouse model or receiver | USB VID:PID |
| --- | --- |
| AJAZZ AJ179 V2 | `3554:f514` |
| ARDOR GAMING Alpha | `3554:f539` |
| ARDOR GAMING Phantom Pro | `3554:f5c4` |
| ARDOR GAMING Phantom Pro V2 | `3554:f52d` |
| ASUS ROG Chakram | `0b05:18e3`, `0b05:18e5` |
| ASUS ROG Chakram X | `0b05:1a18`, `0b05:1a1a` |
| ASUS ROG Gladius III Aimpoint | `0b05:1a70`, `0b05:1a72` |
| ASUS ROG Gladius III EVA-02 | `0b05:1b0a`, `0b05:1b0c` |
| ASUS ROG Gladius III Wireless | `0b05:197d`, `0b05:197f` |
| ASUS ROG Harpe Ace Aim Lab Edition | `0b05:1a92`, `0b05:1a94` |
| ASUS ROG Harpe Ace Extreme | `0b05:1b67` |
| ASUS ROG Harpe Ace Mini | `0b05:1b63` |
| ASUS ROG Harpe II Ace | `0b05:1ad0`, `0b05:1c69` |
| ASUS ROG Harpe II Extreme | `0b05:1ad0` |
| ASUS ROG Keris EVA Edition | `0b05:1a57`, `0b05:1a59` |
| ASUS ROG Keris II Ace | `0b05:1b16` |
| ASUS ROG Keris II Origin | `0b05:1c0c` |
| ASUS ROG Keris II Origin KJP | `0b05:1d4c` |
| ASUS ROG Keris Wireless | `0b05:195e`, `0b05:1960` |
| ASUS ROG Keris Wireless Aimpoint | `0b05:1a66`, `0b05:1a68` |
| ASUS ROG Pugio II | `0b05:1906`, `0b05:1908` |
| ASUS ROG Spatha X | `0b05:1977`, `0b05:1979` |
| ASUS ROG Strix Impact II Wireless | `0b05:1947`, `0b05:1949` |
| ASUS TUF Gaming M4 Wireless | `0b05:19f4` |
| ASUS TUF Gaming Mini Miku Edition | `0b05:1c56`, `0b05:1c57` |
| ASUS TX Gaming Mouse | `0b05:1a8d` |
| ASUS TX Gaming Mouse Mini | `0b05:1af3`, `0b05:1af5` |
| ATK A9 Air+ | `373b:1279` |
| ATK A9 Max Ultra 2.0 | `373b:11fe` |
| ATK A9 SE | `373b:10c9` |
| ATK A9 Ultimate | `373b:11b6`, `373b:11d9` |
| ATK Dragonfly A9 NB Ultra | `373b:11f4` |
| ATK Dragonfly F1 | `3554:f503` |
| ATK Fire X 8K | `373b:101b` |
| ATK X1 Pro | `373b:101a` |
| ATK X1 Ultimate 2.0+ | `373b:1286` |
| Attack Shark M5 Ultra | `373e:0050`, `373e:0051` |
| Attack Shark R1 | `1d57:fa60` |
| Attack Shark R11 Ultra | `3554:fb43`, `3554:fb44` |
| Attack Shark R5 Ultra | `373e:0046`, `373e:0047` |
| Attack Shark R6 | `373e:0021`, `373e:0022` |
| Attack Shark R8 | `373e:003a`, `373e:003b` |
| Attack Shark X11 | `1d57:fa60` |
| Attack Shark X3 Max | `1d57:fa60` |
| Attack Shark X6 | `1d57:fa60` |
| AULA SC580 | `088d:062e`, `089d:062f` |
| AULA SC580SE | `248d:5b5e`, `248d:5b5f` |
| AULA SC590 Pro | `b6a4:4000`, `b6a4:4001` |
| AULA V9 Max+ | `320f:22a0`, `320f:22b7` |
| AULA V9 Pro+ | `320f:22ba` |
| AULA X9 | `320f:22ba` |
| AULA X9 Ultra | `320f:22a0` |
| CHERRY XTRFY (1K receiver) | `046a:0330` |
| Corsair Sabre V2 Pro MG | `1b1c:2b34` |
| Corsair Sabre v2 Pro Ultralight | `1b1c:2b2a` |
| Cougar Revenger Pro | `3554:f5dc`, `3554:f5de`, `3554:f5df` |
| DAREU A950 PRO | `260d:1115` |
| DAREU A950 Wing | `260d:1154`, `260d:1196` |
| DAREU AE6 V2 | `260d:1261` |
| DAREU CM610 MAX | `260d:1156` |
| Dark Project ME5 Pro | `3554:f5b9`, `3554:f5bc`, `3554:fb2d` |
| Dark Project Nexus | `3554:f53e` |
| Dark Project Novus SE | `3554:fb08`, `3554:fb09` |
| Endgame Gear OP1w 4K | `3367:1970` |
| Endgame Gear OP1w 4K v2 | `3367:1970` |
| Endgame Gear OP1we | `3367:1961` |
| Endgame Gear XM2w 4K | `3367:1970` |
| Endgame Gear XM2w 4K v2 | `3367:1970` |
| Endgame Gear XM2we | `3367:1961` |
| ENDORFY LIV Plus Wireless | `3299:00a7` |
| ENDORFY LIV Wireless | `3738:00b0` |
| Force One Phantom PRO | `3554:f5ca`, `3554:f5cc` |
| G-Wolves 8K mouse | `33e4:3854` |
| Glorious Model D Wireless | `258a:2023` |
| Glorious Model D- Wireless | `258a:2025` |
| Glorious Model O Wireless | `258a:2022` |
| Glorious Model O- Wireless | `258a:2024` |
| GravaStar Mercury X | `3554:f575` |
| GravaStar Mercury X Pro | `3554:f54b` |
| HATOR Pulsar 3 PRO | `379a:3904` |
| HATOR Pulsar 3 Ultra | `379a:3901` |
| HATOR Quasar 3 PRO | `379a:3328` |
| HATOR Quasar 3 Ultima | `379a:3319` |
| HATOR Quasar 3 Ultra | `379a:0cec` |
| Hitscan Hyperlight | `3770:0100`, `3770:0200`, `3770:0300` |
| HyperX Pulsefire Haste 2 Wireless | `03f0:0d97`, `03f0:0f98` |
| Inphic In9 Pro | `1d57:fa65` |
| IO Aurora | `3554:fb08`, `3554:fb09` |
| IO Aurora Pro | `3554:fb3f`, `3554:fb40` |
| Keychron G4 | `3434:d028` |
| Keychron Link-KM receiver | `3434:d026` |
| Keychron M5 | `3434:d028`, `3434:d048` |
| Keychron M6 8K | `3434:d026`, `3434:d028` |
| Keychron Nape Pro | `3434:d026` |
| Keychron Ultra-Link 8K receiver | `3434:d028` |
| Kreo Anzu | `3554:fb5c` |
| Kysona M600 | `3554:f57c`, `3554:f57d` |
| LAMZU Atlantis V2 | `3554:f50d`, `3554:f50f` |
| LAMZU Maya X | `373e:001c`, `373e:001e` |
| LAMZU Thorn | `3554:f50f`, `3554:f510` |
| Logitech Bolt receiver | `046d:c548` |
| Logitech G PRO X3 SUPERSTRIKE | `046d:c54f` |
| Logitech G502 X PLUS | `046d:c547` |
| Logitech LIGHTSPEED receiver | `046d:c539`, `046d:c53a`, `046d:c53d`, `046d:c53f`, `046d:c541`, `046d:c545`, `046d:c547`, `046d:c54d`, `046d:c54f` |
| Logitech Unifying receiver | `046d:c52b`, `046d:c532` |
| MCHOSE A5 Pro Max | `2023:f013`, `2023:f015`, `2023:f019` |
| MCHOSE A7 V2 Pro | `3837:100a`, `3837:4018` |
| MCHOSE A7 V2 Ultra | `3837:100b` |
| MCHOSE G7 | `a8a5:2255` |
| MCHOSE L7 Pro | `5253:1020` |
| MCHOSE M7 Ultra | `5253:0031`, `5253:1020` |
| Ninjutso Sora V3 | `093a:e010`, `093a:eb02` |
| Ninjutso Ten | `093a:e020`, `093a:eb01` |
| Ninjutso Ten Air | `093a:e020`, `093a:eb01` |
| NZXT Lift Elite Wireless | `1e71:2101`, `1e71:2129` |
| Pulsar 4K receiver | `3554:f509` |
| Pulsar 8K Dongle Gen.2 | `3710:5406` |
| Pulsar X2 CrazyLight Mini | `3710:3414`, `3710:5406` |
| Pulsar X2 V2 Mini | `3554:f507`, `3554:f508` |
| Pulsar X2N CrazyLight | `3710:3510`, `3710:5406` |
| Pwnage Symm 3 | `3662:2012` |
| Rapoo VT9 Pro | `24ae:185a` |
| Razer Viper V3 Pro | `1532:00c0`, `1532:00c1` |
| Red Square Kiro | `3554:fb5a` |
| Redragon M913 | `3554:f55d` |
| Redragon M916 Pro | `3554:f55d` |
| Scyrox 8K receiver | `3554:f5f7` |
| Scyrox V8 | `3554:f5f6`, `3554:f5f7` |
| SteelSeries Aerox 3 Wireless | `1038:1838`, `1038:183a` |
| SteelSeries Aerox 3 Wireless CS2 Dragon Lore Edition | `1038:1878` |
| SteelSeries Aerox 5 Wireless | `1038:1852`, `1038:1854` |
| SteelSeries Aerox 5 Wireless Destiny 2 Edition | `1038:185c`, `1038:185e` |
| SteelSeries Aerox 5 Wireless Diablo IV Edition | `1038:1860`, `1038:1862` |
| SteelSeries Aerox 9 Wireless | `1038:1858`, `1038:185a` |
| SteelSeries Aerox 9 Wireless World of Warcraft Edition | `1038:1874`, `1038:1876` |
| SteelSeries Prime Mini Wireless | `1038:1848`, `1038:184a` |
| SteelSeries Prime Wireless | `1038:1840`, `1038:1842` |
| SteelSeries Rival 3 Wireless | `1038:1830` |
| SteelSeries Rival 3 Wireless Gen 2 | `1038:1872` |
| Teevolution Terra Pro | `3554:f520`, `3554:f523` |
| VAXEE wireless receivers | `3057:1001`, `3057:1002`, `3057:2001`, `3057:2002` |
| VAXEE ZYGEN NP-01S V2 Wireless | `3057:1011` |
| VGN Dragonfly 3 MasterGT | `391d:1a1a` |
| VGN Dragonfly 3 Mini SE+ | `391d:1039` |
| VGN Dragonfly 4K | `3554:f505`, `3554:f506` |
| VGN Dragonfly F1 | `3554:f503` |
| VGN Dragonfly F1 SE | `3554:fb50` |
| VGN Dragonfly F1 V2 SE+ | `391d:1a32` |
| VGN Dragonfly F2 MasterGT | `391d:102d` |
| VGN Dragonfly F2 Turbo | `391d:1a30` |
| VGN Dragonfly F2 Turbo+ | `391d:1a31` |
| VGN Dragonfly Y2 V2 MasterGT | `391d:1a2f` |
| VGN F2 Master | `3554:fb56` |
| VGN UFO Pro | `3554:fb4a` |
| VGN UFO Ultra | `3554:fb4b` |
| VGN Y2 Master | `3554:fb52` |
| VGN Y2 Pro Max | `3554:fb54` |
| VXE MAD R | `373b:103f`, `373b:1040`, `373b:104d` |
| VXE R1 Pro | `3554:f58a` |
| VXE R1 Pro Max | `3554:f58a`, `3554:f58c`, `373b:1273` |
| VXE R1 SE | `373b:10c9` |
| VXE R1 SE+ | `3554:f58e`, `3554:f58f`, `373b:1085` |
| WLmouse Beast X | `36a7:a887` |
| WLmouse Beast X Max | `36a7:a880`, `36a7:a881` |
| WLmouse Beast X Mini Pro | `36a7:a868` |
| Zaopin Z2 4K | `3554:f526`, `3554:f527` |

## Install on Ubuntu

You'll need Rust 1.85 or newer and the [AppIndicator extension](https://github.com/ubuntu/gnome-shell-extension-appindicator). The standard Ubuntu GNOME session includes the extension.

```sh
sudo apt install build-essential pkg-config libgtk-3-dev libayatana-appindicator3-1
cargo build --release --locked
```

### USB permissions

Install the udev rules if Mouse Battery needs to read the receiver or cable directly. You can skip this step if UPower, BlueZ or OpenRazer already reports the charge. To check direct USB support, compare the receiver or cable ID from `lsusb` with the first column from `target/release/mouse-battery --list-usb`.

```sh
sudo install -m 644 70-mouse-battery.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
```

Unplug and reconnect the receiver or cable after reloading. The rules give the active desktop user access to the listed USB interfaces. Reinstall the file if an update adds your USB ID. If you installed `70-razer-viper-battery.rules` before, you can remove it from `/etc/udev/rules.d/` when you install the new file.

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

The USB readers use battery commands documented by [OpenRazer](https://github.com/openrazer/openrazer/blob/master/driver/razerchromacommon.c), [Solaar](https://github.com/pwr-Solaar/Solaar/blob/master/lib/logitech_receiver/hidpp20.py), [Rivalcfg](https://github.com/flozz/rivalcfg/tree/master/rivalcfg/devices), [HaloBattery](https://github.com/HeyOkay/HaloBattery/blob/main/docs/protocols.md) and [BatteryHub](https://github.com/ferloom/Wireless-Device-Battery-Monitor). See also the reports for [Dark Project ME5 Pro](https://github.com/Nuitfanee/ClickSync/issues/13) and [IO Aurora](https://github.com/HeyOkay/HaloBattery/issues/493), the [Attack Shark R5 Ultra bridge](https://github.com/maxboeer/attackshark-battery-bridge), [mousebatt](https://github.com/ryanlewis/mousebatt) for VAXEE, and [vole](https://github.com/johanneszab/vole) and [xm2we-linux](https://github.com/okms/xm2we-linux) for Endgame Gear.

## License

Mouse Battery is licensed under the [GNU General Public License, version 3](LICENSE).
