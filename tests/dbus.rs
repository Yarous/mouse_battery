use std::{
    io::{self, BufRead, BufReader},
    os::unix::net::UnixListener,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use zbus::{blocking::connection::Builder, fdo::ObjectManager, zvariant::ObjectPath};

const BLUEZ_MOUSE: &str = "/org/bluez/hci0/dev_00_11_22_33_44_55";
const UPOWER_MOUSE: &str = "/org/freedesktop/UPower/devices/mouse_test";
const RAZER_MOUSE: &str = "/org/razer/device/TEST";
const BINARY: &str = env!("CARGO_BIN_EXE_mouse-battery");

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct BluetoothMouse;

#[zbus::interface(name = "org.bluez.Device1")]
impl BluetoothMouse {
    #[zbus(property)]
    fn connected(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn appearance(&self) -> u16 {
        0x03c2
    }

    #[zbus(property)]
    fn alias(&self) -> &str {
        "Test Bluetooth mouse"
    }
}

struct BluetoothBattery(Arc<AtomicBool>);

#[zbus::interface(name = "org.bluez.Battery1")]
impl BluetoothBattery {
    #[zbus(property)]
    async fn percentage(&self) -> u8 {
        if self.0.load(Ordering::Relaxed) {
            async_io::Timer::after(Duration::from_secs(3)).await;
        }
        73
    }
}

struct RazerDevices;

#[zbus::interface(name = "razer.devices")]
impl RazerDevices {
    #[zbus(name = "getDevices")]
    fn devices(&self) -> Vec<&str> {
        vec!["MISSING", "TEST"]
    }
}

struct RazerMouse;

#[zbus::interface(name = "razer.device.misc")]
impl RazerMouse {
    #[zbus(name = "getDeviceType")]
    fn device_type(&self) -> &str {
        "mouse"
    }

    #[zbus(name = "getDeviceName")]
    fn device_name(&self) -> &str {
        "Test Razer mouse"
    }
}

struct RazerBattery;

#[zbus::interface(name = "razer.device.power")]
impl RazerBattery {
    #[zbus(name = "getBattery")]
    fn battery(&self) -> f64 {
        82.3
    }

    #[zbus(name = "isCharging")]
    fn charging(&self) -> bool {
        false
    }
}

struct UPower(&'static [&'static str]);

#[zbus::interface(name = "org.freedesktop.UPower")]
impl UPower {
    fn enumerate_devices(&self) -> Vec<ObjectPath<'static>> {
        self.0
            .iter()
            .map(|&path| ObjectPath::try_from(path).unwrap())
            .collect()
    }
}

struct LaptopBattery(Arc<AtomicBool>);

#[zbus::interface(name = "org.freedesktop.UPower.Device")]
impl LaptopBattery {
    #[zbus(property, name = "Type")]
    fn device_type(&self) -> u32 {
        2
    }

    #[zbus(property)]
    fn percentage(&self) -> f64 {
        self.0.store(true, Ordering::Relaxed);
        98.0
    }
}

struct PowerMouse {
    model: &'static str,
    state: u32,
    time_to_full: i64,
    time_to_empty: i64,
}

const TEST_MOUSE: PowerMouse = PowerMouse {
    model: "Test UPower <mouse>",
    state: 1,
    time_to_full: 0,
    time_to_empty: 0,
};

#[zbus::interface(name = "org.freedesktop.UPower.Device")]
impl PowerMouse {
    #[zbus(property)]
    fn model(&self) -> &str {
        self.model
    }

    #[zbus(property, name = "Type")]
    fn device_type(&self) -> u32 {
        5
    }

    #[zbus(property)]
    fn percentage(&self) -> f64 {
        49.8
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        self.state
    }

    #[zbus(property)]
    fn time_to_full(&self) -> i64 {
        self.time_to_full
    }

    #[zbus(property)]
    fn time_to_empty(&self) -> i64 {
        self.time_to_empty
    }
}

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn times_out_when_the_bus_accepts_but_never_authenticates() -> io::Result<()> {
    let dir = tempfile::tempdir_in("/tmp")?;
    let path = dir.path().join("bus");
    let _listener = UnixListener::bind(&path)?;
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let result = Command::new(BINARY)
            .arg("--tray")
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                format!("unix:path={}", path.display()),
            )
            .output();
        let _ = send.send(result);
    });
    let output = receive
        .recv_timeout(Duration::from_secs(5))
        .expect("D-Bus handshake hung")?;
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("timed out"));
    Ok(())
}

