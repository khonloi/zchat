//! Bounded release downloads and transactional installation, independent of GUI and processes.

use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Resource limits for one release asset.
#[derive(Clone, Copy)]
pub struct DownloadLimits {
    /// Smallest accepted artifact.
    pub min_bytes: u64,
    /// Maximum buffered artifact size.
    pub max_bytes: u64,
    /// Deadline covering headers and the complete body.
    pub timeout: Duration,
}

impl Default for DownloadLimits {
    fn default() -> Self {
        Self {
            min_bytes: 512 * 1024,
            max_bytes: 512 * 1024 * 1024,
            timeout: Duration::from_secs(240),
        }
    }
}

/// Release metadata supplied by the release discovery layer.
pub struct DownloadRequest<'a> {
    /// HTTP asset location, without session cookies.
    pub url: &'a str,
    /// A single filename, never a path.
    pub asset_name: &'a str,
    /// Optional published SHA-256 hex digest.
    pub expected_sha256: Option<&'a str>,
    /// Optional size published by the release API.
    pub expected_size: Option<u64>,
    /// Resource bounds for this transfer.
    pub limits: DownloadLimits,
}

/// Portable install target for the running executable `exe`.
///
/// Inside an AppImage, `exe` lives in the read-only mount `$APPDIR`, and the
/// file to replace is `$APPIMAGE`. The runtime sets both together, so `$APPIMAGE`
/// is trusted only while `exe` is inside `$APPDIR`; variables inherited from
/// another AppImage fail that check and `exe` is returned unchanged.
pub fn portable_install_path(
    exe: PathBuf,
    appimage: Option<std::ffi::OsString>,
    appdir: Option<std::ffi::OsString>,
) -> PathBuf {
    match (appimage, appdir) {
        (Some(image), Some(dir))
            if Path::new(&image).is_absolute()
                && Path::new(&dir).is_absolute()
                && Path::new(&dir).parent().is_some()
                && exe.starts_with(&dir) =>
        {
            PathBuf::from(image)
        }
        _ => exe,
    }
}

/// Explicit destination selected by the platform adapter, not remote metadata.
pub enum InstallTarget {
    /// Replace a portable executable and preserve its permissions.
    Portable(PathBuf),
    /// Save an installer for the platform launcher.
    Installer(PathBuf),
}

/// Reject absolute paths, traversal and cross-platform path separators.
///
/// # Errors
/// Returns an error unless the input is a single ordinary filename.
pub fn validate_asset_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['/', '\\', ':', '\0'])
        || name.chars().any(char::is_control)
    {
        return Err("Tên gói cập nhật không hợp lệ".into());
    }
    Ok(())
}

fn normalize_required_sha256(expected_sha256: Option<&str>) -> Result<&str, String> {
    let expected = expected_sha256
        .ok_or_else(|| "Thiếu mã kiểm tra toàn vẹn SHA-256 cho gói cập nhật".to_string())?;
    let trimmed = expected.trim();
    let clean_expected = trimmed.strip_prefix("sha256:").unwrap_or(trimmed);
    if clean_expected.len() != 64 || !clean_expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Mã SHA-256 của gói cập nhật không hợp lệ".into());
    }
    Ok(clean_expected)
}

