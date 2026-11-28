//! Terminal setup/teardown. Kept separate from [`crate::render`] so
//! rendering can always be exercised in tests via
//! `ratatui::backend::TestBackend`, without a real tty.
//!
//! **Everything this crate writes to the terminal goes through a [`Sink`]**
//! — the drawing, the alternate-screen and mouse-capture sequences, and the
//! OSC-52 clipboard fallback — and the same [`Sink`] answers whether there
//! is a terminal at the other end at all ([`Sink::is_tty`], which decides
//! color). That is one choice, made once at startup, rather than three
//! modules each reaching for `io::stdout()` on their own.
//!
//! It exists because `mandible --print-selection` (spec §2) draws its UI
//! while stdout carries exactly one line — the composed command — for the
//! calling shell to read. Under that mode stdout is a pipe: an escape
//! sequence written there is corruption of the mode's only output, and a
//! `stdout().is_terminal()` color check answers about the pipe rather than
//! about the screen the user is looking at.
//! `mandible-tui/tests/drawing_goes_through_the_sink.rs` is what keeps that
//! true as the crate grows.

use crossterm::cursor::MoveTo;
use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen,
};
use mandible_core::config::{Height, ScreenMode};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Rect, Size};
use ratatui::{Frame, Terminal, TerminalOptions, Viewport};
use std::io::{self, IsTerminal, Stderr, Stdout, Write};
use std::time::{Duration, Instant};

mod cursor_query;
mod inline;

/// A live terminal handle, backed by `crossterm`.
type Term = Terminal<CrosstermBackend<SinkWriter>>;

/// How long the terminal gets to report its cursor before inline mode gives up.
const CURSOR_REPLY_WAIT: Duration = Duration::from_secs(2);

/// The footer line when inline mode could not start.
const NO_CURSOR_REPORT: &str =
    "inline mode needs the terminal to report its cursor; opened full-screen";

/// Which stream the TUI draws on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sink {
    /// stdout: the ordinary `mandible <tool>` session, where stdout *is*
    /// the screen.
    Stdout,
    /// stderr: `mandible --print-selection`, where stdout is reserved for
    /// the one line the calling shell reads back.
    Stderr,
}

impl Sink {
    /// True if this sink is an interactive terminal. mandible must check
    /// this and fail with a clear message rather than let
    /// `enable_raw_mode` produce an opaque OS error ("No such device or
    /// address") when the stream is redirected or there is no controlling
    /// tty.
    pub fn is_tty(self) -> bool {
        match self {
            Sink::Stdout => io::stdout().is_terminal(),
            Sink::Stderr => io::stderr().is_terminal(),
        }
    }

    /// The name to put in an error message about this stream.
    pub fn name(self) -> &'static str {
        match self {
            Sink::Stdout => "stdout",
            Sink::Stderr => "stderr",
        }
    }

    /// A fresh handle to this sink's stream. Handles are cheap and
    /// independently buffered locks, so callers take one per write rather
    /// than sharing.
    pub fn writer(self) -> SinkWriter {
        match self {
            Sink::Stdout => SinkWriter::Stdout(io::stdout()),
            Sink::Stderr => SinkWriter::Stderr(io::stderr()),
        }
    }
}

/// A writable handle to a [`Sink`]. An enum rather than a `Box<dyn Write>`
/// so the backend type stays one concrete type and nothing has to be
/// allocated to draw a frame.
#[derive(Debug)]
pub enum SinkWriter {
    /// A handle to stdout.
    Stdout(Stdout),
    /// A handle to stderr.
    Stderr(Stderr),
}

impl io::Write for SinkWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            SinkWriter::Stdout(w) => w.write(buf),
            SinkWriter::Stderr(w) => w.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            SinkWriter::Stdout(w) => w.flush(),
            SinkWriter::Stderr(w) => w.flush(),
        }
    }
}

/// The terminal session: raw mode, mouse capture, and the area frames go
/// in, below the prompt or on the alternate screen (docs/design.md §2).
/// Open with [`Screen::open`] and always end with [`Screen::close`].
pub struct Screen {
    term: Term,
    sink: Sink,
    mode: ScreenMode,
    height: Height,
    size: Size,
    inline: Option<inline::Placement>,
    /// The terminal size `inline` was placed for.
    placed_for: Size,
    notice: Option<String>,
}

impl Screen {
    /// Enter raw mode and optional mouse capture on `sink`, then open in `mode`.
    /// Inline falls back to full-screen without a cursor reply.
    /// [`Screen::take_notice`] reports that fallback. Failed opens restore raw mode.
    pub fn open(sink: Sink, mode: ScreenMode, height: Height, mouse: bool) -> io::Result<Screen> {
        enable_raw_mode()?;
        Self::start(sink, mode, height, mouse).inspect_err(|_| {
            let _ = execute!(sink.writer(), DisableMouseCapture, LeaveAlternateScreen);
            let _ = disable_raw_mode();
        })
    }

