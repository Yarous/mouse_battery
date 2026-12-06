mod vendors;

use std::fmt::Write;

use hidapi::HidApi;

use super::{Reading, Result};

pub(super) fn read() -> Result<Reading> {
    let api = HidApi::new()?;
    vendors::read(&api).unwrap_or_else(|| Err("No mouse is reporting battery data".into()))
}

pub(super) fn udev_rules() -> String {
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

pub(super) fn list_usb() {
    for (vendor, product, name) in vendors::usb_devices() {
        println!("{vendor:04x}:{product:04x}\t{name}");
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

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

        let mut supported: Vec<_> = vendors::usb_devices()
            .map(|(vendor, product, _)| format!("{vendor:04x}:{product:04x}"))
            .collect();
        supported.sort_unstable();
        assert!(supported.windows(2).all(|pair| pair[0] != pair[1]));
        assert_eq!(documented.into_iter().collect::<Vec<_>>(), supported);
    }
}
