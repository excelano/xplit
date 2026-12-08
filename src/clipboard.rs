// Author: David M. Anderson
// Built with AI assistance (Claude, Anthropic)

use std::env;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::thread;

use crate::Event;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Clipboard,
    Primary,
}

pub fn copy(text: String, target: Target) {
    let Some(mut command) = command(target, Direction::Copy) else {
        return;
    };
    thread::spawn(move || {
        let Ok(mut child) = command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    });
}

pub fn paste_primary(pane: usize, events: Sender<Event>) {
    let Some(mut command) = command(Target::Primary, Direction::Paste) else {
        return;
    };
    thread::spawn(move || {
        let Ok(output) = command.stdin(Stdio::null()).stderr(Stdio::null()).output() else {
            return;
        };
        if output.status.success() && !output.stdout.is_empty() {
            let _ = events.send(Event::Paste(pane, output.stdout));
        }
    });
}

// OSC 52 names its selections with letters: c is the clipboard and p the primary
// selection. Anything else (s, the cut buffers 0 to 7, or nothing at all, which
// xterm reads as s0) goes to the clipboard, where a copy is expected to land.
pub fn osc52_targets(selector: &[u8]) -> Vec<Target> {
    let mut targets = Vec::new();
    if selector.contains(&b'c') {
        targets.push(Target::Clipboard);
    }
    if selector.contains(&b'p') {
        targets.push(Target::Primary);
    }
    if targets.is_empty() {
        targets.push(Target::Clipboard);
    }
    targets
}

pub fn decode_base64(data: &[u8]) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(data.len() / 4 * 3);
    let mut bits = 0u32;
    let mut held = 0u8;
    let mut ended = false;
    for &c in data {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                ended = true;
                continue;
            }
            _ => return None,
        };
        if ended {
            return None;
        }
        bits = bits << 6 | u32::from(value);
        held += 6;
        if held >= 8 {
            held -= 8;
            bytes.push((bits >> held) as u8);
            bits &= (1 << held) - 1;
        }
    }
    Some(bytes)
}

#[derive(Clone, Copy, PartialEq)]
enum Direction {
    Copy,
    Paste,
}

fn command(target: Target, direction: Direction) -> Option<Command> {
    if env::var_os("WAYLAND_DISPLAY").is_some() {
        let program = match direction {
            Direction::Copy => "wl-copy",
            Direction::Paste => "wl-paste",
        };
        let mut command = Command::new(program);
        if direction == Direction::Paste {
            command.arg("--no-newline");
        }
        if let Target::Primary = target {
            command.arg("--primary");
        }
        return Some(command);
    }
    if env::var_os("DISPLAY").is_some() {
        let mut command = Command::new("xclip");
        if direction == Direction::Paste {
            command.arg("-o");
        }
        let name = match target {
            Target::Clipboard => "clipboard",
            Target::Primary => "primary",
        };
        command.args(["-selection", name]);
        return Some(command);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_base64_with_and_without_padding() {
        assert_eq!(
            decode_base64(b"aGVsbG8gZnJvbSBwYW5l").unwrap(),
            b"hello from pane"
        );
        assert_eq!(decode_base64(b"aGk=").unwrap(), b"hi");
        assert_eq!(decode_base64(b"aGk").unwrap(), b"hi");
        assert_eq!(decode_base64(b"").unwrap(), b"");
        assert_eq!(decode_base64(b"aGk=aGk"), None);
        assert_eq!(decode_base64(b"a-b"), None);
    }

    #[test]
    fn osc52_selectors_pick_targets() {
        assert_eq!(osc52_targets(b"c"), vec![Target::Clipboard]);
        assert_eq!(osc52_targets(b"p"), vec![Target::Primary]);
        assert_eq!(
            osc52_targets(b"pc"),
            vec![Target::Clipboard, Target::Primary]
        );
        assert_eq!(osc52_targets(b""), vec![Target::Clipboard]);
        assert_eq!(osc52_targets(b"s0"), vec![Target::Clipboard]);
    }
}
