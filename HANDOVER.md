# Spotify TUI handover

## Objective

Build a polished, keyboard-first Spotify TUI. Audio playback is always local
through `spotifyd`; Spotify Web API catalogue access supplies search and browse
data and starts exact catalogue selections on the local Spotifyd device. A
startup preflight requires its client configuration and local authorization
token before the player opens.

The target machine is Kyle's NixOS workstation (`stevie`) using Hyprland,
Ghostty, PipeWire, Home Manager, and the dotfiles repository at
`~/Documents/Repos/dotfiles`.

Version 1 has three supported distribution routes:

- A Nix flake for Linux on x86_64 and aarch64.
- Homebrew for macOS on Apple Silicon.
- A direct `curl | sh` installer for Linux and Apple Silicon macOS.

Linux runtime acceptance is complete. Apple Silicon macOS Homebrew acceptance
was approved for `0.1.0` on 2026-09-17. Intel macOS and Windows remain
experimental source targets.

## Product boundary

Version 1 must provide:

- Current track, artist, album, playback state, elapsed time, and duration.
- Play/pause, previous, next, seek, and volume controls.
- Album artwork rendered with the best supported terminal graphics protocol,
  preferring Kitty graphics in Ghostty and degrading to a text/block fallback.
- Keyboard-first navigation, including Vim-style bindings.
- User customization through a TOML config file, including configurable colour
  schemes, with polished defaults when no config is present.
- First-run playback onboarding delegated to `spotifyd authenticate`; the TUI
  must never collect a password or inspect/store Spotifyd's playback
  credential.
- Zero-command Spotifyd lifecycle: distribution routes install or expose the
  daemon, persistent install routes add user startup integration, and every TUI
  launch ensures Spotifyd is running without asking the user to start it.
- Phone-free Linux session bootstrap: activate an authenticated Spotifyd over
  its local D-Bus control interface, preserving a resumable context or opening
  an optional configured startup Spotify URI.
- Optional catalogue search across artists, albums, tracks, and playlists;
  artist pages listing releases; album pages listing tracks; and local playback
  of a selected track or playlist through its Spotify URI.
- Lazy in-TUI catalogue onboarding through Authorization Code with PKCE, using
  a user-supplied Spotify developer client ID and a loopback redirect. The first
  search must open the browser and resume automatically without asking the user
  to leave the TUI or run another command. Never ask for or store a client
  secret or Spotify password.
- A Home page opened on launch, showing recently played tracks, recent releases
  from followed artists, the user's playlists, and their top artists, so that
  playback does not depend on already knowing what to search for.
- Clear empty, disconnected, paused, loading, and error states.
- A visually intentional layout that works at common terminal sizes.

Version 1 does not include playlist editing or lyrics. Saved-track browsing and
top tracks are the planned next additions to Home. Spotify's recommendation
endpoints are not available to personal developer apps, so Home is built only
from the user's own listening data. Catalogue browsing is optional and must
never be required for the controller to start or work.

## Platform and reliability seams

Keep `PlaybackSource`, `ArtworkSource`, `CatalogSource`, and service lifecycle
control platform-neutral. Platform adapters must produce the same normalized
events and commands so `AppState` and the view contain no operating-system
branches.

`SpotifydLifecycle` is the service-management seam. Its small interface ensures
the daemon is running or restarts it after authentication. Linux prefers the
installed systemd user unit, falls back to a transient user unit for raw Nix
and development launches, and finally uses a detached process where systemd is
unavailable. macOS prefers launchd, registers the Homebrew formula service when
needed, and has the same detached fallback. Windows uses its installed Startup
entry and a detached process fallback. Lifecycle failures are recoverable from
the TUI's retry action and never instruct the user to run Spotifyd manually.

On Linux, use the session MPRIS interface exposed by `spotifyd` as the source of
truth for playback state and controls. The existing config already sets:

```toml
use_mpris = true
dbus_type = "session"
```

Spotifyd 0.3.4 and newer use a process-unique bus name of the form
`org.mpris.MediaPlayer2.spotifyd.instance<PID>`; older versions used
`org.mpris.MediaPlayer2.spotifyd`. Discover the currently owned matching name
rather than assuming either literal value.

