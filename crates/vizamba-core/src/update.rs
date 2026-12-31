//! Looking for a newer version of the program, and fetching it.
//!
//! New versions are published as release files in a public repository that holds nothing else
//! (apart from the source, and no login or token is ever needed to look). Every file comes
//! with a signature made with a private key that only the author has; the program carries the
//! matching public key and refuses a file whose signature does not check out, so a changed or
//! swapped file is never run.

use std::path::Path;
use std::time::Duration;

use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;

/// The public half of the signing key (the private half never leaves the author).
pub const PUBLIC_KEY: &str = "RWSM2klK8qRoiY5q1wgdJdLh7tiT7aUJG+EXRFPv09O7iHHErUz2zjQl";

/// The biggest file the program will download as an update, and the biggest signature file.
const MAX_SIZE: u64 = 400 * 1024 * 1024;
const MAX_SIGNATURE: u64 = 16 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not reach the update server: {0}")]
    Network(String),
    #[error("the update server answered with an error ({0})")]
    Status(u16),
    #[error("the answer was not understood: {0}")]
    Format(String),
    #[error("the file is too big to be an update")]
    TooBig,
    #[error("the update's signature is wrong: it is not installed")]
    Signature,
    #[error("the update does not match what it was announced as (its signature names another version or file): it is not installed")]
    Mismatch,
    #[error("could not save the update: {0}")]
    Disk(String),
    /// GitHub answers only so many questions an hour from one network without a login.
    #[error("GitHub is limiting update checks from this network; try again in {minutes} minutes")]
    RateLimited { minutes: u64 },
}

type Result<T> = std::result::Result<T, Error>;

/// Which kind of file this system installs from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// A single self-contained file that replaces itself.
    LinuxAppImage,
    LinuxInstalled,
    /// An installer that is started and replaces the installed program.
    WindowsInstaller,
    /// The Android app: an APK the user installs from the system's installer.
    AndroidApk,
}

impl Platform {
    pub fn current() -> Option<Platform> {
        if cfg!(target_os = "android") {
            Some(Platform::AndroidApk)
        } else if cfg!(target_os = "linux") {
            Some(Platform::LinuxAppImage)
        } else if cfg!(windows) {
            Some(Platform::WindowsInstaller)
        } else {
            None
        }
    }

    /// The Android app has releases of its own (its own version line, kept apart from the desktop's): one rolling release
    /// whose tag is `android` holds the latest APK and the manifest, so a desktop release never looks like an Android update.
    fn own_channel(self) -> bool {
        self == Platform::AndroidApk
    }

    /// The end of the file name that belongs to this system.
    fn suffix(self) -> &'static str {
        match self {
            Platform::LinuxAppImage => ".AppImage",
            Platform::LinuxInstalled => "-linux-x86_64.tar.gz",
            Platform::WindowsInstaller => "-Setup.exe",
            Platform::AndroidApk => "-android.apk",
        }
    }
}

/// A newer version that can be installed.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub file_name: String,
    pub file_url: String,
    pub signature_url: String,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct Latest {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

type VersionKey = ((u64, u64, u64), u64);

fn parse_version(text: &str) -> Option<VersionKey> {
    let trimmed = text.trim().trim_start_matches(['v', 'V']);
    let head = trimmed.split(['-', '+']).next()?;
    let mut parts = head.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().map_or(Some(0), |p| p.parse().ok())?;
    let patch_text = parts.next().unwrap_or("0");
    let patch = patch_text.strip_suffix(|c: char| c.is_ascii_alphabetic()).unwrap_or(patch_text).parse().ok()?;
    let build = parts.next().map_or(Some(0), |p| p.parse().ok())?;
    parts.next().is_none().then_some(((major, minor, patch), build))
}

/// Release files have been called `Vizamba-…` since the rename; `SoundEra-…` ones are still read.
pub fn version_in_file_name(name: &str) -> Option<&str> {
    let rest = name.strip_prefix("Vizamba-").or_else(|| name.strip_prefix("SoundEra-"))?;
    rest.strip_suffix("-x86_64.AppImage").or_else(|| rest.strip_suffix("-Setup.exe")).or_else(|| rest.strip_suffix("-linux-x86_64.tar.gz")).or_else(|| rest.strip_suffix("-android.apk"))
}

/// Is `candidate` a higher version than `current`? (An unreadable version is never newer.)
pub fn is_newer(current: &str, candidate: &str) -> bool {
    match (parse_version(current), parse_version(candidate)) {
        (Some(a), Some(b)) => b > a,
        _ => false,
    }
}

fn pick(latest: Latest, platform: Platform) -> Option<Release> {
    if latest.draft || latest.prerelease {
        return None;
    }
    // A file name is only a name: nothing with a folder in it can be an update.
    let plain = |name: &str| !name.is_empty() && !name.contains(['/', '\\']) && !name.contains("..") && !name.contains('\0');
    let file = latest.assets.iter().find(|a| plain(&a.name) && a.name.ends_with(platform.suffix()))?;
    let signature = latest.assets.iter().find(|a| a.name == format!("{}.minisig", file.name))?;
    Some(Release {
        version: latest.tag_name.trim_start_matches(['v', 'V']).to_string(),
        notes: latest.body.unwrap_or_default(),
        file_name: file.name.clone(),
        file_url: file.browser_download_url.clone(),
        signature_url: signature.browser_download_url.clone(),
    })
}

/// The client used for updates: no login, no cookies, nothing that says who the user is.
pub fn client() -> reqwest::Client {
    // Only https, also after a redirect (GitHub sends files from another host of its own).
    let https_only = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            attempt.error("too many redirects")
        } else if attempt.url().scheme() == "https" {
            attempt.follow()
        } else {
            attempt.stop()
        }
    });
    reqwest::Client::builder()
        .user_agent("Vizamba-updater")
        .https_only(true)
        .redirect(https_only)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(60))
        .timeout(Duration::from_secs(900))
        .build()
        .unwrap_or_default()
}

