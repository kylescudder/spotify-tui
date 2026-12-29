# Changelog

All notable changes to Spotify TUI will be documented in this file. The project
uses semantic versioning once public releases begin.

## Unreleased

- Release builds now target Linux x86_64, Linux ARM64 and Apple Silicon macOS.
  Intel macOS and Windows remain in CI as experimental source targets.
  Releases no longer include Intel Mac or Windows binaries or the PowerShell
  installer.

## 0.2.0 - 2026-11-14

- A queue view, opened with `v` from the player, Home, or a catalogue page.
  `j`/`k` select, `d`/`Delete` removes, `J`/`K` reorder, `c` then `y` clears
  manually added tracks, and `R` refreshes. Edits keep automatic context
  tracks, current playback, and history.
- `Q` on Home and catalogue pages queues the selected track or album on
  Spotifyd without interrupting playback.
- Queue edits are checked against a revision inside Spotifyd's event loop, so
  an edit is rejected instead of changing the wrong track after another client
  modifies the queue. A failed or timed-out edit requires a refresh first.
- The macOS and Windows Spotifyd runtimes and the Homebrew formula now include
  a checksum-verified librespot-connect 0.8.0 patch that adds queue editing to
  local control. Stock Linux/MPRIS runtimes and older runtimes show a read-only
  queue with upgrade instructions.
- Reading the queue needs the `user-read-playback-state` Spotify permission,
  so existing users are asked to authorize catalogue access once more.
- Opening the current track's album or artist page now works with Spotifyd's
  `/spotify/track/<id>` MPRIS paths.
- Release publishing names the repository explicitly, so the artifact-only
  publishing job no longer fails while inferring it from Git.
- Dependency updates now come from Renovate instead of Dependabot.

## 0.1.0 - 2026-11-05

- Initial Ratatui application and deterministic playback state model.
- Phone-free Linux startup through Spotifyd's local D-Bus transfer control,
  including automatic recovery after daemon restarts and an optional configured
  startup Spotify URI.
- Automatic cross-platform Spotifyd lifecycle management on TUI launch, retry,
  and post-authentication restart, with Linux systemd/transient-unit, macOS
  launchd/Homebrew, Windows process, and detached fallback adapters.
- Linux Spotifyd MPRIS diagnostic and delegated Spotifyd authentication flow.
- Discovery of Spotifyd's process-unique MPRIS bus name, with compatibility for
  the legacy fixed name.
- Live Linux MPRIS property and seek subscriptions, bounded automatic
  reconnection, and play/pause, track, seek, and volume controls in the TUI.
- Added an authenticated loopback playback adapter for macOS and Windows,
  backed by the pinned bundled Spotifyd runtime, with per-user endpoint
  discovery, phone-free activation, metadata, artwork, progress, every playback
  command, and automatic recovery after daemon restarts.
- Fixed a restart race that could miss Spotifyd's MPRIS name disappearing and
  leave the playback supervisor waiting on the terminated player indefinitely.
- Treat Spotifyd's transient "no position available currently" MPRIS response
  as position zero instead of discarding otherwise valid playback state.
- Made the private D-Bus restart regression test use its own temporary socket
  and session configuration so it runs deterministically in Nix build sandboxes.
- A live now-playing view with track metadata, interpolated progress, playback
  state, volume, and discoverable arrow-key and Vim-style bindings.
- Asynchronous album artwork from Spotifyd metadata with HTTPS, download and
  decode limits, a bounded in-memory cache, stale-track protection, Ghostty
  Kitty graphics, Unicode half-block fallback, clean borderless presentation,
  bounded responsive placement, vertically centred compact playback details,
  and placeholders that clear once artwork is ready.
- TOML configuration with built-in and custom colour themes.
- Required two-step first-run setup for Spotify Web API catalogue access. The
  TUI now collects and safely appends the client ID configuration, requires
  browser-based PKCE authentication, verifies the owner-only token cache before
  opening the player, and refreshes tokens without a client secret.