Read properties and subscribe to D-Bus change signals instead of polling on a
short timer. Interpolate progress locally between authoritative position updates.
Spotifyd may transiently reject `Position` while an empty session activates;
treat that single property as zero without discarding valid playback status,
metadata, or volume.
Treat reconnecting to MPRIS as normal runtime behavior: `spotifyd` may start,
stop, or temporarily disappear while the TUI remains open.

Spotifyd exposes `rs.spotifyd.Controls.TransferPlayback` before its MPRIS player
exists. Use that local interface to make Spotifyd active, then rediscover the
process-unique MPRIS name. Do not require the user to select the device from a
phone or another Spotify client. If `playback.startup_uri` is configured, open
it through MPRIS after activation; otherwise preserve Spotify's existing
resumable context. A selection clears the startup URI first, because Spotify can
activate Spotifyd for that selection and the two would otherwise race.

`TransferPlayback` only calls librespot's `Spirc::activate`, which marks the
device active locally. It does not make Spotify treat Spotifyd as the active
device, and the next cluster update naming another device, or none, disconnects
it again and removes its MPRIS name. Never rely on it to make a Web API request
succeed. Spotifyd serves `rs.spotifyd.Controls` only once it has a Spotify
session, although it owns its bus name from launch, so an unknown-object reply
means no session rather than a failed call. zbus method calls have no default
timeout, so the session connection sets one.

Spotifyd does not expose the Linux D-Bus/MPRIS interface on macOS or Windows.
Those platforms therefore use the `local_control` feature patched into the
pinned bundled Spotifyd 0.4.2 source. The daemon listens on an ephemeral
loopback port, writes its current address and a random authentication token to
the platform's per-user local-data directory, and rejects unauthenticated or
non-loopback requests. `LocalControlPlaybackSource` discovers that endpoint on
each request, so a daemon restart can change ports without restarting the TUI.
It exposes the same normalized metadata, progress, artwork URL, activation,
play/pause, previous/next, seek, volume, and exact-URI commands as Linux MPRIS.
This transport never uses the Spotify Web API. The source patch and application
script live in `packaging/spotifyd`; release builds and the Homebrew formula
apply it to the pinned upstream commit before compiling the Rodio backend.
Environment overrides exist for controlled tests, but normal users do not
configure the endpoint or token.

On Linux, album art comes from the MPRIS `mpris:artUrl` value. `ArtworkSource`
enforces HTTPS, download timeouts, transfer and decode limits, downsizes large
images, and keeps a bounded in-memory LRU cache. Catalogue navigation
optimistically prefetches up to four nearby images on a dedicated worker;
the selected image has its own foreground worker and therefore never waits for
speculative work. Cache hits bypass that worker and reach `AppState` before the
next frame, while pending fetch and terminal-encoding results use a 16 ms poll
interval rather than the 250 ms idle interval. Artist pages preview the selected
release artwork and fall back to the artist image when needed. Download/decode
and terminal resize/encoding run on separate workers. `AppState` rejects results
whose track revision is stale. Ghostty uses the detected Kitty protocol;
unsupported terminals use Unicode half blocks, and missing or invalid art
renders a text placeholder. The macOS and Windows playback adapters must supply
equivalent artwork metadata or a documented local alternative.

## Recommended implementation

- Language: Rust.
- TUI: `ratatui` + `crossterm`.
- Linux D-Bus/MPRIS: `zbus` with typed internal adapters.
- Async runtime: `tokio`.
- Images: `ratatui-image`, preferring Kitty graphics with a block-character
  fallback.
- HTTP and image decode: a small client with timeouts plus the `image` crate.
- Errors: typed domain errors internally; concise status messages in the UI.
- Tests: state reducer and formatting tests without a live Spotify account.

Keep these seams explicit:

```text
platform player adapter -> PlaybackSource -> AppState -> Ratatui view
art URL/cache           -> ArtworkSource -------^
keyboard                -> Command dispatcher -> PlaybackSource
Spotify Web API         -> CatalogSource -> BrowserState -> Ratatui view
selected Spotify URI    -> CatalogSource -> Spotifyd, by device ID
```

The view must depend on `AppState`, not D-Bus, HTTP, or subprocess handles. This
is the main test seam.

## Spotify API constraint

