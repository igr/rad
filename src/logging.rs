//! Minimal logger: stderr plus a file under the data directory (Finder launches have no stderr).

use std::io::Write;
use std::sync::Mutex;

struct Logger {
    file: Option<Mutex<std::fs::File>>,
}

impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        let target = metadata.target();
        metadata.level() <= log::Level::Info || target == "rad" || target.starts_with("rad::")
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let message = record.args().to_string();
        if closed_window_note(&message) {
            return;
        }
        let line = format!(
            "{:?} {} {}: {}\n",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or_default(),
            record.level(),
            record.target(),
            message
        );
        let _ = std::io::stderr().write_all(line.as_bytes());
        if let Some(f) = &self.file
            && let Ok(mut f) = f.lock()
        {
            let _ = f.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {}
}

/// GPUI's error when macOS tells a closed window that it lost the focus: GPUI dropped the window
/// already, so nothing is wrong.
fn closed_window_note(message: &str) -> bool {
    message.starts_with("handling active status change for window")
        && message.ends_with("window not found")
}

pub fn init() {
    let dir = crate::projects::persistence::data_dir().join("logs");
    let _ = std::fs::create_dir_all(&dir);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("rad.log"))
        .ok()
        .map(Mutex::new);
    let logger = Box::leak(Box::new(Logger { file }));
    if log::set_logger(logger).is_ok() {
        log::set_max_level(log::LevelFilter::Debug);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::Log;

    fn debug(target: &str) -> log::Metadata<'_> {
        log::Metadata::builder()
            .level(log::Level::Debug)
            .target(target)
            .build()
    }

    #[test]
    fn the_note_about_a_closed_windows_focus_is_left_out() {
        assert!(closed_window_note(
            "handling active status change for window WindowId(2v1): window not found"
        ));
        assert!(!closed_window_note("window not found"));
        assert!(!closed_window_note(
            "handling active status change for window WindowId(2v1): out of memory"
        ));
    }

    #[test]
    fn only_rads_own_debug_logs_pass() {
        let logger = Logger { file: None };
        assert!(logger.enabled(&debug("rad")));
        assert!(logger.enabled(&debug("rad::language")));
        assert!(!logger.enabled(&debug("radix")));
        assert!(!logger.enabled(&debug("gpui::window")));
    }
}