fn verify_asset_magic(asset_name: &str, bytes: &[u8]) -> Result<(), String> {
    let name = asset_name.to_ascii_lowercase();
    if name.ends_with(".exe") && !bytes.starts_with(b"MZ") {
        return Err("File cập nhật không có chữ ký PE hợp lệ".into());
    }
    if name.ends_with(".appimage") && !bytes.starts_with(b"\x7fELF") {
        return Err("File cập nhật không có chữ ký ELF hợp lệ".into());
    }
    if (name.ends_with(".tar.gz") || name.ends_with(".tgz")) && !bytes.starts_with(&[0x1f, 0x8b]) {
        return Err("File cập nhật .tar.gz không có chữ ký GZIP hợp lệ".into());
    }
    if name.ends_with(".deb") && !bytes.starts_with(b"!<arch>\n") {
        return Err("File cập nhật .deb không có chữ ký Debian archive hợp lệ".into());
    }
    if name.ends_with(".rpm") && !bytes.starts_with(&[0xed, 0xab, 0xee, 0xdb]) {
        return Err("File cập nhật .rpm không có chữ ký RPM hợp lệ".into());
    }
    if name.ends_with(".zip") && !bytes.starts_with(b"PK\x03\x04") {
        return Err("File cập nhật .zip không có chữ ký PKZIP hợp lệ".into());
    }
    Ok(())
}

/// Verify that an update/release URL uses HTTPS on an official GitHub release host.
pub fn is_trusted_release_url(raw: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(raw.trim()) else {
        return false;
    };
    if u.scheme() != "https" {
        return false;
    }
    let host = u
        .host_str()
        .unwrap_or("")
        .trim_end_matches('.')
        .to_ascii_lowercase();
    matches!(
        host.as_str(),
        "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "github-releases.githubusercontent.com"
    )
}

fn is_allowed_download_url(raw: &str) -> bool {
    if is_trusted_release_url(raw) {
        return true;
    }
    let Ok(u) = reqwest::Url::parse(raw.trim()) else {
        return false;
    };
    u.scheme() == "http" && matches!(u.host_str(), Some("127.0.0.1" | "localhost"))
}

/// Optional pinned release manifest signing key (Ed25519 hex); `None` until provisioned in CI.
pub const RELEASE_SIGNING_PUBKEY_HEX: Option<&str> = None;

/// Verify asset filename safety, required SHA-256 digest, and platform binary/archive magic bytes.
///
/// # Errors
/// Returns an error if the asset name is unsafe, the SHA-256 digest is missing, malformed, or
/// mismatches, or the binary/archive magic header does not match its file extension.
pub fn verify_asset_integrity(
    asset_name: &str,
    bytes: &[u8],
    expected_sha256: Option<&str>,
) -> Result<(), String> {
    validate_asset_name(asset_name)?;
    let clean_expected = normalize_required_sha256(expected_sha256)?;
    let actual = format!("{:x}", Sha256::digest(bytes));
    if !actual.eq_ignore_ascii_case(clean_expected) {
        return Err("Mã kiểm tra toàn vẹn SHA-256 không khớp".into());
    }
    verify_asset_magic(asset_name, bytes)
}

