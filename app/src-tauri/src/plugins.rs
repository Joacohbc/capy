//! `capy-plugin://<id>/<path>`: the desktop's route to plugin files and app icons. Manifests,
//! permissions and samplers live in `capy_host::plugins`, shared with `capy-web`.

use std::sync::Arc;

use capy_host::plugins::{Plugins, PollSink};
use tauri::http::{Response, StatusCode};
use tauri::{AppHandle, Emitter};

pub fn serve(plugins: &Plugins, request: &tauri::http::Request<Vec<u8>>) -> Response<Vec<u8>> {
    let uri = request.uri();
    let asset = plugins.asset(uri.host().unwrap_or_default(), uri.path(), uri.query());
    Response::builder()
        .status(StatusCode::from_u16(asset.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        .header("Content-Type", asset.mime)
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", asset.cache)
        .body(asset.body)
        .unwrap_or_default()
}

/// Samples go to the window that subscribed, as a `plugin-poll` event.
pub fn sink(app: AppHandle) -> PollSink {
    Arc::new(move |window, payload| {
        let _ = app.emit_to(window, "plugin-poll", payload);
    })
}
