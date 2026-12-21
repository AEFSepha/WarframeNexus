use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct Arguments {
    pub directory: PathBuf,
    pub desktop: bool,
    pub silent: bool,
    pub auto_install: bool,
    pub accepted: bool,
    pub help: bool,
    pub uninstall: bool,
    pub erase_data: bool,
    pub confirmed: bool,
    pub relocated: bool,
    pub update: bool,
    pub wait_pid: Option<u32>,
    pub ready_file: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
}

impl Arguments {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut result = Self {
            directory: default_directory(),
            desktop: true,
            silent: false,
            auto_install: false,
            accepted: false,
            help: false,
            uninstall: cfg!(nexus_uninstall),
            erase_data: false,
            confirmed: false,
            relocated: false,
            update: false,
            wait_pid: None,
            ready_file: None,
            data_dir: None,
        };
        let mut args = args.into_iter();
        let mut explicit_directory = false;
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--dir") => {
                    explicit_directory = true;
                    result.directory = args
                        .next()
                        .ok_or("После --dir укажи папку установки.")?
                        .into()
                }
                Some("--no-desktop") => result.desktop = false,
                Some("--update") => result.update = true,
                Some("--wait-for-pid") => {
                    let pid = args
                        .next()
                        .and_then(|v| v.to_str().and_then(|s| s.parse::<u32>().ok()))
                        .filter(|pid| *pid > 0)
                        .ok_or("Некорректный процесс Nexus")?;
                    result.wait_pid = Some(pid);
                }
                Some("--ready-file") => {
                    result.ready_file = Some(args.next().ok_or("Не указан файл готовности")?.into())
                }
                Some("--data-dir") => {
                    result.data_dir = Some(args.next().ok_or("Не указана папка данных")?.into())
                }
                Some("--expected-version") => {
                    let expected = args.next().ok_or("Не указана ожидаемая версия")?;
                    if expected != env!("CARGO_PKG_VERSION") {
                        return Err("Версия установщика отличается от выбранного обновления. Скачай его заново.".into());
                    }
                }
                Some("--silent") => result.silent = true,
                Some("--auto-install") => result.auto_install = true,
                Some("--uninstall") => result.uninstall = true,
                Some("--auto-uninstall") => {
                    result.uninstall = true;
                    result.auto_install = true;
                }
                Some("--erase-data") => result.erase_data = true,
                Some("--keep-data") => result.erase_data = false,
                Some("--confirm-uninstall") => result.confirmed = true,
                Some("--confirm-remove-data") => {
                    result.confirmed = true;
                    result.accepted = true;
                }
                Some("--relocated") => result.relocated = true,
                Some("--accept-license") => result.accepted = true,
                Some("--help" | "-h") => result.help = true,
                _ => return Err(format!("Неизвестный параметр: {}", arg.to_string_lossy())),
            }
        }
        if result.update && (result.uninstall || !explicit_directory) {
            return Err("Для обновления укажи папку Nexus; режим удаления недопустим.".into());
        }
        if !result.update
            && (result.wait_pid.is_some()
                || result.ready_file.is_some()
                || result.data_dir.is_some())
        {
            return Err("Параметры передачи приложения допустимы только при обновлении.".into());
        }
        if result.data_dir.as_ref().is_some_and(|p| !p.is_absolute()) {
            return Err("Укажи полный путь к данным Nexus.".into());
        }
        if result.uninstall && (result.silent || result.auto_install) {
            if !result.confirmed || (result.erase_data && !result.accepted) {
                return Err("Подтверди удаление: --confirm-uninstall; для удаления данных — --confirm-remove-data.".into());
            }
        } else if (result.silent || result.auto_install) && !result.accepted {
            return Err("Для автоматической установки необходимо --accept-license.".into());
        }
        Ok(result)
    }
}

pub fn default_directory() -> PathBuf {
    #[cfg(windows)]
    if let Some(path) = previous_directory() {
        return path;
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Programs")
        .join("Warframe Nexus")
}

#[cfg(windows)]
fn previous_directory() -> Option<PathBuf> {
    use windows::{Win32::System::Registry::*, core::w};
    let mut buffer = vec![0u16; 32768];
    let mut bytes = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{39B4D931-4C96-4C13-AF87-68D1860E4977}_is1"
            ),
            w!("InstallLocation"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if status.is_err() {
        return None;
    }
    let length = buffer.iter().position(|v| *v == 0)?;
    let path = PathBuf::from(String::from_utf16_lossy(&buffer[..length]));
    path.join("nexus-desktop.exe").is_file().then_some(path)
}

pub fn validate_directory(path: &Path) -> Result<(), String> {
    if !path.is_absolute() || path.parent().is_none() {
        return Err(
            "Выбери отдельную папку с полным путём, например D:\\Games\\Warframe Nexus.".into(),
        );
    }
    let text = path.to_string_lossy();
    if text.contains(['"', '\n', '\r', '\0', '%']) || text.len() > 200 {
        return Err("Выбери более короткий путь без кавычек, % и переносов строки.".into());
    }
    if path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("Путь не должен содержать переходы ..".into());
    }
    if path.is_file() {
        return Err("Этот путь занят файлом. Выбери папку.".into());
    }
    Ok(())
}

