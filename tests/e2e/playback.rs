//! Playback through Spotifyd's local interface: MPRIS on a private D-Bus on
//! Linux, the authenticated loopback control protocol elsewhere.

use crate::support::{
    app::{App, Daemon, NOW_PLAYING, Options},
    terminal::Key,
};

#[test]
fn the_player_shows_spotifyd_state_and_each_key_sends_one_command() {
    let mut app = App::signed_in("player-controls", Options::default());
    let screen = app.wait_for_player();
    for detail in ["Night Roads", "Volume 50%", "/ 3:35"] {
        assert!(screen.contains(detail), "{detail} on screen:\n{screen}");
    }

    app.tui.type_text(" ");
    app.tui.wait_for_text("PAUSED");
    app.tui.type_text("n");
    app.tui.wait_for_text("Glass Harbour");
    app.tui.type_text("p");
    app.tui.wait_for_text(NOW_PLAYING);
    app.tui.type_text("l");
    app.daemon().wait_for_call("Seek(5000000)");
    app.tui.press(Key::Left);
    app.daemon().wait_for_call("Seek(-5000000)");
    app.tui.type_text("k");
    app.tui.wait_for_text("Volume 55%");
    app.tui.press(Key::Down);
    app.tui.wait_for_text("Volume 50%");

    assert_eq!(
        app.daemon().calls(),
        [
            "PlayPause",
            "Next",
            "Previous",
            "Seek(5000000)",
            "Seek(-5000000)",
            "SetVolume(0.55)",
            "SetVolume(0.50)",
        ],
        "each key sends exactly one command"
    );
    assert!(
        app.fixture.requests().is_empty(),
        "playback controls never use the Web API: {}",
        app.fixture.describe_requests()
    );
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}

#[test]
fn a_track_change_on_another_device_updates_the_screen() {
    let mut app = App::signed_in("external-track-change", Options::default());
    app.wait_for_player();

    app.daemon().change_track_externally();

    app.tui.wait_for_text("Glass Harbour");
    app.tui.wait_for_absence(NOW_PLAYING);
    assert!(app.daemon().calls().is_empty(), "the app sent nothing");
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}

#[test]
fn an_inactive_spotifyd_is_activated_without_a_phone_and_opens_the_startup_context() {
    let mut app = App::signed_in(
        "phone-free-activation",
        Options {
            daemon: Daemon::Inactive,
            extra_config: "\n[playback]\nstartup_uri = \"spotify:playlist:e2estartup\"\n",
            ..Options::default()
        },
    );

    app.wait_for_player();
    let calls = app
        .daemon()
        .wait_for_call("OpenUri(spotify:playlist:e2estartup)");
    assert_eq!(
        calls,
        ["Activate", "OpenUri(spotify:playlist:e2estartup)"],
        "Spotifyd is activated first, then the configured context opens"
    );
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}
