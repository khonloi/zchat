//! Blocking OS integration helpers (file pickers, clipboard I/O, shell launchers, font reads).
//!
//! Invoked exclusively from startup initialization or the background worker thread,
//! never from egui frame/event rendering functions.

use eframe::egui;
use std::path::{Path, PathBuf};

const ALLOWED_LOCAL_MEDIA_EXTS: &[&str] = &[
    "mp4", "mov", "mkv", "webm", "avi", "m4a", "mp3", "aac", "ogg", "wav", "opus", "jpg", "jpeg",
    "png", "gif", "webp", "pdf",
];

/// Outcome of a native OS folder picker dialog.
pub(super) enum FolderPick {
    Picked(PathBuf),
    Cancelled,
    LaunchFailed(String),
}

/// Log an unexpected eframe `on_exit` shutdown event without blocking UI code directly.
pub(super) fn log_unexpected_exit() {
    crate::logger::log_error(
        "gui::on_exit",
        "UNEXPECTED_EXIT: eframe on_exit called while allow_quit=false",
    );
}

/// Remove leftover `.old` / `.exe.old` executables from a previous in-place self-update.
pub(super) fn cleanup_old_updater_artifacts() {
    if let Ok(exe_path) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe_path.with_extension("exe.old"));
        let _ = std::fs::remove_file(exe_path.with_extension("old"));
    }
}

/// Read custom `theme.json` override document if present.
pub(super) fn read_theme_json() -> Option<String> {
    std::fs::read_to_string("theme.json").ok()
}

/// Read startup `app_settings.json` text if present.
pub(super) fn read_app_settings_file() -> Option<String> {
    std::fs::read_to_string("app_settings.json").ok()
}

/// Load `app_lock.json` configuration from disk during startup initialization.
pub(super) fn load_startup_app_lock() -> anyhow::Result<Option<crate::app_lock::AppLockConfig>> {
    crate::app_lock::AppLockConfig::load_default()
}

/// Write raw JSON/bytes to a local file path (used by worker theme export).
pub(super) fn write_text_file(path: &Path, text: &str) -> std::io::Result<()> {
    std::fs::write(path, text)
}

/// Read the first existing font file from `candidates`.
pub(super) fn read_first_font(candidates: &[&str]) -> Option<Vec<u8>> {
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            return Some(bytes);
        }
    }
    None
}

fn shell_open_target(
    target: &str,
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))] monitor_exit: bool,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }
        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let mut file: Vec<u16> = target.encode_utf16().collect();
        file.push(0);
        // SAFETY: Both `op` and `file` are NUL-terminated UTF-16 buffers valid for the call.
        let rc = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                5,
            )
        };
        if rc > 32 {
            return Ok(());
        }
        Err("Không mở được liên kết (hệ thống chặn mở URL)".into())
    }
    #[cfg(target_os = "macos")]
    {
        match std::process::Command::new("open").arg(target).spawn() {
            Ok(_) => Ok(()),
            Err(e) => Err(format!("Không mở được liên kết ({e})")),
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        match std::process::Command::new("xdg-open").arg(target).spawn() {
            Ok(mut child) => {
                if monitor_exit {
                    std::thread::spawn(move || {
                        if let Ok(status) = child.wait() {
                            if !status.success() {
                                eprintln!("xdg-open exit {status}");
                            }
                        }
                    });
                }
                Ok(())
            }
            Err(e) => Err(format!("Không mở được liên kết ({e})")),
        }
    }
}

/// Open a remote HTTP/HTTPS URL in the user's default system browser.
pub(super) fn open_external_url(url: &str) -> Result<(), String> {
    let safe_url = crate::endpoints::validate_external_http_url(url)?;
    shell_open_target(&safe_url, true)
}

