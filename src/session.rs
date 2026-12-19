//! One running program: its pty, its character grid, and the thread between.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{self, Term};
use alacritty_terminal::tty::{self, Shell};
use alacritty_terminal::vte::ansi::CursorStyle;
use winit::event_loop::EventLoopProxy;

use crate::app::Wake;
use crate::config::Config;
use crate::layout::Layout;

pub type SessionId = u64;

/// Where a session's events go: to the window, or to a snapshot being taken.
#[derive(Clone)]
pub enum Sink {
    Window(EventLoopProxy<Wake>),
    Channel(Sender<Event>),
}

#[derive(Clone)]
pub struct Listener {
    id: SessionId,
    sink: Sink,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        // Both fail only when the receiver has gone, and then nobody is
        // waiting for the event.
        match &self.sink {
            Sink::Window(proxy) => drop(proxy.send_event(Wake::Session(self.id, event))),
            Sink::Channel(tx) => drop(tx.send(event)),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Size {
    pub cols: usize,
    pub rows: usize,
    pub cell: (f32, f32),
}

impl Size {
    pub fn of(layout: &Layout) -> Self {
        Self { cols: layout.cols, rows: layout.rows, cell: layout.cell }
    }

    pub fn window(self) -> WindowSize {
        let fit = |v: usize| v.min(u16::MAX as usize) as u16;
        WindowSize {
            num_lines: fit(self.rows),
            num_cols: fit(self.cols),
            cell_width: self.cell.0 as u16,
            cell_height: self.cell.1 as u16,
        }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.cols
    }
}

/// What to run, and where. No program means the user's shell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Command {
    pub argv: Vec<String>,
    pub dir: Option<PathBuf>,
    /// Leave the last screen up after the program ends.
    pub hold: bool,
}

pub struct Session {
    pub id: SessionId,
    pub term: Arc<FairMutex<Term<Listener>>>,
    pub title: String,
    pub hold: bool,
    pub ended: bool,
    /// The bell has rung since this tab was last looked at.
    pub rang: bool,
    to_pty: EventLoopSender,
    pid: u32,
}

impl Session {
    pub fn spawn(id: SessionId, command: &Command, config: &Config, size: Size, sink: Sink) -> io::Result<Self> {
        let argv = if command.argv.is_empty() { &config.terminal.shell } else { &command.argv };
        let shell = argv.split_first().map(|(program, args)| Shell::new(program.clone(), args.to_vec()));
        let title = argv.first().map_or_else(
            || std::env::var("SHELL").map(|s| base_name(&s)).unwrap_or_else(|_| "shell".into()),
            |p| base_name(p),
        );
        let env = HashMap::from([
            ("TERM".to_string(), "xterm-256color".to_string()),
            ("COLORTERM".to_string(), "truecolor".to_string()),
            ("TERM_PROGRAM".to_string(), "dysterm".to_string()),
            ("TERM_PROGRAM_VERSION".to_string(), env!("CARGO_PKG_VERSION").to_string()),
        ]);
        let options = tty::Options {
            shell,
            working_directory: command.dir.clone().filter(|d| d.is_dir()),
            drain_on_exit: true,
            env,
        };

        let pty = tty::new(&options, size.window(), id)?;
        let pid = pty.child().id();
        let listener = Listener { id, sink };
        let term = Term::new(term_config(config), &size, listener.clone());
        let term = Arc::new(FairMutex::new(term));
        let event_loop = EventLoop::new(term.clone(), listener, pty, true, false)?;
        let to_pty = event_loop.channel();
        event_loop.spawn();
        Ok(Self { id, term, title, hold: command.hold, ended: false, rang: false, to_pty, pid })
    }

    pub fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let bytes = bytes.into();
        if !self.ended && !bytes.is_empty() {
            let _ = self.to_pty.send(Msg::Input(bytes));
        }
    }

    pub fn resize(&self, size: Size) {
        {
            let mut term = self.term.lock();
            if term.columns() == size.cols && term.screen_lines() == size.rows {
                return;
            }
            term.resize(size);
        }
        let _ = self.to_pty.send(Msg::Resize(size.window()));
    }

    pub fn reconfigure(&self, config: &Config) {
        self.term.lock().set_options(term_config(config));
    }

    /// The directory the shell is in now, for opening a tab beside it.
    pub fn dir(&self) -> Option<PathBuf> {
        std::fs::read_link(format!("/proc/{}/cwd", self.pid)).ok()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // The reader thread hangs up on the program as it stops.
        let _ = self.to_pty.send(Msg::Shutdown);
    }
}

fn term_config(config: &Config) -> term::Config {
    term::Config {
        scrolling_history: config.terminal.scrollback.min(1_000_000),
        default_cursor_style: CursorStyle { shape: config.terminal.cursor.shape(), blinking: config.terminal.blink },
        // Programs may set the clipboard, but not read it.
        osc52: term::Osc52::OnlyCopy,
        ..Default::default()
    }
}

fn base_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}
