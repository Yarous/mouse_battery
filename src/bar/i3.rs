use std::{
    io::{self, BufRead, BufReader, Write},
    process::{Command, Stdio},
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    thread,
};

use serde_json::{Value, value::RawValue};

use super::{Status, wait_for_poll};
use crate::{POLL_INTERVAL, Result};

enum Frame {
    Plain(String),
    Blocks(Box<RawValue>),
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
    let mut reader = crate::battery::Reader::default();
    let initial = Status::read(&mut reader);
    thread::spawn(move || {
        loop {
            if let Err(error) = wait_for_poll(&io::stdout(), POLL_INTERVAL) {
                let _ = poll.send(Event::Done(Err(error.into())));
                break;
            }
            if poll
                .send(Event::Battery(Status::read(&mut reader)))
                .is_err()
            {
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

    // The command may wait for the click stream on stdin before writing its
    // first array. The panel only starts that stream after seeing the header.
    sender.send(Event::Header(header))?;
    skip_stream_bytes(&mut input, |byte| byte.is_ascii_whitespace())?;
    if input.fill_buf()?.first() != Some(&b'[') {
        return Err("Expected an i3bar array after the status command header.".into());
    }
    input.consume(1);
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
            Some(b'[') => {}
            _ => return Err("Expected an array of i3bar blocks.".into()),
        }
        let values = read_blocks(&mut input)?;
        sender.send(Event::Update(Frame::Blocks(values)))?;
    }
    Ok(())
}

fn read_blocks(input: &mut impl BufRead) -> Result<Box<RawValue>> {
    // A typical update fits in the buffer. Parse that slice directly rather
    // than copying each byte through Read. Never wait for a trailing newline.
    let mut stream = serde_json::Deserializer::from_slice(input.fill_buf()?).into_iter();
    match stream.next() {
        Some(Ok(blocks)) => {
            let len = stream.byte_offset();
            input.consume(len);
            Ok(blocks)
        }
        // A frame split across reads still needs a streaming parser.
        Some(Err(error)) if error.is_eof() => serde_json::Deserializer::from_reader(input)
            .into_iter()
            .next()
            .transpose()?
            .ok_or_else(|| "Expected an i3bar status update.".into()),
        Some(Err(error)) => Err(error.into()),
        None => Err("Expected an i3bar status update.".into()),
    }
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
    let mut battery_block = None;
    loop {
        match events.recv()? {
            Event::Header(header) => {
                writeln!(out, "{}\n[", header.trim_end())?;
                out.flush()?;
                continue;
            }
            Event::Update(frame) => latest = Some(frame),
            Event::Battery(next) if next == status => continue,
            Event::Battery(next) => {
                status = next;
                battery_block = None;
            }
            Event::Close => {
                writeln!(out, "]")?;
                out.flush()?;
                return Ok(());
            }
            Event::Done(result) => return result,
        }
        match &latest {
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
                // The original block list is already valid JSON. Keep its exact
                // values and avoid parsing and rebuilding every block on each tick.
                let inner = blocks
                    .get()
                    .strip_prefix('[')
                    .and_then(|value| value.strip_suffix(']'))
                    .ok_or("Expected an array of i3bar blocks.")?
                    .trim_ascii();
                let block = battery_block.get_or_insert_with(|| status.block().to_string());
                if inner.is_empty() {
                    writeln!(out, "{separator}[{block}]")?;
                } else if left {
                    writeln!(out, "{separator}[{block},{inner}]")?;
                } else {
                    writeln!(out, "{separator}[{inner},{block}]")?;
                }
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

    #[test]
    fn split_frames_preserve_bytes_and_leave_the_next_frame_buffered() {
        let frame = r#"[{"full_text":"⚡ ],[ \"quote\"","custom":18446744073709551619}]"#;
        let source = format!("{frame},[]");
        for size in 1..=source.len() {
            let mut input = BufReader::with_capacity(size, source.as_bytes());
            assert_eq!(read_blocks(&mut input).unwrap().get(), frame);
            assert_eq!(input.fill_buf().unwrap().first(), Some(&b','));
            input.consume(1);
            assert_eq!(read_blocks(&mut input).unwrap().get(), "[]");
        }
    }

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
    fn announces_click_events_before_waiting_for_the_first_array() {
        let (reader, mut writer) = io::pipe().unwrap();
        let (sender, events) = sync_channel(1);
        let input = thread::spawn(move || send_status(BufReader::new(reader), sender));

        let header = r#"{"version":1,"click_events":true}"#;
        writeln!(writer, "{header}").unwrap();
        let event = events
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(matches!(event, Event::Header(line) if line.trim_end() == header));
        writeln!(writer, "[]").unwrap();
        assert!(matches!(events.recv(), Ok(Event::Close)));
        input.join().unwrap();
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
    fn preserves_original_block_bytes_and_handles_empty_arrays() {
        let block = r#"{"full_text":"data ],[", "custom":18446744073709551619}"#;
        let input = format!("{{\"version\":1}}\n[[{block}], [  ]]");
        for left in [true, false] {
            let output = wrap(input.as_bytes(), left).unwrap();
            assert!(output.contains(block));
            let frames: Value = serde_json::from_str(output.split_once('\n').unwrap().1).unwrap();
            assert_eq!(frames[1].as_array().unwrap().len(), 1);
        }
    }

    #[test]
    fn redraws_quiet_command_only_when_battery_changes() {
        let (sender, events) = sync_channel(8);
        let clock = json!({"name": "clock", "full_text": "12:00"});
        sender
            .send(Event::Header(r#"{"version":1}"#.into()))
            .unwrap();
        sender
            .send(Event::Update(Frame::Blocks(
                serde_json::value::to_raw_value(&[&clock]).unwrap(),
            )))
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
        for input in [
            b"{\"version\":1}\n{}".as_slice(),
            b"{\"version\":1}\n[[{",
            b"{\"version\":1}\n[{}]",
        ] {
            assert!(wrap(input, true).is_err());
        }
    }
}
