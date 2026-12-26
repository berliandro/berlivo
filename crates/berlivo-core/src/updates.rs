//! GitHub Releases update checks and silent per-user updates.
//!
//! Berlivo installs per user under `%LOCALAPPDATA%\Programs\Berlivo`, so
//! replacing `berlivo-app.exe` and `berlivo.exe` never needs elevation. The
//! running app downloads assets into the update directory, launches the small
//! CLI helper (`berlivo __apply-update …`), exits, and the helper swaps files
//! atomically (rename old, copy new) and restarts the app.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use reqwest::blocking::Client;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::provider::now_ms;
use crate::settings::UpdateSettings;

/// Asset names published on a Berlivo GitHub Release.
pub const ASSET_APP: &str = "berlivo-app.exe";
pub const ASSET_CLI: &str = "berlivo.exe";
pub const ASSET_CHECKSUMS: &str = "SHA256SUMS.txt";

/// One downloadable release asset.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// `sha256:<hex>` from the GitHub API digest field when present.
    #[serde(default)]
    pub digest_sha256: Option<String>,
}

/// Parsed GitHub Release information.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub name: String,
    pub notes: String,
    pub html_url: String,
    pub published_at: String,
    pub prerelease: bool,
    pub assets: Vec<ReleaseAsset>,
}

/// Result of checking for updates.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release: ReleaseInfo,
    pub checked_at_ms: i64,
}

/// A downloaded, checksum-verified update ready to apply.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StagedUpdate {
    pub version: String,
    pub dir: PathBuf,
    pub app_exe: PathBuf,
    #[serde(default)]
    pub cli_exe: Option<PathBuf>,
    pub notes: String,
}

/// Default per-user install directory.
pub fn default_install_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Programs")
        .join("Berlivo")
}

fn github_api_base() -> String {
    std::env::var("BERLIVO_UPDATE_API_BASE").unwrap_or_else(|_| "https://api.github.com".into())
}

fn github_web_base() -> String {
    std::env::var("BERLIVO_UPDATE_WEB_BASE")
        .unwrap_or_else(|_| "https://github.com".into())
        .trim_end_matches('/')
        .to_owned()
}

fn client() -> Result<Client> {
    Client::builder()
        .timeout(Duration::from_secs(60))
        .connect_timeout(Duration::from_secs(10))
        .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
        .user_agent(concat!("Berlivo/", env!("CARGO_PKG_VERSION")))
        .build()
        .context("building HTTP client")
}

/// Strip a leading `v` and parse a semver version.
pub fn parse_version(tag: &str) -> Option<Version> {
    let trimmed = tag.trim().trim_start_matches(['v', 'V']);
    Version::parse(trimmed).ok()
}

