use super::*;

/// Stream-download the release asset from GitHub Releases with real-time progress reporting,
/// verify binary integrity (PE/ELF magic + SHA-256 checksum when provided) via [`crate::updater`],
/// and atomically replace the running executable in-place with automatic rollback on failure.
pub(in crate::gui) async fn apply_github_release_update(
    download_url: &str,
    asset_name: &str,
    target_version: &str,
    expected_sha256: Option<&str>,
    gui_tx: &GuiTx,
    ctx: &egui::Context,
) -> Result<bool, String> {
    let client = reqwest::Client::builder()
        .user_agent(format!("ctdozlite/{target_version}"))
        .timeout(Duration::from_secs(240))
        .build()
        .map_err(|e| format!("Khởi tạo HTTP client thất bại: {e}"))?;

    let req = crate::updater::DownloadRequest {
        url: download_url,
        asset_name,
        expected_sha256,
        expected_size: None,
        limits: crate::updater::DownloadLimits::default(),
    };

    let bytes = crate::updater::download_release(&client, &req, |downloaded, total| {
        let _ = gui_tx.send(GuiEvent::UpdateDownloadProgress { downloaded, total });
        ctx.request_repaint();
    })
    .await?;

    let name_low = asset_name.to_lowercase();
    let is_portable_bin =
        (cfg!(target_os = "windows") && name_low.ends_with(".exe") && !name_low.contains("setup"))
            || (cfg!(target_os = "linux") && name_low.ends_with(".appimage"));

    if is_portable_bin {
        let exe_path = std::env::current_exe().map(|exe| {
            if cfg!(target_os = "linux") {
                crate::updater::portable_install_path(
                    exe,
                    std::env::var_os("APPIMAGE"),
                    std::env::var_os("APPDIR"),
                )
            } else {
                exe
            }
        });
        if let Ok(exe_path) = exe_path {
            #[cfg(target_os = "windows")]
            {
                let args: Vec<String> = std::env::args().skip(1).collect();
                if crate::updater::install_windows_portable_release(
                    &bytes,
                    &exe_path,
                    |installed_path| {
                        std::process::Command::new(installed_path)
                            .args(&args)
                            .spawn()
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    },
                )
                .is_ok()
                {
                    return Ok(true);
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                let args: Vec<String> = std::env::args().skip(1).collect();
                if crate::updater::install_release(
                    &bytes,
                    &crate::updater::InstallTarget::Portable(exe_path),
                    |installed_path| {
                        std::process::Command::new(installed_path)
                            .args(&args)
                            .spawn()
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    },
                )
                .is_ok()
                {
                    return Ok(true);
                }
            }
        }
    }

    // Fallback / Installer mode: save to Downloads (or current directory) via transactional installer
    let dl_dir = std::env::var("USERPROFILE")
        .ok()
        .map(|p| std::path::PathBuf::from(p).join("Downloads"))
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| std::path::PathBuf::from(h).join("Downloads"))
        })
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let _ = std::fs::create_dir_all(&dl_dir);
    let dest_path = dl_dir.join(asset_name);

    crate::updater::install_release(
        &bytes,
        &crate::updater::InstallTarget::Installer(dest_path),
        |installer_path| {
            #[cfg(target_os = "windows")]
            {
                std::process::Command::new(installer_path)
                    .spawn()
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .arg(installer_path)
                    .spawn()
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            {
                std::process::Command::new("xdg-open")
                    .arg(installer_path)
                    .spawn()
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
        },
    )?;
    Ok(false)
}

/// Stream an HTTP response body chunk-by-chunk directly into a newly created unique file on disk,
/// using a bounded channel so RAM stays O(1) regardless of file size.
/// Automatically removes the partial file if any network or disk I/O error occurs.
#[doc(hidden)]
pub async fn stream_response_to_unique_file(
    resp: &mut reqwest::Response,
    target_dir: std::path::PathBuf,
    file_name: String,
) -> Result<(String, std::path::PathBuf), String> {
    let (file, final_name, dest_path) = tokio::task::spawn_blocking(move || {
        crate::storage_manager::create_unique_file_atomic(&target_dir, &file_name)
    })
    .await
    .map_err(|e| format!("Lỗi tác vụ tạo file: {e}"))??;

    let (tx, mut rx) = tokio::sync::mpsc::channel::<Option<Vec<u8>>>(4);
    let writer_path = dest_path.clone();
    let writer_task = tokio::task::spawn_blocking(move || -> Result<(), String> {
        use std::io::Write;

        let mut writer = std::io::BufWriter::with_capacity(64 * 1024, file);
        let mut completed = false;
        while let Some(msg) = rx.blocking_recv() {
            match msg {
                Some(chunk) => {
                    if let Err(e) = writer.write_all(&chunk) {
                        drop(writer);
                        let _ = std::fs::remove_file(&writer_path);
                        return Err(format!("Không thể ghi tập tin: {e}"));
                    }
                }
                None => {
                    completed = true;
                    break;
                }
            }
        }
        if !completed {
            drop(writer);
            let _ = std::fs::remove_file(&writer_path);
            return Err("Quá trình tải tập tin bị gián đoạn.".to_string());
        }
        if let Err(e) = writer.flush() {
            drop(writer);
            let _ = std::fs::remove_file(&writer_path);
            return Err(format!("Không thể ghi tập tin: {e}"));
        }
        Ok(())
    });

    let mut stream_err: Option<String> = None;
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if tx.send(Some(chunk.to_vec())).await.is_err() {
                    break;
                }
            }
            Ok(None) => {
                let _ = tx.send(None).await;
                break;
            }
            Err(e) => {
                stream_err = Some(format!("Lỗi đọc dữ liệu tập tin: {e}"));
                break;
            }
        }
    }
    drop(tx);

    let writer_res = writer_task
        .await
        .map_err(|e| format!("Lỗi tác vụ lưu file: {e}"));
    if let Some(err) = stream_err {
        return Err(err);
    }
    writer_res??;
    Ok((final_name, dest_path))
}

