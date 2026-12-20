use std::{
    ffi::OsStr,
    io,
    os::unix::ffi::OsStrExt,
    process::{Command, Stdio},
};

const BINARY: &str = env!("CARGO_BIN_EXE_mouse-battery");

#[test]
fn closed_output_is_a_normal_exit() {
    for option in ["--help", "--version", "--list-usb", "--udev-rules"] {
        // Close the reader before spawning to avoid a race with the first write.
        let (reader, writer) = io::pipe().unwrap();
        drop(reader);
        let output = Command::new(BINARY)
            .arg(option)
            .stdout(Stdio::from(writer))
            .output()
            .unwrap();
        assert!(output.status.success(), "{option}: {output:?}");
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn reports_write_errors_other_than_broken_pipe() {
    let full = std::fs::File::options()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let output = Command::new(BINARY)
        .arg("--udev-rules")
        .stdout(full)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!output.stderr.is_empty());
}

#[test]
fn rejects_bad_arguments_without_panicking() {
    for args in [
        &[OsStr::new("--unknown")][..],
        &[OsStr::from_bytes(b"\xff")],
        &[OsStr::new("--i3bar-wrap"), OsStr::new("left")],
        &[
            OsStr::new("--i3bar-wrap"),
            OsStr::new("center"),
            OsStr::new("true"),
        ],
    ] {
        let output = Command::new(BINARY).args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(!output.stderr.is_empty());
        assert!(output.stdout.is_empty());
    }
}
