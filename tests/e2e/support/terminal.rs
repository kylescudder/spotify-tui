//! Runs the real `spotify-tui` binary in a pseudo-terminal and reads its screen
//! the way a terminal emulator would.

use std::{
    ffi::OsStr,
    fs,
    io::{Read, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use super::sandbox::Sandbox;

pub const WAIT: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(20);
static LAUNCHES: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy)]
pub enum Key {
    Enter,
    Escape,
    Up,
    Down,
    Left,
    Right,
    CtrlC,
}

impl Key {
    const fn bytes(self) -> &'static [u8] {
        match self {
            Self::Enter => b"\r",
            Self::Escape => b"\x1b",
            Self::Up => b"\x1b[A",
            Self::Down => b"\x1b[B",
            Self::Right => b"\x1b[C",
            Self::Left => b"\x1b[D",
            Self::CtrlC => b"\x03",
        }
    }
}

pub struct Terminal {
    child: Box<dyn Child + Send + Sync>,
    master: Box<dyn MasterPty + Send>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    parser: Arc<Mutex<vt100::Parser>>,
    output: Arc<Mutex<Vec<u8>>>,
    reader: Option<JoinHandle<()>>,
    artifacts: PathBuf,
    exit_code: Option<u32>,
}

impl Terminal {
    pub fn spawn(sandbox: &Sandbox, arguments: &[&str]) -> Self {
        Self::spawn_sized(sandbox, arguments, 30, 100)
    }

    pub fn spawn_sized(sandbox: &Sandbox, arguments: &[&str], rows: u16, cols: u16) -> Self {
        let pty = native_pty_system()
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("a pseudo-terminal should open");
        let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_spotify-tui"));
        command.args(arguments);
        command.env_clear();
        for (key, value) in sandbox.env() {
            command.env(key, value);
        }
        command.cwd(sandbox.root());
        let child = pty
            .slave
            .spawn_command(command)
            .expect("spotify-tui should start in the pseudo-terminal");
        drop(pty.slave);

        let parser = Arc::new(Mutex::new(vt100::Parser::new(
            non_zero(rows),
            non_zero(cols),
            0,
        )));
        let output = Arc::new(Mutex::new(Vec::new()));
        let mut reader = pty
            .master
            .try_clone_reader()
            .expect("the terminal output should be readable");
        let writer = Arc::new(Mutex::new(
            pty.master
                .take_writer()
                .expect("the terminal input should be writable"),
        ));
        let reader = {
            let parser = Arc::clone(&parser);
            let output = Arc::clone(&output);
            let writer = Arc::clone(&writer);
            thread::spawn(move || {
                let mut buffer = [0; 8192];
                let mut carry = Vec::new();
                loop {
                    match reader.read(&mut buffer) {
                        Ok(0) | Err(_) => break,
                        Ok(count) => {
                            let bytes = &buffer[..count];
                            output.lock().expect("output lock").extend_from_slice(bytes);
                            parser.lock().expect("parser lock").process(bytes);
                            let replies = query_replies(&mut carry, bytes);
                            if !replies.is_empty() {
                                let mut writer = writer.lock().expect("writer lock");
                                let _ = writer.write_all(&replies);
                                let _ = writer.flush();
                            }
                        }
                    }
                }
            })
        };

        Self {
            child,
            master: pty.master,
            writer,
            parser,
            output,
            reader: Some(reader),
            artifacts: sandbox.artifact_path(&format!(
                "terminal-{}",
                LAUNCHES.fetch_add(1, Ordering::Relaxed)
            )),
            exit_code: None,
        }
    }

    /// The visible screen, one line per row with trailing spaces removed.
    pub fn screen(&self) -> String {
        self.parser.lock().expect("parser lock").screen().contents()
    }

    pub fn raw_output(&self) -> Vec<u8> {
        self.output.lock().expect("output lock").clone()
    }

    pub fn is_on_alternate_screen(&self) -> bool {
        self.parser
            .lock()
            .expect("parser lock")
            .screen()
            .alternate_screen()
    }

    /// Waits until `predicate` accepts the screen and returns that screen.
    pub fn wait_until(&self, description: &str, predicate: impl Fn(&str) -> bool) -> String {
        let deadline = Instant::now() + WAIT;
        loop {
            let screen = self.screen();
            if predicate(&screen) {
                return screen;
            }
            assert!(
                Instant::now() < deadline,
                "timed out after {WAIT:?} waiting for {description}; the screen was:\n{screen}"
            );
            thread::sleep(POLL);
        }
    }

    pub fn wait_for_text(&self, text: &str) -> String {
        self.wait_until(&format!("{text:?} on screen"), |screen| {
            screen.contains(text)
        })
    }

    pub fn wait_for_all(&self, texts: &[&str]) -> String {
        self.wait_until(&format!("all of {texts:?} on screen"), |screen| {
            texts.iter().all(|text| screen.contains(text))
        })
    }