/// Open an app-owned cached media file with a validated non-executable extension.
pub(crate) fn open_local_media_file(path: &Path) -> Result<(), String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if !ALLOWED_LOCAL_MEDIA_EXTS.contains(&ext.as_str()) {
        return Err("Định dạng tập tin media không được hỗ trợ để mở trực tiếp".into());
    }
    let canon = std::fs::canonicalize(path)
        .map_err(|_| "Không tìm thấy tập tin media cục bộ".to_string())?;
    let allowed_roots = [
        crate::storage_manager::media_root(),
        crate::storage_manager::storage_root(),
    ];
    let in_allowed_root = allowed_roots.iter().any(|root| {
        std::fs::canonicalize(root)
            .map(|r| canon.starts_with(r))
            .unwrap_or(false)
    });
    if !in_allowed_root {
        return Err("Từ chối mở tập tin ngoài thư mục lưu trữ của ứng dụng".into());
    }
    let target = canon
        .to_str()
        .ok_or_else(|| "Đường dẫn tập tin không hợp lệ".to_string())?;
    shell_open_target(target, false)
}

/// Reveal `path` in Explorer / Finder / desktop file manager.
pub(super) fn reveal_in_file_manager(path: &str) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .args(["-R", path])
            .spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer")
            .arg(format!("/select,{path}"))
            .spawn();
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let uri = file_uri(path);
        let shown = std::process::Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.freedesktop.FileManager1",
                "--object-path",
                "/org/freedesktop/FileManager1",
                "--method",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("['{uri}']"),
                "",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !shown {
            let parent = Path::new(path)
                .parent()
                .map(|p| p.as_os_str().to_owned())
                .unwrap_or_else(|| ".".into());
            let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
        }
    }
}

#[cfg_attr(any(target_os = "windows", target_os = "macos"), allow(dead_code))]
fn file_uri(path: &str) -> String {
    let mut out = String::from("file://");
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Launch a second ctdozlite GUI profile process detached.
pub(super) fn spawn_multi_profile_window(profile: &str, proxy: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Không tìm thấy executable: {e}"))?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--gui").arg("--profile").arg(profile);
    if !proxy.trim().is_empty() {
        cmd.arg("--proxy").arg(proxy.trim());
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Không mở được cửa sổ mới: {e}"))
}

/// Native OS folder-picker dialog for settings & history import.
pub(super) fn pick_native_folder_dialog(title: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let ps = "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
             $d.Description = $env:CTDOZLITE_DIALOG_TITLE; $d.ShowNewFolderButton = $true; \
             if ($d.ShowDialog() -eq 'OK') { $d.SelectedPath }";
        if let Ok(out) = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", ps])
            .env("CTDOZLITE_DIALOG_TITLE", title)
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(PathBuf::from(s));
                }
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let script =
            "on run argv\nreturn POSIX path of (choose folder with prompt (item 1 of argv))\nend run";
        if let Ok(out) = std::process::Command::new("osascript")
            .args(["-e", script, "--", title])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(PathBuf::from(s));
                }
            }
        }
        None
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Ok(out) = std::process::Command::new("zenity")
            .args(["--file-selection", "--directory", "--title", title])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(PathBuf::from(s));
                }
            }
        }
        if let Ok(out) = std::process::Command::new("kdialog")
            .args(["--getexistingdirectory", "."])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(PathBuf::from(s));
                }
            }
        }
        None
    }
}

