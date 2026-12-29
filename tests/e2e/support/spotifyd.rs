//! A stand-in for the Spotifyd daemon, reached the same way the app reaches
//! the real one.
//!
//! It speaks the patched daemon's authenticated loopback control protocol on
//! every platform (queue editing always uses it, and on macOS it carries
//! playback too). On Linux it also owns process-unique MPRIS and
//! `rs.spotifyd.Controls` names on a private session bus, so playback goes
//! through the app's real D-Bus adapter. Only Spotify's audio session is
//! missing: the stand-in records each command and updates its state as the
//! real daemon would.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use super::{sandbox::Sandbox, terminal::WAIT};

const CONTROL_TOKEN: &str = "e2e-control-token";

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_us: u64,
}

impl Track {
    pub fn new(id: &str, title: &str, artist: &str, album: &str) -> Self {
        Self {
            id: id.to_owned(),
            title: title.to_owned(),
            artist: artist.to_owned(),
            album: album.to_owned(),
            duration_us: 215_000_000,
        }
    }
}

pub fn playlist() -> Vec<Track> {
    vec![
        Track::new("trackone1", "Signal Fires", "The Lanterns", "Night Roads"),
        Track::new("tracktwo2", "Glass Harbour", "The Lanterns", "Night Roads"),
        Track::new("trackthree3", "Paper Moons", "The Lanterns", "Night Roads"),
    ]
}

#[derive(Debug, Clone)]
pub struct QueueItem {
    pub uri: String,
    pub name: String,
}

#[derive(Debug)]
pub(crate) struct PlayerState {
    pub(crate) active: bool,
    pub(crate) playing: bool,
    pub(crate) tracks: Vec<Track>,
    pub(crate) current: usize,
    pub(crate) position_us: u64,
    pub(crate) volume: f64,
    pub(crate) calls: Vec<String>,
    pub(crate) queue: Vec<QueueItem>,
    pub(crate) queue_revision: u64,
    pub(crate) refuse_next_queue_edit: bool,
}

impl PlayerState {
    pub(crate) fn track(&self) -> &Track {
        &self.tracks[self.current]
    }

    /// Applies a playback command the way Spotifyd would and records it.
    pub(crate) fn apply(&mut self, call: Call) {
        match &call {
            Call::Activate => self.active = true,
            Call::PlayPause => self.playing = !self.playing,
            Call::Next => {
                self.current = (self.current + 1) % self.tracks.len();
                self.position_us = 0;
            }
            Call::Previous => {
                self.current = self.current.checked_sub(1).unwrap_or(self.tracks.len() - 1);
                self.position_us = 0;
            }
            Call::Seek(offset) => {
                self.position_us = self.position_us.saturating_add_signed(*offset);
            }
            Call::SetVolume(volume) => self.volume = volume.clamp(0.0, 1.0),
            Call::OpenUri(_) => self.playing = true,
        }
        self.calls.push(call.to_string());
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Call {
    Activate,
    PlayPause,
    Next,
    Previous,
    Seek(i64),
    SetVolume(f64),
    OpenUri(String),
}

impl std::fmt::Display for Call {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Activate => formatter.write_str("Activate"),
            Self::PlayPause => formatter.write_str("PlayPause"),
            Self::Next => formatter.write_str("Next"),
            Self::Previous => formatter.write_str("Previous"),
            Self::Seek(offset) => write!(formatter, "Seek({offset})"),
            Self::SetVolume(volume) => write!(formatter, "SetVolume({volume:.2})"),
            Self::OpenUri(uri) => write!(formatter, "OpenUri({uri})"),
        }
    }
}

pub struct FakeSpotifyd {
    state: Arc<Mutex<PlayerState>>,
    control: Option<ControlServer>,
    #[cfg(target_os = "linux")]
    mpris: Option<super::mpris::MprisService>,
    address_file: PathBuf,
    token_file: PathBuf,
    artifact: PathBuf,
    instance: u32,
}

impl FakeSpotifyd {
    /// Starts an already-active daemon that is playing the first track.
    pub fn start(sandbox: &Sandbox) -> Self {
        Self::start_with(sandbox, true)
    }

    /// Starts a daemon with a Spotify session but no active player, as after a
    /// fresh login: the app has to activate it before it can be controlled.
    pub fn start_inactive(sandbox: &Sandbox) -> Self {
        Self::start_with(sandbox, false)
    }