Catalogue search uses a user-supplied Spotify developer client ID and
Authorization Code with PKCE. The refresh token is stored in the user's state
directory with owner-only Unix permissions; no client secret is accepted.
`CatalogSource` normalizes Search, artist releases, and album tracks while the
worker owns HTTP and token refresh away from the render/input thread. Selecting
playable content asks the Web API to start it on Spotifyd, so the Web API never
streams audio or becomes the playback transport.
Startup is gated by a two-step setup flow: it persists the user-supplied client
ID without discarding existing configuration, then opens the browser for the
loopback authorization callback. Missing, stale, and corrupt tokens return to
that retryable flow before the player opens.

Home loads inside the same catalogue worker, one `HomeStep` at a time, and the
worker checks for user requests between steps. It must stay on that worker:
PKCE refresh tokens can rotate, so a second token owner could invalidate the
first and force a browser sign-in. For the same reason nothing in the release
scan runs concurrently. `BrowserState` holds `HomePage` outside its history so
sections can update while the user is on another page. Bump
`AUTHORIZATION_VERSION` whenever `AUTHORIZATION_SCOPES` changes so that existing
tokens return to the authorization step instead of failing with `403`.

The new-releases section has no Web API of its own. It lists followed artists,
then requests `album` and `single` separately for each one, because a combined
`include_groups` response is reported to be grouped by type and a small limit
would hide a new single behind older albums. The order is not documented, so
results are always sorted locally. `/artists/{id}/albums` accepts a `limit` of
at most 10, which the February 2026 changelog does not mention; check an
endpoint's reference page rather than relying on the changelog.

Spotify's Development Mode restrictions still apply. Spotify uses
per-developer quota buckets, returns `429` for quota/rate limiting, limits apps
to five allowlisted users, and changed or removed endpoints in 2026. Catalogue
features must remain resilient to `403`/`429` responses.

Primary references:

- https://developer.spotify.com/documentation/web-api/concepts/quota-modes
- https://developer.spotify.com/documentation/web-api/concepts/rate-limits
- https://developer.spotify.com/documentation/web-api/tutorials/code-pkce-flow
- https://developer.spotify.com/documentation/web-api/references/changes/february-2026

## Relevant existing files

- `~/Documents/Repos/dotfiles/spotifyd/spotifyd.conf`
- `~/Documents/Repos/dotfiles/scripts/songchange`
- `~/Documents/Repos/dotfiles/home/modules/media.nix`
- `~/Documents/Repos/dotfiles/home/modules/dotfiles.nix`
- `~/Documents/Repos/dotfiles/hyprland/hyprland.lua`

The dotfiles currently install `spotify-player` and launch `spotify_player` in a
Ghostty window on workspace 10. Preserve that setup until this replacement has
passed its acceptance checks. Integration into NixOS and Hyprland is a final
handoff step, not part of initial scaffolding.

## Distribution and CI implementation

The release infrastructure is implemented in this repository:

- `.github/workflows/ci.yml` runs locked formatting, Clippy, and tests on Linux,
  macOS, and the experimental Windows port; validates the Nix flake; and tests
  the published POSIX installer plus experimental PowerShell groundwork.
  Actions are pinned to immutable commits and untrusted jobs have read-only
  permissions.
- `flake.nix` and `flake.lock` expose the Linux package, app, checks,
  development shell, and `nix/home-manager-module.nix`. The package wraps
  `spotifyd` and systemd tools onto `PATH`, pins the daemon executable for the
  lifecycle adapter, and leaves an existing Spotifyd config unchanged. Raw Nix
  launches get an on-demand transient user unit; Home Manager provides the
  persistent login service.
- `.github/workflows/release.yml` accepts manual non-publishing rehearsals and
  semantic tags. It natively builds Linux x86_64/aarch64 and Apple Silicon
  macOS artifacts, generates checksums, creates GitHub
  provenance attestations, publishes only after every packaging job passes,
  then updates the Homebrew tap after the assets are public. Manual rehearsals
  can explicitly validate deploy-key and branch-policy write access with one
  content-neutral empty commit to the tap's `main` branch.
  Publication relies on automated checks. There is no manual approval file.