/// What a release publishes as `latest.json` (signed like every other file): its version, its notes and the names
/// of its files. The program builds every address itself from the repository, the version and these names.
#[derive(Deserialize)]
struct Manifest {
    version: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    files: Vec<String>,
}

/// Read a release from its signed manifest. The signature must be good, and its signed comment must name this very
/// version and the file `latest.json`, so an old genuine manifest cannot be passed off as a newer one.
fn release_from_manifest(manifest: &[u8], signature: &str, key: &str, repo: &str, platform: Platform) -> Result<Release> {
    let (Ok(public), Ok(sig)) = (PublicKey::from_base64(key), Signature::decode(signature)) else { return Err(Error::Signature) };
    public.verify(manifest, &sig, false).map_err(|_| Error::Signature)?;
    let parsed: Manifest = serde_json::from_slice(manifest).map_err(|e| Error::Format(e.to_string()))?;
    let comment = sig.trusted_comment();
    let field = |name: &str| comment.split_whitespace().find_map(|part| part.strip_prefix(name));
    if field("version:") != Some(parsed.version.as_str()) || field("file:") != Some("latest.json") {
        return Err(Error::Mismatch);
    }
    // The repository and the version end up in addresses: only plain names are taken.
    let plain_version = !parsed.version.is_empty() && parsed.version.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    let plain = |name: &str| !name.is_empty() && !name.contains(['/', '\\', '?', '#', '%']) && !name.contains("..") && !name.contains('\0');
    if !plain_version {
        return Err(Error::Format("the version has odd characters".into()));
    }
    let file = parsed.files.iter().find(|n| plain(n) && n.ends_with(platform.suffix())).ok_or_else(|| Error::Format("no file for this system".into()))?;
    // A file's signature always sits beside it with `.minisig` added; the manifest need not list it (older releases
    // listed it, newer ones may not). It is checked against the downloaded file anyway.
    let signature_name = format!("{file}.minisig");
    let base = if platform.own_channel() { format!("https://github.com/{repo}/releases/download/android") } else { format!("https://github.com/{repo}/releases/download/v{}", parsed.version) };
    Ok(Release {
        version: parsed.version.clone(),
        notes: parsed.notes,
        file_name: file.clone(),
        file_url: format!("{base}/{file}"),
        signature_url: format!("{base}/{signature_name}"),
    })
}

/// Look for an update through the release's own download address (`latest.json` and its signature): GitHub's limit
/// on API calls does not count it. `Ok(None)` inside means there is no manifest yet (an older release).
async fn check_manifest(client: &reqwest::Client, repo: &str, current: &str, platform: Platform) -> Result<Option<Option<Release>>> {
    let url = if platform.own_channel() { format!("https://github.com/{repo}/releases/download/android/latest.json") } else { format!("https://github.com/{repo}/releases/latest/download/latest.json") };
    let get = |url: String, max: u64| async move {
        let response = client.get(url).send().await.map_err(|e| Error::Network(e.to_string()))?;
        if response.status().as_u16() == 404 {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(Error::Status(response.status().as_u16()));
        }
        crate::net::read_capped(response, max).await.map(Some).map_err(|e| match e {
            crate::net::CapError::Network(e) => Error::Network(e.to_string()),
            crate::net::CapError::TooBig => Error::TooBig,
        })
    };
    let Some(manifest) = get(url.clone(), MAX_RELEASE_JSON).await? else { return Ok(None) };
    let Some(signature) = get(format!("{url}.minisig"), MAX_SIGNATURE).await? else { return Ok(None) };
    let release = release_from_manifest(&manifest, &String::from_utf8_lossy(&signature), PUBLIC_KEY, repo, platform)?;
    Ok(Some(is_newer(current, &release.version).then_some(release)))
}

/// The biggest answer about the latest release that is read.
const MAX_RELEASE_JSON: u64 = 2 * 1024 * 1024;

/// The last answer about the latest release, kept so the next check can ask "has it changed?": an
/// unchanged answer (304) does not count against GitHub's limit of 60 checks an hour per network.
#[derive(serde::Serialize, Deserialize)]
struct Remembered {
    etag: String,
    body: String,
}

/// How many minutes GitHub wants us to wait, when its answer says the limit was reached.
fn rate_limit_minutes(status: u16, remaining: Option<&str>, reset: Option<&str>, retry_after: Option<&str>, now_secs: u64) -> Option<u64> {
    let limited = status == 429 || (status == 403 && remaining.is_some_and(|r| r.trim() == "0"));
    if !limited {
        return None;
    }
    let wait = match (retry_after.and_then(|v| v.trim().parse::<u64>().ok()), reset.and_then(|v| v.trim().parse::<u64>().ok())) {
        (Some(secs), _) => secs,
        (None, Some(at)) => at.saturating_sub(now_secs),
        (None, None) => 3600,
    };
    Some(wait.div_ceil(60).max(1))
}

