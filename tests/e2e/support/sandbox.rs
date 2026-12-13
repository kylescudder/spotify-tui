//! A throwaway home for one run of the real binary.
//!
//! Every path the app reads or writes points inside a temporary directory, and
//! every outside program it may start (service managers, `spotifyd`, the web
//! browser, `pkill`) is a recording stand-in placed first on `PATH`. Spotify's
//! addresses point at a closed loopback port until a fixture is attached, so a
//! test can never reach real Spotify, the user's services or their files.

use std::{
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const CLIENT_ID: &str = "e2e-client-id";
pub const REDIRECT_URI_PATH: &str = "/callback";
pub const DEVICE_NAME: &str = "spotify-tui-e2e";
pub const AUTHORIZATION_VERSION: u32 = 5;

/// Programs the app may start. Each is replaced by a script that records its
/// arguments and exits with a status the test chooses.
const STAND_INS: &[&str] = &[
    "spotifyd",
    "systemctl",
    "systemd-run",
    "launchctl",
    "brew",
    "pkill",
];
const BROWSERS: &[&str] = &["open", "xdg-open"];

/// No service listens here: a request that escapes a fixture fails quickly.
const CLOSED_LOOPBACK: &str = "http://127.0.0.1:9/";

pub struct Sandbox {
    /// Linux desktops always have a session bus; Spotifyd may or may not be
    /// on it.
    #[cfg(target_os = "linux")]
    bus: super::mpris::PrivateBus,
    name: String,
    root: PathBuf,
    bin: PathBuf,
    env: Vec<(OsString, OsString)>,
}

impl Sandbox {
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = env::temp_dir().join(format!(
            "spotify-tui-e2e-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            name
        ));
        let _ = fs::remove_dir_all(&root);
        let bin = root.join("bin");
        for directory in [
            &bin,
            &root.join("home"),
            &root.join("config"),
            &root.join("state"),
            &root.join("data"),
            &root.join("cache"),
            &root.join("artifacts"),
        ] {
            fs::create_dir_all(directory).expect("sandbox directory should be created");
        }

        let mut sandbox = Self {
            #[cfg(target_os = "linux")]
            bus: super::mpris::PrivateBus::start(),
            name: name.to_owned(),
            root,
            bin,
            env: Vec::new(),
        };
        for name in STAND_INS {
            sandbox.write_stand_in(name, false);
        }
        for name in BROWSERS {
            sandbox.write_stand_in(name, true);
        }
        fs::write(
            sandbox.spotifyd_config_path(),
            format!("[global]\ndevice_name = \"{DEVICE_NAME}\"\n"),
        )
        .expect("Spotifyd config should be written");

        let path = env::var_os("PATH").unwrap_or_default();
        let mut search_path = OsString::from(&sandbox.bin);
        search_path.push(":");
        search_path.push(path);
        let stand_in = |name: &str| sandbox.bin.join(name).into_os_string();
        let defaults = [
            ("PATH", search_path),
            ("HOME", sandbox.root.join("home").into_os_string()),
            (
                "XDG_CONFIG_HOME",
                sandbox.root.join("config").into_os_string(),
            ),
            (
                "XDG_STATE_HOME",
                sandbox.root.join("state").into_os_string(),
            ),
            ("XDG_DATA_HOME", sandbox.root.join("data").into_os_string()),
            (
                "XDG_CACHE_HOME",
                sandbox.root.join("cache").into_os_string(),
            ),
            ("TMPDIR", env::temp_dir().into_os_string()),
            ("TERM", OsString::from("xterm-256color")),
            ("SPOTIFY_TUI_SPOTIFYD", stand_in("spotifyd")),
            (
                "SPOTIFY_TUI_SPOTIFYD_CONFIG",
                sandbox.spotifyd_config_path().into_os_string(),
            ),
            ("SPOTIFY_TUI_SYSTEMCTL", stand_in("systemctl")),
            ("SPOTIFY_TUI_SYSTEMD_RUN", stand_in("systemd-run")),
            ("SPOTIFY_TUI_LAUNCHCTL", stand_in("launchctl")),
            ("SPOTIFY_TUI_BREW", stand_in("brew")),
            (
                "SPOTIFY_TUI_CONTROL_ADDRESS_FILE",
                sandbox.control_address_path().into_os_string(),
            ),
            (
                "SPOTIFY_TUI_CONTROL_TOKEN_FILE",
                sandbox.control_token_path().into_os_string(),
            ),
            ("SPOTIFY_TUI_API_BASE_URL", OsString::from(CLOSED_LOOPBACK)),
            (
                "SPOTIFY_TUI_ACCOUNTS_BASE_URL",
                OsString::from(CLOSED_LOOPBACK),
            ),
        ];
        for (key, value) in defaults {
            sandbox.set_env(key, value);
        }
        #[cfg(target_os = "linux")]
        sandbox.set_env("DBUS_SESSION_BUS_ADDRESS", sandbox.bus.address.clone());
        sandbox
    }

    #[cfg(target_os = "linux")]
    pub fn session_bus_address(&self) -> String {
        self.bus.address.clone()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Files written here are kept as evidence when the test fails.
    pub fn artifact_path(&self, name: &str) -> PathBuf {
        self.root.join("artifacts").join(name)
    }

    pub fn set_env(&mut self, key: &str, value: impl Into<OsString>) {
        let key = OsString::from(key);
        let value = value.into();
        match self.env.iter_mut().find(|(existing, _)| *existing == key) {
            Some(entry) => entry.1 = value,
            None => self.env.push((key, value)),
        }
    }

    pub fn env(&self) -> &[(OsString, OsString)] {
        &self.env
    }

    /// The default config location under `XDG_CONFIG_HOME`, as a user without
    /// `SPOTIFY_TUI_CONFIG` would have.
    pub fn config_path(&self) -> PathBuf {
        self.root
            .join("config")
            .join("spotify-tui")
            .join("config.toml")
    }

    pub fn spotifyd_config_path(&self) -> PathBuf {
        self.root.join("spotifyd.conf")
    }

    pub fn control_address_path(&self) -> PathBuf {
        self.root.join("data").join("spotifyd-control-address")
    }

    pub fn control_token_path(&self) -> PathBuf {
        self.root.join("data").join("spotifyd-control-token")
    }

    pub fn token_path(&self) -> PathBuf {
        self.root
            .join("state")
            .join("spotify-tui")
            .join("spotify-api-token.json")
    }

    pub fn write_config(&self, contents: &str) {
        let path = self.config_path();
        fs::create_dir_all(path.parent().expect("config has a parent"))
            .expect("config directory should be created");
        fs::write(path, contents).expect("config should be written");
    }

    pub fn read_config(&self) -> String {
        fs::read_to_string(self.config_path()).expect("config should be readable")
    }

    /// A config with catalogue access set up and Home closed, so startup makes
    /// no catalogue request unless a test asks for one.
    pub fn write_standard_config(&self, redirect_port: u16) {
        self.write_config(&standard_config(redirect_port, false));
    }

    pub fn write_token(&self, token: &StoredToken) {
        let path = self.token_path();
        fs::create_dir_all(path.parent().expect("token has a parent"))
            .expect("token directory should be created");
        fs::write(&path, token.to_json()).expect("token should be written");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
                .expect("token permissions should be set");
        }
    }

    pub fn read_token(&self) -> serde_json::Value {
        let bytes = fs::read(self.token_path()).expect("token should be readable");
        serde_json::from_slice(&bytes).expect("token should be JSON")
    }

    /// Every stand-in call so far, one line each: the program name followed by
    /// its arguments.
    pub fn stand_in_calls(&self) -> Vec<String> {
        fs::read_to_string(self.bin.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub fn wait_for_stand_in_call(&self, expected: &str, timeout: Duration) -> Vec<String> {
        let deadline = Instant::now() + timeout;
        loop {
            let calls = self.stand_in_calls();
            if calls.iter().any(|call| call == expected) {
                return calls;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for stand-in call {expected:?}; calls were {calls:#?}"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Makes a stand-in exit with `code` and print `stderr`, as a failing
    /// service manager or Spotifyd would.
    pub fn fail_stand_in(&self, name: &str, code: u8, stderr: &str) {
        fs::write(self.bin.join(format!("{name}.exit")), code.to_string())
            .expect("stand-in status should be written");
        fs::write(self.bin.join(format!("{name}.stderr")), stderr)
            .expect("stand-in stderr should be written");
    }

    /// The browser stand-in follows the authorization URL, as a user approving
    /// access in their browser would, instead of only recording it.
    pub fn browser_follows_links(&self) {
        // Without curl the stand-in cannot follow the link and the journey
        // would only time out, so say what is missing up front.
        let curl = Command::new("curl")
            .arg("--version")
            .env_clear()
            .envs(self.env.iter().cloned())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        assert!(
            curl.is_ok_and(|status| status.success()),
            "curl must be installed: the browser stand-in uses it to follow the authorization link"
        );
        fs::write(self.bin.join("browser.follow"), "")
            .expect("browser behaviour should be written");
    }

    fn write_stand_in(&self, name: &str, browser: bool) {
        let bin = shell_quote(&self.bin);
        let follow = if browser {
            format!(
                "if [ -f {bin}/browser.follow ]; then\n  curl --silent --show-error --location --max-time 10 --output /dev/null \"$1\" >>{bin}/browser.log 2>&1\nfi\n"
            )
        } else {
            String::new()
        };
        let script = format!(
            "#!/bin/sh\n\
             line='{name}'\n\
             for argument in \"$@\"; do line=\"$line $argument\"; done\n\
             printf '%s\\n' \"$line\" >>{bin}/calls.log\n\
             {follow}\
             if [ -f {bin}/{name}.stderr ]; then cat {bin}/{name}.stderr >&2; fi\n\
             if [ -f {bin}/{name}.exit ]; then exit \"$(cat {bin}/{name}.exit)\"; fi\n\
             exit 0\n"
        );
        let path = self.bin.join(name);
        fs::write(&path, script).expect("stand-in should be written");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
                .expect("stand-in should be executable");
        }
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let keep = thread::panicking() || env::var_os("E2E_KEEP_ARTIFACTS").is_some();
        if keep {
            let destination = artifact_root().join(&self.name);
            let _ = fs::remove_dir_all(&destination);
            if fs::create_dir_all(&destination).is_ok() {
                copy_files(&self.root.join("artifacts"), &destination);
                for (source, name) in [
                    (self.bin.join("calls.log"), "stand-in-calls.log"),
                    (self.bin.join("browser.log"), "browser.log"),
                    (self.config_path(), "config.toml"),
                ] {
                    let _ = fs::copy(source, destination.join(name));
                }
                if thread::panicking() {
                    eprintln!("e2e artifacts kept in {}", destination.display());
                }
            }
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// `E2E_ARTIFACT_DIR`, or an ignored folder under Cargo's target directory.
pub fn artifact_root() -> PathBuf {
    env::var_os("E2E_ARTIFACT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("e2e-artifacts"))
}

fn copy_files(from: &Path, to: &Path) {
    let Ok(entries) = fs::read_dir(from) else {
        return;
    };
    for entry in entries.flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            let _ = fs::create_dir_all(&target);
            copy_files(&entry.path(), &target);
        } else {
            let _ = fs::copy(entry.path(), target);
        }
    }
}

fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

pub fn standard_config(redirect_port: u16, open_home: bool) -> String {
    format!(
        "version = 1\n\
         \n\
         [spotify_api]\n\
         client_id = \"{CLIENT_ID}\"\n\
         redirect_uri = \"http://127.0.0.1:{redirect_port}{REDIRECT_URI_PATH}\"\n\
         \n\
         [home]\n\
         open_on_startup = {open_home}\n"
    )
}

/// A free loopback port, for the OAuth callback the app listens on.
pub fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .map(|address| address.port())
        .expect("a free loopback port should be available")
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// The catalogue token file the app keeps, in its on-disk format.
#[derive(Debug, Clone)]
pub struct StoredToken {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
    pub authorization_version: u32,
    pub client_id: String,
}

impl StoredToken {
    pub fn valid(access_token: &str, refresh_token: &str) -> Self {
        Self {
            access_token: access_token.to_owned(),
            refresh_token: refresh_token.to_owned(),
            expires_at: unix_now() + 3600,
            authorization_version: AUTHORIZATION_VERSION,
            client_id: CLIENT_ID.to_owned(),
        }
    }

    pub fn expired(mut self) -> Self {
        self.expires_at = unix_now().saturating_sub(60);
        self
    }

    fn to_json(&self) -> String {
        serde_json::json!({
            "access_token": self.access_token,
            "refresh_token": self.refresh_token,
            "expires_at": self.expires_at,
            "authorization_version": self.authorization_version,
            "client_id": self.client_id,
        })
        .to_string()
    }
}