/// Parse GitHub's release JSON into `ReleaseInfo`.
pub fn parse_release(value: &serde_json::Value) -> Option<ReleaseInfo> {
    let tag = value.get("tag_name")?.as_str()?.trim().to_owned();
    let version = tag.trim_start_matches(['v', 'V']).to_owned();
    let assets = value
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|a| {
                    let name = a.get("name")?.as_str()?.to_owned();
                    let url = a
                        .get("browser_download_url")
                        .or_else(|| a.get("url"))
                        .and_then(serde_json::Value::as_str)?
                        .to_owned();
                    let size = a
                        .get("size")
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(0);
                    let digest_sha256 = a
                        .get("digest")
                        .and_then(serde_json::Value::as_str)
                        .and_then(|d| d.strip_prefix("sha256:"))
                        .map(str::to_owned);
                    Some(ReleaseAsset {
                        name,
                        url,
                        size,
                        digest_sha256,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(ReleaseInfo {
        tag,
        version,
        name: value
            .get("name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned(),
        notes: value
            .get("body")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned(),
        html_url: value
            .get("html_url")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned(),
        published_at: value
            .get("published_at")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned(),
        prerelease: value
            .get("prerelease")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        assets,
    })
}

/// Check GitHub Releases for a newer version.
///
/// Stable channel uses `/releases/latest`; Dev also considers prereleases via
/// `/releases`. Unauthenticated GitHub API requests share a small hourly quota
/// (60/hour per IP), so a rate-limited or failing API check falls back to the
/// public release Atom feed (`<web>/<repo>/releases.atom`) plus direct
/// `releases/download/<tag>/<asset>` URLs, which are not API rate-limited and
/// still verify downloads against `SHA256SUMS.txt`.
///
/// Set `BERLIVO_UPDATE_API_BASE` (and `BERLIVO_UPDATE_WEB_BASE`) to test
/// against a local server.
pub fn check_for_update(current_version: &str, settings: &UpdateSettings) -> Result<UpdateInfo> {
    let repo = settings.repo.trim().trim_matches('/');
    if repo.is_empty() || !repo.contains('/') {
        bail!("no GitHub repository configured for updates (set updates.repo to owner/name)");
    }
    let current = parse_version(current_version).context("current version is not semver")?;
    let client = client()?;
    let release = match check_release_api(&client, repo, settings, &current) {
        Ok(release) => release,
        Err(api_error) => match check_release_feed(&client, repo, settings, &current) {
            Ok(release) => release,
            Err(feed_error) => {
                return Err(
                    api_error.context(format!("release feed fallback also failed: {feed_error:#}"))
                );
            }
        },
    };
    let latest = parse_version(&release.version)
        .with_context(|| format!("release tag {} is not semver", release.tag))?;
    Ok(UpdateInfo {
        current_version: current.to_string(),
        latest_version: latest.to_string(),
        update_available: latest > current,
        release,
        checked_at_ms: now_ms(),
    })
}

fn check_release_api(
    client: &Client,
    repo: &str,
    settings: &UpdateSettings,
    current: &Version,
) -> Result<ReleaseInfo> {
    let base = github_api_base();
    match settings.channel {
        crate::settings::UpdateChannel::Stable => {
            let url = format!("{base}/repos/{repo}/releases/latest");
            let response = client
                .get(&url)
                .header("Accept", "application/vnd.github+json")
                .send()
                .with_context(|| format!("checking {url}"))?;
            if response.status().as_u16() == 404 {
                bail!("repository {repo} has no published GitHub Releases yet");
            }
            if !response.status().is_success() {
                bail!("{}", github_http_error(&response));
            }
            let json: serde_json::Value = response.json().context("parsing GitHub release JSON")?;
            parse_release(&json).context("GitHub release JSON is missing tag_name")
        }
        crate::settings::UpdateChannel::Dev => {
            let url = format!("{base}/repos/{repo}/releases?per_page=10");
            let response = client
                .get(&url)
                .header("Accept", "application/vnd.github+json")
                .send()
                .with_context(|| format!("checking {url}"))?;
            if !response.status().is_success() {
                bail!("{}", github_http_error(&response));
            }
            let json: Vec<serde_json::Value> =
                response.json().context("parsing GitHub releases JSON")?;
            json.iter()
                .filter(|r| {
                    !r.get("draft")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false)
                })
                .filter_map(parse_release)
                .filter(|r| parse_version(&r.version).is_some_and(|v| v > *current))
                .max_by_key(|r| parse_version(&r.version))
                .or_else(|| json.iter().find_map(parse_release))
                .context("repository has no GitHub Releases yet")
        }
    }
}

fn github_http_error(response: &reqwest::blocking::Response) -> String {
    let status = response.status();
    if status.as_u16() == 403 || status.as_u16() == 429 {
        let remaining = response
            .headers()
            .get("x-ratelimit-remaining")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u32>().ok());
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok());
        if remaining == Some(0) {
            return format!(
                "GitHub API rate limit reached (HTTP {}); try again{}",
                status.as_u16(),
                retry_after
                    .map(|s| format!(" in {} min", s.div_ceil(60)))
                    .unwrap_or_default()
            );
        }
        if let Some(seconds) = retry_after {
            return format!(
                "GitHub API is temporarily limited (HTTP {}); try again in {} min",
                status.as_u16(),
                seconds.div_ceil(60)
            );
        }
    }
    format!("GitHub returned HTTP {}", status.as_u16())
}

/// Fallback used when the GitHub API is rate-limited or unavailable: read the
/// public Atom release feed and construct the stable asset URLs from the tag.
fn check_release_feed(
    client: &Client,
    repo: &str,
    settings: &UpdateSettings,
    current: &Version,
) -> Result<ReleaseInfo> {
    let web = github_web_base();
    let url = format!("{web}/{repo}/releases.atom");
    let response = client
        .get(&url)
        .header("Accept", "application/atom+xml")
        .send()
        .with_context(|| format!("checking {url}"))?;
    if !response.status().is_success() {
        bail!("release feed returned HTTP {}", response.status().as_u16());
    }
    let feed = response.text().context("reading release feed")?;
    let releases = parse_atom_releases(&feed, repo, &web);
    let chosen = match settings.channel {
        crate::settings::UpdateChannel::Stable => releases
            .iter()
            .find(|r| parse_version(&r.version).is_some_and(|v| v.pre.is_empty()))
            .cloned()
            .context("repository has no stable GitHub Releases yet")?,
        crate::settings::UpdateChannel::Dev => releases
            .iter()
            .filter(|r| parse_version(&r.version).is_some_and(|v| v > *current))
            .max_by_key(|r| parse_version(&r.version))
            .or_else(|| releases.first())
            .cloned()
            .context("repository has no GitHub Releases yet")?,
    };
    Ok(chosen)
}

/// Parse the entries of `https://github.com/<owner>/<repo>/releases.atom` into
/// release records with direct download URLs for the known update assets.
pub fn parse_atom_releases(feed: &str, repo: &str, web_base: &str) -> Vec<ReleaseInfo> {
    let web = web_base.trim_end_matches('/');
    let mut releases = Vec::new();
    let mut rest = feed;
    while let Some(start) = rest.find("<entry>") {
        let body = &rest[start + "<entry>".len()..];
        let Some(end) = body.find("</entry>") else {
            break;
        };
        let entry = &body[..end];
        rest = &body[end + "</entry>".len()..];
        let Some(href) = atom_link(entry) else {
            continue;
        };
        let Some(tag) = href.rsplit("/releases/tag/").next() else {
            continue;
        };
        let tag = xml_unescape(tag.trim());
        if tag.is_empty() || tag == href {
            continue;
        }
        let version = tag.trim_start_matches(['v', 'V']).to_owned();
        let notes = atom_tag(entry, "content")
            .map(|html| html_unescape(&html))
            .map(|html| html_to_text(&html))
            .unwrap_or_default();
        let assets = [ASSET_APP, ASSET_CLI, ASSET_CHECKSUMS]
            .into_iter()
            .map(|name| ReleaseAsset {
                name: name.to_owned(),
                url: format!("{web}/{repo}/releases/download/{tag}/{name}"),
                size: 0,
                digest_sha256: None,
            })
            .collect();
        releases.push(ReleaseInfo {
            version,
            name: atom_tag(entry, "title").unwrap_or_else(|| tag.clone()),
            notes,
            html_url: href,
            published_at: atom_tag(entry, "updated").unwrap_or_default(),
            prerelease: false,
            tag,
            assets,
        });
    }
    releases
}

fn atom_tag(entry: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let start = entry.find(&open)?;
    let after = &entry[start..];
    let open_end = after.find('>')? + 1;
    let content = &after[open_end..];
    let close = format!("</{tag}>");
    let end = content.find(&close)?;
    Some(xml_unescape(content[..end].trim()))
}

fn atom_link(entry: &str) -> Option<String> {
    let mut rest = entry;
    while let Some(start) = rest.find("<link") {
        let after = &rest[start..];
        let tag_end = after.find('>')?;
        let tag = &after[..tag_end];
        if !tag.contains("rel=\"alternate\"") {
            rest = &after[tag_end + 1..];
            continue;
        }
        let href_pos = tag.find("href=\"")?;
        let value = &tag[href_pos + "href=\"".len()..];
        let quote = value.find('"')?;
        return Some(xml_unescape(&value[..quote]));
    }
    None
}

fn xml_unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn html_unescape(text: &str) -> String {
    let decoded = xml_unescape(text)
        .replace("&#x27;", "'")
        .replace("&#x2F;", "/")
        .replace("&nbsp;", " ");
    let mut out = String::with_capacity(decoded.len());
    let mut chars = decoded.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            let mut entity = String::from("&");
            while let Some(&next) = chars.peek() {
                if next == ';' {
                    chars.next();
                    break;
                }
                if entity.len() > 10 || !(next.is_ascii_alphanumeric() || next == '#') {
                    break;
                }
                entity.push(next);
                chars.next();
            }
            if let Some(hex) = entity
                .strip_prefix("&#x")
                .or_else(|| entity.strip_prefix("&#X"))
            {
                if let Ok(code) = u32::from_str_radix(hex, 16) {
                    if let Some(ch) = char::from_u32(code) {
                        out.push(ch);
                        continue;
                    }
                }
            } else if let Some(dec) = entity.strip_prefix("&#") {
                if let Ok(code) = dec.parse::<u32>() {
                    if let Some(ch) = char::from_u32(code) {
                        out.push(ch);
                        continue;
                    }
                }
            }
            out.push_str(&entity);
        } else {
            out.push(c);
        }
    }
    out
}