    fn start_with(sandbox: &Sandbox, active: bool) -> Self {
        let state = Arc::new(Mutex::new(PlayerState {
            active,
            playing: true,
            tracks: playlist(),
            current: 0,
            position_us: 42_000_000,
            volume: 0.5,
            calls: Vec::new(),
            queue: Vec::new(),
            queue_revision: 1,
            refuse_next_queue_edit: false,
        }));
        #[cfg(target_os = "linux")]
        let mpris = Some(super::mpris::MprisService::start(
            Arc::clone(&state),
            4100,
            sandbox.session_bus_address(),
        ));
        let mut daemon = Self {
            state,
            control: None,
            #[cfg(target_os = "linux")]
            mpris,
            address_file: sandbox.control_address_path(),
            token_file: sandbox.control_token_path(),
            artifact: sandbox.artifact_path("spotifyd-calls.log"),
            instance: 4100,
        };
        daemon.start_control();
        daemon
    }

    /// The daemon exits: its bus names and control port disappear.
    pub fn stop(&mut self) {
        self.control.take();
        let _ = fs::remove_file(&self.address_file);
        #[cfg(target_os = "linux")]
        if let Some(mpris) = &self.mpris {
            mpris.stop();
        }
    }

    /// The daemon starts again as a new process: a new instance name on D-Bus
    /// and a new control port. Like the real daemon after a restart, it has a
    /// session but has to be activated again.
    pub fn restart(&mut self) {
        self.instance += 1;
        self.lock().active = false;
        self.start_control();
        #[cfg(target_os = "linux")]
        if let Some(mpris) = &self.mpris {
            mpris.start_instance(self.instance);
        }
    }

    pub fn calls(&self) -> Vec<String> {
        self.lock().calls.clone()
    }