/// Native folder picker distinguishing user cancel from missing dialog binary.
pub(super) fn pick_native_folder_dialog_result(title: &str) -> FolderPick {
    match pick_native_folder_dialog(title) {
        Some(p) => FolderPick::Picked(p),
        None => {
            #[cfg(target_os = "windows")]
            let missing = std::process::Command::new("powershell")
                .args(["-NoProfile", "-Command", "exit 0"])
                .output()
                .is_err();
            #[cfg(target_os = "macos")]
            let missing = std::process::Command::new("osascript")
                .args(["-e", "return 1"])
                .output()
                .is_err();
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            let missing = std::process::Command::new("zenity")
                .arg("--version")
                .output()
                .is_err()
                && std::process::Command::new("kdialog")
                    .arg("--version")
                    .output()
                    .is_err();
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            let hint = "Không mở được hộp chọn thư mục (thiếu zenity/kdialog) — hãy cài một trong hai rồi thử lại";
            #[cfg(target_os = "macos")]
            let hint = "Không mở được hộp chọn thư mục (osascript lỗi)";
            #[cfg(target_os = "windows")]
            let hint = "Không mở được hộp chọn thư mục (thiếu PowerShell)";
            if missing {
                return FolderPick::LaunchFailed(hint.into());
            }
            FolderPick::Cancelled
        }
    }
}

/// Open native file/folder picker for composer attachments.
pub(super) fn pick_attachments(mode: super::attachments::PickMode) -> Option<Vec<PathBuf>> {
    let picked = match mode {
        super::attachments::PickMode::Images => pick_native_files(true, true),
        super::attachments::PickMode::Files => pick_native_files(false, true),
        super::attachments::PickMode::Folder => {
            let dir = pick_native_folder()?;
            return Some(list_folder_files(&dir).unwrap_or_else(|e| {
                crate::logger::log_error("gui::pick_folder", &format!("{}: {e}", dir.display()));
                Vec::new()
            }));
        }
    };
    (!picked.is_empty()).then_some(picked)
}

/// List non-empty regular files in `dir` excluding OS hidden/dot files.
pub(super) fn list_folder_files(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        let hidden_name = entry.file_name().to_string_lossy().starts_with('.');
        if hidden_name {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if !meta.is_file() || meta.len() == 0 || is_os_hidden(&meta) {
            continue;
        }
        files.push(path);
    }
    files.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    Ok(files)
}

#[cfg(windows)]
fn is_os_hidden(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
    meta.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0
}

#[cfg(not(windows))]
fn is_os_hidden(_meta: &std::fs::Metadata) -> bool {
    false
}

/// Single-file native dialog for history import.
pub(super) fn pick_single_file() -> Option<PathBuf> {
    pick_native_files(false, false).into_iter().next()
}

/// Read copied file paths from the OS clipboard.
pub(super) fn read_clipboard_file_list() -> Vec<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        win::clipboard_hdrop_paths()
    }
    #[cfg(target_os = "macos")]
    {
        let script = "ObjC.import('AppKit');\
            var pb = $.NSPasteboard.generalPasteboard;\
            var urls = pb.readObjectsForClassesOptions($([$.NSURL]), $({}));\
            var out = [];\
            if (urls) { for (var i = 0; i < urls.count; i++) {\
              var u = urls.objectAtIndex(i); if (u.isFileURL) out.push(ObjC.unwrap(u.path)); } }\
            out.join('\\n');";
        std::process::Command::new("osascript")
            .args(["-l", "JavaScript", "-e", script])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| super::attachments::parse_line_paths(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default()
            .into_iter()
            .filter(|p| p.is_file())
            .collect()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        for (prog, args) in [
            ("wl-paste", &["--no-newline", "--type", "text/uri-list"][..]),
            (
                "xclip",
                &["-selection", "clipboard", "-t", "text/uri-list", "-o"][..],
            ),
        ] {
            if let Ok(out) = std::process::Command::new(prog).args(args).output() {
                if out.status.success() {
                    let paths: Vec<PathBuf> =
                        super::attachments::parse_uri_list(&String::from_utf8_lossy(&out.stdout))
                            .into_iter()
                            .filter(|p| p.is_file())
                            .collect();
                    if !paths.is_empty() {
                        return paths;
                    }
                }
            }
        }
        Vec::new()
    }
}