fn with_bus(check: impl FnOnce(&str, &mut Command) -> TestResult) -> TestResult {
    let dir = tempfile::tempdir_in("/tmp")?;
    let mut daemon = match Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .arg(format!("--address=unix:dir={}", dir.path().display()))
        .stdout(Stdio::piped())
        .spawn()
    {
        Ok(child) => Daemon(child),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            eprintln!("Skipping private D-Bus test because dbus-daemon is unavailable");
            return Ok(());
        }
        Err(e) => return Err(e.into()),
    };
    let mut address = String::new();
    BufReader::new(daemon.0.stdout.take().unwrap()).read_line(&mut address)?;
    let address = address.trim();
    assert!(address.starts_with("unix:"));

    let mut command = Command::new(BINARY);
    command
        .env("DBUS_SYSTEM_BUS_ADDRESS", address)
        .env("DBUS_SESSION_BUS_ADDRESS", address)
        .env("XDG_RUNTIME_DIR", dir.path());
    check(address, &mut command)
}

#[test]
fn upower_skips_unrelated_properties_and_checks_the_actual_type() -> TestResult {
    const BATTERY: &str = "/org/freedesktop/UPower/devices/battery_BAT0";
    const RECLASSIFIED: &str = "/org/freedesktop/UPower/devices/battery_hidpp";

    with_bus(|address, command| {
        let queried = Arc::new(AtomicBool::new(false));
        let _upower = Builder::address(address)?
            .name("org.freedesktop.UPower")?
            .serve_at(
                "/org/freedesktop/UPower",
                UPower(&[UPOWER_MOUSE, RECLASSIFIED, BATTERY]),
            )?
            .serve_at(BATTERY, LaptopBattery(queried.clone()))?
            .serve_at(RECLASSIFIED, TEST_MOUSE)?
            .build()?;
        let output = command.arg("--json").output()?;
        assert!(output.status.success(), "{output:?}");
        let reading: serde_json::Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(reading["model"], "Test UPower <mouse>");
        assert!(!queried.load(Ordering::Relaxed));
        Ok(())
    })
}

fn check_upower_status(mouse: PowerMouse, text: &str, tooltip: &str) -> TestResult {
    with_bus(|address, command| {
        let _upower = Builder::address(address)?
            .name("org.freedesktop.UPower")?
            .serve_at("/org/freedesktop/UPower", UPower(&[UPOWER_MOUSE]))?
            .serve_at(UPOWER_MOUSE, mouse)?
            .build()?;
        let output = command.arg("--json").output()?;
        assert!(output.status.success(), "{output:?}");
        let reading: serde_json::Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(reading["text"], text);
        assert_eq!(reading["tooltip"], tooltip);
        Ok(())
    })
}

#[test]
fn charging_viper_shows_initial_time_estimate_only_in_tooltip() -> TestResult {
    check_upower_status(
        PowerMouse {
            model: "Razer Viper V3 Pro",
            ..TEST_MOUSE
        },
        "Mouse 50% ⚡",
        "Razer Viper V3 Pro (50%, charging, ~2 h to full on a 4 h cycle)",
    )
}

#[test]
fn charging_mouse_shows_upower_time_to_full_in_minutes() -> TestResult {
    check_upower_status(
        PowerMouse {
            time_to_full: 2700,
            ..TEST_MOUSE
        },
        "Mouse 50% ⚡",
        "Test UPower <mouse> (50%, charging, ~45 min to full)",
    )
}

#[test]
fn discharging_mouse_shows_upower_time_to_empty_in_tooltip() -> TestResult {
    check_upower_status(
        PowerMouse {
            state: 2,
            time_to_empty: 4500,
            ..TEST_MOUSE
        },
        "Mouse 50%",
        "Test UPower <mouse> (50%, not charging, ~1 h 15 min left)",
    )
}