/// Download and validate an asset before any installation destination is touched.
/// The caller supplies a dedicated, cookie-free client and a progress callback.
///
/// # Errors
/// Rejects malformed metadata, HTTP failures, incomplete bodies, resource limits,
/// unsupported executable signatures, and missing or mismatched checksums.
pub async fn download_release(
    client: &reqwest::Client,
    request: &DownloadRequest<'_>,
    mut progress: impl FnMut(u64, u64),
) -> Result<Vec<u8>, String> {
    if !is_allowed_download_url(request.url) {
        return Err("Từ chối tải bản cập nhật từ máy chủ không tin cậy".into());
    }
    validate_asset_name(request.asset_name)?;
    let limits = request.limits;
    if limits.min_bytes > limits.max_bytes || limits.max_bytes > usize::MAX as u64 {
        return Err("Giới hạn dung lượng cập nhật không hợp lệ".into());
    }
    let clean_expected = normalize_required_sha256(request.expected_sha256)?;
    if request
        .expected_size
        .is_some_and(|size| size > limits.max_bytes)
    {
        return Err("Gói cập nhật vượt giới hạn dung lượng".into());
    }
    let transfer = async {
        let mut response = client
            .get(request.url)
            .timeout(limits.timeout)
            .send()
            .await
            .map_err(|e| format!("Tải gói cập nhật thất bại: {e}"))?
            .error_for_status()
            .map_err(|e| format!("Máy chủ cập nhật trả về lỗi: {e}"))?;
        let length = response.content_length();
        if length.is_some_and(|size| size > limits.max_bytes) {
            return Err("Gói cập nhật vượt giới hạn dung lượng".into());
        }
        if let (Some(expected), Some(actual)) = (request.expected_size, length) {
            if expected != actual {
                return Err("Dung lượng gói cập nhật không khớp metadata".into());
            }
        }
        let total = request.expected_size.or(length).unwrap_or(0);
        let mut bytes = Vec::new();
        let mut hasher = Sha256::new();
        let mut last_progress = std::time::Instant::now();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| format!("Ngắt kết nối khi đang tải cập nhật: {e}"))?
        {
            if (chunk.len() as u64) > limits.max_bytes.saturating_sub(bytes.len() as u64) {
                return Err("Gói cập nhật vượt giới hạn dung lượng".into());
            }
            hasher.update(&chunk);
            bytes.extend_from_slice(&chunk);
            if last_progress.elapsed() >= Duration::from_millis(80) {
                progress(bytes.len() as u64, total);
                last_progress = std::time::Instant::now();
            }
        }
        let actual = bytes.len() as u64;
        if actual < limits.min_bytes {
            return Err("Gói cập nhật tải về quá nhỏ".into());
        }
        if length.is_some_and(|size| size != actual)
            || request.expected_size.is_some_and(|size| size != actual)
        {
            return Err("Gói cập nhật tải về chưa hoàn tất".into());
        }
        let actual_hash = format!("{:x}", hasher.finalize());
        if !actual_hash.eq_ignore_ascii_case(clean_expected) {
            return Err("Mã kiểm tra toàn vẹn SHA-256 không khớp".into());
        }
        verify_asset_magic(request.asset_name, &bytes)?;
        progress(actual, total.max(actual));
        Ok(bytes)
    };
    tokio::time::timeout(limits.timeout, transfer)
        .await
        .map_err(|_| "Tải gói cập nhật quá thời gian cho phép".to_string())?
}

static NEXT_STAGE: AtomicU64 = AtomicU64::new(0);

fn staging_file(destination: &Path) -> Result<(PathBuf, File), String> {
    let parent = destination
        .parent()
        .ok_or("Đường dẫn cập nhật thiếu thư mục")?;
    for _ in 0..100 {
        let id = NEXT_STAGE.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".ctdo-update-{}-{id}", std::process::id()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("Tạo file cập nhật tạm thất bại: {error}")),
        }
    }
    Err("Không tạo được file cập nhật tạm riêng biệt".into())
}

fn remove_staging(path: &Path) {
    // Cleanup must not hide the primary download/install failure.
    let _ = fs::remove_file(path);
}

/// Portable installation staged without replacing or launching the running executable.
/// Dropping an uncommitted transaction preserves the original executable.
pub struct DeferredPortableInstall {
    prepared: PreparedInstall,
}

impl DeferredPortableInstall {
    /// Replace the executable and launch only after the caller has joined its worker.
    ///
    /// # Errors
    /// Returns replacement, launch or explicit rollback errors.
    pub fn launch_and_finish(
        self,
        launch: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        self.prepared.finish(launch)
    }

    /// Discard the staged update and preserve the original executable.
    ///
    /// # Errors
    /// Returns a rollback error if replacement happened before cancellation.
    pub fn abort(mut self) -> Result<(), String> {
        self.prepared.rollback()
    }
}

/// Stage validated portable bytes without replacing or launching any executable.
///
/// # Errors
/// Returns filesystem errors while preparing private sibling files.
pub fn stage_portable_release(
    bytes: &[u8],
    destination: &Path,
) -> Result<DeferredPortableInstall, String> {
    Ok(DeferredPortableInstall {
        prepared: prepare_install(bytes, destination, true)?,
    })
}

