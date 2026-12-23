//! The subset of basic-udev used by hidapi's Linux backend.
//! Read only the requested HID and USB metadata. Recursing into all attributes
//! of every ancestor also reads unrelated PCI and USB hub files on every scan.

#![forbid(unsafe_code)]

use std::{
    ffi::{OsStr, OsString},
    fs, io,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::OnceLock,
};

pub struct Enumerator {
    hidraw: bool,
}

impl Enumerator {
    pub fn new() -> io::Result<Self> {
        Ok(Self { hidraw: false })
    }

    pub fn match_subsystem(&mut self, name: &str) -> io::Result<()> {
        if name != "hidraw" {
            return Err(io::ErrorKind::Unsupported.into());
        }
        self.hidraw = true;
        Ok(())
    }

    pub fn scan_devices(&self) -> io::Result<impl Iterator<Item = Device> + use<>> {
        if !self.hidraw {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // A single device can disappear between readdir and reading uevent.
        Ok(fs::read_dir("/sys/class/hidraw")?
            .flatten()
            .filter_map(|entry| Device::from_class_entry(&entry.path()).ok()))
    }
}

// hidapi reads these four attributes for a USB device or its interface.
const ATTRIBUTES: [&str; 4] = ["manufacturer", "product", "bcdDevice", "bInterfaceNumber"];

pub struct Device {
    path: PathBuf,
    properties: Vec<u8>,
    attributes: [OnceLock<Option<OsString>>; ATTRIBUTES.len()],
}

impl Device {
    fn from_class_entry(path: &Path) -> io::Result<Self> {
        // Kernel class links point directly into the device tree. Resolving
        // each PCI/USB ancestor with realpath repeats many readlink calls.
        if let Ok(target) = fs::read_link(path)
            && let Ok(relative) = target.strip_prefix("../../devices")
            && let Some(root) = path.ancestors().nth(3)
        {
            return Self::load(root.join("devices").join(relative));
        }
        Self::from_syspath(path)
    }

    pub fn from_syspath(path: &Path) -> io::Result<Self> {
        Self::load(path.canonicalize()?)
    }

    fn load(path: PathBuf) -> io::Result<Self> {
        Ok(Self {
            properties: fs::read(path.join("uevent"))?,
            path,
            attributes: Default::default(),
        })
    }

    pub fn syspath(&self) -> &Path {
        &self.path
    }

    pub fn devnode(&self) -> Option<PathBuf> {
        Some(Path::new("/dev").join(self.property_value("DEVNAME")?))
    }

    pub fn property_value(&self, key: &str) -> Option<&OsStr> {
        self.properties.split(|&b| b == b'\n').find_map(|line| {
            let value = line.strip_prefix(key.as_bytes())?.strip_prefix(b"=")?;
            Some(OsStr::from_bytes(value))
        })
    }

    pub fn attribute_value(&self, key: &str) -> Option<&OsStr> {
        let index = ATTRIBUTES.iter().position(|&attr| attr == key)?;
        self.attributes[index]
            .get_or_init(|| {
                let mut value = fs::read(self.path.join(key)).ok()?;
                if value.last() == Some(&b'\n') {
                    value.pop();
                }
                Some(OsString::from_vec(value))
            })
            .as_deref()
    }

    pub fn parent_with_subsystem(&self, subsystem: &str) -> io::Result<Option<Device>> {
        self.parent(subsystem, None)
    }

    pub fn parent_with_subsystem_devtype(
        &self,
        subsystem: &str,
        devtype: &str,
    ) -> io::Result<Option<Device>> {
        self.parent(subsystem, Some(OsStr::new(devtype)))
    }

    fn parent(&self, subsystem: &str, devtype: Option<&OsStr>) -> io::Result<Option<Device>> {
        for path in self.path.ancestors().skip(1) {
            let Ok(link) = fs::read_link(path.join("subsystem")) else {
                continue;
            };
            if link.file_name() != Some(OsStr::new(subsystem)) {
                continue;
            }
            // A vanished device must never inherit the identity of its hub.
            let device = Self::load(path.to_owned())?;
            if devtype.is_none() || device.property_value("DEVTYPE") == devtype {
                return Ok(Some(device));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn resolves_kernel_class_links_and_falls_back_for_other_layouts() -> io::Result<()> {
        let tree = tempfile::tempdir()?;
        let class = tree.path().join("class/hidraw");
        let node = tree.path().join("devices/usb1/hidraw/hidraw1");
        fs::create_dir_all(&class)?;
        fs::create_dir_all(&node)?;
        fs::write(node.join("uevent"), "DEVNAME=hidraw1\n")?;
        let link = class.join("hidraw1");
        symlink("../../devices/usb1/hidraw/hidraw1", &link)?;
        assert_eq!(Device::from_class_entry(&link)?.syspath(), node);
        fs::remove_file(&link)?;
        symlink(&node, &link)?;
        assert_eq!(Device::from_class_entry(&link)?.syspath(), node);
        fs::remove_file(node.join("uevent"))?;
        assert!(Device::from_class_entry(&link).is_err());
        Ok(())
    }

    #[test]
    fn finds_the_nearest_matching_usb_parent_and_preserves_metadata() -> io::Result<()> {
        let tree = tempfile::tempdir()?;
        let usb = tree.path().join("1-2");
        let interface = usb.join("1-2:1.0");
        let hid = interface.join("0003:1234:5678.00AB");
        let node = hid.join("hidraw/hidraw42");
        fs::create_dir_all(&node)?;
        symlink("../../../bus/usb", usb.join("subsystem"))?;
        symlink("../../../../bus/usb", interface.join("subsystem"))?;
        symlink("../../../../../bus/hid", hid.join("subsystem"))?;
        fs::write(usb.join("uevent"), "DEVTYPE=usb_device\n")?;
        fs::write(usb.join("product"), b"Example=Mouse\xff\n")?;
        fs::write(interface.join("uevent"), "DEVTYPE=usb_interface\n")?;
        fs::write(interface.join("bInterfaceNumber"), "0a\n")?;
        fs::write(
            hid.join("uevent"),
            "HID_ID=0003:00001234:00005678\nHID_UNIQ=\n",
        )?;
        fs::write(node.join("uevent"), "DEVNAME=hidraw42\n")?;
        let link = tree.path().join("class-entry");
        symlink(&node, &link)?;

        let device = Device::from_syspath(&link)?;
        assert_eq!(device.syspath(), node);
        assert_eq!(device.devnode().unwrap(), Path::new("/dev/hidraw42"));
        let parent = device.parent_with_subsystem("hid")?.unwrap();
        assert_eq!(parent.property_value("HID_UNIQ"), Some(OsStr::new("")));
        assert_eq!(parent.property_value("HID"), None);
        let parent = device
            .parent_with_subsystem_devtype("usb", "usb_device")?
            .unwrap();
        assert_eq!(
            parent.attribute_value("product").unwrap().as_bytes(),
            b"Example=Mouse\xff"
        );
        assert_eq!(parent.attribute_value("manufacturer"), None);
        let parent = device
            .parent_with_subsystem_devtype("usb", "usb_interface")?
            .unwrap();
        assert_eq!(
            parent.attribute_value("bInterfaceNumber"),
            Some(OsStr::new("0a"))
        );
        assert!(device.parent_with_subsystem("bluetooth")?.is_none());

        fs::remove_file(interface.join("uevent"))?;
        assert!(device.parent_with_subsystem("usb").is_err());
        Ok(())
    }
}