- `scripts/install.sh` provides the published HTTPS-only `curl | sh` path for
  Linux and Apple Silicon macOS. It selects the matching release, supports
  pinned versions and user-writable destinations, verifies SHA-256 before
  replacing binaries, preserves existing configuration, installs a pinned
  bundled Spotifyd when necessary on Linux and the compatible patched runtime
  on macOS, creates platform user-startup definitions, and starts them in the
  installation session. Install, upgrade, dependency opt-out, service,
  invalid-version, and tampered-artifact paths have offline tests.
- Direct archives include Spotifyd's GPLv3 licence and publish its complete
  corresponding 0.4.2 source plus the applied patch beside the binaries. Linux
  uses the hash-pinned upstream x86_64 MPRIS build and a native ARM64 source
  build with ALSA, PulseAudio, MPRIS, and Rustls. ARM64 builds in a digest-pinned
  glibc 2.31 container; both Linux artifacts are checked for obsolete OpenSSL
  and newer-than-supported glibc dependencies. Apple Silicon macOS builds the
  Rodio backend plus local control from pinned upstream commit
  `c5b94367014856a8c541dea565cbd332e034fb9e`.
- `packaging/homebrew/spotify-tui.rb.template` is rendered with the tagged source
  checksum and defines the Spotifyd service used by the lifecycle adapter. It is
  styled, audited, installed, and tested on macOS. A successful tag pushes the
  tested formula to `kylescudder/homebrew-tap` using its scoped SSH deploy key
  after the GitHub release assets become public. Release runs are serialized,
  and a formula version guard prevents an older tag rerun from downgrading the
  tap.
- `LICENSE`, `CHANGELOG.md`, the README installation/verification instructions,
  and `docs/releasing.md` complete the operator-facing release surface.

The canonical product repository is `kylescudder/spotify-tui`, and releases
publish formula updates through the existing `kylescudder/homebrew-tap`
repository (the `kylescudder/tap` Homebrew tap). The remaining infrastructure
activation is to enable the required repository protections and attestations
and run the release workflow on GitHub. The scoped cross-repository deploy key
and `HOMEBREW_TAP_SSH_KEY` secret are configured, and their production-branch
write was validated successfully by the manual rehearsal. The workflow stamps
the actual product repository into the release installer at build time, so forks
also remain functional.

Ordinary CI continues exercising Intel macOS and Windows, including the
PowerShell installer. The release workflow excludes both platforms.

## Remaining execution sequence

The Linux MPRIS vertical slice is implemented: the diagnostic has been validated
against Spotifyd 0.4.2, the TUI subscribes to property and seek signals, commands
flow through `PlaybackSource`, and the supervisor automatically activates an
inactive Spotifyd and reconnects with bounded backoff. An optional
`playback.startup_uri` guarantees a playable context without a phone.
Deterministic fake-source tests cover updates, commands, failures, activation,
startup URI loading, manual retry, and daemon recovery; a private-D-Bus test
covers activation and rediscovery across process-unique names. The artwork
vertical slice is also implemented behind `ArtworkSource`, including bounded
fetch/decode, eight-entry in-memory LRU caching, non-blocking nearby-image
prefetch, same-frame cache hits, responsive pending-result polling,
stale-result rejection, Kitty rendering, a half-block fallback, selected-release
previews on artist pages, responsive now-playing and catalogue artwork, and
normal/narrow layout tests. The catalogue vertical
slice is implemented behind `CatalogSource`: PKCE authentication and token
refresh, typed search results, artist releases, album tracks, keyboard history,
stale-result rejection, and exact URI playback on the local Spotifyd device all
have deterministic tests. Catalogue playback deliberately bypasses Spotifyd
0.4.2's off-by-one MPRIS `OpenUri` implementation. Requests name Spotifyd with
`device_id`, because Spotify only sends an untargeted request to a device it
already considers active, while a named idle device runs librespot's `Play`
handler, which activates it and so brings up MPRIS. Spotifyd exposes neither its
name nor its ID locally, so `spotifyd_device` reads `device_name` from the same
config locations and derives the ID as Spotifyd 0.4.2 does, the hex SHA-1 of the
name; recheck this when updating the pin. A `404` retries without a device, since
that ID can be wrong for a config in an unknown location. A final `404` while
Spotifyd is unreachable holds the selection in `AppState` and repeats the Web API
request on the next snapshot, and only a connected player uses `OpenUri`. The
macOS and experimental Windows adapters use the patched Spotifyd runtime.
Controlled tests cover actionable catalogue `403`/`429` mapping.

