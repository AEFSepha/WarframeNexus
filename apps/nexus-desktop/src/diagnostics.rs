//! Local-only launch diagnostics. No network reporting or user content is recorded.
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::OnceLock,
};
static LOG: OnceLock<PathBuf> = OnceLock::new();
const MAX_LOG: u64 = 1024 * 1024;
fn open_log(directory: &Path) -> std::io::Result<PathBuf> {
    fs::create_dir_all(directory)?;
    let path = directory.join("startup.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG) {
        let previous = directory.join("startup.previous.log");
        if previous.exists() {
            fs::remove_file(&previous)?;
        }
        fs::rename(&path, previous)?;
    }
    OpenOptions::new().create(true).append(true).open(&path)?;
    Ok(path)
}
pub fn init() {
    let directory = std::env::var_os("NEXUS_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|p| p.join("data")))
        });
    let path = directory
        .and_then(|d| open_log(&d).ok())
        .or_else(|| open_log(&std::env::temp_dir().join("WarframeNexus")).ok());
    if let Some(path) = path {
        let _ = LOG.set(path);
    }
    note(&format!(
        "Launch {} exe={:?} cwd={:?}",
        env!("CARGO_PKG_VERSION"),
        std::env::current_exe(),
        std::env::current_dir()
    ));
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        note(&format!(
            "PANIC: {info}\n{}",
            std::backtrace::Backtrace::force_capture()
        ));
        previous(info);
    }));
}
pub fn note(message: &str) {
    if let Some(path) = LOG.get()
        && let Ok(mut file) = OpenOptions::new().append(true).open(path)
    {
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let _ = writeln!(file, "{time} pid={} {message}", std::process::id());
        let _ = file.flush();
    }
}
pub fn fatal(message: &str) {
    note(message);
    #[cfg(windows)]
    {
        use windows::{
            Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
            core::PCWSTR,
        };
        let text = format!(
            "Не удалось запустить Nexus.\n\n{message}\n\nЖурнал: {}",
            LOG.get()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        );
        let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let title: Vec<u16> = "Warframe Nexus".encode_utf16().chain(Some(0)).collect();
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(text.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagnostics_preserve_and_rotate_logs() -> std::io::Result<()> {
        let folder = std::env::temp_dir().join(format!(
            "nexus-log-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = open_log(&folder)?;
        fs::write(&path, "old session")?;
        assert_eq!(open_log(&folder)?, path);
        assert_eq!(fs::read_to_string(&path)?, "old session");
        fs::write(&path, vec![b'x'; MAX_LOG as usize + 1])?;
        open_log(&folder)?;
        assert_eq!(fs::metadata(&path)?.len(), 0);
        assert_eq!(
            fs::metadata(folder.join("startup.previous.log"))?.len(),
            MAX_LOG + 1
        );
        fs::remove_dir_all(folder)
    }
}