/// Download a Zalo file attachment (`share.file` / `chat.file` / `/renewMedia`) and save it
/// inside `download_dir/<account_uin>` using the sender's original filename instead of
/// `renewMedia.doc` (#74), streaming directly to disk without buffering the whole file in RAM.
pub(in crate::gui) async fn download_attachment_with_original_name(
    client: &reqwest::Client,
    url: &str,
    file_name: &str,
    download_dir: &str,
    account_uin: &str,
) -> Result<(String, String), String> {
    let clean_name = crate::chat::resolve_attachment_file_name(Some(file_name), file_name, url);
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Không thể tải tập tin: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Máy chủ trả về mã HTTP {}", resp.status()));
    }

    let _ = download_dir;
    let category = crate::storage_manager::MediaCategory::from_filename(&clean_name);
    let target_dir = crate::storage_manager::ensure_media_category_dir(account_uin, category);

    let (final_name, dest_path) =
        stream_response_to_unique_file(&mut resp, target_dir, clean_name).await?;
    Ok((final_name, dest_path.display().to_string()))
}

/// Download a photo or video and save it straight into the OS Downloads folder (no
/// per-account subfolder), streaming directly to disk so large videos do not spike RAM.
pub(in crate::gui) async fn save_media_to_downloads(
    client: &reqwest::Client,
    url: &str,
    hint: &str,
) -> Result<(String, String), String> {
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Không thể tải tập tin: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Máy chủ trả về mã HTTP {}", resp.status()));
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let name = media_file_name(hint, url, &content_type, crate::login::unix_now());
    let uin = crate::account_manager::active_uin();
    let category = crate::storage_manager::MediaCategory::from_filename(&name);
    let media_dir = crate::storage_manager::ensure_media_category_dir(&uin, category);
    let target_dir = crate::account_manager::os_downloads_dir();
    let (final_name, dest_path) =
        stream_response_to_unique_file(&mut resp, target_dir, name.clone()).await?;
    let copy_src = dest_path.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let media_copy = media_dir.join(&name);
        if !media_copy.exists() {
            let _ = std::fs::copy(&copy_src, &media_copy);
        }
    })
    .await;
    Ok((final_name, dest_path.display().to_string()))
}

pub(in crate::gui) const MEDIA_EXTENSIONS: [&str; 12] = [
    "jpg", "jpeg", "png", "webp", "gif", "bmp", "heic", "mp4", "mov", "webm", "mkv", "m4v",
];

