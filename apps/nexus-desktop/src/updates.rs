//! Opt-in installation, HTTPS GitHub Releases, bounded transfers and verified files.
use anyhow::{Context, Result, bail, ensure};
use reqwest::{Client, Url};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const MAX_SETUP: u64 = 512 * 1024 * 1024;
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_REPOSITORY: &str = "AEFSepha/WarframeNexus";

pub fn repository(value: &str) -> Result<String> {
    let value = value.trim();
    let name = if value.starts_with("https://") {
        let url = Url::parse(value)?;
        ensure!(
            url.host_str() == Some("github.com")
                && url.username().is_empty()
                && url.password().is_none()
                && url.port().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "Укажи ссылку на репозиторий github.com."
        );
        url.path().trim_matches('/').to_owned()
    } else {
        value.trim_matches('/').to_owned()
    };
    let name = name.strip_suffix(".git").unwrap_or(&name);
    let parts: Vec<_> = name.split('/').collect();
    ensure!(
        parts.len() == 2
            && parts.iter().all(|p| !p.is_empty()
                && p.len() <= 100
                && p.as_bytes()[0].is_ascii_alphanumeric()
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))),
        "Укажи репозиторий в формате автор/Nexus или ссылку GitHub."
    );
    Ok(name.to_owned())
}

fn github_host(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.host_str().is_some_and(|h| {
            h == "github.com" || h == "api.github.com" || h.ends_with(".githubusercontent.com")
        })
}
fn client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent(format!("WarframeNexus/{CURRENT}"))
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(25))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 || !github_host(attempt.url()) {
                attempt.error("Недопустимый адрес обновления")
            } else {
                attempt.follow()
            }
        }))
        .build()?)
}
fn release_url(repo: &str, tag: &str, file: Option<&str>) -> Result<String> {
    let mut url = Url::parse("https://github.com")?;
    {
        let mut path = url
            .path_segments_mut()
            .map_err(|_| anyhow::anyhow!("Некорректный адрес"))?;
        for part in repo.split('/') {
            path.push(part);
        }
        path.push("releases")
            .push(if file.is_some() { "download" } else { "tag" })
            .push(tag);
        if let Some(file) = file {
            path.push(file);
        }
    }
    Ok(url.into())
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
}
#[derive(Clone, Debug)]
pub struct Available {
    pub version: Version,
    pub name: String,
    pub size: u64,
    pub url: String,
    pub checksums: String,
    pub page: String,
    pub notes: String,
}
#[derive(Clone, Debug)]
pub struct Ready {
    pub version: Version,
    pub file: PathBuf,
    pub digest: String,
}

fn select_release(repo: &str, bytes: &[u8], current: &str) -> Result<Option<Available>> {
    let release: Release =
        serde_json::from_slice(bytes).context("Источник вернул некорректное описание релиза.")?;
    ensure!(
        !release.draft && !release.prerelease,
        "Источник не содержит стабильного релиза."
    );
    let version = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .unwrap_or(&release.tag_name),
    )
    .context("В релизе отсутствует корректный номер версии.")?;
    ensure!(
        version.pre.is_empty(),
        "Предварительные версии не устанавливаются автоматически."
    );
    if version <= Version::parse(current)? {
        return Ok(None);
    }
    let name = format!("WarframeNexus-{version}-Setup-x64.exe");
    let matching: Vec<_> = release.assets.iter().filter(|a| a.name == name).collect();
    ensure!(
        matching.len() == 1,
        "В релизе не найден установщик Nexus для Windows x64."
    );
    let size = matching[0].size;
    ensure!(
        size > 0 && size <= MAX_SETUP,
        "Некорректный размер установщика."
    );
    ensure!(
        release
            .assets
            .iter()
            .filter(|a| a.name == "SHA256SUMS.txt" && a.size <= 65536 && a.size > 0)
            .count()
            == 1,
        "В релизе отсутствует файл проверки SHA256SUMS.txt."
    );
    Ok(Some(Available {
        version,
        name: name.clone(),
        size,
        url: release_url(repo, &release.tag_name, Some(&name))?,
        checksums: release_url(repo, &release.tag_name, Some("SHA256SUMS.txt"))?,
        page: release_url(repo, &release.tag_name, None)?,
        notes: release
            .body
            .unwrap_or_default()
            .chars()
            .take(4000)
            .collect(),
    }))
}