#[test]
fn prefers_upower_then_bluez_then_openrazer() -> TestResult {
    with_bus(|address, command| {
        let slow = Arc::new(AtomicBool::new(false));
        let _bluez = Builder::address(address)?
            .name("org.bluez")?
            .serve_at(BLUEZ_MOUSE, BluetoothMouse)?
            .serve_at(BLUEZ_MOUSE, BluetoothBattery(slow.clone()))?
            .serve_at("/", ObjectManager)?
            .build()?;
        let upower = Builder::address(address)?
            .name("org.freedesktop.UPower")?
            .serve_at("/org/freedesktop/UPower", UPower(&[UPOWER_MOUSE]))?
            .build()?;
        let _razer = Builder::address(address)?
            .name("org.razer")?
            .serve_at("/org/razer", RazerDevices)?
            .serve_at(RAZER_MOUSE, RazerMouse)?
            .serve_at(RAZER_MOUSE, RazerBattery)?
            .build()?;
        command.arg("--json");
        let mut read = || {
            let output = command.output().unwrap();
            assert!(output.status.success(), "{output:?}");
            serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
        };

        // A device may disappear between UPower's EnumerateDevices and GetAll.
        let bluetooth = read();
        assert_eq!(bluetooth["model"], "Test Bluetooth mouse");
        assert_eq!(bluetooth["percent"], 73);
        assert!(bluetooth["charging"].is_null());

        upower.object_server().at(UPOWER_MOUSE, TEST_MOUSE)?;
        let power = read();
        assert_eq!(power["model"], "Test UPower <mouse>");
        assert_eq!(power["percent"], 50);
        assert_eq!(power["charging"], true);

        // GetManagedObjects would still return a valid mouse, but too late.
        upower
            .object_server()
            .remove::<PowerMouse, _>(UPOWER_MOUSE)?;
        slow.store(true, Ordering::Relaxed);
        let razer = read();
        assert_eq!(razer["model"], "Test Razer mouse");
        assert_eq!(razer["percent"], 82);
        assert_eq!(razer["charging"], false);
        Ok(())
    })
}

struct Watcher(mpsc::Sender<String>);

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    fn register_status_notifier_item(&self, service: &str) {
        let _ = self.0.send(service.to_owned());
    }
}

#[test]
fn tray_registers_and_displays_the_battery_on_a_private_bus() -> TestResult {
    with_bus(|address, command| {
        let (send, receive) = mpsc::channel();
        let host = Builder::address(address)?
            .method_timeout(Duration::from_secs(3))
            .name("org.freedesktop.UPower")?
            .serve_at("/org/freedesktop/UPower", UPower(&[UPOWER_MOUSE]))?
            .serve_at(
                UPOWER_MOUSE,
                PowerMouse {
                    state: 2,
                    time_to_empty: 4500,
                    ..TEST_MOUSE
                },
            )?
            .name("org.kde.StatusNotifierWatcher")?
            .serve_at("/StatusNotifierWatcher", Watcher(send))?
            .build()?;
        let _tray = Daemon(command.arg("--tray").spawn()?);
        let service = receive.recv_timeout(Duration::from_secs(5))?;
        let item = zbus::blocking::Proxy::new(
            &host,
            service.as_str(),
            "/StatusNotifierItem",
            "org.kde.StatusNotifierItem",
        )?;
        let label: String = item.get_property("XAyatanaLabel")?;
        assert_eq!(label, "50%");
        type ToolTip = (String, Vec<(i32, i32, Vec<u8>)>, String, String);
        let tooltip: ToolTip = item.get_property("ToolTip")?;
        assert_eq!(
            tooltip.3,
            "Test UPower &lt;mouse&gt; (50%, not charging, ~1 h 15 min left)"
        );
        Ok(())
    })
}

fn stream_lines(command: &mut Command) -> io::Result<(Daemon, mpsc::Receiver<String>)> {
    let mut child = Daemon(command.stdout(Stdio::piped()).spawn()?);
    let stdout = child.0.stdout.take().unwrap();
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    Ok((child, receive))
}

