//! Update checking, verified download and self-replacement.
//!
//! The version comes from Cargo.toml at compile time, so the checker can never
//! drift from the build it ships in. The release metadata is the only network
//! input; everything from it is bounded, parsed and verified before a byte is
//! written to disk, and a download is never applied without matching the
//! SHA-256 digest GitHub publishes for the asset.

use std::cmp::Ordering;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::time::Duration;

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};

use crate::models::UpdateInfo;
use crate::services::paths;

/// The crate version is the single source of truth; `v` is added for display.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_API: &str =
    "https://api.github.com/repos/dissering/Synapse-X86_64/releases/latest";
/// One asset, the exe and the executor DLL at the archive root (ci.yml publish).
pub const RELEASE_ASSET: &str = "Synapse-X-windows-x64.zip";

const USER_AGENT: &str = "SynapseX-Updater/1.0";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const API_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const MAX_RELEASE_JSON: usize = 1024 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;
const PROGRESS_STEP: u64 = 256 * 1024;
const APPLY_SCRIPT: &str = include_str!("apply-update.ps1");

static CANCELLED: AtomicBool = AtomicBool::new(false);
static DOWNLOADING: AtomicBool = AtomicBool::new(false);

pub fn display_version() -> String {
    format!("v{CURRENT_VERSION}")
}

/// A progress update for the update modal; `phase` is downloading, verifying
/// or applying.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub phase: &'static str,
    pub received: u64,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Version {
    core: Vec<u64>,
    prerelease: Vec<Identifier>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Identifier {
    Numeric(u64),
    Alpha(String),
}

impl Version {
    fn parse(value: &str) -> Option<Self> {
        let text = value.trim();
        let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
        if text.is_empty() {
            return None;
        }
        // Build metadata never participates in precedence.
        let text = text.split('+').next().unwrap_or(text);
        let (core, prerelease) = match text.split_once('-') {
            Some((core, prerelease)) => (core, prerelease),
            None => (text, ""),
        };
        let mut parts = Vec::new();
        for part in core.split('.') {
            if parts.len() >= 4
                || part.is_empty()
                || !part.bytes().all(|byte| byte.is_ascii_digit())
            {
                return None;
            }
            parts.push(part.parse::<u64>().ok()?);
        }
        if parts.is_empty() {
            return None;
        }
        let mut identifiers = Vec::new();
        if !prerelease.is_empty() {
            for part in prerelease.split('.') {
                if part.is_empty() || part.len() > 64 {
                    return None;
                }
                if part.bytes().all(|byte| byte.is_ascii_digit()) {
                    identifiers.push(Identifier::Numeric(part.parse::<u64>().ok()?));
                } else {
                    if !part
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                    {
                        return None;
                    }
                    identifiers.push(Identifier::Alpha(part.to_string()));
                }
            }
        }
        Some(Self {
            core: parts,
            prerelease: identifiers,
        })
    }

    fn compare(&self, other: &Self) -> Ordering {
        let length = self.core.len().max(other.core.len());
        for index in 0..length {
            let left = self.core.get(index).copied().unwrap_or(0);
            let right = other.core.get(index).copied().unwrap_or(0);
            match left.cmp(&right) {
                Ordering::Equal => {}
                ordering => return ordering,
            }
        }
        match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
            (true, true) => Ordering::Equal,
            // A release outranks any prerelease of the same core version.
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                for (left, right) in self.prerelease.iter().zip(other.prerelease.iter()) {
                    let ordering = match (left, right) {
                        (Identifier::Numeric(left), Identifier::Numeric(right)) => left.cmp(right),
                        (Identifier::Numeric(_), Identifier::Alpha(_)) => Ordering::Less,
                        (Identifier::Alpha(_), Identifier::Numeric(_)) => Ordering::Greater,
                        (Identifier::Alpha(left), Identifier::Alpha(right)) => left.cmp(right),
                    };
                    if ordering != Ordering::Equal {
                        return ordering;
                    }
                }
                self.prerelease.len().cmp(&other.prerelease.len())
            }
        }
    }
}

/// True only when `latest` is a well-formed version newer than `current`.
/// An unparsable tag is never treated as an update.
pub fn is_newer(current: &str, latest: &str) -> bool {
    match (Version::parse(current), Version::parse(latest)) {
        (Some(current), Some(latest)) => latest.compare(&current) == Ordering::Greater,
        (_, None) => false,
        (None, Some(_)) => {
            let current = current.trim().trim_start_matches(['v', 'V']).to_ascii_lowercase();
            let latest = latest.trim().trim_start_matches(['v', 'V']).to_ascii_lowercase();
            !latest.is_empty() && current != latest
        }
    }
}

