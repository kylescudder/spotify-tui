//! A local stand-in for Spotify's accounts service and Web API.
//!
//! It sits where Spotify's servers would, at the app's outbound HTTP boundary:
//! the binary under test still builds every request, signs in with PKCE,
//! refreshes tokens and parses responses itself. The fixture enforces the
//! parts of the protocol the app depends on (PKCE verification, bearer tokens,
//! refresh-token rotation) and records every request so tests can assert what
//! the app actually sent.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;

use super::sandbox::{CLIENT_ID, Sandbox};

pub const ARTIST_ID: &str = "artist-aurora";
pub const ARTIST_NAME: &str = "Aurora Lane";
pub const ALBUM_ID: &str = "album-tides";
pub const ALBUM_NAME: &str = "Tidal Lines";
pub const PLAYLIST_NAME: &str = "Focus Mix";
pub const TRACKS: [(&str, &str); 3] = [
    ("track-first-light", "First Light"),
    ("track-undertow", "Undertow"),
    ("track-harbour", "Harbour Lights"),
];
/// A search for this returns no results of any kind.
pub const EMPTY_QUERY: &str = "nothing matches";

#[derive(Debug, Clone)]
pub struct Recorded {
    pub method: String,
    pub path: String,
    pub query: HashMap<String, String>,
    pub authorization: Option<String>,
    pub body: String,
    pub status: u16,
    pub response: String,
}

impl Recorded {
    pub fn is(&self, method: &str, path: &str) -> bool {
        self.method == method && self.path == path
    }

    pub fn form(&self) -> HashMap<String, String> {
        url::form_urlencoded::parse(self.body.as_bytes())
            .into_owned()
            .collect()
    }

    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }

    pub fn response_json(&self) -> Value {
        serde_json::from_str(&self.response).unwrap_or(Value::Null)
    }
}

#[derive(Default)]
struct State {
    deny_authorization: bool,
    codes: HashMap<String, PendingCode>,
    access_tokens: HashSet<String>,
    refresh_tokens: HashSet<String>,
    scripted: HashMap<String, VecDeque<u16>>,
    requests: Vec<Recorded>,
    following: HashSet<String>,
    web_queue: Vec<String>,
    issued: u64,
}

struct PendingCode {
    challenge: String,
    redirect_uri: String,
    client_id: String,
}

pub struct SpotifyFixture {
    address: SocketAddr,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    server: Option<JoinHandle<()>>,
    artifact: std::path::PathBuf,
}

