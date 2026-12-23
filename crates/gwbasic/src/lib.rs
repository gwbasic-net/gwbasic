//! The parts of `gwbasic` that talk to the system.
#[cfg(unix)]
pub mod coreaudio;
pub mod hostfs;
#[cfg(unix)]
pub mod serial;
pub mod sound;