/// The newest published version of `repo` ("owner/name"), if it is newer than `current` and has a
/// file for this system. `remember` is a file where the last answer is kept between checks.
pub async fn check(client: &reqwest::Client, repo: &str, current: &str, platform: Platform, remember: &Path) -> Result<Option<Release>> {
    // First the signed manifest on the release's download address (not counted by GitHub's API limit); a release that
    // has none (older than this way of checking), a network that blocks it or a manifest that cannot be used goes on
    // to the API.
    // No manifest, or one that cannot be used for any reason: the API way is just as safe (the downloaded file
    // is checked against its signature either way), so a faulty manifest never stops updates.
    if platform.own_channel() {
        // The Android channel has only the manifest (the API's "latest release" is the desktop's).
        return Ok(check_manifest(client, repo, current, platform).await?.flatten());
    }
    if let Ok(Some(found)) = check_manifest(client, repo, current, platform).await {
        return Ok(found);
    }
    check_api(client, repo, current, platform, remember).await
}

async fn check_api(client: &reqwest::Client, repo: &str, current: &str, platform: Platform, remember: &Path) -> Result<Option<Release>> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let kept: Option<Remembered> = std::fs::read(remember).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let mut request = client.get(url).header("Accept", "application/vnd.github+json");
    if let Some(k) = &kept {
        request = request.header("If-None-Match", k.etag.clone());
    }
    let response = request.send().await.map_err(|e| Error::Network(e.to_string()))?;
    let status = response.status().as_u16();
    let header = |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if let Some(minutes) = rate_limit_minutes(status, header("x-ratelimit-remaining").as_deref(), header("x-ratelimit-reset").as_deref(), header("retry-after").as_deref(), now) {
        return Err(Error::RateLimited { minutes });
    }
    if status == 404 {
        return Ok(None); // nothing published yet
    }
    let body = match (status, kept) {
        (304, Some(k)) => k.body,
        _ if !response.status().is_success() => return Err(Error::Status(status)),
        _ => {
            let etag = header("etag");
            let bytes = crate::net::read_capped(response, MAX_RELEASE_JSON).await.map_err(|e| match e {
                crate::net::CapError::Network(e) => Error::Network(e.to_string()),
                crate::net::CapError::TooBig => Error::TooBig,
            })?;
            let body = String::from_utf8(bytes).map_err(|e| Error::Format(e.to_string()))?;
            if let Some(etag) = etag {
                if let Ok(json) = serde_json::to_vec(&Remembered { etag, body: body.clone() }) {
                    if let Some(dir) = remember.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(remember, json);
                }
            }
            body
        }
    };
    let latest: Latest = serde_json::from_str(&body).map_err(|e| Error::Format(e.to_string()))?;
    let newer = is_newer(current, &latest.tag_name);
    Ok(pick(latest, platform).filter(|_| newer))
}

/// Does `signature` (the text of a `.minisig` file) belong to `data`, made by the key `key`?
pub fn verify(key: &str, data: &[u8], signature: &str) -> bool {
    let (Ok(key), Ok(signature)) = (PublicKey::from_base64(key), Signature::decode(signature)) else { return false };
    key.verify(data, &signature, false).is_ok()
}

/// Is this signed text (the signature's "trusted comment": `version:1.2.3 file:Name`) the one
/// that belongs to `release`, and a version newer than `current`? A genuine old file with a
/// genuine signature, published under a higher version number or another name, is refused.
fn signed_comment_matches(comment: &str, release: &Release, current: &str) -> bool {
    let field = |key: &str| comment.split_whitespace().find_map(|part| part.strip_prefix(key));
    let (Some(version), Some(file)) = (field("version:"), field("file:")) else { return false };
    version == release.version && file == release.file_name && is_newer(current, version)
}

/// Everything that has to hold before a downloaded file may be installed.
fn verify_release(key: &str, data: &[u8], signature_text: &str, release: &Release, current: &str) -> Result<()> {
    let (Ok(key), Ok(signature)) = (PublicKey::from_base64(key), Signature::decode(signature_text)) else { return Err(Error::Signature) };
    key.verify(data, &signature, false).map_err(|_| Error::Signature)?;
    if !signed_comment_matches(signature.trusted_comment(), release, current) {
        return Err(Error::Mismatch);
    }
    Ok(())
}

/// Fetch the release file, check its signature, and only then put it at `dest`.
/// `current` is the version that is running now.
pub async fn download(client: &reqwest::Client, release: &Release, dest: &Path, current: &str) -> Result<()> {
    download_tracked(client, release, dest, current, &Progress::new()).await
}

/// `download`, telling `progress` how far it is while it goes (the bytes of the file, and how fast they come).
pub async fn download_tracked(client: &reqwest::Client, release: &Release, dest: &Path, current: &str, progress: &Progress) -> Result<()> {
    download_with_key(client, release, dest, current, PUBLIC_KEY, progress).await
}

/// How far a download is: the bytes so far, the bytes announced (0 while that is not known) and the smoothed rate.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Snapshot {
    pub done: u64,
    pub total: u64,
    /// Bytes a second, smoothed (`RateMeter`); 0 until there are two readings.
    pub rate: f64,
}

impl Snapshot {
    /// How much of the file is here, from 0 to 1; 0 while its size is not known.
    pub fn fraction(&self) -> f32 {
        if self.total == 0 { 0.0 } else { (self.done as f64 / self.total as f64).clamp(0.0, 1.0) as f32 }
    }

    /// Whole percent, 0 to 100.
    pub fn percent(&self) -> u32 {
        (self.fraction() * 100.0).floor() as u32
    }
}

