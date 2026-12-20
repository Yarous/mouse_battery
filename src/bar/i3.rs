use std::{
    io::{self, BufRead, BufReader, Write},
    process::{Command, Stdio},
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    thread,
};

use serde_json::Value;

use super::Status;
use crate::{POLL_INTERVAL, Result};

enum Frame {
    Plain(String),
    Blocks(Vec<Value>),
}

enum Event {
    Header(String),
    Update(Frame),
    Battery(Status),
    Close,
    Done(Result<()>),
}

pub fn wrap_i3bar(side: &str, command: &str) -> Result<()> {
    let left = match side {
        "left" => true,
        "right" => false,
        _ => return Err("i3bar block position must be left or right.".into()),
    };
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .spawn()?;
    let input = BufReader::new(child.stdout.take().expect("piped status command"));

    // Keep the input and battery clocks independent. A slow status command
    // must not delay a battery change, and a USB timeout must not stall input.
    let (sender, events) = sync_channel(1);
    let poll = sender.clone();
    thread::spawn(move || send_status(input, sender));
    let initial = Status::read();
    thread::spawn(move || {
        loop {
            thread::sleep(POLL_INTERVAL);
            if poll.send(Event::Battery(Status::read())).is_err() {
                break;
            }
        }
    });

    let result = forward_status(events, &mut io::stdout().lock(), left, initial);
    if result.is_err() {
        let _ = child.kill();
    }
    let exit = child.wait()?;
    result?;
    if !exit.success() {
        return Err(format!("The original status command exited with {exit}.").into());
    }
    Ok(())
}

fn send_status(input: impl BufRead, sender: SyncSender<Event>) {
    let result = read_status(input, &sender);
    let _ = sender.send(Event::Done(result));
}

fn read_status(mut input: impl BufRead, sender: &SyncSender<Event>) -> Result<()> {
    let mut header = String::new();
    if input.read_line(&mut header)? == 0 {
        return Ok(());
    }
    let i3_header = serde_json::from_str::<Value>(&header)
        .ok()
        .is_some_and(|value| value["version"].as_u64() == Some(1));
    if !i3_header {
        sender.send(Event::Update(Frame::Plain(header)))?;
        for line in input.lines() {
            sender.send(Event::Update(Frame::Plain(line?)))?;
        }
        return Ok(());
    }

    skip_stream_bytes(&mut input, |byte| byte.is_ascii_whitespace())?;
    if input.fill_buf()?.first() != Some(&b'[') {
        return Err("Expected an i3bar array after the status command header.".into());
    }
    input.consume(1);
    sender.send(Event::Header(header))?;
    loop {
        skip_stream_bytes(&mut input, |byte| {
            byte.is_ascii_whitespace() || byte == b','
        })?;
        match input.fill_buf()?.first() {
            None => break,
            Some(b']') => {
                sender.send(Event::Close)?;
                break;
            }
            _ => {}
        }
        let values = serde_json::Deserializer::from_reader(&mut input)
            .into_iter()
            .next()
            .transpose()?
            .ok_or("Expected an i3bar status update.")?;
        sender.send(Event::Update(Frame::Blocks(values)))?;
    }
    Ok(())
}

fn skip_stream_bytes(input: &mut impl BufRead, skip: impl Fn(u8) -> bool) -> io::Result<()> {
    loop {
        let bytes = input.fill_buf()?;
        let count = bytes.iter().take_while(|&&byte| skip(byte)).count();
        let done = bytes.is_empty() || count < bytes.len();
        input.consume(count);
        if done {
            return Ok(());
        }
    }
}

