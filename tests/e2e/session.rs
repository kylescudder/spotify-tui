//! A cached catalogue session: kept, refreshed, or rejected.

use std::fs;

use crate::support::{
    app::{App, NOW_PLAYING, Options},
    sandbox::{CLIENT_ID, Sandbox, StoredToken, free_port},
    spotify::SpotifyFixture,
    spotifyd::FakeSpotifyd,
    terminal::{Key, Terminal},
};

fn sandbox_with_daemon(name: &str) -> (Sandbox, SpotifyFixture, FakeSpotifyd) {
    let mut sandbox = Sandbox::new(name);
    let fixture = SpotifyFixture::start(&mut sandbox);
    let daemon = FakeSpotifyd::start(&sandbox);
    sandbox.write_standard_config(free_port());
    (sandbox, fixture, daemon)
}

#[test]
fn unusable_cached_sessions_return_to_authorization_before_the_player_opens() {
    type WriteToken = Box<dyn Fn(&Sandbox)>;
    let cases: [(&str, WriteToken); 3] = [
        (
            "corrupt token file",
            Box::new(|sandbox: &Sandbox| {
                fs::create_dir_all(sandbox.token_path().parent().unwrap()).unwrap();
                fs::write(sandbox.token_path(), "{ not json").unwrap();
            }),
        ),
        (
            "token for another client ID",
            Box::new(|sandbox: &Sandbox| {
                let mut token = StoredToken::valid("access-1", "refresh-1");
                token.client_id = "another-client".to_owned();
                sandbox.write_token(&token);
            }),
        ),
        (
            "token from before the current permissions",
            Box::new(|sandbox: &Sandbox| {
                let mut token = StoredToken::valid("access-1", "refresh-1");
                token.authorization_version -= 1;
                sandbox.write_token(&token);
            }),
        ),
    ];
    for (index, (case, write)) in cases.into_iter().enumerate() {
        let (sandbox, fixture, _daemon) = sandbox_with_daemon(&format!("rejected-session-{index}"));
        fixture.issue_session();
        write(&sandbox);

        let mut tui = Terminal::spawn(&sandbox, &[]);
        tui.wait_for_all(&["SETUP  2 / 2", "Authorize your account"]);
        assert!(
            !tui.screen().contains(NOW_PLAYING),
            "{case}: the player must not open"
        );
        tui.type_text("q");
        assert_eq!(tui.wait_for_exit(), 0, "{case}");
        assert!(
            fixture
                .requests()
                .iter()
                .all(|request| !request.path.starts_with("/v1/")),
            "{case}: no catalogue request is made with an unusable token: {}",
            fixture.describe_requests()
        );
    }
}

#[test]
fn an_expired_token_is_refreshed_at_startup_and_the_rotated_token_is_saved() {
    let (sandbox, fixture, _daemon) = sandbox_with_daemon("refresh-at-startup");
    let (access, refresh) = fixture.issue_session();
    sandbox.write_token(&StoredToken::valid(&access, &refresh).expired());

    let mut tui = Terminal::spawn(&sandbox, &[]);
    tui.wait_for_all(&[NOW_PLAYING, "PLAYING"]);

    let refreshes = fixture.wait_for_requests("POST", "/api/token", 1);
    let form = refreshes[0].form();
    assert_eq!(form["grant_type"], "refresh_token");
    assert_eq!(form["refresh_token"], refresh);
    assert_eq!(form["client_id"], CLIENT_ID);
    let token = sandbox.read_token();
    assert_eq!(token["access_token"], "access-2");
    assert_eq!(
        token["refresh_token"], "refresh-2",
        "Spotify's rotated refresh token replaces the old one"
    );

    // The next catalogue request uses the new access token.
    tui.type_text("/");
    tui.type_text("aurora");
    tui.press(Key::Enter);
    tui.wait_for_text("6 results");
    let search = fixture.wait_for_requests("GET", "/v1/search", 1);
    assert_eq!(search[0].authorization.as_deref(), Some("Bearer access-2"));
    tui.type_text("q");
    assert_eq!(tui.wait_for_exit(), 0);
}

#[test]
fn a_revoked_refresh_token_sends_the_user_back_to_authorization() {
    let (sandbox, fixture, _daemon) = sandbox_with_daemon("refresh-revoked");
    sandbox.write_token(&StoredToken::valid("access-old", "refresh-revoked").expired());

    let mut tui = Terminal::spawn(&sandbox, &[]);
    tui.wait_for_all(&["SETUP  2 / 2", "Authorize your account"]);
    assert!(!tui.screen().contains(NOW_PLAYING));
    let refreshes = fixture.wait_for_requests("POST", "/api/token", 1);
    assert_eq!(refreshes[0].status, 400);
    tui.type_text("q");
    assert_eq!(tui.wait_for_exit(), 0);
}

#[test]
fn an_access_token_rejected_mid_session_is_refreshed_once_and_the_request_retried() {
    let mut app = App::signed_in("refresh-mid-session", Options::default());
    app.wait_for_player();
    app.fixture.fail_next("GET", "/v1/search", 401, 1);

    app.tui.type_text("/");
    app.tui.type_text("aurora");
    app.tui.press(Key::Enter);
    app.tui.wait_for_text("6 results");

    let searches = app.fixture.requests_to("GET", "/v1/search");
    assert_eq!(searches.len(), 2, "{}", app.fixture.describe_requests());
    assert_eq!(searches[0].status, 401);
    assert_eq!(searches[1].status, 200);
    assert_eq!(
        searches[1].authorization.as_deref(),
        Some("Bearer access-2")
    );
    assert_eq!(app.fixture.requests_to("POST", "/api/token").len(), 1);
    assert_eq!(app.sandbox.read_token()["access_token"], "access-2");
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}