    fn start(sink: Sink, mode: ScreenMode, height: Height, mouse: bool) -> io::Result<Screen> {
        let size = terminal_size()?;
        let (mode, inline, notice) = match mode {
            ScreenMode::Fullscreen => (mode, None, None),
            ScreenMode::Inline => match reserve(sink, size, height) {
                Ok(placement) => (mode, Some(placement), None),
                Err(error) => {
                    tracing::warn!(%error, "inline mode unavailable");
                    let notice = Some(NO_CURSOR_REPORT.to_string());
                    (ScreenMode::Fullscreen, None, notice)
                }
            },
        };
        let mut writer = sink.writer();
        if mode == ScreenMode::Fullscreen {
            execute!(writer, EnterAlternateScreen)?;
        }
        if mouse {
            execute!(writer, EnableMouseCapture)?;
        }
        let viewport = Viewport::Fixed(area_for(mode, inline, size));
        let mut term =
            Terminal::with_options(CrosstermBackend::new(writer), TerminalOptions { viewport })?;
        term.clear()?;
        Ok(Screen {
            term,
            sink,
            mode,
            height,
            size,
            inline,
            placed_for: size,
            notice,
        })
    }

    /// The stream this screen draws on.
    pub fn sink(&self) -> Sink {
        self.sink
    }

    /// The rectangle frames are drawn in, in screen coordinates. Mouse
    /// events arrive in the same coordinates.
    pub fn area(&self) -> Rect {
        area_for(self.mode, self.inline, self.size)
    }

    /// The footer line [`Screen::open`] left, if any. Given once.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    /// Draw one frame into [`Screen::area`]. Inline, the hidden cursor is
    /// then parked on the area's top row, where [`Screen::fit`] finds it
    /// after a resize reflows the screen.
    pub fn draw(&mut self, render: impl FnOnce(&mut Frame)) -> io::Result<()> {
        self.term.draw(render)?;
        if self.mode == ScreenMode::Inline {
            let top = self.area().y;
            execute!(self.term.backend_mut(), MoveTo(0, top))?;
        }
        Ok(())
    }

    /// Follow a terminal resize. Does nothing while the size is unchanged.
    pub fn fit(&mut self) -> io::Result<()> {
        let size = terminal_size()?;
        if size == self.size {
            return Ok(());
        }
        self.size = size;
        if self.mode == ScreenMode::Inline {
            self.reanchor()?;
        }
        self.term.resize(self.area())
    }

    /// Place the inline area again after a resize. The terminal reflows the
    /// parked cursor with the area's top row, so everything from the row it
    /// reports down is the old frame and is cleared. Without a report, the
    /// area keeps its row, moved up as far as the new size needs.
    fn reanchor(&mut self) -> io::Result<()> {
        let Some(old) = self.inline else {
            return Ok(());
        };
        let (placement, clear_from, feeds) =
            match cursor_query::position(self.sink, CURSOR_REPLY_WAIT) {
                Ok(top) => {
                    let (placement, feeds) = old.moved_to(top.y, self.size, self.height);
                    (placement, top.y, feeds)
                }
                Err(error) => {
                    tracing::warn!(%error, "inline area: no cursor report after a resize");
                    let placement = old.refit(self.size, self.height);
                    (placement, placement.area.y, 0)
                }
            };
        execute!(
            self.term.backend_mut(),
            MoveTo(0, clear_from),
            Clear(ClearType::FromCursorDown)
        )?;
        feed(self.sink, feeds)?;
        self.inline = Some(placement);
        self.placed_for = self.size;
        Ok(())
    }

    /// `f`: switch between inline and full-screen. The first switch to
    /// inline asks for the cursor. When the terminal does not answer, the
    /// screen stays full-screen and the error says why.
    pub fn toggle(&mut self) -> io::Result<()> {
        if self.mode == ScreenMode::Inline {
            execute!(self.term.backend_mut(), EnterAlternateScreen)?;
            self.mode = ScreenMode::Fullscreen;
            return self.term.resize(self.area());
        }
        execute!(self.term.backend_mut(), LeaveAlternateScreen)?;
        match self.inline {
            None => match reserve(self.sink, self.size, self.height) {
                Ok(placement) => {
                    self.inline = Some(placement);
                    self.placed_for = self.size;
                }
                Err(error) => {
                    execute!(self.term.backend_mut(), EnterAlternateScreen)?;
                    self.term.resize(self.area())?;
                    return Err(error);
                }
            },
            Some(_) if self.placed_for != self.size => self.reanchor()?,
            Some(_) => {}
        }
        self.mode = ScreenMode::Inline;
        self.term.resize(self.area())
    }

    /// Put the terminal back: mouse capture off, the alternate screen left,
    /// the inline area cleared with the cursor where it was, raw mode off.
    ///
    /// Capture goes off and pending input is drained while still raw. In the
    /// other order, mouse movement during quit put SGR report fragments
    /// (`35;24;9M…`) on the shell's line. Each drain read waits
    /// [`DRAIN_POLL`], because a report can arrive just after the capture-off
    /// sequence, and the drain stops at [`DRAIN_BUDGET`].
    pub fn close(mut self) -> io::Result<()> {
        let result = self.leave();
        drain_pending_input();
        result.and(disable_raw_mode())
    }

