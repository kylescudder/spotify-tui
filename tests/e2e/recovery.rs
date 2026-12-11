//! Spotifyd going away, coming back, or failing to start.

use crate::support::{
    app::{App, Daemon, NOW_PLAYING, Options, lifecycle_call},
    spotifyd::FakeSpotifyd,
    terminal::Key,
};

const DISCONNECTED: &str = "spotifyd is disconnected";

#[test]
fn when_spotifyd_exits_the_player_clears_and_reconnects_to_its_replacement() {
    let mut app = App::signed_in("daemon-restart", Options::default());
    app.wait_for_player();

    app.daemon_mut().stop();
    app.tui.wait_for_text(DISCONNECTED);
    app.tui.wait_for_absence(NOW_PLAYING);

    // The replacement daemon has a new process-unique name and control port.
    app.daemon_mut().restart();
    app.wait_for_player();
    assert_eq!(
        app.daemon().calls(),
        ["Activate"],
        "the restarted daemon is activated again without any key press"
    );
    app.tui.type_text(" ");
    app.daemon().wait_for_call("PlayPause");
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}

#[test]
fn retry_starts_spotifyd_through_the_service_manager_again() {
    let mut app = App::signed_in(
        "manual-retry",
        Options {
            daemon: Daemon::Absent,
            ..Options::default()
        },
    );
    app.tui.wait_for_all(&[DISCONNECTED, "r retry"]);
    let start = lifecycle_call(false);
    let starts = |app: &App| {
        app.sandbox
            .stand_in_calls()
            .iter()
            .filter(|call| **call == start)
            .count()
    };
    assert_eq!(starts(&app), 1, "launching makes sure Spotifyd is running");

    app.daemon = Some(FakeSpotifyd::start(&app.sandbox));
    app.tui.type_text("r");
    app.wait_for_player();
    assert_eq!(starts(&app), 2, "retry asks the service manager again");
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}

#[test]
fn when_spotifyd_cannot_be_started_the_reason_is_shown_and_search_still_works() {
    let mut app = App::signed_in(
        "lifecycle-failure",
        Options {
            daemon: Daemon::Absent,
            prepare: |sandbox, _| {
                for name in ["systemctl", "systemd-run", "launchctl", "brew"] {
                    sandbox.fail_stand_in(name, 1, "service manager unavailable");
                }
                let missing = sandbox.root().join("missing-spotifyd");
                sandbox.set_env("SPOTIFY_TUI_SPOTIFYD", missing);
            },
            ..Options::default()
        },
    );
    app.tui
        .wait_for_all(&["could not start Spotifyd automatically", "service manager"]);
    // Retrying runs the service managers again and reports the same reason.
    let calls = app.sandbox.stand_in_calls().len();
    app.tui.type_text("r");
    app.tui
        .wait_until("the service managers to be asked again", |_| {
            app.sandbox.stand_in_calls().len() > calls
        });
    app.tui
        .wait_for_text("could not start Spotifyd automatically");

    app.tui.type_text("/");
    app.tui.type_text("aurora");
    app.tui.press(Key::Enter);
    app.tui.wait_for_text("6 results");
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}

#[test]
fn damaged_or_rejected_control_credentials_are_reported_without_crashing() {
    let mut app = App::signed_in("control-credentials", Options::default());
    app.wait_for_player();
    app.daemon()
        .set_queue(&[("spotify:track:q1", "Queued One")]);

    app.daemon().corrupt_control_token();
    #[cfg(not(target_os = "linux"))]
    {
        // Playback uses the control protocol here, so the refusal is visible
        // on the player itself.
        app.tui.type_text(" ");
        app.tui.wait_for_text("unauthorized local control request");
    }
    app.tui.type_text("v");
    app.tui.wait_for_text("Read-only Spotify queue");
    assert!(
        app.daemon().queue_names() == ["Queued One"],
        "nothing was changed with a rejected token"
    );

    app.tui.press(Key::Escape);
    app.daemon().corrupt_control_address();
    app.tui.type_text("v");
    app.tui.wait_for_text("Read-only Spotify queue");
    assert!(app.tui.is_running(), "a damaged address file is not fatal");
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}
