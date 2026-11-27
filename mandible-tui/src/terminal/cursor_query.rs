//! Ask the terminal where its cursor is, on the stream mandible draws on.
//!
//! crossterm writes its own query to stdout, which under `--print-selection`
//! is the calling shell's pipe (docs/design.md §2). Here the query goes
//! through the [`Sink`] and the reply is read from `/dev/tty`.

use super::Sink;
use nix::errno::Errno;
use nix::poll::{poll, PollFd, PollFlags, PollTimeout};
use ratatui::layout::Position;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::time::{Duration, Instant};

/// Device Status Report: the terminal answers `ESC [ row ; col R`.
const QUERY: &[u8] = b"\x1b[6n";

/// The cursor's 0-based column and row. Must run in raw mode, so the reply
/// is neither echoed nor held back for a newline. Bytes typed before the
/// reply are dropped.
pub(super) fn position(sink: Sink, wait: Duration) -> io::Result<Position> {
    let mut tty = File::open("/dev/tty")?;
    let mut writer = sink.writer();
    writer.write_all(QUERY)?;
    writer.flush()?;

    let deadline = Instant::now() + wait;
    let mut reply = Vec::new();
    let mut chunk = [0u8; 64];
    loop {
        if let Some(position) = parse_reply(&reply) {
            return Ok(position);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        let timeout = PollTimeout::try_from(left).map_err(io::Error::other)?;
        let ready = {
            let mut fds = [PollFd::new(tty.as_fd(), PollFlags::POLLIN)];
            match poll(&mut fds, timeout) {
                Err(Errno::EINTR) => continue,
                other => other?,
            }
        };
        if ready == 0 {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the terminal did not report its cursor position",
            ));
        }
        let read = tty.read(&mut chunk)?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        reply.extend_from_slice(chunk.get(..read).unwrap_or_default());
    }
}

/// The first well-formed `ESC [ row ; col R` in `bytes`, made 0-based.
fn parse_reply(bytes: &[u8]) -> Option<Position> {
    bytes
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| *pair == b"\x1b[")
        .find_map(|(at, _)| {
            let rest = bytes.get(at + 2..)?;
            let end = rest.iter().position(|&b| b == b'R')?;
            let body = std::str::from_utf8(rest.get(..end)?).ok()?;
            let (row, col) = body.split_once(';')?;
            let row = row.parse::<u16>().ok()?.checked_sub(1)?;
            let col = col.parse::<u16>().ok()?.checked_sub(1)?;
            Some(Position::new(col, row))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_is_found_after_typed_bytes_and_other_sequences() {
        assert_eq!(parse_reply(b"\x1b[12;5R"), Some(Position::new(4, 11)));
        assert_eq!(parse_reply(b"gi\x1b[A\x1b[3;1R"), Some(Position::new(0, 2)));
    }

    #[test]
    fn a_partial_or_malformed_reply_is_not_a_position() {
        for bytes in [
            &b"\x1b[12;5"[..],
            b"\x1b[;5R",
            b"\x1b[0;1R",
            b"\x1b[a;bR",
            b"",
        ] {
            assert_eq!(parse_reply(bytes), None, "{bytes:?}");
        }
    }
}