fn forward_status(
    events: Receiver<Event>,
    out: &mut impl Write,
    left: bool,
    mut status: Status,
) -> Result<()> {
    let mut latest = None;
    let mut separator = "";
    loop {
        match events.recv()? {
            Event::Header(header) => {
                writeln!(out, "{}\n[", header.trim_end())?;
                out.flush()?;
                continue;
            }
            Event::Update(frame) => latest = Some(frame),
            Event::Battery(next) if next == status => continue,
            Event::Battery(next) => status = next,
            Event::Close => {
                writeln!(out, "]")?;
                out.flush()?;
                return Ok(());
            }
            Event::Done(result) => return result,
        }
        match &mut latest {
            None => continue,
            Some(Frame::Plain(line)) => {
                let label = status.label();
                let line = line.trim_end_matches(['\r', '\n']);
                if line.is_empty() {
                    writeln!(out, "{label}")?;
                } else if left {
                    writeln!(out, "{label} | {line}")?;
                } else {
                    writeln!(out, "{line} | {label}")?;
                }
            }
            Some(Frame::Blocks(blocks)) => {
                let index = if left { 0 } else { blocks.len() };
                blocks.insert(index, status.block());
                writeln!(out, "{separator}{}", serde_json::to_string(blocks)?)?;
                blocks.remove(index);
                separator = ",";
            }
        }
        out.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battery;
    use serde_json::json;

    fn wrap(input: &[u8], left: bool) -> Result<String> {
        let (sender, events) = sync_channel(1);
        let mut out = Vec::new();
        thread::scope(|scope| {
            scope.spawn(move || send_status(input, sender));
            forward_status(events, &mut out, left, Status::default())
        })?;
        Ok(String::from_utf8(out)?)
    }

    #[test]
    fn preserves_header_and_streams_multiline_updates() {
        let output = wrap(
            b"{\"version\":1,\"click_events\":true}\n[\n[\n{\"full_text\":\"Clock\"}\n], []\n]",
            false,
        )
        .unwrap();
        let (header, updates) = output.split_once('\n').unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(header).unwrap()["click_events"],
            true
        );
        let updates = serde_json::from_str::<Value>(updates).unwrap();
        assert_eq!(updates[0][0]["full_text"], "Clock");
        assert_eq!(updates[0][1]["name"], "mouse-battery");
        assert_eq!(updates[1][0]["name"], "mouse-battery");
    }

    #[test]
    fn redraws_quiet_command_only_when_battery_changes() {
        let (sender, events) = sync_channel(8);
        let clock = json!({"name": "clock", "full_text": "12:00"});
        sender
            .send(Event::Header(r#"{"version":1}"#.into()))
            .unwrap();
        sender
            .send(Event::Update(Frame::Blocks(vec![clock.clone()])))
            .unwrap();
        for percent in [75, 75, 74] {
            sender
                .send(Event::Battery(Status::from(battery::Reading {
                    percent,
                    charging: None,
                    model: "Mouse".into(),
                })))
                .unwrap();
        }
        sender.send(Event::Close).unwrap();
        let mut out = Vec::new();
        forward_status(events, &mut out, true, Status::default()).unwrap();
        let output = String::from_utf8(out).unwrap();
        let updates: Vec<Vec<Value>> =
            serde_json::from_str(output.split_once('\n').unwrap().1).unwrap();
        assert_eq!(updates.len(), 3);
        for (update, label) in updates.iter().zip(["Mouse —", "Mouse 75%", "Mouse 74%"]) {
            assert_eq!(update.len(), 2);
            assert_eq!(update[0]["full_text"], label);
            assert_eq!(update[1], clock);
        }
    }

    #[test]
    fn plain_text_supports_both_sides_and_empty_lines() {
        assert_eq!(
            wrap(b"clock\r\n\n", true).unwrap(),
            "Mouse — | clock\nMouse —\n"
        );
        assert_eq!(wrap(b"clock", false).unwrap(), "clock | Mouse —\n");
    }

    #[test]
    fn rejects_missing_array_or_truncated_update() {
        for input in [b"{\"version\":1}\n{}".as_slice(), b"{\"version\":1}\n[[{"] {
            assert!(wrap(input, true).is_err());
        }
    }
}
