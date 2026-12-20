use std::{
    fs,
    io::{self, Write},
    path::Path,
};

use tempfile::{Builder, NamedTempFile};

use crate::Result;

// Config paths are canonicalized before the user confirms an edit. A symlink
// appearing here would be replaced by persist(), even if its contents match.
fn check_original(path: &Path, before: &str) -> Result<fs::Permissions> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || fs::read_to_string(path)? != before {
        return Err(
            "The config changed during setup. Run setup again to use the latest version.".into(),
        );
    }
    Ok(metadata.permissions())
}

pub(super) fn apply_edit(path: &Path, before: &str, after: &str) -> Result<()> {
    let parent = path
        .parent()
        .ok_or("The config file must have a parent directory.")?;
    let permissions = check_original(path, before)?;
    let mut backup = Builder::new()
        .prefix(".mouse-battery-")
        .suffix(".bak")
        .tempfile_in(parent)?;
    backup.write_all(before.as_bytes())?;
    backup.as_file().sync_all()?;
    let (_, backup_path) = backup.keep()?;
    println!("Backup: {}", backup_path.display());
    let mut file = NamedTempFile::new_in(parent)?;
    file.write_all(after.as_bytes())?;
    file.as_file().set_permissions(permissions.clone())?;
    file.as_file().sync_all()?;
    if check_original(path, before)? != permissions {
        return Err("The config permissions changed during setup. The newer file was kept.".into());
    }
    file.persist(path)?;
    println!("Updated {}.", path.display());
    Ok(())
}

pub(super) fn write_managed(path: &Path, contents: &str, header: &str) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => {
            let previous = fs::read_to_string(path)?;
            if previous == contents {
                return Ok(());
            }
            if !previous.starts_with(header) {
                return Err(format!(
                    "{} already exists. Move it before running setup.",
                    path.display()
                )
                .into());
            }
            return apply_edit(path, &previous, contents);
        }
        Ok(_) => return Err(format!("{} is not a regular file.", path.display()).into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let parent = path.parent().ok_or("Missing component directory.")?;
    let mut temporary = NamedTempFile::new_in(parent)?;
    temporary.write_all(contents.as_bytes())?;
    temporary.as_file().sync_all()?;
    temporary.persist_noclobber(path)?;
    println!("Created {}.", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    #[test]
    fn saves_the_previous_contents_and_preserves_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config");
        fs::write(&path, "before").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        apply_edit(&path, "before", "after").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "after");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
        let backup = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|file| file.extension().is_some_and(|ext| ext == "bak"))
            .unwrap();
        assert_eq!(fs::read_to_string(backup).unwrap(), "before");
    }

    #[test]
    fn rejects_external_edits_and_symlinks_before_writing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config");
        let link = dir.path().join("link");
        fs::write(&path, "current").unwrap();
        symlink(&path, &link).unwrap();
        assert!(apply_edit(&path, "old", "after").is_err());
        assert!(apply_edit(&link, "current", "after").is_err());
        assert!(link.is_symlink());
        assert_eq!(fs::read_to_string(path).unwrap(), "current");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn component_setup_is_idempotent_and_keeps_unmanaged_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("component");
        let header = "# Generated\n";
        let contents = "# Generated\ncomponent";
        write_managed(&path, contents, header).unwrap();
        write_managed(&path, contents, header).unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        fs::write(&path, "mine").unwrap();
        assert!(write_managed(&path, contents, header).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "mine");
    }
}