struct PreparedInstall {
    destination: PathBuf,
    stage: PathBuf,
    backup: Option<PathBuf>,
    installed: bool,
    committed: bool,
}

impl PreparedInstall {
    fn finish(mut self, launch: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
        fs::rename(&self.stage, &self.destination)
            .map_err(|error| format!("Thay thế gói cập nhật thất bại: {error}"))?;
        self.installed = true;
        if let Err(error) = launch(&self.destination) {
            self.rollback().map_err(|rollback| {
                format!("Khởi chạy thất bại: {error}; hoàn tác thất bại: {rollback}")
            })?;
            return Err(format!("Khởi chạy thất bại, đã hoàn tác cập nhật: {error}"));
        }
        self.committed = true;
        Ok(())
    }

    fn rollback(&mut self) -> Result<(), String> {
        if self.installed && !self.committed {
            match &self.backup {
                Some(backup) => fs::rename(backup, &self.destination),
                None => fs::remove_file(&self.destination),
            }
            .map_err(|error| format!("Khôi phục gói cập nhật cũ thất bại: {error}"))?;
            self.installed = false;
        }
        Ok(())
    }
}

impl Drop for PreparedInstall {
    fn drop(&mut self) {
        // A retained backup is the recovery source if rollback itself fails.
        if self.rollback().is_err() {
            return;
        }
        remove_staging(&self.stage);
        if let Some(backup) = &self.backup {
            remove_staging(backup);
        }
    }
}

fn prepare_install(
    bytes: &[u8],
    destination: &Path,
    portable: bool,
) -> Result<PreparedInstall, String> {
    let metadata = match fs::symlink_metadata(destination) {
        Ok(metadata) if metadata.file_type().is_file() => Some(metadata),
        Ok(_) => return Err("Đích cập nhật không phải file thông thường".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && !portable => None,
        Err(error) => return Err(format!("Đọc đích cập nhật thất bại: {error}")),
    };
    let (stage, mut file) = staging_file(destination)?;
    let prepared = (|| {
        file.write_all(bytes)?;
        if portable {
            if let Some(metadata) = &metadata {
                file.set_permissions(metadata.permissions())?;
            }
        }
        file.sync_all()
    })();
    drop(file);
    if let Err(error) = prepared {
        remove_staging(&stage);
        return Err(format!("Ghi file cập nhật thất bại: {error}"));
    }
    let backup = if metadata.is_some() {
        let (path, file) = match staging_file(destination) {
            Ok(value) => value,
            Err(error) => {
                remove_staging(&stage);
                return Err(error);
            }
        };
        drop(file);
        // A private sibling copy keeps the original destination present until atomic replacement.
        if let Err(error) = fs::copy(destination, &path) {
            remove_staging(&stage);
            remove_staging(&path);
            return Err(format!("Sao lưu bản cập nhật cũ thất bại: {error}"));
        }
        Some(path)
    } else {
        None
    };
    Ok(PreparedInstall {
        destination: destination.to_path_buf(),
        stage,
        backup,
        installed: false,
        committed: false,
    })
}

/// Atomically install already-validated bytes and invoke the injected launcher.
/// Existing bytes are restored if replacement or launch fails. A rollback failure
/// is returned explicitly and the backup is retained for recovery.
///
/// # Errors
/// Returns filesystem or launcher errors; never falls back to another destination.
pub fn install_release(
    bytes: &[u8],
    target: &InstallTarget,
    launch: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let (destination, portable) = match target {
        InstallTarget::Portable(path) => (path, true),
        InstallTarget::Installer(path) => (path, false),
    };
    prepare_install(bytes, destination, portable)?.finish(launch)
}

/// Stage and atomically replace a Windows portable executable (moving the running `.exe`
/// to a private sibling backup before renaming the staged file into place).
pub fn install_windows_portable_release(
    bytes: &[u8],
    destination: &Path,
    launch: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let meta = fs::symlink_metadata(destination)
        .map_err(|e| format!("Đọc đích cập nhật thất bại: {e}"))?;
    if !meta.file_type().is_file() {
        return Err("Đích cập nhật không phải file thông thường".into());
    }
    let (stage, mut stage_file) = staging_file(destination)?;
    let write_res = (|| {
        stage_file.write_all(bytes)?;
        stage_file.sync_all()
    })();
    drop(stage_file);
    if let Err(e) = write_res {
        remove_staging(&stage);
        return Err(format!("Ghi file cập nhật thất bại: {e}"));
    }
    let (old_backup, backup_file) = match staging_file(destination) {
        Ok(v) => v,
        Err(e) => {
            remove_staging(&stage);
            return Err(e);
        }
    };
    drop(backup_file);
    let _ = fs::remove_file(&old_backup);
    if let Err(e) = fs::rename(destination, &old_backup) {
        remove_staging(&stage);
        return Err(format!("Không thể di chuyển bản thực thi hiện tại: {e}"));
    }
    if let Err(e) = fs::rename(&stage, destination) {
        let _ = fs::rename(&old_backup, destination);
        remove_staging(&stage);
        return Err(format!("Thay thế bản cập nhật thất bại: {e}"));
    }
    if let Err(e) = launch(destination) {
        let _ = fs::remove_file(destination);
        let _ = fs::rename(&old_backup, destination);
        return Err(format!("Khởi chạy bản mới thất bại, đã hoàn tác: {e}"));
    }
    Ok(())
}

/// Metadata parsed from GitHub Releases REST API (`/repos/{owner}/{repo}/releases/latest`)
/// or the static `latest.json` release manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitHubReleaseMetadata {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_title: String,
    pub release_notes: String,
    pub html_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: u64,
    pub expected_sha256: Option<String>,
    pub published_at: String,
    pub sha256sums_url: Option<String>,
}