/// Accepts GitHub's `sha256:<hex>` digest form and a bare 64-character hex
/// digest; anything else is refused rather than guessed at.
pub fn parse_sha256_digest(value: &str) -> Option<String> {
    let digest = value.trim();
    let (algorithm, hex) = match digest.split_once(':') {
        Some((algorithm, hex)) => (algorithm, hex),
        None => ("sha256", digest),
    };
    if !algorithm.eq_ignore_ascii_case("sha256") || hex.len() != 64 {
        return None;
    }
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some(hex.to_ascii_lowercase())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub html_url: String,
    pub asset: Option<ReleaseAsset>,
}

fn select_asset(assets: &[serde_json::Value]) -> Option<ReleaseAsset> {
    let asset = assets.iter().find(|asset| {
        asset
            .get("name")
            .and_then(serde_json::Value::as_str)
            .map(|name| name.eq_ignore_ascii_case(RELEASE_ASSET))
            .unwrap_or(false)
    })?;
    Some(ReleaseAsset {
        name: asset.get("name")?.as_str()?.to_string(),
        url: asset.get("browser_download_url")?.as_str()?.to_string(),
        size: asset.get("size").and_then(serde_json::Value::as_u64).unwrap_or(0),
        sha256: asset
            .get("digest")
            .and_then(serde_json::Value::as_str)
            .and_then(parse_sha256_digest),
    })
}

pub fn parse_release(root: &serde_json::Value) -> Option<Release> {
    let tag = root.get("tag_name")?.as_str()?.trim().to_string();
    if tag.is_empty() {
        return None;
    }
    let assets = root
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    Some(Release {
        tag,
        html_url: root
            .get("html_url")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string(),
        asset: select_asset(assets),
    })
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .user_agent(USER_AGENT)
        .build()
        .map_err(|error| format!("Could not create the update client: {error}"))
}

async fn read_body_limited(response: reqwest::Response, limit: usize) -> Result<Vec<u8>, String> {
    if response.content_length().map(|length| length > limit as u64).unwrap_or(false) {
        return Err("The release metadata was larger than expected.".to_string());
    }
    let mut response = response;
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("Could not read the release metadata: {error}"))?
    {
        if body.len() + chunk.len() > limit {
            return Err("The release metadata was larger than expected.".to_string());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

async fn fetch_release(client: &reqwest::Client) -> Result<Release, String> {
    let response = client
        .get(RELEASES_API)
        .timeout(API_TIMEOUT)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| format!("Could not reach the release server: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "The release server returned HTTP {}.",
            response.status()
        ));
    }
    let body = read_body_limited(response, MAX_RELEASE_JSON).await?;
    let root: serde_json::Value = serde_json::from_slice(&body)
        .map_err(|error| format!("The release metadata was not valid JSON: {error}"))?;
    parse_release(&root).ok_or_else(|| "The latest release has no version tag.".to_string())
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

fn fixed_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0u8;
    for (left, right) in left.iter().zip(right) {
        difference |= left ^ right;
    }
    difference == 0
}

pub fn file_sha256(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

async fn running_executable_sha256() -> Option<String> {
    let path = std::env::current_exe().ok()?;
    tokio::task::spawn_blocking(move || file_sha256(&path).ok())
        .await
        .ok()
        .flatten()
}

/// Records what the helper installed, so a build whose internal version
/// string is stale does not prompt for the release it is already running.
fn marker_path() -> std::path::PathBuf {
    paths::root().join("lib").join("update-state.txt")
}

fn parse_marker(text: &str) -> Option<(String, String)> {
    let mut exe = None;
    let mut tag = None;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("exe=") {
            exe = Some(value.trim().to_ascii_lowercase());
        } else if let Some(value) = line.strip_prefix("tag=") {
            tag = Some(value.trim().to_string());
        }
    }
    match (exe, tag) {
        (Some(exe), Some(tag)) if !exe.is_empty() && !tag.is_empty() => Some((exe, tag)),
        _ => None,
    }
}