- Keyboard-first search across artists, albums, tracks, and playlists, with
  artist release pages, album track pages, navigation history, asynchronous
  loading, and local Spotifyd playback for selected content.
- Contextual artist and album imagery in responsive catalogue views, using the
  existing bounded asynchronous artwork cache and narrow-layout fallback.
- Artist-page artwork now follows the selected release, falling back to the
  artist image, while a separate speculative worker prefetches nearby images
  into the shared LRU cache without blocking foreground artwork.
- A Home page that opens on launch with recently played tracks, recent releases
  from followed artists, your playlists, and your top artists. Sections load
  and fail independently, update while you browse, are cached for six hours,
  and can be reordered, disabled, or tuned under `[home]`.
- Home needs additional Spotify permissions, so existing users are asked to
  authorize once more on their next launch.
- `Esc` on the player now opens Home instead of quitting; `q` and `Ctrl-C` still
  quit. `H` opens Home from any page.
- Selecting a track or playlist now targets Spotifyd by device ID, so it plays
  straight after login instead of dropping to "spotifyd is disconnected", and
  always plays locally rather than on another active device. A selection made
  while Spotifyd is still starting waits for it, a stopped daemon is restarted,
  and `playback.startup_uri` no longer replaces what was just selected.
- Activation failures are now shown instead of leaving a stale disconnected
  screen, including when Spotifyd has no Spotify session yet, and D-Bus calls
  time out so a stuck Spotifyd cannot block the retry key.
- Cached artwork now bypasses the worker queue and is applied before drawing the
  next frame; pending downloads and terminal encoding are checked every 16 ms
  instead of waiting for the 250 ms idle input tick.
- Start catalogue tracks through Spotify playback with an exact URI offset,
  working around Spotifyd 0.4.2's one-based/zero-based MPRIS `OpenUri` bug while
  retaining the selected album as the playback context.
- Fall back to the same selected track through local Spotifyd control when the
  Web API temporarily returns `404` because it cannot see an active device,
  instead of replacing the player with a fatal catalogue error.
- Added deterministic catalogue failure coverage for actionable Spotify Web API
  `403` permission and `429` quota responses.
- Removed the planned audio spectrum from the product scope and dropped the
  unused `cava` dependency from Nix and Homebrew packaging.
- Locked Nix flake, Homebrew formula automation, cross-platform release assets,
  direct POSIX and PowerShell installers, checksums, and build provenance.
- Bound public and per-platform release approvals to the exact Cargo package
  version so a version bump automatically invalidates stale readiness state.
- Added a Balm-style, write-scoped Homebrew tap deploy key, an explicit
  content-neutral production-branch write check, release serialization, and a
  downgrade guard. Tested assets are now published before the formula is
  exposed, so Homebrew never points at a missing archive.
- Preserve LF endings for shell scripts and patches during Windows checkouts so
  the patched Spotifyd release build applies cleanly.
- Run the cross-platform Spotifyd release commands explicitly under Bash so
  their multiline continuations are not parsed as PowerShell on Windows.
- Keep the installers' unstamped-repository sentinel separate from their
  release-stamped default, and validate staged Homebrew Ruby files in formula
  mode from a disposable local tap during release rehearsals and normal macOS
  CI.
- Build the Linux ARM64 Spotifyd runtime natively in a pinned glibc 2.31
  container with ALSA, PulseAudio, MPRIS, and Rustls because the upstream
  archive requires obsolete OpenSSL 1.1 libraries; CI now rejects both obsolete
  OpenSSL and newer-than-supported glibc dependencies before packaging Linux.
- Self-contained direct archives with a pinned Spotifyd runtime, verified
  corresponding source and licence, safe config defaults, and user-level
  startup integration that starts the daemon during installation.
- A Homebrew Spotifyd service and Nix wrapper support for zero-command daemon
  startup outside Home Manager.
