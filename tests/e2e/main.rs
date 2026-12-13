//! End-to-end journeys through the real `spotify-tui` binary.
//!
//! Each test starts the compiled binary in a pseudo-terminal with its own
//! temporary home, then drives it with key presses and reads the screen.
//! Only services outside this repository are replaced, at the boundary where
//! the app talks to them: Spotifyd (over MPRIS on a private D-Bus on Linux, and
//! its authenticated loopback control protocol everywhere) and Spotify's
//! accounts service and Web API (through the loopback-only
//! `SPOTIFY_TUI_*_BASE_URL` overrides). See `support/` for those stand-ins.
//!
//! The terminal journeys need a Unix pseudo-terminal; only the command-line
//! contract runs on Windows.

mod cli;

#[cfg(unix)]
mod catalogue;
#[cfg(unix)]
mod home;
#[cfg(unix)]
mod onboarding;
#[cfg(unix)]
mod playback;
#[cfg(unix)]
mod queue;
#[cfg(unix)]
mod recovery;
#[cfg(unix)]
mod session;
#[cfg(unix)]
mod support;
#[cfg(unix)]
mod terminal;
