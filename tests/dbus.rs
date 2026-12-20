use std::{
    io::{self, BufRead, BufReader},
    process::{Child, Command, Stdio},
};

use zbus::{blocking::connection::Builder, fdo::ObjectManager, zvariant::ObjectPath};

const BLUEZ_MOUSE: &str = "/org/bluez/hci0/dev_00_11_22_33_44_55";
const UPOWER_MOUSE: &str = "/org/freedesktop/UPower/devices/mouse_test";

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

struct BluetoothBattery;

#[zbus::interface(name = "org.bluez.Battery1")]
impl BluetoothBattery {
    #[zbus(property)]
    fn percentage(&self) -> u8 {
        73
    }
}

struct UPower;

#[zbus::interface(name = "org.freedesktop.UPower")]
impl UPower {
    fn enumerate_devices(&self) -> Vec<ObjectPath<'static>> {
        vec![ObjectPath::try_from(UPOWER_MOUSE).unwrap()]
    }
}

struct PowerMouse;

#[zbus::interface(name = "org.freedesktop.UPower.Device")]
impl PowerMouse {
    #[zbus(property)]
    fn model(&self) -> &str {
        "Test UPower mouse"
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
        1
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
fn prefers_upower_and_falls_back_to_bluez() -> Result<(), Box<dyn std::error::Error>> {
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

    let _bluez = Builder::address(address)?
        .name("org.bluez")?
        .serve_at(BLUEZ_MOUSE, BluetoothMouse)?
        .serve_at(BLUEZ_MOUSE, BluetoothBattery)?
        .serve_at("/", ObjectManager)?
        .build()?;
    let upower = Builder::address(address)?
        .name("org.freedesktop.UPower")?
        .serve_at("/org/freedesktop/UPower", UPower)?
        .build()?;
    // Prevent session service activation even if both system lookups regress.
    let offline = format!("unix:path={}/offline", dir.path().display());
    let read = || {
        let output = Command::new(env!("CARGO_BIN_EXE_mouse-battery"))
            .env("DBUS_SYSTEM_BUS_ADDRESS", address)
            .env("DBUS_SESSION_BUS_ADDRESS", &offline)
            .arg("--json")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
    };

    // A device may disappear between UPower's EnumerateDevices and GetAll.
    let bluetooth = read();
    assert_eq!(bluetooth["model"], "Test Bluetooth mouse");
    assert_eq!(bluetooth["percent"], 73);
    assert!(bluetooth["charging"].is_null());

    upower.object_server().at(UPOWER_MOUSE, PowerMouse)?;
    let power = read();
    assert_eq!(power["model"], "Test UPower mouse");
    assert_eq!(power["percent"], 50);
    assert_eq!(power["charging"], true);
    Ok(())
}