/// True only when the helper recorded this exact executable as the installed
/// build and the recorded tag is not older than the published tag. The
/// executable's internal version string can lag behind what was installed.
fn marker_shows_current(marker: Option<&str>, running_sha256: &str, release_tag: &str) -> bool {
    match marker.and_then(parse_marker) {
        Some((installed_exe, installed_tag)) => {
            installed_exe.eq_ignore_ascii_case(running_sha256)
                && !is_newer(&installed_tag, release_tag)
        }
        None => false,
    }
}

fn installed_marker_current(running_sha256: Option<&str>, release_tag: &str) -> bool {
    let Some(running_sha256) = running_sha256 else {
        return false;
    };
    let marker = std::fs::read_to_string(marker_path()).ok();
    marker_shows_current(marker.as_deref(), running_sha256, release_tag)
}

pub async fn check() -> UpdateInfo {
    let mut info = UpdateInfo {
        available: false,
        current_version: display_version(),
        latest_version: String::new(),
        release_url: String::new(),
        installable: false,
        asset_name: String::new(),
        asset_size: 0,
    };
    let Ok(client) = client() else {
        return info;
    };
    let Ok(release) = fetch_release(&client).await else {
        return info;
    };
    info.latest_version = release.tag.clone();
    info.release_url = release.html_url.clone();
    if let Some(asset) = &release.asset {
        info.asset_name = asset.name.clone();
        info.asset_size = asset.size;
        info.installable = asset.sha256.is_some();
    }
    if !is_newer(CURRENT_VERSION, &release.tag) {
        return info;
    }
    // A stale version constant must not keep prompting after the release was
    // installed. The release asset digest is the ZIP, so it cannot be compared
    // with the executable; the helper's exe+tag marker is the authority.
    let running = running_executable_sha256().await;
    if installed_marker_current(running.as_deref(), &release.tag) {
        return info;
    }
    info.available = true;
    info
}

fn emit_progress(app: &AppHandle, phase: &'static str, received: u64, total: u64) {
    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            phase,
            received,
            total,
        },
    );
}

fn update_work_dir() -> Result<PathBuf, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("SynapseXUpdate-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("Could not create the update folder: {error}"))?;
    Ok(dir)
}

async fn download_asset(
    app: &AppHandle,
    client: &reqwest::Client,
    asset: &ReleaseAsset,
    destination: &Path,
) -> Result<String, String> {
    if !asset.url.starts_with("https://") {
        return Err("The release asset URL is not HTTPS.".to_string());
    }
    if asset.size > MAX_DOWNLOAD_BYTES {
        return Err("The release asset is larger than the updater allows.".to_string());
    }
    let response = client
        .get(&asset.url)
        .timeout(DOWNLOAD_TIMEOUT)
        .send()
        .await
        .map_err(|error| format!("Could not download the update: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "The update download returned HTTP {}.",
            response.status()
        ));
    }
    let total = response.content_length().unwrap_or(asset.size);
    if total > MAX_DOWNLOAD_BYTES {
        return Err("The release asset is larger than the updater allows.".to_string());
    }
    let mut file = tokio::fs::File::create(destination)
        .await
        .map_err(|error| format!("Could not create the update file: {error}"))?;
    use tokio::io::AsyncWriteExt;
    let mut response = response;
    let mut hasher = Sha256::new();
    let mut received: u64 = 0;
    let mut last_report: u64 = 0;
    emit_progress(app, "downloading", 0, total);
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("The update download was interrupted: {error}"))?
    {
        if CANCELLED.load(AtomicOrdering::SeqCst) {
            return Err("The update was cancelled.".to_string());
        }
        received += chunk.len() as u64;
        if received > MAX_DOWNLOAD_BYTES {
            return Err("The release asset is larger than the updater allows.".to_string());
        }
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|error| format!("Could not write the update file: {error}"))?;
        if received - last_report >= PROGRESS_STEP {
            last_report = received;
            emit_progress(app, "downloading", received, total);
        }
    }
    file.flush()
        .await
        .map_err(|error| format!("Could not write the update file: {error}"))?;
    if received == 0 {
        return Err("The downloaded update file is empty.".to_string());
    }
    emit_progress(app, "downloading", received, total);
    Ok(hex(&hasher.finalize()))
}

pub fn cancel() {
    CANCELLED.store(true, AtomicOrdering::SeqCst);
}

pub async fn download_and_apply(app: &AppHandle) -> Result<(), String> {
    if DOWNLOADING.swap(true, AtomicOrdering::SeqCst) {
        return Err("An update is already in progress.".to_string());
    }
    CANCELLED.store(false, AtomicOrdering::SeqCst);
    let result = download_and_apply_inner(app).await;
    DOWNLOADING.store(false, AtomicOrdering::SeqCst);
    result
}