    pub fn wait_for_absence(&self, text: &str) -> String {
        self.wait_until(&format!("{text:?} to leave the screen"), |screen| {
            !screen.contains(text)
        })
    }

    pub fn type_text(&mut self, text: &str) {
        for character in text.chars() {
            let mut buffer = [0; 4];
            self.write(character.encode_utf8(&mut buffer).as_bytes());
        }
    }

    pub fn press(&mut self, key: Key) {
        self.write(key.bytes());
        // A lone escape byte followed at once by more input reads as Alt+key.
        if matches!(key, Key::Escape) {
            thread::sleep(Duration::from_millis(60));
        }
    }

    /// Sends text as a bracketed paste, as terminals do for a paste.
    pub fn paste(&mut self, text: &str) {
        self.write(b"\x1b[200~");
        self.write(text.as_bytes());
        self.write(b"\x1b[201~");
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        self.parser
            .lock()
            .expect("parser lock")
            .screen_mut()
            .set_size(non_zero(rows), non_zero(cols));
        self.master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("the pseudo-terminal should resize");
    }

    /// Waits for the process to exit and returns its exit code.
    pub fn wait_for_exit(&mut self) -> u32 {
        let deadline = Instant::now() + WAIT;
        loop {
            if let Some(status) = self
                .child
                .try_wait()
                .expect("child status should be readable")
            {
                let code = status.exit_code();
                self.exit_code = Some(code);
                // The reader stops once the process has closed the terminal.
                if let Some(reader) = self.reader.take() {
                    let finish = Instant::now() + Duration::from_secs(2);
                    while !reader.is_finished() && Instant::now() < finish {
                        thread::sleep(POLL);
                    }
                    if reader.is_finished() {
                        let _ = reader.join();
                    }
                }
                return code;
            }
            assert!(
                Instant::now() < deadline,
                "spotify-tui did not exit within {WAIT:?}; the screen was:\n{}",
                self.screen()
            );
            thread::sleep(POLL);
        }
    }

    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut writer = self.writer.lock().expect("writer lock");
        writer
            .write_all(bytes)
            .and_then(|()| writer.flush())
            .expect("input should reach spotify-tui");
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if self.exit_code.is_none() && matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        let _ = fs::create_dir_all(&self.artifacts);
        let _ = fs::write(self.artifacts.join("screen.txt"), self.screen());
        let _ = fs::write(self.artifacts.join("output.ansi"), self.raw_output());
        if let Some(code) = self.exit_code {
            let _ = fs::write(self.artifacts.join("exit-code.txt"), code.to_string());
        }
    }
}

/// Terminal queries and the replies a text-only terminal gives them.
///
/// At startup the app asks the terminal which graphics it supports and waits
/// for the answers. A real terminal always replies to these; without replies
/// the app would read the user's first keystrokes as the answer. The harness
/// answers as a terminal without Kitty or Sixel graphics, so artwork falls
/// back to text blocks as it would in such a terminal.
const QUERY_REPLIES: &[(&[u8], &[u8])] = &[
    (b"\x1b[c", b"\x1b[?62;22c"),
    (b"\x1b[0c", b"\x1b[?62;22c"),
    (b"\x1b[5n", b"\x1b[0n"),
    (b"\x1b[6n", b"\x1b[1;1R"),
    (b"\x1b[16t", b"\x1b[6;16;8t"),
    (b"\x1b[14t", b"\x1b[4;480;800t"),
];

fn query_replies(carry: &mut Vec<u8>, bytes: &[u8]) -> Vec<u8> {
    let mut combined = std::mem::take(carry);
    let fresh_from = combined.len();
    combined.extend_from_slice(bytes);
    let mut found = Vec::new();
    for (query, reply) in QUERY_REPLIES {
        let mut start = 0;
        while let Some(offset) = combined[start..]
            .windows(query.len())
            .position(|window| window == *query)
        {
            let at = start + offset;
            // Only answer queries that end in the bytes just read, so a query
            // split across two reads is answered exactly once.
            if at + query.len() > fresh_from {
                found.push((at, *reply));
            }
            start = at + 1;
        }
    }
    found.sort_by_key(|(at, _)| *at);
    let keep = combined.len().saturating_sub(8);
    *carry = combined[keep..].to_vec();
    found
        .into_iter()
        .flat_map(|(_, reply)| reply.iter().copied())
        .collect()
}

fn non_zero(value: u16) -> std::num::NonZero<u16> {
    std::num::NonZero::new(value).expect("terminal dimensions are not zero")
}

/// Whether the raw output contains `sequence`, such as a terminal mode change.
pub fn output_contains(output: &[u8], sequence: impl AsRef<OsStr>) -> bool {
    let needle = sequence.as_ref().as_encoded_bytes();
    output.windows(needle.len()).any(|window| window == needle)
}