/// Persist an RGBA clipboard bitmap into the account media cache and return a small preview.
pub(super) fn finalize_clipboard_rgba_image(
    rgba: image::RgbaImage,
) -> Option<(PathBuf, u32, u32, egui::ColorImage)> {
    static CLIPBOARD_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return None;
    }
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = CLIPBOARD_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = crate::account_manager::ensure_media_cache_dir()
        .join(format!("clipboard_{now_ms}_{seq}.png"));
    rgba.save(&path).ok()?;

    let thumb = if width > 240 || height > 240 {
        image::imageops::thumbnail(&rgba, 240, 240)
    } else {
        rgba
    };
    let (tw, th) = thumb.dimensions();
    let col_img =
        egui::ColorImage::from_rgba_unmultiplied([tw as usize, th as usize], thumb.as_raw());
    Some((path, width, height, col_img))
}

/// Read an image (PNG/DIB/DIBV5) from the OS clipboard and decode off the UI thread.
pub(super) fn read_clipboard_image_to_png() -> Option<(PathBuf, u32, u32, egui::ColorImage)> {
    #[cfg(target_os = "windows")]
    {
        const CF_DIB: u32 = 8;
        const CF_DIBV5: u32 = 17;
        #[link(name = "user32")]
        extern "system" {
            fn IsClipboardFormatAvailable(format: u32) -> i32;
            fn RegisterClipboardFormatA(lpsz_format: *const u8) -> u32;
            fn CloseClipboard() -> i32;
            fn GetClipboardData(u_format: u32) -> *mut std::ffi::c_void;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GlobalLock(h_mem: *mut std::ffi::c_void) -> *const u8;
            fn GlobalUnlock(h_mem: *mut std::ffi::c_void) -> i32;
            fn GlobalSize(h_mem: *mut std::ffi::c_void) -> usize;
        }

        // SAFETY: clipboard handles are inspected and released on this thread; locked data is copied before release.
        unsafe {
            let cf_png = RegisterClipboardFormatA(c"PNG".as_ptr().cast());
            let cf_mime_png = RegisterClipboardFormatA(c"image/png".as_ptr().cast());
            let has_png = cf_png != 0 && IsClipboardFormatAvailable(cf_png) != 0;
            let has_mime_png = cf_mime_png != 0 && IsClipboardFormatAvailable(cf_mime_png) != 0;
            let has_dib = IsClipboardFormatAvailable(CF_DIB) != 0
                || IsClipboardFormatAvailable(CF_DIBV5) != 0;

            if !has_png && !has_mime_png && !has_dib {
                return None;
            }

            if !win::try_open_clipboard() {
                return None;
            }

            for fmt in [cf_png, cf_mime_png] {
                if fmt != 0 && IsClipboardFormatAvailable(fmt) != 0 {
                    let hmem = GetClipboardData(fmt);
                    if !hmem.is_null() {
                        let ptr = GlobalLock(hmem);
                        let len = GlobalSize(hmem);
                        if !ptr.is_null() && len > 8 {
                            let bytes = std::slice::from_raw_parts(ptr, len).to_vec();
                            GlobalUnlock(hmem);
                            if let Ok(dyn_img) = image::load_from_memory(&bytes) {
                                CloseClipboard();
                                return finalize_clipboard_rgba_image(dyn_img.to_rgba8());
                            }
                        } else if !ptr.is_null() {
                            GlobalUnlock(hmem);
                        }
                    }
                }
            }

            for format in [CF_DIBV5, CF_DIB] {
                if IsClipboardFormatAvailable(format) == 0 {
                    continue;
                }
                let handle = GetClipboardData(format);
                if handle.is_null() {
                    continue;
                }
                let len = GlobalSize(handle);
                if !(40..=crate::clipboard_dib::MAX_RAW).contains(&len) {
                    continue;
                }
                let ptr = GlobalLock(handle);
                if ptr.is_null() {
                    continue;
                }
                // SAFETY: GlobalSize bounds this locked allocation; no borrowed data escapes.
                let borrowed = std::slice::from_raw_parts(ptr, len);
                let owned = crate::clipboard_dib::validate_dib(borrowed)
                    .ok()
                    .map(|_| borrowed.to_vec());
                GlobalUnlock(handle);
                if let Some(bytes) = owned {
                    CloseClipboard();
                    return crate::clipboard_dib::decode_dib(&bytes)
                        .ok()
                        .and_then(finalize_clipboard_rgba_image);
                }
            }

            CloseClipboard();
            None
        }
    }
    #[cfg(target_os = "macos")]
    {
        let uin = crate::account_manager::active_uin();
        let tmp_dir = crate::storage_manager::ensure_media_category_dir(
            &uin,
            crate::storage_manager::MediaCategory::Images,
        );
        let mut rnd = [0u8; 8];
        let _ = getrandom::fill(&mut rnd);
        let hex: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
        let tmp = tmp_dir.join(format!("clip_{hex}.png"));
        let Ok(tmp_str) = tmp.to_str().ok_or(()) else {
            return None;
        };
        let script = "on run argv\ntry\nset img to the clipboard as «class PNGf»\nset fp to open for access (POSIX file (item 1 of argv)) with write permission\nset eof fp to 0\nwrite img to fp\nclose access fp\nreturn \"ok\"\non error\nreturn \"none\"\nend try\nend run";
        if let Ok(out) = std::process::Command::new("osascript")
            .args(["-e", script, "--", tmp_str])
            .output()
        {
            let s = String::from_utf8_lossy(&out.stdout);
            if s.trim() == "ok" && tmp.exists() {
                if let Ok(bytes) = std::fs::read(&tmp) {
                    let _ = std::fs::remove_file(&tmp);
                    if let Ok(dyn_img) = image::load_from_memory(&bytes) {
                        return finalize_clipboard_rgba_image(dyn_img.to_rgba8());
                    }
                }
                let _ = std::fs::remove_file(&tmp);
            }
        }
        None
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        for (prog, args) in [
            ("wl-paste", &["--no-newline", "--type", "image/png"][..]),
            (
                "xclip",
                &["-selection", "clipboard", "-t", "image/png", "-o"][..],
            ),
        ] {
            if let Ok(out) = std::process::Command::new(prog).args(args).output() {
                if out.status.success() && out.stdout.len() > 8 {
                    if let Ok(dyn_img) = image::load_from_memory(&out.stdout) {
                        return finalize_clipboard_rgba_image(dyn_img.to_rgba8());
                    }
                }
            }
        }
        None
    }
}

