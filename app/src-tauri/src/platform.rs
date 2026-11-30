//! WebKitGTK tuning applied before the webview starts.

const GPU_COMPOSITING_ENV: &str = "CAPY_GPU_COMPOSITING";
const WEBKIT_COMPOSITING_ENV: &str = "WEBKIT_DISABLE_COMPOSITING_MODE";

pub fn gpu_compositing_enabled() -> bool {
    std::env::var(GPU_COMPOSITING_ENV).is_ok_and(|v| v == "1")
}

/// Accelerated compositing costs ~100 MB on NVIDIA with no benefit for a canvas/DOM UI (D17).
pub fn configure_webkit() {
    if gpu_compositing_enabled() || std::env::var_os(WEBKIT_COMPOSITING_ENV).is_some() {
        return;
    }
    std::env::set_var(WEBKIT_COMPOSITING_ENV, "1");
}
