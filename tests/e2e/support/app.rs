//! Common ways to start the app for a journey.

use std::process::{Command, Output, Stdio};

use super::{
    sandbox::{Sandbox, StoredToken, free_port, standard_config},
    spotify::SpotifyFixture,
    spotifyd::FakeSpotifyd,
    terminal::Terminal,
};

/// The first track the fake Spotifyd plays.
pub const NOW_PLAYING: &str = "Signal Fires";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Daemon {
    Active,
    Inactive,
    Absent,
}

pub struct Options {
    pub open_home: bool,
    pub daemon: Daemon,
    pub extra_config: &'static str,
    pub rows: u16,
    pub cols: u16,
    /// Runs just before the binary starts, to set up failures it should meet.
    pub prepare: fn(&mut Sandbox, &SpotifyFixture),
}

impl Default for Options {
    fn default() -> Self {
        Self {
            open_home: false,
            daemon: Daemon::Active,
            extra_config: "",
            rows: 30,
            cols: 100,
            prepare: |_, _| {},
        }
    }
}

/// A running app and the stand-ins around it. Fields drop in order, so the
/// terminal records its last screen before the sandbox is removed.
pub struct App {
    pub tui: Terminal,
    pub daemon: Option<FakeSpotifyd>,
    pub fixture: SpotifyFixture,
    pub sandbox: Sandbox,
}

impl App {
    /// Starts the app as a user who completed setup earlier: catalogue access
    /// is configured and a valid token is cached.
    pub fn signed_in(name: &str, options: Options) -> Self {
        let mut sandbox = Sandbox::new(name);
        let fixture = SpotifyFixture::start(&mut sandbox);
        let daemon = match options.daemon {
            Daemon::Active => Some(FakeSpotifyd::start(&sandbox)),
            Daemon::Inactive => Some(FakeSpotifyd::start_inactive(&sandbox)),
            Daemon::Absent => None,
        };
        sandbox.write_config(&format!(
            "{}{}",
            standard_config(free_port(), options.open_home),
            options.extra_config
        ));
        let (access, refresh) = fixture.issue_session();
        sandbox.write_token(&StoredToken::valid(&access, &refresh));
        (options.prepare)(&mut sandbox, &fixture);
        let tui = Terminal::spawn_sized(&sandbox, &[], options.rows, options.cols);
        Self {
            tui,
            daemon,
            fixture,
            sandbox,
        }
    }

    pub fn daemon(&self) -> &FakeSpotifyd {
        self.daemon.as_ref().expect("this journey runs a Spotifyd")
    }

    pub fn daemon_mut(&mut self) -> &mut FakeSpotifyd {
        self.daemon.as_mut().expect("this journey runs a Spotifyd")
    }

    pub fn wait_for_player(&self) -> String {
        self.tui
            .wait_for_all(&[NOW_PLAYING, "The Lanterns", "PLAYING"])
    }
}

/// Runs the binary without a terminal, for commands that print and exit.
pub fn run_cli(sandbox: &Sandbox, arguments: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_spotify-tui"));
    command
        .args(arguments)
        .env_clear()
        .current_dir(sandbox.root())
        .stdin(Stdio::null());
    for (key, value) in sandbox.env() {
        command.env(key, value);
    }
    command.output().expect("spotify-tui should run")
}

/// The call the platform's service manager stand-in receives when the app
/// makes sure Spotifyd is running.
pub fn lifecycle_call(restart: bool) -> String {
    #[cfg(target_os = "linux")]
    {
        let verb = if restart { "restart" } else { "start" };
        format!("systemctl --user {verb} spotifyd.service")
    }
    #[cfg(target_os = "macos")]
    {
        let uid = Command::new("id")
            .arg("-u")
            .output()
            .expect("id should run");
        let uid = String::from_utf8_lossy(&uid.stdout).trim().to_owned();
        let flag = if restart { " -k" } else { "" };
        format!("launchctl kickstart{flag} gui/{uid}/io.github.kylescudder.spotifyd")
    }
}
