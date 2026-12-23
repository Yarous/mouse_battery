# Mouse Battery

Mouse Battery shows a wireless mouse's charge in the Linux desktop tray or a status bar. It waits five seconds between battery checks. The tray and compatible widgets show the model and whether the mouse is charging.

## Install on Linux

The GitHub release installer supports x86-64 and ARM64 on Linux, including glibc and musl distributions. It installs the executable in `${XDG_BIN_HOME:-$HOME/.local/bin}` and opens an interactive setup menu when run in a terminal.

```sh
curl -fsSL https://github.com/Yarous/mouse_battery/releases/latest/download/install.sh | sh
```

You can also download and review `install.sh` from [Releases](https://github.com/Yarous/mouse_battery/releases), then run `sh install.sh`. Pass `--version v0.4.2` to select a release. For an unattended install, pass `--no-panel --no-udev`, then run `mouse-battery --setup` during your desktop session.

**Debian and Ubuntu.** Download the `.deb` for your architecture from Releases, install it, and run setup as your desktop user. Reconnect a USB receiver or cable if you need direct USB readings.

```sh
sudo apt install ./mouse-battery_0.4.2_amd64.deb
mouse-battery --setup
```

**Source checkout.** With Rust 1.88 or newer, run `sh install.sh --build` from the repository root. This also works on other Linux architectures supported by Rust and the project's dependencies.

### Where to show the battery

| Panel | What setup does |
| --- | --- |
| KDE Plasma and other StatusNotifier trays | Adds a tray icon with the percentage in its tooltip and menu. The setup can start it and enable desktop autostart. |
| GNOME | Shows the percentage as text beside the icon through the [AppIndicator extension](https://github.com/ubuntu/gnome-shell-extension-appindicator). |
| Waybar and Polybar | Offers the detected config or a path you enter. Select the bar and its left, center or right section. |
| Swaybar and i3bar | Finds existing local `status_command` entries. Add the mouse on the left or right end of the status line while preserving existing blocks. |
| Eww and Quickshell | Creates a widget alongside the chosen panel file. Set its position in your layout or use a placement marker. |
| Ironbar | Provides a script module to paste into the start, center or end section. |
| Other panels | Use `--text`, `--json` or `--watch` to build a custom widget. |

Run `mouse-battery --setup` to set up another panel or change the selected section. Setup lists running panels first and looks for custom config paths passed to each process. It asks before writing and saves a backup next to each file it changes. Repeating the same setup leaves an unchanged config alone.

New Waybar and Polybar modules keep one process running. Setup preserves existing polling configurations and custom intervals. To switch an older Waybar module to streaming, use `exec mouse-battery --watch --waybar` as its command, set `return-type` to `json` and `restart-interval` to `5`, and remove `interval` and `signal`. For Polybar use `exec = exec mouse-battery --watch --text`, `tail = true` and `interval = 5`. Use the full executable path if the panel cannot find it on PATH.

If your panel inherits its layout, select the file that defines the module list. When setup encounters conflicting settings or cannot safely edit an expression, it shows a snippet for manual placement.

For **Eww**, add `;; mouse-battery: widget` on its own line inside the desired container. For **Quickshell**, add `// mouse-battery: widget` in the QML layout. Select that file in setup, and the installer replaces the marker with the corresponding widget. Alternatively add `(mouse-battery)` with `(include "./mouse-battery.yuck")` in Eww or `MouseBattery {}` in Quickshell after creating the component with setup.

### USB permissions

UPower, BlueZ and OpenRazer readings work using their existing services. To read a supported USB receiver directly, the install script can enable the device-specific udev rules with your permission. The Debian package includes those rules. Reconnect the receiver or cable after installing them.

If your distribution manages udev rules declaratively, use `mouse-battery --udev-rules` or the shipped [rules file](70-mouse-battery.rules) in its configuration. On NixOS, add the file through `services.udev.extraRules`. The rules use `uaccess` to grant access to the active user, which requires a compatible desktop seat manager.

### CLI

```sh
mouse-battery --once    # prints the percentage or reports a read error
mouse-battery --text    # one label for a status bar
mouse-battery --json    # one JSON status object
mouse-battery --watch   # a JSON object per line, refreshed every 5 seconds
mouse-battery --watch --waybar  # stream with markup escaped for Waybar
mouse-battery --watch --text    # stream one plain label per line
mouse-battery --waybar  # one JSON object with an escaped tooltip
mouse-battery --list-usb # supported USB IDs and model names
```

The JSON includes `available`, `percent`, `charging`, `model`, `text`, `tooltip`, and `class`. For an unavailable reading, `available` is false and the percentage, model and charging state are null. The status commands still succeed so that a sleeping mouse can recover on the next poll.

For a custom Swaybar or i3bar config, use `mouse-battery --i3bar` to supply the whole status line. To append a battery block to an existing command, set `status_command mouse-battery --i3bar-wrap right 'i3status'` and replace `i3status` with your original command. After the first update, the wrapper refreshes the battery even if that command stays quiet. Use the executable's full path if the compositor's PATH omits the install directory.

### Upgrade or remove

Rerun the installer to update the executable. Reload the panel if it runs a persistent `--watch` process. For a prior install managed by `mouse-battery.service`, restart that user service after an upgrade or disable it before moving to a bar widget. If you're upgrading from the original Razer Battery, disable its older `razer-battery.service` as well.

To remove the app, remove the Mouse Battery entry from your panel or restore the backup printed by setup. Stop any tray instance and remove `${XDG_CONFIG_HOME:-$HOME/.config}/autostart/io.github.Yarous.MouseBattery.desktop` if you enabled autostart. Remove the executable from your install directory, or use your package manager for a `.deb` install. If you installed the script's udev rules, remove `/etc/udev/rules.d/70-mouse-battery.rules`, reload udev and reconnect the receiver.

## Which mice work

If [UPower](https://upower.freedesktop.org/docs/Device.html) reports a mouse's battery percentage, the indicator can display it. It can also read connected Bluetooth mice through [BlueZ](https://github.com/bluez/bluez/blob/master/doc/org.bluez.Battery.rst) and supported Razer models through [OpenRazer](https://openrazer.github.io/).

One mouse appears in the panel. The indicator takes the first available level from UPower, BlueZ, OpenRazer or direct USB, in that order. It queries BlueZ only when the Bluetooth daemon is running. Each D-Bus connection attempt and battery request has a one-second timeout, so a stalled service can be skipped. A poll can take longer when it checks several devices or services.

In continuous modes the app reuses D-Bus connections and USB discovery results. It checks the HID device list on each USB poll and refreshes the inventory after a change or one minute. It opens devices for individual readings and checks the charge again even when the last value has not changed.

### Direct USB models

Look up your mouse by name and check its receiver or cable ID with `lsusb`. Models that share a receiver can have the same ID. The reading depends on the paired mouse. Some Logitech mice report voltage or a few charge levels, which Mouse Battery converts to an approximate percentage.

The Viper V3 Pro was tested on Ubuntu. The other entries come from upstream drivers and device reports.

| Mouse model or receiver | USB VID:PID |
| --- | --- |
| AJAZZ AJ159 PRO | `3151:402d` |
| AJAZZ AJ179 V2 | `3554:f514` |
| Arbiter Studio Akitsu | `373e:0009`, `373e:000a` |
| Arbiter Studio Akitsu 3950 | `373e:0038`, `373e:0039` |
| Arbiter Studio Akitsu Medium | `373e:0066`, `373e:0067` |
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
| ASUS ROG Harpe Ace Mini | `0b05:1ace`, `0b05:1b63` |
| ASUS ROG Harpe II Ace | `0b05:1ad0`, `0b05:1c69` |
| ASUS ROG Harpe II Extreme | `0b05:1ad0` |
| ASUS ROG Keris EVA Edition | `0b05:1a57`, `0b05:1a59` |
| ASUS ROG Keris II Ace | `0b05:1ace`, `0b05:1b16` |
| ASUS ROG Keris II Origin | `0b05:1c0c` |
| ASUS ROG Keris II Origin KJP | `0b05:1d4c` |
| ASUS ROG Keris Wireless | `0b05:195e`, `0b05:1960` |
| ASUS ROG Keris Wireless Aimpoint | `0b05:1a66`, `0b05:1a68` |
| ASUS ROG OMNI receiver | `0b05:1ace` |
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
| Cooler Master MM712 | `2516:0169`, `2516:01b7` |
| Cooler Master MM731 | `2516:0167`, `2516:01b7` |
| Corsair Dark Core RGB Pro SE | `1b1c:1b7f` |
| Corsair M65 RGB Ultra Wireless | `1b1c:1ba6`, `1b1c:1bb5` |
| Corsair M75 Wireless | `1b1c:1bdc` |
| Corsair Sabre V2 Pro MG | `1b1c:2b34` |
| Corsair Sabre v2 Pro Ultralight | `1b1c:2b2a` |
| Corsair Sabre v3 Pro Ultralight | `1b1c:2b42`, `1b1c:2b43` |
| Cougar Revenger Pro | `3554:f5dc`, `3554:f5de`, `3554:f5df` |
| DAREU A950 PRO | `260d:1115` |
| DAREU A950 Wing | `260d:1154`, `260d:1196` |
| DAREU AE6 V2 | `260d:1261` |
| DAREU CM610 MAX | `260d:1156` |
| Dark Project ME5 Pro | `3554:f5b9`, `3554:f5bc`, `3554:fb2d` |
| Dark Project Nexus | `3554:f53e` |
| Dark Project Novus SE | `3554:fb08`, `3554:fb09` |
| Darmoshark N5 | `1915:0723`, `1915:073c` |
| Delux M900 Pro | `1d57:fa65` |
| Endgame Gear OP1w 4K | `3367:1970` |
| Endgame Gear OP1w 4K v2 | `3367:1970` |
| Endgame Gear OP1we | `3367:1961` |
| Endgame Gear XM2w 4K | `3367:1970` |
| Endgame Gear XM2w 4K v2 | `3367:1970` |
| Endgame Gear XM2we | `3367:1961` |
| ENDORFY LIV Plus Wireless | `3299:00a7` |
| ENDORFY LIV Wireless | `3738:00b0` |
| Force One Phantom PRO | `3554:f5ca`, `3554:f5cc` |
| G-Wolves 8K receiver | `33e4:3850`, `33e4:3854` |
| G-Wolves Fenrir | `33e4:3508`, `33e4:3517`, `33e4:3591`, `33e4:3850` |
| G-Wolves Fenrir Asym | `33e4:3519`, `33e4:3854` |
| G-Wolves Fenrir Max | `33e4:3708`, `33e4:3717` |
| G-Wolves Fenrir Max Asym | `33e4:1619`, `33e4:3854` |
| G-Wolves Fenrir Pro | `33e4:3608`, `33e4:3617`, `33e4:3619`, `33e4:3854` |
| G-Wolves HSK Lite | `33e4:7203`, `33e4:7204` |
| G-Wolves HSK Plus | `33e4:5907`, `33e4:5908`, `33e4:5917` |
| G-Wolves HSK Plus ACE | `33e4:5903`, `33e4:5904` |
| G-Wolves HSK Pro | `33e4:5807`, `33e4:5808`, `33e4:5817` |
| G-Wolves HSK Pro 2.0 | `33e4:1719`, `33e4:3854`, `33e4:6808`, `33e4:6817` |
| G-Wolves HSK Pro ACE | `33e4:5803`, `33e4:5804` |
| G-Wolves HT-S2 | `33e4:7904`, `33e4:7913` |
| G-Wolves HT-S2 Pro | `33e4:7908`, `33e4:7917` |
| G-Wolves HTM Plus | `33e4:3808`, `33e4:3817` |
| G-Wolves HTR | `33e4:7704`, `33e4:7713` |
| G-Wolves HTR Pro | `33e4:7708`, `33e4:7717` |
| G-Wolves HTS Plus | `33e4:3854`, `33e4:5407`, `33e4:5408`, `33e4:5417`, `33e4:5418`, `33e4:5419` |
| G-Wolves HTS Plus ACE | `33e4:5403`, `33e4:5404` |
| G-Wolves HTS Plus Pro | `33e4:3854`, `33e4:5219` |
| G-Wolves HTS Ultra | `33e4:3850`, `33e4:5308`, `33e4:5317`, `33e4:5391` |
| G-Wolves HTX | `33e4:5707`, `33e4:5708`, `33e4:5717` |
| G-Wolves HTX ACE | `33e4:5703`, `33e4:5704` |
| G-Wolves HTX Mini | `33e4:2708`, `33e4:2717`, `33e4:2719`, `33e4:2791`, `33e4:3850`, `33e4:3854` |
| G-Wolves HTX Mini Asym | `33e4:2619`, `33e4:3854` |
| G-Wolves HTXU | `33e4:3854`, `33e4:5608`, `33e4:5617`, `33e4:5618`, `33e4:5619` |
| G-Wolves Lupine II | `33e4:3854`, `33e4:9929` |
| G-Wolves Lycan | `33e4:3854`, `33e4:4718`, `33e4:4719` |
| G-Wolves VUK | `33e4:3908`, `33e4:3917` |
| G-Wolves VUK Mini | `33e4:2119`, `33e4:3854` |
| G-Wolves WARG | `33e4:3854`, `33e4:4219` |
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
| Logitech G PRO 2 LIGHTSPEED | `046d:c09a` |
| Logitech G PRO Wireless | `046d:c088` |
| Logitech G PRO X SUPERLIGHT | `046d:c094` |
| Logitech G PRO X SUPERLIGHT 2 | `046d:c09b` |
| Logitech G PRO X SUPERLIGHT 2 DEX | `046d:c54d` |
| Logitech G PRO X3 SUPERSTRIKE | `046d:c0a9`, `046d:c54f` |
| Logitech G305 LIGHTSPEED | `046d:c53f` |
| Logitech G403 Wireless | `046d:c082` |
| Logitech G502 LIGHTSPEED | `046d:c08d`, `046d:c539` |
| Logitech G502 X LIGHTSPEED | `046d:c098`, `046d:c547` |
| Logitech G502 X PLUS | `046d:c095`, `046d:c547` |
| Logitech G604 LIGHTSPEED | `046d:c539` |
| Logitech G700 | `046d:c06b` |
| Logitech G700s | `046d:c07c` |
| Logitech G703 LIGHTSPEED | `046d:c087` |
| Logitech G703 LIGHTSPEED HERO | `046d:c090` |
| Logitech G900 Chaos Spectrum | `046d:c081` |
| Logitech G903 LIGHTSPEED | `046d:c086` |
| Logitech G903 LIGHTSPEED HERO | `046d:c091` |
| Logitech LIGHTSPEED receiver | `046d:c539`, `046d:c53a`, `046d:c53d`, `046d:c53f`, `046d:c541`, `046d:c545`, `046d:c547`, `046d:c54d`, `046d:c54f` |
| Logitech MX Anywhere 3 | `046d:c52b`, `046d:c532` |
| Logitech MX Anywhere 3 for Business | `046d:c548` |
| Logitech MX Anywhere 3S | `046d:c548` |
| Logitech MX Master 3S | `046d:c548` |
| Logitech MX Revolution | `046d:c525` |
| Logitech MX Vertical | `046d:c08a` |
| Logitech Nano receiver | `046d:c518`, `046d:c51a`, `046d:c51b`, `046d:c521`, `046d:c525`, `046d:c526`, `046d:c52e`, `046d:c52f`, `046d:c531`, `046d:c534`, `046d:c535`, `046d:c537` |
| Logitech Unifying receiver | `046d:c52b`, `046d:c532` |
| MCHOSE A5 Pro Max | `2023:f013`, `2023:f015`, `2023:f019` |
| MCHOSE A7 V2 Pro | `3837:100a`, `3837:4018` |
| MCHOSE A7 V2 Ultra | `3837:100b` |
| MCHOSE G7 | `a8a5:2255` |
| MCHOSE L7 Pro | `5253:1020` |
| MCHOSE M7 Ultra | `5253:0031`, `5253:1020` |
| MSI Clutch GM31 Lightweight Wireless | `0db0:0d3b`, `0db0:0d3c` |
| MSI Clutch GM41 Lightweight Wireless | `0db0:0d4b`, `0db0:0d4c` |
| MSI VERSA 300 ELITE WIRELESS | `0db0:9e22` |
| MSI VERSA PRO WIRELESS | `0db0:1fc6` |
| Ninjutso Sora V2 | `1915:ae11`, `1915:ae1c` |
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
| Razer Atheris | `1532:0062` |
| Razer Basilisk Mobile | `1532:00d3`, `1532:00d4` |
| Razer Basilisk Ultimate | `1532:0086`, `1532:0088` |
| Razer Basilisk V3 Pro | `1532:00aa`, `1532:00ab` |
| Razer Basilisk V3 Pro 35K | `1532:00cc`, `1532:00cd` |
| Razer Basilisk V3 Pro 35K Phantom Green Edition | `1532:00d6`, `1532:00d7` |
| Razer Basilisk V3 X HyperSpeed | `1532:00b9` |
| Razer Basilisk V4 HyperSpeed | `1532:00ea`, `1532:00eb` |
| Razer Basilisk V4 Pro | `1532:00e2`, `1532:00e3` |
| Razer Basilisk X HyperSpeed | `1532:0083` |
| Razer Cobra HyperSpeed | `1532:00da`, `1532:00db` |
| Razer Cobra Pro | `1532:00af`, `1532:00b0` |
| Razer DeathAdder V2 Pro | `1532:007c`, `1532:007d` |
| Razer DeathAdder V2 X HyperSpeed | `1532:009c` |
| Razer DeathAdder V3 HyperSpeed | `1532:00c4`, `1532:00c5` |
| Razer DeathAdder V3 Pro | `1532:00b6`, `1532:00b7`, `1532:00c2`, `1532:00c3` |
| Razer DeathAdder V4 Pro | `1532:00be`, `1532:00bf` |
| Razer HyperPolling Wireless Dongle | `1532:00b3` |
| Razer Lancehead | `1532:0059`, `1532:005a` |
| Razer Lancehead Wireless | `1532:006f`, `1532:0070` |
| Razer Mamba (2012) | `1532:0024`, `1532:0025` |
| Razer Mamba Chroma | `1532:0044`, `1532:0045` |
| Razer Mamba Wireless (2018) | `1532:0072`, `1532:0073` |
| Razer Naga Epic | `1532:001f` |
| Razer Naga Epic Chroma | `1532:003e`, `1532:003f` |
| Razer Naga Pro | `1532:008f`, `1532:0090` |
| Razer Naga V2 HyperSpeed | `1532:00b4` |
| Razer Naga V2 Pro | `1532:00a7`, `1532:00a8` |
| Razer Naga V3 Pro | `1532:00e7`, `1532:00e8` |
| Razer Orochi V2 | `1532:0094` |
| Razer Orochi V2 (2026) | `1532:00e0` |
| Razer Ouroboros | `1532:0032` |
| Razer Pro Click | `1532:0077`, `1532:0080` |
| Razer Pro Click Mini | `1532:009a` |
| Razer Pro Click V2 | `1532:00d0`, `1532:00d1` |
| Razer Pro Click V2 Vertical Edition | `1532:00c7`, `1532:00c8` |
| Razer Viper Mini Signature Edition | `1532:009e`, `1532:009f` |
| Razer Viper Ultimate | `1532:007a`, `1532:007b` |
| Razer Viper V2 Pro | `1532:00a5`, `1532:00a6` |
| Razer Viper V3 HyperSpeed | `1532:00b8` |
| Razer Viper V3 Pro | `1532:00c0`, `1532:00c1` |
| Razer Viper V3 Pro SE | `1532:00de`, `1532:00df` |
| Razer Viper V4 Pro | `1532:00e5`, `1532:00e6` |
| Red Square Kiro | `3554:fb5a` |
| Redragon M913 | `3554:f55d` |
| Redragon M916 Pro | `3554:f55d` |
| Royal Kludge MG6 Pro | `2e3c:00a5`, `2e3c:00a6`, `2e3c:00e5`, `2e3c:00e6` |
| Scyrox 8K receiver | `3554:f5f7` |
| Scyrox V8 | `3554:f5f6`, `3554:f5f7` |
| Sprime PM1 | `1915:ac11`, `1915:ac12`, `1915:ac13`, `1915:ac1c`, `1915:ad8c` |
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
| SteelSeries Rival 650 Wireless | `1038:1726`, `1038:172b` |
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
| ZOWIE EC1-CW | `04a5:8005`, `04a5:8006` |
| ZOWIE EC2-CW | `04a5:8005`, `04a5:8006` |
| ZOWIE EC3-CW | `04a5:8005`, `04a5:8006` |

## Protocol sources

The USB readers use battery commands documented by [OpenRazer](https://github.com/openrazer/openrazer/blob/master/driver/razermouse_driver.c), [Solaar](https://github.com/pwr-Solaar/Solaar/blob/master/lib/logitech_receiver/hidpp20.py), [Rivalcfg](https://github.com/flozz/rivalcfg/tree/master/rivalcfg/devices), [HaloBattery](https://github.com/HeyOkay/HaloBattery/blob/main/docs/protocols.md) and [BatteryHub](https://github.com/ferloom/Wireless-Device-Battery-Monitor). See also the reports for [Dark Project ME5 Pro](https://github.com/Nuitfanee/ClickSync/issues/13) and [IO Aurora](https://github.com/HeyOkay/HaloBattery/issues/493), the [Attack Shark R5 Ultra bridge](https://github.com/maxboeer/attackshark-battery-bridge), [mousebatt](https://github.com/ryanlewis/mousebatt) for VAXEE, and [vole](https://github.com/johanneszab/vole) and [xm2we-linux](https://github.com/okms/xm2we-linux) for Endgame Gear.

OpenRazer's reports for the [Basilisk V4 Pro](https://github.com/openrazer/openrazer/pull/2975), [Basilisk V4 HyperSpeed](https://github.com/openrazer/openrazer/pull/2959) and [Naga V3 Pro](https://github.com/openrazer/openrazer/pull/2945) give the USB interfaces for those models. The [G-Wolves web driver](https://mouse.xyz/Config/env-models.json) lists the cable and receiver IDs. The [Linux HID++ driver](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-logitech-hidpp.c) and [OpenLogi's receiver notes](https://github.com/AprilNEA/OpenLogi/issues/512) cover additional Logitech models.

## Development

Run the checks from the repository root on Linux with Rust 1.88 or newer.

The workspace patches `basic-udev` with a small [Linux sysfs adapter](crates/hidraw-udev/src/lib.rs) specific to the `hidapi` backend. It reads USB metadata on demand instead of scanning every attribute of every parent device. When updating `hidapi`, check which properties and attributes its Linux backend requests and confirm that `cargo tree -p hidapi` still selects the local adapter.

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
sh packaging/test-install.sh
```

The D-Bus integration tests simulate UPower, BlueZ, OpenRazer and a tray host on a private bus. They cover service priority, a slow Bluetooth daemon and the percentage visible to the tray host. Tests that need a private bus skip automatically if `dbus-daemon` is missing. A separate socket test checks the connection timeout.

The installer test uses a temporary directory and a local release archive. It checks that a failed upgrade leaves the previous executable in place. It leaves desktop settings and system udev rules untouched.

## License

Mouse Battery is licensed under the [GNU General Public License, version 3](LICENSE).
