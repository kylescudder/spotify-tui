//! Linux: the fake Spotifyd's D-Bus side, on a private session bus.
//!
//! Like Spotifyd 0.4.2, it owns `rs.spotifyd.instance<PID>` from launch and
//! only exposes `org.mpris.MediaPlayer2.spotifyd.instance<PID>` once
//! `TransferPlayback` has activated it.

use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use zbus::{OwnedVariant, Variant, object_server::SignalEmitter};

use super::spotifyd::{Call, PlayerState};

const PLAYER_PATH: &str = "/org/mpris/MediaPlayer2";
const CONTROLS_PATH: &str = "/rs/spotifyd/Controls";

enum ServiceCommand {
    Stop(mpsc::Sender<()>),
    Start(u32, mpsc::Sender<()>),
    Changed(mpsc::Sender<()>),
    Shutdown,
}

pub struct MprisService {
    commands: tokio::sync::mpsc::UnboundedSender<ServiceCommand>,
    thread: Option<JoinHandle<()>>,
}

impl MprisService {
    /// Starts the daemon's D-Bus services on the sandbox's session bus.
    pub fn start(state: Arc<Mutex<PlayerState>>, instance: u32, address: String) -> Self {
        let (commands, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("D-Bus service runtime should start");
            runtime.block_on(async move {
                let (activations_tx, mut activations) = tokio::sync::mpsc::unbounded_channel();
                let mut current = Some(instance);
                let mut controls =
                    Some(start_controls(&address, instance, &state, &activations_tx).await);
                let active = state.lock().expect("player state lock").active;
                let mut player = if active {
                    Some(start_player(&address, instance, &state).await)
                } else {
                    None
                };
                let _ = ready_tx.send(());
                loop {
                    tokio::select! {
                        activation = activations.recv() => {
                            let Some(activated) = activation else { break };
                            if current == Some(activated) && player.is_none() {
                                player = Some(start_player(&address, activated, &state).await);
                            }
                        }
                        command = receiver.recv() => match command {
                            Some(ServiceCommand::Stop(done)) => {
                                player.take();
                                controls.take();
                                current = None;
                                let _ = done.send(());
                            }
                            Some(ServiceCommand::Start(instance, done)) => {
                                current = Some(instance);
                                controls = Some(
                                    start_controls(&address, instance, &state, &activations_tx).await,
                                );
                                let _ = done.send(());
                            }
                            Some(ServiceCommand::Changed(done)) => {
                                if let Some(connection) = &player {
                                    let interface = connection
                                        .object_server()
                                        .interface::<_, FakePlayer>(PLAYER_PATH)
                                        .await
                                        .expect("player interface is served");
                                    let emitter = interface.signal_emitter();
                                    let player = interface.get().await;
                                    let _ = player.metadata_changed(emitter).await;
                                    let _ = player.playback_status_changed(emitter).await;
                                }
                                let _ = done.send(());
                            }
                            Some(ServiceCommand::Shutdown) | None => break,
                        }
                    }
                }
            });
        });
        ready_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("fake Spotifyd D-Bus services should start");
        Self {
            commands,
            thread: Some(thread),
        }
    }

    pub fn stop(&self) {
        self.request(ServiceCommand::Stop);
    }

    pub fn start_instance(&self, instance: u32) {
        self.request(|done| ServiceCommand::Start(instance, done));
    }

    pub fn notify_changed(&self) {
        self.request(ServiceCommand::Changed);
    }

    fn request(&self, command: impl FnOnce(mpsc::Sender<()>) -> ServiceCommand) {
        let (done_tx, done_rx) = mpsc::channel();
        self.commands
            .send(command(done_tx))
            .expect("D-Bus service should be running");
        done_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("D-Bus service should answer");
    }
}