#[derive(Debug)]
pub enum Event {
    Preparing,
    Log(PathBuf),
    Progress(u32),
    Finishing,
}
pub struct Installed {
    pub log: PathBuf,
    pub restart: bool,
}

pub fn progress(text: &str) -> Option<u32> {
    let (current, total) = text.trim().split_once('/')?;
    let current = current.parse::<u64>().ok()?;
    let total = total.parse::<u64>().ok()?;
    if total == 0 || current > total {
        return None;
    }
    Some(((current.saturating_mul(100) / total) as u32).min(99))
}

// Every invocation owns a directory created exclusively; never reuse an extracted engine.
struct WorkDir(PathBuf);
impl WorkDir {
    fn create() -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        for attempt in 0..10 {
            let path = std::env::temp_dir().join(format!(
                "NexusSetup-{}-{stamp}-{attempt}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("Не удалось подготовить временную папку: {e}")),
            }
        }
        Err("Не удалось создать временную папку установки.".into())
    }
}
impl Drop for WorkDir {
    fn drop(&mut self) {
        for name in ["engine.exe", "progress.txt"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

#[cfg(windows)]
pub fn nexus_running(directory: &Path) -> bool {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::{Diagnostics::ToolHelp::*, Threading::*},
    };
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|v| *v == 0)
                    .unwrap_or(entry.szExeFile.len());
                if String::from_utf16_lossy(&entry.szExeFile[..end])
                    .eq_ignore_ascii_case("nexus-desktop.exe")
                    && let Ok(process) = OpenProcess(
                        PROCESS_QUERY_LIMITED_INFORMATION,
                        false,
                        entry.th32ProcessID,
                    )
                {
                    let mut buffer = vec![0u16; 32768];
                    let mut length = buffer.len() as u32;
                    if QueryFullProcessImageNameW(
                        process,
                        PROCESS_NAME_WIN32,
                        windows::core::PWSTR(buffer.as_mut_ptr()),
                        &mut length,
                    )
                    .is_ok()
                    {
                        let running = String::from_utf16_lossy(&buffer[..length as usize]);
                        let target = directory.join("nexus-desktop.exe");
                        let target = std::fs::canonicalize(&target).unwrap_or(target);
                        found = running.trim_start_matches("\\\\?\\").eq_ignore_ascii_case(
                            target.to_string_lossy().trim_start_matches("\\\\?\\"),
                        );
                    }
                    let _ = CloseHandle(process);
                    if found {
                        break;
                    }
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
        found
    }
}

pub fn install_mode(
    directory: &Path,
    desktop: bool,
    update: bool,
    mut emit: impl FnMut(Event),
) -> Result<Installed, String> {
    validate_directory(directory)?;
    if update && !directory.join("nexus-desktop.exe").is_file() {
        return Err("В выбранной папке не найден установленный Nexus.".into());
    }
    #[cfg(windows)]
    if nexus_running(directory) {
        return Err(
            "Закрой Warframe Nexus перед установкой или обновлением и попробуй снова.".into(),
        );
    }
    emit(Event::Preparing);
    let work = WorkDir::create()?;
    let engine = work.0.join("engine.exe");
    let progress_file = work.0.join("progress.txt");
    let logs = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("WarframeNexus")
        .join("Installer");
    fs::create_dir_all(&logs).map_err(|e| format!("Не удалось создать папку журнала: {e}"))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let log = logs.join(format!("setup-{}-{stamp}.log", std::process::id()));
    emit(Event::Log(log.clone()));
    let bytes = payload();
    if bytes.is_empty() {
        return Err("В этой сборке отсутствуют файлы приложения. Пересобери установщик через build-installer.ps1.".into());
    }
    fs::write(&engine, bytes).map_err(|e| format!("Не удалось распаковать установщик: {e}"))?;
    let mut command = Command::new(&engine);
    command
        .args([
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/SP-",
            "/NORESTART",
            "/NOCANCEL",
            "/RESTARTEXITCODE=3010",
            "/LANG=russian",
        ])
        .arg(format!("/DIR={}", directory.display()))
        .arg(format!("/LOG={}", log.display()))
        .arg(format!("/NEXUSPROGRESS={}", progress_file.display()));
    if !update {
        command.arg(format!(
            "/TASKS={}",
            if desktop { "desktopicon" } else { "" }
        ));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW, no console flash.
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("Не удалось запустить установку: {e}"))?;
    let mut previous = 0;
    let status = loop {
        if let Ok(text) = fs::read_to_string(&progress_file)
            && let Some(value) = progress(&text)
            && value > previous
        {
            previous = value;
            emit(Event::Progress(value));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(75)),
            Err(_) => {
                break child.wait().map_err(|e| {
                    format!(
                        "Не удалось дождаться установки: {e}. Журнал: {}",
                        log.display()
                    )
                })?;
            }
        }
    };
    emit(Event::Finishing);
    let code = status.code().unwrap_or(-1);
    if code != 0 && code != 3010 {
        return Err(format!(
            "Установка не завершена (код {code}). Проверь свободное место и доступ к папке.\nЖурнал: {}",
            log.display()
        ));
    }
    if !directory.join("nexus-desktop.exe").is_file() {
        return Err(format!(
            "Файл приложения не найден после установки.\nЖурнал: {}",
            log.display()
        ));
    }
    Ok(Installed {
        log,
        restart: code == 3010,
    })
}