/// Compare semantic versions (`"v0.0.4"` > `"0.0.3"`).
pub fn is_newer_semver(remote: &str, current: &str) -> bool {
    let parse = |s: &str| -> (u64, u64, u64, bool) {
        let trimmed = s.trim().trim_start_matches(['v', 'V']);
        let (core, rest) = trimmed
            .split_once(['-', '+'])
            .map_or((trimmed, ""), |(c, r)| (c, r));
        let is_stable = !trimmed.contains('-') || rest.is_empty();
        let mut parts = core.split('.').filter_map(|p| p.trim().parse::<u64>().ok());
        (
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            is_stable,
        )
    };
    parse(remote) > parse(current)
}

/// Score a release asset filename for a target `(os, arch)` pair.
/// Returns `<= 0` when the asset is incompatible with the platform.
pub fn select_platform_asset_score(name: &str, target_os: &str, target_arch: &str) -> i32 {
    let n_low = name.to_ascii_lowercase();
    if n_low.is_empty()
        || n_low.ends_with(".txt")
        || n_low.ends_with(".json")
        || n_low.ends_with(".sig")
        || n_low.ends_with(".asc")
        || n_low.ends_with(".sha256")
    {
        return -1;
    }
    let has_arm64 = n_low.contains("arm64") || n_low.contains("aarch64");
    let has_x64 = n_low.contains("x86_64") || n_low.contains("amd64") || n_low.contains("intel");
    let arch_bonus = match target_arch {
        "aarch64" | "arm64" => {
            if has_arm64 {
                10
            } else if has_x64 {
                -40
            } else {
                0
            }
        }
        "x86_64" | "amd64" => {
            if has_x64 {
                10
            } else if has_arm64 {
                -60
            } else {
                0
            }
        }
        _ => 0,
    };

    match target_os {
        "windows" => {
            if n_low.contains("macos") || n_low.contains("darwin") || n_low.contains("linux") {
                return 0;
            }
            let base = if n_low.ends_with(".exe") && n_low.contains("portable") {
                100
            } else if n_low.ends_with(".exe")
                && (n_low.contains("setup") || n_low.contains("installer"))
            {
                80
            } else if n_low.ends_with(".exe") {
                70
            } else if n_low.ends_with(".msi") {
                65
            } else if n_low.ends_with(".zip") && n_low.contains("windows") {
                60
            } else {
                return 0;
            };
            (base + arch_bonus).max(0)
        }
        "macos" => {
            if n_low.contains("windows") || n_low.contains("linux") {
                return 0;
            }
            let is_dmg = n_low.ends_with(".dmg");
            let is_mac_tar = (n_low.ends_with(".tar.gz") || n_low.ends_with(".tgz"))
                && (n_low.contains("macos") || n_low.contains("darwin") || n_low.contains("apple"));
            if !is_dmg && !is_mac_tar {
                return 0;
            }
            let fmt_offset = if is_dmg { 0 } else { -15 };
            let base = if ((target_arch == "aarch64" || target_arch == "arm64") && has_arm64)
                || ((target_arch == "x86_64" || target_arch == "amd64") && has_x64)
            {
                110
            } else if !has_arm64 && !has_x64 {
                100
            } else {
                50
            };
            (base + fmt_offset).max(1)
        }
        _ => {
            if n_low.contains("macos")
                || n_low.contains("darwin")
                || n_low.contains("apple")
                || n_low.contains("windows")
                || n_low.contains("win64")
                || n_low.contains("win32")
            {
                return 0;
            }
            let base = if n_low.ends_with(".appimage") {
                90
            } else if n_low.ends_with(".deb") && !n_low.contains("legacy") {
                80
            } else if (n_low.ends_with(".tar.gz") || n_low.ends_with(".tgz"))
                && !n_low.contains("legacy")
            {
                70
            } else if n_low.ends_with(".rpm") {
                60
            } else if n_low.ends_with(".deb") || n_low.ends_with(".tar.gz") {
                45
            } else {
                return 0;
            };
            (base + arch_bonus).max(0)
        }
    }
}