async fn bounded(client: &Client, url: &str, limit: usize) -> Result<Vec<u8>> {
    let response = client
        .get(url)
        .timeout(Duration::from_secs(35))
        .send()
        .await?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        bail!("Репозиторий или опубликованный релиз пока не найден.");
    }
    if response.status() == reqwest::StatusCode::FORBIDDEN
        || response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
    {
        bail!("GitHub временно ограничил запросы. Попробуй позже.");
    }
    let mut response = response.error_for_status()?;
    ensure!(
        response.content_length().is_none_or(|n| n <= limit as u64),
        "Ответ источника слишком большой."
    );
    let mut result = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            result.len() + chunk.len() <= limit,
            "Ответ источника слишком большой."
        );
        result.extend_from_slice(&chunk);
    }
    Ok(result)
}
pub async fn check(repo: &str) -> Result<Option<Available>> {
    let repo = repository(repo)?;
    let response = bounded(
        &client()?,
        &format!("https://api.github.com/repos/{repo}/releases/latest"),
        1024 * 1024,
    )
    .await?;
    select_release(&repo, &response, CURRENT)
}
pub fn checksum(bytes: &[u8], name: &str) -> Result<String> {
    let text = std::str::from_utf8(bytes).context("Не удалось прочитать контрольную сумму.")?;
    let mut found = None;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        if parts
            .next()
            .is_some_and(|file| file.trim_start_matches('*') == name)
        {
            ensure!(
                found.is_none()
                    && parts.next().is_none()
                    && hash.len() == 64
                    && hash.bytes().all(|b| b.is_ascii_hexdigit()),
                "Некорректная или неоднозначная контрольная сумма."
            );
            found = Some(hash.to_ascii_lowercase());
        }
    }
    found.context("В SHA256SUMS.txt не найдена сумма этого установщика.")
}
fn hash_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)?;
    ensure!(
        file.metadata()?.len() > 0 && file.metadata()?.len() <= MAX_SETUP,
        "Некорректный размер установщика."
    );
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    let mut read = 0u64;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        read += n as u64;
        ensure!(read <= MAX_SETUP, "Установщик слишком большой.");
        hash.update(&buffer[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
pub fn verify(ready: &Ready) -> Result<()> {
    ensure!(
        hash_file(&ready.file)? == ready.digest,
        "Файл установщика изменился. Загрузи его заново."
    );
    let mut header = [0u8; 2];
    fs::File::open(&ready.file)?.read_exact(&mut header)?;
    ensure!(&header == b"MZ", "Файл не является установщиком Windows.");
    Ok(())
}
struct Partial(PathBuf);
impl Drop for Partial {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

async fn transfer(
    client: &Client,
    update: &Available,
    destination: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<Ready> {
    let sums = bounded(client, &update.checksums, 65536).await?;
    let digest = checksum(&sums, &update.name)?;
    ensure!(!cancel.load(Ordering::Relaxed), "Загрузка отменена.");
    let mut response = client
        .get(&update.url)
        .timeout(Duration::from_secs(600))
        .send()
        .await?
        .error_for_status()?;
    ensure!(
        response.content_length().is_none_or(|n| n == update.size),
        "Размер загрузки отличается от описания релиза."
    );
    fs::create_dir_all(destination)?;
    let partial = Partial(destination.join(format!("{}.part", update.name)));
    let mut file = fs::File::create(&partial.0)?;
    let mut count = 0u64;
    while let Some(chunk) = response.chunk().await? {
        ensure!(!cancel.load(Ordering::Relaxed), "Загрузка отменена.");
        count += chunk.len() as u64;
        ensure!(
            count <= update.size && count <= MAX_SETUP,
            "Размер загрузки превышает заявленный."
        );
        file.write_all(&chunk)?;
        progress(count, update.size);
    }
    file.sync_all()?;
    drop(file);
    ensure!(
        count == update.size,
        "Загрузка прервалась. Попробуй ещё раз."
    );
    let mut ready = Ready {
        version: update.version.clone(),
        file: partial.0.clone(),
        digest,
    };
    verify(&ready)?;
    ensure!(!cancel.load(Ordering::Relaxed), "Загрузка отменена.");
    let final_path = destination.join(&update.name);
    fs::rename(&partial.0, &final_path)?;
    ready.file = final_path;
    Ok(ready)
}
pub async fn download(
    update: Available,
    cancel: Arc<AtomicBool>,
    progress: impl FnMut(u64, u64),
) -> Result<Ready> {
    ensure!(
        github_host(&Url::parse(&update.url)?) && github_host(&Url::parse(&update.checksums)?),
        "Недопустимый источник установщика."
    );
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("WarframeNexus/Updates")
        .join(update.version.to_string())
        .join(format!("{}-{stamp}", std::process::id()));
    transfer(&client()?, &update, &root, &cancel, progress).await
}
pub fn local(path: &Path) -> Result<Ready> {
    let file = fs::canonicalize(path)?;
    let name = file
        .file_name()
        .and_then(|n| n.to_str())
        .context("Некорректное имя установщика.")?;
    let version = Version::parse(
        name.strip_prefix("WarframeNexus-")
            .and_then(|n| n.strip_suffix("-Setup-x64.exe"))
            .context("Выбери установщик WarframeNexus-ВЕРСИЯ-Setup-x64.exe.")?,
    )?;
    ensure!(
        version > Version::parse(CURRENT)? && version.pre.is_empty(),
        "Выбери установщик более новой стабильной версии."
    );
    let mut sums = Vec::new();
    fs::File::open(
        file.parent()
            .context("Не найдена папка установщика")?
            .join("SHA256SUMS.txt"),
    )
    .context("Положи SHA256SUMS.txt рядом с установщиком.")?
    .take(65537)
    .read_to_end(&mut sums)?;
    ensure!(
        sums.len() <= 65536,
        "Файл контрольных сумм слишком большой."
    );
    let ready = Ready {
        version,
        file: file.clone(),
        digest: checksum(&sums, name)?,
    };
    verify(&ready)?;
    Ok(ready)
}

pub fn launch(ready: &Ready, directory: &Path, data: &Path) -> Result<()> {
    verify(ready)?;
    ensure!(
        directory.is_absolute() && directory.join("nexus-desktop.exe").is_file(),
        "Не найдена папка установленного Nexus."
    );
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let folder =
        std::env::temp_dir().join(format!("NexusUpdateHandoff-{}-{stamp}", std::process::id()));
    fs::create_dir(&folder)?;
    let ack = folder.join("ready");
    let result = (|| -> Result<()> {
        let mut command = std::process::Command::new(&ready.file);
        command
            .arg("--update")
            .arg("--auto-install")
            .arg("--accept-license")
            .arg("--dir")
            .arg(directory)
            .arg("--wait-for-pid")
            .arg(std::process::id().to_string())
            .arg("--expected-version")
            .arg(ready.version.to_string())
            .arg("--ready-file")
            .arg(&ack)
            .arg("--data-dir")
            .arg(data);
        let mut child = command
            .current_dir(std::env::temp_dir())
            .spawn()
            .context("Не удалось открыть установщик. Приложение остаётся открытым.")?;
        let started = std::time::Instant::now();
        loop {
            if fs::read(&ack).is_ok_and(|bytes| bytes == b"nexus-update-ready-v1") {
                return Ok(());
            }
            ensure!(
                child.try_wait()?.is_none(),
                "Установщик закрылся до начала обновления. Приложение остаётся открытым."
            );
            if started.elapsed() >= Duration::from_secs(20) {
                // The old application is still alive, so installation cannot have started.
                let _ = child.kill();
                let _ = child.wait();
                bail!("Установщик не подтвердил готовность. Приложение остаётся открытым.");
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    })();
    let _ = fs::remove_file(ack);
    let _ = fs::remove_dir(folder);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires packaged setup and isolated .local/update-smoke/Nexus fixture"]
    fn packaged_installer_handoff_smoke() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let directory = workspace.join(".local/update-smoke/Nexus");
        assert_eq!(
            fs::read_to_string(directory.join("nexus-installation.id")).unwrap(),
            "39B4D931-4C96-4C13-AF87-68D1860E4977"
        );
        let file = workspace.join(format!("dist/WarframeNexus-{CURRENT}-Setup-x64.exe"));
        let old = hash_file(&directory.join("nexus-desktop.exe")).unwrap();
        let ready = Ready {
            version: Version::parse(CURRENT).unwrap(),
            digest: hash_file(&file).unwrap(),
            file,
        };
        launch(&ready, &directory, &directory.join("data")).unwrap();
        assert_eq!(
            old,
            hash_file(&directory.join("nexus-desktop.exe")).unwrap(),
            "Installer must wait for this test process to exit before writing"
        );
    }
    fn release(version: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({"tag_name":format!("v{version}"),"assets":[{"name":format!("WarframeNexus-{version}-Setup-x64.exe"),"size":100},{"name":"SHA256SUMS.txt","size":100}]})).unwrap()
    }
    #[test]
    fn compares_versions_numerically_and_requires_matching_assets() {
        assert!(
            select_release("me/nexus", &release("0.10.0"), "0.9.9")
                .unwrap()
                .is_some()
        );
        assert!(
            select_release("me/nexus", &release("0.1.0"), "0.1.1")
                .unwrap()
                .is_none()
        );
        assert!(select_release("me/nexus", &release("1.0.0-beta.1"), "0.1.1").is_err());
        let mut bad: serde_json::Value = serde_json::from_slice(&release("1.0.0")).unwrap();
        bad["assets"][1]["name"] = "wrong.txt".into();
        assert!(select_release("me/nexus", &serde_json::to_vec(&bad).unwrap(), "0.1.1").is_err());
    }
    #[test]
    fn rejects_untrusted_repository_forms_and_bad_checksums() {
        assert_eq!(
            repository("https://github.com/me/Nexus.git/").unwrap(),
            "me/Nexus"
        );
        for bad in [
            "https://evil.com/me/Nexus",
            "https://github.com/me/Nexus?x=y",
            "me/Nexus/releases",
            "../Nexus",
            "http://github.com/me/Nexus",
        ] {
            assert!(repository(bad).is_err(), "{bad}");
        }
        let line = format!("{}  setup.exe\n", "a".repeat(64));
        assert!(checksum(line.as_bytes(), "setup.exe").is_ok());
        assert!(checksum(format!("{line}{line}").as_bytes(), "setup.exe").is_err());
        assert!(checksum(line.as_bytes(), "different.exe").is_err());
    }
    #[tokio::test]
    async fn download_verifies_hash_and_cleans_failed_partial() {
        use std::net::TcpListener;
        let data = b"MZ genuine fixture".to_vec();
        let digest: String = Sha256::digest(&data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        let body = data.clone();
        let sum = format!("{digest}  setup.exe\n");
        let worker = std::thread::spawn(move || {
            for (i, stream) in server.incoming().take(6).enumerate() {
                let mut stream = stream.unwrap();
                let mut request = [0; 4096];
                let _ = stream.read(&mut request);
                let mut damaged = body.clone();
                damaged[3] ^= 1;
                let payload = if i % 2 == 0 {
                    sum.as_bytes()
                } else if i == 3 {
                    &damaged
                } else {
                    &body
                };
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                )
                .unwrap();
                stream.write_all(payload).unwrap();
            }
        });
        let folder = std::env::temp_dir().join(format!(
            "NexusUpdaterTest-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let update = Available {
            version: Version::new(1, 0, 0),
            name: "setup.exe".into(),
            size: data.len() as u64,
            url: format!("http://{address}/setup"),
            checksums: format!("http://{address}/sums"),
            page: String::new(),
            notes: String::new(),
        };
        let client = Client::builder().no_proxy().build().unwrap();
        let cancel = AtomicBool::new(false);
        let ready = transfer(&client, &update, &folder, &cancel, |_, _| {})
            .await
            .unwrap();
        verify(&ready).unwrap();
        fs::write(&ready.file, b"MZ modified").unwrap();
        assert!(verify(&ready).is_err());
        assert!(
            transfer(&client, &update, &folder, &cancel, |_, _| {})
                .await
                .is_err()
        );
        assert!(!folder.join("setup.exe.part").exists());
        assert!(
            transfer(&client, &update, &folder, &cancel, |_, _| cancel
                .store(true, Ordering::Relaxed))
            .await
            .is_err()
        );
        assert!(!folder.join("setup.exe.part").exists());
        worker.join().unwrap();
        fs::remove_file(ready.file).unwrap();
        fs::remove_dir(folder).unwrap();
    }
}