/// A transfer rate that is smoothed, so the number on the screen does not jump with every piece that arrives: each
/// reading moves the average towards the rate since the last one by `1 - e^(-dt / TAU)`, so it does not matter how
/// often pieces come. A pure function of the readings (milliseconds and bytes), so it can be tested without a clock.
#[derive(Debug, Clone, Default)]
pub struct RateMeter {
    last: Option<(u64, u64)>,
    rate: f64,
}

impl RateMeter {
    /// How long, in seconds, the average takes to take most of a change in the rate.
    pub const TAU: f64 = 2.0;
    /// Readings closer than this to the last are skipped (milliseconds), so a burst of small pieces does not matter.
    pub const MIN_STEP_MS: u64 = 200;

    /// A reading: `bytes` have arrived in all by `at_ms`. Gives the smoothed rate in bytes a second (0 before the second reading).
    pub fn sample(&mut self, at_ms: u64, bytes: u64) -> f64 {
        let Some((then, before)) = self.last else {
            self.last = Some((at_ms, bytes));
            return 0.0;
        };
        if at_ms < then.saturating_add(Self::MIN_STEP_MS) {
            return self.rate;
        }
        let seconds = (at_ms - then) as f64 / 1000.0;
        let now = bytes.saturating_sub(before) as f64 / seconds;
        self.rate = if self.rate == 0.0 { now } else { self.rate + (now - self.rate) * (1.0 - (-seconds / Self::TAU).exp()) };
        self.last = Some((at_ms, bytes));
        self.rate
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }
}

/// The state of one download, kept where the screen can read it while the download task writes it.
#[derive(Debug)]
pub struct Progress {
    started: std::time::Instant,
    inner: std::sync::Mutex<(Snapshot, RateMeter)>,
}

impl Default for Progress {
    fn default() -> Self {
        Self::new()
    }
}

impl Progress {
    pub fn new() -> Self {
        Progress { started: std::time::Instant::now(), inner: std::sync::Mutex::new((Snapshot::default(), RateMeter::default())) }
    }

    /// The download starts (again) from nothing.
    pub fn reset(&self) {
        *self.inner.lock().unwrap_or_else(|e| e.into_inner()) = (Snapshot::default(), RateMeter::default());
    }

    /// `done` of `total` bytes are here (`total` 0 when it is not known).
    pub fn advance(&self, done: u64, total: u64) {
        let at = self.started.elapsed().as_millis() as u64;
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let rate = inner.1.sample(at, done);
        inner.0 = Snapshot { done, total, rate };
    }

    pub fn snapshot(&self) -> Snapshot {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).0
    }
}

async fn download_with_key(client: &reqwest::Client, release: &Release, dest: &Path, current: &str, key: &str, progress: &Progress) -> Result<()> {
    progress.reset();
    let get = |url: &str, max: u64, track: bool| {
        let request = client.get(url.to_string());
        async move {
            let response = request.send().await.map_err(|e| Error::Network(e.to_string()))?;
            if !response.status().is_success() {
                return Err(Error::Status(response.status().as_u16()));
            }
            crate::net::read_capped_with(response, max, |done, total| {
                if track {
                    progress.advance(done, total.unwrap_or(0));
                }
            })
            .await
            .map_err(|e| match e {
                crate::net::CapError::Network(e) => Error::Network(e.to_string()),
                crate::net::CapError::TooBig => Error::TooBig,
            })
        }
    };
    let signature = get(&release.signature_url, MAX_SIGNATURE, false).await?;
    // The signature is kept beside the file, so the file is checked again right before it is installed.
    std::fs::write(signature_path(dest), &signature).map_err(|e| Error::Disk(e.to_string()))?;
    if let Ok(existing) = std::fs::read(dest) {
        if verify_release(key, &existing, &String::from_utf8_lossy(&signature), release, current).is_ok() {
            progress.advance(existing.len() as u64, existing.len() as u64);
            return Ok(());
        }
    }
    let data = get(&release.file_url, MAX_SIZE, true).await?;
    verify_release(key, &data, &String::from_utf8_lossy(&signature), release, current)?;
    // Written beside the destination first, so a half-written file is never taken for an update.
    let part = dest.with_extension("part");
    std::fs::write(&part, &data).map_err(|e| Error::Disk(e.to_string()))?;
    std::fs::rename(&part, dest).map_err(|e| Error::Disk(e.to_string()))
}

/// Where the signature of a downloaded update is kept: beside it, with `.minisig` added to its name.
pub fn signature_path(file: &Path) -> std::path::PathBuf {
    let mut name = file.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".minisig");
    file.with_file_name(name)
}

/// Check a downloaded update again, from the files on disk, right before it is installed: it must still carry a
/// good signature for this release, and still be newer than `current`.
pub fn verify_file(release: &Release, file: &Path, current: &str) -> Result<()> {
    verify_file_with_key(release, file, current, PUBLIC_KEY)
}