    fn leave(&mut self) -> io::Result<()> {
        execute!(self.term.backend_mut(), DisableMouseCapture)?;
        if self.mode == ScreenMode::Fullscreen {
            execute!(self.term.backend_mut(), LeaveAlternateScreen)?;
        }
        if let Some(inline::Placement { area, cursor }) = self.exit_placement() {
            execute!(
                self.term.backend_mut(),
                MoveTo(0, area.y),
                Clear(ClearType::FromCursorDown),
                MoveTo(cursor.x, cursor.y)
            )?;
        }
        self.term.show_cursor()
    }

    /// Where the inline area is on the way out. After a resize it was not
    /// placed for, the screen has reflowed, so the cursor is asked for: it
    /// rests on the area's top row, parked there by [`Screen::draw`] and put
    /// back there by leaving the alternate screen.
    fn exit_placement(&self) -> Option<inline::Placement> {
        let placement = self.inline?;
        let size = terminal_size().unwrap_or(self.size);
        if size == self.placed_for {
            return Some(placement);
        }
        Some(match cursor_query::position(self.sink, CURSOR_REPLY_WAIT) {
            Ok(top) => placement.at_top(top.y, size.width),
            Err(error) => {
                tracing::warn!(%error, "inline area: no cursor report on the way out");
                placement.refit(size, self.height)
            }
        })
    }
}

fn terminal_size() -> io::Result<Size> {
    crossterm::terminal::size().map(|(width, height)| Size::new(width, height))
}

fn area_for(mode: ScreenMode, inline: Option<inline::Placement>, size: Size) -> Rect {
    match (mode, inline) {
        (ScreenMode::Inline, Some(placement)) => placement.area,
        _ => Rect::new(0, 0, size.width, size.height),
    }
}

/// Ask for the cursor, then feed lines so the inline area fits below it.
fn reserve(sink: Sink, size: Size, height: Height) -> io::Result<inline::Placement> {
    let cursor = cursor_query::position(sink, CURSOR_REPLY_WAIT)?;
    let (placement, feeds) = inline::place(cursor, size, height);
    feed(sink, feeds)?;
    Ok(placement)
}

/// Write `count` line feeds at the cursor. At the bottom row each one
/// scrolls the screen up a row.
fn feed(sink: Sink, count: u16) -> io::Result<()> {
    let mut writer = sink.writer();
    writer.write_all(&b"\n".repeat(usize::from(count)))?;
    writer.flush()
}

/// How long one drain poll waits for a report still in transit. Long
/// enough to cover an emulator's turnaround, short enough to be invisible
/// on the way out.
const DRAIN_POLL: Duration = Duration::from_millis(25);

/// The drain's total budget. Quitting is not allowed to become a wait,
/// however much the terminal has to say.
const DRAIN_BUDGET: Duration = Duration::from_millis(250);

/// Read and discard input until a poll comes back empty or the budget runs
/// out. See [`Screen::close`] for why the wait exists.
fn drain_pending_input() {
    let started = Instant::now();
    while let Some(timeout) = drain_poll_timeout(started.elapsed()) {
        match crossterm::event::poll(timeout) {
            Ok(true) => {
                let _ = crossterm::event::read();
            }
            // Empty (the drain is done) or no terminal to poll at all.
            _ => return,
        }
    }
}

/// How long the next drain poll may block: at most [`DRAIN_POLL`], and
/// never past what is left of [`DRAIN_BUDGET`]. `None` once the budget is
/// spent, which is what bounds [`drain_pending_input`]'s loop.
fn drain_poll_timeout(elapsed: Duration) -> Option<Duration> {
    let left = DRAIN_BUDGET.checked_sub(elapsed)?;
    if left.is_zero() {
        return None;
    }
    Some(left.min(DRAIN_POLL))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The drain's bound, which is the half no terminal test can check:
    /// every poll is short, and the sum of them cannot exceed the budget,
    /// so `Screen::close` returns even against a terminal that never goes quiet.
    #[test]
    fn the_drain_is_bounded_by_its_budget() {
        assert_eq!(drain_poll_timeout(Duration::ZERO), Some(DRAIN_POLL));
        assert_eq!(
            drain_poll_timeout(DRAIN_BUDGET - DRAIN_POLL * 2),
            Some(DRAIN_POLL),
            "a poll well inside the budget gets a full slice"
        );
        assert_eq!(
            drain_poll_timeout(DRAIN_BUDGET - Duration::from_millis(10)),
            Some(Duration::from_millis(10)),
            "the last poll is trimmed to what is left, never rounded up"
        );
        assert_eq!(
            drain_poll_timeout(DRAIN_BUDGET),
            None,
            "a spent budget ends the loop"
        );
        assert_eq!(
            drain_poll_timeout(DRAIN_BUDGET * 4),
            None,
            "and an overrun does not wrap around into another slice"
        );
    }
}
