//! Searching the Spotify catalogue and starting exact selections on Spotifyd.

use sha1::{Digest, Sha1};

use crate::support::{
    app::{App, NOW_PLAYING, Options},
    sandbox::DEVICE_NAME,
    spotify::{ALBUM_ID, ALBUM_NAME, ARTIST_ID, ARTIST_NAME, EMPTY_QUERY, PLAYLIST_NAME, TRACKS},
    terminal::Key,
};

fn search(app: &mut App, query: &str) {
    app.tui.type_text("/");
    app.tui.wait_for_text("Search Spotify");
    app.tui.type_text(query);
    app.tui.press(Key::Enter);
}

/// Spotifyd's device ID: the hex SHA-1 of its configured name.
fn device_id() -> String {
    Sha1::digest(DEVICE_NAME.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn search_artist_and_album_pages_lead_to_playing_the_exact_track_on_spotifyd() {
    let mut app = App::signed_in("catalogue-play", Options::default());
    app.wait_for_player();

    search(&mut app, "aurora");
    let results = app.tui.wait_for_text("6 results");
    for item in [ARTIST_NAME, ALBUM_NAME, TRACKS[1].1, PLAYLIST_NAME] {
        assert!(results.contains(item), "{item} in results:\n{results}");
    }
    let request = &app.fixture.wait_for_requests("GET", "/v1/search", 1)[0];
    assert_eq!(request.query["q"], "aurora");
    assert_eq!(request.query["type"], "artist,album,track,playlist");

    app.tui.press(Key::Enter);
    app.tui
        .wait_for_all(&[ARTIST_NAME, "Artist • 1 releases", "f Follow"]);
    app.tui.press(Key::Enter);
    app.tui
        .wait_for_all(&["Aurora Lane • 2024 • 3 tracks", TRACKS[2].1]);

    // History: back to the artist, back to the results, then forward again.
    app.tui.press(Key::Escape);
    app.tui.wait_for_text("Artist • 1 releases");
    app.tui.press(Key::Escape);
    app.tui.wait_for_text("6 results");
    app.tui.press(Key::Down);
    app.tui.press(Key::Enter);
    app.tui.wait_for_text("3 tracks");

    app.tui.press(Key::Down);
    app.tui.press(Key::Enter);
    app.wait_for_player();

    let plays = app
        .fixture
        .wait_for_requests("PUT", "/v1/me/player/play", 1);
    assert_eq!(plays.len(), 1, "{}", app.fixture.describe_requests());
    assert_eq!(plays[0].query["device_id"], device_id(), "targets Spotifyd");
    assert_eq!(plays[0].authorization.as_deref(), Some("Bearer access-1"));
    let body = plays[0].json();
    assert_eq!(body["context_uri"], format!("spotify:album:{ALBUM_ID}"));
    assert_eq!(
        body["offset"]["uri"],
        format!("spotify:track:{}", TRACKS[1].0),
        "the second track, exactly as selected"
    );
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}

#[test]
fn an_unknown_spotifyd_device_falls_back_to_the_active_device() {
    let mut app = App::signed_in("catalogue-device-fallback", Options::default());
    app.wait_for_player();
    app.fixture.fail_next("PUT", "/v1/me/player/play", 404, 1);

    search(&mut app, "first light");
    app.tui.wait_for_text("6 results");
    for _ in 0..2 {
        app.tui.press(Key::Down);
    }
    app.tui.press(Key::Enter);

    let plays = app
        .fixture
        .wait_for_requests("PUT", "/v1/me/player/play", 2);
    assert_eq!(plays[0].status, 404);
    assert_eq!(plays[0].query["device_id"], device_id());
    assert!(
        !plays[1].query.contains_key("device_id"),
        "the retry lets Spotify pick its active device"
    );
    assert_eq!(plays[1].status, 204);
    assert_eq!(
        plays[1].json()["offset"]["uri"],
        format!("spotify:track:{}", TRACKS[0].0)
    );
    app.wait_for_player();
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}

#[test]
fn empty_and_refused_searches_explain_themselves_and_playback_keeps_working() {
    let mut app = App::signed_in("catalogue-failures", Options::default());
    app.wait_for_player();

    search(&mut app, EMPTY_QUERY);
    app.tui.wait_for_all(&["0 results", "No results"]);

    app.fixture.fail_next("GET", "/v1/search", 429, 1);
    search(&mut app, "aurora");
    app.tui
        .wait_for_text("Spotify catalogue quota was exceeded; retry later");

    app.fixture.fail_next("GET", "/v1/search", 403, 1);
    search(&mut app, "aurora");
    app.tui.wait_for_text(
        "Spotify catalogue access was denied; check the app allowlist and authenticate again",
    );

    // Retrying the same search succeeds once Spotify answers again.
    search(&mut app, "aurora");
    app.tui.wait_for_text("6 results");

    // The player was never blocked by the catalogue failures.
    app.tui.type_text("H");
    app.tui.wait_for_text("Home");
    app.tui.press(Key::Escape);
    app.tui.wait_for_text("Volume 50%");
    app.tui.type_text(" ");
    app.tui.wait_for_text("PAUSED");
    assert_eq!(app.daemon().calls(), ["PlayPause"]);
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}

#[test]
fn following_an_artist_is_saved_on_spotify_and_survives_reopening_the_page() {
    let mut app = App::signed_in("catalogue-follow", Options::default());
    app.wait_for_player();
    search(&mut app, "aurora");
    app.tui.wait_for_text("6 results");
    app.tui.press(Key::Enter);
    app.tui.wait_for_text("f Follow");

    app.tui.type_text("f");
    app.tui.wait_for_text("Following · f Unfollow");
    assert!(app.fixture.is_following(ARTIST_ID));
    let follow = &app.fixture.requests_to("PUT", "/v1/me/following")[0];
    assert_eq!(follow.query["ids"], ARTIST_ID);

    // Reopening the page reads the follow state back from Spotify.
    app.tui.press(Key::Escape);
    app.tui.wait_for_text("6 results");
    app.tui.press(Key::Enter);
    app.tui.wait_for_text("Following · f Unfollow");
    assert_eq!(
        app.fixture
            .requests_to("GET", "/v1/me/following/contains")
            .len(),
        2
    );

    // A refused unfollow keeps the artist followed and can be retried.
    app.fixture.fail_next("DELETE", "/v1/me/following", 403, 1);
    app.tui.type_text("f");
    app.tui.wait_for_text("Following · f Unfollow · ");
    assert!(app.fixture.is_following(ARTIST_ID));
    app.tui.type_text("f");
    app.tui.wait_for_text("f Follow");
    app.tui.wait_for_absence("Following");
    assert!(!app.fixture.is_following(ARTIST_ID));
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}

#[test]
fn adding_a_track_to_the_queue_reports_success_and_failure() {
    let mut app = App::signed_in("catalogue-queue-add", Options::default());
    app.wait_for_player();
    search(&mut app, "aurora");
    app.tui.wait_for_text("6 results");
    for _ in 0..2 {
        app.tui.press(Key::Down);
    }

    app.tui.type_text("Q");
    app.tui
        .wait_for_text(&format!("Added {} to queue", TRACKS[0].1));
    let added = app
        .fixture
        .wait_for_requests("POST", "/v1/me/player/queue", 1);
    assert_eq!(
        added[0].query["uri"],
        format!("spotify:track:{}", TRACKS[0].0)
    );
    assert_eq!(added[0].query["device_id"], device_id());

    app.fixture.fail_next("POST", "/v1/me/player/queue", 403, 1);
    app.tui.press(Key::Down);
    app.tui.type_text("Q");
    app.tui.wait_for_text("Added 0/1 tracks");
    assert!(
        app.tui.screen().contains("6 results"),
        "the results page stays open"
    );
    assert!(!app.tui.screen().contains(NOW_PLAYING));
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}