impl Drop for MprisService {
    fn drop(&mut self) {
        let _ = self.commands.send(ServiceCommand::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

async fn start_controls(
    address: &str,
    instance: u32,
    state: &Arc<Mutex<PlayerState>>,
    activations: &tokio::sync::mpsc::UnboundedSender<u32>,
) -> zbus::Connection {
    zbus::connection::Builder::address(address)
        .name(format!("rs.spotifyd.instance{instance}"))
        .serve_at(
            CONTROLS_PATH,
            FakeControls {
                instance,
                state: Arc::clone(state),
                activations: activations.clone(),
            },
        )
        .build()
        .await
        .expect("fake Spotifyd controls should start")
}

async fn start_player(
    address: &str,
    instance: u32,
    state: &Arc<Mutex<PlayerState>>,
) -> zbus::Connection {
    zbus::connection::Builder::address(address)
        .name(format!(
            "org.mpris.MediaPlayer2.spotifyd.instance{instance}"
        ))
        .serve_at(
            PLAYER_PATH,
            FakePlayer {
                state: Arc::clone(state),
            },
        )
        .build()
        .await
        .expect("fake MPRIS player should start")
}

struct FakeControls {
    instance: u32,
    state: Arc<Mutex<PlayerState>>,
    activations: tokio::sync::mpsc::UnboundedSender<u32>,
}

#[zbus::interface(name = "rs.spotifyd.Controls")]
impl FakeControls {
    fn transfer_playback(&self) {
        self.state
            .lock()
            .expect("player state lock")
            .apply(Call::Activate);
        let _ = self.activations.send(self.instance);
    }
}

struct FakePlayer {
    state: Arc<Mutex<PlayerState>>,
}

impl FakePlayer {
    fn apply(&self, call: Call) {
        self.state.lock().expect("player state lock").apply(call);
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl FakePlayer {
    async fn play_pause(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        self.apply(Call::PlayPause);
        let _ = self.playback_status_changed(&emitter).await;
    }

    async fn next(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        self.apply(Call::Next);
        let _ = self.metadata_changed(&emitter).await;
    }

    async fn previous(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        self.apply(Call::Previous);
        let _ = self.metadata_changed(&emitter).await;
    }

    async fn seek(&self, offset: i64, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        self.apply(Call::Seek(offset));
        let position = i64::try_from(self.state.lock().expect("player state lock").position_us)
            .unwrap_or(i64::MAX);
        let _ = Self::seeked(&emitter, position).await;
    }

    fn open_uri(&self, uri: String) {
        self.apply(Call::OpenUri(uri));
    }

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> String {
        if self.state.lock().expect("player state lock").playing {
            "Playing".to_owned()
        } else {
            "Paused".to_owned()
        }
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedVariant> {
        let state = self.state.lock().expect("player state lock");
        let track = state.track();
        let mut metadata = HashMap::new();
        let mut insert = |key: &str, value: Variant<'_>| {
            metadata.insert(
                key.to_owned(),
                value.try_to_owned().expect("metadata values are owned"),
            );
        };
        insert(
            "xesam:url",
            Variant::from(format!("https://open.spotify.com/track/{}", track.id)),
        );
        insert("xesam:title", Variant::from(track.title.clone()));
        insert("xesam:artist", Variant::from(vec![track.artist.clone()]));
        insert("xesam:album", Variant::from(track.album.clone()));
        insert(
            "mpris:length",
            Variant::from(i64::try_from(track.duration_us).unwrap_or(i64::MAX)),
        );
        metadata
    }

    #[zbus(property)]
    fn position(&self) -> i64 {
        i64::try_from(self.state.lock().expect("player state lock").position_us).unwrap_or(i64::MAX)
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.state.lock().expect("player state lock").volume
    }

    #[zbus(property)]
    fn set_volume(&mut self, volume: f64) {
        self.apply(Call::SetVolume(volume));
    }
}

/// A `dbus-daemon` serving only this test, removed when dropped.
pub struct PrivateBus {
    pub address: String,
    child: Child,
    directory: PathBuf,
}

impl PrivateBus {
    pub fn start() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let directory = std::env::temp_dir().join(format!(
            "spotify-tui-e2e-dbus-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&directory).expect("bus directory should be created");
        let socket = directory.join("bus");
        let address = format!("unix:path={}", socket.display());
        let config = directory.join("session.conf");
        fs::write(
            &config,
            format!(
                r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <keep_umask/>
  <listen>{address}</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#
            ),
        )
        .expect("bus configuration should be written");
        // A missing dbus-daemon fails the test: these journeys must not be
        // skipped quietly on a host that cannot run them.
        let mut child = Command::new("dbus-daemon")
            .arg("--nofork")
            .arg(format!("--config-file={}", config.display()))
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("dbus-daemon must be installed to run the Linux end-to-end tests");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !socket.exists() {
            if let Ok(Some(status)) = child.try_wait() {
                let mut stderr = String::new();
                if let Some(mut output) = child.stderr.take() {
                    let _ = output.read_to_string(&mut stderr);
                }
                panic!("dbus-daemon exited with {status}: {}", stderr.trim());
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for the private D-Bus socket"
            );
            thread::sleep(Duration::from_millis(10));
        }
        Self {
            address,
            child,
            directory,
        }
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.directory);
    }
}