#[cfg(nexus_payload)]
fn payload() -> &'static [u8] {
    include_bytes!(env!("NEXUS_SETUP_ENGINE"))
}
#[cfg(not(nexus_payload))]
fn payload() -> &'static [u8] {
    &[]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn update_requires_target_and_valid_handoff_arguments() {
        let parse = |args: &[&str]| Arguments::parse(args.iter().map(OsString::from));
        assert!(parse(&["--update"]).is_err());
        assert!(parse(&["--wait-for-pid", "1"]).is_err());
        assert!(parse(&["--update", "--dir", "D:\\Nexus", "--uninstall"]).is_err());
        assert!(parse(&["--update", "--dir", "D:\\Nexus", "--wait-for-pid", "0"]).is_err());
        assert!(
            parse(&[
                "--update",
                "--dir",
                "D:\\Nexus",
                "--expected-version",
                "0.0.0"
            ])
            .is_err()
        );
        let args = parse(&[
            "--update",
            "--dir",
            "D:\\Nexus",
            "--wait-for-pid",
            "42",
            "--expected-version",
            env!("CARGO_PKG_VERSION"),
            "--auto-install",
            "--accept-license",
        ])
        .unwrap();
        assert!(args.update && args.auto_install);
        assert_eq!(args.wait_pid, Some(42));
    }
    #[test]
    fn reports_real_progress_and_reserves_completion_for_success() {
        assert_eq!(progress("50/100\r\n"), Some(50));
        assert_eq!(progress("100/100"), Some(99));
        for bad in ["1/0", "300/100", "-1/20", "partial", "1/"] {
            assert_eq!(progress(bad), None);
        }
    }
    #[test]
    fn unattended_install_requires_explicit_license_acceptance() {
        assert!(Arguments::parse([OsString::from("--silent")]).is_err());
        assert!(Arguments::parse([OsString::from("--auto-install")]).is_err());
        assert!(
            Arguments::parse(
                ["--silent", "--accept-license", "--dir", "D:\\Тест Nexus"].map(OsString::from)
            )
            .is_ok()
        );
        assert!(Arguments::parse([OsString::from("--unknown")]).is_err());
    }
    #[test]
    fn incomplete_path_argument_is_rejected() {
        assert!(Arguments::parse([OsString::from("--dir")]).is_err());
    }
    #[test]
    fn unattended_removal_requires_separate_destructive_confirmation() {
        let parse = |args: &[&str]| Arguments::parse(args.iter().map(OsString::from));
        assert!(parse(&["--uninstall", "--silent"]).is_err());
        let keep = parse(&["--uninstall", "--silent", "--confirm-uninstall"]).unwrap();
        assert!(!keep.erase_data);
        assert!(
            parse(&[
                "--uninstall",
                "--silent",
                "--erase-data",
                "--confirm-uninstall"
            ])
            .is_err()
        );
        assert!(
            parse(&[
                "--uninstall",
                "--silent",
                "--erase-data",
                "--confirm-remove-data"
            ])
            .is_ok()
        );
    }
    #[test]
    fn unsafe_destinations_are_rejected() {
        for path in [
            "",
            "relative",
            "D:\\",
            "D:\\Nexus\\..\\Windows",
            "D:\\%TEMP%\\Nexus",
        ] {
            assert!(validate_directory(Path::new(path)).is_err(), "{path}");
        }
        #[cfg(windows)]
        assert!(validate_directory(Path::new("D:\\Игры\\Warframe Nexus")).is_ok());
    }
}
