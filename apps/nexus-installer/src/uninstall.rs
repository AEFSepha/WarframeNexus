use crate::engine::{self, Arguments, Event, Installed};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const MARKER: &str = "39B4D931-4C96-4C13-AF87-68D1860E4977";

fn validate_installation(directory: &Path) -> Result<PathBuf, String> {
    engine::validate_directory(directory)?;
    let root =
        fs::canonicalize(directory).map_err(|e| format!("Папка приложения недоступна: {e}"))?;
    let marker = fs::read_to_string(root.join("nexus-installation.id")).map_err(|_| "В этой папке не найдена регистрация Nexus. Переустанови приложение новым установщиком.")?;
    if marker.trim() != MARKER
        || (root.join("nexus-desktop.exe").exists() && !root.join("unins000.exe").is_file())
    {
        return Err("Не найдены файлы удаления Warframe Nexus.".into());
    }
    Ok(root)
}

/// Move the installed launcher outside the installation before running Inno,
/// so the uninstaller can remove the launcher without requiring a restart.
pub fn relocate(args: &Arguments) -> Result<bool, String> {
    if args.relocated {
        return Ok(false);
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if exe
        .parent()
        .is_none_or(|parent| !parent.join("nexus-installation.id").is_file())
    {
        return Ok(false); // Public setup can also remove an installation in-place.
    }
    validate_installation(exe.parent().unwrap())?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let work = std::env::temp_dir().join(format!("NexusRemove-{}-{stamp}", std::process::id()));
    fs::create_dir(&work).map_err(|e| e.to_string())?;
    let copy = work.join("nexus-remove.exe");
    fs::copy(&exe, &copy).map_err(|e| e.to_string())?;
    let mut command = Command::new(&copy);
    command
        .args(std::env::args_os().skip(1))
        .args(["--uninstall", "--relocated", "--dir"])
        .arg(exe.parent().unwrap());
    command
        .spawn()
        .map_err(|e| format!("Не удалось открыть окно удаления: {e}"))?;
    Ok(true)
}

pub fn cleanup_relocated(relocated: bool) {
    if !relocated {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let Some(dir) = exe.parent() else {
            return;
        };
        let Ok(temp) = fs::canonicalize(std::env::temp_dir()) else {
            return;
        };
        let Ok(parent) = fs::canonicalize(dir.parent().unwrap_or(dir)) else {
            return;
        };
        if parent != temp
            || exe
                .file_name()
                .is_none_or(|name| name != "nexus-remove.exe")
            || dir
                .file_name()
                .is_none_or(|name| !name.to_string_lossy().starts_with("NexusRemove-"))
        {
            return;
        }
        // Only these two verified, absolute temporary paths are removed. No
        // recursion, shell interpolation, external downloads or profile scripts.
        let quote = |p: &Path| format!("'{}'", p.to_string_lossy().replace('\'', "''"));
        let script = format!(
            "Wait-Process -Id {} -ErrorAction SilentlyContinue; Remove-Item -LiteralPath {} -Force -ErrorAction SilentlyContinue; Remove-Item -LiteralPath {} -ErrorAction SilentlyContinue",
            std::process::id(),
            quote(&exe),
            quote(dir)
        );
        let _ = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &script,
            ])
            .creation_flags(0x08000000)
            .spawn();
    }
}

fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        } // Includes junctions.
    }
    meta.file_type().is_symlink()
}

/// Remove only Nexus's own data directory. Never follow symlinks/junctions or
/// recursively delete the installation directory, which may contain user files.
fn remove_data(path: &Path) -> std::io::Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if is_link(&meta) {
        #[cfg(windows)]
        let directory_link = {
            use std::os::windows::fs::MetadataExt;
            meta.file_attributes() & 0x10 != 0
        };
        #[cfg(not(windows))]
        let directory_link = false;
        if directory_link {
            fs::remove_dir(path)
        } else {
            fs::remove_file(path)
        }
    } else if meta.is_dir() {
        for item in fs::read_dir(path)? {
            remove_data(&item?.path())?;
        }
        fs::remove_dir(path)
    } else {
        fs::remove_file(path)
    }
}

pub fn remove(
    directory: &Path,
    erase: bool,
    mut emit: impl FnMut(Event),
) -> Result<Installed, String> {
    let root = validate_installation(directory)?;
    #[cfg(windows)]
    if engine::nexus_running(&root) {
        return Err("Сначала закрой Warframe Nexus, затем повтори удаление.".into());
    }
    emit(Event::Preparing);
    let logs = std::env::temp_dir();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let log = logs.join(format!("NexusUninstall-{}-{stamp}.log", std::process::id()));
    emit(Event::Log(log.clone()));
    let mut command = Command::new(root.join("unins000.exe"));
    command
        .args([
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/NOCANCEL",
            "/NEXUSENGINE=1",
        ])
        .arg(format!("/LOG={}", log.display()))
        .current_dir(&logs);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let status = if root.join("unins000.exe").exists() {
        Some(
            command
                .status()
                .map_err(|e| format!("Не удалось начать удаление: {e}"))?,
        )
    } else {
        None
    };
    if let Some(status) = status
        && !status.success()
    {
        return Err(format!(
            "Удаление не завершено (код {}). Закрой Nexus и попробуй снова.\nЖурнал: {}",
            status.code().unwrap_or(-1),
            log.display()
        ));
    }
    if root.join("nexus-desktop.exe").exists() {
        return Err(format!(
            "Часть файлов ещё используется. Перезагрузи компьютер и повтори удаление. Данные сохранены.\nЖурнал: {}",
            log.display()
        ));
    }
    emit(Event::Finishing);
    if erase {
        remove_data(&root.join("data")).map_err(|e| {
            format!(
                "Приложение удалено, но данные пока остались: {e}.\nПапка: {}",
                root.join("data").display()
            )
        })?;
    }
    let _ = fs::remove_file(root.join("nexus-installation.id"));
    let _ = fs::remove_dir(&root); // Only empty directory; preserve unrelated files.
    Ok(Installed {
        log,
        restart: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn erases_only_owned_data_preserving_unrelated_files() {
        let root = std::env::temp_dir().join(format!(
            "NexusRemovalTest-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(root.join("data/cache")).unwrap();
        fs::write(root.join("data/cache/photo"), "cached").unwrap();
        fs::write(root.join("my-file.txt"), "keep").unwrap();
        remove_data(&root.join("data")).unwrap();
        assert!(!root.join("data").exists());
        assert_eq!(
            fs::read_to_string(root.join("my-file.txt")).unwrap(),
            "keep"
        );
        fs::remove_file(root.join("my-file.txt")).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn removing_absent_data_is_idempotent() {
        assert!(remove_data(&std::env::temp_dir().join("Nexus-absent-fixture-839513257")).is_ok());
    }
}