#[test]
fn streaming_time_updates_even_when_the_percentage_stays_constant() -> TestResult {
    with_bus(|address, command| {
        let host = Builder::address(address)?
            .name("org.freedesktop.UPower")?
            .serve_at("/org/freedesktop/UPower", UPower(&[UPOWER_MOUSE]))?
            .serve_at(
                UPOWER_MOUSE,
                PowerMouse {
                    state: 2,
                    time_to_empty: 4500,
                    ..TEST_MOUSE
                },
            )?
            .build()?;
        let (_watch, output) = stream_lines(command.args(["--watch", "--waybar"]))?;
        let mouse = host
            .object_server()
            .interface::<_, PowerMouse>(UPOWER_MOUSE)?;
        for time in ["1 h 15 min", "1 h"] {
            let line = output.recv_timeout(Duration::from_secs(10))?;
            let status: serde_json::Value = serde_json::from_str(&line)?;
            assert_eq!(status["text"], "Mouse 50%");
            assert_eq!(status["class"], "normal");
            assert_eq!(
                status["tooltip"],
                format!("Test UPower &lt;mouse&gt; (50%, not charging, ~{time} left)")
            );
            assert!(status.get("device_id").is_none());
            mouse.get_mut().time_to_empty = 3600;
        }
        Ok(())
    })
}

#[test]
fn streaming_panels_follow_device_changes_on_the_same_connection() -> TestResult {
    with_bus(|address, command| {
        let upower = Builder::address(address)?
            .name("org.freedesktop.UPower")?
            .serve_at("/org/freedesktop/UPower", UPower(&[UPOWER_MOUSE]))?
            .serve_at(UPOWER_MOUSE, TEST_MOUSE)?
            .build()?;
        let _bluez = Builder::address(address)?
            .name("org.bluez")?
            .serve_at(BLUEZ_MOUSE, BluetoothMouse)?
            .serve_at(BLUEZ_MOUSE, BluetoothBattery(Arc::default()))?
            .serve_at("/", ObjectManager)?
            .build()?;
        let (_watch, output) = stream_lines(command.args(["--watch", "--waybar"]))?;
        let read = || {
            let line = output.recv_timeout(Duration::from_secs(10)).unwrap();
            serde_json::from_str::<serde_json::Value>(&line).unwrap()
        };
        let first = read();
        assert_eq!(first["text"], "Mouse 50% ⚡");
        assert_eq!(
            first["tooltip"],
            "Test UPower &lt;mouse&gt; (50%, charging)"
        );

        let daemon = zbus::blocking::fdo::DBusProxy::new(&upower)?;
        let names = daemon.list_names()?;
        upower
            .object_server()
            .remove::<PowerMouse, _>(UPOWER_MOUSE)?;
        let second = read();
        assert_eq!(second["model"], "Test Bluetooth mouse");
        assert_eq!(second["percent"], 73);
        let current = daemon.list_names()?;
        assert_eq!(current.len(), names.len());
        assert!(names.iter().all(|name| current.contains(name)));
        Ok(())
    })
}

#[test]
fn text_stream_writes_immediately_and_stops_when_the_panel_disconnects() -> TestResult {
    with_bus(|address, command| {
        let _upower = Builder::address(address)?
            .name("org.freedesktop.UPower")?
            .serve_at("/org/freedesktop/UPower", UPower(&[UPOWER_MOUSE]))?
            .serve_at(UPOWER_MOUSE, TEST_MOUSE)?
            .build()?;
        let mut watch = Daemon(
            command
                .args(["--watch", "--text"])
                .stdout(Stdio::piped())
                .spawn()?,
        );
        let stdout = watch.0.stdout.take().unwrap();
        let (send, output) = mpsc::channel();
        thread::spawn(move || {
            // Drop the read end immediately after the first update.
            let line = BufReader::new(stdout).lines().next();
            let _ = send.send(line);
        });
        assert_eq!(
            output.recv_timeout(Duration::from_secs(5))?.unwrap()?,
            "Mouse 50% ⚡"
        );
        let deadline = Instant::now() + Duration::from_secs(3);
        while watch.0.try_wait()?.is_none() {
            assert!(Instant::now() < deadline, "stream outlived the panel");
            thread::sleep(Duration::from_millis(10));
        }
        assert!(watch.0.wait()?.success());
        Ok(())
    })
}
