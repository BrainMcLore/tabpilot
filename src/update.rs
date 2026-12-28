//! Windows x64 portable updates. The worker never takes a URL or path from a client.
use anyhow::{Context, Result, bail, ensure};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Write,
    path::Path,
    process,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const LATEST: &str = "https://api.github.com/repos/BrainMcLore/tabpilot/releases/latest";
const DOWNLOAD: &str = "https://github.com/BrainMcLore/tabpilot/releases/download";
const FILE: &str = "TabPilot.exe";
const LIMIT: u64 = 64 << 20;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    digest: Option<String>,
    size: u64,
}

struct Package {
    version: String,
    digest: String,
    bytes: Vec<u8>,
}

fn enabled(dir: &Path) -> bool {
    if !cfg!(all(windows, target_arch = "x86_64", not(debug_assertions)))
        || env::var_os("TABPILOT_NO_UPDATE").is_some()
    {
        return false;
    }
    match fs::read_to_string(dir.join("settings.txt")) {
        Ok(s) => !s.trim_start_matches('\u{feff}').lines().any(|line| {
            line.split_once('=').is_some_and(|(k, v)| {
                k.trim().eq_ignore_ascii_case("updates") && v.trim().eq_ignore_ascii_case("off")
            })
        }),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

fn newer(release: &Release, current: &str) -> Result<Option<Version>> {
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let version = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .context("Missing v prefix")?,
    )?;
    Ok(
        (version.pre.is_empty() && version.build.is_empty() && version > Version::parse(current)?)
            .then_some(version),
    )
}

fn get(agent: &ureq::Agent, url: &str, limit: u64) -> Result<Vec<u8>> {
    let mut res = agent.get(url).call()?;
    ensure!(res.status() == 200, "Unexpected response");
    Ok(res.body_mut().with_config().limit(limit).read_to_vec()?)
}

fn verify(asset: &Asset, sums: &str, bytes: &[u8]) -> Result<String> {
    ensure!(
        bytes.len() as u64 == asset.size && bytes.starts_with(b"MZ"),
        "Invalid download"
    );
    let digest = format!("{:x}", Sha256::digest(bytes));
    ensure!(
        asset.digest.as_deref() == Some(&format!("sha256:{digest}")),
        "GitHub digest mismatch"
    );
    let mut hashes = sums.lines().filter_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?;
        ((name == FILE || name == "*TabPilot.exe") && parts.next().is_none()).then_some(hash)
    });
    let hash = hashes.next().context("Missing checksum")?;
    ensure!(
        hashes.next().is_none() && hash.eq_ignore_ascii_case(&digest),
        "Checksum mismatch"
    );
    Ok(digest)
}

fn download(current: &str) -> Result<Option<Package>> {
    let agent = ureq::Agent::config_builder()
        .https_only(true)
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .max_redirects(4)
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent(concat!("TabPilot/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent();
    let release: Release = serde_json::from_slice(&get(&agent, LATEST, 1 << 20)?)?;
    let Some(version) = newer(&release, current)? else {
        return Ok(None);
    };
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == FILE)
        .context("No TabPilot.exe")?;
    ensure!((1..=LIMIT).contains(&asset.size), "Unexpected file size");
    let base = format!("{DOWNLOAD}/v{version}");
    let sums = String::from_utf8(get(&agent, &format!("{base}/SHA256SUMS.txt"), 64 << 10)?)?;
    let bytes = get(&agent, &format!("{base}/{FILE}"), asset.size)?;
    let digest = verify(asset, &sums, &bytes)?;
    Ok(Some(Package {
        version: version.to_string(),
        digest,
        bytes,
    }))
}

fn file_digest(path: &Path) -> Result<String> {
    ensure!(
        fs::metadata(path)?.len() <= LIMIT,
        "Unexpected executable size"
    );
    Ok(format!("{:x}", Sha256::digest(fs::read(path)?)))
}

fn check_file(path: &Path, digest: &str) -> Result<()> {
    ensure!(file_digest(path)? == digest, "Executable changed");
    Ok(())
}

// Windows lets a running EXE be renamed. Stage on the same volume, keep one
// previous copy and restore it if the final rename fails.
fn install(exe: &Path, package: &Package) -> Result<()> {
    let mut staged = tempfile::NamedTempFile::new_in(exe.parent().context("Missing folder")?)?;
    staged.write_all(&package.bytes)?;
    staged.as_file().sync_all()?;
    let staged = staged.into_temp_path();
    check_file(&staged, &package.digest)?;
    let previous = exe.with_added_extension("tabpilot-previous");
    fs::rename(exe, &previous)?;
    if let Err(e) = staged.persist_noclobber(exe) {
        if !exe.try_exists()? {
            fs::rename(&previous, exe).context("Could not restore previous version")?;
        }
        return Err(e.error.into());
    }
    Ok(())
}

#[derive(Serialize, Clone)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Status {
    Disabled,
    Checking,
    Current,
    Failed,
    Ready {
        version: String,
        #[serde(skip)]
        digest: String,
    },
    Stopped,
}

#[derive(Clone)]
pub struct Updater {
    status: Arc<Mutex<Status>>,
    check: mpsc::SyncSender<()>,
}