async fn download_and_apply_inner(app: &AppHandle) -> Result<(), String> {
    let client = client()?;
    let release = fetch_release(&client).await?;
    if !is_newer(CURRENT_VERSION, &release.tag) {
        return Err("Synapse X is already up to date.".to_string());
    }
    let asset = release.asset.ok_or_else(|| {
        format!("The latest release does not include {RELEASE_ASSET}.")
    })?;
    let expected = asset.sha256.clone().ok_or_else(|| {
        "The latest release has no SHA-256 digest for the update, so it was refused."
            .to_string()
    })?;
    let running = running_executable_sha256().await;
    if installed_marker_current(running.as_deref(), &release.tag) {
        return Err("This executable is already the installed release.".to_string());
    }
    let target = std::env::current_exe()
        .map_err(|error| format!("Could not locate the running executable: {error}"))?;
    let work_dir = update_work_dir()?;
    let zip_path = work_dir.join("payload.zip");
    let downloaded = match download_asset(app, &client, &asset, &zip_path).await {
        Ok(digest) => digest,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&work_dir);
            return Err(error);
        }
    };
    emit_progress(app, "verifying", asset.size, asset.size);
    if !fixed_time_eq(downloaded.as_bytes(), expected.as_bytes()) {
        let _ = std::fs::remove_dir_all(&work_dir);
        return Err("The downloaded update failed SHA-256 verification and was discarded."
            .to_string());
    }
    if CANCELLED.load(AtomicOrdering::SeqCst) {
        let _ = std::fs::remove_dir_all(&work_dir);
        return Err("The update was cancelled.".to_string());
    }
    let script_path = work_dir.join("apply-update.ps1");
    if let Err(error) = std::fs::write(&script_path, APPLY_SCRIPT) {
        let _ = std::fs::remove_dir_all(&work_dir);
        return Err(format!("Could not write the update helper: {error}"));
    }
    let mut command = std::process::Command::new("powershell.exe");
    command
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(&script_path)
        .arg(std::process::id().to_string())
        .arg(&target)
        .arg(&work_dir)
        .arg(&expected)
        .arg(marker_path())
        .arg(&release.tag);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows::Win32::System::Threading::CREATE_NO_WINDOW;
        command.creation_flags(CREATE_NO_WINDOW.0);
    }
    if let Err(error) = command.spawn() {
        let _ = std::fs::remove_dir_all(&work_dir);
        return Err(format!("Could not start the update helper: {error}"));
    }
    emit_progress(app, "applying", asset.size, asset.size);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison_is_numeric_not_lexical() {
        assert!(is_newer("0.9.0", "0.10.0"));
        assert!(!is_newer("0.10.0", "0.9.0"));
        assert!(is_newer("0.4.9", "0.4.10"));
        assert!(!is_newer("0.4.10", "0.4.9"));
        assert!(is_newer("1.0.0", "1.0.1"));
        assert!(!is_newer("1.0.1", "1.0.0"));
    }

    #[test]
    fn version_tags_accept_v_prefix_and_padding() {
        assert!(is_newer("0.4.1", "v0.4.2"));
        assert!(is_newer("0.4.1", "V0.4.2"));
        assert!(!is_newer("0.4.1", "v0.4.1"));
        assert!(!is_newer("v0.4.1", "0.4.1"));
        assert!(!is_newer("0.4.1", "0.4.1.0"));
        assert!(is_newer("0.4.1", "0.5"));
    }

    #[test]
    fn prerelease_sorts_before_release() {
        assert!(is_newer("0.5.0-beta.1", "0.5.0"));
        assert!(!is_newer("0.5.0", "0.5.0-beta.1"));
        assert!(is_newer("0.5.0-beta.1", "0.5.0-beta.2"));
        assert!(is_newer("0.5.0-beta.9", "0.5.0-beta.10"));
        assert!(is_newer("0.5.0-alpha", "0.5.0-beta"));
        assert!(is_newer("0.5.0-beta", "0.5.0-beta.1"));
    }

    #[test]
    fn unparsable_latest_is_never_an_update() {
        assert!(!is_newer("0.4.1", "not-a-version"));
        assert!(!is_newer("0.4.1", ""));
        assert!(!is_newer("0.4.1", "v"));
        assert!(!is_newer("0.4.1", "0.4.1.0.1"));
    }

    #[test]
    fn digest_parsing_accepts_github_form() {
        let hex = "a".repeat(64);
        assert_eq!(
            parse_sha256_digest(&format!("sha256:{hex}")),
            Some(hex.clone())
        );
        assert_eq!(
            parse_sha256_digest(&format!("SHA256:{}", hex.to_uppercase())),
            Some(hex.clone())
        );
        assert_eq!(parse_sha256_digest(&hex), Some(hex.clone()));
        assert_eq!(parse_sha256_digest(&format!("  sha256:{hex}  ")), Some(hex));
    }

    #[test]
    fn digest_parsing_rejects_bad_values() {
        assert_eq!(parse_sha256_digest(""), None);
        assert_eq!(parse_sha256_digest("sha256:"), None);
        assert_eq!(parse_sha256_digest("sha256:abc"), None);
        assert_eq!(parse_sha256_digest(&format!("md5:{}", "a".repeat(64))), None);
        assert_eq!(parse_sha256_digest(&format!("sha256:{}", "z".repeat(64))), None);
        assert_eq!(parse_sha256_digest(&"a".repeat(63)), None);
    }

    #[test]
    fn release_parsing_selects_the_windows_asset() {
        let digest = "b".repeat(64);
        let root: serde_json::Value = serde_json::from_str(&format!(
            r#"{{
                "tag_name": "v0.4.1",
                "html_url": "https://github.com/dissering/Synapse-X86_64/releases/tag/v0.4.1",
                "assets": [
                    {{ "name": "notes.txt", "browser_download_url": "https://example.test/notes.txt", "size": 3 }},
                    {{ "name": "{RELEASE_ASSET}", "browser_download_url": "https://example.test/{RELEASE_ASSET}", "size": 1234, "digest": "sha256:{digest}" }}
                ]
            }}"#
        ))
        .unwrap();
        let release = parse_release(&root).unwrap();
        assert_eq!(release.tag, "v0.4.1");
        assert_eq!(release.asset.as_ref().unwrap().size, 1234);
        assert_eq!(release.asset.as_ref().unwrap().sha256, Some(digest));
    }

    #[test]
    fn release_parsing_without_digest_is_not_installable() {
        let root: serde_json::Value = serde_json::from_str(&format!(
            r#"{{ "tag_name": "v0.4.1", "assets": [ {{ "name": "{RELEASE_ASSET}", "browser_download_url": "https://example.test/a.zip", "size": 1 }} ] }}"#
        ))
        .unwrap();
        let release = parse_release(&root).unwrap();
        assert_eq!(release.asset.as_ref().unwrap().sha256, None);
    }

    #[test]
    fn release_parsing_requires_a_tag() {
        let root: serde_json::Value = serde_json::from_str(r#"{ "tag_name": "  " }"#).unwrap();
        assert!(parse_release(&root).is_none());
    }

    #[test]
    fn fixed_time_equality_matches_exact_bytes_only() {
        assert!(fixed_time_eq(b"abcd", b"abcd"));
        assert!(!fixed_time_eq(b"abcd", b"abce"));
        assert!(!fixed_time_eq(b"abcd", b"abc"));
    }

    #[test]
    fn marker_parsing_requires_both_fields() {
        assert_eq!(
            parse_marker("tag=v0.4.1\nexe=ABC123\n"),
            Some(("abc123".to_string(), "v0.4.1".to_string()))
        );
        assert_eq!(parse_marker("tag=v0.4.1"), None);
        assert_eq!(parse_marker("exe=abc"), None);
        assert_eq!(parse_marker(""), None);
    }

    #[test]
    fn marker_requires_matching_exe_and_a_current_tag() {
        let exe = "a".repeat(64);
        let newer = "b".repeat(64);
        let marker = format!("tag=v0.5.2\nexe={exe}\n");
        assert!(marker_shows_current(Some(&marker), &exe, "v0.5.2"));
        assert!(marker_shows_current(Some(&marker), &exe, "v0.5.1"));
        assert!(!marker_shows_current(Some(&marker), &exe, "v0.5.3"));
        assert!(!marker_shows_current(Some(&marker), &newer, "v0.5.2"));
        assert!(!marker_shows_current(None, &exe, "v0.5.2"));
        assert!(!marker_shows_current(Some("tag=v0.5.2"), &exe, "v0.5.2"));
    }

    #[test]
    fn hex_encoding_is_lowercase_and_padded() {
        assert_eq!(hex(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
    }
}
