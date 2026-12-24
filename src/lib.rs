//! Library surface of `obsidian-mcp-rs`.
//!
//! The binary (`src/main.rs`) is a thin CLI/transport wrapper over these
//! modules; exposing them as a library also lets `benches/` and integration
//! tests link against the domain logic.

pub mod error;
pub mod handler;
#[cfg(feature = "http")]
pub mod http;
pub mod install;
pub mod parent;
pub mod tools;
pub mod update;
pub mod vault;

mod yaml;

fn utc_timestamp(timestamp: jiff::Timestamp) -> String {
    let format = match timestamp.subsec_nanosecond() {
        0 => "%FT%T+00:00",
        n if n % 1_000_000 == 0 => "%FT%T%.3f+00:00",
        n if n % 1_000 == 0 => "%FT%T%.6f+00:00",
        _ => "%FT%T%.9f+00:00",
    };
    timestamp.strftime(format).to_string()
}
