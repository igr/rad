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
        let line = format!(
            "{:?} {} {}: {}\n",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or_default(),
            record.level(),
            record.target(),
            record.args()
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

pub fn init() {
    let dir = crate::workspace::persistence::data_dir().join("logs");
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
    fn only_rads_own_debug_logs_pass() {
        let logger = Logger { file: None };
        assert!(logger.enabled(&debug("rad")));
        assert!(logger.enabled(&debug("rad::language")));
        assert!(!logger.enabled(&debug("radix")));
        assert!(!logger.enabled(&debug("gpui::window")));
    }
}
