mod vendors;

use std::{
    ffi::OsString,
    fmt::Write,
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use super::{Reading, Result};

#[derive(Default)]
pub(super) struct Reader {
    cache: Option<(Snapshot, vendors::Devices)>,
}

impl Reader {
    pub(super) fn read(&mut self) -> Result<Reading> {
        // The Linux backend walks sysfs for each HID and its parents. Reuse
        // the enumeration, never a device handle, while the same HIDs exist.
        let snapshot = Snapshot::capture(Path::new("/sys/class/hidraw")).ok();
        if let Some((previous, devices)) = &self.cache
            && snapshot
                .as_ref()
                .is_some_and(|now| now.unchanged_since(previous))
        {
            return devices.read();
        }
        self.cache = None;
        let devices = vendors::Devices::discover()?;
        let reading = devices.read();
        self.cache = snapshot.map(|snapshot| (snapshot, devices));
        reading
    }
}

struct Snapshot {
    paths: Vec<(OsString, PathBuf)>,
    taken: Instant,
}

impl Snapshot {
    fn capture(root: &Path) -> io::Result<Self> {
        // The same hidraw number can point to a new HID instance after reconnect.
        let mut paths = Vec::new();
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            paths.push((entry.file_name(), fs::read_link(entry.path())?));
        }
        Ok(Self {
            paths,
            taken: Instant::now(),
        })
    }

    fn unchanged_since(&self, previous: &Self) -> bool {
        // Retry periodically even on idle systems in case a scan was incomplete.
        self.taken.duration_since(previous.taken) < Duration::from_secs(60)
            && self.paths == previous.paths
    }
}

pub fn udev_rules() -> String {
    let mut rules = String::from("# Mouse Battery USB access for the active desktop user.\n");
    vendors::append_rules(&mut rules);
    rules
}

fn append_rule(rules: &mut String, vendor: u16, products: &[u16], interface: Option<u8>) {
    let interface = match interface {
        Some(number) => format!(r#"ATTRS{{bInterfaceNumber}}=="{number:02x}""#),
        None => String::from(r#"ATTRS{bInterfaceSubClass}=="00""#),
    };
    let products = products
        .iter()
        .map(|id| format!("{id:04x}"))
        .collect::<Vec<_>>()
        .join("|");
    writeln!(
        rules,
        r#"SUBSYSTEM=="hidraw", ENV{{ID_VENDOR_ID}}=="{vendor:04x}", ENV{{ID_MODEL_ID}}=="{products}", {interface}, TAG+="uaccess""#
    )
    .unwrap();
}

pub fn usb_devices() -> impl Iterator<Item = (u16, u16, &'static str)> {
    vendors::usb_devices()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn invalidates_cached_devices_on_hotplug_or_expiry() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let capture = || Snapshot::capture(dir.path()).unwrap();
        let empty = capture();
        let node = dir.path().join("hidraw0");
        symlink("../../devices/0003:1532:00C0.0001/hidraw/hidraw0", &node).unwrap();
        let first = capture();
        assert!(!first.unchanged_since(&empty));
        assert!(capture().unchanged_since(&first));
        let mut later = capture();
        later.taken = first.taken + Duration::from_secs(60);
        assert!(!later.unchanged_since(&first));
        fs::remove_file(&node).unwrap();
        assert!(!capture().unchanged_since(&first));
        symlink("../../devices/0003:1532:00C0.0002/hidraw/hidraw0", &node).unwrap();
        assert!(!capture().unchanged_since(&first));
        fs::write(dir.path().join("hidraw1"), []).unwrap();
        assert!(Snapshot::capture(dir.path()).is_err());
    }

    #[test]
    fn shipped_udev_rules_match_usb_catalog() {
        assert_eq!(include_str!("../../70-mouse-battery.rules"), udev_rules());
    }

    #[test]
    fn readme_covers_supported_usb_ids_with_unique_model_rows() {
        let readme = include_str!("../../README.md");
        let (_, section) = readme.split_once("### Direct USB models\n").unwrap();
        let (table, _) = section.split_once("\n## ").unwrap();
        let mut documented = BTreeSet::new();
        let mut names = BTreeSet::new();
        for line in table.lines() {
            let Some((name, ids)) = line
                .strip_prefix("| ")
                .and_then(|row| row.strip_suffix(" |"))
                .and_then(|row| row.split_once(" | "))
                .filter(|(_, ids)| ids.starts_with('`'))
            else {
                continue;
            };
            assert!(names.insert(name), "Repeated README row for {name}");
            for id in ids.split(", ") {
                documented.insert(id.trim_matches('`').to_owned());
            }
        }

        let mut supported: Vec<_> = usb_devices()
            .map(|(vendor, product, _)| format!("{vendor:04x}:{product:04x}"))
            .collect();
        supported.sort_unstable();
        assert!(supported.windows(2).all(|pair| pair[0] != pair[1]));
        assert_eq!(documented.into_iter().collect::<Vec<_>>(), supported);
    }
}