fn verify_file_with_key(release: &Release, file: &Path, current: &str, key: &str) -> Result<()> {
    let data = std::fs::read(file).map_err(|e| Error::Disk(e.to_string()))?;
    let signature = std::fs::read(signature_path(file)).map_err(|_| Error::Signature)?;
    if signature.len() as u64 > MAX_SIGNATURE {
        return Err(Error::Signature);
    }
    verify_release(key, &data, &String::from_utf8_lossy(&signature), release, current)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_rate_is_smoothed_and_does_not_depend_on_how_often_pieces_come() {
        let mut meter = RateMeter::default();
        assert_eq!(meter.sample(0, 0), 0.0, "nothing to compare with yet");
        // 1 MB a second, steadily.
        let steady = meter.sample(1000, 1_000_000);
        assert!((steady - 1_000_000.0).abs() < 1.0, "{steady}");
        // A sudden stop moves the average only part of the way down.
        let slower = meter.sample(2000, 1_000_000);
        assert!(slower > 0.0 && slower < steady, "{slower}");
        assert!(slower > steady * 0.4, "{slower}");
        // Many tiny readings count like one reading of the same span.
        let (mut a, mut b) = (RateMeter::default(), RateMeter::default());
        a.sample(0, 0);
        b.sample(0, 0);
        for step in 1..=20 {
            a.sample(step * 100, step * 100_000);
        }
        b.sample(2000, 2_000_000);
        assert!((a.rate() - b.rate()).abs() / b.rate() < 0.05, "{} {}", a.rate(), b.rate());
    }

    #[test]
    fn readings_that_come_too_close_or_go_backwards_change_nothing() {
        let mut meter = RateMeter::default();
        meter.sample(1000, 0);
        let first = meter.sample(2000, 500_000);
        assert_eq!(meter.sample(2050, 900_000), first);
        assert_eq!(meter.sample(1500, 900_000), first);
        // Bytes that went down (a new file) are not a negative rate.
        assert!(meter.sample(3000, 0) >= 0.0);
    }

    #[test]
    fn progress_says_how_far_the_file_is() {
        let progress = Progress::new();
        assert_eq!(progress.snapshot(), Snapshot::default());
        progress.advance(250, 1000);
        let seen = progress.snapshot();
        assert_eq!((seen.done, seen.total, seen.percent()), (250, 1000, 25));
        assert_eq!(Snapshot { done: 5, total: 0, rate: 0.0 }.percent(), 0, "an unknown size is no progress");
        assert_eq!(Snapshot { done: 2000, total: 1000, rate: 0.0 }.percent(), 100);
        progress.reset();
        assert_eq!(progress.snapshot().done, 0);
    }

    use super::*;

    fn asset(name: &str) -> Asset {
        Asset { name: name.to_string(), browser_download_url: format!("https://example.invalid/{name}") }
    }

    // A throwaway test key and the manifest it signed (made with `rsign sign`; they sign nothing real).
    const TEST_KEY: &str = "RWRwBZDYRIDEqhsDFuREwSJ3r9mYMto1YZu1EUYCHst5K4KbU4ZcgAJe";
    const MANIFEST: &str = r#"{"version":"1.2.3","notes":"Notes","files":["SoundGaze-1.2.3-x86_64.AppImage","SoundGaze-1.2.3-x86_64.AppImage.minisig","SoundGaze-1.2.3-Setup.exe","SoundGaze-1.2.3-Setup.exe.minisig"]}"#;
    const MANIFEST_SIGNATURE: &str = "untrusted comment: signature from rsign secret key\nRURwBZDYRIDEqpVxEGLeQIjhhhwAesslymwoJOP1NnXGgMq4cjnqDij/D4RAJ1Oq1tSesAdFEnsWN2QtNWvvpJQ2D8i+FQAMugY=\ntrusted comment: version:1.2.3 file:latest.json\nxEhKNTlZKyK5EKWEqnS0WvBgbuMBRakbNgcmTqw8bRztH0G4/zsLLgDroOU2hbVVG57HHI8Uyd4/zfdWtxaVAA==\n";
    const OTHER_VERSION_SIGNATURE: &str = "untrusted comment: signature from rsign secret key\nRURwBZDYRIDEqjwv5Z/x4Gd63qQSQCevKY+vhXoT1be98IhrHiHLBCxqfzXCHElVGBiHgwfp158xxUkumYjJGxhgXSUxZtbYPQY=\ntrusted comment: version:9.9.9 file:latest.json\nhGG1yW/Z8YullULFk2s9NGHcc6DvvvXh+gk4unvyj0Ui5ypTRmU8DE+ZrzoOz/HtR7AiX2DnIoCJwbhOrsPBCA==\n";
    const OTHER_FILE_SIGNATURE: &str = "untrusted comment: signature from rsign secret key\nRURwBZDYRIDEqvoIcxW1QqspT97VFBHUU6eFt/MA6rfB1P1fFBoKJzZWS6XHpOKHPBSULVp5UU1phjuMK8seeFVVDm9x2fMLhQk=\ntrusted comment: version:1.2.3 file:other.json\n/ur0fDXKICZYVsFTYA9uvvWIy3fAx+yumIeA/nW3PnqdEBwPWnca1zzdK0zTvMKSlTQKQ6EYhOpr7BfHBBzACg==\n";

    #[test]
    fn a_signed_manifest_gives_the_release_with_addresses_built_by_the_program() {
        let r = release_from_manifest(MANIFEST.as_bytes(), MANIFEST_SIGNATURE, TEST_KEY, "me/releases", Platform::LinuxAppImage).unwrap();
        assert_eq!((r.version.as_str(), r.file_name.as_str(), r.notes.as_str()), ("1.2.3", "SoundGaze-1.2.3-x86_64.AppImage", "Notes"));
        assert_eq!(r.file_url, "https://github.com/me/releases/releases/download/v1.2.3/SoundGaze-1.2.3-x86_64.AppImage");
        assert_eq!(r.signature_url, format!("{}.minisig", r.file_url));
        let w = release_from_manifest(MANIFEST.as_bytes(), MANIFEST_SIGNATURE, TEST_KEY, "me/releases", Platform::WindowsInstaller).unwrap();
        assert!(w.file_name.ends_with("-Setup.exe"));
    }

    /// A manifest that lists only the program files (as the release workflow writes it): the signature names are
    /// derived, not looked up. Signed with its own throwaway key.
    #[test]
    fn a_manifest_need_not_list_the_signature_files() {
        const KEY: &str = "RWQif+QHLhOY7FyzWtETz5B20gutCIXI8trrlYobmESi1bmIdRyqqTnr";
        const M: &str = r#"{"version":"1.2.3","notes":"Notes","files":["SoundGaze-1.2.3-Setup.exe","SoundGaze-1.2.3-x86_64.AppImage"]}"#;
        const S: &str = "untrusted comment: signature from rsign secret key\nRUQif+QHLhOY7FK60yAulgB+Ly1CxlfWHm2osSzvX/NVJLjGgw+nOqNlXL4BLurD1LKkuOUdOOJ/mBEmG+KyMHQlUyV9fyw7/AI=\ntrusted comment: version:1.2.3 file:latest.json\nQkeAgrqDjeM0rXoMRkYyiktglHFNnrJICEE27MAwMkVaMqvrkKZU1sgJlsfSM1VE3fyLw+CHyQRTlnsgw/r5CA==\n";
        let r = release_from_manifest(M.as_bytes(), S, KEY, "me/releases", Platform::LinuxAppImage).unwrap();
        assert_eq!(r.file_name, "SoundGaze-1.2.3-x86_64.AppImage");
        assert_eq!(r.signature_url, "https://github.com/me/releases/releases/download/v1.2.3/SoundGaze-1.2.3-x86_64.AppImage.minisig");
    }

    #[test]
    fn android_has_its_own_channel_apart_from_the_desktop_releases() {
        const KEY: &str = "RWQif+QHLhOY7FyzWtETz5B20gutCIXI8trrlYobmESi1bmIdRyqqTnr";
        const M: &str = r#"{"version":"1.2.3","notes":"Notes","files":["SoundGaze-1.2.3-Setup.exe","SoundGaze-1.2.3-x86_64.AppImage"]}"#;
        const S: &str = "untrusted comment: signature from rsign secret key\nRUQif+QHLhOY7FK60yAulgB+Ly1CxlfWHm2osSzvX/NVJLjGgw+nOqNlXL4BLurD1LKkuOUdOOJ/mBEmG+KyMHQlUyV9fyw7/AI=\ntrusted comment: version:1.2.3 file:latest.json\nQkeAgrqDjeM0rXoMRkYyiktglHFNnrJICEE27MAwMkVaMqvrkKZU1sgJlsfSM1VE3fyLw+CHyQRTlnsgw/r5CA==\n";
        // A desktop manifest has no file for the phone.
        assert!(release_from_manifest(M.as_bytes(), S, KEY, "me/releases", Platform::AndroidApk).is_err());
        assert!(Platform::AndroidApk.own_channel() && !Platform::WindowsInstaller.own_channel());
    }

    #[test]
    fn a_manifest_that_is_changed_or_signed_for_something_else_is_refused() {
        let go = |manifest: &str, signature: &str, key: &str| release_from_manifest(manifest.as_bytes(), signature, key, "me/releases", Platform::LinuxAppImage);
        // A changed file fails the signature itself.
        assert!(matches!(go(&MANIFEST.replace("1.2.3", "1.2.4"), MANIFEST_SIGNATURE, TEST_KEY), Err(Error::Signature)));
        // Another key (the program's own key) did not sign it.
        assert!(matches!(go(MANIFEST, MANIFEST_SIGNATURE, PUBLIC_KEY), Err(Error::Signature)));
        // A genuine signature that names another version or file is not this manifest's.
        assert!(matches!(go(MANIFEST, OTHER_VERSION_SIGNATURE, TEST_KEY), Err(Error::Mismatch)));
        assert!(matches!(go(MANIFEST, OTHER_FILE_SIGNATURE, TEST_KEY), Err(Error::Mismatch)));
        assert!(matches!(go(MANIFEST, "garbage", TEST_KEY), Err(Error::Signature)));
    }

    #[test]
    fn a_signed_manifest_cannot_smuggle_odd_names_into_the_addresses() {
        let go = |manifest: &str, signature: &str| release_from_manifest(manifest.as_bytes(), signature, TEST_KEY, "me/releases", Platform::LinuxAppImage);
        // A version with a folder in it (signed, and named in the signed comment too): refused.
        assert!(matches!(go(r#"{"version":"1.2.3/../x","files":["SoundGaze-x86_64.AppImage","SoundGaze-x86_64.AppImage.minisig"]}"#, "untrusted comment: signature from rsign secret key\nRURwBZDYRIDEqgFvMAfYU+/3hawSFItgZzKO3VQnpcc7/P4DDOBiHBL9y1w+iTH7qhV1B2GY+wV0DErNj9GVyh1G7gvlc/1mGw0=\ntrusted comment: version:1.2.3/../x file:latest.json\nBjsxdNDwiK57TUQCe/mdjnXPeYVsuyl7NL8fEjd83VOcF9IV7C8xC27/E51fH4jlSIQbKjE5IGXSqERiDgdHBg==\n"), Err(Error::Format(_))));
        // A file named with a folder in it is never picked.
        assert!(matches!(go(r#"{"version":"1.2.3","files":["../evil-x86_64.AppImage","../evil-x86_64.AppImage.minisig"]}"#, "untrusted comment: signature from rsign secret key\nRURwBZDYRIDEquwwh+2AKG+Bc5ydDc6FitBMs4J+flsnteGVHPkLtdnpIBSB4Gm07cZ1vbsikhLX6uboFZALoDMf6htTmUcGogs=\ntrusted comment: version:1.2.3 file:latest.json\n/zmwV0oNJDsmeKT1CwGLgYdOZpXosZes8wEg46EuH/OcIpbSWmk8zn3Js0c4dol1bvd2SPeK/EN/QOIWn+d0Bg==\n"), Err(Error::Format(_))));
    }

    #[test]
    fn a_rate_limit_is_recognised_and_says_how_long_to_wait() {
        assert_eq!(rate_limit_minutes(403, Some("0"), Some("1060"), None, 1000), Some(1), "60 s to wait: one minute");
        assert_eq!(rate_limit_minutes(403, Some("0"), Some("1700"), None, 1000), Some(12));
        assert_eq!(rate_limit_minutes(429, None, None, Some("120"), 0), Some(2));
        assert_eq!(rate_limit_minutes(403, Some("12"), Some("1700"), None, 1000), None, "a 403 with checks left is another error");
        assert_eq!(rate_limit_minutes(200, Some("0"), None, None, 0), None);
    }

    #[test]
    fn versions_compare_by_number_not_by_text() {
        assert!(is_newer("0.1.0", "v0.1.1"));
        assert!(is_newer("0.9.0", "0.10.0"), "10 is more than 9");
        assert!(is_newer("1.2", "1.2.1"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.1.9"));
        assert!(!is_newer("0.2.0", "nonsense"), "an unreadable version is never an update");
        assert!(!is_newer("0.2.0", "1.0.0.0.0"), "too many parts is not a version");
        assert!(is_newer("0.2.0", "0.3.0-beta"), "the part after a dash is ignored");
    }

    #[test]
    fn a_version_with_a_letter_and_a_build_number_is_ordered_by_number_then_build() {
        assert!(is_newer("0.1.0", "0.1.0d.1"), "a numbered build is newer than the plain version");
        assert!(is_newer("0.1.0d.9", "0.1.0f.10"), "10 is more than 9, and the letter does not matter");
        assert!(is_newer("0.1.0d.42", "0.1.0n.43"));
        assert!(!is_newer("0.1.0d.42", "0.1.0f.42"), "the same build number is the same version");
        assert!(!is_newer("0.1.0d.42", "0.1.0d.41"));
        assert!(is_newer("0.1.0d.42", "0.2.0c.1"), "the numbers come first");
        assert!(!is_newer("0.2.0c.1", "0.1.0d.42"));
        assert!(is_newer("0.1.0d.42", "v0.1.1c.1"));
        assert!(!is_newer("0.1.0d.42", "0.1.0d.x"), "an unreadable build number is never an update");
    }

    #[test]
    fn the_file_for_this_system_is_picked_with_its_signature() {
        let latest = || Latest {
            tag_name: "v0.3.0".into(),
            body: Some("Notes".into()),
            draft: false,
            prerelease: false,
            assets: vec![
                asset("Vizamba-0.3.0-x86_64.AppImage"),
                asset("Vizamba-0.3.0-x86_64.AppImage.minisig"),
                asset("Vizamba-0.3.0-Setup.exe"),
                asset("Vizamba-0.3.0-Setup.exe.minisig"),
                asset("Vizamba-0.3.0-linux-x86_64.tar.gz"),
                asset("Vizamba-0.3.0-linux-x86_64.tar.gz.minisig"),
            ],
        };
        let r = pick(latest(), Platform::LinuxAppImage).unwrap();
        assert_eq!((r.version.as_str(), r.file_name.as_str()), ("0.3.0", "Vizamba-0.3.0-x86_64.AppImage"));
        assert!(r.signature_url.ends_with(".AppImage.minisig"));
        let t = pick(latest(), Platform::LinuxInstalled).unwrap();
        assert_eq!(t.file_name, "Vizamba-0.3.0-linux-x86_64.tar.gz");
        assert!(t.signature_url.ends_with(".tar.gz.minisig"));
        let w = pick(latest(), Platform::WindowsInstaller).unwrap();
        assert!(w.file_name.ends_with("-Setup.exe"));
        // Without a signature file there is nothing to install; drafts and pre-releases are ignored.
        let mut unsigned = latest();
        unsigned.assets.retain(|a| !a.name.ends_with(".minisig"));
        assert!(pick(unsigned, Platform::LinuxAppImage).is_none());
        let mut draft = latest();
        draft.draft = true;
        assert!(pick(draft, Platform::LinuxAppImage).is_none());
    }

    // (The signed fixtures below keep the bytes they were signed with; they are only test data.)
    #[test]
    fn a_real_signature_checks_out_and_a_changed_file_does_not() {
        let signature = r#"untrusted comment: signature from rsign secret key
RUSM2klK8qRoicUA2gBucdFdenlqiygZlPkeqiHh7/Ry8rzApfa039VAmPgujBjufdlAtCBqJhCbIKj8z+XhyhgI+UTMelhXhw0=
trusted comment: timestamp:1794535719	file:sg-msg.bin	prehashed
I9ycXnqX6Zi72mksQUWZDPU122d156Ps3nXv4oBx14jYh2tL4NGotsHSNVVn0HXn0iomEqm7AjIM9NSXvnOnCg==
"#;
        assert!(verify(PUBLIC_KEY, b"SoundGaze test", signature));
        assert!(!verify(PUBLIC_KEY, b"SoundGaze tesT", signature), "one changed letter is refused");
    }

    fn release(version: &str, file: &str) -> Release {
        Release { version: version.into(), notes: String::new(), file_name: file.into(), file_url: String::new(), signature_url: String::new() }
    }

    #[test]
    fn a_signed_release_is_only_accepted_as_what_it_was_signed_as() {
        let signature = r#"untrusted comment: signature from rsign secret key
RUSM2klK8qRoiRbp3Lfqp06bCIJKzPpmWIP8JCDe6/yljN2RAmfzhnmRqiqFbZPb2nglATnSC9Wg3BjOGKnaXqtp/LBy6lSIPws=
trusted comment: version:1.2.3 file:SoundGaze-1.2.3-x86_64.AppImage
rq/0X5J3xuoCKCDRNKzFDtNMAZ3pHQ8QhvFIsmSx2gOIIU9D3yzmaSSnxAjlutG2CmqQ1GP6GSOBllWKD4VjCg==
"#;
        let data = b"SoundGaze signed release";
        let name = "SoundGaze-1.2.3-x86_64.AppImage";
        assert!(verify_release(PUBLIC_KEY, data, signature, &release("1.2.3", name), "1.0.0").is_ok());
        // The same genuine file announced as a newer version, or under another name, is refused.
        assert!(matches!(verify_release(PUBLIC_KEY, data, signature, &release("99.0.0", name), "1.0.0"), Err(Error::Mismatch)));
        assert!(matches!(verify_release(PUBLIC_KEY, data, signature, &release("1.2.3", "SoundGaze-1.2.3-Setup.exe"), "1.0.0"), Err(Error::Mismatch)));
        // Not newer than what is running: no downgrade, no reinstall.
        assert!(matches!(verify_release(PUBLIC_KEY, data, signature, &release("1.2.3", name), "1.2.3"), Err(Error::Mismatch)));
        assert!(matches!(verify_release(PUBLIC_KEY, data, signature, &release("1.2.3", name), "2.0.0"), Err(Error::Mismatch)));
        // A changed file fails the signature itself.
        assert!(matches!(verify_release(PUBLIC_KEY, b"changed", signature, &release("1.2.3", name), "1.0.0"), Err(Error::Signature)));
    }

    #[test]
    fn an_update_on_disk_is_checked_again_before_it_is_installed() {
        let signature = "untrusted comment: signature from rsign secret key\nRUSM2klK8qRoiRbp3Lfqp06bCIJKzPpmWIP8JCDe6/yljN2RAmfzhnmRqiqFbZPb2nglATnSC9Wg3BjOGKnaXqtp/LBy6lSIPws=\ntrusted comment: version:1.2.3 file:SoundGaze-1.2.3-x86_64.AppImage\nrq/0X5J3xuoCKCDRNKzFDtNMAZ3pHQ8QhvFIsmSx2gOIIU9D3yzmaSSnxAjlutG2CmqQ1GP6GSOBllWKD4VjCg==\n";
        let name = "SoundGaze-1.2.3-x86_64.AppImage";
        let dir = std::env::temp_dir().join(format!("sg-update-verify-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(name);
        assert_eq!(signature_path(&file), dir.join(format!("{name}.minisig")));
        std::fs::write(&file, b"SoundGaze signed release").unwrap();
        // No signature beside it: not installed.
        assert!(matches!(verify_file_with_key(&release("1.2.3", name), &file, "1.0.0", PUBLIC_KEY), Err(Error::Signature)));
        std::fs::write(signature_path(&file), signature).unwrap();
        assert!(verify_file_with_key(&release("1.2.3", name), &file, "1.0.0", PUBLIC_KEY).is_ok());
        // The file was changed after it was downloaded: not installed.
        std::fs::write(&file, b"SoundGaze swapped release").unwrap();
        assert!(matches!(verify_file_with_key(&release("1.2.3", name), &file, "1.0.0", PUBLIC_KEY), Err(Error::Signature)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_names_with_folders_are_not_updates() {
        let latest = |name: &str| Latest {
            tag_name: "v0.3.0".into(),
            body: None,
            draft: false,
            prerelease: false,
            assets: vec![asset(name), asset(&format!("{name}.minisig"))],
        };
        assert!(pick(latest("../../x.AppImage"), Platform::LinuxAppImage).is_none());
        assert!(pick(latest("a/b.AppImage"), Platform::LinuxAppImage).is_none());
        assert!(pick(latest("Vizamba-0.3.0-x86_64.AppImage"), Platform::LinuxAppImage).is_some());
    }

    #[test]
    fn the_version_is_read_from_a_release_file_name() {
        assert_eq!(version_in_file_name("Vizamba-0.1.0n.7-x86_64.AppImage"), Some("0.1.0n.7"));
        assert_eq!(version_in_file_name("Vizamba-0.1.0n.7-linux-x86_64.tar.gz"), Some("0.1.0n.7"));
        assert_eq!(version_in_file_name("Vizamba-0.1.0d.6-Setup.exe"), Some("0.1.0d.6"));
        assert_eq!(version_in_file_name("SoundEra-0.44.0n.64-Setup.exe"), Some("0.44.0n.64"), "from before the rename");
        assert_eq!(version_in_file_name("notes.txt"), None);
    }

    #[test]
    fn garbage_is_not_a_valid_signature() {
        assert!(!verify(PUBLIC_KEY, b"data", "not a signature"));
        assert!(!verify("not a key", b"data", ""));
    }
}