    /// Waits until the daemon has received `call`, then returns every call.
    pub fn wait_for_call(&self, call: &str) -> Vec<String> {
        let deadline = Instant::now() + WAIT;
        loop {
            let calls = self.calls();
            if calls.iter().any(|existing| existing == call) {
                return calls;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for Spotifyd to receive {call}; it received {calls:?}"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn current_title(&self) -> String {
        self.lock().track().title.clone()
    }

    pub fn volume(&self) -> f64 {
        self.lock().volume
    }

    pub fn set_queue(&self, items: &[(&str, &str)]) {
        let mut state = self.lock();
        state.queue = items
            .iter()
            .map(|(uri, name)| QueueItem {
                uri: (*uri).to_owned(),
                name: (*name).to_owned(),
            })
            .collect();
        state.queue_revision += 1;
    }

    pub fn queue_names(&self) -> Vec<String> {
        self.lock()
            .queue
            .iter()
            .map(|item| item.name.clone())
            .collect()
    }

    /// The next queue edit is refused as stale, as when another client changed
    /// the queue first.
    pub fn refuse_next_queue_edit(&self) {
        self.lock().refuse_next_queue_edit = true;
    }

    /// Writes a control token the daemon will not accept.
    pub fn corrupt_control_token(&self) {
        fs::write(&self.token_file, "not-the-daemon-token\n").expect("token should be written");
    }

    /// Damages the published control address, as a half-written file would.
    pub fn corrupt_control_address(&self) {
        fs::write(&self.address_file, "\u{0}garbage:port").expect("address should be written");
    }

    /// Changes the playing track from the daemon's side, as when the user
    /// skips on another device or a track ends.
    pub fn change_track_externally(&self) {
        self.lock().apply(Call::Next);
        self.lock().calls.pop();
        #[cfg(target_os = "linux")]
        if let Some(mpris) = &self.mpris {
            mpris.notify_changed();
        }
    }

    fn start_control(&mut self) {
        let server = ControlServer::start(Arc::clone(&self.state));
        fs::create_dir_all(self.address_file.parent().expect("address has a parent"))
            .expect("data directory should be created");
        fs::write(&self.address_file, format!("{}\n", server.address))
            .expect("control address should be published");
        fs::write(&self.token_file, format!("{CONTROL_TOKEN}\n"))
            .expect("control token should be published");
        self.control = Some(server);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, PlayerState> {
        self.state.lock().expect("player state lock")
    }
}

impl Drop for FakeSpotifyd {
    fn drop(&mut self) {
        let _ = fs::write(&self.artifact, self.calls().join("\n"));
    }
}

struct ControlServer {
    address: std::net::SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ControlServer {
    fn start(state: Arc<Mutex<PlayerState>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("control server should bind");
        let address = listener
            .local_addr()
            .expect("control server has an address");
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let stop = Arc::clone(&stop);
            thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    if let Ok(stream) = stream {
                        let _ = serve(stream, &state);
                    }
                }
            })
        };
        Self {
            address,
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.address);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve(stream: TcpStream, state: &Mutex<PlayerState>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut line = String::new();
    BufReader::new(stream.try_clone()?).read_line(&mut line)?;
    let response = match serde_json::from_str::<Value>(&line) {
        Ok(request) => respond(&request, &mut state.lock().expect("player state lock")),
        Err(_) => failure("invalid request", None),
    };
    let mut stream = stream;
    stream.write_all(format!("{response}\n").as_bytes())?;
    stream.flush()
}

fn failure(message: &str, code: Option<&str>) -> Value {
    json!({ "version": 1, "ok": false, "error": message, "error_code": code })
}

fn respond(request: &Value, state: &mut PlayerState) -> Value {
    if request["version"] != 1 {
        return failure("unsupported protocol version", None);
    }
    if request["token"] != CONTROL_TOKEN {
        return failure("unauthorized local control request", Some("unauthorized"));
    }
    let operation = request["op"].as_str().unwrap_or_default();
    if operation == "queue" {
        return queue(&request["edit"], state);
    }
    if operation == "activate" {
        state.apply(Call::Activate);
        return json!({ "version": 1, "ok": true });
    }
    // Like the real daemon, nothing but activation works before the player is
    // active.
    if !state.active {
        return failure("Spotifyd has no active player", Some("disconnected"));
    }
    let call = match operation {
        "snapshot" => return json!({ "version": 1, "ok": true, "snapshot": snapshot(state) }),
        "toggle" => Call::PlayPause,
        "next" => Call::Next,
        "previous" => Call::Previous,
        "seek_by" => Call::Seek(request["microseconds"].as_i64().unwrap_or_default()),
        "set_volume" => Call::SetVolume(request["volume"].as_f64().unwrap_or_default()),
        "open_uri" => Call::OpenUri(request["uri"].as_str().unwrap_or_default().to_owned()),
        _ => return failure("unknown operation", None),
    };
    state.apply(call);
    json!({ "version": 1, "ok": true })
}

fn snapshot(state: &PlayerState) -> Value {
    let track = state.track();
    json!({
        "status": if state.playing { "Playing" } else { "Paused" },
        "track_id": format!("spotify:track:{}", track.id),
        "title": track.title,
        "artists": [track.artist],
        "album": track.album,
        "duration_us": track.duration_us,
        "art_url": null,
        "position_us": state.position_us,
        "volume": state.volume,
    })
}

fn queue(edit: &Value, state: &mut PlayerState) -> Value {
    if !edit.is_null() {
        let revision = edit["revision"].as_str().unwrap_or_default();
        if std::mem::take(&mut state.refuse_next_queue_edit)
            || revision != state.queue_revision.to_string()
        {
            state.queue_revision += 1;
            return failure("the queue changed before this edit", Some("stale_queue"));
        }
        let index = edit["index"].as_u64().unwrap_or_default() as usize;
        let length = state.queue.len();
        match edit["action"].as_str().unwrap_or_default() {
            "remove" if index < length => {
                state.queue.remove(index);
            }
            "move_up" if index > 0 && index < length => state.queue.swap(index, index - 1),
            "move_down" if index + 1 < length => state.queue.swap(index, index + 1),
            "clear" => state.queue.clear(),
            _ => return failure("invalid queue edit", None),
        }
        state.queue_revision += 1;
        state.calls.push(format!(
            "Queue({})",
            edit["action"].as_str().unwrap_or_default()
        ));
    }
    json!({
        "version": 1,
        "ok": true,
        "queue": {
            "revision": state.queue_revision.to_string(),
            "editable": true,
            "context_count": 0,
            "notice": null,
            "entries": state.queue.iter().map(|item| json!({
                "uri": item.uri,
                "name": item.name,
                "detail": "The Lanterns",
            })).collect::<Vec<_>>(),
        }
    })
}