impl SpotifyFixture {
    /// Starts the fixture on a free loopback port and points the sandbox's
    /// Spotify addresses at it.
    pub fn start(sandbox: &mut Sandbox) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("fixture should bind");
        let address = listener.local_addr().expect("fixture has an address");
        let state = Arc::new(Mutex::new(State::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let server = {
            let state = Arc::clone(&state);
            let stop = Arc::clone(&stop);
            thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    let state = Arc::clone(&state);
                    thread::spawn(move || {
                        let _ = handle(stream, &state);
                    });
                }
            })
        };
        sandbox.set_env("SPOTIFY_TUI_API_BASE_URL", format!("http://{address}/v1/"));
        sandbox.set_env(
            "SPOTIFY_TUI_ACCOUNTS_BASE_URL",
            format!("http://{address}/"),
        );
        Self {
            address,
            state,
            stop,
            server: Some(server),
            artifact: sandbox.artifact_path("spotify-requests.log"),
        }
    }

    /// Registers a signed-in session and returns its access and refresh
    /// tokens, as if the user had authorized the app earlier.
    pub fn issue_session(&self) -> (String, String) {
        let mut state = self.lock();
        issue_tokens(&mut state)
    }

    /// The next authorization request is refused, as if the user pressed
    /// "Cancel" on Spotify's consent page.
    pub fn deny_authorization(&self) {
        self.lock().deny_authorization = true;
    }

    /// The next `count` requests to `METHOD /path` get `status` instead of
    /// their normal answer.
    pub fn fail_next(&self, method: &str, path: &str, status: u16, count: usize) {
        let mut state = self.lock();
        let queue = state
            .scripted
            .entry(format!("{method} {path}"))
            .or_default();
        queue.extend(std::iter::repeat_n(status, count));
    }

    pub fn follow(&self, artist_id: &str) {
        self.lock().following.insert(artist_id.to_owned());
    }

    pub fn is_following(&self, artist_id: &str) -> bool {
        self.lock().following.contains(artist_id)
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.lock().requests.clone()
    }

    pub fn requests_to(&self, method: &str, path: &str) -> Vec<Recorded> {
        self.requests()
            .into_iter()
            .filter(|request| request.is(method, path))
            .collect()
    }

    /// Waits until `count` requests to `METHOD /path` have been answered.
    pub fn wait_for_requests(&self, method: &str, path: &str, count: usize) -> Vec<Recorded> {
        let deadline = Instant::now() + super::terminal::WAIT;
        loop {
            let matching = self.requests_to(method, path);
            if matching.len() >= count {
                return matching;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {count} {method} {path} request(s); requests were:\n{}",
                self.describe_requests()
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn describe_requests(&self) -> String {
        self.requests()
            .iter()
            .map(|request| {
                let mut query = request.query.iter().collect::<Vec<_>>();
                query.sort();
                format!(
                    "{} {} {:?} -> {}",
                    request.method, request.path, query, request.status
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("fixture state lock")
    }
}

impl Drop for SpotifyFixture {
    fn drop(&mut self) {
        let _ = std::fs::write(&self.artifact, self.describe_requests());
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.address);
        if let Some(server) = self.server.take() {
            let _ = server.join();
        }
    }
}

fn issue_tokens(state: &mut State) -> (String, String) {
    state.issued += 1;
    let access = format!("access-{}", state.issued);
    let refresh = format!("refresh-{}", state.issued);
    state.access_tokens.insert(access.clone());
    state.refresh_tokens.insert(refresh.clone());
    (access, refresh)
}

struct Request {
    method: String,
    url: Url,
    headers: HashMap<String, String>,
    body: String,
}

struct Response {
    status: u16,
    body: String,
    location: Option<String>,
}

impl Response {
    fn json(status: u16, body: Value) -> Self {
        Self {
            status,
            body: body.to_string(),
            location: None,
        }
    }

    fn empty(status: u16) -> Self {
        Self {
            status,
            body: String::new(),
            location: None,
        }
    }

    fn redirect(location: String) -> Self {
        Self {
            status: 302,
            body: String::new(),
            location: Some(location),
        }
    }

    fn error(status: u16, message: &str) -> Self {
        Self::json(
            status,
            json!({ "error": { "status": status, "message": message } }),
        )
    }
}

fn handle(stream: TcpStream, state: &Mutex<State>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let Some(request) = read_request(&mut reader)? else {
        return Ok(());
    };
    let response = {
        let mut state = state.lock().expect("fixture state lock");
        let scripted = state
            .scripted
            .get_mut(&format!("{} {}", request.method, request.url.path()))
            .and_then(VecDeque::pop_front);
        let response = match scripted {
            Some(status) => Response::error(status, "scripted failure"),
            None => route(&request, &mut state),
        };
        state.requests.push(Recorded {
            method: request.method.clone(),
            path: request.url.path().to_owned(),
            query: request.url.query_pairs().into_owned().collect(),
            authorization: request.headers.get("authorization").cloned(),
            body: request.body.clone(),
            status: response.status,
            response: response.body.clone(),
        });
        response
    };
    write_response(stream, &response)
}

fn read_request(reader: &mut BufReader<TcpStream>) -> std::io::Result<Option<Request>> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let mut parts = line.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Ok(None);
    };
    let mut headers = HashMap::new();
    loop {
        let mut header = String::new();
        reader.read_line(&mut header)?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    let mut body = Vec::new();
    if headers
        .get("transfer-encoding")
        .is_some_and(|value| value.eq_ignore_ascii_case("chunked"))
    {
        loop {
            let mut size = String::new();
            reader.read_line(&mut size)?;
            let size = usize::from_str_radix(size.trim(), 16).unwrap_or(0);
            let mut chunk = vec![0; size + 2];
            reader.read_exact(&mut chunk)?;
            if size == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..size]);
        }
    } else if let Some(length) = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
    {
        body.resize(length, 0);
        reader.read_exact(&mut body)?;
    }
    let url = Url::parse(&format!("http://fixture{target}")).expect("request target parses");
    Ok(Some(Request {
        method: method.to_owned(),
        url,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    }))
}

fn write_response(mut stream: TcpStream, response: &Response) -> std::io::Result<()> {
    let reason = match response.status {
        200 => "OK",
        204 => "No Content",
        302 => "Found",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        429 => "Too Many Requests",
        _ => "Status",
    };
    let mut head = format!(
        "HTTP/1.1 {} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n",
        response.status,
        response.body.len()
    );
    if !response.body.is_empty() {
        head.push_str("Content-Type: application/json\r\n");
    }
    if response.status == 429 {
        head.push_str("Retry-After: 30\r\n");
    }
    if let Some(location) = &response.location {
        head.push_str(&format!("Location: {location}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(response.body.as_bytes())?;
    stream.flush()
}

fn route(request: &Request, state: &mut State) -> Response {
    let path = request.url.path();
    let query: HashMap<String, String> = request.url.query_pairs().into_owned().collect();
    match (request.method.as_str(), path) {
        ("GET", "/authorize") => authorize(&query, state),
        ("POST", "/api/token") => token(request, state),
        (_, path) if path.starts_with("/v1/") => {
            let bearer = request
                .headers
                .get("authorization")
                .and_then(|value| value.strip_prefix("Bearer "));
            if !bearer.is_some_and(|token| state.access_tokens.contains(token)) {
                return Response::error(401, "The access token expired");
            }
            api(&request.method, &path["/v1".len()..], &query, state)
        }
        _ => Response::error(404, "unknown fixture route"),
    }
}

fn authorize(query: &HashMap<String, String>, state: &mut State) -> Response {
    let (Some(redirect_uri), Some(state_value), Some(challenge), Some(client_id)) = (
        query.get("redirect_uri"),
        query.get("state"),
        query.get("code_challenge"),
        query.get("client_id"),
    ) else {
        return Response::error(400, "missing authorization parameters");
    };
    if query.get("code_challenge_method").map(String::as_str) != Some("S256")
        || query.get("response_type").map(String::as_str) != Some("code")
    {
        return Response::error(400, "PKCE with S256 is required");
    }
    let mut redirect = Url::parse(redirect_uri).expect("redirect URI parses");
    if std::mem::take(&mut state.deny_authorization) {
        redirect
            .query_pairs_mut()
            .append_pair("error", "access_denied")
            .append_pair("state", state_value);
        return Response::redirect(redirect.into());
    }
    state.issued += 1;
    let code = format!("code-{}", state.issued);
    state.codes.insert(
        code.clone(),
        PendingCode {
            challenge: challenge.clone(),
            redirect_uri: redirect_uri.clone(),
            client_id: client_id.clone(),
        },
    );
    redirect
        .query_pairs_mut()
        .append_pair("code", &code)
        .append_pair("state", state_value);
    Response::redirect(redirect.into())
}

fn token(request: &Request, state: &mut State) -> Response {
    let form: HashMap<String, String> = url::form_urlencoded::parse(request.body.as_bytes())
        .into_owned()
        .collect();
    if form.get("client_id").map(String::as_str) != Some(CLIENT_ID) {
        return Response::json(400, json!({ "error": "invalid_client" }));
    }
    match form.get("grant_type").map(String::as_str) {
        Some("authorization_code") => {
            let pending = form.get("code").and_then(|code| state.codes.remove(code));
            let Some(pending) = pending else {
                return Response::json(400, json!({ "error": "invalid_grant" }));
            };
            let verifier = form.get("code_verifier").cloned().unwrap_or_default();
            let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
            if challenge != pending.challenge
                || form.get("redirect_uri") != Some(&pending.redirect_uri)
                || pending.client_id != CLIENT_ID
            {
                return Response::json(400, json!({ "error": "invalid_grant" }));
            }
            let (access, refresh) = issue_tokens(state);
            Response::json(
                200,
                json!({
                    "access_token": access,
                    "token_type": "Bearer",
                    "expires_in": 3600,
                    "refresh_token": refresh,
                    "scope": "user-read-playback-state"
                }),
            )
        }
        Some("refresh_token") => {
            let presented = form.get("refresh_token").cloned().unwrap_or_default();
            // Spotify rotates refresh tokens: the old one stops working.
            if !state.refresh_tokens.remove(&presented) {
                return Response::json(
                    400,
                    json!({ "error": "invalid_grant", "error_description": "Refresh token revoked" }),
                );
            }
            let (access, refresh) = issue_tokens(state);
            Response::json(
                200,
                json!({
                    "access_token": access,
                    "token_type": "Bearer",
                    "expires_in": 3600,
                    "refresh_token": refresh
                }),
            )
        }
        _ => Response::json(400, json!({ "error": "unsupported_grant_type" })),
    }
}

fn api(method: &str, path: &str, query: &HashMap<String, String>, state: &mut State) -> Response {
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
    match (method, segments.as_slice()) {
        ("GET", ["search"]) => {
            let empty = query.get("q").map(String::as_str) == Some(EMPTY_QUERY);
            let pick = |items: Vec<Value>| if empty { Vec::new() } else { items };
            Response::json(
                200,
                json!({
                    "artists": { "items": pick(vec![artist()]) },
                    "albums": { "items": pick(vec![album()]) },
                    "tracks": { "items": pick(TRACKS.iter().map(|(id, name)| track(id, name, true)).collect()) },
                    "playlists": { "items": pick(vec![playlist()]) },
                }),
            )
        }
        ("GET", ["artists", id]) if *id == ARTIST_ID => Response::json(200, artist()),
        ("GET", ["artists", id, "albums"]) if *id == ARTIST_ID => {
            Response::json(200, json!({ "items": [album()], "next": null }))
        }
        ("GET", ["albums", id]) if *id == ALBUM_ID => Response::json(200, album()),
        ("GET", ["albums", id, "tracks"]) if *id == ALBUM_ID => Response::json(
            200,
            json!({
                "items": TRACKS.iter().map(|(id, name)| track(id, name, false)).collect::<Vec<_>>(),
                "next": null
            }),
        ),
        ("GET", ["tracks", id]) => match TRACKS.iter().find(|(track_id, _)| track_id == id) {
            Some((id, name)) => Response::json(200, track(id, name, true)),
            None => Response::error(404, "unknown track"),
        },
        ("GET", ["me", "following", "contains"]) => {
            let ids = query.get("ids").cloned().unwrap_or_default();
            let answers: Vec<bool> = ids
                .split(',')
                .map(|id| state.following.contains(id))
                .collect();
            Response::json(200, json!(answers))
        }
        ("PUT", ["me", "following"]) => {
            for id in query.get("ids").into_iter().flat_map(|ids| ids.split(',')) {
                state.following.insert(id.to_owned());
            }
            Response::empty(204)
        }
        ("DELETE", ["me", "following"]) => {
            for id in query.get("ids").into_iter().flat_map(|ids| ids.split(',')) {
                state.following.remove(id);
            }
            Response::empty(204)
        }
        ("GET", ["me", "following"]) => {
            let items: Vec<Value> = if state.following.contains(ARTIST_ID) {
                vec![artist()]
            } else {
                Vec::new()
            };
            Response::json(
                200,
                json!({ "artists": { "items": items, "next": null, "cursors": { "after": null } } }),
            )
        }
        ("PUT", ["me", "player", "play"]) => Response::empty(204),
        ("POST", ["me", "player", "queue"]) => {
            if let Some(uri) = query.get("uri") {
                state.web_queue.push(uri.clone());
            }
            Response::empty(204)
        }
        ("GET", ["me", "player", "queue"]) => {
            let queue: Vec<Value> = state
                .web_queue
                .iter()
                .filter_map(|uri| {
                    TRACKS
                        .iter()
                        .find(|(id, _)| uri.ends_with(id))
                        .map(|(id, name)| track(id, name, true))
                })
                .collect();
            Response::json(200, json!({ "currently_playing": null, "queue": queue }))
        }
        ("GET", ["me", "player", "recently-played"]) => Response::json(
            200,
            json!({ "items": [ { "track": track(TRACKS[0].0, TRACKS[0].1, true), "played_at": "2026-12-01T10:00:00Z" } ] }),
        ),
        ("GET", ["me", "playlists"]) => {
            Response::json(200, json!({ "items": [playlist()], "next": null }))
        }
        ("GET", ["me", "top", "artists"]) => {
            Response::json(200, json!({ "items": [artist()], "next": null }))
        }
        _ => Response::error(404, "unknown fixture endpoint"),
    }
}

fn artist() -> Value {
    json!({
        "id": ARTIST_ID,
        "uri": format!("spotify:artist:{ARTIST_ID}"),
        "name": ARTIST_NAME,
        "images": []
    })
}

fn album() -> Value {
    json!({
        "id": ALBUM_ID,
        "uri": format!("spotify:album:{ALBUM_ID}"),
        "name": ALBUM_NAME,
        "release_date": "2024-03-01",
        "release_date_precision": "day",
        "artists": [ { "id": ARTIST_ID, "name": ARTIST_NAME } ],
        "images": []
    })
}

fn playlist() -> Value {
    json!({
        "id": "playlist-focus",
        "uri": "spotify:playlist:playlist-focus",
        "name": PLAYLIST_NAME,
        "images": []
    })
}

fn track(id: &str, name: &str, with_album: bool) -> Value {
    let mut track = json!({
        "id": id,
        "uri": format!("spotify:track:{id}"),
        "name": name,
        "duration_ms": 215_000,
        "artists": [ { "id": ARTIST_ID, "name": ARTIST_NAME } ]
    });
    if with_album {
        track["album"] = json!({
            "id": ALBUM_ID,
            "name": ALBUM_NAME,
            "uri": format!("spotify:album:{ALBUM_ID}"),
            "images": []
        });
    }
    track
}
