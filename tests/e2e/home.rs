//! The Home page opened on launch.

use crate::support::{
    app::{App, NOW_PLAYING, Options},
    spotify::{ALBUM_NAME, ARTIST_NAME, PLAYLIST_NAME, TRACKS},
    terminal::Key,
};

#[test]
fn home_shows_each_section_and_failures_in_place_until_refreshed() {
    let mut app = App::signed_in(
        "home",
        Options {
            open_home: true,
            prepare: |_, fixture| {
                fixture.fail_next("GET", "/v1/me/playlists", 429, 1);
                fixture.fail_next("GET", "/v1/me/top/artists", 403, 1);
            },
            ..Options::default()
        },
    );

    let screen = app.tui.wait_for_all(&[
        "Jump back in",
        TRACKS[0].1,
        "No recent releases from artists you follow",
        "Spotify catalogue quota was exceeded; retry later",
        "Spotify catalogue access was denied",
    ]);
    assert!(
        !screen.contains(PLAYLIST_NAME),
        "a failed section shows its error, not stale items"
    );
    assert!(
        screen.contains(&format!("PLAYING · {NOW_PLAYING}")),
        "playback stays visible on Home:\n{screen}"
    );

    app.tui.type_text("R");
    app.tui.wait_for_all(&[PLAYLIST_NAME, ARTIST_NAME]);
    app.tui.wait_for_absence("quota was exceeded");

    // Opening an item and coming back: the top artist is the third item.
    app.tui.press(Key::Down);
    app.tui.press(Key::Down);
    app.tui.press(Key::Enter);
    app.tui.wait_for_all(&["Artist • 1 releases", ALBUM_NAME]);
    app.tui.wait_for_absence("Jump back in");
    app.tui.press(Key::Escape);
    app.tui.wait_for_text("Jump back in");
    app.tui.press(Key::Escape);
    app.tui.wait_for_text("Volume 50%");
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}