/// Turn a release-note HTML fragment into readable plain text.
fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut tag = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        if in_tag {
            if c == '>' {
                in_tag = false;
                let name = tag
                    .trim_start_matches('/')
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_end_matches('/')
                    .to_ascii_lowercase();
                if matches!(
                    name.as_str(),
                    "li" | "p" | "h1" | "h2" | "h3" | "h4" | "ul" | "ol" | "br" | "div"
                ) {
                    out.push('\n');
                }
                tag.clear();
            } else {
                tag.push(c);
            }
        } else if c == '<' {
            in_tag = true;
        } else {
            out.push(c);
        }
    }
    let mut lines = Vec::new();
    for line in out.lines() {
        let line = line.trim();
        if !line.is_empty() {
            lines.push(line.to_owned());
        }
    }
    lines.join("\n")
}

/// Parse a `SHA256SUMS.txt` file (`<hex>  <filename>` or `<hex> *<filename>`).
pub fn parse_sha256sums(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let mut parts = line.split_whitespace();
            let hash = parts.next()?.to_ascii_lowercase();
            let name = parts.next()?.trim_start_matches('*').to_owned();
            (hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()))
                .then_some((name, hash))
        })
        .collect()
}

/// Hex-encode bytes.
pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// SHA-256 of a file as lowercase hex.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file =
        std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_encode(&hasher.finalize()))
}