/// Download a voice attachment into cached media storage and launch the local player.
pub(super) async fn play_voice_attachment_async(
    url: &str,
    file_name: &str,
    msg_id: &str,
    uin: &str,
) -> Result<(), String> {
    let safe_url = crate::endpoints::validate_external_http_url(url)?;
    let safe_name = crate::chat::safe_voice_attachment_filename(&safe_url, file_name, msg_id);
    const MAX_VOICE_BYTES: usize = 16 * 1024 * 1024;
    let client = crate::endpoints::shared_http_client();
    let resp = client
        .get(&safe_url)
        .timeout(std::time::Duration::from_secs(25))
        .send()
        .await
        .map_err(|e| format!("Không tải được tin nhắn thoại: {e}"))?;
    let bytes = crate::endpoints::read_response_bytes_capped(resp, MAX_VOICE_BYTES)
        .await
        .map_err(|e| format!("Lỗi đọc tin nhắn thoại: {e}"))?;
    if bytes.is_empty() {
        return Err("Tin nhắn thoại rỗng".into());
    }
    let uin_owned = uin.to_string();
    let path = tokio::task::spawn_blocking(move || -> std::io::Result<PathBuf> {
        let mut path = crate::storage_manager::ensure_media_category_dir(
            &uin_owned,
            crate::storage_manager::MediaCategory::Voices,
        );
        path.push(safe_name);
        std::fs::write(&path, &bytes)?;
        Ok(path)
    })
    .await
    .map_err(|e| format!("Lỗi lưu tin nhắn thoại: {e}"))?
    .map_err(|e| format!("Không ghi được tệp thoại: {e}"))?;
    open_local_media_file(&path)
}

