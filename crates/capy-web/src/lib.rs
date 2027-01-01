//! `capy-web`: the capy UI in a browser, served from this machine (D43). A thin transport over
//! the shared commands of `capy-host` (D42): no UI logic here or in `capyd`.

pub mod auth;
pub mod heartbeat;
pub mod server;
pub mod sessions;
pub mod state;