/// Pick a safe file name for saved media: the hint when it already carries a media extension,
/// else the URL's last path segment, else `zalo_<ts>`; the extension comes from the
/// `Content-Type` when neither source has one.
pub(in crate::gui) fn media_file_name(
    hint: &str,
    url: &str,
    content_type: &str,
    ts: i64,
) -> String {
    fn media_ext(name: &str) -> Option<&str> {
        let (stem, ext) = name.rsplit_once('.')?;
        (!stem.is_empty() && MEDIA_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
            .then_some(ext)
    }
    fn sanitize(name: &str) -> String {
        let cleaned: String = name
            .chars()
            .map(|c| match c {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
                c if c.is_control() => '_',
                c => c,
            })
            .collect();
        cleaned.trim().trim_matches('.').to_string()
    }

    let hint = sanitize(hint);
    if media_ext(&hint).is_some() {
        return hint;
    }
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let segment = sanitize(path.rsplit('/').next().unwrap_or_default());
    if media_ext(&segment).is_some() {
        return segment;
    }
    let mime = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let ext = match mime.as_str() {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        "image/heic" => "heic",
        "video/quicktime" => "mov",
        "video/webm" => "webm",
        m if m.starts_with("video/") => "mp4",
        _ => "jpg",
    };
    format!("zalo_{ts}.{ext}")
}

/// Download attachment bytes for in-app preview, bounded at 10 MiB (no disk write).
pub(in crate::gui) async fn fetch_and_parse_zinstant_card(
    url: &str,
    base: &crate::chat::OaRichCard,
) -> Option<crate::chat::OaRichCard> {
    const MAX_ZINSTANT_HTML_BYTES: usize = 512 * 1024;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .ok()?;
    let mut resp = client
        .get(url)
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    if resp
        .content_length()
        .is_some_and(|len| len > MAX_ZINSTANT_HTML_BYTES as u64)
    {
        return None;
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp.chunk().await.ok()? {
        if buf.len().saturating_add(chunk.len()) > MAX_ZINSTANT_HTML_BYTES {
            return None;
        }
        buf.extend_from_slice(&chunk);
    }
    let html = String::from_utf8_lossy(&buf);
    crate::chat::parse_zinstant_html(&html, base)
}

pub(in crate::gui) async fn download_preview_bytes(
    client: &reqwest::Client,
    url: &str,
) -> Result<Vec<u8>, String> {
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Không thể tải tập tin: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Máy chủ trả về mã HTTP {}", resp.status()));
    }
    if resp
        .content_length()
        .is_some_and(|len| len > crate::doc_preview::MAX_PREVIEW_BYTES as u64)
    {
        return Err("File quá lớn để xem trước (>10MB), hãy tải về.".to_string());
    }
    let cap = resp
        .content_length()
        .map(|len| len.min(crate::doc_preview::MAX_PREVIEW_BYTES as u64) as usize)
        .unwrap_or(0);
    let mut buf = Vec::with_capacity(cap);
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Lỗi đọc dữ liệu tập tin: {e}"))?
    {
        if buf.len().saturating_add(chunk.len()) > crate::doc_preview::MAX_PREVIEW_BYTES {
            return Err("File quá lớn để xem trước (>10MB), hãy tải về.".to_string());
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

/// Maximum pixel dimension for decoded GUI textures by key prefix.
pub(crate) fn target_decode_max_dim(key: &str) -> u32 {
    if key.starts_with("avt_") || key.starts_with("ava_") || key.starts_with("fava_") {
        128
    } else if key.starts_with("pack_ic_") || key.starts_with("stk_") {
        256
    } else if key.starts_with("hd_") {
        2048
    } else {
        512
    }
}

/// Extract the first video frame via the system `ffmpeg` into a downscaled RGBA thumbnail.
/// Called on a blocking thread; returns `None` on any failure (no ffmpeg, bad bytes,
/// decode error) so the caller can keep the fallback card.
/// Decode an image in memory using `image::load_from_memory` (PNG/JPEG/GIF/WebP/BMP/ICO/TIFF/QOI/PNM),
/// then extension-hinted `load_from_memory_with_format` (e.g. TGA), falling back to `ffmpeg` pipe
/// transcoding (e.g. AVIF/HEIC/JXL) when available.
pub(in crate::gui) fn decode_image_with_fallback(
    bytes: &[u8],
    hint_url_or_path: &str,
) -> Option<(image::DynamicImage, Option<Vec<u8>>)> {
    if let Ok(img) = image::load_from_memory(bytes) {
        return Some((img, None));
    }
    let clean_hint = hint_url_or_path
        .split(['?', '#'])
        .next()
        .unwrap_or(hint_url_or_path);
    if let Some(ext) = std::path::Path::new(clean_hint)
        .extension()
        .and_then(|e| e.to_str())
    {
        if let Some(fmt) = image::ImageFormat::from_extension(ext) {
            if let Ok(img) = image::load_from_memory_with_format(bytes, fmt) {
                return Some((img, None));
            }
        }
    }
    if !crate::media::is_ffmpeg_available() {
        return None;
    }
    let png_bytes = transcode_pipe_to_png_with_ffmpeg(bytes, None)?;
    let img = image::load_from_memory(&png_bytes).ok()?;
    Some((img, Some(png_bytes)))
}

/// Transcode stdin media bytes to PNG via `ffmpeg` without flashing a console window on Windows.
pub(in crate::gui) fn transcode_pipe_to_png_with_ffmpeg(
    bytes: &[u8],
    vf: Option<&str>,
) -> Option<Vec<u8>> {
    let mut cmd = crate::media::ffmpeg_command();
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-i",
        "pipe:0",
        "-vframes",
        "1",
    ]);
    if let Some(filter) = vf {
        cmd.args(["-vf", filter]);
    }
    cmd.args(["-f", "image2pipe", "-vcodec", "png", "pipe:1"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let mut child = cmd.spawn().ok()?;
    use std::io::Write;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(bytes);
    }
    let out = child.wait_with_output().ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    Some(out.stdout)
}

pub(in crate::gui) fn extract_first_video_frame(bytes: &[u8]) -> Option<image::RgbaImage> {
    // Lấy kích thước frame đã scale trực tiếp từ header PNG của ffmpeg
    // (image2pipe + png): không còn lệch 480x360 vs 320x240 (#4226).
    let png_bytes = transcode_pipe_to_png_with_ffmpeg(bytes, Some("scale=480:-1"))?;
    image::load_from_memory(&png_bytes)
        .ok()
        .map(|d| d.to_rgba8())
}

pub(crate) fn capture_screen_interactive(gui_tx: crate::gui::GuiTx, ctx: egui::Context) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "Start-Process ms-screenclip:"])
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .status();
        let _ = gui_tx.send(crate::gui::GuiEvent::StatusUpdate(
            "Đã mở công cụ chụp ảnh màn hình — sau khi chụp hãy nhấn Ctrl+V để dán".into(),
        ));
        ctx.request_repaint();
    }

    #[cfg(not(target_os = "windows"))]
    {
        let uin = crate::account_manager::active_uin();
        let tmp_dir = crate::storage_manager::ensure_media_category_dir(
            &uin,
            crate::storage_manager::MediaCategory::Images,
        );
        let mut rnd = [0u8; 8];
        let _ = getrandom::fill(&mut rnd);
        let hex: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
        let temp_path = tmp_dir.join(format!("ctdozlite_screenshot_{hex}.png"));

        #[cfg(target_os = "macos")]
        let status = std::process::Command::new("/usr/sbin/screencapture")
            .args(["-i", "-x", temp_path.to_str().unwrap_or("")])
            .status();

        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let status = {
            let temp_str = temp_path.to_str().unwrap_or("");
            std::process::Command::new("flameshot")
                .args(["gui", "-r", "-p", temp_str])
                .status()
                .or_else(|_| {
                    std::process::Command::new("gnome-screenshot")
                        .args(["-a", "-f", temp_str])
                        .status()
                })
                .or_else(|_| {
                    std::process::Command::new("spectacle")
                        .args(["-b", "-r", "-o", temp_str])
                        .status()
                })
                .or_else(|_| {
                    std::process::Command::new("scrot")
                        .args(["-s", temp_str])
                        .status()
                })
        };

        if let Ok(st) = status {
            if st.success() && temp_path.exists() {
                if let Ok(meta) = std::fs::metadata(&temp_path) {
                    if meta.len() > 0 {
                        if let Ok(bytes) = std::fs::read(&temp_path) {
                            if let Ok(dyn_img) = image::load_from_memory(&bytes) {
                                if let Some((final_path, w, h, col_img)) =
                                    crate::gui::messages::finalize_clipboard_rgba_image(
                                        dyn_img.to_rgba8(),
                                    )
                                {
                                    let _ = std::fs::remove_file(&temp_path);
                                    let _ = gui_tx.send(crate::gui::GuiEvent::ScreenshotCaptured {
                                        path: final_path,
                                        width: w,
                                        height: h,
                                        image: col_img,
                                    });
                                    ctx.request_repaint();
                                    return;
                                }
                            }
                        }
                    }
                }
            }
        }
        let _ = std::fs::remove_file(&temp_path);
        let _ = gui_tx.send(crate::gui::GuiEvent::StatusUpdate(
            "Đã huỷ chụp màn hình".into(),
        ));
        ctx.request_repaint();
    }
}