Live validation on `stevie` has confirmed Spotifyd OAuth, phone-free activation,
automatic recovery after restarting Spotifyd, a successful `nix run .` build,
in-TUI catalogue authorization and search, artist/release navigation, responsive
catalogue imagery, selected-release artwork, instant revisiting of cached or
prefetched images, exact selected-track playback, cached authorization after a
restart, and responsive layouts. Keep those paths in regression coverage, but
they are no longer open implementation tasks.

1. Rehearse the Linux and Apple Silicon macOS release matrix with a manual
   non-publishing workflow run. Check the binaries, Nix packages, POSIX
   installer, and Homebrew formula.
2. On the next tagged release, verify that the workflow publishes and attests
   its archives before updating `Formula/spotify-tui.rb` in
   `kylescudder/homebrew-tap`.
3. Cut over the workstation only after the tagged release succeeds.
   - Update the dotfiles/Home Manager package and Hyprland workspace-10 launch
     command, perform a clean NixOS rebuild, and retain a simple rollback to
     `spotify_player` until the new setup has been used successfully.

## Remaining acceptance checks

Version 1 is complete when all of the following are reproducible after the
remaining implementation:

- Play/pause, previous, next, seek, and volume work through the platform's local
  playback adapter without a Spotify Web API request.
- Cancelling `spotify-tui auth` is safe and leaves any existing Spotifyd
  credential usable.
- Metadata, interpolated progress, and artwork stay correct across ten
  consecutive track changes, including pause/resume and seeks.
- Network loss and restarting Spotifyd do not crash, freeze, or leave stale
  state or artwork onscreen.
- Missing or invalid artwork degrades cleanly.
- An authenticated catalogue user can search artists, albums, tracks, and
  playlists; traverse artist → release → track; start the exact selected URI on
  the active Spotifyd device; see contextual catalogue artwork; and return
  through browser history without blocking playback.
- Catalogue auth cancellation, token refresh, `403`, `429`, network failure,
  and a missing or corrupt cache produce actionable errors and never prevent the
  local controller from launching.
- The complete UI is usable in Ghostty at 80x24 and the normal workspace size,
  in a supported Apple Silicon macOS terminal, and in the documented narrow
  fallback.
- Pull-request CI passes Rust and Nix checks on Linux plus Rust and build checks
  on macOS from a clean checkout.
- `nix build`, `nix flake check`, and the Home Manager integration succeed on a
  clean NixOS system, and the workspace-10 launcher survives a clean rebuild.
- A release rehearsal proves the Nix flake on supported Linux systems and the
  Homebrew formula on supported macOS systems; the formula passes style, audit,
  install, and smoke tests against the tagged source checksum.
- The POSIX installer selects the correct release artifact, rejects checksum
  mismatches, installs Spotifyd plus its licence without elevation by default,
  preserves existing configuration, keeps the required macOS runtime
  compatible, and passes clean install/upgrade/version/service smoke tests on
  every advertised platform.
- Formatting, Clippy, all unit/integration tests, and all packaging checks pass at
  the release commit.

## Recorded Linux live validation

These commands were used on `stevie` inside the graphical session with a track
loaded in Spotifyd:

```bash
playerctl -p spotifyd status
playerctl -p spotifyd metadata
busctl --user list | grep 'org.mpris.MediaPlayer2.spotifyd'
cargo run --bin spotify-tui-diagnose
cargo run --bin spotify-tui
```

The corresponding TUI checks covered Space, `p`/`n`, `h`/`l`, `j`/`k`, daemon
restart recovery, track and artwork changes, catalogue navigation, and
responsive layouts. Keep these commands as a reproducible regression recipe
before the workstation cutover.

## Recorded Apple Silicon macOS live validation

The project owner approved Apple Silicon Homebrew acceptance for `0.1.0` on
2026-09-17 after a staged formula built and installed the bundled patched
Spotifyd, linked successfully after the expected stock-Spotifyd conflict was
resolved, passed `brew test`, reported `spotify-tui 0.1.0`, and ran successfully.
