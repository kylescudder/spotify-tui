//! First-run setup and catalogue sign-in, through the real setup screens and
//! a PKCE sign-in against the local accounts fixture.

use std::fs;

use crate::support::{
    app::NOW_PLAYING,
    sandbox::{CLIENT_ID, Sandbox, free_port},
    spotify::SpotifyFixture,
    spotifyd::FakeSpotifyd,
    terminal::{Key, Terminal},
};

const STEP_ONE: &str = "SETUP  1 / 2";
const STEP_TWO: &str = "SETUP  2 / 2";

#[test]
fn first_run_saves_the_client_id_and_resumes_at_authorization_after_relaunch() {
    let mut sandbox = Sandbox::new("first-run");
    let fixture = SpotifyFixture::start(&mut sandbox);

    let mut tui = Terminal::spawn(&sandbox, &[]);
    tui.wait_for_all(&[STEP_ONE, "Connect Spotify search", "Paste client ID"]);
    tui.wait_for_text("No client secret is requested or stored.");

    tui.press(Key::Enter);
    tui.wait_for_text("A Spotify client ID is required to continue.");
    assert!(
        !sandbox.config_path().exists(),
        "an empty client ID is not saved"
    );

    tui.paste(&format!("  {CLIENT_ID}  "));
    tui.press(Key::Enter);
    tui.wait_for_all(&[STEP_TWO, "Authorize your account", "Client ID saved"]);
    let config = sandbox.read_config();
    assert!(config.contains("version = 1"), "{config}");
    assert!(
        config.contains(&format!("client_id = \"{CLIENT_ID}\"")),
        "the pasted ID is saved without its surrounding spaces: {config}"
    );

    tui.type_text("q");
    assert_eq!(tui.wait_for_exit(), 0);
    drop(tui);

    let mut tui = Terminal::spawn(&sandbox, &[]);
    tui.wait_for_all(&[STEP_TWO, "Authorize your account"]);
    assert!(
        !tui.screen().contains(STEP_ONE),
        "the saved ID is not asked for again"
    );
    tui.type_text("q");
    assert_eq!(tui.wait_for_exit(), 0);

    assert!(
        fixture.requests().is_empty(),
        "nothing is sent to Spotify before the user chooses to sign in: {}",
        fixture.describe_requests()
    );
    assert!(!sandbox.token_path().exists());
}

#[test]
fn adding_a_client_id_keeps_existing_settings() {
    let mut sandbox = Sandbox::new("first-run-existing-config");
    let _fixture = SpotifyFixture::start(&mut sandbox);
    sandbox.write_config("version = 1\n# chosen by hand\ntheme = \"midnight\"\n");

    let mut tui = Terminal::spawn(&sandbox, &[]);
    tui.wait_for_text(STEP_ONE);
    tui.type_text(CLIENT_ID);
    tui.press(Key::Enter);
    tui.wait_for_text(STEP_TWO);
    tui.type_text("q");
    assert_eq!(tui.wait_for_exit(), 0);

    let config = sandbox.read_config();
    assert!(config.contains("# chosen by hand"), "{config}");
    assert!(config.contains("theme = \"midnight\""), "{config}");
    assert!(config.contains("[spotify_api]"), "{config}");
}

/// Writes a config that is set up up to the sign-in step, with the OAuth
/// callback on a free port.
fn configured_but_signed_out(name: &str) -> (Sandbox, SpotifyFixture, FakeSpotifyd) {
    let mut sandbox = Sandbox::new(name);
    let fixture = SpotifyFixture::start(&mut sandbox);
    let daemon = FakeSpotifyd::start(&sandbox);
    sandbox.write_standard_config(free_port());
    sandbox.browser_follows_links();
    (sandbox, fixture, daemon)
}

#[test]
fn signing_in_through_the_browser_completes_pkce_and_opens_the_player() {
    let (sandbox, fixture, _daemon) = configured_but_signed_out("sign-in");

    let mut tui = Terminal::spawn(&sandbox, &[]);
    tui.wait_for_all(&[STEP_TWO, "Open Spotify"]);
    tui.press(Key::Enter);
    tui.wait_for_all(&[NOW_PLAYING, "PLAYING"]);

    let authorize = fixture.wait_for_requests("GET", "/authorize", 1);
    assert_eq!(authorize[0].query["client_id"], CLIENT_ID);
    assert_eq!(authorize[0].query["code_challenge_method"], "S256");
    assert!(
        authorize[0].query["scope"].contains("user-modify-playback-state"),
        "{:?}",
        authorize[0].query
    );
    let exchange = fixture.wait_for_requests("POST", "/api/token", 1);
    let form = exchange[0].form();
    assert_eq!(form["grant_type"], "authorization_code");
    assert!(form.contains_key("code_verifier"), "PKCE verifier sent");
    assert!(
        !form.contains_key("client_secret"),
        "no client secret is ever sent"
    );
    assert_eq!(exchange[0].status, 200, "the fixture accepted the verifier");

    let issued = exchange[0].response_json();
    let token = sandbox.read_token();
    assert_eq!(token["client_id"], CLIENT_ID);
    assert_eq!(token["access_token"], issued["access_token"]);
    assert_eq!(token["refresh_token"], issued["refresh_token"]);
    assert_owner_only(&sandbox);

    tui.type_text("q");
    assert_eq!(tui.wait_for_exit(), 0);
    drop(tui);

    // The cached session is reused: the player opens without a new sign-in.
    let mut tui = Terminal::spawn(&sandbox, &[]);
    tui.wait_for_all(&[NOW_PLAYING, "PLAYING"]);
    assert!(!tui.screen().contains(STEP_TWO));
    tui.type_text("q");
    assert_eq!(tui.wait_for_exit(), 0);
    assert_eq!(fixture.requests_to("GET", "/authorize").len(), 1);
}

#[test]
fn a_refused_sign_in_stays_on_authorization_and_can_be_retried() {
    let (sandbox, fixture, _daemon) = configured_but_signed_out("sign-in-refused");
    fixture.deny_authorization();

    let mut tui = Terminal::spawn(&sandbox, &[]);
    tui.wait_for_text(STEP_TWO);
    tui.press(Key::Enter);
    tui.wait_for_text("Spotify authentication was denied: access_denied");
    assert!(!sandbox.token_path().exists(), "no token is saved");
    assert!(fixture.requests_to("POST", "/api/token").is_empty());
    assert!(
        !tui.screen().contains(NOW_PLAYING),
        "the player stays closed"
    );

    tui.press(Key::Enter);
    tui.wait_for_all(&[NOW_PLAYING, "PLAYING"]);
    assert_eq!(fixture.requests_to("GET", "/authorize").len(), 2);
    assert!(sandbox.token_path().exists());
    tui.type_text("q");
    assert_eq!(tui.wait_for_exit(), 0);
}

fn assert_owner_only(sandbox: &Sandbox) {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(sandbox.token_path())
        .expect("token exists")
        .permissions()
        .mode();
    assert_eq!(
        mode & 0o777,
        0o600,
        "the token is readable only by its owner"
    );
}
