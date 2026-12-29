// Debug-build-only marker for scripts/measure. Release builds emit nothing.

#[cfg(debug_assertions)]
pub fn capture_shown() {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or(0);
    eprintln!("INTEND_CAPTURE_READY {ms}");
}