impl Updater {
    pub fn start(dir: &Path) -> Self {
        let (check, wake) = mpsc::sync_channel(1);
        let status = Arc::new(Mutex::new(Status::Disabled));
        let updater = Self {
            check,
            status: status.clone(),
        };
        if !enabled(dir) {
            return updater;
        }
        *status.lock().unwrap() = Status::Checking;
        thread::spawn(move || {
            let original = env::current_exe()
                .ok()
                .and_then(|path| file_digest(&path).ok().map(|hash| (path, hash)));
            loop {
                // Don't hold a lock while waiting for GitHub. Shutdown synchronizes
                // only with the short on-disk swap, never with network requests.
                let fetched = download(CURRENT);
                {
                    let mut state = status.lock().unwrap();
                    if matches!(*state, Status::Stopped) {
                        return;
                    }
                    let result = fetched.and_then(|package| {
                        if let Some(p) = package {
                            let (path, hash) =
                                original.as_ref().context("Cannot identify running file")?;
                            check_file(path, hash)?;
                            install(path, &p)?;
                            Ok(Status::Ready {
                                version: p.version,
                                digest: p.digest,
                            })
                        } else {
                            Ok(Status::Current)
                        }
                    });
                    *state = result.unwrap_or_else(|e| {
                        eprintln!("TabPilot update failed: {e}");
                        Status::Failed
                    });
                    if matches!(*state, Status::Ready { .. }) {
                        return;
                    }
                }
                if let Err(mpsc::RecvTimeoutError::Disconnected) = wake.recv_timeout(INTERVAL) {
                    return;
                }
                let mut state = status.lock().unwrap();
                if matches!(*state, Status::Stopped) {
                    return;
                }
                *state = Status::Checking;
            }
        });
        updater
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    pub fn check_now(&self) {
        let mut state = self.status.lock().unwrap();
        if matches!(*state, Status::Current | Status::Failed) && self.check.try_send(()).is_ok() {
            *state = Status::Checking;
        }
    }

    pub fn restart(&self) -> Result<()> {
        let mut state = self.status.lock().unwrap();
        let Status::Ready { digest, .. } = &*state else {
            bail!("No update ready")
        };
        let exe = env::current_exe()?;
        check_file(&exe, digest)?;
        process::Command::new(exe)
            .arg("--after")
            .arg(process::id().to_string())
            .spawn()?;
        *state = Status::Stopped;
        Ok(())
    }

    pub fn stop(&self) {
        *self.status.lock().unwrap() = Status::Stopped;
    }
}

pub fn wait_for_old() -> Result<()> {
    #[cfg(windows)]
    if env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--after")) {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, WAIT_OBJECT_0},
            System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
        };
        let pid = env::args().nth(2).context("Missing process ID")?.parse()?;
        // SAFETY: only synchronization access is requested. The non-null
        // process handle is closed exactly once after the bounded wait.
        unsafe {
            let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if !process.is_null() {
                let result = WaitForSingleObject(process, 30_000);
                CloseHandle(process);
                ensure!(
                    result == WAIT_OBJECT_0,
                    "Previous TabPilot is still running"
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release(tag: &str) -> Release {
        Release {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
            assets: vec![],
        }
    }
    #[test]
    fn only_a_newer_stable_tag_is_eligible() {
        for tag in ["v1.9.0", "v1.8.99", "v2.0.0-beta.1", "v3.0.0+build"] {
            assert!(newer(&release(tag), "1.9.0").unwrap().is_none());
        }
        let mut r = release("v1.10.0");
        assert_eq!(newer(&r, "1.9.0").unwrap().unwrap().to_string(), "1.10.0");
        r.draft = true;
        assert!(newer(&r, "1.9.0").unwrap().is_none());
        r.draft = false;
        r.prerelease = true;
        assert!(newer(&r, "1.9.0").unwrap().is_none());
        assert!(newer(&release("v1.10.0/other"), "1.0.0").is_err());
    }
    #[test]
    fn verifies_both_checksums_and_exact_asset() {
        let bytes = b"MZtest";
        let hash = format!("{:x}", Sha256::digest(bytes));
        let mut asset = Asset {
            name: FILE.into(),
            digest: Some(format!("sha256:{hash}")),
            size: bytes.len() as u64,
        };
        let line = format!("{hash}  {FILE}\r\n");
        assert_eq!(verify(&asset, &line, bytes).unwrap(), hash);
        for invalid in [
            line.repeat(2),
            line.replace(FILE, "Other.exe"),
            format!("bad  {FILE}"),
            String::new(),
        ] {
            assert!(verify(&asset, &invalid, bytes).is_err());
        }
        assert!(verify(&asset, &line, b"MZfail").is_err());
        assert!(verify(&asset, &line, b"MZ").is_err());
        asset.digest = None;
        assert!(verify(&asset, &line, bytes).is_err());
    }
    #[test]
    fn damaged_stage_leaves_previous_exe_intact() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Renamed TabPilot.exe");
        fs::write(&exe, b"old").unwrap();
        let mut p = Package {
            version: "2.0.0".into(),
            digest: String::new(),
            bytes: b"new".to_vec(),
        };
        assert!(install(&exe, &p).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        p.digest = format!("{:x}", Sha256::digest(&p.bytes));
        install(&exe, &p).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"new");
        assert_eq!(
            fs::read(exe.with_added_extension("tabpilot-previous")).unwrap(),
            b"old"
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }
    #[test]
    fn opt_out_in_local_settings() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("settings.txt"), "\u{feff}updates=off\r\n").unwrap();
        assert!(!enabled(dir.path()));
    }
    #[test]
    #[ignore = "downloads the latest public release without installing it"]
    fn check_live_release() {
        let p = download("0.0.0").unwrap().unwrap();
        println!("Verified TabPilot {} ({})", p.version, p.digest);
    }
}