/// Extract a 64-character lowercase SHA-256 hex digest from `SHA256SUMS.txt` content for `asset_name`.
pub fn parse_sha256sums_for_asset(sha256sums_text: &str, asset_name: &str) -> Option<String> {
    for raw_line in sha256sums_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Support BSD-style `SHA256 (filename) = <hash>`
        if let Some(rest) = line
            .strip_prefix("SHA256 (")
            .or_else(|| line.strip_prefix("sha256 ("))
        {
            if let Some((fname, hash_part)) = rest.split_once(") =") {
                let clean_fname = fname
                    .trim()
                    .trim_start_matches('*')
                    .trim_start_matches("./");
                let base_fname = clean_fname
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(clean_fname);
                let hash = hash_part
                    .trim()
                    .strip_prefix("sha256:")
                    .unwrap_or(hash_part.trim());
                if (clean_fname == asset_name || base_fname == asset_name)
                    && hash.len() == 64
                    && hash.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return Some(hash.to_ascii_lowercase());
                }
            }
        }
        let mut parts = line.split_whitespace();
        let Some(raw_hash) = parts.next() else {
            continue;
        };
        let Some(fname) = parts.next() else { continue };
        let hash = raw_hash.strip_prefix("sha256:").unwrap_or(raw_hash);
        let clean_fname = fname
            .trim_matches(['`', '"', '\''])
            .trim_start_matches('*')
            .trim_start_matches("./");
        let base_fname = clean_fname
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(clean_fname);
        if (clean_fname == asset_name || base_fname == asset_name)
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Parse either a GitHub Releases API JSON object (`/releases/latest`) or a `latest.json`
/// manifest object into [`GitHubReleaseMetadata`].
pub fn parse_github_release_value(
    rel: &serde_json::Value,
    current_ver: &str,
    repo_slug: &str,
    target_os: &str,
    target_arch: &str,
) -> GitHubReleaseMetadata {
    let raw_tag = rel
        .get("tag_name")
        .or_else(|| rel.get("version"))
        .and_then(|v| v.as_str())
        .unwrap_or(current_ver);
    let latest_ver = raw_tag.trim().trim_start_matches(['v', 'V']).to_string();
    let has_update = is_newer_semver(&latest_ver, current_ver);

    let release_title = rel
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("ctdozlite v{latest_ver}"));

    let release_notes = rel
        .get("body")
        .or_else(|| rel.get("notes"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    let fallback_html = format!("https://github.com/{repo_slug}/releases/tag/v{latest_ver}");
    let html_url = rel
        .get("html_url")
        .or_else(|| rel.get("release_url"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty() && is_trusted_release_url(s))
        .map(str::to_string)
        .unwrap_or(fallback_html);

    let published_at = rel
        .get("published_at")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .split('T')
        .next()
        .unwrap_or("")
        .to_string();

    let mut best_url: Option<String> = None;
    let mut best_name: Option<String> = None;
    let mut best_size: u64 = 0;
    let mut best_sha256: Option<String> = None;
    let mut best_score: i32 = 0;
    let mut sha256sums_url: Option<String> = None;

    if let Some(assets) = rel.get("assets").and_then(|v| v.as_array()) {
        for a in assets {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let dl = a
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let sz = a.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
            if name.eq_ignore_ascii_case("SHA256SUMS.txt") && is_trusted_release_url(dl) {
                sha256sums_url = Some(dl.to_string());
                continue;
            }
            if name.is_empty() || !is_trusted_release_url(dl) {
                continue;
            }
            let score = select_platform_asset_score(name, target_os, target_arch);
            if score > best_score {
                best_score = score;
                best_url = Some(dl.to_string());
                best_name = Some(name.to_string());
                best_size = sz;
                // Extract SHA-256 from `latest.json` (`sha256`) or GitHub API asset (`digest: "sha256:..."`)
                best_sha256 = a
                    .get("sha256")
                    .and_then(|v| v.as_str())
                    .or_else(|| {
                        a.get("digest")
                            .and_then(|v| v.as_str())
                            .and_then(|d| d.strip_prefix("sha256:"))
                    })
                    .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
                    .map(|h| h.to_ascii_lowercase());
            }
        }
    }

    // Legacy single-asset `latest.json` fallback when `assets` array is absent
    if best_url.is_none() && rel.get("assets").is_none() {
        let fallback_name = match target_os {
            "windows" => format!("ctdozlite-{latest_ver}-portable-windows-x86_64.exe"),
            "macos" => match target_arch {
                "aarch64" => format!("ctdozlite-{latest_ver}-macos-arm64.dmg"),
                "x86_64" => format!("ctdozlite-{latest_ver}-macos-x86_64.dmg"),
                _ => format!("ctdozlite-{latest_ver}-macos.dmg"),
            },
            _ => format!("ctdozlite-{latest_ver}-x86_64.AppImage"),
        };
        best_url = Some(format!(
            "https://github.com/{repo_slug}/releases/download/v{latest_ver}/{fallback_name}"
        ));
        best_name = Some(fallback_name);
        best_sha256 = rel
            .get("sha256")
            .and_then(|v| v.as_str())
            .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(|h| h.to_ascii_lowercase());
    }

    if best_sha256.is_none() {
        if let Some(ref name) = best_name {
            best_sha256 = parse_sha256sums_for_asset(&release_notes, name);
        }
    }

    GitHubReleaseMetadata {
        current_version: current_ver.to_string(),
        latest_version: latest_ver,
        has_update,
        release_title,
        release_notes,
        html_url,
        download_url: best_url,
        asset_name: best_name,
        asset_size: best_size,
        expected_sha256: best_sha256,
        published_at,
        sha256sums_url,
    }
}

/// Dispatch a non-blocking native OS desktop notification announcing a new GitHub release.
pub fn notify_os_new_update(latest_version: &str, current_version: &str, release_title: &str) {
    let title = format!("ctdozlite — Có bản cập nhật mới v{latest_version}");
    let body = if release_title.trim().is_empty() {
        format!("Phiên bản mới v{latest_version} đã sẵn sàng trên GitHub (hiện tại: v{current_version}). Mở ứng dụng để cập nhật tự động.")
    } else {
        format!("{release_title} đã sẵn sàng trên GitHub (hiện tại: v{current_version}). Mở ứng dụng để cập nhật ngay!")
    };
    crate::os_notify::notify_update(&title, &body);
}

#[derive(Debug, Clone)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_title: String,
    pub release_notes: String,
    pub html_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: u64,
    pub expected_sha256: Option<String>,
    pub published_at: String,
}

const GITHUB_REPO: &str = "ctdoteam1110/ctdozlite";

/// Query GitHub Releases API (`/repos/ctdoteam1110/ctdozlite/releases/latest`) for updates.
pub async fn fetch_github_latest_release() -> Result<UpdateCheckResult, String> {
    let current_ver = env!("CARGO_PKG_VERSION").to_string();
    let client = reqwest::Client::builder()
        .user_agent(format!("ctdozlite/{current_ver}"))
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("Khởi tạo HTTP client thất bại: {e}"))?;

    let latest_url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let mut rel_json: Option<serde_json::Value> = None;

    if let Ok(resp) = client
        .get(&latest_url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(v) = resp.json::<serde_json::Value>().await {
                rel_json = Some(v);
            }
        }
    }

    if rel_json.is_none() {
        let list_url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases?per_page=5");
        if let Ok(resp) = client
            .get(&list_url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(arr) = resp.json::<serde_json::Value>().await {
                    if let Some(first) = arr
                        .as_array()
                        .and_then(|a| {
                            a.iter()
                                .find(|r| {
                                    !r.get("draft").and_then(|v| v.as_bool()).unwrap_or(false)
                                })
                                .or_else(|| a.first())
                        })
                        .cloned()
                    {
                        rel_json = Some(first);
                    }
                }
            }
        }
    }

    if rel_json.is_none() {
        let cdn_manifest_url =
            format!("https://github.com/{GITHUB_REPO}/releases/latest/download/latest.json");
        if let Ok(resp) = client.get(&cdn_manifest_url).send().await {
            if resp.status().is_success() {
                if let Ok(manifest) = resp.json::<serde_json::Value>().await {
                    rel_json = Some(manifest);
                }
            }
        }
    }

    let Some(rel) = rel_json else {
        return Err("Không truy cập được máy chủ GitHub Releases API".into());
    };

    let mut meta = parse_github_release_value(
        &rel,
        &current_ver,
        GITHUB_REPO,
        std::env::consts::OS,
        std::env::consts::ARCH,
    );

    if meta.expected_sha256.is_none() {
        if let (Some(ref s_url), Some(ref b_name)) = (&meta.sha256sums_url, &meta.asset_name) {
            if let Ok(resp) = client.get(s_url).send().await {
                if let Ok(txt) = resp.text().await {
                    meta.expected_sha256 = parse_sha256sums_for_asset(&txt, b_name);
                }
            }
        }
    }

    Ok(UpdateCheckResult {
        current_version: meta.current_version,
        latest_version: meta.latest_version,
        has_update: meta.has_update,
        release_title: meta.release_title,
        release_notes: meta.release_notes,
        html_url: meta.html_url,
        download_url: meta.download_url,
        asset_name: meta.asset_name,
        asset_size: meta.asset_size,
        expected_sha256: meta.expected_sha256,
        published_at: meta.published_at,
    })
}

/// Alias used by non-GUI callers checking for updates.
pub async fn check_github_release_cli() -> Result<UpdateCheckResult, String> {
    fetch_github_latest_release().await
}