#[cfg(target_os = "windows")]
fn pick_native_files(images_only: bool, multi: bool) -> Vec<PathBuf> {
    win::open_file_dialog(images_only, multi)
}

#[cfg(target_os = "windows")]
fn pick_native_folder() -> Option<PathBuf> {
    win::browse_for_folder()
}

#[cfg(target_os = "macos")]
fn pick_native_files(images_only: bool, multi: bool) -> Vec<PathBuf> {
    let (prompt, of_type) = if images_only {
        (
            "Chọn hình ảnh để gửi qua Zalo",
            " of type {\"public.image\"}",
        )
    } else {
        ("Chọn tập tin đính kèm để gửi qua Zalo", "")
    };
    let multi_clause = if multi {
        " with multiple selections allowed"
    } else {
        ""
    };
    let script = format!(
        "set fs to (choose file with prompt \"{prompt}\"{of_type}{multi_clause})\n\
         if class of fs is not list then set fs to {{fs}}\n\
         set out to \"\"\n\
         repeat with f in fs\n\
         set out to out & POSIX path of f & linefeed\n\
         end repeat\n\
         return out"
    );
    run_dialog_command("osascript", &["-e", &script]).unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn pick_native_folder() -> Option<PathBuf> {
    run_dialog_command(
        "osascript",
        &[
            "-e",
            "POSIX path of (choose folder with prompt \"Chọn thư mục để gửi qua Zalo\")",
        ],
    )
    .unwrap_or_default()
    .into_iter()
    .next()
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn pick_native_files(images_only: bool, multi: bool) -> Vec<PathBuf> {
    let mut zenity_args = vec!["--file-selection"];
    if multi {
        zenity_args.extend(["--multiple", "--separator=\n"]);
    }
    if images_only {
        zenity_args.push("--file-filter=Images | *.png *.jpg *.jpeg *.webp *.gif *.bmp");
    }
    if let Some(picked) = run_dialog_command("zenity", &zenity_args) {
        return picked;
    }
    let mut kdialog_args = vec!["--getopenfilename"];
    if multi || images_only {
        kdialog_args.push(".");
    }
    if images_only {
        kdialog_args.push("*.png *.jpg *.jpeg *.webp *.gif *.bmp|Images");
    }
    if multi {
        kdialog_args.extend(["--multiple", "--separate-output"]);
    }
    run_dialog_command("kdialog", &kdialog_args).unwrap_or_default()
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn pick_native_folder() -> Option<PathBuf> {
    run_dialog_command("zenity", &["--file-selection", "--directory"])
        .or_else(|| run_dialog_command("kdialog", &["--getexistingdirectory"]))?
        .into_iter()
        .next()
}

#[cfg(not(target_os = "windows"))]
fn run_dialog_command(prog: &str, args: &[&str]) -> Option<Vec<PathBuf>> {
    match std::process::Command::new(prog).args(args).output() {
        Ok(out) if out.status.success() => Some(super::attachments::parse_line_paths(
            &String::from_utf8_lossy(&out.stdout),
        )),
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            if dialog_failed_to_open(out.status.code(), &stderr) {
                crate::logger::log_error(
                    "gui::file_dialog",
                    &format!("{prog} failed ({:?}): {}", out.status.code(), stderr.trim()),
                );
                None
            } else {
                Some(Vec::new())
            }
        }
        Err(_) => None,
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn dialog_failed_to_open(code: Option<i32>, stderr: &str) -> bool {
    let stderr = stderr.to_ascii_lowercase();
    const DISPLAY_ERRORS: [&str; 3] = [
        "cannot open display",
        "could not connect to display",
        "failed to open display",
    ];
    code != Some(1) || DISPLAY_ERRORS.iter().any(|e| stderr.contains(e))
}

#[cfg(target_os = "windows")]
mod win {
    use std::ffi::c_void;
    use std::path::PathBuf;

    const MULTISELECT_BUF_CHARS: usize = 64 * 1024;

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: *mut c_void,
        h_instance: *mut c_void,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: usize,
        lpfn_hook: *const c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[repr(C)]
    struct BrowseInfoW {
        hwnd_owner: *mut c_void,
        pidl_root: *const c_void,
        psz_display_name: *mut u16,
        lpsz_title: *const u16,
        ul_flags: u32,
        lpfn: *const c_void,
        l_param: isize,
        i_image: i32,
    }

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
        fn CommDlgExtendedError() -> u32;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHBrowseForFolderW(lpbi: *mut BrowseInfoW) -> *mut c_void;
        fn SHGetPathFromIDListW(pidl: *const c_void, psz_path: *mut u16) -> i32;
        fn DragQueryFileW(h_drop: *mut c_void, i_file: u32, lpsz_file: *mut u16, cch: u32) -> u32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
        fn CoTaskMemFree(pv: *mut c_void);
    }
    #[link(name = "user32")]
    extern "system" {
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn OpenClipboard(h_wnd_new_owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(u_format: u32) -> *mut c_void;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub(super) fn open_file_dialog(images_only: bool, multi: bool) -> Vec<PathBuf> {
        let filter_raw = if images_only {
            "Image Files (*.png;*.jpg;*.jpeg;*.webp;*.gif;*.bmp)\0*.png;*.jpg;*.jpeg;*.webp;*.gif;*.bmp\0All Files (*.*)\0*.*\0"
        } else {
            "All Files (*.*)\0*.*\0Video & Media (*.mp4;*.mov;*.mkv;*.mp3;*.wav)\0*.mp4;*.mov;*.mkv;*.mp3;*.wav\0Documents (*.pdf;*.zip;*.docx;*.xlsx;*.txt)\0*.pdf;*.zip;*.docx;*.xlsx;*.txt\0"
        };
        let title = match (images_only, multi) {
            (true, _) => "Chọn hình ảnh để gửi qua Zalo (có thể chọn nhiều)",
            (false, true) => "Chọn tập tin đính kèm để gửi qua Zalo (có thể chọn nhiều)",
            (false, false) => "Chọn tập tin",
        };
        let filter_u16 = wide(filter_raw);
        let title_u16 = wide(title);
        let mut file_buf = vec![0u16; MULTISELECT_BUF_CHARS];
        const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
        const OFN_ALLOWMULTISELECT: u32 = 0x0000_0200;
        const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
        const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
        const OFN_EXPLORER: u32 = 0x0008_0000;
        let mut ofn = OpenFileNameW {
            l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
            hwnd_owner: std::ptr::null_mut(),
            h_instance: std::ptr::null_mut(),
            lpstr_filter: filter_u16.as_ptr(),
            lpstr_custom_filter: std::ptr::null_mut(),
            n_max_cust_filter: 0,
            n_filter_index: 1,
            lpstr_file: file_buf.as_mut_ptr(),
            n_max_file: file_buf.len() as u32,
            lpstr_file_title: std::ptr::null_mut(),
            n_max_file_title: 0,
            lpstr_initial_dir: std::ptr::null(),
            lpstr_title: title_u16.as_ptr(),
            flags: OFN_EXPLORER
                | (if multi { OFN_ALLOWMULTISELECT } else { 0 })
                | OFN_FILEMUSTEXIST
                | OFN_PATHMUSTEXIST
                | OFN_NOCHANGEDIR,
            n_file_offset: 0,
            n_file_extension: 0,
            lpstr_def_ext: std::ptr::null(),
            l_cust_data: 0,
            lpfn_hook: std::ptr::null(),
            lp_template_name: std::ptr::null(),
            pv_reserved: std::ptr::null_mut(),
            dw_reserved: 0,
            flags_ex: 0,
        };
        // SAFETY: every pointer in `ofn` references a buffer that outlives this call.
        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        if ok == 0 {
            // SAFETY: plain query of the thread-local common dialog error code.
            let code = unsafe { CommDlgExtendedError() };
            if code != 0 {
                crate::logger::log_error(
                    "gui::file_dialog",
                    &format!("GetOpenFileNameW failed: 0x{code:04X}"),
                );
            }
            return Vec::new();
        }
        super::super::attachments::parse_multiselect_buffer(&file_buf)
    }

    pub(super) fn browse_for_folder() -> Option<PathBuf> {
        const COINIT_APARTMENTTHREADED: u32 = 0x2;
        const BIF_RETURNONLYFSDIRS: u32 = 0x0001;
        const BIF_NEWDIALOGSTYLE: u32 = 0x0040;
        const MAX_PATH_CHARS: usize = 260;

        // SAFETY: COM is initialised on this blocking worker thread and balanced below;
        // the PIDL is freed with CoTaskMemFree as SHBrowseForFolderW requires.
        unsafe {
            let hr = CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED);
            let com_ready = hr >= 0;
            let title = wide("Chọn thư mục");
            let mut display = vec![0u16; MAX_PATH_CHARS];
            let mut bi = BrowseInfoW {
                hwnd_owner: std::ptr::null_mut(),
                pidl_root: std::ptr::null(),
                psz_display_name: display.as_mut_ptr(),
                lpsz_title: title.as_ptr(),
                ul_flags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
                lpfn: std::ptr::null(),
                l_param: 0,
                i_image: 0,
            };
            let pidl = SHBrowseForFolderW(&mut bi);
            let mut result = None;
            if !pidl.is_null() {
                let mut path_buf = vec![0u16; MAX_PATH_CHARS];
                if SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr()) != 0 {
                    let end = path_buf
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(path_buf.len());
                    if end > 0 {
                        result = Some(PathBuf::from(String::from_utf16_lossy(&path_buf[..end])));
                    }
                }
                CoTaskMemFree(pidl);
            }
            if com_ready {
                CoUninitialize();
            }
            result
        }
    }

    pub(super) unsafe fn try_open_clipboard() -> bool {
        for _ in 0..32 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                return true;
            }
            std::thread::yield_now();
        }
        false
    }

    pub(super) fn clipboard_hdrop_paths() -> Vec<PathBuf> {
        const CF_HDROP: u32 = 15;
        const QUERY_COUNT: u32 = 0xFFFF_FFFF;
        // SAFETY: the clipboard is opened and closed on this thread; DragQueryFileW copies
        // each name into an owned buffer before the handle is released.
        unsafe {
            if IsClipboardFormatAvailable(CF_HDROP) == 0 {
                return Vec::new();
            }
            if !try_open_clipboard() {
                return Vec::new();
            }
            let mut paths = Vec::new();
            let hdrop = GetClipboardData(CF_HDROP);
            if !hdrop.is_null() {
                let count = DragQueryFileW(hdrop, QUERY_COUNT, std::ptr::null_mut(), 0);
                for idx in 0..count {
                    let needed = DragQueryFileW(hdrop, idx, std::ptr::null_mut(), 0) as usize;
                    if needed == 0 {
                        continue;
                    }
                    let mut buf = vec![0u16; needed + 1];
                    let got =
                        DragQueryFileW(hdrop, idx, buf.as_mut_ptr(), buf.len() as u32) as usize;
                    if got > 0 && got <= needed {
                        paths.push(PathBuf::from(String::from_utf16_lossy(&buf[..got])));
                    }
                }
            }
            CloseClipboard();
            paths
        }
    }
}
