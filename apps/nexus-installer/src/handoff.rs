use std::{
    fs,
    io::Write,
    path::Path,
    time::{Duration, Instant},
};
pub fn acknowledge(path: &Path) -> Result<(), String> {
    let parent = path.parent().ok_or("Некорректный файл готовности")?;
    let temp = fs::canonicalize(std::env::temp_dir()).map_err(|e| e.to_string())?;
    let actual = fs::canonicalize(parent).map_err(|e| e.to_string())?;
    if actual.parent() != Some(temp.as_path())
        || actual
            .file_name()
            .is_none_or(|n| !n.to_string_lossy().starts_with("NexusUpdateHandoff-"))
        || path.file_name().is_none_or(|n| n != "ready")
    {
        return Err("Некорректная папка передачи обновления.".into());
    }
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(b"nexus-update-ready-v1")
        .map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
}
pub fn alive(pid: u32) -> Result<bool, String> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::{Foundation::*, System::Threading::*};
        let handle = match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(h) => h,
            Err(_) => {
                if GetLastError() == ERROR_INVALID_PARAMETER {
                    return Ok(false);
                }
                return Err("Не удалось дождаться закрытия Nexus.".into());
            }
        };
        let status = WaitForSingleObject(handle, 0);
        let _ = CloseHandle(handle);
        if status == WAIT_FAILED {
            return Err("Не удалось проверить процесс Nexus.".into());
        }
        Ok(status == WAIT_TIMEOUT)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Ok(false)
    }
}
pub fn wait(pid: u32) -> Result<(), String> {
    let began = Instant::now();
    while alive(pid)? {
        if began.elapsed() > Duration::from_secs(90) {
            return Err("Nexus ещё не закрылся. Закрой приложение и повтори обновление.".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ready_ack_requires_private_temp_folder_and_cannot_overwrite() {
        let root = std::env::temp_dir().join(format!(
            "NexusUpdateHandoff-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let path = root.join("ready");
        acknowledge(&path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"nexus-update-ready-v1");
        assert!(acknowledge(&path).is_err());
        assert!(acknowledge(&root.join("other")).is_err());
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    #[cfg(windows)]
    fn process_status_recognizes_live_and_exited_child() {
        let mut child = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "exit", "0"])
            .spawn()
            .unwrap();
        child.wait().unwrap();
        assert!(!alive(child.id()).unwrap());
        assert!(alive(std::process::id()).unwrap());
    }
}
