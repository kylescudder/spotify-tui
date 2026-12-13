//! Shared harness for the end-to-end journeys.
//!
//! Some helpers serve only one platform's journeys (the D-Bus player is Linux
//! only, for example), so unused-code warnings are expected per platform.
#![allow(dead_code)]

pub mod app;
#[cfg(target_os = "linux")]
pub mod mpris;
pub mod sandbox;
pub mod spotify;
pub mod spotifyd;
pub mod terminal;