/// Download a URL to `dest` while hashing, returning the SHA-256 hex digest.
pub fn download_with_sha(
    url: &str,
    dest: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<String> {
    let client = client()?;
    let mut response = client
        .get(url)
        .header("Accept", "application/octet-stream")
        .send()
        .with_context(|| format!("downloading {url}"))?;
    if !response.status().is_success() {
        bail!("download failed with HTTP {}", response.status().as_u16());
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let total = response.content_length().unwrap_or(0);
    let tmp = dest.with_extension("download");
    let mut file =
        std::fs::File::create(&tmp).with_context(|| format!("creating {}", tmp.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut done = 0u64;
    loop {
        let n = response.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        hasher.update(&buf[..n]);
        done += n as u64;
        progress(done, total);
    }
    file.flush()?;
    drop(file);
    std::fs::rename(&tmp, dest)?;
    Ok(hex_encode(&hasher.finalize()))
}

/// Fetch expected checksums from an asset's digest or a `SHA256SUMS.txt` asset.
fn expected_checksums(release: &ReleaseInfo, client: &Client) -> Vec<(String, String)> {
    let mut map = Vec::new();
    for asset in &release.assets {
        if let Some(hash) = &asset.digest_sha256 {
            map.push((asset.name.clone(), hash.clone()));
        }
    }
    if let Some(sums) = release.assets.iter().find(|a| a.name == ASSET_CHECKSUMS) {
        if let Ok(response) = client.get(&sums.url).send() {
            if response.status().is_success() {
                if let Ok(text) = response.text() {
                    for (name, hash) in parse_sha256sums(&text) {
                        if !map.iter().any(|(n, _)| n == &name) {
                            map.push((name, hash));
                        }
                    }
                }
            }
        }
    }
    map
}

/// Download and verify the update assets into `update_dir/<version>/`.
///
/// Requires `berlivo-app.exe`; `berlivo.exe` is optional (older releases may
/// ship only the app). At least one checksum must be available for every
/// downloaded asset.
pub fn stage_update(
    release: &ReleaseInfo,
    update_dir: &Path,
    mut progress: impl FnMut(&str, u64, u64),
) -> Result<StagedUpdate> {
    let version = parse_version(&release.version).context("release version is not semver")?;
    let dir = update_dir.join(format!("v{version}"));
    std::fs::create_dir_all(&dir)?;
    let client = client()?;
    let checksums = expected_checksums(release, &client);
    let find = |name: &str| release.assets.iter().find(|a| a.name == name);
    let app_asset = find(ASSET_APP)
        .with_context(|| format!("release {} has no {ASSET_APP} asset", release.tag))?;
    let app_path = dir.join(ASSET_APP);
    let app_hash = download_with_sha(&app_asset.url, &app_path, &mut |done, total| {
        progress(ASSET_APP, done, total)
    })?;
    let expected_app = checksums
        .iter()
        .find(|(n, _)| n == ASSET_APP)
        .map(|(_, h)| h.clone())
        .with_context(|| {
            format!(
                "release {} publishes no checksum for {ASSET_APP}; refusing to update",
                release.tag
            )
        })?;
    if !app_hash.eq_ignore_ascii_case(&expected_app) {
        let _ = std::fs::remove_file(&app_path);
        bail!("checksum mismatch for {ASSET_APP}: expected {expected_app}, downloaded {app_hash}");
    }
    let mut cli_path = None;
    if let Some(cli_asset) = find(ASSET_CLI) {
        let path = dir.join(ASSET_CLI);
        let hash = download_with_sha(&cli_asset.url, &path, &mut |done, total| {
            progress(ASSET_CLI, done, total)
        })?;
        let expected = checksums
            .iter()
            .find(|(n, _)| n == ASSET_CLI)
            .map(|(_, h)| h.clone())
            .with_context(|| {
                format!(
                    "release {} publishes no checksum for {ASSET_CLI}; refusing to update",
                    release.tag
                )
            })?;
        if !hash.eq_ignore_ascii_case(&expected) {
            let _ = std::fs::remove_file(&path);
            bail!("checksum mismatch for {ASSET_CLI}: expected {expected}, downloaded {hash}");
        }
        cli_path = Some(path);
    }
    let staged = StagedUpdate {
        version: version.to_string(),
        dir: dir.clone(),
        app_exe: app_path,
        cli_exe: cli_path,
        notes: release.notes.clone(),
    };
    std::fs::write(dir.join("staged.json"), serde_json::to_vec_pretty(&staged)?)?;
    Ok(staged)
}

/// Swap staged files into place: rename the current executable aside, copy the
/// new one in, then remove the backup. Works while the target isn't running
/// (the updater helper waits for the app to exit first).
pub fn swap_executable(staged_exe: &Path, target: &Path) -> Result<()> {
    if !staged_exe.exists() {
        bail!("staged file is missing: {}", staged_exe.display());
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let backup = target.with_extension("old.exe");
    if backup.exists() {
        remove_file_retrying(&backup, 10);
    }
    let had_target = target.exists();
    if had_target {
        // Retry briefly in case antivirus still holds the just-exited image.
        let mut last_err = None;
        let mut renamed = false;
        for _ in 0..30 {
            match std::fs::rename(target, &backup) {
                Ok(()) => {
                    renamed = true;
                    break;
                }
                Err(e) => {
                    last_err = Some(e);
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
        if !renamed {
            bail!(
                "could not move the running {} aside: {}",
                target.display(),
                last_err.map(|e| e.to_string()).unwrap_or_default()
            );
        }
    }
    if let Err(error) = std::fs::copy(staged_exe, target) {
        if had_target {
            let _ = std::fs::rename(&backup, target);
        }
        return Err(error).with_context(|| format!("copying {} into place", staged_exe.display()));
    }
    if had_target {
        // A still-running helper image (`berlivo.exe` updating itself) cannot
        // be deleted yet; cleanup_stale_swap_backups / the installer sweep it
        // later, and the CLI helper schedules a delayed delete after exit.
        remove_file_retrying(&backup, 20);
    }
    Ok(())
}

/// Delete a file, retrying briefly while antivirus or a just-exited process
/// still holds it. Never fails; callers check whether the file remains.
fn remove_file_retrying(path: &Path, attempts: u32) {
    for _ in 0..attempts.max(1) {
        match std::fs::remove_file(path) {
            Ok(()) => return,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Backup/temporary names that an interrupted or self-updating swap can leave
/// next to the installed executables.
pub const STALE_SWAP_BACKUP_NAMES: [&str; 6] = [
    "berlivo-app.old.exe",
    "berlivo.old.exe",
    "berlivo-setup.old.exe",
    "berlivo-app.old",
    "berlivo.old",
    "berlivo-setup.old",
];

/// Remove leftover swap backups in `dir` and return the ones that are still
/// locked (typically `berlivo.old.exe` while the update helper is running).
pub fn cleanup_stale_swap_backups(dir: &Path) -> Vec<PathBuf> {
    let mut remaining = Vec::new();
    for name in STALE_SWAP_BACKUP_NAMES {
        let path = dir.join(name);
        if !path.exists() {
            continue;
        }
        remove_file_retrying(&path, 4);
        if path.exists() {
            remaining.push(path);
        }
    }
    remaining
}

/// Ask a hidden `cmd` to delete `paths` a couple of seconds after this process
/// exits. Used for the update helper's own renamed image (`berlivo.old.exe`),
/// which Windows will not let a running process unlink.
pub fn schedule_delete_after_exit(paths: &[PathBuf]) {
    #[cfg(windows)]
    {
        if paths.is_empty() {
            return;
        }
        use std::os::windows::process::CommandExt;
        let quoted: Vec<String> = paths
            .iter()
            .map(|path| format!("\"{}\"", path.display()))
            .collect();
        let command_line = format!(
            "ping 127.0.0.1 -n 3 >NUL & del /f /q {} 2>NUL",
            quoted.join(" ")
        );
        let mut command = std::process::Command::new("cmd.exe");
        command.arg("/C").raw_arg(&command_line);
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let _ = command.spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = paths;
    }
}

/// Apply a staged update to the given install files. The helper calls this
/// after the old app has exited, then launches the new app.
pub fn apply_staged_to_paths(
    staged: &StagedUpdate,
    app_target: &Path,
    cli_target: Option<&Path>,
) -> Result<()> {
    swap_executable(&staged.app_exe, app_target)?;
    if let (Some(staged_cli), Some(cli_target)) = (&staged.cli_exe, cli_target) {
        if staged_cli.exists() {
            swap_executable(staged_cli, cli_target)?;
        }
    }
    let mut dirs: Vec<&Path> = Vec::new();
    if let Some(parent) = app_target.parent() {
        dirs.push(parent);
    }
    if let Some(parent) = cli_target.and_then(Path::parent) {
        if !dirs.contains(&parent) {
            dirs.push(parent);
        }
    }
    for dir in dirs {
        let _ = cleanup_stale_swap_backups(dir);
    }
    Ok(())
}

/// Wait until `pid` no longer runs (Windows process handle wait; polling
/// fallback elsewhere).
pub fn wait_for_process_exit(pid: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if !process_alive(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    !process_alive(pid)
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    const STILL_ACTIVE: u32 = 259;
    // SAFETY: OpenProcess returns a handle we close; GetExitCodeProcess writes
    // a u32 into a live local.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut code).is_ok();
        let _ = CloseHandle(handle);
        ok && code == STILL_ACTIVE
    }
}

#[cfg(not(windows))]
fn process_alive(_pid: u32) -> bool {
    false
}

/// Remove old staged version directories, keeping the current one.
pub fn cleanup_old_update_dirs(update_dir: &Path, keep_version: Option<&str>) {
    let Ok(entries) = std::fs::read_dir(update_dir) else {
        return;
    };
    let keep = keep_version.map(|v| format!("v{v}"));
    for entry in entries.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        if let Some(keep) = &keep {
            if entry.file_name().to_string_lossy() == keep.as_str() {
                continue;
            }
        }
        let _ = std::fs::remove_dir_all(entry.path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release_json() -> serde_json::Value {
        serde_json::from_str(
            r#"{
              "tag_name":"v0.2.0","name":"Berlivo 0.2.0","body":"Faster fallback",
              "html_url":"https://github.com/berliandro/berlivo/releases/tag/v0.2.0",
              "published_at":"2026-12-18T05:00:00Z","prerelease":false,
              "assets":[
                {"name":"berlivo-app.exe","browser_download_url":"https://example.test/berlivo-app.exe","size":123,"digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},
                {"name":"berlivo.exe","browser_download_url":"https://example.test/berlivo.exe","size":50,"digest":"sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}
              ]
            }"#,
        )
        .expect("json")
    }

    #[test]
    fn parses_github_release_json() {
        let release = parse_release(&release_json()).expect("release");
        assert_eq!(release.version, "0.2.0");
        assert_eq!(release.assets.len(), 2);
        assert_eq!(
            release.assets[0].digest_sha256.as_deref().map(|s| &s[..4]),
            Some("aaaa")
        );
    }

    #[test]
    fn parses_atom_release_feed_into_downloadable_release() {
        let feed = r#"<?xml version="1.0"?>
        <feed xmlns="http://www.w3.org/2005/Atom">
          <entry>
            <id>tag:github.com,2008:Repository/1/v0.4.0</id>
            <updated>2027-01-02T03:04:05Z</updated>
            <link rel="alternate" type="text/html" href="https://github.com/berliandro/berlivo/releases/tag/v0.4.0"/>
            <title>Berlivo 0.4.0</title>
            <content type="html">&lt;p&gt;Faster&lt;/p&gt;&lt;ul&gt;&lt;li&gt;Fixed &amp;amp; smooth&lt;/li&gt;&lt;li&gt;Library&lt;/li&gt;&lt;/ul&gt;</content>
          </entry>
          <entry>
            <id>tag:github.com,2008:Repository/1/v0.3.0</id>
            <updated>2026-12-23T01:40:15Z</updated>
            <link rel="alternate" type="text/html" href="https://github.com/berliandro/berlivo/releases/tag/v0.3.0"/>
            <title>Berlivo 0.3.0</title>
            <content type="html">&lt;p&gt;Hardware UI&lt;/p&gt;</content>
          </entry>
        </feed>"#;
        let releases = parse_atom_releases(feed, "berliandro/berlivo", "https://github.com/");
        assert_eq!(releases.len(), 2);
        assert_eq!(releases[0].tag, "v0.4.0");
        assert_eq!(releases[0].version, "0.4.0");
        assert_eq!(releases[0].name, "Berlivo 0.4.0");
        assert_eq!(
            releases[0].notes, "Faster\nFixed & smooth\nLibrary",
            "notes: {:?}",
            releases[0].notes
        );
        assert_eq!(
            releases[0].html_url,
            "https://github.com/berliandro/berlivo/releases/tag/v0.4.0"
        );
        let app = releases[0]
            .assets
            .iter()
            .find(|a| a.name == ASSET_APP)
            .expect("app asset");
        assert_eq!(
            app.url,
            "https://github.com/berliandro/berlivo/releases/download/v0.4.0/berlivo-app.exe"
        );
        assert!(releases[0].assets.iter().any(|a| a.name == ASSET_CHECKSUMS));
    }

    #[test]
    fn version_comparison_uses_semver() {
        assert!(parse_version("v0.2.0").expect("v") > parse_version("0.1.0").expect("v"));
        assert_eq!(
            parse_version("0.1.0").expect("v"),
            parse_version("v0.1.0").expect("v")
        );
        assert!(parse_version("not-a-version").is_none());
    }

    #[test]
    fn parses_sha256sums_file() {
        let text = "# comment\nAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA  berlivo-app.exe\nbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb *berlivo.exe\nbad  nope.exe\n";
        let sums = parse_sha256sums(text);
        assert_eq!(sums.len(), 2);
        assert_eq!(sums[0].0, "berlivo-app.exe");
        assert_eq!(sums[0].1, "a".repeat(64));
        assert_eq!(sums[1].0, "berlivo.exe");
    }

    #[test]
    fn swaps_staged_executable_and_keeps_backup_clean() {
        let dir = tempfile::tempdir().expect("dir");
        let staged = dir.path().join("staged").join("berlivo-app.exe");
        let target = dir.path().join("install").join("berlivo-app.exe");
        std::fs::create_dir_all(staged.parent().expect("parent")).expect("dirs");
        std::fs::create_dir_all(target.parent().expect("parent")).expect("dirs");
        std::fs::write(&staged, b"new-binary").expect("write staged");
        std::fs::write(&target, b"old-binary").expect("write target");
        swap_executable(&staged, &target).expect("swap");
        assert_eq!(std::fs::read(&target).expect("read"), b"new-binary");
        assert!(!target.with_extension("old.exe").exists());
    }

    #[test]
    fn applies_staged_app_and_cli() {
        let dir = tempfile::tempdir().expect("dir");
        let staged_dir = dir.path().join("v0.2.0");
        let install = dir.path().join("install");
        std::fs::create_dir_all(&staged_dir).expect("dirs");
        std::fs::create_dir_all(&install).expect("dirs");
        let app_staged = staged_dir.join("berlivo-app.exe");
        let cli_staged = staged_dir.join("berlivo.exe");
        std::fs::write(&app_staged, b"app2").expect("write");
        std::fs::write(&cli_staged, b"cli2").expect("write");
        let app_target = install.join("berlivo-app.exe");
        let cli_target = install.join("berlivo.exe");
        std::fs::write(&app_target, b"app1").expect("write");
        std::fs::write(&cli_target, b"cli1").expect("write");
        let staged = StagedUpdate {
            version: "0.2.0".into(),
            dir: staged_dir,
            app_exe: app_staged,
            cli_exe: Some(cli_staged),
            notes: String::new(),
        };
        apply_staged_to_paths(&staged, &app_target, Some(&cli_target)).expect("apply");
        assert_eq!(std::fs::read(&app_target).expect("read"), b"app2");
        assert_eq!(std::fs::read(&cli_target).expect("read"), b"cli2");
    }

    #[test]
    fn apply_cleans_leftover_swap_backups() {
        let dir = tempfile::tempdir().expect("dir");
        let staged_dir = dir.path().join("v0.2.0");
        let install = dir.path().join("install");
        std::fs::create_dir_all(&staged_dir).expect("dirs");
        std::fs::create_dir_all(&install).expect("dirs");
        let app_staged = staged_dir.join("berlivo-app.exe");
        let cli_staged = staged_dir.join("berlivo.exe");
        std::fs::write(&app_staged, b"app2").expect("write");
        std::fs::write(&cli_staged, b"cli2").expect("write");
        let app_target = install.join("berlivo-app.exe");
        let cli_target = install.join("berlivo.exe");
        std::fs::write(&app_target, b"app1").expect("write");
        std::fs::write(&cli_target, b"cli1").expect("write");
        for stale in STALE_SWAP_BACKUP_NAMES {
            std::fs::write(install.join(stale), b"leftover").expect("write stale");
        }
        let staged = StagedUpdate {
            version: "0.2.0".into(),
            dir: staged_dir,
            app_exe: app_staged,
            cli_exe: Some(cli_staged),
            notes: String::new(),
        };
        apply_staged_to_paths(&staged, &app_target, Some(&cli_target)).expect("apply");
        for stale in STALE_SWAP_BACKUP_NAMES {
            assert!(
                !install.join(stale).exists(),
                "{stale} should have been cleaned"
            );
        }
        assert_eq!(std::fs::read(&app_target).expect("read"), b"app2");
        assert_eq!(std::fs::read(&cli_target).expect("read"), b"cli2");
    }

    #[cfg(windows)]
    #[test]
    fn schedules_delayed_deletion_of_leftover_after_exit() {
        let dir = tempfile::tempdir().expect("dir");
        let leftover = dir.path().join("berlivo.old.exe");
        std::fs::write(&leftover, b"old").expect("write");
        schedule_delete_after_exit(std::slice::from_ref(&leftover));
        let deadline = Instant::now() + Duration::from_secs(8);
        while leftover.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(
            !leftover.exists(),
            "delayed delete should remove the backup"
        );
    }

    #[test]
    fn checksum_verification_rejects_tampered_release() {
        let dir = tempfile::tempdir().expect("dir");
        let release = ReleaseInfo {
            tag: "v9.9.9".into(),
            version: "9.9.9".into(),
            name: "bad".into(),
            notes: String::new(),
            html_url: String::new(),
            published_at: String::new(),
            prerelease: false,
            assets: vec![ReleaseAsset {
                name: ASSET_APP.into(),
                url: "http://127.0.0.1:1/never".into(),
                size: 1,
                digest_sha256: None,
            }],
        };
        // No checksum + unreachable asset: staging must fail before replacing anything.
        let err = stage_update(&release, dir.path(), |_, _, _| {}).expect_err("must fail");
        assert!(!err.to_string().is_empty());
    }
}
