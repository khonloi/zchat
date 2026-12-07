use super::*;

mod commands;
mod media_io;

pub(in crate::gui) use commands::{
    flush_app_settings, save_app_settings, set_idle_lock_timeout_secs, start_settings_writer,
    WORKER_TX,
};
pub use commands::{
    flush_app_settings_with, save_app_settings_with, start_settings_writer_with,
    write_app_settings, AppLockWorkerOp, HiddenPinWorkerResult, SchedulerAction,
    SettingsFolderKind, SettingsRequest, ThreadScriptAction, WorkerCmd,
};
use commands::{IDLE_LOCK_TIMEOUT_SECS, QR_LOGIN_ACTIVE};
pub use media_io::stream_response_to_unique_file;
pub(in crate::gui) use media_io::{
    apply_github_release_update, capture_screen_interactive, decode_image_with_fallback,
    download_attachment_with_original_name, download_preview_bytes, extract_first_video_frame,
    fetch_and_parse_zinstant_card, save_media_to_downloads, target_decode_max_dim,
};

/// Thread (id, name, is_group) list the poll timer maps incoming messages onto; the GUI
/// republishes it whenever its threads change.
pub(in crate::gui) static KNOWN_THREADS: std::sync::Mutex<Vec<(String, String, bool)>> =
    std::sync::Mutex::new(Vec::new());

/// Cache thread-id có bật vanish (memory-only) để sweep tick 2s early-return ngay
/// khi không thread nào bật — KHÔNG query DB mỗi tick.
pub(in crate::gui) static VANISH_THREADS: std::sync::Mutex<Vec<String>> =
    std::sync::Mutex::new(Vec::new());

/// Minimum interval between full `accounts/<uin>_threads.json` rewrites during bursts.
const JSON_CACHE_FLUSH_INTERVAL: Duration = Duration::from_secs(8);

enum PersistMsg {
    WriteBatch {
        uin: String,
        threads: Vec<Thread>,
        full_snapshot: bool,
    },
    FlushJson {
        uin: String,
        ack: Option<std::sync::mpsc::SyncSender<()>>,
    },
    ResetUin {
        uin: String,
        ack: std::sync::mpsc::SyncSender<()>,
    },
    Shutdown,
}

fn trim_thread_for_slim_cache(mut thread: Thread) -> Thread {
    let keep = crate::store::MessageStore::PRELOAD_MSGS;
    if thread.messages.len() > keep {
        let drop_cnt = thread.messages.len() - keep;
        thread.messages.drain(..drop_cnt);
    }
    thread
}

/// Dedicated single-writer persistence actor owning one reusable `MessageStore` connection
/// per active account and coalescing dirty thread batches before writing SQLite/JSON.
fn spawn_persist_actor() -> std::sync::mpsc::Sender<PersistMsg> {
    let (tx, rx) = std::sync::mpsc::channel::<PersistMsg>();
    let _ = std::thread::Builder::new()
        .name("zalo-persist".into())
        .spawn(move || {
            let mut open_store: Option<(String, crate::store::MessageStore)> = None;
            let mut slim_by_uin: HashMap<String, HashMap<String, Thread>> = HashMap::new();
            let mut json_dirty_since: HashMap<String, std::time::Instant> = HashMap::new();

            let flush_json_for =
                |uin: &str,
                 slim_by_uin: &mut HashMap<String, HashMap<String, Thread>>,
                 json_dirty_since: &mut HashMap<String, std::time::Instant>| {
                    json_dirty_since.remove(uin);
                    if uin.is_empty() {
                        return;
                    }
                    if let Some(map) = slim_by_uin.get(uin) {
                        let mut snapshot: Vec<Thread> = map.values().cloned().collect();
                        snapshot.sort_by(|a, b| {
                            let ta = a.messages.last().map(|m| m.ts).unwrap_or(0);
                            let tb = b.messages.last().map(|m| m.ts).unwrap_or(0);
                            tb.cmp(&ta)
                        });
                        crate::chat::save_threads_cache_for(uin, &snapshot);
                    }
                };

            loop {
                let first = match rx.recv_timeout(Duration::from_millis(750)) {
                    Ok(m) => Some(m),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                };

                let mut queued = Vec::new();
                if let Some(m) = first {
                    queued.push(m);
                }
                while let Ok(m) = rx.try_recv() {
                    queued.push(m);
                }

                let mut shutdown_after = false;
                let mut i = 0;
                while i < queued.len() {
                    match &queued[i] {
                        PersistMsg::WriteBatch { .. } => {
                            let mut coalesced: HashMap<String, (HashMap<String, Thread>, bool)> =
                                HashMap::new();
                            while i < queued.len() {
                                if !matches!(queued[i], PersistMsg::WriteBatch { .. }) {
                                    break;
                                }
                                let item = std::mem::replace(&mut queued[i], PersistMsg::Shutdown);
                                i += 1;
                                if let PersistMsg::WriteBatch {
                                    uin,
                                    threads,
                                    full_snapshot,
                                } = item
                                {
                                    if uin.is_empty() || uin != crate::account_manager::active_uin()
                                    {
                                        continue;
                                    }
                                    let entry = coalesced
                                        .entry(uin)
                                        .or_insert_with(|| (HashMap::new(), false));
                                    if full_snapshot {
                                        entry.0.clear();
                                        entry.1 = true;
                                    }
                                    for t in threads {
                                        if !t.id.is_empty() && t.id != "0" {
                                            entry.0.insert(t.id.clone(), t);
                                        }
                                    }
                                }
                            }
                            for (uin, (tmap, full_snapshot)) in coalesced {
                                if uin != crate::account_manager::active_uin() || tmap.is_empty() {
                                    continue;
                                }
                                let batch: Vec<Thread> = tmap.into_values().collect();
                                let db_path = crate::store::db_path_for_account(&uin);
                                let reuse_ok = open_store
                                    .as_ref()
                                    .is_some_and(|(open_u, _)| open_u == &uin);
                                if !reuse_ok {
                                    open_store = crate::store::MessageStore::open(&db_path)
                                        .ok()
                                        .map(|s| (uin.clone(), s));
                                }
                                if let Some((_, ref mut store)) = open_store {
                                    let _ = crate::store::persist_threads(store, &batch);
                                }
                                let slim_map =
                                    slim_by_uin.entry(uin.clone()).or_insert_with(|| {
                                        if full_snapshot {
                                            HashMap::new()
                                        } else {
                                            crate::chat::load_threads_cache_for(&uin)
                                                .into_iter()
                                                .map(|t| (t.id.clone(), t))
                                                .collect()
                                        }
                                    });
                                if full_snapshot {
                                    slim_map.clear();
                                }
                                for t in batch {
                                    slim_map.insert(t.id.clone(), trim_thread_for_slim_cache(t));
                                }
                                json_dirty_since
                                    .entry(uin)
                                    .or_insert_with(std::time::Instant::now);
                            }
                            continue;
                        }
                        PersistMsg::FlushJson { .. } => {
                            let item = std::mem::replace(&mut queued[i], PersistMsg::Shutdown);
                            i += 1;
                            if let PersistMsg::FlushJson { uin, ack } = item {
                                flush_json_for(&uin, &mut slim_by_uin, &mut json_dirty_since);
                                if let Some(tx_ack) = ack {
                                    let _ = tx_ack.send(());
                                }
                            }
                        }
                        PersistMsg::ResetUin { .. } => {
                            let item = std::mem::replace(&mut queued[i], PersistMsg::Shutdown);
                            i += 1;
                            if let PersistMsg::ResetUin { uin, ack } = item {
                                if open_store
                                    .as_ref()
                                    .is_some_and(|(open_u, _)| uin.is_empty() || open_u == &uin)
                                {
                                    open_store = None;
                                }
                                if uin.is_empty() {
                                    slim_by_uin.clear();
                                    json_dirty_since.clear();
                                } else {
                                    slim_by_uin.remove(&uin);
                                    json_dirty_since.remove(&uin);
                                }
                                let _ = ack.send(());
                            }
                        }
                        PersistMsg::Shutdown => {
                            shutdown_after = true;
                            i += 1;
                        }
                    }
                }

                let now = std::time::Instant::now();
                let due_uins: Vec<String> = json_dirty_since
                    .iter()
                    .filter(|(_, first_at)| {
                        now.duration_since(**first_at) >= JSON_CACHE_FLUSH_INTERVAL
                    })
                    .map(|(u, _)| u.clone())
                    .collect();
                for uin in due_uins {
                    flush_json_for(&uin, &mut slim_by_uin, &mut json_dirty_since);
                }

                if shutdown_after {
                    let remaining: Vec<String> = json_dirty_since.keys().cloned().collect();
                    for uin in remaining {
                        flush_json_for(&uin, &mut slim_by_uin, &mut json_dirty_since);
                    }
                    drop(open_store);
                    break;
                }
            }
        });
    tx
}

/// True when `s` belongs to the currently active account in `account_manager::active_uin()`.
pub(super) fn session_matches_active(s: &Session) -> bool {
    let uin = s.login.as_ref().map(|l| l.uin.as_str()).unwrap_or_default();
    !uin.is_empty() && uin == crate::account_manager::active_uin()
}

/// Download, decrypt, and import a single Sync V2 message batch (`batchType == 1`),
/// releasing `inflight` before computing final completion status.
#[allow(clippy::too_many_arguments)]
async fn process_sync_v2_msg_batch(
    s: &Session,
    uin: &str,
    sync_id: &str,
    url: &str,
    is_last: bool,
    gui_tx: &GuiTx,
    ctx: &egui::Context,
    inflight: Option<crate::history_sync::SyncV2InflightGuard>,
) {
    let note = "📥 Đang tải và giải mã gói tin nhắn từ điện thoại…".to_string();
    if !crate::history_sync::is_sync_v2_last_seen() {
        crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
    }
    let _ = gui_tx.send(GuiEvent::StatusUpdate(note));
    ctx.request_repaint();

    crate::logger::log_sync(&format!("batch msg về: sync={} last={}", sync_id, is_last));
    match crate::history_sync::import_sync_v2_messages_inner(s, url, Some(sync_id), is_last).await {
        Ok(count) => {
            let total = crate::history_sync::add_sync_v2_imported_count(count);
            crate::logger::log_sync(&format!(
                "msg OK: sync={} count={} total={} last={}",
                sync_id, count, total, is_last
            ));
            if is_last {
                crate::history_sync::mark_sync_v2_last_seen();
            }
            drop(inflight);
            let all_done = crate::history_sync::is_sync_v2_last_seen()
                && crate::history_sync::sync_v2_inflight_count() == 0
                && crate::history_sync::pending_sync_v2_batch_count(sync_id) == 0;
            let fin = if all_done {
                format!(
                    "🎉 Đã giải mã & đồng bộ thành công {total} tin nhắn từ điện thoại vào ứng dụng!"
                )
            } else if crate::history_sync::is_sync_v2_last_seen() {
                format!(
                    "📥 Đã giải mã {total} tin nhắn (+{count} tin) — đang hoàn tất các gói cuối từ điện thoại…"
                )
            } else {
                format!(
                    "📥 Đã giải mã {total} tin nhắn (+{count} tin) — đang chờ gói tin tiếp theo từ điện thoại…"
                )
            };
            crate::history_sync::set_last_mobile_sync_status(Some(fin.clone()));
            if session_matches_active(s) {
                let _ = gui_tx.send(GuiEvent::StatusUpdate(fin));
                let uin_bg = uin.to_string();
                let updated = tokio::task::spawn_blocking(move || {
                    crate::chat::load_threads_cache_for(&uin_bg)
                })
                .await
                .unwrap_or_default();
                let _ = gui_tx.send(GuiEvent::ThreadsUpdated(updated));
            }
        }
        Err(e) => {
            drop(inflight);
            crate::logger::log_sync(&format!("msg FAIL: sync={} err={}", sync_id, e));
            let err = format!("⚠️ Lỗi giải mã tin nhắn Sync v2 ({sync_id}): {e}");
            crate::history_sync::set_last_mobile_sync_status(Some(err.clone()));
            let _ = gui_tx.send(GuiEvent::StatusUpdate(err));
        }
    }
    ctx.request_repaint();
}

/// Xử lý tuần tự các control event đồng bộ điện thoại (từ WebSocket hoặc `lp_ctl`).
/// Sắp xếp `SyncV2Batch { batch_type: 2 }` trước `batch_type: 1`, khoá bằng
/// `sync_v2_batch_lock()`, chống trùng URL giữa WS & `lp_ctl`, và xếp hàng
/// `batch_type: 1` nếu tới trước metadata để giải mã ngay khi metadata về.
pub(super) async fn handle_mobile_sync_controls(
    mut events: Vec<crate::chat::MobileSyncControlEvent>,
    s: Session,
    gui_tx: GuiTx,
    ctx: egui::Context,
    trigger_sync_on_login: bool,
) {
    if events.is_empty() || !session_matches_active(&s) {
        return;
    }
    let uin = s
        .login
        .as_ref()
        .map(|l| l.uin.as_str())
        .unwrap_or_default()
        .to_string();
    // Meta (batch_type == 2) luôn chạy trước message batch (batch_type == 1)
    // nếu cùng nằm trong 1 payload.
    events.sort_by_key(|ev| match ev {
        crate::chat::MobileSyncControlEvent::SyncV2Batch { batch_type: 2, .. } => 0u8,
        crate::chat::MobileSyncControlEvent::SyncV2Batch { batch_type: 1, .. } => 2u8,
        _ => 1u8,
    });

    for sync_ev in events {
        if !session_matches_active(&s) {
            return;
        }
        match sync_ev {
            crate::chat::MobileSyncControlEvent::TransferAfterLogin { temp_key } => {
                crate::history_sync::set_latest_mobile_temp_key(&temp_key);
                if trigger_sync_on_login {
                    let uin_bg = uin.clone();
                    let known = tokio::task::spawn_blocking(move || {
                        crate::chat::load_threads_cache_for(&uin_bg)
                    })
                    .await
                    .unwrap_or_default();
                    if let Some(wtx) = WORKER_TX.get() {
                        let _ = wtx.send(WorkerCmd::SyncPhoneMessages {
                            threads: known,
                            send_phone_prompt: false,
                        });
                    }
                }
            }
            crate::chat::MobileSyncControlEvent::WaitingConfirmOnPhone { sync_id } => {
                if !sync_id.is_empty()
                    && crate::history_sync::active_v2_sync_id().as_deref() != Some(sync_id.as_str())
                {
                    crate::logger::log_sync(&format!(
                        "bỏ qua WaitingConfirmOnPhone session cũ: sync={sync_id}"
                    ));
                    continue;
                }
                let note =
                    "📲 Đang chờ bạn bấm 'Đồng bộ' trên màn hình Zalo điện thoại…".to_string();
                crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                let _ = gui_tx.send(GuiEvent::StatusUpdate(note));
                ctx.request_repaint();
            }
            crate::chat::MobileSyncControlEvent::MobileBusyRestoring => {
                let note = if trigger_sync_on_login {
                    "⚠️ Điện thoại đang bận sao lưu/khôi phục phiên trước — hãy mở Zalo trên điện thoại xác nhận hoặc thử lại sau ít phút".to_string()
                } else {
                    "⏳ Điện thoại đang nén và chuẩn bị dữ liệu tin nhắn…".to_string()
                };
                crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                let _ = gui_tx.send(GuiEvent::StatusUpdate(note));
                ctx.request_repaint();
            }
            crate::chat::MobileSyncControlEvent::UserConfirmed => {
                let note = "📲 Điện thoại đã xác nhận đồng bộ — đang nén và đóng gói tin nhắn…"
                    .to_string();
                crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                let _ = gui_tx.send(GuiEvent::StatusUpdate(note));
                ctx.request_repaint();
            }
            crate::chat::MobileSyncControlEvent::UserRejected => {
                let note = "⚠️ Bạn đã từ chối yêu cầu đồng bộ tin nhắn trên điện thoại".to_string();
                crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                let _ = gui_tx.send(GuiEvent::StatusUpdate(note));
                ctx.request_repaint();
            }
            crate::chat::MobileSyncControlEvent::BackupReady {
                url,
                file_name,
                encrypted_key,
                ..
            } => {
                if !crate::history_sync::mark_backup_url_seen(&url) {
                    crate::logger::log_sync(&format!("bỏ qua BackupReady trùng: {file_name}"));
                    continue;
                }
                let status_dl =
                    format!("📥 Đang tải và giải mã gói đồng bộ tin nhắn ({file_name})…");
                crate::history_sync::set_last_mobile_sync_status(Some(status_dl.clone()));
                let _ = gui_tx.send(GuiEvent::StatusUpdate(status_dl));
                ctx.request_repaint();

                match crate::history_sync::import_mobile_backup_container(&s, &url, &encrypted_key)
                    .await
                {
                    Ok(count) => {
                        let total = crate::history_sync::add_sync_v2_imported_count(count);
                        let note = format!("🎉 Đã giải mã & đồng bộ thành công {total} tin nhắn từ điện thoại vào ứng dụng!");
                        crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                        if session_matches_active(&s) {
                            let _ = gui_tx.send(GuiEvent::StatusUpdate(note));
                            let uin_bg = uin.clone();
                            let updated = tokio::task::spawn_blocking(move || {
                                crate::chat::load_threads_cache_for(&uin_bg)
                            })
                            .await
                            .unwrap_or_default();
                            let _ = gui_tx.send(GuiEvent::ThreadsUpdated(updated));
                        }
                    }
                    Err(e) => {
                        let err_note =
                            format!("⚠️ Không thể giải mã gói đồng bộ ({file_name}): {e}");
                        crate::history_sync::set_last_mobile_sync_status(Some(err_note.clone()));
                        if session_matches_active(&s) {
                            let _ = gui_tx.send(GuiEvent::StatusUpdate(err_note));
                        }
                    }
                }
                ctx.request_repaint();
            }
            crate::chat::MobileSyncControlEvent::SyncV2Batch {
                url,
                sync_id,
                batch_type,
                is_last,
            } => {
                if crate::history_sync::active_v2_sync_id().as_deref() != Some(sync_id.as_str()) {
                    // Send `cmd 591` (OutDated) at most once per stale session; replayed `603_1`
                    // batches would otherwise flood the socket with duplicate dispose frames.
                    if crate::history_sync::mark_stale_sync_v2_disposed(&sync_id) {
                        crate::logger::log_sync(&format!(
                            "bỏ qua + dọn 591 batch cũ: sync={} type={}",
                            sync_id, batch_type
                        ));
                        crate::socket::send_sync_ack_delete(
                            &sync_id,
                            crate::socket::SYNC_DISPOSE_OUTDATED,
                        );
                    }
                    continue;
                }

                if !crate::history_sync::mark_sync_v2_batch_seen(&sync_id, batch_type, &url) {
                    crate::logger::log_sync(&format!(
                        "bỏ qua batch trùng: sync={} type={}",
                        sync_id, batch_type
                    ));
                    continue;
                }

                if batch_type == 2 {
                    let _guard = crate::history_sync::sync_v2_batch_lock().lock().await;
                    let note = "📥 Đang giải mã thông tin phiên đồng bộ từ điện thoại…".to_string();
                    crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                    let _ = gui_tx.send(GuiEvent::StatusUpdate(note));
                    ctx.request_repaint();
                    crate::logger::log_sync(&format!("batch meta về: sync={}", sync_id));
                    match crate::history_sync::import_sync_v2_meta(&s, &url).await {
                        Ok(meta) => {
                            crate::history_sync::record_sync_v2_session(&sync_id, &meta.session_id);
                            crate::logger::log_sync(&format!(
                                "meta OK: sync={} session={}",
                                sync_id, meta.session_id
                            ));
                            let pending =
                                crate::history_sync::drain_pending_sync_v2_batches(&sync_id);
                            if pending.is_empty() {
                                let ok_note = "📲 Đã giải mã thông tin phiên từ điện thoại — đang chờ gói tin nhắn…".to_string();
                                crate::history_sync::set_last_mobile_sync_status(Some(
                                    ok_note.clone(),
                                ));
                                let _ = gui_tx.send(GuiEvent::StatusUpdate(ok_note));
                            } else {
                                let pending_len = pending.len();
                                crate::logger::log_sync(&format!(
                                    "meta OK -> giải mã {pending_len} batch msg đã xếp hàng: sync={sync_id}"
                                ));
                                let mut drain_inflight =
                                    Some(crate::history_sync::SyncV2InflightGuard::enter());
                                for (idx, (pending_url, pending_is_last)) in
                                    pending.into_iter().enumerate()
                                {
                                    let tail_guard = if idx + 1 == pending_len {
                                        drain_inflight.take()
                                    } else {
                                        None
                                    };
                                    process_sync_v2_msg_batch(
                                        &s,
                                        &uin,
                                        &sync_id,
                                        &pending_url,
                                        pending_is_last,
                                        &gui_tx,
                                        &ctx,
                                        tail_guard,
                                    )
                                    .await;
                                }
                            }
                        }
                        Err(e) => {
                            let err = format!("⚠️ Lỗi giải mã phiên Sync v2 ({sync_id}): {e}");
                            crate::logger::log_sync(&format!(
                                "meta FAIL: sync={} err={}",
                                sync_id, e
                            ));
                            crate::history_sync::set_last_mobile_sync_status(Some(err.clone()));
                            let _ = gui_tx.send(GuiEvent::StatusUpdate(err));
                        }
                    }
                    ctx.request_repaint();
                } else if batch_type == 1 {
                    let inflight = crate::history_sync::SyncV2InflightGuard::enter();
                    let _guard = crate::history_sync::sync_v2_batch_lock().lock().await;
                    if !crate::history_sync::has_sync_v2_session(&sync_id) {
                        let queued = crate::history_sync::enqueue_pending_sync_v2_batch(
                            &sync_id, &url, is_last,
                        );
                        crate::logger::log_sync(&format!(
                            "batch msg xếp hàng chờ meta: sync={} queued={} last={}",
                            sync_id, queued, is_last
                        ));
                        let wait_note = format!(
                            "⏳ Đã nhận {queued} gói tin nhắn từ điện thoại — đang chờ gói khóa phiên (metadata)…"
                        );
                        crate::history_sync::set_last_mobile_sync_status(Some(wait_note.clone()));
                        let _ = gui_tx.send(GuiEvent::StatusUpdate(wait_note));
                        ctx.request_repaint();
                        drop(inflight);
                        continue;
                    }
                    process_sync_v2_msg_batch(
                        &s,
                        &uin,
                        &sync_id,
                        &url,
                        is_last,
                        &gui_tx,
                        &ctx,
                        Some(inflight),
                    )
                    .await;
                } else {
                    crate::logger::log_sync(&format!(
                        "batch unknown type: sync={} type={} last={}",
                        sync_id, batch_type, is_last
                    ));
                }
            }
            crate::chat::MobileSyncControlEvent::SyncV2EmptyDone { sync_id } => {
                if !sync_id.is_empty()
                    && crate::history_sync::active_v2_sync_id().as_deref() != Some(sync_id.as_str())
                {
                    continue;
                }
                crate::logger::log_sync(&format!(
                    "sync v2 empty done (isLast=1, no url): sync={sync_id}"
                ));
                crate::history_sync::mark_sync_v2_last_seen();
                let fin =
                    "🎉 Đã đồng bộ thành công (không có tin nhắn mới cần tải thêm từ điện thoại)!"
                        .to_string();
                crate::history_sync::set_last_mobile_sync_status(Some(fin.clone()));
                let _ = gui_tx.send(GuiEvent::StatusUpdate(fin));
                ctx.request_repaint();
            }
            crate::chat::MobileSyncControlEvent::SyncV2MobileIdle { sync_id } => {
                if !sync_id.is_empty()
                    && crate::history_sync::active_v2_sync_id().as_deref() != Some(sync_id.as_str())
                {
                    continue;
                }
                let woke = if !sync_id.is_empty() {
                    crate::socket::send_mobile_wakeup(&sync_id)
                } else {
                    false
                };
                crate::logger::log_sync(&format!(
                    "phone idle (status=2): sync={sync_id} wakeup_592={woke}"
                ));
                let note = "📱 Zalo trên điện thoại đang tạm nghỉ (nền) — hãy giữ màn hình Zalo trên điện thoại mở để tiếp tục gửi tin nhắn…".to_string();
                crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                let _ = gui_tx.send(GuiEvent::StatusUpdate(note));
                ctx.request_repaint();
            }
            crate::chat::MobileSyncControlEvent::SyncV1Status {
                pc_name,
                public_key,
                status,
            } => {
                use crate::chat::MobileSyncV1Status;

                if !crate::history_sync::PHONE_SYNC_V1_REQUESTED
                    .load(std::sync::atomic::Ordering::Acquire)
                    || pc_name != s.computer_name
                    || crate::history_sync::get_sync_public_key().as_deref()
                        != Some(public_key.as_str())
                {
                    continue;
                }
                crate::logger::log_sync(&format!("V1 phone status: {status:?}"));
                if let MobileSyncV1Status::Failed(code) = status {
                    let note = format!("⚠️ Lỗi đồng bộ V1 từ điện thoại (mã {code})");
                    crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                    let _ = gui_tx.send(GuiEvent::StatusUpdate(note));
                    ctx.request_repaint();
                }
            }
            crate::chat::MobileSyncControlEvent::SyncV2Error {
                sync_id,
                err,
                message,
                is_last,
            } => {
                if !sync_id.is_empty()
                    && crate::history_sync::active_v2_sync_id().as_deref() != Some(sync_id.as_str())
                {
                    crate::logger::log_sync(&format!(
                        "bỏ qua SyncV2Error session cũ: sync={sync_id} err={err} last={is_last}"
                    ));
                    continue;
                }
                // Unscoped V2 errors must not overwrite UI status when
                // no phone sync is active so they do not overwrite the UI status on reconnect.
                if sync_id.is_empty()
                    && !crate::history_sync::PHONE_SYNC_RUNNING
                        .load(std::sync::atomic::Ordering::Relaxed)
                {
                    continue;
                }
                crate::logger::log_sync(&format!(
                    "sync v2 error: sync={sync_id} err={err} last={is_last} msg={message}"
                ));
                let total = crate::history_sync::sync_v2_imported_count();
                let note = if !is_last {
                    // Cảnh báo cục bộ 1 phân vùng (vd OA `errorCode: 502`, `isLast: 0`):
                    // không đặt chữ "Lỗi" để tiến trình đồng bộ tiếp tục chờ các batch thật phía sau.
                    format!(
                        "⏳ Điện thoại bỏ qua 1 phân vùng (mã {err}) — đang tiếp tục nhận các gói tin còn lại…"
                    )
                } else if total > 0 {
                    format!(
                        "🎉 Đã giải mã & đồng bộ thành công {total} tin nhắn từ điện thoại vào ứng dụng!"
                    )
                } else {
                    format!("⚠️ Lỗi đồng bộ từ điện thoại (mã {err}): {message}")
                };
                crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                let _ = gui_tx.send(GuiEvent::StatusUpdate(note));
                ctx.request_repaint();
            }
        }
    }
}

/// Monotonic generation counter bumped whenever poll cursors are reset or a new login starts.
static POLL_RESET_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Increment and return the current poll-cursor reset generation.
fn bump_poll_reset_epoch() -> u64 {
    POLL_RESET_EPOCH
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        .wrapping_add(1)
}

/// Return the current poll-cursor reset generation.
fn current_poll_reset_epoch() -> u64 {
    POLL_RESET_EPOCH.load(std::sync::atomic::Ordering::SeqCst)
}

static QR_COOLDOWN_UNTIL: std::sync::OnceLock<std::sync::Mutex<Option<std::time::Instant>>> =
    std::sync::OnceLock::new();

fn qr_cooldown_remaining_secs() -> Option<u64> {
    let lock = QR_COOLDOWN_UNTIL.get_or_init(|| std::sync::Mutex::new(None));
    let mut guard = lock.lock().ok()?;
    let until = (*guard)?;
    let now = std::time::Instant::now();
    if until > now {
        Some((until - now).as_secs().max(1))
    } else {
        *guard = None;
        None
    }
}

fn set_qr_cooldown(secs: u64) {
    let lock = QR_COOLDOWN_UNTIL.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        *guard = Some(std::time::Instant::now() + std::time::Duration::from_secs(secs.max(1)));
    }
}

fn build_qr_color_image(q: &crate::qr::QrLogin) -> Option<egui::ColorImage> {
    if let Some(payload) = q.payload() {
        if let Ok(code) = qrcode::QrCode::new(payload.as_bytes()) {
            let w = code.width();
            let quiet_zone = 4;
            let total_w = w + quiet_zone * 2;
            let mut pixels = Vec::with_capacity(total_w * total_w * 4);
            for y in 0..total_w {
                for x in 0..total_w {
                    let in_qr = x >= quiet_zone
                        && x < quiet_zone + w
                        && y >= quiet_zone
                        && y < quiet_zone + w;
                    let dark =
                        in_qr && (code[(x - quiet_zone, y - quiet_zone)] == qrcode::Color::Dark);
                    let c = if dark {
                        [15, 23, 42, 255]
                    } else {
                        [255, 255, 255, 255]
                    };
                    pixels.extend_from_slice(&c);
                }
            }
            return Some(egui::ColorImage::from_rgba_unmultiplied(
                [total_w, total_w],
                &pixels,
            ));
        }
    }
    if let Some(b64_raw) = q.base64_png.as_deref() {
        use base64::{engine::general_purpose::STANDARD as B64, Engine};
        let b64 = b64_raw
            .trim()
            .strip_prefix("data:image/png;base64,")
            .unwrap_or(b64_raw.trim());
        if let Ok(bytes) = B64.decode(b64) {
            if let Ok(dyn_img) = image::load_from_memory(&bytes) {
                let rgba = dyn_img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                return Some(egui::ColorImage::from_rgba_unmultiplied(
                    size,
                    rgba.as_raw(),
                ));
            }
        }
    }
    None
}

pub(super) fn extract_msg_id(resp: &serde_json::Value) -> String {
    resp.get("data")
        .and_then(|d| d.get("msgId"))
        .and_then(|v| match v {
            serde_json::Value::String(s) => Some(s.clone()),
            serde_json::Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .unwrap_or_default()
}

pub(super) fn resp_error_code(resp: &serde_json::Value) -> Option<i64> {
    resp.get("error_code")
        .and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        })
        .filter(|c| *c != 0)
}

/// Fetch `/api/social/profile/getmute`, merge into `threads`, and emit `MuteSnapshotSynced`
/// only when `getmute` succeeds (`error_code == 0`) for the currently active account.
pub(super) async fn sync_mute_snapshot_for_session(
    s: &Session,
    threads: &mut [crate::chat::Thread],
    gui_tx: &GuiTx,
) {
    if let Ok(mute_resp) = crate::chat::get_mute_conversations(s).await {
        if resp_error_code(&mute_resp).is_none() {
            crate::unread::merge_mute_metadata(threads, &mute_resp);
            if session_matches_active(s) {
                if let Some(mute_map) =
                    crate::unread::extract_mute_map(&mute_resp, crate::login::unix_now())
                {
                    let _ = gui_tx.send(GuiEvent::MuteSnapshotSynced(mute_map));
                }
            }
        }
    }
}

/// Dirty flags so 2-second scheduler and reminder loops perform zero SQLite reads when idle.
static SCHED_DUE_DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static REMINDER_DUE_DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn decode_sticker_color_image(key: &str, bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut dyn_img = image::load_from_memory(bytes).ok()?;
    let max_dim = target_decode_max_dim(key);
    if dyn_img.width() > max_dim || dyn_img.height() > max_dim {
        dyn_img = dyn_img.thumbnail(max_dim, max_dim);
    }
    let rgba = dyn_img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let pixels = rgba.as_flat_samples();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        pixels.as_slice(),
    ))
}

/// Immediately decode any disk-cached sticker thumbnails (`<media cache>/stk_{cid}_{sid}.png`)
/// and push `GuiEvent::StickerImageReady` *before* sending sticker list metadata, returning any
/// missing `(key, url, cache_path)` entries for concurrent network prefetching.
pub(super) fn preload_disk_sticker_thumbnails(
    items: &[crate::chat::StickerItem],
    gui_tx: &GuiTx,
    limit: usize,
) -> Vec<(String, String, std::path::PathBuf)> {
    let cache_dir = crate::account_manager::ensure_media_cache_dir();

    let mut missing = Vec::new();
    for item in items.iter().take(limit) {
        let key = format!("stk_{}_{}", item.cate_id, item.sticker_id);
        let cache_path = cache_dir.join(format!("{key}.png"));
        if let Ok(disk_bytes) = std::fs::read(&cache_path) {
            if let Some(color_img) = decode_sticker_color_image(&key, &disk_bytes) {
                let _ = gui_tx.send(GuiEvent::StickerImageReady {
                    key,
                    image: color_img,
                });
                continue;
            } else {
                let _ = std::fs::remove_file(&cache_path);
            }
        }
        let url = crate::endpoints::sticker_thumb_url(item.cate_id, item.sticker_id);
        missing.push((key, url, cache_path));
    }
    missing
}

/// Concurrently download, cache, and decode missing sticker thumbnails so the popover and search
/// grid render smoothly without waiting for frame-by-frame lazy requests.
async fn prefetch_missing_sticker_thumbnails(
    http: &reqwest::Client,
    missing: Vec<(String, String, std::path::PathBuf)>,
    gui_tx: &GuiTx,
    egui_ctx: &egui::Context,
) {
    if missing.is_empty() {
        return;
    }
    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(8));
    let futs = missing.into_iter().map(|(key, url, cache_path)| {
        let client = http.clone();
        let tx = gui_tx.clone();
        let ctx = egui_ctx.clone();
        let sem = sem.clone();
        async move {
            let Ok(_permit) = sem.acquire_owned().await else {
                return;
            };
            if crate::endpoints::validate_public_http_url(&url).is_err() {
                return;
            }
            if let Ok(resp) = client
                .get(&url)
                .timeout(std::time::Duration::from_secs(12))
                .send()
                .await
            {
                if let Ok(vec) =
                    crate::endpoints::read_response_bytes_capped(resp, 16 * 1024 * 1024).await
                {
                    let cache_clone = cache_path.clone();
                    let key_decode = key.clone();
                    let decoded = tokio::task::spawn_blocking(move || {
                        let color_img = decode_sticker_color_image(&key_decode, &vec)?;
                        let _ = std::fs::write(&cache_clone, &vec);
                        Some(color_img)
                    })
                    .await
                    .ok()
                    .flatten();
                    if let Some(color_img) = decoded {
                        let _ = tx.send(GuiEvent::StickerImageReady {
                            key,
                            image: color_img,
                        });
                        ctx.request_repaint();
                    }
                }
            }
        }
    });
    futures_util::future::join_all(futs).await;
}

/// Abort any in-flight QR or password login background task.
fn abort_pending_login_tasks(
    current_qr_task: &mut Option<tokio::task::JoinHandle<()>>,
    current_password_task: &mut Option<tokio::task::JoinHandle<()>>,
) {
    if let Some(task) = current_qr_task.take() {
        task.abort();
    }
    if let Some(task) = current_password_task.take() {
        task.abort();
    }
}

/// Clear in-memory thread caches, history sync state, and legacy root caches under `data_dir`.
fn clear_thread_and_legacy_caches_in(data_dir: &std::path::Path) {
    if let Ok(mut kt) = KNOWN_THREADS.lock() {
        kt.clear();
    }
    crate::history_sync::reset_for_account_switch();
    crate::account_manager::remove_legacy_shared_caches_in(data_dir);
}

/// Clear in-memory thread caches, history sync state, legacy root caches, and poll cursors.
async fn reset_poll_and_thread_caches(
    poll_state: &tokio::sync::Mutex<crate::chat::PollState>,
    ctrl_poll_state: &tokio::sync::Mutex<crate::call::CtrlPollState>,
) {
    clear_thread_and_legacy_caches_in(std::path::Path::new("."));
    bump_poll_reset_epoch();
    {
        let mut ps = poll_state.lock().await;
        *ps = crate::chat::PollState::default();
    }
    {
        let mut cps = ctrl_poll_state.lock().await;
        *cps = crate::call::CtrlPollState::default();
    }
}

/// Reset worker session state, cached thread lists, legacy root caches, and poll cursors.
async fn reset_worker_session_state(
    session: &tokio::sync::Mutex<Session>,
    poll_state: &tokio::sync::Mutex<crate::chat::PollState>,
    ctrl_poll_state: &tokio::sync::Mutex<crate::call::CtrlPollState>,
) {
    {
        let mut s = session.lock().await;
        s.logout();
    }
    reset_poll_and_thread_caches(poll_state, ctrl_poll_state).await;
}

/// Clear call session, caches, active identity, memory session, and disk credentials under
/// `data_dir`, then emit `GuiEvent::ForgotLockSignedOut` immediately without waiting on
/// 35-second HTTP long-poll mutexes.
#[allow(clippy::too_many_arguments)]
async fn forget_lock_and_sign_out_all_in(
    data_dir: &std::path::Path,
    current_qr_task: &mut Option<tokio::task::JoinHandle<()>>,
    current_password_task: &mut Option<tokio::task::JoinHandle<()>>,
    call_bridge: &crate::call::CallBridge,
    session: &tokio::sync::Mutex<Session>,
    poll_state: &std::sync::Arc<tokio::sync::Mutex<crate::chat::PollState>>,
    ctrl_poll_state: &std::sync::Arc<tokio::sync::Mutex<crate::call::CtrlPollState>>,
    gui_tx: &GuiTx,
    egui_ctx: &egui::Context,
) {
    QR_LOGIN_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
    abort_pending_login_tasks(current_qr_task, current_password_task);
    clear_thread_and_legacy_caches_in(data_dir);
    call_bridge.end_call();
    crate::account_manager::set_active_uin("");
    {
        let mut s = session.lock().await;
        s.logout();
    }
    let _ = crate::account_manager::wipe_all_saved_session_credentials_in(data_dir);
    crate::background_accounts::request_reconcile();

    let reset_epoch = bump_poll_reset_epoch();
    let poll_cleared = if let Ok(mut ps) = poll_state.try_lock() {
        *ps = crate::chat::PollState::default();
        true
    } else {
        false
    };
    let ctrl_cleared = if let Ok(mut cps) = ctrl_poll_state.try_lock() {
        *cps = crate::call::CtrlPollState::default();
        true
    } else {
        false
    };
    if !poll_cleared || !ctrl_cleared {
        let poll_clone = std::sync::Arc::clone(poll_state);
        let ctrl_clone = std::sync::Arc::clone(ctrl_poll_state);
        tokio::spawn(async move {
            if !poll_cleared {
                let mut ps = poll_clone.lock().await;
                if current_poll_reset_epoch() == reset_epoch {
                    *ps = crate::chat::PollState::default();
                }
            }
            if !ctrl_cleared {
                let mut cps = ctrl_clone.lock().await;
                if current_poll_reset_epoch() == reset_epoch {
                    *cps = crate::call::CtrlPollState::default();
                }
            }
        });
    }

    let _ = gui_tx.send(GuiEvent::ForgotLockSignedOut);
    egui_ctx.request_repaint();
}

/// Clear active call, caches, identity, in-memory session, and disk credentials, then emit
/// `GuiEvent::ForgotLockSignedOut` without blocking behind long-poll mutexes.
#[allow(clippy::too_many_arguments)]
async fn forget_lock_and_sign_out_all(
    current_qr_task: &mut Option<tokio::task::JoinHandle<()>>,
    current_password_task: &mut Option<tokio::task::JoinHandle<()>>,
    call_bridge: &crate::call::CallBridge,
    session: &tokio::sync::Mutex<Session>,
    poll_state: &std::sync::Arc<tokio::sync::Mutex<crate::chat::PollState>>,
    ctrl_poll_state: &std::sync::Arc<tokio::sync::Mutex<crate::call::CtrlPollState>>,
    gui_tx: &GuiTx,
    egui_ctx: &egui::Context,
) {
    forget_lock_and_sign_out_all_in(
        std::path::Path::new("."),
        current_qr_task,
        current_password_task,
        call_bridge,
        session,
        poll_state,
        ctrl_poll_state,
        gui_tx,
        egui_ctx,
    )
    .await;
}

pub(super) fn spawn_session_worker(session: Session, gui_tx: GuiTx, egui_ctx: egui::Context) {
    let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel::<WorkerCmd>();
    let _ = WORKER_TX.set(cmd_tx);
    start_settings_writer(&gui_tx);

    let session = std::sync::Arc::new(tokio::sync::Mutex::new(session));
    let poll_state =
        std::sync::Arc::new(tokio::sync::Mutex::new(crate::chat::PollState::default()));
    let ctrl_poll_state = std::sync::Arc::new(tokio::sync::Mutex::new(
        crate::call::CtrlPollState::default(),
    ));
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let gui_tx_spawn_err = gui_tx.clone();
    if let Err(err) = std::thread::Builder::new()
        .name("zalo-worker".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(err) => {
                    let _ = gui_tx.send(GuiEvent::StatusUpdate(format!(
                        "Không thể khởi tạo runtime nền: {err}"
                    )));
                    return;
                }
            };

            rt.block_on(async move {
                {
                    let s = session.lock().await.clone();
                    if let Some(li) = s.login.as_ref() {
                        if !li.uin.is_empty() {
                            crate::account_manager::set_active_uin(&li.uin);
                        }
                    }
                    let _ = crate::login::get_server_info(&s).await;
                }
                // Message poll timer (HTTP `lp_chat` fallback). Match Zalo PC native behavior:
                // when the real-time `zpw_ws` WebSocket is connected & authenticated, let WS
                // carry live/offline pushes instead of hammering HTTP `lp_chat` every 1.2 s.
                {
                    let mut sd = shutdown_rx.clone();
                    tokio::spawn(async move {
                        let mut tick = tokio::time::interval(Duration::from_millis(1200));
                        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                        loop {
                            tokio::select! {
                                _ = sd.changed() => break,
                                _ = tick.tick() => {}
                            }
                            if crate::socket::is_connected() {
                                continue;
                            }
                            let known_threads =
                                KNOWN_THREADS.lock().map(|k| k.clone()).unwrap_or_default();
                            if let Some(tx) = WORKER_TX.get() {
                                let _ = tx.send(WorkerCmd::PollMessages { known_threads });
                            }
                        }
                    });
                }

                // Scheduled messages worker (#38) + optional HTTP REST API server (#35)
                if let Ok(port_str) = std::env::var("CTDOZLITE_API_PORT") {
                    if let Ok(port) = port_str.parse::<u16>() {
                        if port > 0 {
                            let s_api = session.clone();
                            tokio::spawn(async move {
                                let _ = crate::api_mcp::run_local_http_server(
                                    s_api,
                                    port,
                                    String::new(),
                                )
                                .await;
                            });
                        }
                    }
                }
                {
                    // Prune accumulated disk media caches asynchronously once shortly after worker startup.
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(6)).await;
                        let _ = tokio::task::spawn_blocking(|| {
                            let cache_dir = crate::account_manager::media_cache_dir();
                            crate::media_resources::prune_directory_to_budget(
                                &cache_dir,
                                crate::media_resources::DISK_BUDGET,
                            );
                        })
                        .await;
                    });
                }
                {
                    let s_sched = session.clone();
                    let gui_tx_sched = gui_tx.clone();
                    let ctx_sched = egui_ctx.clone();
                    let mut sd = shutdown_rx.clone();
                    let api_server_enabled = std::env::var("CTDOZLITE_API_PORT")
                        .ok()
                        .and_then(|p| p.parse::<u16>().ok())
                        .is_some_and(|p| p > 0);
                    tokio::spawn(async move {
                        let mut tick = tokio::time::interval(Duration::from_secs(2));
                        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                        let mut recovered_dbs = std::collections::HashSet::<String>::new();
                        let mut cached_uin = String::new();
                        let mut next_due_ts: Option<i64> = None;
                        loop {
                            tokio::select! {
                                _ = sd.changed() => break,
                                _ = tick.tick() => {}
                            }
                            let cur_uin = crate::account_manager::active_uin();
                            if cur_uin.is_empty() {
                                continue;
                            }
                            let uin_changed = cur_uin != cached_uin;
                            let dirty = SCHED_DUE_DIRTY
                                .swap(false, std::sync::atomic::Ordering::AcqRel);
                            let now_ts = crate::login::unix_now();
                            let due_reached = next_due_ts.is_some_and(|due| now_ts >= due);
                            if !api_server_enabled && !uin_changed && !dirty && !due_reached {
                                continue;
                            }
                            cached_uin = cur_uin.clone();
                            let db_path = crate::store::db_path_for_account(&cur_uin);
                            let need_recover = recovered_dbs.insert(db_path.clone());
                            let db_for_claim = db_path.clone();
                            let (recovered, due, next_due) = tokio::task::spawn_blocking(move || {
                                let rec = if need_recover {
                                    crate::scheduler::recover_stale_sending_messages(&db_for_claim)
                                        .unwrap_or(0)
                                        > 0
                                } else {
                                    false
                                };
                                let due = crate::scheduler::claim_due_scheduled_messages(
                                    &db_for_claim,
                                    now_ts,
                                )
                                .unwrap_or_default();
                                let next_due = crate::store::MessageStore::open(&db_for_claim)
                                    .ok()
                                    .and_then(|st| st.next_due_scheduled_ts());
                                (rec, due, next_due)
                            })
                            .await
                            .unwrap_or((false, Vec::new(), None));
                            next_due_ts = next_due;
                            if recovered {
                                let _ = gui_tx_sched.send(GuiEvent::ScheduledListUpdated);
                                ctx_sched.request_repaint();
                            }
                            if due.is_empty() {
                                continue;
                            }
                            let s = s_sched.lock().await.clone();
                            if s.login.is_none() || !session_matches_active(&s) {
                                let db_fail = db_path.clone();
                                let _ = tokio::task::spawn_blocking(move || {
                                    for item in due {
                                        let _ = crate::scheduler::mark_scheduled_failed(
                                            &db_fail,
                                            item.id,
                                            "Chưa đăng nhập phiên Zalo",
                                        );
                                    }
                                })
                                .await;
                                let _ = gui_tx_sched.send(GuiEvent::ScheduledListUpdated);
                                ctx_sched.request_repaint();
                                continue;
                            }
                            for item in due {
                                let client_id = crate::chat::next_client_message_id();
                                let send_res = if item.is_group {
                                    crate::chat::send_group_message_with_client_id(&s, &item.thread_id, &item.text, client_id)
                                        .await
                                } else {
                                    crate::chat::send_message_with_client_id(&s, &item.thread_id, &item.text, client_id).await
                                };
                                let db_upd = db_path.clone();
                                match send_res {
                                    Ok(resp) => {
                                        if let Some(code) = resp_error_code(&resp) {
                                            let _ = tokio::task::spawn_blocking(move || {
                                                let _ = crate::scheduler::mark_scheduled_failed(
                                                    &db_upd,
                                                    item.id,
                                                    &format!("Mã lỗi Zalo {code}"),
                                                );
                                            })
                                            .await;
                                        } else {
                                            let msg_id = extract_msg_id(&resp);
                                            let _ = tokio::task::spawn_blocking(move || {
                                                let _ = crate::scheduler::mark_scheduled_sent(
                                                    &db_upd,
                                                    item.id,
                                                );
                                            })
                                            .await;
                                            let _ = gui_tx_sched.send(GuiEvent::MessageSent {
                                                client_message_id: client_id.to_string(),
                                                thread_id: item.thread_id.clone(),
                                                text: item.text.clone(),
                                                msg_id,
                                            });
                                        }
                                    }
                                    Err(e) => {
                                        let err_s = e.to_string();
                                        let _ = tokio::task::spawn_blocking(move || {
                                            let _ = crate::scheduler::mark_scheduled_failed(
                                                &db_upd,
                                                item.id,
                                                &err_s,
                                            );
                                        })
                                        .await;
                                    }
                                }
                            }
                            let _ = gui_tx_sched.send(GuiEvent::ScheduledListUpdated);
                            ctx_sched.request_repaint();
                        }
                    });
                }
                {
                    // Vanish sweep (tin nhắn tự xoá local-only): nhịp tick 2s riêng.
                    // RẺ: early-return ngay khi `VANISH_THREADS` rỗng (cache memory, không
                    // query DB mỗi tick). Chỉ thread có vanish mới đọc SQLite + gửi event.
                    let gui_tx_vanish = gui_tx.clone();
                    let ctx_vanish = egui_ctx.clone();
                    tokio::spawn(async move {
                        let mut tick = tokio::time::interval(Duration::from_secs(2));
                        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                        loop {
                            tick.tick().await;
                            let cur_uin = crate::account_manager::active_uin();
                            if cur_uin.is_empty() {
                                continue;
                            }
                            let watch: Vec<String> = VANISH_THREADS
                                .lock()
                                .map(|v| v.clone())
                                .unwrap_or_default();
                            if watch.is_empty() {
                                continue;
                            }
                            let db_path = crate::store::db_path_for_account(&cur_uin);
                            let now_ms = crate::login::unix_now().saturating_mul(1000);
                            let swept: Vec<(String, Vec<String>)> =
                                tokio::task::spawn_blocking(move || {
                                    let mut out = Vec::new();
                                    let Ok(store) =
                                        crate::store::MessageStore::open(&db_path)
                                    else {
                                        return out;
                                    };
                                    for tid in watch {
                                        let Ok(msgs) = store.messages_for(&tid, 500) else {
                                            continue;
                                        };
                                        if msgs.is_empty() {
                                            continue;
                                        }
                                        let Some((dur, start)) =
                                            store.load_thread_vanish(&tid)
                                        else {
                                            continue;
                                        };
                                        let setting = crate::chat::VanishSetting {
                                            duration_sec: dur,
                                            started_at_sec: start,
                                        };
                                        let dur_ms = dur.saturating_mul(1000);
                                        let start_ms = start.saturating_mul(1000);
                                        let mut expired_ids = Vec::new();
                                        for sm in msgs {
                                            // Tombstone đã persist (text + marker): bỏ qua,
                                            // không gửi event lại mỗi 2s (#1908).
                                            if sm.text.trim()
                                                == crate::chat::VANISH_EXPIRED_TEXT
                                                || sm.raw_json.trim()
                                                    == crate::store::VANISH_TOMBSTONE_JSON
                                            {
                                                continue;
                                            }
                                            let ts =
                                                crate::clock::normalize_ts_ms(sm.ts);
                                            if ts < start_ms {
                                                continue;
                                            }
                                            if now_ms.saturating_sub(ts) >= dur_ms
                                                && setting.is_expired(ts, now_ms)
                                            {
                                                expired_ids.push(sm.msg_id.clone());
                                            }
                                        }
                                        if !expired_ids.is_empty() {
                                            out.push((tid, expired_ids));
                                        }
                                    }
                                    out
                                })
                                .await
                                .unwrap_or_default();
                            if swept.is_empty() {
                                continue;
                            }
                            for (tid, ids) in swept {
                                let _ = gui_tx_vanish.send(GuiEvent::VanishExpired {
                                    thread_id: tid,
                                    expired_ids: ids,
                                });
                            }
                            ctx_vanish.request_repaint();
                        }
                    });
                }
                {
                    // Reminder tick (WaveA1): idle-gated via REMINDER_DUE_DIRTY & next_due_ts.
                    let gui_tx_rem = gui_tx.clone();
                    let ctx_rem = egui_ctx.clone();
                    let mut sd = shutdown_rx.clone();
                    tokio::spawn(async move {
                        let mut tick = tokio::time::interval(Duration::from_secs(2));
                        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                        let mut cached_uin = String::new();
                        let mut next_due_sec: Option<i64> = None;
                        loop {
                            tokio::select! {
                                _ = sd.changed() => break,
                                _ = tick.tick() => {}
                            }
                            let cur_uin = crate::account_manager::active_uin();
                            if cur_uin.is_empty() {
                                continue;
                            }
                            let uin_changed = cur_uin != cached_uin;
                            let dirty = REMINDER_DUE_DIRTY
                                .swap(false, std::sync::atomic::Ordering::AcqRel);
                            let now_sec = crate::login::unix_now();
                            let due_reached = next_due_sec.is_some_and(|due| now_sec >= due);
                            if !uin_changed && !dirty && !due_reached {
                                continue;
                            }
                            cached_uin = cur_uin.clone();
                            let (due, due_saved, next_due): (
                                Vec<crate::store::ReminderItem>,
                                Vec<crate::store::SavedItem>,
                                Option<i64>,
                            ) = tokio::task::spawn_blocking(move || {
                                let mut out = Vec::new();
                                let mut saved = Vec::new();
                                let mut next_d = None;
                                let db = crate::store::db_path_for_account(&cur_uin);
                                if let Ok(mut store) = crate::store::MessageStore::open(&db) {
                                    out.extend(store.claim_due_reminders(now_sec));
                                    saved = store.due_saved_items(now_sec);
                                    next_d = store.next_due_reminder_or_saved_ts();
                                }
                                out.sort_by_key(|r| r.due_at);
                                (out, saved, next_d)
                            })
                            .await
                            .unwrap_or((Vec::new(), Vec::new(), None));
                            next_due_sec = next_due;
                            if !due.is_empty() {
                                let _ = gui_tx_rem.send(GuiEvent::ReminderDue(due));
                                ctx_rem.request_repaint();
                            }
                            if !due_saved.is_empty() {
                                let _ = gui_tx_rem.send(GuiEvent::DueSavedItems(due_saved));
                                ctx_rem.request_repaint();
                            }
                        }
                    });
                }
                {
                    // Script per-thread trigger on_interval: nhịp 60s, chỉ DB acc đang dùng.
                    // RẺ: mở DB 1 lần/tick, chỉ chạy script tới hạn; outbox drain qua SendMessage.
                    let gui_tx_script = gui_tx.clone();
                    let ctx_script = egui_ctx.clone();
                    tokio::spawn(async move {
                        let mut tick = tokio::time::interval(Duration::from_secs(60));
                        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                        loop {
                            tick.tick().await;
                            let login_uin = crate::account_manager::active_uin();
                            if login_uin.is_empty() {
                                continue;
                            }
                            let now_sec = crate::login::unix_now();
                            let due: Vec<(
                                String,
                                String,
                                Vec<crate::chat::Thread>,
                                Vec<crate::thread_script::ThreadScript>,
                            )> = tokio::task::spawn_blocking({
                                let login_uin = login_uin.clone();
                                move || {
                                    let mut out = Vec::new();
                                    // DB của acc đang dùng (per-acc path).
                                    let db = crate::store::db_path_for_account(&login_uin);
                                    {
                                        let store = match crate::store::MessageStore::open(&db) {
                                            Ok(s) => s,
                                            Err(_) => return out,
                                        };
                                        let enabled = store.all_enabled_scripts();
                                        if enabled.is_empty() {
                                            return out;
                                        }
                                        // RAM snapshot threads từ cache disk (không block UI).
                                        let threads = crate::chat::load_threads_cache_for(&login_uin);
                                        // Gom theo thread: chỉ script interval + tới hạn.
                                        let mut by_thread: std::collections::HashMap<
                                            String,
                                            Vec<crate::thread_script::ThreadScript>,
                                        > = std::collections::HashMap::new();
                                        for s in enabled {
                                            if let crate::thread_script::TriggerKind::OnInterval(
                                                every,
                                            ) = crate::thread_script::parse_trigger(
                                                &s.trigger,
                                                &s.trigger_arg,
                                            ) {
                                                let last: i64 = store
                                                    .thread_kv_get(
                                                        &s.thread_id,
                                                        &crate::thread_script::last_run_key(s.id),
                                                    )
                                                    .and_then(|v| v.parse().ok())
                                                    .unwrap_or(0);
                                                if crate::thread_script::interval_due(
                                                    last, every, now_sec,
                                                ) {
                                                    by_thread
                                                        .entry(s.thread_id.clone())
                                                        .or_default()
                                                        .push(s);
                                                }
                                            }
                                        }
                                        for (tid, scripts) in by_thread {
                                            out.push((db.clone(), tid, threads.clone(), scripts));
                                        }
                                    }
                                    out
                                }
                            })
                            .await
                            .unwrap_or_default();
                            for (db, tid, snapshot, scripts) in due {
                                let ev = crate::thread_script::ScriptEvent::interval();
                                for s in &scripts {
                                    match crate::thread_script::run_script(
                                        &db, &snapshot, &tid, s, &ev,
                                    ) {
                                        Ok(res) => {
                                            for o in res.outbox {
                                                if let Some(wtx) = WORKER_TX.get() {
                                                    let is_group = snapshot
                                                        .iter()
                                                        .find(|t| t.id == o.thread_id)
                                                        .map(|t| t.is_group)
                                                        .unwrap_or(false);
                                                    // Drain outbox qua SendMessage có sẵn.
                                                    let _ = wtx.send(WorkerCmd::SendMessage {
                                                        to_id: o.thread_id.clone(),
                                                        text: o.text.clone(),
                                                        is_group,
                                                    });
                                                }
                                            }
                                            for t in res.toasts {
                                                let _ = gui_tx_script.send(
                                                    GuiEvent::ScriptToast {
                                                        thread_id: tid.clone(),
                                                        message: t,
                                                    },
                                                );
                                            }
                                            let _ = gui_tx_script.send(
                                                GuiEvent::ScriptLogsUpdated { thread_id: tid.clone() },
                                            );
                                            ctx_script.request_repaint();
                                        }
                                        Err(e) => {
                                            crate::thread_script::persist_error_log(
                                                &db,
                                                &tid,
                                                &s.name,
                                                &e.to_string(),
                                            );
                                            let _ = gui_tx_script.send(
                                                GuiEvent::ScriptLogsUpdated { thread_id: tid.clone() },
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    });
                }
                {
                    let s_kw = session.clone();
                    let gui_tx_kw = gui_tx.clone();
                    let ctx_kw = egui_ctx.clone();
                    tokio::spawn(async move {
                        let s = s_kw.lock().await.clone();
                        if s.login.is_some() {
                            if let Some(tx) = WORKER_TX.get() {
                                let _ = tx.send(WorkerCmd::RefreshThreads);
                            }
                            if let Ok(kws) = crate::chat::fetch_sticker_suggest_keywords(&s).await {
                                if !kws.is_empty() {
                                    let _ = gui_tx_kw
                                        .send(GuiEvent::StickerSuggestKeywordsLoaded(kws));
                                    ctx_kw.request_repaint();
                                }
                            }
                        }
                    });
                }

                let call_sink: crate::call::CallEventSink = {
                    let tx = gui_tx.clone();
                    let ctx = egui_ctx.clone();
                    std::sync::Arc::new(move |ev| {
                        use crate::call::CallEvent;
                        use crate::media::MediaEvent;
                        match ev {
                            CallEvent::StateChanged(s) => {
                                let _ = tx.send(GuiEvent::CallStateChanged(s));
                            }
                            CallEvent::Rejected { code, reason } => {
                                let _ = tx.send(GuiEvent::CallRejected { code, reason });
                            }
                            CallEvent::IncomingCall {
                                call_id,
                                caller_id,
                                caller_name,
                                is_video,
                                is_group,
                            } => {
                                let _ = tx.send(GuiEvent::IncomingCall {
                                    call_id,
                                    caller_id,
                                    caller_name,
                                    is_video,
                                    is_group,
                                });
                            }
                            CallEvent::MessageSent {
                                client_message_id,
                                thread_id,
                                text,
                                msg_id,
                            } => {
                                let _ = tx.send(GuiEvent::MessageSent {
                                    client_message_id,
                                    thread_id,
                                    text,
                                    msg_id,
                                });
                            }
                            CallEvent::StatusUpdate(msg) => {
                                let _ = tx.send(GuiEvent::StatusUpdate(msg));
                            }
                            CallEvent::Media(MediaEvent::StatusUpdate(msg)) => {
                                let _ = tx.send(GuiEvent::StatusUpdate(msg));
                            }
                            CallEvent::Media(MediaEvent::VideoFrame {
                                key,
                                width,
                                height,
                                rgba,
                            }) => {
                                let image = egui::ColorImage::from_rgba_unmultiplied(
                                    [width, height],
                                    &rgba,
                                );
                                let _ = tx.send(GuiEvent::CallVideoFrame { key, image });
                            }
                            CallEvent::Media(MediaEvent::VideoFrameCleared(key)) => {
                                let _ = tx.send(GuiEvent::CallVideoCleared(key));
                            }
                            CallEvent::NotifyUi => {}
                        }
                        ctx.request_repaint();
                    })
                };
                let call_bridge =
                    std::sync::Arc::new(crate::call::CallBridge::spawn(session.clone(), call_sink));

                // 1) Real-time `zpw_ws` WebSocket loop for instant chat messages + VoIP events
                {
                    let s_ws = session.clone();
                    let cb = call_bridge.clone();
                    let gui_tx_ws = gui_tx.clone();
                    let ctx_ws = egui_ctx.clone();
                    tokio::spawn(async move {
                        let mut ws_rx: Option<
                            tokio::sync::mpsc::UnboundedReceiver<crate::socket::WsEvent>,
                        > = None;
                        let mut ws_sek = String::new();
                        let mut ws_uin = String::new();
                        loop {
                            let s_snap = s_ws.lock().await.clone();
                            if s_snap.login.is_some() {
                                let cur_sek = s_snap.zpw_sek.clone().unwrap_or_default();
                                let cur_uin = s_snap
                                    .login
                                    .as_ref()
                                    .map(|l| l.uin.as_str())
                                    .unwrap_or_default()
                                    .to_string();
                                if !cur_sek.is_empty()
                                    && (ws_rx.is_none() || ws_sek != cur_sek || ws_uin != cur_uin)
                                {
                                    ws_sek = cur_sek;
                                    ws_uin = cur_uin;
                                    ws_rx = Some(crate::socket::spawn(s_snap.clone()));
                                }
                                if let Some(rx) = ws_rx.as_mut() {
                                    match tokio::time::timeout(
                                        Duration::from_millis(1500),
                                        rx.recv(),
                                    )
                                    .await
                                    {
                                        Ok(Some(ev)) => {
                                            crate::reactions::trace_ws_payload(
                                                ev.cmd,
                                                ev.sub_cmd,
                                                &ev.payload,
                                            );
                                            let data_node = ev
                                                .payload
                                                .get("data")
                                                .unwrap_or(&ev.payload);
                                            for voip_ev in
                                                crate::call::extract_voip_controls(data_node)
                                            {
                                                cb.handle_control_event(voip_ev);
                                            }
                                            crate::chat::dispatch_file_done_controls(data_node);
                                            let mute_evs = crate::chat::extract_mute_controls(
                                                data_node,
                                                crate::login::unix_now(),
                                            );
                                            if !mute_evs.is_empty() {
                                                let _ = gui_tx_ws
                                                    .send(GuiEvent::MuteEventsReceived(mute_evs));
                                                ctx_ws.request_repaint();
                                            }
                                            let (typing_evs, seen_evs) =
                                                crate::chat::extract_typing_and_seen_controls(data_node);
                                            if !typing_evs.is_empty() {
                                                let _ = gui_tx_ws.send(GuiEvent::TypingEventsReceived(typing_evs));
                                                ctx_ws.request_repaint();
                                            }
                                            if !seen_evs.is_empty() {
                                                let _ = gui_tx_ws.send(GuiEvent::SeenEventsReceived(seen_evs));
                                                ctx_ws.request_repaint();
                                            }
                                            let react_evs =
                                                crate::reactions::parse_reaction_events(data_node);
                                            if !react_evs.is_empty() {
                                                let _ = gui_tx_ws
                                                    .send(GuiEvent::ReactionEventsReceived(react_evs));
                                                ctx_ws.request_repaint();
                                            }

                                            let sync_evs =
                                                crate::chat::extract_mobile_sync_controls(data_node);
                                            if !sync_evs.is_empty() {
                                                let s_sync = s_snap.clone();
                                                let gui_tx_sync = gui_tx_ws.clone();
                                                let ctx_sync = ctx_ws.clone();
                                                tokio::spawn(async move {
                                                    handle_mobile_sync_controls(
                                                        sync_evs,
                                                        s_sync,
                                                        gui_tx_sync,
                                                        ctx_sync,
                                                        true,
                                                    )
                                                    .await;
                                                });
                                            }
                                            if ev.is_chat_ish() {
                                                let mut ws_threads = Vec::new();
                                                if let Some(li) = s_snap.login.as_ref() {
                                                    if !li.send2me_id.is_empty() {
                                                        ws_threads.push(Thread {
                                                            presentation: Default::default(),
                                                            unread: Default::default(),
                                                            id: li.send2me_id.clone(),
                                                            name: "Cloud của tôi (Lưu trữ)"
                                                                .into(),
                                                            preview: String::new(),
                                                            time: String::new(),
                                                            avatar: None,
                                                            is_group: false,
                                                            messages: Vec::new(),
                                                            vanish: None,
                                                        });
                                                    }
                                                }
                                                if let Ok(known) = KNOWN_THREADS.lock() {
                                                    for (id, name, is_group) in known.iter() {
                                                        if !ws_threads.iter().any(|t| &t.id == id) {
                                                            ws_threads.push(Thread {
                                                                presentation: Default::default(),
                                                                unread: Default::default(),
                                                                id: id.clone(),
                                                                name: name.clone(),
                                                                preview: String::new(),
                                                                time: String::new(),
                                                                avatar: None,
                                                                is_group: *is_group,
                                                                messages: Vec::new(),
                                                                vanish: None,
                                                            });
                                                        }
                                                    }
                                                }
                                                crate::chat::merge_previews(
                                                    &mut ws_threads,
                                                    &ev.payload,
                                                );
                                                ws_threads.retain(|t| !t.messages.is_empty());
                                                if !ws_threads.is_empty() && session_matches_active(&s_snap) {
                                                    // Deliver incoming messages to UI immediately (0ms network wait)
                                                    let _ = gui_tx_ws.send(
                                                        GuiEvent::LiveThreadsUpdated(ws_threads.clone()),
                                                    );
                                                    ctx_ws.request_repaint();
                                                    let needs_resolve = ws_threads.iter().any(|t| {
                                                        !t.presentation.contact_name
                                                            && (t.name.is_empty()
                                                                || crate::chat::is_placeholder_thread_name(&t.name, &t.id)
                                                                || crate::chat::is_generic_thread_name(&t.name))
                                                    });
                                                    if needs_resolve {
                                                        let s_bg = s_snap.clone();
                                                        let gui_tx_bg = gui_tx_ws.clone();
                                                        let ctx_bg = ctx_ws.clone();
                                                        tokio::spawn(async move {
                                                            let mut resolved = ws_threads;
                                                            crate::chat::resolve_thread_names(
                                                                &s_bg,
                                                                &mut resolved,
                                                            )
                                                            .await;
                                                            if session_matches_active(&s_bg) {
                                                                let _ = gui_tx_bg.send(
                                                                    GuiEvent::ThreadsUpdated(resolved),
                                                                );
                                                                ctx_bg.request_repaint();
                                                            }
                                                        });
                                                    }
                                                }
                                            }
                                        }
                                        Ok(None) => {
                                            ws_rx = None;
                                            tokio::time::sleep(Duration::from_secs(2)).await;
                                        }
                                        Err(_) => {}
                                    }
                                } else {
                                    tokio::time::sleep(Duration::from_secs(2)).await;
                                }
                            } else {
                                ws_rx = None;
                                ws_sek.clear();
                                ws_uin.clear();
                                tokio::time::sleep(Duration::from_secs(3)).await;
                            }
                        }
                    });
                }

                // 2) Background HTTP long-poll fallback for VoIP & mute control events (`lp_control`)
                {
                    let s_ctrl = session.clone();
                    let cps = ctrl_poll_state.clone();
                    let cb = call_bridge.clone();
                    let gui_tx_ctrl = gui_tx.clone();
                    let ctx_ctrl = egui_ctx.clone();
                    tokio::spawn(async move {
                        let mut last_ctrl_uin = String::new();
                        let mut last_ctrl_epoch = current_poll_reset_epoch();
                        loop {
                            let cur_epoch = current_poll_reset_epoch();
                            if cur_epoch != last_ctrl_epoch {
                                last_ctrl_epoch = cur_epoch;
                                last_ctrl_uin.clear();
                            }
                            let s_snap = s_ctrl.lock().await.clone();
                            if s_snap.login.is_some() {
                                let cur_uin = s_snap
                                    .login
                                    .as_ref()
                                    .map(|l| l.uin.as_str())
                                    .unwrap_or_default()
                                    .to_string();
                                if cur_uin != last_ctrl_uin {
                                    last_ctrl_uin = cur_uin;
                                    *cps.lock().await = crate::call::CtrlPollState::default();
                                }
                                let mut ctrl_snap = cps.lock().await.clone();
                                let ctrl_res =
                                    crate::call::poll_control_events(&s_snap, &mut ctrl_snap).await;
                                if current_poll_reset_epoch() == last_ctrl_epoch {
                                    *cps.lock().await = ctrl_snap;
                                }
                                if let Ok((events, mute_evs, typing_evs, seen_evs, sync_evs)) = ctrl_res {
                                    for ev in events {
                                        cb.handle_control_event(ev);
                                    }
                                    if !mute_evs.is_empty() && session_matches_active(&s_snap) {
                                        let _ = gui_tx_ctrl
                                            .send(GuiEvent::MuteEventsReceived(mute_evs));
                                        ctx_ctrl.request_repaint();
                                    }
                                    if !typing_evs.is_empty() && session_matches_active(&s_snap) {
                                        let _ = gui_tx_ctrl
                                            .send(GuiEvent::TypingEventsReceived(typing_evs));
                                        ctx_ctrl.request_repaint();
                                    }
                                    if !seen_evs.is_empty() && session_matches_active(&s_snap) {
                                        let _ = gui_tx_ctrl
                                            .send(GuiEvent::SeenEventsReceived(seen_evs));
                                        ctx_ctrl.request_repaint();
                                    }
                                    if !sync_evs.is_empty() && session_matches_active(&s_snap) {
                                        let s_sync = s_snap.clone();
                                        let gui_tx_sync = gui_tx_ctrl.clone();
                                        let ctx_sync = ctx_ctrl.clone();
                                        tokio::spawn(async move {
                                            handle_mobile_sync_controls(
                                                sync_evs,
                                                s_sync,
                                                gui_tx_sync,
                                                ctx_sync,
                                                false,
                                            )
                                            .await;
                                        });
                                    }
                                } else {
                                    tokio::time::sleep(Duration::from_secs(5)).await;
                                }
                            } else {
                                last_ctrl_uin.clear();
                                *cps.lock().await = crate::call::CtrlPollState::default();
                                tokio::time::sleep(Duration::from_secs(3)).await;
                            }
                        }
                    });
                }

                // 3) Periodic GitHub Releases API update checker (polls every 30 minutes)
                {
                    let gui_tx_upd = gui_tx.clone();
                    let ctx_upd = egui_ctx.clone();
                    let mut sd = shutdown_rx.clone();
                    tokio::spawn(async move {
                        let mut ticker = tokio::time::interval(Duration::from_secs(30 * 60));
                        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                        ticker.tick().await;
                        loop {
                            tokio::select! {
                                _ = sd.changed() => break,
                                _ = ticker.tick() => {}
                            }
                            let res = crate::updater::fetch_github_latest_release().await;
                            let _ = gui_tx_upd.send(GuiEvent::UpdateCheckFinished {
                                result: res,
                                silent: true,
                            });
                            ctx_upd.request_repaint();
                        }
                    });
                }

                // Inactive accounts keep a passive socket so they still notify (multi-account).
                {
                    let gui_tx_bg = gui_tx.clone();
                    let ctx_bg = egui_ctx.clone();
                    let sink: crate::background_accounts::ActivitySink =
                        std::sync::Arc::new(move |activity| {
                            // A closed UI channel means the app is shutting down.
                            let _ = gui_tx_bg.send(GuiEvent::BackgroundAccountActivity(activity));
                            ctx_bg.request_repaint();
                        });
                    tokio::spawn(crate::background_accounts::supervise(session.clone(), sink));
                }

                {
                    let gui_tx_lock = gui_tx.clone();
                    let ctx_lock = egui_ctx.clone();
                    tokio::spawn(async move {
                        let mut tick = tokio::time::interval(Duration::from_secs(5));
                        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                        tick.tick().await;
                        let mut last_wall = crate::login::unix_now();
                        loop {
                            tick.tick().await;
                            let now_wall = crate::login::unix_now();
                            if let Some(jump_secs) =
                                crate::app_lock::classify_sleep_jump(last_wall, now_wall, true)
                            {
                                let _ = gui_tx_lock.send(GuiEvent::SystemWakeDetected { jump_secs });
                                ctx_lock.request_repaint();
                            } else if IDLE_LOCK_TIMEOUT_SECS
                                .load(std::sync::atomic::Ordering::Relaxed)
                                > 0
                            {
                                let _ = gui_tx_lock.send(GuiEvent::LockWatchdogTick);
                            }
                            last_wall = now_wall;
                        }
                    });
                }

                let mut current_qr_task: Option<tokio::task::JoinHandle<()>> = None;
                let mut current_password_task: Option<tokio::task::JoinHandle<()>> = None;

                let media_decode_sem = std::sync::Arc::new(tokio::sync::Semaphore::new(
                    crate::media_resources::ACTIVE_JOBS,
                ));
                let media_fetch_sem = std::sync::Arc::new(tokio::sync::Semaphore::new(16));
                let media_in_flight =
                    std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashSet::<String>::new()));
                let persist_tx = spawn_persist_actor();
                #[derive(Clone, Copy)]
                struct HistoryLoadRequest {
                    is_group: bool,
                    have: usize,
                    user_initiated: bool,
                }
                struct HistoryLoadInflightEntry {
                    owner_id: u64,
                    followup_explicit: Option<HistoryLoadRequest>,
                    followup_refresh: Option<HistoryLoadRequest>,
                }
                let history_load_seq =
                    std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1));
                let history_wipe_gen =
                    std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
                let history_wipe_gate = std::sync::Arc::new(std::sync::Mutex::new(()));
                // Tier 4 locks for LoadGroupHistory coalescing, DB window, cloud resume, and pending writes.
                let history_load_inflight = std::sync::Arc::new(std::sync::Mutex::new(
                    std::collections::HashMap::<(u64, u64, String), HistoryLoadInflightEntry>::new(),
                ));
                let history_db_min_window = std::sync::Arc::new(std::sync::Mutex::new(
                    std::collections::HashMap::<(u64, u64, String), usize>::new(),
                ));
                let history_cloud_resume = std::sync::Arc::new(std::sync::Mutex::new(
                    std::collections::HashMap::<(u64, u64, String), (String, bool)>::new(),
                ));
                let history_pending_persist = std::sync::Arc::new(std::sync::Mutex::new(
                    std::collections::HashMap::<(u64, u64, String), Thread>::new(),
                ));
                while let Some(cmd) = cmd_rx.recv().await {
                    match cmd {
                        WorkerCmd::ReadNotificationAuthorization { request_id }
                        | WorkerCmd::RequestNotificationAuthorization { request_id } => {
                            let request = matches!(
                                cmd, WorkerCmd::RequestNotificationAuthorization { .. }
                            );
                            let tx = gui_tx.clone();
                            tokio::spawn(async move {
                                let result = if request {
                                    crate::native_notifications::request_if_user_action(true).await
                                } else {
                                    crate::native_notifications::status().await
                                };
                                // Closing the UI receiver is normal during shutdown.
                                let _ = tx.send(GuiEvent::NotificationAuthorization {
                                    request_id, result,
                                });
                            });
                        }
                        WorkerCmd::PersistThreads {
                            uin,
                            threads: threads_snapshot,
                        } => {
                            let _ = persist_tx.send(PersistMsg::WriteBatch {
                                uin,
                                threads: threads_snapshot,
                                full_snapshot: true,
                            });
                        }
                        WorkerCmd::PersistDirtyThreads {
                            uin,
                            threads: dirty_threads,
                        } => {
                            let _ = persist_tx.send(PersistMsg::WriteBatch {
                                uin,
                                threads: dirty_threads,
                                full_snapshot: false,
                            });
                        }
                        WorkerCmd::FlushPersistedThreads { uin } => {
                            let (ack_tx, ack_rx) = std::sync::mpsc::sync_channel(1);
                            if persist_tx
                                .send(PersistMsg::FlushJson {
                                    uin,
                                    ack: Some(ack_tx),
                                })
                                .is_ok()
                            {
                                let _ = tokio::task::spawn_blocking(move || {
                                    let _ = ack_rx.recv_timeout(Duration::from_secs(2));
                                })
                                .await;
                            }
                        }
                        WorkerCmd::Logout => {
                            let cur_uin = {
                                let s = session.lock().await;
                                s.login.as_ref().map(|l| l.uin.clone()).unwrap_or_default()
                            };
                            if !cur_uin.is_empty() {
                                // Snapshot acc cũ vào accounts/ trước khi QR acc mới đè session.json (#1008).
                                let _ = crate::account_manager::save_current_account_snapshot(&cur_uin);
                            }
                            abort_pending_login_tasks(
                                &mut current_qr_task,
                                &mut current_password_task,
                            );
                            let _ = std::fs::remove_file("session.json");
                            reset_worker_session_state(&session, &poll_state, &ctrl_poll_state)
                                .await;
                            crate::account_manager::set_active_uin("");
                            let _ = gui_tx.send(GuiEvent::LoggedOut);
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::ForgetLockAndSignOutAll => {
                            let (ack_tx, ack_rx) = std::sync::mpsc::sync_channel(1);
                            if persist_tx
                                .send(PersistMsg::ResetUin {
                                    uin: String::new(),
                                    ack: ack_tx,
                                })
                                .is_ok()
                            {
                                let _ = tokio::task::spawn_blocking(move || {
                                    let _ = ack_rx.recv_timeout(Duration::from_secs(2));
                                })
                                .await;
                            }
                            forget_lock_and_sign_out_all(
                                &mut current_qr_task,
                                &mut current_password_task,
                                &call_bridge,
                                &session,
                                &poll_state,
                                &ctrl_poll_state,
                                &gui_tx,
                                &egui_ctx,
                            )
                            .await;
                        }
                        WorkerCmd::SwitchAccount { target_uin } => {
                            // A login left pending by "add account" must not sign in
                            // after the user went back to an existing account.
                            QR_LOGIN_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
                            if let Some(task) = current_qr_task.take() {
                                task.abort();
                            }
                            if let Some(task) = current_password_task.take() {
                                task.abort();
                            }
                            let cur_uin = {
                                let s = session.lock().await;
                                s.login.as_ref().map(|l| l.uin.clone()).unwrap_or_default()
                            };
                            let (ack_tx, ack_rx) = std::sync::mpsc::sync_channel(1);
                            if persist_tx
                                .send(PersistMsg::FlushJson {
                                    uin: cur_uin.clone(),
                                    ack: Some(ack_tx),
                                })
                                .is_ok()
                            {
                                let _ = tokio::task::spawn_blocking(move || {
                                    let _ = ack_rx.recv_timeout(Duration::from_secs(2));
                                })
                                .await;
                            }
                            let (rst_tx, rst_rx) = std::sync::mpsc::sync_channel(1);
                            if persist_tx
                                .send(PersistMsg::ResetUin {
                                    uin: cur_uin.clone(),
                                    ack: rst_tx,
                                })
                                .is_ok()
                            {
                                let _ = tokio::task::spawn_blocking(move || {
                                    let _ = rst_rx.recv_timeout(Duration::from_secs(2));
                                })
                                .await;
                            }
                            let load_res: Result<_, String> = tokio::task::spawn_blocking(move || {
                                crate::account_manager::switch_to_account(&cur_uin, &target_uin)
                                    .map_err(|e| format!("Chuyển tài khoản thất bại: {e}"))?;
                                let mut s_local = Session::new(false, false, false)
                                    .map_err(|e| format!("Khởi tạo phiên thất bại: {e}"))?;
                                s_local
                                    .load_from_file("session.json")
                                    .map_err(|e| format!("Không đọc được session.json: {e}"))?;
                                let uin = s_local
                                    .login
                                    .as_ref()
                                    .map(|l| l.uin.clone())
                                    .unwrap_or_default();
                                let name = s_local
                                    .login
                                    .as_ref()
                                    .map(|l| l.display_name.clone())
                                    .unwrap_or_default();
                                let ava = s_local.login.as_ref().and_then(|l| {
                                    if l.avatar.is_empty() {
                                        None
                                    } else {
                                        Some(l.avatar.clone())
                                    }
                                });
                                crate::account_manager::set_active_uin(&uin);
                                let mut threads = crate::chat::load_threads_cache_for(&uin);
                                let db_path = crate::store::db_path_for_account(&uin);
                                if let Ok(store) = crate::store::MessageStore::open(&db_path) {
                                    let _ = store.hydrate_threads(&mut threads, 50);
                                }
                                Ok((s_local, uin, name, ava, threads))
                            })
                            .await
                            .unwrap_or_else(|e| Err(format!("Tác vụ chuyển tài khoản lỗi: {e}")));
                            match load_res {
                                Ok((s_local, uin, name, ava, threads)) => {
                                    {
                                        let mut s = session.lock().await;
                                        *s = s_local;
                                    }
                                    bump_poll_reset_epoch();
                                    // Long-poll cursors belong to the previous account.
                                    *poll_state.lock().await = crate::chat::PollState::default();
                                    *ctrl_poll_state.lock().await =
                                        crate::call::CtrlPollState::default();
                                    crate::background_accounts::request_reconcile();
                                    let _ = gui_tx.send(GuiEvent::AccountSwitched {
                                        uin,
                                        name,
                                        avatar: ava,
                                        threads,
                                    });
                                    if let Some(wtx) = WORKER_TX.get() {
                                        let _ = wtx.send(WorkerCmd::RefreshThreads);
                                    }
                                }
                                Err(err) => {
                                    let _ = gui_tx.send(GuiEvent::StatusUpdate(err));
                                }
                            }
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::WipeLocalData => {
                            let cur_uin = {
                                let s = session.lock().await;
                                s.login.as_ref().map(|l| l.uin.clone()).unwrap_or_default()
                            };
                            let (ack_tx, ack_rx) = std::sync::mpsc::sync_channel(1);
                            if persist_tx
                                .send(PersistMsg::ResetUin {
                                    uin: cur_uin.clone(),
                                    ack: ack_tx,
                                })
                                .is_ok()
                            {
                                let _ = tokio::task::spawn_blocking(move || {
                                    let _ = ack_rx.recv_timeout(Duration::from_secs(2));
                                })
                                .await;
                            }
                            {
                                let _wipe_lock = history_wipe_gate
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner());
                                history_wipe_gen
                                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                                if crate::account_manager::is_safe_uin(&cur_uin) {
                                    let db = crate::store::db_path_for_account(&cur_uin);
                                    let _ = std::fs::remove_file(&db);
                                    let _ = std::fs::remove_file(format!("{db}-wal"));
                                    let _ = std::fs::remove_file(format!("{db}-shm"));
                                    let _ = std::fs::remove_file(
                                        crate::account_manager::threads_snapshot_path(&cur_uin),
                                    );
                                }
                                crate::account_manager::remove_legacy_shared_caches();
                                history_cloud_resume
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .clear();
                                history_db_min_window
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .clear();
                                history_pending_persist
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .clear();
                                let _ = gui_tx.send(GuiEvent::LocalDataWiped);
                            }
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::RefreshBoardPins {
                            thread_id,
                            is_group,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let result =
                                    crate::chat::list_board_topics(&s, &thread_id, is_group).await;
                                let (topics, error) = match result {
                                    Ok(list) => (list, None),
                                    Err(e) => (Vec::new(), Some(e.to_string())),
                                };
                                let _ = gui_tx_clone.send(GuiEvent::BoardPinsUpdated {
                                    thread_id,
                                    topics,
                                    error,
                                });
                            });
                        }
                        WorkerCmd::FetchPoll { poll_id } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let result = tokio::time::timeout(
                                    Duration::from_secs(20),
                                    crate::chat::get_poll_detail(&s, &poll_id),
                                )
                                .await
                                .unwrap_or_else(|_| Err(anyhow::anyhow!("hết thời gian chờ")))
                                .map_err(|e| e.to_string());
                                let _ =
                                    gui_tx_clone.send(GuiEvent::PollDetailLoaded { poll_id, result });
                                ctx.request_repaint();
                            });
                        }
                        WorkerCmd::VotePoll {
                            poll_id,
                            option_ids,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                // A vote is not retried: resending after a timeout could
                                // apply a selection the user has since changed.
                                let result = tokio::time::timeout(
                                    Duration::from_secs(20),
                                    crate::chat::vote_poll(&s, &poll_id, &option_ids),
                                )
                                .await
                                .unwrap_or_else(|_| Err(anyhow::anyhow!("hết thời gian chờ")))
                                .map_err(|e| e.to_string());
                                let voted = result.is_ok();
                                let _ = gui_tx_clone.send(GuiEvent::PollVoted {
                                    poll_id: poll_id.clone(),
                                    result,
                                });
                                ctx.request_repaint();
                                if voted {
                                    let result = tokio::time::timeout(
                                        Duration::from_secs(20),
                                        crate::chat::get_poll_detail(&s, &poll_id),
                                    )
                                    .await
                                    .unwrap_or_else(|_| Err(anyhow::anyhow!("hết thời gian chờ")))
                                    .map_err(|e| e.to_string());
                                    let _ = gui_tx_clone
                                        .send(GuiEvent::PollDetailLoaded { poll_id, result });
                                    ctx.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::PinMessage {
                            thread_id,
                            is_group,
                            msg,
                            pin,
                            topic_id,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let result = if pin {
                                    crate::chat::pin_message(&s, &thread_id, is_group, &msg).await
                                } else {
                                    crate::chat::unpin_message(&s, &thread_id, is_group, &topic_id)
                                        .await
                                };
                                match result {
                                    Ok(v) => {
                                        // The server answers with the board topic; keep its id so a
                                        // later unpin targets the right item. `data` may be a JSON
                                        // object or a JSON string, depending on the endpoint.
                                        let data = match v.get("data") {
                                            Some(serde_json::Value::String(txt)) => {
                                                serde_json::from_str::<serde_json::Value>(txt)
                                                    .unwrap_or(serde_json::Value::Null)
                                            }
                                            Some(other) => other.clone(),
                                            None => serde_json::Value::Null,
                                        };
                                        let pick = |val: &serde_json::Value| {
                                            val.as_str()
                                                .map(str::to_string)
                                                .or_else(|| val.as_i64().map(|n| n.to_string()))
                                        };
                                        let topic = pick(&data)
                                            .or_else(|| data.pointer("/topic/id").and_then(pick))
                                            .or_else(|| data.pointer("/id").and_then(pick))
                                            .or_else(|| data.pointer("/topicId").and_then(pick))
                                            .unwrap_or_default();
                                        let _ = gui_tx_clone.send(GuiEvent::MessagePinResult {
                                            thread_id,
                                            msg_id: msg.id.clone(),
                                            pin,
                                            topic_id: topic,
                                            error: None,
                                        });
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone.send(GuiEvent::MessagePinResult {
                                            thread_id,
                                            msg_id: msg.id.clone(),
                                            pin,
                                            topic_id: String::new(),
                                            error: Some(e.to_string()),
                                        });
                                    }
                                }
                            });
                        }
                        WorkerCmd::PinThread {
                            thread_id,
                            is_group,
                            pin,
                        } => {
                            let session_clone = session.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let _ = crate::chat::update_pinned_conversation(
                                    &s, &thread_id, is_group, pin,
                                )
                                .await;
                            });
                        }
                        WorkerCmd::MarkThreadUnread {
                            thread_id,
                            is_group,
                            unread,
                        } => {
                            let session_clone = session.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let _ =
                                    crate::chat::set_unread_mark(&s, &thread_id, is_group, unread)
                                        .await;
                            });
                        }
                        WorkerCmd::MuteThread {
                            thread_id,
                            is_group,
                            duration_sec,
                            mute,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let action_now = crate::login::unix_now();
                                let set_ok = match crate::chat::set_mute_conversation(
                                    &s,
                                    &thread_id,
                                    is_group,
                                    duration_sec,
                                    mute,
                                )
                                .await
                                {
                                    Ok(resp) => {
                                        if let Some(code) = resp_error_code(&resp) {
                                            let msg = format!(
                                                "Cập nhật thông báo thất bại (mã {code})"
                                            );
                                            crate::logger::log_error("gui::mute", &msg);
                                            let _ = gui_tx_clone
                                                .send(GuiEvent::StatusUpdate(msg));
                                            ctx_clone.request_repaint();
                                            false
                                        } else {
                                            true
                                        }
                                    }
                                    Err(err) => {
                                        let msg = format!("Cập nhật thông báo thất bại: {err}");
                                        crate::logger::log_error("gui::mute", &msg);
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(msg));
                                        ctx_clone.request_repaint();
                                        false
                                    }
                                };
                                if let Ok(mute_resp) = crate::chat::get_mute_conversations(&s).await
                                {
                                    if resp_error_code(&mute_resp).is_none() && session_matches_active(&s) {
                                        let sync_now = crate::login::unix_now();
                                        if let Some(mut mute_map) = crate::unread::extract_mute_map(
                                            &mute_resp,
                                            sync_now,
                                        ) {
                                            if set_ok {
                                                crate::unread::reconcile_post_setmute_snapshot(
                                                    &mut mute_map,
                                                    &thread_id,
                                                    is_group,
                                                    mute,
                                                    duration_sec,
                                                    action_now,
                                                );
                                            }
                                            let _ = gui_tx_clone
                                                .send(GuiEvent::MuteSnapshotSynced(mute_map));
                                            ctx_clone.request_repaint();
                                        }
                                    }
                                }
                            });
                        }
                        WorkerCmd::HideThread {
                            thread_id,
                            is_group,
                            hide,
                        } => {
                            let session_clone = session.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let _ = crate::chat::set_hidden_conversation(
                                    &s, &thread_id, is_group, hide,
                                )
                                .await;
                            });
                        }
                        WorkerCmd::SetThreadVanish {
                            thread_id,
                            duration_sec,
                        } => {
                            // Vanish là local-only: không gọi server, chỉ persist SQLite + báo GUI
                            // để apply ngay vào thread đang hiển thị. Ghi vào BOTH DB:
                            // account DB (theo uin, nguồn thật cho sweep/hydrate) VÀ
                            // active `zalo_history.db` (worker sweep/hydrate đọc path này;
                            // chỉ ghi history DB thì sweep skip vì active DB không có
                            // setting → tin đủ hạn vẫn hiển thị, #1156). Lỗi persist
                            // chỉ log, GUI vẫn giữ trạng thái RAM.
                            let db_path = {
                                let s = session.lock().await;
                                let uin =
                                    s.login.as_ref().map(|l| l.uin.clone()).unwrap_or_default();
                                crate::store::db_path_for_account(&uin)
                            };
                            let now_sec = crate::login::unix_now();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                if let Ok(mut store) =
                                    crate::store::MessageStore::open(&db_path)
                                {
                                    if duration_sec > 0 {
                                        let _ = store.upsert_thread_vanish(
                                            &thread_id,
                                            duration_sec,
                                            now_sec,
                                        );
                                    } else {
                                        let _ = store
                                            .upsert_thread_vanish(&thread_id, 0, 0);
                                    }
                                }
                                let _ = gui_tx_clone.send(GuiEvent::VanishSettingChanged {
                                    thread_id,
                                    duration_sec,
                                    started_at_sec: if duration_sec > 0 {
                                        now_sec
                                    } else {
                                        0
                                    },
                                });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::DeleteThread {
                            thread_id,
                            is_group,
                            last_cli_msg_id,
                        } => {
                            let session_clone = session.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let _ = crate::chat::delete_conversation(
                                    &s,
                                    &thread_id,
                                    is_group,
                                    &last_cli_msg_id,
                                )
                                .await;
                            });
                        }
                        WorkerCmd::LeaveGroup { group_id, silent } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let egui_ctx_clone = egui_ctx.clone();
                            let gid = group_id.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                match crate::chat::leave_group(&s, &gid, silent).await {
                                    Ok(_) => {
                                        let _ = gui_tx_clone.send(GuiEvent::GroupLeft {
                                            group_id: gid.clone(),
                                            success: true,
                                            error: None,
                                        });
                                        egui_ctx_clone.request_repaint();
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone.send(GuiEvent::GroupLeft {
                                            group_id: gid.clone(),
                                            success: false,
                                            error: Some(e.to_string()),
                                        });
                                        egui_ctx_clone.request_repaint();
                                    }
                                }
                            });
                        }
                        WorkerCmd::RequestQr => {
                            if let Some(rem) = qr_cooldown_remaining_secs() {
                                let _ = gui_tx.send(GuiEvent::LoginFailed(format!(
                                    "Zalo đang giới hạn tạo mã QR — vui lòng đợi {rem} giây rồi thử lại (18012)"
                                )));
                                egui_ctx.request_repaint();
                                continue;
                            }
                            QR_LOGIN_ACTIVE.store(true, std::sync::atomic::Ordering::SeqCst);
                            crate::account_manager::set_active_uin("");
                            if let Some(task) = current_qr_task.take() {
                                task.abort();
                            }
                            let session_clone = session.clone();
                            let poll_clone = poll_state.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();

                            let handle = tokio::spawn(async move {
                                {
                                    let mut s = session_clone.lock().await;
                                    s.logout();
                                }
                                {
                                    let mut ps = poll_clone.lock().await;
                                    *ps = crate::chat::PollState::default();
                                }
                                let _ = gui_tx_clone
                                    .send(GuiEvent::StatusUpdate("Đang xin mã QR mới…".into()));
                                ctx_clone.request_repaint();

                                let s_snap = { session_clone.lock().await.clone() };
                                let q_res = crate::qr::request_qr(&s_snap, "vi").await;

                                match q_res {
                                    Ok(q) => {
                                        let Some(img) = build_qr_color_image(&q) else {
                                            let _ = gui_tx_clone.send(GuiEvent::LoginFailed(
                                                "Không thể tạo ảnh mã QR từ phản hồi máy chủ".into(),
                                            ));
                                            ctx_clone.request_repaint();
                                            return;
                                        };
                                        let _ = gui_tx_clone.send(GuiEvent::QrReady {
                                            qr_login: Box::new(q.clone()),
                                            qr_image: img,
                                        });
                                        ctx_clone.request_repaint();

                                        match crate::qr::wait_for_scan(&s_snap, &q).await {
                                            Ok(scanned) => {
                                                let scanned_name = scanned
                                                    .get("display_name")
                                                    .or_else(|| scanned.get("displayName"))
                                                    .and_then(|v| v.as_str())
                                                    .map(str::trim)
                                                    .unwrap_or_default()
                                                    .to_string();
                                                let scanned_avatar = scanned
                                                    .get("avatar")
                                                    .and_then(|v| v.as_str())
                                                    .map(str::trim)
                                                    .unwrap_or_default()
                                                    .to_string();
                                                let name = if scanned_name.is_empty() {
                                                    "Zalo User"
                                                } else {
                                                    scanned_name.as_str()
                                                };
                                                let _ =
                                                    gui_tx_clone.send(GuiEvent::QrScanned {
                                                        name: name.to_string(),
                                                    });
                                                ctx_clone.request_repaint();

                                                match crate::qr::confirm(&s_snap, &q).await {
                                                    Ok(resp) => {
                                                        QR_LOGIN_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
                                                        bump_poll_reset_epoch();
                                                        let mut s = {
                                                            let mut sl = session_clone.lock().await;
                                                            if let Some(sek) =
                                                                crate::qr::extract_zpw_sek(&resp)
                                                            {
                                                                sl.set_zpw_sek(sek);
                                                            }
                                                            if let Some(data) = resp.get("data") {
                                                                crate::login::apply_login_config(
                                                                    &mut sl, data,
                                                                );
                                                            }
                                                            let _ = sl.save_to_file("session.json");
                                                            sl.clone()
                                                        };

                                                        if let Ok(info) =
                                                            crate::login::get_login_info(&s).await
                                                        {
                                                            if let Some(cfg) = info.get("data") {
                                                                crate::login::apply_login_config(
                                                                    &mut s, cfg,
                                                                );
                                                                s.apply_server_info(cfg);
                                                            }
                                                        }
                                                        let _ = s.sync_profile_me().await;
                                                        if let Some(ref mut li) = s.login {
                                                            if li.display_name.trim().is_empty() {
                                                                li.display_name = scanned_name.clone();
                                                            }
                                                            if li.avatar.trim().is_empty() {
                                                                li.avatar = scanned_avatar.clone();
                                                            }
                                                        }
                                                        let _ = s.save_to_file("session.json");
                                                        {
                                                            let mut sl = session_clone.lock().await;
                                                            *sl = s.clone();
                                                        }

                                                        let uin = s
                                                            .login
                                                            .as_ref()
                                                            .map(|l| l.uin.clone())
                                                            .unwrap_or_default();
                                                        crate::account_manager::set_active_uin(&uin);
                                                        crate::history_sync::reset_for_account_switch();
                                                        if let Ok(mut kt) = KNOWN_THREADS.lock() {
                                                            kt.clear();
                                                        }
                                                        // Best effort: list the account in the
                                                        // account menu before its first switch.
                                                        let _ = crate::account_manager::save_current_account_snapshot(&uin);
                                                        crate::background_accounts::request_reconcile();
                                                        let dname = s
                                                            .login
                                                            .as_ref()
                                                            .map(|l| l.display_name.clone())
                                                            .unwrap_or_default();
                                                        let u_ava = s
                                                            .login
                                                            .as_ref()
                                                            .map(|l| l.avatar.clone())
                                                            .filter(|a| !a.is_empty());
                                                        let _ = gui_tx_clone.send(
                                                            GuiEvent::LoginSuccess {
                                                                name: dname,
                                                                uin: uin.clone(),
                                                                avatar: u_ava,
                                                            },
                                                        );
                                                        ctx_clone.request_repaint();

                                                        let mut list: Vec<Thread> = Vec::new();
                                                        if let Ok(friends) =
                                                            crate::chat::get_friends(&s).await
                                                        {
                                                            for ft in friends {
                                                                if let Some(ex) = list
                                                                    .iter_mut()
                                                                    .find(|t| t.id == ft.id)
                                                                {
                                                                    crate::chat::adopt_thread_name(
                                                                        ex,
                                                                        ft.name,
                                                                        ft.presentation.contact_name,
                                                                    );
                                                                    if crate::chat::should_replace_avatar(
                                                                        ex.avatar.as_deref(),
                                                                        ft.avatar.as_deref(),
                                                                    ) {
                                                                        ex.avatar = ft.avatar;
                                                                    }
                                                                    ex.is_group =
                                                                        ex.is_group || ft.is_group;
                                                                } else {
                                                                    list.push(ft);
                                                                }
                                                            }
                                                        }
                                                        if let Ok(groups) =
                                                            crate::chat::get_groups(&s).await
                                                        {
                                                            for gt in groups {
                                                                if let Some(ex) = list
                                                                    .iter_mut()
                                                                    .find(|t| t.id == gt.id)
                                                                {
                                                                    if !gt.name.is_empty() {
                                                                        ex.name = gt.name;
                                                                    }
                                                                    if crate::chat::should_replace_avatar(
                                                                        ex.avatar.as_deref(),
                                                                        gt.avatar.as_deref(),
                                                                    ) {
                                                                        ex.avatar = gt.avatar;
                                                                    }
                                                                    ex.presentation.posting_restricted = gt.presentation.posting_restricted;
                                                                    ex.is_group = true;
                                                                } else {
                                                                    list.push(gt);
                                                                }
                                                            }
                                                        }
                                                        let db_path = crate::store::db_path_for_account(&uin);
                                                        list = tokio::task::spawn_blocking(move || {
                                                            crate::store::load_history_into_threads(
                                                                &db_path,
                                                                &mut list,
                                                                crate::store::MessageStore::PRELOAD_MSGS,
                                                            );
                                                            list
                                                        })
                                                        .await
                                                        .unwrap_or_default();
                                                        let mut ps_snap = { poll_clone.lock().await.clone() };
                                                        let _ = crate::chat::poll_new_messages(
                                                            &s, &mut ps_snap, &mut list,
                                                        )
                                                        .await;
                                                        *poll_clone.lock().await = ps_snap;
                                                        sync_mute_snapshot_for_session(
                                                            &s,
                                                            &mut list,
                                                            &gui_tx_clone,
                                                        )
                                                        .await;
                                                        if let Ok(pinned_resp) = crate::chat::get_pinned(&s).await {
                                                            let pids = crate::chat::parse_pinned_conversations(&pinned_resp);
                                                            crate::chat::apply_pinned_threads(&mut list, &pids);
                                                            let _ = gui_tx_clone.send(GuiEvent::PinnedSnapshotSynced(pids));
                                                        }
                                                        let sync_snapshot = list.clone();
                                                        if session_matches_active(&s) {
                                                            let _ = gui_tx_clone
                                                                .send(GuiEvent::ThreadsUpdated(list));
                                                            ctx_clone.request_repaint();

                                                            // Automatically sync Cloud/Group messages upon login without spamming phone prompt (#73)
                                                            if let Some(wtx) = WORKER_TX.get() {
                                                                let _ = wtx.send(
                                                                    WorkerCmd::SyncPhoneMessages {
                                                                        threads: sync_snapshot,
                                                                        send_phone_prompt: false,
                                                                    },
                                                                );
                                                            }
                                                        }

                                                        let s_kw = s.clone();
                                                        let tx_kw = gui_tx_clone.clone();
                                                        let ctx_kw = ctx_clone.clone();
                                                        tokio::spawn(async move {
                                                            if let Ok(kws) = crate::chat::fetch_sticker_suggest_keywords(&s_kw).await {
                                                                if !kws.is_empty() {
                                                                    let _ = tx_kw.send(GuiEvent::StickerSuggestKeywordsLoaded(kws));
                                                                    ctx_kw.request_repaint();
                                                                }
                                                            }
                                                        });
                                                    }
                                                    Err(e) => {
                                                        let _ = gui_tx_clone.send(GuiEvent::LoginFailed(
                                                            format!("Xác nhận đăng nhập QR thất bại: {e}"),
                                                        ));
                                                        ctx_clone.request_repaint();
                                                    }
                                                }
                                            }
                                            Err(e) => {
                                                let _ = gui_tx_clone.send(GuiEvent::LoginFailed(
                                                    format!("Quét QR thất bại hoặc hết hạn: {e}"),
                                                ));
                                                ctx_clone.request_repaint();
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        let err_str = e.to_string();
                                        if let Some(secs) = crate::qr::parse_rate_limit_wait_secs(&err_str) {
                                            set_qr_cooldown(secs);
                                        }
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::LoginFailed(err_str));
                                        ctx_clone.request_repaint();
                                    }
                                }
                            });
                            current_qr_task = Some(handle);
                        }
                        ref cmd @ (WorkerCmd::RefreshThreads | WorkerCmd::RefreshThreadsManual) => {
                            let manual = matches!(cmd, WorkerCmd::RefreshThreadsManual);
                            let session_clone = session.clone();
                            let poll_clone = poll_state.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let mut s = session_clone.lock().await.clone();
                                if s.login.is_some() && session_matches_active(&s) {
                                    match s.session_status().await {
                                        crate::session::SessionStatus::Valid => {}
                                        crate::session::SessionStatus::Expired => {
                                            if QR_LOGIN_ACTIVE.load(std::sync::atomic::Ordering::SeqCst)
                                                || !session_matches_active(&s)
                                            {
                                                return;
                                            }
                                            // Keep `session.json`: the old credentials stay
                                            // readable until a new login replaces the file (#21).
                                            {
                                                let mut sl = session_clone.lock().await;
                                                if sl.login.is_none() {
                                                    return;
                                                }
                                                sl.mark_expired();
                                                let _ = sl.save_to_file("session.json");
                                                sl.logout();
                                            }
                                            if !QR_LOGIN_ACTIVE.swap(true, std::sync::atomic::Ordering::SeqCst) {
                                                let _ = gui_tx_clone.send(GuiEvent::SessionExpired(
                                                    "Phiên đăng nhập (zpw_sek) đã hết hạn trên máy chủ Zalo"
                                                        .into(),
                                                ));
                                                ctx_clone.request_repaint();
                                                if let Some(tx) = WORKER_TX.get() {
                                                    let _ = tx.send(WorkerCmd::RequestQr);
                                                }
                                            }
                                            return;
                                        }
                                        crate::session::SessionStatus::Unreachable => {
                                            if !session_matches_active(&s) {
                                                return;
                                            }
                                            // Offline: keep the session, say so, and let the
                                            // next poll retry.
                                            crate::logger::log_error(
                                                "gui::refresh_threads",
                                                "không kết nối được máy chủ Zalo",
                                            );
                                            let _ = gui_tx_clone.send(GuiEvent::SessionUnreachable(
                                                "Không kết nối được máy chủ Zalo".into(),
                                            ));
                                            ctx_clone.request_repaint();
                                            return;
                                        }
                                    }
                                    if !session_matches_active(&s) {
                                        return;
                                    }
                                    if let Some((uid, name)) = s.sync_profile_me().await {
                                        if !session_matches_active(&s) {
                                            return;
                                        }
                                        // `s` is a snapshot: copy every synced profile field
                                        // back, or the avatar and phone never reach the
                                        // saved session and the account stays unlabelled.
                                        let synced = s.login.clone().unwrap_or_default();
                                        {
                                            let mut sl = session_clone.lock().await;
                                            if let Some(ref mut li) = sl.login {
                                                li.uin = uid.clone();
                                                if !name.is_empty() {
                                                    li.display_name = name.clone();
                                                }
                                                if !synced.avatar.is_empty() {
                                                    li.avatar = synced.avatar.clone();
                                                }
                                                if !synced.phone.is_empty() {
                                                    li.phone = synced.phone.clone();
                                                }
                                            }
                                            let _ = sl.save_to_file("session.json");
                                        }
                                        // An empty name must not blank the one already shown.
                                        let name = if name.is_empty() {
                                            synced.display_name.clone()
                                        } else {
                                            name
                                        };
                                        let u_ava = s
                                            .login
                                            .as_ref()
                                            .map(|l| l.avatar.clone())
                                            .filter(|a| !a.is_empty());
                                        let _ = gui_tx_clone.send(GuiEvent::LoginSuccess {
                                            name,
                                            uin: uid,
                                            avatar: u_ava,
                                        });
                                    }
                                    if !session_matches_active(&s) {
                                        return;
                                    }
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                        "⏳ Đang làm mới danh bạ & nhóm từ máy chủ Zalo (1/3)…".into(),
                                    ));
                                    ctx_clone.request_repaint();
                                    let refresh_uin = s
                                        .login
                                        .as_ref()
                                        .map(|l| l.uin.as_str())
                                        .unwrap_or_default()
                                        .to_string();
                                    let mut list = crate::chat::load_threads_cache_for(&refresh_uin);
                                    let mut errors = Vec::new();
                                    match crate::chat::get_friends(&s).await {
                                        Ok(friends) => {
                                            for ft in friends {
                                                if let Some(ex) = list.iter_mut().find(|t| t.id == ft.id) {
                                                    crate::chat::adopt_thread_name(
                                                        ex,
                                                        ft.name,
                                                        ft.presentation.contact_name,
                                                    );
                                                    if crate::chat::should_replace_avatar(
                                                        ex.avatar.as_deref(),
                                                        ft.avatar.as_deref(),
                                                    ) {
                                                        ex.avatar = ft.avatar;
                                                    }
                                                    ex.is_group = ex.is_group || ft.is_group;
                                                } else {
                                                    list.push(ft);
                                                }
                                            }
                                        }
                                        Err(e) => {
                                            crate::logger::log_error("gui::refresh_friends", &e.to_string());
                                            errors.push(format!("Danh bạ: {e}"));
                                        }
                                    }
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                        "⏳ Đang tải danh sách nhóm Zalo (2/3)…".into(),
                                    ));
                                    ctx_clone.request_repaint();
                                    match crate::chat::get_groups(&s).await {
                                        Ok(groups) => {
                                            for gt in groups {
                                                if let Some(ex) = list.iter_mut().find(|t| t.id == gt.id) {
                                                    if !gt.name.is_empty() {
                                                        ex.name = gt.name;
                                                    }
                                                    if crate::chat::should_replace_avatar(
                                                        ex.avatar.as_deref(),
                                                        gt.avatar.as_deref(),
                                                    ) {
                                                        ex.avatar = gt.avatar;
                                                    }
                                                    ex.presentation.posting_restricted = gt.presentation.posting_restricted;
                                                    ex.is_group = true;
                                                } else {
                                                    list.push(gt);
                                                }
                                            }
                                        }
                                        Err(e) => {
                                            crate::logger::log_error("gui::refresh_groups", &e.to_string());
                                            errors.push(format!("Nhóm: {e}"));
                                        }
                                    }
                                    let uin = s.login.as_ref().map(|l| l.uin.as_str()).unwrap_or_default();
                                    let db_path = crate::store::db_path_for_account(uin);
                                    crate::store::load_history_into_threads(
                                        &db_path,
                                        &mut list,
                                        crate::store::MessageStore::PRELOAD_MSGS,
                                    );
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                        format!("⏳ Đang làm mới tin nhắn cho {} hội thoại (3/3)…", list.len()),
                                    ));
                                    ctx_clone.request_repaint();
                                    let mut fresh_ps = crate::chat::PollState::default();
                                    if let Err(e) =
                                        crate::chat::poll_new_messages(&s, &mut fresh_ps, &mut list)
                                            .await
                                    {
                                        crate::logger::log_error("gui::refresh_poll", &e.to_string());
                                        errors.push(format!("Tin nhắn: {e}"));
                                    }
                                    {
                                        let mut ps = poll_clone.lock().await;
                                        *ps = fresh_ps;
                                    }
                                    sync_mute_snapshot_for_session(
                                        &s,
                                        &mut list,
                                        &gui_tx_clone,
                                    )
                                    .await;
                                    if let Ok(pinned_resp) = crate::chat::get_pinned(&s).await {
                                        let pids = crate::chat::parse_pinned_conversations(&pinned_resp);
                                        crate::chat::apply_pinned_threads(&mut list, &pids);
                                        let _ = gui_tx_clone.send(GuiEvent::PinnedSnapshotSynced(pids));
                                    }
                                    let total_msgs: usize =
                                        list.iter().map(|t| t.messages.len()).sum();
                                    let n_threads = list.len();
                                    if session_matches_active(&s) {
                                        let _ = gui_tx_clone.send(GuiEvent::ThreadsUpdated(list));
                                        let _ = gui_tx_clone.send(GuiEvent::RefreshFinished {
                                            threads: n_threads,
                                            messages: total_msgs,
                                            errors,
                                            manual,
                                        });
                                        ctx_clone.request_repaint();
                                    }
                                }
                            });
                        }
                        WorkerCmd::PollMessages { known_threads } => {
                            static IS_POLLING: std::sync::atomic::AtomicBool =
                                std::sync::atomic::AtomicBool::new(false);
                            if IS_POLLING.swap(true, std::sync::atomic::Ordering::SeqCst) {
                                continue;
                            }
                            struct PollFlagGuard(&'static std::sync::atomic::AtomicBool);
                            impl Drop for PollFlagGuard {
                                fn drop(&mut self) {
                                    self.0.store(false, std::sync::atomic::Ordering::SeqCst);
                                }
                            }

                            let session_clone = session.clone();
                            let poll_clone = poll_state.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let _poll_guard = PollFlagGuard(&IS_POLLING);
                                let s = session_clone.lock().await.clone();
                                let poll_epoch = crate::account_manager::account_epoch();
                                let reset_epoch = current_poll_reset_epoch();
                                if s.login.is_some() && session_matches_active(&s) {
                                    let mut temp_threads: Vec<Thread> = known_threads
                                        .into_iter()
                                        .map(|(id, name, is_group)| Thread {
                                            presentation: Default::default(),
                                            unread: Default::default(),
                                            id,
                                            name,
                                            preview: String::new(),
                                            time: String::new(),
                                            avatar: None,
                                            is_group,
                                            messages: Vec::new(),
                                            vanish: None,
                                        })
                                        .collect();

                                    let mut poll_err: Option<anyhow::Error> = None;
                                    for _ in 0..3 {
                                        if !session_matches_active(&s)
                                            || crate::account_manager::account_epoch() != poll_epoch
                                        {
                                            break;
                                        }
                                        let mut ps_snap = { poll_clone.lock().await.clone() };
                                        let poll_res =
                                            crate::chat::get_chat_from_polling(&s, &mut ps_snap).await;
                                        if current_poll_reset_epoch() == reset_epoch {
                                            *poll_clone.lock().await = ps_snap;
                                        }
                                        match poll_res {
                                            Ok(lp_resp) => {
                                                crate::chat::merge_previews(
                                                    &mut temp_threads,
                                                    &lp_resp,
                                                );
                                                let data_node =
                                                    lp_resp.get("data").unwrap_or(&lp_resp);
                                                let sync_evs =
                                                    crate::chat::extract_mobile_sync_controls(
                                                        data_node,
                                                    );
                                                if !sync_evs.is_empty() {
                                                    let s_sync = s.clone();
                                                    let gui_tx_sync = gui_tx_clone.clone();
                                                    let ctx_sync = ctx_clone.clone();
                                                    tokio::spawn(async move {
                                                        handle_mobile_sync_controls(
                                                            sync_evs,
                                                            s_sync,
                                                            gui_tx_sync,
                                                            ctx_sync,
                                                            false,
                                                        )
                                                        .await;
                                                    });
                                                }
                                                let more = data_node
                                                    .get("more")
                                                    .and_then(serde_json::Value::as_i64)
                                                    .unwrap_or(0);
                                                let has_reset = data_node
                                                    .get("resetLastActionId")
                                                    .and_then(serde_json::Value::as_str)
                                                    .map(|r| r != "0" && !r.is_empty())
                                                    .unwrap_or(false);
                                                if more == 0 && !has_reset {
                                                    break;
                                                }
                                            }
                                            Err(e) => {
                                                poll_err = Some(e);
                                                break;
                                            }
                                        }
                                    }

                                    match poll_err {
                                        Some(e) => {
                                            if !session_matches_active(&s)
                                                || crate::account_manager::account_epoch() != poll_epoch
                                            {
                                                IS_POLLING.store(false, std::sync::atomic::Ordering::SeqCst);
                                                return;
                                            }
                                            if crate::session::SessionStatus::from_error(&e)
                                                == crate::session::SessionStatus::Expired
                                            {
                                                if QR_LOGIN_ACTIVE.load(std::sync::atomic::Ordering::SeqCst)
                                                    || !session_matches_active(&s)
                                                {
                                                    IS_POLLING.store(false, std::sync::atomic::Ordering::SeqCst);
                                                    return;
                                                }
                                                let should_request_qr = {
                                                    let mut sl = session_clone.lock().await;
                                                    if sl.login.is_none() {
                                                        false
                                                    } else {
                                                        sl.mark_expired();
                                                        let _ = sl.save_to_file("session.json");
                                                        sl.logout();
                                                        true
                                                    }
                                                };
                                                if should_request_qr
                                                    && !QR_LOGIN_ACTIVE.swap(true, std::sync::atomic::Ordering::SeqCst)
                                                {
                                                    let _ = gui_tx_clone.send(GuiEvent::SessionExpired(
                                                        "Phiên đăng nhập (zpw_sek) đã hết hạn".into(),
                                                    ));
                                                    ctx_clone.request_repaint();
                                                    if let Some(tx) = WORKER_TX.get() {
                                                        let _ = tx.send(WorkerCmd::RequestQr);
                                                    }
                                                }
                                            } else {
                                                // The session is untouched: report and retry on
                                                // the next poll instead of logging the user out.
                                                crate::logger::log_error(
                                                    "gui::poll_messages",
                                                    &e.to_string(),
                                                );
                                                let _ = gui_tx_clone.send(
                                                    GuiEvent::SessionUnreachable(e.to_string()),
                                                );
                                                ctx_clone.request_repaint();
                                            }
                                        }
                                        None => {
                                            if !session_matches_active(&s)
                                                || crate::account_manager::account_epoch() != poll_epoch
                                            {
                                                IS_POLLING.store(false, std::sync::atomic::Ordering::SeqCst);
                                                return;
                                            }
                                            temp_threads.retain(|t| !t.messages.is_empty());
                                            if !temp_threads.is_empty() {
                                                // Skip UI churn when nothing actually changed (#135:
                                                // every tick even with zero new messages).
                                                let fingerprint = |ts: &[Thread]| -> u64 {
                                                    use std::hash::{Hash, Hasher};
                                                    let mut h = std::collections::hash_map::DefaultHasher::new();
                                                    for th in ts {
                                                        th.id.hash(&mut h);
                                                        th.preview.hash(&mut h);
                                                        th.messages.len().hash(&mut h);
                                                        th.messages
                                                            .last()
                                                            .map(|m| m.id.clone())
                                                            .unwrap_or_default()
                                                            .hash(&mut h);
                                                        th.unread.last_seen_id.hash(&mut h);
                                                        th.unread.unread_ids.len().hash(&mut h);
                                                        th.unread.marked_unread.hash(&mut h);
                                                    }
                                                    h.finish()
                                                };
                                                static LAST_SENT: std::sync::Mutex<(u64, u64)> =
                                                    std::sync::Mutex::new((0, 0));
                                                let fp = fingerprint(&temp_threads);
                                                let is_fresh = match LAST_SENT.lock() {
                                                    Ok(mut g) => {
                                                        if *g == (poll_epoch, fp) {
                                                            false
                                                        } else {
                                                            *g = (poll_epoch, fp);
                                                            true
                                                        }
                                                    }
                                                    Err(_) => true,
                                                };
                                                if is_fresh && session_matches_active(&s) {
                                                    // Deliver polled messages to UI immediately without blocking on profile HTTP
                                                    let _ = gui_tx_clone
                                                        .send(GuiEvent::LiveThreadsUpdated(temp_threads.clone()));
                                                    ctx_clone.request_repaint();
                                                }
                                                let needs_resolve = temp_threads.iter().any(|t| {
                                                    !t.presentation.contact_name
                                                        && (t.name.is_empty()
                                                            || crate::chat::is_placeholder_thread_name(&t.name, &t.id)
                                                            || crate::chat::is_generic_thread_name(&t.name))
                                                });
                                                if needs_resolve {
                                                    crate::chat::resolve_thread_names(
                                                        &s,
                                                        &mut temp_threads,
                                                    )
                                                    .await;
                                                    if session_matches_active(&s)
                                                        && crate::account_manager::account_epoch() == poll_epoch
                                                    {
                                                        let _ = gui_tx_clone
                                                            .send(GuiEvent::ThreadsUpdated(temp_threads.clone()));
                                                        ctx_clone.request_repaint();
                                                    }
                                                }
                                                let rules = crate::api_mcp::load_autoreply_rules();
                                                if rules.iter().any(|r| r.enabled) {
                                                    for t in &temp_threads {
                                                        for m in &t.messages {
                                                            if !m.is_outgoing {
                                                                if let Some(matched) = crate::api_mcp::match_autoreply_rule(&rules, &m.text, t.is_group) {
                                                                    let reply_text = matched.reply_text;
                                                                    let client_id = crate::chat::next_client_message_id();
                                                                    let res = if t.is_group {
                                                                        crate::chat::send_group_message_with_client_id(&s, &t.id, &reply_text, client_id).await
                                                                    } else {
                                                                        crate::chat::send_message_with_client_id(&s, &t.id, &reply_text, client_id).await
                                                                    };
                                                                    if let Ok(resp) = res {
                                                                        if resp_error_code(&resp).is_none() {
                                                                            let msg_id = extract_msg_id(&resp);
                                                                            let _ = gui_tx_clone.send(GuiEvent::MessageSent {
                                                                                client_message_id: client_id.to_string(),
                                                                                thread_id: t.id.clone(),
                                                                                text: reply_text,
                                                                                msg_id,
                                                                            });
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                IS_POLLING.store(false, std::sync::atomic::Ordering::SeqCst);
                            });
                        }
                        WorkerCmd::SyncHistory { threads } => {
                            use std::sync::atomic::Ordering;
                            if crate::history_sync::RUNNING.swap(true, Ordering::SeqCst) {
                                continue;
                            }
                            crate::history_sync::CANCEL.store(false, Ordering::Relaxed);
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let uin = s
                                    .login
                                    .as_ref()
                                    .map(|l| l.uin.as_str())
                                    .unwrap_or_default()
                                    .to_string();
                                let total = threads.len();
                                let mut added = 0;
                                let mut errors = Vec::new();
                                let mut synced_threads = Vec::with_capacity(total);
                                for (i, (id, name, is_group)) in threads.into_iter().enumerate() {
                                    if crate::history_sync::CANCEL.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                        "Đang đồng bộ {}/{total} · {name}",
                                        i + 1
                                    )));
                                    ctx_clone.request_repaint();
                                    let mut t = Thread {
                                        id,
                                        name,
                                        preview: String::new(),
                                        time: String::new(),
                                        avatar: None,
                                        is_group,
                                        messages: Vec::new(),
                                        ..Default::default()
                                    };
                                    match crate::history_sync::sync_thread(&s, &mut t).await {
                                        Ok(n) => {
                                            added += n;
                                            if !t.messages.is_empty() {
                                                synced_threads.push(t);
                                            }
                                        }
                                        Err(e) => errors.push(format!("{}: {e}", t.name)),
                                    }
                                }
                                let db_path = crate::store::db_path_for_account(&uin);
                                let uin_cache = uin.clone();
                                if let Ok(updated_threads) = tokio::task::spawn_blocking(move || {
                                    let mut updated_threads = crate::chat::load_threads_cache_for(&uin_cache);
                                    crate::store::load_history_into_threads(
                                        &db_path,
                                        &mut updated_threads,
                                        crate::store::MessageStore::PRELOAD_MSGS,
                                    );
                                    for synced in synced_threads {
                                        if let Some(existing) =
                                            updated_threads.iter_mut().find(|x| x.id == synced.id)
                                        {
                                            crate::chat::merge_thread_into(existing, synced, false);
                                        } else {
                                            updated_threads.push(synced);
                                        }
                                    }
                                    crate::chat::save_threads_cache_for(&uin_cache, &updated_threads);
                                    updated_threads
                                })
                                .await
                                {
                                    if session_matches_active(&s) {
                                        let _ = gui_tx_clone.send(GuiEvent::ThreadsUpdated(updated_threads));
                                    }
                                }
                                if session_matches_active(&s) {
                                    let _ = gui_tx_clone.send(GuiEvent::SyncFinished {
                                        added,
                                        errors,
                                        cancelled: crate::history_sync::CANCEL.load(Ordering::Relaxed),
                                    });
                                    ctx_clone.request_repaint();
                                }
                                crate::history_sync::RUNNING.store(false, Ordering::SeqCst);
                            });
                        }
                        WorkerCmd::LoadGroupHistory {
                            group_id,
                            is_group,
                            have,
                            user_initiated,
                        } => {
                            let poll_epoch = crate::account_manager::account_epoch();
                            let admission_wipe_gen =
                                history_wipe_gen.load(std::sync::atomic::Ordering::SeqCst);
                            let inflight_key =
                                (poll_epoch, admission_wipe_gen, group_id.clone());
                            let initial_req = HistoryLoadRequest {
                                is_group,
                                have,
                                user_initiated,
                            };
                            let owner_id = history_load_seq
                                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            {
                                let mut map = history_load_inflight
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner());
                                if let Some(entry) = map.get_mut(&inflight_key) {
                                    if user_initiated {
                                        entry.followup_explicit = Some(initial_req);
                                    } else {
                                        entry.followup_refresh = Some(initial_req);
                                    }
                                    continue;
                                }
                                map.insert(
                                    inflight_key.clone(),
                                    HistoryLoadInflightEntry {
                                        owner_id,
                                        followup_explicit: None,
                                        followup_refresh: None,
                                    },
                                );
                            }
                            type HistoryLoadInflightMap = std::sync::Arc<
                                std::sync::Mutex<
                                    std::collections::HashMap<
                                        (u64, u64, String),
                                        HistoryLoadInflightEntry,
                                    >,
                                >,
                            >;
                            struct HistoryLoadInflightGuard {
                                map: HistoryLoadInflightMap,
                                key: (u64, u64, String),
                                owner_id: u64,
                            }
                            impl Drop for HistoryLoadInflightGuard {
                                fn drop(&mut self) {
                                    let mut map = self
                                        .map
                                        .lock()
                                        .unwrap_or_else(|e| e.into_inner());
                                    if map
                                        .get(&self.key)
                                        .is_some_and(|entry| entry.owner_id == self.owner_id)
                                    {
                                        map.remove(&self.key);
                                    }
                                }
                            }
                            let inflight_guard = HistoryLoadInflightGuard {
                                map: std::sync::Arc::clone(&history_load_inflight),
                                key: inflight_key.clone(),
                                owner_id,
                            };
                            let inflight_map_clone = std::sync::Arc::clone(&history_load_inflight);
                            let db_window_map_clone = std::sync::Arc::clone(&history_db_min_window);
                            let cloud_resume_map_clone =
                                std::sync::Arc::clone(&history_cloud_resume);
                            let pending_persist_map_clone =
                                std::sync::Arc::clone(&history_pending_persist);
                            let wipe_gen_clone = std::sync::Arc::clone(&history_wipe_gen);
                            let wipe_gate_clone = std::sync::Arc::clone(&history_wipe_gate);
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let _inflight_guard = inflight_guard;
                                let mut current_req = initial_req;
                                let mut delivered_count = current_req.have;
                                loop {
                                    let mut performed_open_refresh = false;
                                    let s = session_clone.lock().await.clone();
                                    let account_still_active = s.login.is_some()
                                        && session_matches_active(&s)
                                        && crate::account_manager::account_epoch() == poll_epoch
                                        && wipe_gen_clone.load(std::sync::atomic::Ordering::SeqCst)
                                            == admission_wipe_gen;
                                    if account_still_active {
                                        let is_send2me = s
                                            .login
                                            .as_ref()
                                            .map(|l| {
                                                !l.send2me_id.is_empty()
                                                    && l.send2me_id == group_id
                                            })
                                            .unwrap_or(false);
                                        let uin = s
                                            .login
                                            .as_ref()
                                            .map(|l| l.uin.clone())
                                            .unwrap_or_default();
                                        let db_path = crate::store::db_path_for_account(&uin);
                                        let min_window = db_window_map_clone
                                            .lock()
                                            .unwrap_or_else(|e| e.into_inner())
                                            .get(&inflight_key)
                                            .copied()
                                            .unwrap_or(0);
                                        let load_limit =
                                            crate::history_sync::compute_local_db_window(
                                                current_req.have,
                                                min_window,
                                            );
                                        let gid_db = group_id.clone();
                                        let db_path_read = db_path.clone();
                                        let req_is_group = current_req.is_group;
                                        let db_join = tokio::task::spawn_blocking(move || {
                                            let mut thread = Thread {
                                                presentation: Default::default(),
                                                unread: Default::default(),
                                                id: gid_db.clone(),
                                                name: String::new(),
                                                preview: String::new(),
                                                time: String::new(),
                                                avatar: None,
                                                is_group: req_is_group && !is_send2me,
                                                messages: Vec::new(),
                                                vanish: None,
                                            };
                                            let store =
                                                crate::store::MessageStore::open(&db_path_read)
                                                    .map_err(|e| e.to_string())?;
                                            let raw_rows = store
                                                .hydrate_single_thread(&mut thread, load_limit)
                                                .map_err(|e| e.to_string())?;
                                            let oldest = store.oldest_msg_id(&gid_db);
                                            Ok::<(Thread, usize, Option<String>), String>((
                                                thread, raw_rows, oldest,
                                            ))
                                        })
                                        .await;

                                        let mut join_failed = false;
                                        let (mut t, raw_db_rows, db_oldest, db_read_ok, local_db_err) =
                                            match db_join {
                                                Ok(Ok((thread, raw_rows, oldest))) => {
                                                    (thread, raw_rows, oldest, true, None)
                                                }
                                                Ok(Err(db_err)) => (
                                                    Thread {
                                                        id: group_id.clone(),
                                                        is_group: current_req.is_group
                                                            && !is_send2me,
                                                        ..Default::default()
                                                    },
                                                    0,
                                                    None,
                                                    false,
                                                    Some(db_err),
                                                ),
                                                Err(je) => {
                                                    join_failed = true;
                                                    let _wipe_lock = wipe_gate_clone
                                                        .lock()
                                                        .unwrap_or_else(|e| e.into_inner());
                                                    if session_matches_active(&s)
                                                        && crate::account_manager::account_epoch()
                                                            == poll_epoch
                                                        && wipe_gen_clone.load(
                                                            std::sync::atomic::Ordering::SeqCst,
                                                        ) == admission_wipe_gen
                                                    {
                                                        if current_req.user_initiated {
                                                            let _ = gui_tx_clone.send(
                                                                GuiEvent::HistoryStatusUpdate {
                                                                    text: format!(
                                                                        "⚠️ Không thể đọc lịch sử trên máy ({je}) — bấm lại để thử lại"
                                                                    ),
                                                                    account_uin: uin.clone(),
                                                                },
                                                            );
                                                        }
                                                        let _ = gui_tx_clone.send(
                                                            GuiEvent::HistoryLoadFinished {
                                                                thread_id: group_id.clone(),
                                                                account_uin: uin.clone(),
                                                                completed: false,
                                                            },
                                                        );
                                                        ctx_clone.request_repaint();
                                                    }
                                                    (
                                                        Thread::default(),
                                                        0,
                                                        None,
                                                        false,
                                                        Some(je.to_string()),
                                                    )
                                                }
                                            };

                                        if !join_failed {
                                            let pending_unsaved = pending_persist_map_clone
                                                .lock()
                                                .unwrap_or_else(|e| e.into_inner())
                                                .get(&inflight_key)
                                                .cloned();
                                            let has_pending_unsaved = pending_unsaved.is_some();
                                            if let Some(pending_t) = pending_unsaved {
                                                crate::chat::merge_thread_into(
                                                    &mut t, pending_t, false,
                                                );
                                            }
                                            let loaded_from_db = t.messages.len();
                                            type StoredMsgFingerprint = (
                                                String,
                                                String,
                                                String,
                                                String,
                                                String,
                                                i64,
                                                bool,
                                                String,
                                            );
                                            let persisted_fp = |msgs: &[crate::chat::ChatMessage]| -> Vec<StoredMsgFingerprint> {
                                                msgs.iter()
                                                    .map(|m| {
                                                        let sm = crate::store::StoredMessage::from(m);
                                                        (
                                                            sm.msg_id,
                                                            sm.sender_id,
                                                            sm.sender_name,
                                                            sm.text,
                                                            sm.msg_type,
                                                            sm.ts,
                                                            sm.is_outgoing,
                                                            sm.raw_json,
                                                        )
                                                    })
                                                    .collect()
                                            };
                                            let before_remote_fp = persisted_fp(&t.messages);
                                            let mut api_error: Option<String> = None;
                                            let mut server_exhausted = false;
                                            let mut hit_page_cap_with_more = false;
                                            let mut ran_older_walk = false;
                                            let mut older_walk_changed = false;
                                            let mut pending_resume_checkpoint: Option<(String, bool)> =
                                                None;
                                            let is_cloud_backed =
                                                current_req.is_group || is_send2me;

                                            let cloud_open_refresh =
                                                is_cloud_backed && !current_req.user_initiated;
                                            if !is_cloud_backed
                                                && !current_req.user_initiated
                                                && db_read_ok
                                            {
                                                performed_open_refresh = true;
                                            }

                                            if loaded_from_db <= current_req.have
                                                || cloud_open_refresh
                                            {
                                                if !is_cloud_backed
                                                    && current_req.user_initiated
                                                    && loaded_from_db <= current_req.have
                                                {
                                                    let mut one_list = vec![t.clone()];
                                                    let mut any_ok = false;
                                                    let mut last_err: Option<String> = None;
                                                    match crate::chat::get_last_msgs(
                                                        &s,
                                                        std::slice::from_ref(&group_id),
                                                    )
                                                    .await
                                                    {
                                                        Ok(resp) => {
                                                            any_ok = true;
                                                            crate::chat::merge_previews(
                                                                &mut one_list,
                                                                &resp,
                                                            );
                                                        }
                                                        Err(e) => {
                                                            last_err = Some(e.to_string());
                                                        }
                                                    }
                                                    match crate::chat::get_last_msgs(&s, &[]).await
                                                    {
                                                        Ok(resp_all) => {
                                                            any_ok = true;
                                                            crate::chat::merge_previews(
                                                                &mut one_list,
                                                                &resp_all,
                                                            );
                                                        }
                                                        Err(e) => {
                                                            if last_err.is_none() {
                                                                last_err = Some(e.to_string());
                                                            }
                                                        }
                                                    }
                                                    if !any_ok {
                                                        api_error = last_err;
                                                    }
                                                    if let Some(updated) = one_list
                                                        .into_iter()
                                                        .find(|x| x.id == group_id)
                                                    {
                                                        t = updated;
                                                    }
                                                }
                                                if is_cloud_backed {
                                                    const MAX_CLOUD_PAGES: usize = 10;
                                                    let mut remaining_pages = MAX_CLOUD_PAGES;
                                                    let saved_resume = if wipe_gen_clone
                                                        .load(std::sync::atomic::Ordering::SeqCst)
                                                        == admission_wipe_gen
                                                    {
                                                        cloud_resume_map_clone
                                                            .lock()
                                                            .unwrap_or_else(|e| e.into_inner())
                                                            .get(&inflight_key)
                                                            .cloned()
                                                    } else {
                                                        None
                                                    };
                                                    let (mut cursor_id, mut is_old) =
                                                        if let Some((sc, sio)) = saved_resume {
                                                            (Some(sc), sio)
                                                        } else {
                                                            let cid = crate::history_sync::oldest_server_msg_id(
                                                                &t.messages,
                                                            )
                                                            .or_else(|| {
                                                                db_oldest.filter(|id| {
                                                                    crate::history_sync::is_server_msg_id(id)
                                                                })
                                                            });
                                                            (cid, false)
                                                        };
                                                    let had_local_cursor = cursor_id.is_some();
                                                    let mut can_walk_back = had_local_cursor
                                                        && loaded_from_db <= current_req.have;

                                                    if cursor_id.is_none() || cloud_open_refresh {
                                                        remaining_pages =
                                                            remaining_pages.saturating_sub(1);
                                                        match crate::chat::get_cloud_messages(
                                                            &s,
                                                            &group_id,
                                                            "9223372036854775808",
                                                            false,
                                                            50,
                                                        )
                                                        .await
                                                        {
                                                            Ok(cm_resp) => {
                                                                performed_open_refresh = true;
                                                                crate::chat::merge_group_history(
                                                                    &mut t, &cm_resp,
                                                                );
                                                                let (
                                                                    has_more,
                                                                    next_is_old,
                                                                    server_cursor,
                                                                ) = crate::chat::parse_cloud_page_meta(
                                                                    &cm_resp,
                                                                );
                                                                if !had_local_cursor {
                                                                    is_old = next_is_old;
                                                                    cursor_id =
                                                                        crate::history_sync::oldest_server_msg_id(
                                                                            &t.messages,
                                                                        )
                                                                        .or_else(|| {
                                                                            server_cursor.filter(|id| {
                                                                                crate::history_sync::is_server_msg_id(id)
                                                                            })
                                                                        });
                                                                    can_walk_back = has_more
                                                                        && cursor_id.is_some();
                                                                    if !has_more {
                                                                        server_exhausted = true;
                                                                    } else if cursor_id.is_none() {
                                                                        api_error = Some(
                                                                            "Con trỏ phân trang từ máy chủ không hợp lệ"
                                                                                .into(),
                                                                        );
                                                                    }
                                                                } else if !has_more
                                                                    && loaded_from_db == 0
                                                                {
                                                                    server_exhausted = true;
                                                                    can_walk_back = false;
                                                                } else if t.messages.len()
                                                                    > current_req.have
                                                                {
                                                                    can_walk_back = false;
                                                                }
                                                            }
                                                            Err(e)
                                                                if crate::chat::is_cloud_stop_retry(
                                                                    &e,
                                                                ) =>
                                                            {
                                                                performed_open_refresh = true;
                                                                if !had_local_cursor {
                                                                    server_exhausted = true;
                                                                }
                                                                can_walk_back = false;
                                                            }
                                                            Err(e) => {
                                                                api_error = Some(e.to_string());
                                                                can_walk_back = false;
                                                            }
                                                        }
                                                    }

                                                    if api_error.is_none()
                                                        && can_walk_back
                                                        && remaining_pages > 0
                                                    {
                                                        ran_older_walk = true;
                                                        let before_walk_fp =
                                                            persisted_fp(&t.messages);
                                                        let page_offset =
                                                            MAX_CLOUD_PAGES - remaining_pages;
                                                        let mut cursor = cursor_id.unwrap_or_else(
                                                            || "9223372036854775808".into(),
                                                        );
                                                        let mut walked_to_more = false;
                                                        for page in 1..=remaining_pages {
                                                            if !session_matches_active(&s)
                                                                || crate::account_manager::account_epoch()
                                                                    != poll_epoch
                                                                || wipe_gen_clone.load(
                                                                    std::sync::atomic::Ordering::SeqCst,
                                                                ) != admission_wipe_gen
                                                            {
                                                                walked_to_more = false;
                                                                break;
                                                            }
                                                            let prev_len = t.messages.len();
                                                            let cm_old =
                                                                match crate::chat::get_cloud_messages(
                                                                    &s,
                                                                    &group_id,
                                                                    &cursor,
                                                                    is_old,
                                                                    50,
                                                                )
                                                                .await
                                                                {
                                                                    Ok(resp) => resp,
                                                                    Err(e)
                                                                        if crate::chat::is_cloud_stop_retry(&e) =>
                                                                    {
                                                                        server_exhausted = true;
                                                                        walked_to_more = false;
                                                                        break;
                                                                    }
                                                                    Err(e) => {
                                                                        api_error =
                                                                            Some(e.to_string());
                                                                        walked_to_more = false;
                                                                        break;
                                                                    }
                                                                };
                                                            crate::chat::merge_group_history(
                                                                &mut t, &cm_old,
                                                            );
                                                            let new_len = t.messages.len();
                                                            {
                                                                let _wipe_lock = wipe_gate_clone
                                                                    .lock()
                                                                    .unwrap_or_else(|e| {
                                                                        e.into_inner()
                                                                    });
                                                                if session_matches_active(&s)
                                                                    && crate::account_manager::account_epoch()
                                                                        == poll_epoch
                                                                    && wipe_gen_clone.load(
                                                                        std::sync::atomic::Ordering::SeqCst,
                                                                    ) == admission_wipe_gen
                                                                {
                                                                    let display_page =
                                                                        page_offset + page;
                                                                    let _ = gui_tx_clone.send(
                                                                        GuiEvent::HistoryStatusUpdate {
                                                                            text: format!(
                                                                                "⏳ Đang đồng bộ lịch sử cũ (trang {display_page}/{MAX_CLOUD_PAGES} — {new_len} tin nhắn)…"
                                                                            ),
                                                                            account_uin: uin.clone(),
                                                                        },
                                                                    );
                                                                    ctx_clone.request_repaint();
                                                                }
                                                            }
                                                            let (
                                                                more_after,
                                                                next_is_old,
                                                                resp_cursor,
                                                            ) = crate::chat::parse_cloud_page_meta(
                                                                &cm_old,
                                                            );
                                                            let next_cursor = resp_cursor
                                                                .filter(|nc| {
                                                                    crate::history_sync::is_server_msg_id(nc)
                                                                        && nc != &cursor
                                                                })
                                                                .or_else(|| {
                                                                    crate::history_sync::oldest_server_msg_id(
                                                                        &t.messages,
                                                                    )
                                                                    .filter(|nc| nc != &cursor)
                                                                });
                                                            match crate::history_sync::next_cloud_page_action(
                                                                &cursor,
                                                                is_old,
                                                                prev_len,
                                                                new_len,
                                                                more_after,
                                                                next_is_old,
                                                                next_cursor,
                                                            ) {
                                                                crate::history_sync::CloudPageAction::SwitchToOldStorage => {
                                                                    is_old = true;
                                                                    walked_to_more = true;
                                                                }
                                                                crate::history_sync::CloudPageAction::Continue {
                                                                    next_cursor: nc,
                                                                    next_is_old: nio,
                                                                } => {
                                                                    cursor = nc;
                                                                    is_old = nio;
                                                                    walked_to_more = true;
                                                                }
                                                                crate::history_sync::CloudPageAction::Stalled => {
                                                                    api_error = Some(
                                                                        "Con trỏ phân trang từ máy chủ không tiến thêm"
                                                                            .into(),
                                                                    );
                                                                    walked_to_more = false;
                                                                    break;
                                                                }
                                                                crate::history_sync::CloudPageAction::Exhausted => {
                                                                    server_exhausted = true;
                                                                    walked_to_more = false;
                                                                    break;
                                                                }
                                                            }
                                                            tokio::time::sleep(
                                                                std::time::Duration::from_millis(
                                                                    150,
                                                                ),
                                                            )
                                                            .await;
                                                        }
                                                        older_walk_changed =
                                                            persisted_fp(&t.messages)
                                                                != before_walk_fp;
                                                        if walked_to_more {
                                                            hit_page_cap_with_more = true;
                                                            pending_resume_checkpoint =
                                                                Some((cursor, is_old));
                                                        }
                                                    }
                                                }
                                            }
                                            let mut metadata_resolved = false;
                                            if current_req.is_group
                                                && !is_send2me
                                                && (crate::chat::is_generic_thread_name(&t.name)
                                                    || t.avatar.as_deref().unwrap_or("").is_empty())
                                            {
                                                let before_name = t.name.clone();
                                                let before_avatar = t.avatar.clone();
                                                crate::chat::resolve_thread_names(
                                                    &s,
                                                    std::slice::from_mut(&mut t),
                                                )
                                                .await;
                                                metadata_resolved = t.name != before_name
                                                    || t.avatar != before_avatar;
                                            }
                                            let cnt = t.messages.len();
                                            let has_thread_payload =
                                                !t.messages.is_empty() || !t.name.is_empty();
                                            let remote_msgs_changed =
                                                persisted_fp(&t.messages) != before_remote_fp;
                                            let needs_persist = has_thread_payload
                                                && (remote_msgs_changed
                                                    || metadata_resolved
                                                    || has_pending_unsaved);
                                            if !db_read_ok && cnt <= current_req.have {
                                                api_error = api_error.or(local_db_err);
                                            }
                                            let mut persist_err: Option<String> = None;
                                            if needs_persist {
                                                let snapshot = t.clone();
                                                let db_path_write = db_path.clone();
                                                let wipe_gate_write =
                                                    std::sync::Arc::clone(&wipe_gate_clone);
                                                let wipe_gen_write =
                                                    std::sync::Arc::clone(&wipe_gen_clone);
                                                match tokio::task::spawn_blocking(move || {
                                                    let _wipe_lock = wipe_gate_write
                                                        .lock()
                                                        .unwrap_or_else(|e| e.into_inner());
                                                    if wipe_gen_write
                                                        .load(std::sync::atomic::Ordering::SeqCst)
                                                        != admission_wipe_gen
                                                    {
                                                        return Ok::<(), String>(());
                                                    }
                                                    let mut store =
                                                        crate::store::MessageStore::open(
                                                            &db_path_write,
                                                        )
                                                        .map_err(|e| e.to_string())?;
                                                    crate::store::persist_received_messages(
                                                        &mut store,
                                                        std::slice::from_ref(&snapshot),
                                                    )
                                                    .map_err(|e| e.to_string())?;
                                                    Ok::<(), String>(())
                                                })
                                                .await
                                                {
                                                    Ok(Ok(())) => {}
                                                    Ok(Err(e)) => persist_err = Some(e),
                                                    Err(e) => persist_err = Some(e.to_string()),
                                                }
                                            }
                                            let _wipe_lock = wipe_gate_clone
                                                .lock()
                                                .unwrap_or_else(|e| e.into_inner());
                                            let wipe_still_unchanged = wipe_gen_clone
                                                .load(std::sync::atomic::Ordering::SeqCst)
                                                == admission_wipe_gen;
                                            if wipe_still_unchanged {
                                                if persist_err.is_some() {
                                                    let mut pending_map = pending_persist_map_clone
                                                        .lock()
                                                        .unwrap_or_else(|e| e.into_inner());
                                                    pending_map
                                                        .insert(inflight_key.clone(), t.clone());
                                                } else {
                                                    pending_persist_map_clone
                                                        .lock()
                                                        .unwrap_or_else(|e| e.into_inner())
                                                        .remove(&inflight_key);
                                                    {
                                                        let mut win_map = db_window_map_clone
                                                            .lock()
                                                            .unwrap_or_else(|e| e.into_inner());
                                                        if db_read_ok {
                                                            if let Some(next_win) =
                                                                crate::history_sync::next_escalated_db_window(
                                                                    load_limit,
                                                                    raw_db_rows,
                                                                    cnt,
                                                                    current_req.have,
                                                                )
                                                            {
                                                                win_map.insert(
                                                                    inflight_key.clone(),
                                                                    next_win,
                                                                );
                                                            } else {
                                                                win_map.remove(&inflight_key);
                                                            }
                                                        }
                                                    }
                                                    {
                                                        let mut resume_map = cloud_resume_map_clone
                                                            .lock()
                                                            .unwrap_or_else(|e| e.into_inner());
                                                        if let Some(cp) = pending_resume_checkpoint
                                                        {
                                                            resume_map
                                                                .insert(inflight_key.clone(), cp);
                                                        } else if server_exhausted
                                                            || (ran_older_walk
                                                                && older_walk_changed)
                                                        {
                                                            resume_map.remove(&inflight_key);
                                                        }
                                                    }
                                                }
                                                if session_matches_active(&s)
                                                    && crate::account_manager::account_epoch()
                                                        == poll_epoch
                                                {
                                                    if has_thread_payload {
                                                        delivered_count = delivered_count.max(cnt);
                                                        let _ = gui_tx_clone.send(
                                                            GuiEvent::HistoryThreadsLoaded {
                                                                threads: vec![t],
                                                                account_uin: uin.clone(),
                                                            },
                                                        );
                                                    }
                                                    let effective_raw_rows = if db_read_ok {
                                                        raw_db_rows
                                                    } else {
                                                        load_limit
                                                    };
                                                    let completed_ok = api_error.is_none()
                                                        && persist_err.is_none()
                                                        && db_read_ok
                                                        && !(hit_page_cap_with_more
                                                            && cnt <= current_req.have);
                                                    if let Some(err) = persist_err {
                                                        let _ = gui_tx_clone.send(
                                                            GuiEvent::HistoryStatusUpdate {
                                                                text: format!(
                                                                    "⚠️ Không thể lưu lịch sử vào máy ({err}) — bấm lại để thử lại"
                                                                ),
                                                                account_uin: uin.clone(),
                                                            },
                                                        );
                                                    } else if hit_page_cap_with_more
                                                        && cnt <= current_req.have
                                                        && api_error.is_none()
                                                    {
                                                        let _ = gui_tx_clone.send(
                                                            GuiEvent::HistoryStatusUpdate {
                                                                text: "⏳ Vẫn còn tin nhắn cũ hơn phía sau — bấm 'Tải thêm' để tiếp tục quét"
                                                                    .into(),
                                                                account_uin: uin.clone(),
                                                            },
                                                        );
                                                    } else {
                                                        match crate::history_sync::decide_history_load_outcome(
                                                            is_cloud_backed,
                                                            current_req.user_initiated,
                                                            current_req.have,
                                                            cnt,
                                                            effective_raw_rows,
                                                            load_limit,
                                                            server_exhausted,
                                                            api_error.is_some(),
                                                        ) {
                                                            crate::history_sync::HistoryLoadOutcome::LoadedMore {
                                                                added,
                                                            } => {
                                                                let _ = gui_tx_clone.send(
                                                                    GuiEvent::HistoryStatusUpdate {
                                                                        text: format!(
                                                                            "✅ Đã tải thêm {added} tin nhắn cũ ({cnt} tin trong hội thoại)"
                                                                        ),
                                                                        account_uin: uin.clone(),
                                                                    },
                                                                );
                                                            }
                                                            crate::history_sync::HistoryLoadOutcome::TransientError => {
                                                                if let Some(err) = api_error {
                                                                    let _ = gui_tx_clone.send(
                                                                        GuiEvent::HistoryStatusUpdate {
                                                                            text: format!(
                                                                                "⚠️ Không thể tải thêm tin nhắn cũ ({err}) — bấm lại để thử lại"
                                                                            ),
                                                                            account_uin: uin.clone(),
                                                                        },
                                                                    );
                                                                }
                                                            }
                                                            crate::history_sync::HistoryLoadOutcome::ReachedStart => {
                                                                let _ = gui_tx_clone.send(
                                                                    GuiEvent::HistoryReachedStart {
                                                                        thread_id: group_id.clone(),
                                                                        account_uin: uin.clone(),
                                                                    },
                                                                );
                                                            }
                                                            crate::history_sync::HistoryLoadOutcome::DirectChatLocalExhausted => {
                                                                let _ = gui_tx_clone.send(
                                                                    GuiEvent::HistoryStatusUpdate {
                                                                        text: "ℹ️ Đã hiển thị toàn bộ tin nhắn 1-1 đã lưu trên máy. Dùng 'Đồng bộ tin nhắn từ điện thoại' trong Cài đặt để lấy thêm tin cũ."
                                                                            .into(),
                                                                        account_uin: uin.clone(),
                                                                    },
                                                                );
                                                            }
                                                            crate::history_sync::HistoryLoadOutcome::Silent => {}
                                                        }
                                                    }
                                                    let _ = gui_tx_clone.send(
                                                        GuiEvent::HistoryLoadFinished {
                                                            thread_id: group_id.clone(),
                                                            account_uin: uin,
                                                            completed: completed_ok,
                                                        },
                                                    );
                                                    ctx_clone.request_repaint();
                                                }
                                            }
                                        }
                                    }
                                    // Atomic handoff: pop same-generation follow-up or remove entry under one lock.
                                    let next_req = {
                                        let mut map = inflight_map_clone
                                            .lock()
                                            .unwrap_or_else(|e| e.into_inner());
                                        let same_gen = crate::account_manager::account_epoch()
                                            == poll_epoch
                                            && wipe_gen_clone
                                                .load(std::sync::atomic::Ordering::SeqCst)
                                                == admission_wipe_gen;
                                        let followup = if same_gen {
                                            map.get_mut(&inflight_key)
                                                .filter(|e| e.owner_id == owner_id)
                                                .and_then(|entry| {
                                                    if performed_open_refresh {
                                                        entry.followup_refresh = None;
                                                    }
                                                    entry
                                                        .followup_explicit
                                                        .take()
                                                        .or_else(|| entry.followup_refresh.take())
                                                })
                                        } else {
                                            None
                                        };
                                        if followup.is_none()
                                            && map
                                                .get(&inflight_key)
                                                .is_some_and(|e| e.owner_id == owner_id)
                                        {
                                            map.remove(&inflight_key);
                                        }
                                        followup
                                    };
                                    match next_req {
                                        Some(mut req) => {
                                            req.have = req.have.max(delivered_count);
                                            current_req = req;
                                        }
                                        None => break,
                                    }
                                }
                            });
                        }
                        WorkerCmd::SendMessage {
                            to_id,
                            text,
                            is_group,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let client_id = crate::chat::next_client_message_id();
                                if let Some(found_url) = crate::chat::extract_first_url(&text) {
                                    let meta = crate::chat::parse_link_metadata(&s, &found_url)
                                        .await
                                        .unwrap_or_else(|_| crate::chat::LinkMetadata {
                                            url: found_url.clone(),
                                            title: found_url.clone(),
                                            desc: String::new(),
                                            thumb: String::new(),
                                            src: "Liên kết".into(),
                                        });
                                    let _ =
                                        gui_tx_clone.send(GuiEvent::LinkPreviewReady(meta.clone()));
                                    match crate::chat::send_link_message_with_client_id(
                                        &s, &to_id, &text, &meta, is_group, client_id)
                                    .await
                                    {
                                        Ok(resp) => {
                                            let msg_id = extract_msg_id(&resp);
                                            let now = crate::ui::clock();
                                            let final_id = if msg_id.is_empty() {
                                                format!("out_{client_id}")
                                            } else {
                                                msg_id
                                            };
                                            let msg = ChatMessage {
                                                id: final_id,
                                                client_message_id: client_id.to_string(),
                                                sender: "Tôi".into(),
                                                text,
                                                time: now,
                                                is_outgoing: true,
                                                ts: (crate::login::unix_now() * 1000),
                                                delivery: crate::message_model::DeliveryState::ServerAccepted,
                                                link_url: Some(meta.url),
                                                link_title: if meta.title.is_empty() {
                                                    None
                                                } else {
                                                    Some(meta.title)
                                                },
                                                link_desc: if meta.desc.is_empty() {
                                                    None
                                                } else {
                                                    Some(meta.desc)
                                                },
                                                link_thumb: if meta.thumb.is_empty() {
                                                    None
                                                } else {
                                                    Some(meta.thumb)
                                                },
                                                link_src: if meta.src.is_empty() {
                                                    None
                                                } else {
                                                    Some(meta.src)
                                                },
                                                ..Default::default()
                                            };
                                            let _ = gui_tx_clone.send(GuiEvent::AttachmentSent {
                                                thread_id: to_id,
                                                msg: Box::new(msg),
                                            });
                                            ctx_clone.request_repaint();
                                            return;
                                        }
                                        Err(e) => {
                                            let err_s = e.to_string();
                                            crate::logger::log_error("gui::send_link", &err_s);
                                            let _ = gui_tx_clone.send(GuiEvent::SendFailed {
                                                thread_id: to_id,
                                                text,
                                                error: err_s,
                                            });
                                            ctx_clone.request_repaint();
                                            return;
                                        }
                                    }
                                }

                                let res = if is_group {
                                    crate::chat::send_group_message_with_client_id(&s, &to_id, &text, client_id).await
                                } else {
                                    crate::chat::send_message_with_client_id(&s, &to_id, &text, client_id).await
                                };
                                match res {
                                    Ok(resp) => {
                                        let msg_id = extract_msg_id(&resp);
                                        let _ = gui_tx_clone.send(GuiEvent::MessageSent {
                                            client_message_id: client_id.to_string(),
                                            thread_id: to_id,
                                            text,
                                            msg_id,
                                        });
                                        ctx_clone.request_repaint();
                                    }
                                    Err(e) => {
                                        let err_s = e.to_string();
                                        crate::logger::log_error("gui::send_message", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::SendFailed {
                                            thread_id: to_id,
                                            text,
                                            error: err_s.clone(),
                                        });
                                        if crate::session::SessionStatus::from_error(&e)
                                            == crate::session::SessionStatus::Expired
                                            && !QR_LOGIN_ACTIVE.load(std::sync::atomic::Ordering::SeqCst)
                                                && session_matches_active(&s)
                                            {
                                                let had_login = {
                                                    let mut sl = session_clone.lock().await;
                                                    if sl.login.is_none() {
                                                        false
                                                    } else {
                                                        sl.mark_expired();
                                                        let _ = sl.save_to_file("session.json");
                                                        sl.logout();
                                                        true
                                                    }
                                                };
                                                if had_login
                                                    && !QR_LOGIN_ACTIVE.swap(true, std::sync::atomic::Ordering::SeqCst)
                                                {
                                                    let _ = gui_tx_clone.send(GuiEvent::SessionExpired(
                                                        "Không thể gửi vì phiên zpw_sek đã hết hạn".into(),
                                                    ));
                                                    if let Some(tx) = WORKER_TX.get() {
                                                        let _ = tx.send(WorkerCmd::RequestQr);
                                                    }
                                                }
                                            }
                                        ctx_clone.request_repaint();
                                    }
                                }
                            });
                        }
                        WorkerCmd::SendQuote {
                            to_id,
                            text,
                            quoted,
                            is_group,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let client_id = crate::chat::next_client_message_id();
                                match crate::chat::send_quote_message_with_client_id(
                                    &s, &to_id, &text, &quoted, is_group, client_id)
                                .await
                                {
                                    Ok(resp) => {
                                        let _ = gui_tx_clone.send(GuiEvent::QuoteSent {
                                            client_message_id: client_id.to_string(),
                                            thread_id: to_id,
                                            text,
                                            msg_id: extract_msg_id(&resp),
                                            quoted: Box::new(quoted),
                                        });
                                    }
                                    Err(e) => {
                                        let err_s = e.to_string();
                                        crate::logger::log_error("gui::send_quote", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::SendFailed {
                                            thread_id: to_id,
                                            text,
                                            error: err_s,
                                        });
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::Forward {
                            target_id,
                            target_is_group,
                            msg,
                            target_name,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let client_id = crate::chat::next_client_message_id();
                                let res = crate::chat::forward_message_with_client_id(
                                    &s,
                                    &target_id,
                                    target_is_group,
                                    &msg, client_id)
                                .await;
                                match res {
                                    Ok(resp) if resp_error_code(&resp).is_none() => {
                                        let msg_id = extract_msg_id(&resp);
                                        if let Some(sid) = msg.sticker_id.filter(|v| *v > 0) {
                                            let _ = gui_tx_clone.send(GuiEvent::StickerSent {
                                                client_message_id: client_id.to_string(),
                                                thread_id: target_id.clone(),
                                                msg_id,
                                                sticker_id: sid,
                                                cate_id: msg.sticker_cate_id.unwrap_or(0),
                                                sticker_type: msg.sticker_type.unwrap_or(7),
                                            });
                                        } else if msg.link_url.is_some() {
                                            let clean_text = if let Some(stripped) = msg.text.strip_prefix("[Đã thu hồi] ") {
                                                stripped
                                            } else {
                                                &msg.text
                                            };
                                            let out_msg = ChatMessage {
                                                id: if msg_id.is_empty() { format!("out_{client_id}") } else { msg_id },
                                                client_message_id: client_id.to_string(),
                                                sender: "Tôi".into(),
                                                text: clean_text.to_string(),
                                                time: crate::ui::clock(),
                                                is_outgoing: true,
                                                ts: (crate::login::unix_now() * 1000),
                                                delivery: crate::message_model::DeliveryState::ServerAccepted,
                                                link_url: msg.link_url.clone(),
                                                link_thumb: msg.link_thumb.clone(),
                                                link_src: msg.link_src.clone(),
                                                ..Default::default()
                                            };
                                            let _ = gui_tx_clone.send(GuiEvent::AttachmentSent {
                                                thread_id: target_id.clone(),
                                                msg: Box::new(out_msg),
                                            });
                                        } else {
                                            let clean_text = if let Some(stripped) = msg.text.strip_prefix("[Đã thu hồi] ") {
                                                stripped
                                            } else {
                                                &msg.text
                                            };
                                            let _ = gui_tx_clone.send(GuiEvent::MessageSent {
                                                client_message_id: client_id.to_string(),
                                                thread_id: target_id.clone(),
                                                text: clean_text.to_string(),
                                                msg_id,
                                            });
                                        }
                                        let _ = gui_tx_clone.send(GuiEvent::ForwardFinished {
                                            target_name: target_name.clone(),
                                            error: None,
                                        });
                                    }
                                    Ok(resp) => {
                                        let err_s = format!(
                                            "server error {}",
                                            resp_error_code(&resp).unwrap_or(0)
                                        );
                                        crate::logger::log_error("gui::forward", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::ForwardFinished {
                                            target_name,
                                            error: Some(err_s),
                                        });
                                    }
                                    Err(e) => {
                                        let err_s = e.to_string();
                                        crate::logger::log_error("gui::forward", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::ForwardFinished {
                                            target_name,
                                            error: Some(err_s),
                                        });
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::React {
                            to_id,
                            is_group,
                            msg,
                            reaction,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let res = crate::chat::send_reaction(
                                    &s, &to_id, is_group, &msg, &reaction,
                                )
                                .await;
                                match res {
                                    Ok(resp) if resp_error_code(&resp).is_none() => {
                                        let _ = gui_tx_clone.send(GuiEvent::Reacted {
                                            thread_id: to_id,
                                            msg_id: msg.id.clone(),
                                            ts: msg.ts,
                                            reaction,
                                        });
                                    }
                                    Ok(resp) => {
                                        let err_s = format!(
                                            "server error {}",
                                            resp_error_code(&resp).unwrap_or(0)
                                        );
                                        crate::logger::log_error("gui::react", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Thả cảm xúc thất bại: {err_s}"
                                        )));
                                    }
                                    Err(e) => {
                                        crate::logger::log_error("gui::react", &e.to_string());
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Thả cảm xúc thất bại: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::DeleteForMe {
                            to_id,
                            is_group,
                            msg,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let local_only = msg.id.is_empty()
                                    || msg.id.starts_with("out_")
                                    || msg.id.starts_with("local_");
                                let res: anyhow::Result<serde_json::Value> = if local_only {
                                    Ok(serde_json::json!({}))
                                } else {
                                    crate::chat::delete_message_for_me(&s, &to_id, is_group, &msg)
                                        .await
                                };
                                match res {
                                    Ok(resp) if resp_error_code(&resp).is_none() => {
                                        let uin = s.login.as_ref().map(|l| l.uin.as_str()).unwrap_or_default();
                                        let db_path = crate::store::db_path_for_account(uin);
                                        let (tid, mid, ts) =
                                            (to_id.clone(), msg.id.clone(), msg.ts);
                                        let _ = tokio::task::spawn_blocking(move || {
                                            if let Ok(mut store) =
                                                crate::store::MessageStore::open(&db_path)
                                            {
                                                let _ = store.delete_message(&tid, &mid, ts);
                                            }
                                        })
                                        .await;
                                        if session_matches_active(&s) {
                                            let _ = gui_tx_clone.send(GuiEvent::MessageDeleted {
                                                thread_id: to_id,
                                                msg_id: msg.id.clone(),
                                                ts: msg.ts,
                                            });
                                        }
                                    }
                                    Ok(resp) => {
                                        let err_s = format!(
                                            "server error {}",
                                            resp_error_code(&resp).unwrap_or(0)
                                        );
                                        crate::logger::log_error("gui::delete", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Xóa tin nhắn thất bại: {err_s}"
                                        )));
                                    }
                                    Err(e) => {
                                        crate::logger::log_error("gui::delete", &e.to_string());
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Xóa tin nhắn thất bại: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::RecallMessage {
                            to_id,
                            is_group,
                            msg,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let local_only = msg.id.is_empty()
                                    || msg.id.starts_with("out_")
                                    || msg.id.starts_with("local_");
                                if local_only {
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                        "Không thể thu hồi: tin nhắn chưa có mã máy chủ, vui lòng thử lại sau vài giây"
                                            .into(),
                                    ));
                                    ctx_clone.request_repaint();
                                    return;
                                }
                                match crate::chat::recall_message(&s, &to_id, is_group, &msg).await
                                {
                                    Ok(resp) if resp_error_code(&resp).is_none() => {
                                        let uin_db = s
                                            .login
                                            .as_ref()
                                            .map(|l| l.uin.clone())
                                            .unwrap_or_default();
                                        let tid_db = to_id.clone();
                                        let mid_db = msg.id.clone();
                                        let ts_db = msg.ts;
                                        let _ = tokio::task::spawn_blocking(move || {
                                            let db = crate::store::db_path_for_account(&uin_db);
                                            if let Ok(mut st) = crate::store::MessageStore::open(&db) {
                                                let _ = st.mark_outgoing_recalled(
                                                    &tid_db, &mid_db, ts_db,
                                                );
                                            }
                                        })
                                        .await;
                                        let _ = gui_tx_clone.send(GuiEvent::MessageRecalled {
                                            thread_id: to_id,
                                            msg_id: msg.id.clone(),
                                            ts: msg.ts,
                                        });
                                    }
                                    Ok(resp) => {
                                        let err_s = format!(
                                            "server error {}",
                                            resp_error_code(&resp).unwrap_or(-1)
                                        );
                                        crate::logger::log_error("gui::recall", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Thu hồi thất bại trên máy chủ: {err_s}"
                                        )));
                                    }
                                    Err(e) => {
                                        let err_s = e.to_string();
                                        crate::logger::log_error("gui::recall", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Thu hồi thất bại trên máy chủ: {err_s}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::EditMessageCommit {
                            to_id,
                            is_group,
                            old_msg,
                            new_text,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let old_id = old_msg.id.clone();
                                let old_text = old_msg.text.clone();
                                // 1. Recall tin cũ (local-only thì bỏ qua gọi mạng).
                                let local_only = old_id.is_empty()
                                    || old_id.starts_with("out_")
                                    || old_id.starts_with("local_");
                                if !local_only {
                                    let _ =
                                        crate::chat::recall_message(&s, &to_id, is_group, &old_msg)
                                            .await;
                                }
                                let client_id = crate::chat::next_client_message_id();
                                let res = if is_group {
                                    crate::chat::send_group_message_with_client_id(
                                        &s, &to_id, &new_text, client_id,
                                    )
                                    .await
                                } else {
                                    crate::chat::send_message_with_client_id(
                                        &s, &to_id, &new_text, client_id,
                                    )
                                    .await
                                };
                                match res {
                                    Ok(resp) if resp_error_code(&resp).is_none() => {
                                        let msg_id = extract_msg_id(&resp);
                                        let final_id = if msg_id.is_empty() {
                                            format!("out_{client_id}")
                                        } else {
                                            msg_id
                                        };
                                        let new_ts = crate::login::unix_now() * 1000;
                                        let uin_db = s
                                            .login
                                            .as_ref()
                                            .map(|l| l.uin.clone())
                                            .unwrap_or_default();
                                        let tid_db = to_id.clone();
                                        let old_id_db = old_id.clone();
                                        let old_txt_db = old_text.clone();
                                        let _ = tokio::task::spawn_blocking(move || {
                                            let db = crate::store::db_path_for_account(&uin_db);
                                            if let Ok(mut st) = crate::store::MessageStore::open(&db) {
                                                let _ = st.save_message_edit(
                                                    &old_id_db,
                                                    &tid_db,
                                                    &old_txt_db,
                                                    new_ts,
                                                );
                                            }
                                        })
                                        .await;
                                        let _ = gui_tx_clone.send(GuiEvent::MessageEdited {
                                            thread_id: to_id,
                                            old_msg_id: old_id,
                                            old_text,
                                            new_text,
                                            new_msg_id: final_id,
                                            new_ts,
                                        });
                                    }
                                    Ok(resp) => {
                                        let err_s = format!(
                                            "server error {}",
                                            resp_error_code(&resp).unwrap_or(0)
                                        );
                                        crate::logger::log_error("gui::edit", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Sửa tin nhắn thất bại: {err_s}"
                                        )));
                                    }
                                    Err(e) => {
                                        crate::logger::log_error("gui::edit", &e.to_string());
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Sửa tin nhắn thất bại: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SendSticker {
                            to_id,
                            sticker_id,
                            cate_id,
                            sticker_type,
                            is_group,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            if cate_id == AMI_FAT_CAT_CATE_ID {
                                if let Some((_lbl, png_bytes, gif_bytes)) =
                                    get_ami_fat_cat_gif(sticker_id)
                                {
                                    tokio::spawn(async move {
                                        let idx = sticker_id.saturating_sub(999000);
                                        let gif_path =
                                            crate::account_manager::ensure_media_cache_dir()
                                                .join(format!("ami_fat_cat_{idx:02}.gif"));
                                        if !gif_path.exists() {
                                            let _ = std::fs::write(&gif_path, gif_bytes);
                                        }
                                        let key = format!("stk_{cate_id}_{sticker_id}");
                                        if let Ok(dyn_img) = image::load_from_memory(png_bytes) {
                                            let rgba = dyn_img.to_rgba8();
                                            let size =
                                                [rgba.width() as usize, rgba.height() as usize];
                                            let pixels = rgba.as_flat_samples();
                                            let color_img =
                                                egui::ColorImage::from_rgba_unmultiplied(
                                                    size,
                                                    pixels.as_slice(),
                                                );
                                            let _ = gui_tx_clone
                                                .send(GuiEvent::StickerImageReady {
                                                    key,
                                                    image: color_img,
                                                });
                                        }
                                        let s = session_clone.lock().await.clone();
                                        let client_id = crate::chat::next_client_message_id();
                                        let ami_tag = format!("#ami_fat_cat_{idx:02}");
                                        match crate::chat::send_attachment(
                                            &s, &to_id, is_group, &gif_path, &ami_tag,
                                        )
                                        .await
                                        {
                                            Ok((_resp, cm)) => {
                                                let _ = gui_tx_clone.send(GuiEvent::StickerSent {
                                                    client_message_id: cm.client_message_id,
                                                    thread_id: to_id,
                                                    msg_id: cm.id,
                                                    sticker_id,
                                                    cate_id,
                                                    sticker_type,
                                                });
                                            }
                                            Err(e) => {
                                                let err_s = e.to_string();
                                                crate::logger::log_error(
                                                    "gui::send_ami_sticker",
                                                    &err_s,
                                                );
                                                let _ = gui_tx_clone.send(GuiEvent::StickerSent {
                                                    client_message_id: client_id.to_string(),
                                                    thread_id: to_id,
                                                    msg_id: format!("out_{client_id}"),
                                                    sticker_id,
                                                    cate_id,
                                                    sticker_type,
                                                });
                                            }
                                        }
                                        ctx_clone.request_repaint();
                                    });
                                    continue;
                                }
                            }
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let client_id = crate::chat::next_client_message_id();
                                let res = crate::chat::send_sticker_with_client_id(
                                    &s,
                                    &to_id,
                                    sticker_id,
                                    cate_id,
                                    sticker_type,
                                    is_group, client_id)
                                .await;
                                match res {
                                    Ok(resp) => {
                                        let msg_id = resp
                                            .get("data")
                                            .and_then(|d| d.get("msgId"))
                                            .and_then(|v| match v {
                                                serde_json::Value::String(s) => Some(s.clone()),
                                                serde_json::Value::Number(n) => Some(n.to_string()),
                                                _ => None,
                                            })
                                            .unwrap_or_default();
                                        let _ = gui_tx_clone.send(GuiEvent::StickerSent {
                                            client_message_id: client_id.to_string(),
                                            thread_id: to_id,
                                            msg_id,
                                            sticker_id,
                                            cate_id,
                                            sticker_type,
                                        });
                                        ctx_clone.request_repaint();
                                    }
                                    Err(e) => {
                                        let err_s = e.to_string();
                                        crate::logger::log_error("gui::send_sticker", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::SendFailed {
                                            thread_id: to_id,
                                            text: String::new(),
                                            error: err_s.clone(),
                                        });
                                        if crate::session::SessionStatus::from_error(&e)
                                            == crate::session::SessionStatus::Expired
                                            && !QR_LOGIN_ACTIVE.load(std::sync::atomic::Ordering::SeqCst)
                                                && session_matches_active(&s)
                                            {
                                                let had_login = {
                                                    let mut sl = session_clone.lock().await;
                                                    if sl.login.is_none() {
                                                        false
                                                    } else {
                                                        sl.mark_expired();
                                                        let _ = sl.save_to_file("session.json");
                                                        sl.logout();
                                                        true
                                                    }
                                                };
                                                if had_login
                                                    && !QR_LOGIN_ACTIVE.swap(true, std::sync::atomic::Ordering::SeqCst)
                                                {
                                                    let _ = gui_tx_clone.send(GuiEvent::SessionExpired(
                                                        "Không thể gửi nhãn dán vì phiên zpw_sek đã hết hạn"
                                                            .into(),
                                                    ));
                                                    if let Some(tx) = WORKER_TX.get() {
                                                        let _ = tx.send(WorkerCmd::RequestQr);
                                                    }
                                                }
                                            }
                                        ctx_clone.request_repaint();
                                    }
                                }
                            });
                        }
                        WorkerCmd::FetchZInstantCard {
                            msg_id,
                            url,
                            base_card,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let fetched = if crate::chat::is_allowed_zinstant_url(&url) {
                                    fetch_and_parse_zinstant_card(&url, &base_card).await
                                } else {
                                    None
                                };
                                if let Some(card) = fetched {
                                    let uin = crate::account_manager::active_uin();
                                    let db_path = crate::store::db_path_for_account(&uin);
                                    let msg_id_db = msg_id.clone();
                                    let card_db = card.clone();
                                    let _ = tokio::task::spawn_blocking(move || {
                                        if let Ok(store) = crate::store::MessageStore::open(&db_path) {
                                            let _ = store.update_message_oa_card(&msg_id_db, &card_db);
                                        }
                                    })
                                    .await;
                                    let _ = gui_tx_clone.send(GuiEvent::ZInstantCardLoaded {
                                        msg_id,
                                        card: Box::new(card),
                                    });
                                } else {
                                    let _ = gui_tx_clone.send(GuiEvent::StickerImageFailed {
                                        key: format!("zinst_{msg_id}"),
                                        permanent: false,
                                    });
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::FetchStickerImage { key, url } => {
                            {
                                if let Ok(mut guard) = media_in_flight.lock() {
                                    if !guard.insert(key.clone()) {
                                        continue;
                                    }
                                }
                            }
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            let decode_sem = media_decode_sem.clone();
                            let fetch_sem = media_fetch_sem.clone();
                            let in_flight_ref = media_in_flight.clone();
                            if let Some(sid) = key
                                .strip_prefix("stk_99901_")
                                .and_then(|s| s.parse::<u64>().ok())
                            {
                                if let Some((_lbl, png_bytes, _gif)) = get_ami_fat_cat_gif(sid) {
                                    let key_bg = key.clone();
                                    tokio::task::spawn_blocking(move || {
                                        if let Ok(dyn_img) = image::load_from_memory(png_bytes) {
                                            let rgba = dyn_img.to_rgba8();
                                            let size =
                                                [rgba.width() as usize, rgba.height() as usize];
                                            let pixels = rgba.as_flat_samples();
                                            let color_img =
                                                egui::ColorImage::from_rgba_unmultiplied(
                                                    size,
                                                    pixels.as_slice(),
                                                );
                                            let _ = gui_tx_clone.send(GuiEvent::StickerImageReady {
                                                key: key_bg.clone(),
                                                image: color_img,
                                            });
                                            ctx_clone.request_repaint();
                                        }
                                        if let Ok(mut guard) = in_flight_ref.lock() {
                                            guard.remove(&key_bg);
                                        }
                                    });
                                    continue;
                                }
                            }
                            tokio::spawn(async move {
                                struct InFlightGuard {
                                    key: String,
                                    map: std::sync::Arc<std::sync::Mutex<std::collections::HashSet<String>>>,
                                }
                                impl Drop for InFlightGuard {
                                    fn drop(&mut self) {
                                        if let Ok(mut guard) = self.map.lock() {
                                            guard.remove(&self.key);
                                        }
                                    }
                                }
                                let _inflight_guard = InFlightGuard {
                                    key: key.clone(),
                                    map: in_flight_ref,
                                };
                                let key_disk = key.clone();
                                let url_disk = url.clone();
                                let (cache_dir, cache_path, disk_or_local) =
                                    tokio::task::spawn_blocking(move || {
                                        let cache_dir = if key_disk.starts_with("hd_") {
                                            crate::storage_manager::ensure_media_category_dir(
                                                &crate::account_manager::active_uin(),
                                                crate::storage_manager::MediaCategory::Photos,
                                            )
                                        } else {
                                            crate::account_manager::ensure_media_cache_dir()
                                        };
                                        let cache_path = cache_dir.join(format!("{key_disk}.png"));
                                        if let Ok(disk_bytes) = std::fs::read(&cache_path) {
                                            return (
                                                cache_dir,
                                                cache_path,
                                                Some((Some(disk_bytes), false, false, url_disk)),
                                            );
                                        }
                                        if let Some(hash) = key_disk.strip_prefix("avt_") {
                                            let legacy_cache =
                                                cache_dir.join(format!("ava_{hash}.png"));
                                            if let Ok(legacy_bytes) = std::fs::read(&legacy_cache) {
                                                return (
                                                    cache_dir,
                                                    cache_path,
                                                    Some((Some(legacy_bytes), false, false, url_disk)),
                                                );
                                            }
                                        }
                                        if let Some(file_path) = url_disk.strip_prefix("local://") {
                                            let allowed_root = std::fs::canonicalize(&cache_dir).ok();
                                            let canon = std::fs::canonicalize(file_path).ok();
                                            let safe_bytes = match (allowed_root, canon) {
                                                (Some(root), Some(c)) if c.starts_with(&root) => {
                                                    std::fs::read(&c).ok()
                                                }
                                                _ => None,
                                            };
                                            return (
                                                cache_dir,
                                                cache_path,
                                                Some((safe_bytes, false, false, url_disk)),
                                            );
                                        }
                                        (cache_dir, cache_path, None)
                                    })
                                    .await
                                    .unwrap_or_else(|_| {
                                        let dir = crate::account_manager::media_cache_dir();
                                        let cp = dir.join(format!("{key}.png"));
                                        (dir, cp, None)
                                    });

                                let (bytes_opt, from_network, permanent_fail, decode_hint) =
                                    if let Some(local_res) = disk_or_local {
                                        local_res
                                    } else if crate::endpoints::validate_public_http_url(&url).is_err() {
                                        (None, false, true, url.clone())
                                    } else {
                                        let _ = &cache_dir;
                                        let Ok(_fetch_permit) = fetch_sem.acquire_owned().await else {
                                            return;
                                        };
                                        let client = { session_clone.lock().await.clone().http };
                                        let fetch_url = crate::store::jxl_to_jpg_url(&url);
                                        let photo_preview = key.starts_with("thumb_");
                                        let log_response = |status: reqwest::StatusCode| {
                                            if photo_preview {
                                                crate::logger::log_sync(&format!(
                                                    "image preview request failed: HTTP {}",
                                                    status.as_u16()
                                                ));
                                            }
                                        };
                                        let mut permanent = false;
                                        let mut hint = fetch_url.clone();
                                        let mut body = match client
                                            .get(&fetch_url)
                                            .timeout(std::time::Duration::from_secs(12))
                                            .header("Accept", "image/avif,image/webp,image/apng,image/*,*/*;q=0.8")
                                            .header("Referer", crate::endpoints::CHAT_REFERER)
                                            .send()
                                            .await
                                        {
                                            Ok(resp) if resp.status().is_success() => {
                                                crate::endpoints::read_response_bytes_capped(
                                                    resp,
                                                    16 * 1024 * 1024,
                                                )
                                                .await
                                                .ok()
                                            }
                                            Ok(resp) => {
                                                log_response(resp.status());
                                                if matches!(resp.status().as_u16(), 403 | 404 | 410) {
                                                    permanent = true;
                                                }
                                                None
                                            }
                                            Err(err) => {
                                                if photo_preview {
                                                    crate::logger::log_sync(if err.is_timeout() {
                                                        "image preview request timed out"
                                                    } else {
                                                        "image preview request failed before HTTP response"
                                                    });
                                                }
                                                None
                                            }
                                        };
                                        if body.is_none() && fetch_url != url {
                                            hint = url.clone();
                                            body = match client
                                                .get(&url)
                                                .timeout(std::time::Duration::from_secs(12))
                                                .header("Accept", "image/avif,image/webp,image/apng,image/*,*/*;q=0.8")
                                                .header("Referer", crate::endpoints::CHAT_REFERER)
                                                .send()
                                                .await
                                            {
                                                Ok(resp) if resp.status().is_success() => {
                                                    permanent = false;
                                                    crate::endpoints::read_response_bytes_capped(
                                                        resp,
                                                        16 * 1024 * 1024,
                                                    )
                                                    .await
                                                    .ok()
                                                }
                                                Ok(resp) => {
                                                    log_response(resp.status());
                                                    if !matches!(resp.status().as_u16(), 403 | 404 | 410) {
                                                        permanent = false;
                                                    }
                                                    None
                                                }
                                                Err(_) => {
                                                    permanent = false;
                                                    None
                                                }
                                            };
                                        }
                                        (body, true, permanent, hint)
                                    };
                                let Some(bytes) = bytes_opt else {
                                    let _ = gui_tx_clone.send(GuiEvent::StickerImageFailed {
                                        key,
                                        permanent: permanent_fail,
                                    });
                                    ctx_clone.request_repaint();
                                    return;
                                };

                                let Ok(_decode_permit) = decode_sem.acquire_owned().await else {
                                    return;
                                };
                                let _ = tokio::task::spawn_blocking(move || {
                                    let _permit_guard = _decode_permit;
                                    let is_svg = bytes.len() >= 5
                                        && (bytes.starts_with(b"<svg")
                                            || bytes.starts_with(b"<?xml")
                                            || bytes.windows(5).any(|w| w == b"<svg "));
                                    if is_svg {
                                        // SVG không decode được bằng image crate: fail vĩnh viễn,
                                        // không xoá cache, bubble hiển thị link fallback (#5508).
                                        let _ = gui_tx_clone.send(GuiEvent::StickerImageFailed {
                                            key,
                                            permanent: true,
                                        });
                                        ctx_clone.request_repaint();
                                        return;
                                    }
                                    let decoded = decode_image_with_fallback(&bytes, &decode_hint);
                                    let Some((mut dyn_img, transcoded_png)) = decoded else {
                                        if key.starts_with("thumb_") {
                                            crate::logger::log_sync("image preview decode failed");
                                        }
                                        if !from_network {
                                            // Corrupt cache entry: drop it so the next request refetches.
                                            let _ = std::fs::remove_file(&cache_path);
                                        }
                                        let _ = gui_tx_clone.send(GuiEvent::StickerImageFailed {
                                            key,
                                            permanent: false,
                                        });
                                        ctx_clone.request_repaint();
                                        return;
                                    };
                                    if from_network {
                                        let to_cache = transcoded_png.as_deref().unwrap_or(&bytes);
                                        let _ = std::fs::write(&cache_path, to_cache);
                                    }
                                    let max_dim = target_decode_max_dim(&key);
                                    if !key.starts_with("ava_")
                                        && (dyn_img.width() > max_dim || dyn_img.height() > max_dim)
                                    {
                                        dyn_img = dyn_img.thumbnail(max_dim, max_dim);
                                    }
                                    {
                                        let mut rgba = dyn_img.to_rgba8();
                                        // Apply smooth anti-aliased circular alpha mask for avatar textures (`ava_*`)
                                        if key.starts_with("ava_") {
                                            let side = rgba.width().min(rgba.height()).clamp(32, 160);
                                            let x0 = (rgba.width() - side) / 2;
                                            let y0 = (rgba.height() - side) / 2;
                                            let cropped = image::imageops::crop_imm(
                                                &rgba, x0, y0, side, side,
                                            )
                                            .to_image();
                                            rgba = if side > 128 {
                                                image::imageops::resize(
                                                    &cropped,
                                                    128,
                                                    128,
                                                    image::imageops::FilterType::Triangle,
                                                )
                                            } else {
                                                cropped
                                            };
                                            let w = rgba.width() as f32;
                                            let h = rgba.height() as f32;
                                            let cx = (w - 1.0) * 0.5;
                                            let cy = (h - 1.0) * 0.5;
                                            let r = w.min(h) * 0.5;
                                            for (x, y, px) in rgba.enumerate_pixels_mut() {
                                                let dx = x as f32 - cx;
                                                let dy = y as f32 - cy;
                                                let dist = (dx * dx + dy * dy).sqrt();
                                                if dist > r {
                                                    px[3] = 0;
                                                } else if dist > r - 1.4 {
                                                    let cov = ((r - dist) / 1.4).clamp(0.0, 1.0);
                                                    px[3] = (px[3] as f32 * cov) as u8;
                                                }
                                            }
                                        }
                                        let size =
                                            [rgba.width() as usize, rgba.height() as usize];
                                        let pixels = rgba.as_flat_samples();
                                        let color_img = egui::ColorImage::from_rgba_unmultiplied(
                                            size,
                                            pixels.as_slice(),
                                        );
                                        let _ = gui_tx_clone.send(GuiEvent::StickerImageReady {
                                            key,
                                            image: color_img,
                                        });
                                        ctx_clone.request_repaint();
                                    }
                                })
                                .await;
                            });
                        }
                        WorkerCmd::FetchStickerStore => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                match crate::chat::fetch_sticker_store_packs(&s).await {
                                    Ok(packs) => {
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::StickerStoreLoaded(packs));
                                    }
                                    Err(e) => {
                                        crate::logger::log_error(
                                            "gui::fetch_sticker_store",
                                            &e.to_string(),
                                        );
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::StickerStoreLoaded(Vec::new()));
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Không tải được kho nhãn dán: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::FetchStickerPack { cate_id, name } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                match crate::chat::fetch_sticker_pack_items(&s, cate_id, &name)
                                    .await
                                {
                                    Ok(items) => {
                                        let _ = gui_tx_clone.send(
                                            GuiEvent::StickerPackItemsLoaded {
                                                cate_id,
                                                name,
                                                items,
                                            },
                                        );
                                    }
                                    Err(e) => {
                                        crate::logger::log_error(
                                            "gui::fetch_sticker_pack",
                                            &e.to_string(),
                                        );
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Không tải được bộ nhãn \"{name}\": {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SearchStickers { keyword } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                match crate::chat::search_stickers_by_keyword(&s, &keyword).await {
                                    Ok(items) => {
                                        let items_disk = items.clone();
                                        let gui_disk = gui_tx_clone.clone();
                                        let missing = tokio::task::spawn_blocking(move || {
                                            preload_disk_sticker_thumbnails(
                                                &items_disk,
                                                &gui_disk,
                                                24,
                                            )
                                        })
                                        .await
                                        .unwrap_or_default();
                                        let _ = gui_tx_clone.send(GuiEvent::StickerSearchResults {
                                            keyword,
                                            items,
                                        });
                                        ctx_clone.request_repaint();
                                        prefetch_missing_sticker_thumbnails(
                                            &s.http,
                                            missing,
                                            &gui_tx_clone,
                                            &ctx_clone,
                                        )
                                        .await;
                                    }
                                    Err(e) => {
                                        crate::logger::log_error(
                                            "gui::search_stickers",
                                            &e.to_string(),
                                        );
                                        let _ = gui_tx_clone.send(GuiEvent::StickerSearchResults {
                                            keyword,
                                            items: Vec::new(),
                                        });
                                        ctx_clone.request_repaint();
                                    }
                                }
                            });
                        }
                        WorkerCmd::SuggestComposerStickers { keyword } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let items = crate::chat::search_stickers_by_keyword(&s, &keyword)
                                    .await
                                    .unwrap_or_default();
                                let items_disk = items.clone();
                                let gui_disk = gui_tx_clone.clone();
                                let missing = tokio::task::spawn_blocking(move || {
                                    preload_disk_sticker_thumbnails(&items_disk, &gui_disk, 16)
                                })
                                .await
                                .unwrap_or_default();
                                let _ =
                                    gui_tx_clone.send(GuiEvent::ComposerStickerSuggestions {
                                        keyword,
                                        items,
                                    });
                                ctx_clone.request_repaint();
                                prefetch_missing_sticker_thumbnails(
                                    &s.http,
                                    missing,
                                    &gui_tx_clone,
                                    &ctx_clone,
                                )
                                .await;
                            });
                        }
                        WorkerCmd::ParseLinkPreview { url } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                if let Ok(meta) = crate::chat::parse_link_metadata(&s, &url).await {
                                    let _ = gui_tx_clone.send(GuiEvent::LinkPreviewReady(meta));
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::TranslateMessage {
                            thread_id,
                            msg_id,
                            text,
                            target_lang,
                            source_lang,
                            generation,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let target_norm = target_lang.trim();
                                let target_norm = if target_norm.is_empty() { "vi" } else { target_norm };
                                let manual_src = {
                                    let m = source_lang.trim();
                                    if m.is_empty() || m.eq_ignore_ascii_case("auto") {
                                        None
                                    } else {
                                        Some(m.to_ascii_lowercase())
                                    }
                                };
                                // Tách 2 nhánh để tránh Box::leak lifetime: manual dùng
                                // String sở hữu riêng, auto dùng &'static từ heuristic.
                                let send_result = if let Some(m) = manual_src {
                                    if m.eq_ignore_ascii_case(target_norm) {
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                            "Tin nhắn đã đúng ngôn ngữ đích, không cần dịch".into(),
                                        ));
                                        ctx_clone.request_repaint();
                                        return;
                                    }
                                    crate::chat::translate_via_mymemory(&s.http, &text, &m, target_norm).await
                                } else {
                                    let Some(source) = crate::chat::translate_source_for_target(&text, target_norm)
                                    else {
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                            "Tin nhắn đã đúng ngôn ngữ đích (hoặc quá ngắn), không cần dịch".into(),
                                        ));
                                        ctx_clone.request_repaint();
                                        return;
                                    };
                                    if source.eq_ignore_ascii_case(target_norm) {
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                            "Tin nhắn đã đúng ngôn ngữ đích, không cần dịch".into(),
                                        ));
                                        ctx_clone.request_repaint();
                                        return;
                                    }
                                    crate::chat::translate_via_mymemory(&s.http, &text, source, target_norm).await
                                };
                                match send_result {
                                    Ok(translated) => {
                                        let _ = gui_tx_clone.send(GuiEvent::MessageTranslated {
                                            thread_id,
                                            msg_id,
                                            text: translated,
                                            generation,
                                        });
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "⚠️ Lỗi dịch: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::PickAttachments { mode } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let Some(paths) = super::os_ops::pick_attachments(mode) else {
                                    return;
                                };
                                let batch = super::attachments::prepare_batch(paths);
                                let _ = gui_tx_clone.send(GuiEvent::AttachmentsPrepared(batch));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::PrepareAttachments { paths } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let batch = super::attachments::prepare_batch(paths);
                                let _ = gui_tx_clone.send(GuiEvent::AttachmentsPrepared(batch));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SendAttachments {
                            to_id,
                            is_group,
                            paths,
                            caption,
                            original_hd,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let paths = super::attachments::album_send_order(paths);
                                let total = paths.len();
                                // Two or more still photos go out as one album; GIFs, videos
                                // and files are sent standalone (same split as Zalo Web).
                                let album_slots = super::attachments::plan_album_slots(&paths);
                                // Only photo sends carry a description; for a queue without
                                // photos the caption goes out as its own text message.
                                let caption_idx = paths.iter().position(|p| {
                                    super::attachments::is_image_path(p)
                                        || super::attachments::is_video_path(p)
                                });
                                let album_id = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map(|d| d.as_millis())
                                    .unwrap_or(0)
                                    .to_string();
                                // Sequential on purpose: concurrent uploads reorder the
                                // resulting messages in the conversation.
                                for (idx, path) in paths.into_iter().enumerate() {
                                    let fname = path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("tập tin")
                                        .to_string();
                                    let progress = if total > 1 {
                                        format!(" ({}/{total})", idx + 1)
                                    } else {
                                        String::new()
                                    };
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                        "⏳ Đang tải lên và gửi '{fname}'{progress}…"
                                    )));
                                    ctx_clone.request_repaint();

                                    let item_caption =
                                        if Some(idx) == caption_idx { caption.as_str() } else { "" };
                                    let s = session_clone.lock().await.clone();
                                    let layout = album_slots[idx].map(|(slot, of)| {
                                        crate::chat::MediaGroupLayout::new(album_id.clone(), slot, of)
                                    });
                                    match crate::chat::send_attachment_in_layout(
                                        &s,
                                        &to_id,
                                        is_group,
                                        &path,
                                        item_caption,
                                        original_hd,
                                        layout.as_ref(),
                                    )
                                    .await
                                    {
                                        Ok((_resp, cm)) => {
                                            let _ = gui_tx_clone.send(GuiEvent::AttachmentSent {
                                                thread_id: to_id.clone(),
                                                msg: Box::new(cm),
                                            });
                                        }
                                        Err(e) => {
                                            let err_s = e.to_string();
                                            crate::logger::log_error("gui::send_attachment", &err_s);
                                            let _ = gui_tx_clone.send(GuiEvent::SendFailed {
                                                thread_id: to_id.clone(),
                                                text: item_caption.to_string(),
                                                error: format!("Lỗi gửi '{fname}': {err_s}"),
                                            });
                                        }
                                    }
                                    ctx_clone.request_repaint();
                                }
                                if caption_idx.is_none() && !caption.trim().is_empty() {
                                    let s = session_clone.lock().await.clone();
                                    let client_id = crate::chat::next_client_message_id();
                                    let res = if is_group {
                                        crate::chat::send_group_message_with_client_id(
                                            &s, &to_id, &caption, client_id,
                                        )
                                        .await
                                    } else {
                                        crate::chat::send_message_with_client_id(
                                            &s, &to_id, &caption, client_id,
                                        )
                                        .await
                                    };
                                    match res {
                                        Ok(resp) => {
                                            let _ = gui_tx_clone.send(GuiEvent::MessageSent {
                                                client_message_id: client_id.to_string(),
                                                thread_id: to_id,
                                                text: caption,
                                                msg_id: extract_msg_id(&resp),
                                            });
                                        }
                                        Err(e) => {
                                            let err_s = e.to_string();
                                            crate::logger::log_error("gui::send_caption", &err_s);
                                            let _ = gui_tx_clone.send(GuiEvent::SendFailed {
                                                thread_id: to_id,
                                                text: caption,
                                                error: err_s,
                                            });
                                        }
                                    }
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::TriggerScreenshot => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                capture_screen_interactive(gui_tx_clone, ctx_clone);
                            });
                        }
                        WorkerCmd::SendVoice {
                            to_id,
                            is_group,
                            voice_path,
                            voice_dir,
                            mime,
                            duration_secs,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                // Dọn file + dir tạm đúng cả khi gửi xong lẫn khi lỗi:
                                // không để lại bản ghi âm riêng tư trong thư mục chia sẻ.
                                let cleanup = || {
                                    let _ = std::fs::remove_file(&voice_path);
                                    if let Some(d) = voice_dir.as_ref() {
                                        let _ = std::fs::remove_dir(d);
                                    }
                                };
                                let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                    "⏳ Đang tải lên và gửi tin nhắn thoại…".into(),
                                ));
                                ctx_clone.request_repaint();
                                // send_voice_message tự đọc file voice + trả (resp, ChatMessage).
                                let s = session_clone.lock().await.clone();
                                let path_clone = voice_path.clone();
                                match crate::chat::send_voice_message(
                                    &s,
                                    &to_id,
                                    is_group,
                                    &path_clone,
                                    &mime,
                                    duration_secs,
                                )
                                .await
                                {
                                    Ok((_resp, cm)) => {
                                        let _ = gui_tx_clone.send(GuiEvent::AttachmentSent {
                                            thread_id: to_id,
                                            msg: Box::new(cm),
                                        });
                                        cleanup();
                                    }
                                    Err(e) => {
                                        let err_s = e.to_string();
                                        crate::logger::log_error("gui::send_voice", &err_s);
                                        cleanup();
                                        let _ = gui_tx_clone.send(GuiEvent::SendFailed {
                                            thread_id: to_id,
                                            text: String::new(),
                                            error: format!("Lỗi gửi thoại: {err_s}"),
                                        });
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::StartCall {
                            partner_id,
                            partner_name,
                            partner_avatar,
                            is_video,
                            is_group,
                        } => {
                            let kind_label = if is_video { "Gọi video" } else { "Gọi thoại" };
                            call_bridge.make_call(
                                &partner_id,
                                &partner_name,
                                partner_avatar.as_deref(),
                                is_video,
                                is_group,
                            );
                            let status_msg = format!(
                                "📞 Đang khởi tạo {kind_label} trực tiếp (Pure-Rust) tới {partner_name} ({partner_id})…"
                            );
                            let _ = gui_tx.send(GuiEvent::StatusUpdate(status_msg));
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::AnswerCall {
                            accept,
                            cam_start_off,
                        } => {
                            call_bridge.answer_call(accept, cam_start_off);
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::SetCallMediaState {
                            is_on_mic,
                            is_on_cam,
                        } => {
                            call_bridge.set_media_state(is_on_mic, is_on_cam);
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::InviteGroupCallMembers { user_ids } => {
                            call_bridge.invite_group_members(user_ids);
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::EndCall => {
                            call_bridge.end_call();
                            let _ = gui_tx.send(GuiEvent::CallStateChanged("free".into()));
                            let _ = gui_tx.send(GuiEvent::StatusUpdate(
                                "Đã kết thúc cuộc gọi".into(),
                            ));
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::CheckFriendStatus { user_id } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                if let Ok((status, is_oa)) =
                                    crate::chat::check_friendship_or_oa(&s, &user_id).await
                                {
                                    let online_opt = if is_oa {
                                        None
                                    } else {
                                        crate::chat::get_user_online_status(&s, &user_id).await.ok()
                                    };
                                    let _ = gui_tx_clone.send(GuiEvent::FriendStatusChecked {
                                        user_id,
                                        status,
                                        online: online_opt,
                                        is_oa,
                                    });
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::AcceptFriend { user_id, user_name } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                match crate::chat::accept_friend_request(&s, &user_id).await {
                                    Ok(_) => {
                                        let _ = gui_tx_clone.send(GuiEvent::FriendStatusChecked {
                                            user_id,
                                            status: crate::chat::FriendshipStatus::Friend,
                                            online: None,
                                            is_oa: false,
                                        });
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Đã đồng ý kết bạn với {user_name}!"
                                        )));
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Không thể đồng ý kết bạn với {user_name}: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::RejectFriend { user_id, user_name } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                if crate::chat::reject_friend_request(&s, &user_id)
                                    .await
                                    .is_ok()
                                {
                                    let _ = gui_tx_clone.send(GuiEvent::FriendStatusChecked {
                                        user_id,
                                        status: crate::chat::FriendshipStatus::Stranger,
                                        online: None,
                                        is_oa: false,
                                    });
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                        "Đã từ chối lời mời kết bạn của {user_name}."
                                    )));
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::UndoFriend { user_id, user_name } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                if crate::chat::undo_friend_request(&s, &user_id).await.is_ok() {
                                    let _ = gui_tx_clone.send(GuiEvent::FriendStatusChecked {
                                        user_id,
                                        status: crate::chat::FriendshipStatus::Stranger,
                                        online: None,
                                        is_oa: false,
                                    });
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                        "Đã hủy lời mời kết bạn tới {user_name}."
                                    )));
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::AddFriend { user_id, user_name } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                // Check if there is an incoming request we can accept directly
                                if crate::chat::accept_friend_request(&s, &user_id).await.is_ok() {
                                    let _ = gui_tx_clone.send(GuiEvent::FriendStatusChecked {
                                        user_id,
                                        status: crate::chat::FriendshipStatus::Friend,
                                        online: None,
                                        is_oa: false,
                                    });
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                        "Đã đồng ý kết bạn với {user_name}! Bạn có thể gọi lại ngay."
                                    )));
                                    ctx_clone.request_repaint();
                                    return;
                                }
                                match crate::chat::send_friend_request(
                                    &s,
                                    &user_id,
                                    "Xin chào, kết bạn với mình nhé!",
                                )
                                .await
                                {
                                    Ok(_) => {
                                        let _ = gui_tx_clone.send(GuiEvent::FriendStatusChecked {
                                            user_id: user_id.clone(),
                                            status: crate::chat::FriendshipStatus::OutgoingPending,
                                            online: None,
                                            is_oa: false,
                                        });
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Đã gửi lời mời kết bạn tới {user_name} ({user_id})."
                                        )));
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Không thể gửi lời mời kết bạn tới {user_name}: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::LookupPhone { phone } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                match crate::chat::find_user_by_phone(&s, &phone).await {
                                    Ok(profile) => {
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::PhoneLookupSuccess(profile));
                                    }
                                    Err(e) => {
                                        crate::logger::log_error(
                                            "gui::lookup_phone",
                                            &e.to_string(),
                                        );
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::PhoneLookupFailed(e.to_string()));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::LoginPassword { phone, pass } => {
                            let session_clone = session.clone();
                            let poll_clone = poll_state.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            if let Some(task) = current_password_task.take() {
                                task.abort();
                            }
                            current_password_task = Some(tokio::spawn(async move {
                                let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                    "Đang xác thực tài khoản…".into(),
                                ));
                                ctx_clone.request_repaint();
                                let mut s = session_clone.lock().await.clone();
                                match crate::login::login_by_password(&mut s, &phone, &pass, "VN")
                                    .await
                                {
                                    Ok(_) => {
                                        QR_LOGIN_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
                                        bump_poll_reset_epoch();
                                        if let Ok(info) = crate::login::get_login_info(&s).await {
                                            if let Some(cfg) = info.get("data") {
                                                crate::login::apply_login_config(&mut s, cfg);
                                                s.apply_server_info(cfg);
                                                if let Some(ref mut li) = s.login {
                                                    li.phone = crate::session::display_phone(&phone);
                                                }
                                                let _ = s.save_to_file("session.json");
                                                {
                                                    let mut sl = session_clone.lock().await;
                                                    *sl = s.clone();
                                                }

                                                let uin = s
                                                    .login
                                                    .as_ref()
                                                    .map(|l| l.uin.clone())
                                                    .unwrap_or_default();
                                                crate::account_manager::set_active_uin(&uin);
                                                crate::history_sync::reset_for_account_switch();
                                                if let Ok(mut kt) = KNOWN_THREADS.lock() {
                                                    kt.clear();
                                                }
                                                let _ = crate::account_manager::save_current_account_snapshot(&uin);
                                                let name = s
                                                    .login
                                                    .as_ref()
                                                    .map(|l| l.display_name.clone())
                                                    .unwrap_or_default();
                                                let u_ava = s
                                                    .login
                                                    .as_ref()
                                                    .map(|l| l.avatar.clone())
                                                    .filter(|a| !a.is_empty());
                                                let _ = gui_tx_clone.send(GuiEvent::LoginSuccess {
                                                    name,
                                                    uin: uin.clone(),
                                                    avatar: u_ava,
                                                });
                                                ctx_clone.request_repaint();

                                                let mut list: Vec<Thread> = Vec::new();
                                                if let Ok(friends) =
                                                    crate::chat::get_friends(&s).await
                                                {
                                                    for ft in friends {
                                                        if let Some(ex) =
                                                            list.iter_mut().find(|t| t.id == ft.id)
                                                        {
                                                            crate::chat::adopt_thread_name(
                                                                ex,
                                                                ft.name,
                                                                ft.presentation.contact_name,
                                                            );
                                                            if crate::chat::should_replace_avatar(
                                                                ex.avatar.as_deref(),
                                                                ft.avatar.as_deref(),
                                                            ) {
                                                                ex.avatar = ft.avatar;
                                                            }
                                                            ex.is_group =
                                                                ex.is_group || ft.is_group;
                                                        } else {
                                                            list.push(ft);
                                                        }
                                                    }
                                                }
                                                if let Ok(groups) =
                                                    crate::chat::get_groups(&s).await
                                                {
                                                    for gt in groups {
                                                        if let Some(ex) =
                                                            list.iter_mut().find(|t| t.id == gt.id)
                                                        {
                                                            if !gt.name.is_empty() {
                                                                ex.name = gt.name;
                                                            }
                                                            if crate::chat::should_replace_avatar(
                                                                ex.avatar.as_deref(),
                                                                gt.avatar.as_deref(),
                                                            ) {
                                                                ex.avatar = gt.avatar;
                                                            }
                                                            ex.presentation.posting_restricted = gt.presentation.posting_restricted;
                                                            ex.is_group = true;
                                                        } else {
                                                            list.push(gt);
                                                        }
                                                    }
                                                }
                                                let db_path = crate::store::db_path_for_account(&uin);
                                                list = tokio::task::spawn_blocking(move || {
                                                    crate::store::load_history_into_threads(
                                                        &db_path,
                                                        &mut list,
                                                        crate::store::MessageStore::PRELOAD_MSGS,
                                                    );
                                                    list
                                                })
                                                .await
                                                .unwrap_or_default();
                                                {
                                                    let mut ps_snap = crate::chat::PollState::default();
                                                    let _ = crate::chat::poll_new_messages(
                                                        &s, &mut ps_snap, &mut list,
                                                    )
                                                    .await;
                                                    *poll_clone.lock().await = ps_snap;
                                                }
                                                sync_mute_snapshot_for_session(
                                                    &s,
                                                    &mut list,
                                                    &gui_tx_clone,
                                                )
                                                .await;
                                                let sync_snapshot = list.clone();
                                                if session_matches_active(&s) {
                                                    let _ = gui_tx_clone
                                                        .send(GuiEvent::ThreadsUpdated(list));
                                                    ctx_clone.request_repaint();

                                                    // Automatically sync Cloud/Group messages upon password login without spamming phone prompt (#73)
                                                    if let Some(wtx) = WORKER_TX.get() {
                                                        let _ = wtx.send(
                                                            WorkerCmd::SyncPhoneMessages {
                                                                threads: sync_snapshot,
                                                                send_phone_prompt: false,
                                                            },
                                                        );
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::LoginFailed(e.to_string()));
                                        ctx_clone.request_repaint();
                                    }
                                }
                            }));
                        }
                        WorkerCmd::CheckForUpdates { silent } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let res = crate::updater::fetch_github_latest_release().await;
                                let _ = gui_tx_clone.send(GuiEvent::UpdateCheckFinished {
                                    result: res,
                                    silent,
                                });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::DownloadAndApplyUpdate {
                            download_url,
                            asset_name,
                            target_version,
                            expected_sha256,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let _ = gui_tx_clone.send(GuiEvent::UpdateDownloadStatus {
                                    downloading: true,
                                    message: format!(
                                        "Đang tải bản cập nhật v{target_version}…"
                                    ),
                                });
                                ctx_clone.request_repaint();
                                match apply_github_release_update(
                                    &download_url,
                                    &asset_name,
                                    &target_version,
                                    expected_sha256.as_deref(),
                                    &gui_tx_clone,
                                    &ctx_clone,
                                )
                                .await
                                {
                                    Ok(restarting) => {
                                        if restarting {
                                            let _ = gui_tx_clone.send(
                                                GuiEvent::UpdateAppliedAndRestarting(target_version),
                                            );
                                        } else {
                                            let _ = gui_tx_clone.send(
                                                GuiEvent::UpdateDownloadStatus {
                                                    downloading: false,
                                                    message: format!(
                                                        "Đã tải và mở bộ cài đặt {asset_name} (v{target_version})"
                                                    ),
                                                },
                                            );
                                        }
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone.send(GuiEvent::UpdateDownloadStatus {
                                            downloading: false,
                                            message: format!("Lỗi cập nhật: {e}"),
                                        });
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::FetchSocialProfile { target_uid } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let res = s
                                    .get_friend_social_profile(&target_uid)
                                    .await
                                    .map_err(|e| e.to_string());
                                let _ = gui_tx_clone.send(GuiEvent::SocialProfileLoaded(res));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::FetchGroupMembers { group_id } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                if let Ok((info_map, _)) = crate::chat::fetch_group_profiles(&s, std::slice::from_ref(&group_id)).await {
                                    if let Some(info) = info_map.get(&group_id) {
                                        let mut member_uids: Vec<String> = Vec::new();
                                        if let Some(arr) = info.get("memVerList").and_then(serde_json::Value::as_array) {
                                            for item in arr {
                                                if let Some(s_val) = item.as_str() {
                                                    let uid = s_val.split('_').next().unwrap_or("").trim();
                                                    if !uid.is_empty() && !member_uids.contains(&uid.to_string()) {
                                                        member_uids.push(uid.to_string());
                                                    }
                                                }
                                            }
                                        }
                                        let creator_id = crate::chat::pick_str(info, &["creatorId"]).unwrap_or_default();
                                        if !creator_id.is_empty() && !member_uids.contains(&creator_id) {
                                            member_uids.insert(0, creator_id.clone());
                                        }
                                        let mut admin_ids: Vec<String> = Vec::new();
                                        if let Some(admins) = info.get("adminIds").and_then(serde_json::Value::as_array) {
                                            for a in admins {
                                                if let Some(aid) = a.as_str() {
                                                    let aid_s = aid.to_string();
                                                    if !member_uids.contains(&aid_s) {
                                                        member_uids.push(aid_s.clone());
                                                    }
                                                    if !admin_ids.contains(&aid_s) {
                                                        admin_ids.push(aid_s);
                                                    }
                                                }
                                            }
                                        }
                                        let mut profiles = serde_json::Map::new();
                                        for chunk in member_uids.chunks(50) {
                                            if let Ok(mp) = crate::chat::get_mini_profiles(&s, chunk).await {
                                                for (k, v) in mp {
                                                    profiles.insert(k, v);
                                                }
                                            }
                                        }
                                        let mut members = Vec::new();
                                        for uid in &member_uids {
                                            let mut m_name = "Thành viên".to_string();
                                            let mut m_ava = None;
                                            if let Some(p) = profiles.get(uid) {
                                                if let Some(n) = crate::chat::pick_str(p, &["displayName", "zaloName", "name"]) {
                                                    if !n.is_empty() {
                                                        m_name = n;
                                                    }
                                                }
                                                if let Some(a) = crate::chat::pick_str(p, &["avatar", "avt"]) {
                                                    if !a.is_empty() && !a.ends_with("/default") {
                                                        m_ava = Some(a);
                                                    }
                                                }
                                            }
                                            let role = if uid == &creator_id {
                                                "creator".to_string()
                                            } else if admin_ids.contains(uid) {
                                                "admin".to_string()
                                            } else {
                                                "member".to_string()
                                            };
                                            members.push(crate::chat::SidebarMember {
                                                id: uid.clone(),
                                                name: m_name,
                                                avatar: m_ava,
                                                role,
                                            });
                                        }
                                        let _ = gui_tx_clone.send(GuiEvent::GroupMembersLoaded {
                                            group_id,
                                            members,
                                        });
                                        ctx_clone.request_repaint();
                                        return;
                                    }
                                }
                                let _ = gui_tx_clone.send(GuiEvent::GroupMembersLoaded {
                                    group_id,
                                    members: Vec::new(),
                                });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::FetchMySocialAvatars { page, count } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let res = s
                                    .get_my_social_avatar_list(page, count)
                                    .await
                                    .map_err(|e| e.to_string());
                                let _ = gui_tx_clone.send(GuiEvent::SocialAvatarsLoaded(res));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::FetchTimelineFeed {
                            friend_uids,
                            shared_media_by_uid,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let res = s
                                    .fetch_timeline_feed(&friend_uids, &shared_media_by_uid)
                                    .await
                                    .map_err(|e| e.to_string());
                                let _ = gui_tx_clone.send(GuiEvent::SocialTimelineLoaded(res));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SyncPhoneMessages {
                            mut threads,
                            send_phone_prompt,
                        } => {
                            use std::sync::atomic::Ordering;
                            if crate::history_sync::PHONE_SYNC_RUNNING.swap(true, Ordering::SeqCst)
                            {
                                let _ = gui_tx.send(GuiEvent::StatusUpdate(
                                    "⚠️ Tiến trình đồng bộ tin nhắn đang chạy ngầm, vui lòng chờ trong giây lát…".into(),
                                ));
                                egui_ctx.request_repaint();
                                continue;
                            }
                            crate::history_sync::PHONE_SYNC_CANCEL.store(false, Ordering::Relaxed);
                            let session_clone = session.clone();
                            let poll_clone = poll_state.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let gui_tx_prog = gui_tx_clone.clone();
                                let ctx_prog = ctx_clone.clone();
                                let res = crate::history_sync::sync_phone_messages_with_report(
                                    &s,
                                    &poll_clone,
                                    &mut threads,
                                    send_phone_prompt,
                                    move |progress, status| {
                                        let _ = gui_tx_prog.send(GuiEvent::PhoneSyncProgress {
                                            progress,
                                            status,
                                        });
                                        ctx_prog.request_repaint();
                                    },
                                )
                                .await;
                                let cancelled = crate::history_sync::PHONE_SYNC_CANCEL
                                    .load(Ordering::Relaxed);
                                // Read while PHONE_SYNC_RUNNING is still set: a new run clears
                                // this global as soon as it starts.
                                let phone_error = crate::history_sync::last_phone_sync_error();
                                if session_matches_active(&s) {
                                    match res {
                                        Ok(report) => {
                                            let _ = gui_tx_clone.send(GuiEvent::PhoneSyncFinished {
                                                threads,
                                                added: report.added,
                                                active_threads: report.active_threads,
                                                cancelled,
                                                error: None,
                                                phone_error,
                                                warnings: report.warnings,
                                            });
                                        }
                                        Err(e) => {
                                            let _ = gui_tx_clone.send(GuiEvent::PhoneSyncFinished {
                                                threads,
                                                added: 0,
                                                active_threads: 0,
                                                cancelled,
                                                error: Some(e.to_string()),
                                                phone_error,
                                                warnings: Vec::new(),
                                            });
                                        }
                                    }
                                    ctx_clone.request_repaint();
                                }
                                crate::history_sync::PHONE_SYNC_RUNNING
                                    .store(false, Ordering::SeqCst);
                            });
                        }
                        WorkerCmd::SetProxy { proxy_url } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let res = {
                                    let mut s = session_clone.lock().await;
                                    let r = s
                                        .set_proxy(Some(&proxy_url))
                                        .map_err(|e| e.to_string());
                                    if r.is_ok() {
                                        let _ = s.save_to_file("session.json");
                                    }
                                    r
                                };
                                let _ = gui_tx_clone.send(GuiEvent::ProxyUpdated(res));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::DownloadFile {
                            url,
                            file_name,
                            download_dir,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let (client, uin) = {
                                    let s = session_clone.lock().await;
                                    (
                                        s.http.clone(),
                                        s.login.as_ref().map(|l| l.uin.clone()).unwrap_or_default(),
                                    )
                                };
                                let res = download_attachment_with_original_name(
                                    &client,
                                    &url,
                                    &file_name,
                                    &download_dir,
                                    &uin,
                                )
                                .await;
                                let _ = gui_tx_clone.send(GuiEvent::FileDownloaded(res));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SaveMedia { url, file_name } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let client = session_clone.lock().await.http.clone();
                                let result =
                                    save_media_to_downloads(&client, &url, &file_name).await;
                                let _ = gui_tx_clone.send(GuiEvent::MediaSaved { url, result });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::FetchDocPreview {
                            msg_id,
                            url,
                            file_name,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let client = { session_clone.lock().await.clone().http };
                                let res = download_preview_bytes(&client, &url).await;
                                match res {
                                    Ok(bytes) => {
                                        let ext = file_name
                                            .rsplit('.')
                                            .next()
                                            .unwrap_or_default()
                                            .to_ascii_lowercase();
                                        // Extract trên blocking thread (zip/pdf CPU-bound).
                                        let extracted = tokio::task::spawn_blocking(move || {
                                            crate::doc_preview::extract_text(&bytes, &ext)
                                        })
                                        .await
                                        .map_err(|e| format!("Lỗi tác vụ trích text: {e}"))
                                        .and_then(|r| r);
                                        match extracted {
                                            Ok(text) => {
                                                let _ = gui_tx_clone.send(
                                                    GuiEvent::DocPreviewReady { msg_id, text },
                                                );
                                            }
                                            Err(err) => {
                                                let _ = gui_tx_clone.send(
                                                    GuiEvent::DocPreviewFailed { msg_id, err },
                                                );
                                            }
                                        }
                                    }
                                    Err(err) => {
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::DocPreviewFailed { msg_id, err });
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::FetchVideoThumbnail { key, url } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                // No ffmpeg -> no thumbnail, no crash: the bubble
                                // keeps its fallback card below.
                                if !crate::media::is_ffmpeg_available() {
                                    let _ = gui_tx_clone.send(GuiEvent::StickerImageFailed {
                                        key,
                                        permanent: false,
                                    });
                                    ctx_clone.request_repaint();
                                    return;
                                }
                                let bytes = if crate::endpoints::validate_public_http_url(&url).is_ok() {
                                    let client = { session_clone.lock().await.clone().http };
                                    match client
                                        .get(&url)
                                        .timeout(std::time::Duration::from_secs(20))
                                        .header("Range", "bytes=0-8388607")
                                        .send()
                                        .await
                                    {
                                        Ok(resp) if resp.status().is_success() => {
                                            crate::endpoints::read_response_bytes_capped(
                                                resp,
                                                32 * 1024 * 1024,
                                            )
                                            .await
                                            .ok()
                                        }
                                        _ => None,
                                    }
                                } else {
                                    None
                                };
                                let Some(bytes) = bytes else {
                                    let _ = gui_tx_clone.send(GuiEvent::StickerImageFailed {
                                        key,
                                        permanent: false,
                                    });
                                    ctx_clone.request_repaint();
                                    return;
                                };
                                let frame = tokio::task::spawn_blocking(move || {
                                    extract_first_video_frame(&bytes)
                                })
                                .await
                                .ok()
                                .flatten();
                                let Some(rgba) = frame else {
                                    let _ = gui_tx_clone.send(GuiEvent::StickerImageFailed {
                                        key,
                                        permanent: false,
                                    });
                                    ctx_clone.request_repaint();
                                    return;
                                };
                                let size = [rgba.width() as usize, rgba.height() as usize];
                                let pixels = rgba.as_flat_samples();
                                let color_img = egui::ColorImage::from_rgba_unmultiplied(
                                    size,
                                    pixels.as_slice(),
                                );
                                let _ = gui_tx_clone.send(GuiEvent::StickerImageReady {
                                    key,
                                    image: color_img,
                                });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SendTyping {
                            thread_id,
                            is_group,
                        } => {
                            let session_clone = session.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let _ = crate::chat::send_typing_indicator(&s, &thread_id, is_group).await;
                            });
                        }
                        WorkerCmd::SendSeen {
                            thread_id,
                            is_group,
                            last_msg_id,
                        } => {
                            let session_clone = session.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let _ = crate::chat::send_seen_v2(&s, &thread_id, is_group, &last_msg_id).await;
                            });
                        }
                        WorkerCmd::RefreshWorkspaceSnapshots { uin } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                let scheduled_items =
                                    crate::scheduler::list_pending_scheduled(&db, None)
                                        .unwrap_or_default();
                                let mut saved_items = Vec::new();
                                let mut draft_threads = Vec::new();
                                let mut draft_map = std::collections::HashMap::new();
                                let mut draft_reply_map = std::collections::HashMap::new();
                                let mut reminder_items = Vec::new();
                                let mut message_script_threads = Vec::new();
                                if let Ok(st) = crate::store::MessageStore::open(&db) {
                                    saved_items = st.list_saved_items();
                                    draft_threads = st.list_draft_threads();
                                    for tid in &draft_threads {
                                        if let Some(d) = st.get_draft(tid) {
                                            if !d.text.is_empty() {
                                                draft_map.insert(tid.clone(), d.text);
                                            }
                                            if !d.reply_ref.is_empty() {
                                                draft_reply_map.insert(tid.clone(), d.reply_ref);
                                            }
                                        }
                                    }
                                    reminder_items = st.list_reminders();
                                    let mut msg_set = std::collections::HashSet::new();
                                    for sc in st.all_enabled_scripts() {
                                        if matches!(
                                            crate::thread_script::parse_trigger(
                                                &sc.trigger,
                                                &sc.trigger_arg
                                            ),
                                            crate::thread_script::TriggerKind::OnMessage
                                                | crate::thread_script::TriggerKind::OnKeyword(_)
                                        ) {
                                            msg_set.insert(sc.thread_id);
                                        }
                                    }
                                    message_script_threads = msg_set.into_iter().collect();
                                }
                                let _ = gui_tx_clone.send(GuiEvent::WorkspaceSnapshotsLoaded {
                                    scheduled_items,
                                    saved_items,
                                    draft_threads,
                                    draft_map,
                                    draft_reply_map,
                                    reminder_items,
                                    message_script_threads,
                                });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SearchHistory {
                            uin,
                            query_raw,
                            cache_key,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                let pq = crate::store::parse_search_query(&query_raw);
                                let hits = crate::store::MessageStore::open_no_migrate(&db)
                                    .and_then(|st| st.search_messages_advanced(&pq, 25))
                                    .unwrap_or_default();
                                let _ = gui_tx_clone.send(GuiEvent::HistorySearchResults {
                                    cache_key,
                                    hits,
                                });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::MarkThreadRead {
                            uin,
                            thread_id,
                            last_msg_id,
                        } => {
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                if let Ok(mut st) = crate::store::MessageStore::open(&db) {
                                    let _ = st.set_thread_read(&thread_id, &last_msg_id);
                                }
                            });
                        }
                        WorkerCmd::SaveDraft {
                            uin,
                            thread_id,
                            text,
                            reply_ref,
                            now_sec,
                        } => {
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                if let Ok(mut st) = crate::store::MessageStore::open(&db) {
                                    let _ = st.set_draft(&thread_id, &text, &reply_ref, now_sec);
                                }
                            });
                        }
                        WorkerCmd::LoadGroupNote { uin, thread_id } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                match crate::store::MessageStore::open(&db) {
                                    Ok(store) => {
                                        let note = store.get_group_note(&thread_id);
                                        let watch = store.list_group_watch(&thread_id);
                                        let _ = gui_tx_clone.send(GuiEvent::GroupNoteLoaded {
                                            thread_id,
                                            uin,
                                            note: Some(note),
                                            watch,
                                            error: None,
                                        });
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone.send(GuiEvent::GroupNoteLoaded {
                                            thread_id,
                                            uin,
                                            note: None,
                                            watch: Vec::new(),
                                            error: Some(e.to_string()),
                                        });
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SetGroupNote {
                            uin,
                            thread_id,
                            note,
                            now_sec,
                            now_ms,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                let res = crate::store::MessageStore::open(&db)
                                    .and_then(|mut st| st.set_group_note(&thread_id, &note, now_sec));
                                match res {
                                    Ok(()) => {
                                        let saved_at = crate::clock::message_time(now_ms);
                                        let _ = gui_tx_clone.send(GuiEvent::GroupNoteSaved {
                                            thread_id,
                                            saved_at_label: format!("Đã lưu {saved_at}"),
                                            error: None,
                                        });
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone.send(GuiEvent::GroupNoteSaved {
                                            thread_id,
                                            saved_at_label: String::new(),
                                            error: Some(e.to_string()),
                                        });
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::ModifyGroupWatch {
                            uin,
                            thread_id,
                            keyword,
                            add,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                let Ok(mut st) = crate::store::MessageStore::open(&db) else {
                                    return;
                                };
                                let (toast, clear_input) = if add {
                                    match st.add_group_watch(&thread_id, &keyword) {
                                        Ok(true) => (None, true),
                                        _ => (
                                            Some("Từ khóa đã có hoặc lưu thất bại".to_string()),
                                            false,
                                        ),
                                    }
                                } else {
                                    let _ = st.remove_group_watch(&thread_id, &keyword);
                                    (None, false)
                                };
                                let keywords = st.list_group_watch(&thread_id);
                                let _ = gui_tx_clone.send(GuiEvent::GroupWatchUpdated {
                                    thread_id,
                                    keywords,
                                    toast,
                                    clear_input,
                                });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::LoadThreadPrivacy { uin, thread_id } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                let allowed = crate::store::MessageStore::open(&db)
                                    .map(|st| crate::thread_script::privacy_allowed(&st, &thread_id))
                                    .unwrap_or(false);
                                let _ = gui_tx_clone.send(GuiEvent::ThreadPrivacyUpdated {
                                    thread_id,
                                    allowed,
                                    error: None,
                                });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SetThreadPrivacy {
                            uin,
                            thread_id,
                            allowed,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                match crate::store::MessageStore::open(&db) {
                                    Ok(mut st) => {
                                        let val = if allowed { "true" } else { "false" };
                                        match st.thread_kv_set(
                                            &thread_id,
                                            crate::thread_script::PRIVACY_KEY,
                                            val,
                                        ) {
                                            Ok(()) => {
                                                let _ = st.push_script_log(
                                                    &thread_id,
                                                    "privacy",
                                                    "info",
                                                    &format!("GUI set llm_read_attachments={allowed}"),
                                                );
                                                let _ = gui_tx_clone.send(
                                                    GuiEvent::ThreadPrivacyUpdated {
                                                        thread_id,
                                                        allowed,
                                                        error: None,
                                                    },
                                                );
                                            }
                                            Err(e) => {
                                                let prev = crate::thread_script::privacy_allowed(
                                                    &st, &thread_id,
                                                );
                                                let _ = gui_tx_clone.send(
                                                    GuiEvent::ThreadPrivacyUpdated {
                                                        thread_id,
                                                        allowed: prev,
                                                        error: Some(format!(
                                                            "Lỗi lưu quyền riêng tư: {e}"
                                                        )),
                                                    },
                                                );
                                            }
                                        }
                                    }
                                    Err(_) => {
                                        let _ =
                                            gui_tx_clone.send(GuiEvent::ThreadPrivacyUpdated {
                                                thread_id,
                                                allowed: !allowed,
                                                error: Some(
                                                    "Lỗi mở DB — quyền giữ nguyên".into(),
                                                ),
                                            });
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SetSavedItem {
                            uin,
                            thread_id,
                            msg_id,
                            starred,
                            note_and_due,
                            now_sec,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                let mut items = Vec::new();
                                let mut toast = None;
                                if let Ok(mut st) = crate::store::MessageStore::open(&db) {
                                    if let Some((note, due_at)) = note_and_due {
                                        let _ =
                                            st.set_saved_note_due(&msg_id, &thread_id, &note, due_at);
                                        toast = Some("Đã lưu ghi chú".to_string());
                                    } else if starred {
                                        let _ = st.save_message_item(&msg_id, &thread_id, now_sec);
                                    } else {
                                        let _ = st.unsave_message_item(&msg_id);
                                        toast = Some("Đã bỏ lưu tin nhắn".to_string());
                                    }
                                    items = st.list_saved_items();
                                }
                                let _ = gui_tx_clone.send(GuiEvent::SavedItemsLoaded {
                                    items,
                                    toast,
                                });
                                REMINDER_DUE_DIRTY.store(true, std::sync::atomic::Ordering::Release);
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::LoadMessageEdits {
                            uin,
                            msg_id,
                            current_text,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                let items = crate::store::MessageStore::open_no_migrate(&db)
                                    .map(|s| s.list_message_edits(&msg_id))
                                    .unwrap_or_default();
                                let _ = gui_tx_clone.send(GuiEvent::MessageEditsLoaded {
                                    msg_id,
                                    current_text,
                                    items,
                                });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::AddReminder {
                            uin,
                            thread_id,
                            msg_id,
                            due_at,
                            preview,
                            now_sec,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                match crate::store::MessageStore::open(&db) {
                                    Ok(mut st) => {
                                        match st.add_reminder(
                                            &thread_id, &msg_id, due_at, &preview, now_sec,
                                        ) {
                                            Ok(_) => {
                                                let items = st.list_reminders();
                                                let _ = gui_tx_clone.send(
                                                    GuiEvent::RemindersLoaded {
                                                        items,
                                                        toast: Some(format!(
                                                            "⏰ Sẽ nhắc lại lúc {}",
                                                            crate::scheduler::format_reminder_time(
                                                                due_at, now_sec
                                                            )
                                                        )),
                                                    },
                                                );
                                            }
                                            Err(e) => {
                                                let _ = gui_tx_clone.send(GuiEvent::ToastNotice(
                                                    format!("⚠️ {e}"),
                                                ));
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::ToastNotice(format!("⚠️ {e}")));
                                    }
                                }
                                ctx_clone.request_repaint();
                                REMINDER_DUE_DIRTY.store(true, std::sync::atomic::Ordering::Release);
                            });
                        }
                        WorkerCmd::DeleteReminder { uin, id } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                if let Ok(mut st) = crate::store::MessageStore::open(&db) {
                                    let _ = st.delete_reminder(id);
                                    let items = st.list_reminders();
                                    let _ = gui_tx_clone.send(GuiEvent::RemindersLoaded {
                                        items,
                                        toast: None,
                                    });
                                    REMINDER_DUE_DIRTY
                                        .store(true, std::sync::atomic::Ordering::Release);
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::DeleteLocalThread { uin, thread_id } => {
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                if let Ok(mut st) = crate::store::MessageStore::open(&db) {
                                    let _ = st.delete_thread(&thread_id);
                                }
                            });
                        }
                        WorkerCmd::LoadThreadVanish { uin, thread_id } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                if let Some((duration_sec, started_at_sec)) =
                                    crate::store::MessageStore::open(&db)
                                        .ok()
                                        .and_then(|st| st.load_thread_vanish(&thread_id))
                                        .filter(|(d, _)| *d > 0)
                                {
                                    let _ = gui_tx_clone.send(GuiEvent::VanishSettingChanged {
                                        thread_id,
                                        duration_sec,
                                        started_at_sec,
                                    });
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::RunMessageScripts {
                            uin,
                            items,
                            snapshot,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                let Ok(store) = crate::store::MessageStore::open(&db) else {
                                    return;
                                };
                                for (thread_id, fresh) in &items {
                                    if !store.thread_has_message_scripts(thread_id) {
                                        continue;
                                    }
                                    let scripts = store.list_thread_scripts(thread_id);
                                    for s in scripts.iter().filter(|s| s.enabled) {
                                        let kind = crate::thread_script::parse_trigger(
                                            &s.trigger,
                                            &s.trigger_arg,
                                        );
                                        for m in fresh {
                                            if !crate::thread_script::trigger_fires_on_message(
                                                &kind, &m.text,
                                            ) {
                                                continue;
                                            }
                                            let ev = crate::thread_script::ScriptEvent::message(
                                                &m.text, &m.sender,
                                            );
                                            match crate::thread_script::run_script(
                                                &db, &snapshot, thread_id, s, &ev,
                                            ) {
                                                Ok(out) => {
                                                    if let Some(wtx) = WORKER_TX.get() {
                                                        for o in out.outbox {
                                                            let is_group = snapshot
                                                                .iter()
                                                                .find(|t| t.id == o.thread_id)
                                                                .map(|t| t.is_group)
                                                                .unwrap_or(false);
                                                            let _ =
                                                                wtx.send(WorkerCmd::SendMessage {
                                                                    to_id: o.thread_id,
                                                                    text: o.text,
                                                                    is_group,
                                                                });
                                                        }
                                                    }
                                                    for t in out.toasts {
                                                        let _ = gui_tx_clone.send(
                                                            GuiEvent::ScriptToast {
                                                                thread_id: thread_id.clone(),
                                                                message: t,
                                                            },
                                                        );
                                                    }
                                                    if !out.output.is_empty() {
                                                        let _ = gui_tx_clone.send(
                                                            GuiEvent::ScriptToast {
                                                                thread_id: thread_id.clone(),
                                                                message: format!(
                                                                    "⚙️ {}: {}",
                                                                    s.name, out.output
                                                                ),
                                                            },
                                                        );
                                                    }
                                                    let _ = gui_tx_clone.send(
                                                        GuiEvent::ScriptLogsUpdated {
                                                            thread_id: thread_id.clone(),
                                                        },
                                                    );
                                                }
                                                Err(e) => {
                                                    crate::thread_script::persist_error_log(
                                                        &db,
                                                        thread_id,
                                                        &s.name,
                                                        &e.to_string(),
                                                    );
                                                    let _ = gui_tx_clone.send(
                                                        GuiEvent::ScriptLogsUpdated {
                                                            thread_id: thread_id.clone(),
                                                        },
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::ThreadScriptOp { uin, op } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                match op {
                                    ThreadScriptAction::Load { thread_id } => {
                                        let (scripts, logs) = crate::store::MessageStore::open(&db)
                                            .map(|s| {
                                                (
                                                    s.list_thread_scripts(&thread_id),
                                                    s.list_script_logs(&thread_id, 30),
                                                )
                                            })
                                            .unwrap_or_default();
                                        let _ = gui_tx_clone.send(GuiEvent::ThreadScriptsLoaded {
                                            thread_id,
                                            scripts,
                                            logs,
                                        });
                                    }
                                    ThreadScriptAction::CreateTemplate {
                                        thread_id,
                                        name,
                                        code,
                                        trig_main,
                                        trig_arg,
                                        label,
                                    } => {
                                        let ok = crate::store::MessageStore::open(&db)
                                            .and_then(|mut store| {
                                                store.save_thread_script(
                                                    &thread_id, &name, &code, &trig_main,
                                                    &trig_arg, true,
                                                )
                                            })
                                            .map(|id| id > 0)
                                            .unwrap_or(false);
                                        let _ = gui_tx_clone.send(GuiEvent::ThreadScriptSaved {
                                            thread_id,
                                            close_editor: false,
                                            ok,
                                            toast: Some(if ok {
                                                format!("Đã tạo script từ mẫu {label}")
                                            } else {
                                                "⚠️ Tạo script thất bại".to_string()
                                            }),
                                            logs: None,
                                        });
                                    }
                                    ThreadScriptAction::Save {
                                        thread_id,
                                        edit_id,
                                        name,
                                        code,
                                        trigger,
                                        trigger_arg,
                                    } => {
                                        let ok = crate::store::MessageStore::open(&db)
                                            .map(|mut store| {
                                                if let Some(id) = edit_id {
                                                    store
                                                        .update_thread_script(
                                                            id,
                                                            &thread_id,
                                                            &name,
                                                            &code,
                                                            &trigger,
                                                            &trigger_arg,
                                                            true,
                                                        )
                                                        .unwrap_or(false)
                                                } else {
                                                    store
                                                        .save_thread_script(
                                                            &thread_id,
                                                            &name,
                                                            &code,
                                                            &trigger,
                                                            &trigger_arg,
                                                            true,
                                                        )
                                                        .map(|new_id| new_id > 0)
                                                        .unwrap_or(false)
                                                }
                                            })
                                            .unwrap_or(false);
                                        let _ = gui_tx_clone.send(GuiEvent::ThreadScriptSaved {
                                            thread_id,
                                            close_editor: ok,
                                            ok,
                                            toast: Some(if ok {
                                                "Đã lưu script".to_string()
                                            } else {
                                                "⚠️ Lưu thất bại (lỗi DB)".to_string()
                                            }),
                                            logs: None,
                                        });
                                    }
                                    ThreadScriptAction::SetEnabled {
                                        thread_id,
                                        id,
                                        enabled,
                                    } => {
                                        let ok = crate::store::MessageStore::open(&db)
                                            .and_then(|mut store| {
                                                store.set_thread_script_enabled(id, enabled)
                                            })
                                            .is_ok();
                                        let _ = gui_tx_clone.send(GuiEvent::ThreadScriptSaved {
                                            thread_id,
                                            close_editor: false,
                                            ok,
                                            toast: None,
                                            logs: None,
                                        });
                                    }
                                    ThreadScriptAction::Delete {
                                        thread_id,
                                        id,
                                        close_editor,
                                    } => {
                                        let ok = crate::store::MessageStore::open(&db)
                                            .and_then(|mut store| {
                                                store.delete_thread_script(id, &thread_id)
                                            })
                                            .is_ok();
                                        let _ = gui_tx_clone.send(GuiEvent::ThreadScriptSaved {
                                            thread_id,
                                            close_editor,
                                            ok,
                                            toast: Some(if ok {
                                                "Đã xóa script".to_string()
                                            } else {
                                                "⚠️ Xóa script thất bại".to_string()
                                            }),
                                            logs: None,
                                        });
                                    }
                                    ThreadScriptAction::ClearLogs { thread_id } => {
                                        let ok = crate::store::MessageStore::open(&db)
                                            .and_then(|mut store| store.clear_script_logs(&thread_id))
                                            .is_ok();
                                        let _ = gui_tx_clone.send(GuiEvent::ThreadScriptSaved {
                                            thread_id,
                                            close_editor: false,
                                            ok,
                                            toast: Some("Đã xóa log script".to_string()),
                                            logs: Some(Vec::new()),
                                        });
                                    }
                                    ThreadScriptAction::RunTest {
                                        thread_id,
                                        script,
                                        snapshot,
                                    } => {
                                        let ev = crate::thread_script::ScriptEvent::test();
                                        let (output, outbox, toasts, is_group) =
                                            match crate::thread_script::run_script(
                                                &db,
                                                &snapshot,
                                                &thread_id,
                                                &script,
                                                &ev,
                                            ) {
                                                Ok(out) => {
                                                    let is_group = snapshot
                                                        .iter()
                                                        .find(|t| t.id == thread_id)
                                                        .map(|t| t.is_group)
                                                        .unwrap_or(false);
                                                    let mut shown = out.output.clone();
                                                    if !out.outbox.is_empty() {
                                                        shown.push_str(&format!(
                                                            "\n📤 {} tin đã xếp hàng gửi",
                                                            out.outbox.len()
                                                        ));
                                                    }
                                                    if shown.trim().is_empty() {
                                                        shown = "(chạy xong, không có output)"
                                                            .to_string();
                                                    }
                                                    (shown, out.outbox, out.toasts, is_group)
                                                }
                                                Err(e) => {
                                                    crate::thread_script::persist_error_log(
                                                        &db,
                                                        &thread_id,
                                                        &script.name,
                                                        &e.to_string(),
                                                    );
                                                    (
                                                        format!("❌ {e}"),
                                                        Vec::new(),
                                                        Vec::new(),
                                                        false,
                                                    )
                                                }
                                            };
                                        let logs = crate::store::MessageStore::open(&db)
                                            .map(|st| st.list_script_logs(&thread_id, 30))
                                            .unwrap_or_default();
                                        let _ =
                                            gui_tx_clone.send(GuiEvent::ThreadScriptRunResult {
                                                thread_id,
                                                output,
                                                outbox,
                                                toasts,
                                                is_group,
                                                logs,
                                            });
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SchedulerOp { uin, op } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                let mut toast = None;
                                let mut clear_input = false;
                                match op {
                                    SchedulerAction::Refresh => {}
                                    SchedulerAction::Schedule {
                                        thread_id,
                                        thread_name,
                                        is_group,
                                        text,
                                        target_ts,
                                        now_ts,
                                    } => {
                                        match crate::scheduler::schedule_message(
                                            &db,
                                            &thread_id,
                                            &thread_name,
                                            is_group,
                                            &text,
                                            target_ts,
                                            now_ts,
                                        ) {
                                            Ok(_) => {
                                                clear_input = true;
                                                toast = Some(format!(
                                                    "✅ Đã hẹn giờ gửi tới {thread_name} lúc {}",
                                                    crate::scheduler::format_schedule_time(
                                                        target_ts
                                                    )
                                                ));
                                            }
                                            Err(e) => {
                                                toast = Some(format!("⚠️ Lỗi đặt lịch hẹn giờ: {e}"));
                                            }
                                        }
                                    }
                                    SchedulerAction::Update {
                                        id,
                                        text,
                                        target_ts,
                                    } => {
                                        match crate::scheduler::update_scheduled_message(
                                            &db, id, &text, target_ts,
                                        ) {
                                            Ok(true) => {
                                                clear_input = true;
                                                toast = Some(format!(
                                                    "✅ Đã cập nhật lịch gửi lúc {}",
                                                    crate::scheduler::format_schedule_time(
                                                        target_ts
                                                    )
                                                ));
                                            }
                                            Ok(false) => {
                                                toast = Some("⚠️ Không thể cập nhật: tin nhắn đang gửi hoặc không còn trong hàng đợi.".into());
                                            }
                                            Err(e) => {
                                                toast = Some(format!("⚠️ Lỗi cập nhật lịch hẹn: {e}"));
                                            }
                                        }
                                    }
                                    SchedulerAction::Cancel { id } => {
                                        let _ = crate::scheduler::cancel_scheduled_message(&db, id);
                                        toast = Some("Đã hủy tin nhắn hẹn giờ".to_string());
                                    }
                                }
                                let items = crate::scheduler::list_pending_scheduled(&db, None)
                                    .unwrap_or_default();
                                let _ = gui_tx_clone.send(GuiEvent::ScheduledItemsLoaded {
                                    items,
                                    toast,
                                    clear_input,
                                });
                                SCHED_DUE_DIRTY.store(true, std::sync::atomic::Ordering::Release);
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::AppLockOp { op } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                match op {
                                    AppLockWorkerOp::Unlock {
                                        mut cfg,
                                        candidate,
                                        now_secs,
                                    } => {
                                        let outcome = cfg.verify_attempt(&candidate, now_secs);
                                        let _ = cfg.save_default();
                                        let _ = gui_tx_clone.send(GuiEvent::AppLockUnlocked {
                                            cfg,
                                            outcome,
                                        });
                                    }
                                    AppLockWorkerOp::Enable {
                                        mode,
                                        passcode,
                                        lock_on_sleep,
                                        idle_timeout_secs,
                                        hide_notifications,
                                        is_onboarding,
                                    } => {
                                        let result = crate::app_lock::AppLockConfig::create_enabled(
                                            mode, &passcode,
                                        )
                                        .map_err(|e| format!("Không thể tạo mã khoá: {e}"))
                                        .and_then(|mut cfg| {
                                            cfg.lock_on_sleep = lock_on_sleep;
                                            cfg.idle_timeout_secs = idle_timeout_secs;
                                            cfg.hide_notifications_when_locked =
                                                hide_notifications;
                                            cfg.save_default()
                                                .map(|()| cfg)
                                                .map_err(|e| format!("Không thể lưu app_lock.json: {e}"))
                                        });
                                        let _ = gui_tx_clone.send(GuiEvent::AppLockConfigured {
                                            result,
                                            is_onboarding,
                                        });
                                    }
                                    AppLockWorkerOp::Change {
                                        mut cfg,
                                        current,
                                        mode,
                                        new_code,
                                        now_secs,
                                    } => {
                                        let res = cfg
                                            .change_passcode(&current, mode, &new_code, now_secs)
                                            .map_err(|e| format!("Không thể đổi mã khoá: {e}"));
                                        if matches!(
                                            res,
                                            Ok(crate::app_lock::ChangePasscodeOutcome::Changed)
                                                | Ok(crate::app_lock::ChangePasscodeOutcome::VerifyFailed(_))
                                        ) {
                                            if let Err(e) = cfg.save_default() {
                                                let _ = gui_tx_clone.send(GuiEvent::AppLockChanged {
                                                    cfg,
                                                    outcome: Err(format!(
                                                        "Không thể lưu app_lock.json: {e}"
                                                    )),
                                                });
                                                ctx_clone.request_repaint();
                                                return;
                                            }
                                        }
                                        let _ = gui_tx_clone.send(GuiEvent::AppLockChanged {
                                            cfg,
                                            outcome: res,
                                        });
                                    }
                                    AppLockWorkerOp::Disable {
                                        mut cfg,
                                        current,
                                        now_secs,
                                    } => {
                                        let outcome = cfg.verify_attempt(&current, now_secs);
                                        let remove_err = if matches!(
                                            outcome,
                                            crate::app_lock::VerifyOutcome::Unlocked
                                        ) {
                                            crate::app_lock::AppLockConfig::remove_default()
                                                .err()
                                                .map(|e| format!("Không thể xoá app_lock.json: {e}"))
                                        } else {
                                            let _ = cfg.save_default();
                                            None
                                        };
                                        let _ = gui_tx_clone.send(GuiEvent::AppLockDisabled {
                                            cfg,
                                            outcome,
                                            remove_err,
                                        });
                                    }
                                    AppLockWorkerOp::Persist { cfg } => {
                                        let _ = cfg.save_default();
                                    }
                                    AppLockWorkerOp::HiddenPinSetup { new_pin } => {
                                        let res =
                                            crate::app_lock::create_hidden_pin_digest(&new_pin)
                                                .map_err(|e| e.to_string());
                                        let _ = gui_tx_clone.send(GuiEvent::HiddenPinOpResult(
                                            HiddenPinWorkerResult::Setup(res),
                                        ));
                                    }
                                    AppLockWorkerOp::HiddenPinChange {
                                        current_pin,
                                        salt,
                                        hash,
                                        new_pin,
                                    } => {
                                        let res = if !crate::app_lock::verify_hidden_pin_digest(
                                            &current_pin,
                                            &salt,
                                            &hash,
                                        ) {
                                            Err("Mã PIN hiện tại không đúng".to_string())
                                        } else {
                                            crate::app_lock::create_hidden_pin_digest(&new_pin)
                                                .map_err(|e| e.to_string())
                                        };
                                        let _ = gui_tx_clone.send(GuiEvent::HiddenPinOpResult(
                                            HiddenPinWorkerResult::Change(res),
                                        ));
                                    }
                                    AppLockWorkerOp::HiddenPinDisable {
                                        current_pin,
                                        salt,
                                        hash,
                                    } => {
                                        let ok = crate::app_lock::verify_hidden_pin_digest(
                                            &current_pin,
                                            &salt,
                                            &hash,
                                        );
                                        let res = if ok {
                                            Ok(())
                                        } else {
                                            Err("Mã PIN hiện tại không đúng".to_string())
                                        };
                                        let _ = gui_tx_clone.send(GuiEvent::HiddenPinOpResult(
                                            HiddenPinWorkerResult::Disable(res),
                                        ));
                                    }
                                    AppLockWorkerOp::HiddenPinUnlockThread {
                                        current_pin,
                                        salt,
                                        hash,
                                        idx,
                                        thread_id,
                                        is_group,
                                        unhide_only,
                                    } => {
                                        let ok = crate::app_lock::verify_hidden_pin_digest(
                                            &current_pin,
                                            &salt,
                                            &hash,
                                        );
                                        let _ = gui_tx_clone.send(GuiEvent::HiddenPinOpResult(
                                            HiddenPinWorkerResult::UnlockThread {
                                                ok,
                                                idx,
                                                thread_id,
                                                is_group,
                                                unhide_only,
                                            },
                                        ));
                                    }
                                    AppLockWorkerOp::HiddenPinCheckSearch { query, salt, hash } => {
                                        let matched = crate::app_lock::verify_hidden_pin_digest(
                                            &query, &salt, &hash,
                                        );
                                        let _ = gui_tx_clone.send(GuiEvent::HiddenPinOpResult(
                                            HiddenPinWorkerResult::SearchMatch { query, matched },
                                        ));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::PasteClipboard => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let files = super::os_ops::read_clipboard_file_list();
                                if !files.is_empty() {
                                    let batch = super::attachments::prepare_batch(files);
                                    let _ = gui_tx_clone.send(GuiEvent::AttachmentsPrepared(batch));
                                } else if let Some((path, width, height, image)) =
                                    super::os_ops::read_clipboard_image_to_png()
                                {
                                    let _ = gui_tx_clone.send(GuiEvent::ClipboardBitmapReady {
                                        path,
                                        width,
                                        height,
                                        image,
                                    });
                                } else {
                                    let _ = gui_tx_clone.send(GuiEvent::ToastNotice(
                                        "Không tìm thấy hình ảnh hoặc tệp nào trong Clipboard"
                                            .into(),
                                    ));
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::PickSettingsFolder { uin, kind, title } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                match super::os_ops::pick_native_folder_dialog_result(&title) {
                                    super::os_ops::FolderPick::Picked(dir_path) => match kind {
                                        SettingsFolderKind::DownloadDir => {
                                            let _ = gui_tx_clone.send(GuiEvent::DownloadDirPicked(
                                                dir_path.display().to_string(),
                                            ));
                                        }
                                        SettingsFolderKind::StorageRoot => {
                                            let res =
                                                crate::storage_manager::relocate_storage_root(
                                                    &dir_path,
                                                )
                                                .map(|()| dir_path.display().to_string())
                                                .map_err(|e| format!("⚠️ {e}"));
                                            crate::storage_manager::trigger_scan();
                                            let _ = gui_tx_clone.send(
                                                GuiEvent::StorageRootRelocated { root: res },
                                            );
                                        }
                                        SettingsFolderKind::MigrateDir => {
                                            let db_path = crate::store::db_path_for_account(&uin);
                                            let res = crate::store::import_history_from_path(
                                                &dir_path, &db_path,
                                            );
                                            let mut threads =
                                                crate::chat::load_threads_cache_for(&uin);
                                            if res.is_ok() {
                                                crate::store::load_history_into_threads(
                                                    &db_path,
                                                    &mut threads,
                                                    crate::store::MessageStore::PRELOAD_MSGS,
                                                );
                                            }
                                            let _ = gui_tx_clone.send(GuiEvent::HistoryImported {
                                                uin,
                                                threads,
                                                report: res.map_err(|e| e.to_string()),
                                            });
                                        }
                                    },
                                    super::os_ops::FolderPick::LaunchFailed(e) => {
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::ToastNotice(format!("⚠️ {e}")));
                                    }
                                    super::os_ops::FolderPick::Cancelled => {}
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::PickAndImportHistory { uin } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                if let Some(src_path) = super::os_ops::pick_single_file() {
                                    let db_path = crate::store::db_path_for_account(&uin);
                                    let res = crate::store::import_history_from_path(
                                        &src_path, &db_path,
                                    );
                                    let mut threads = crate::chat::load_threads_cache_for(&uin);
                                    if res.is_ok() {
                                        crate::store::load_history_into_threads(
                                            &db_path,
                                            &mut threads,
                                            crate::store::MessageStore::PRELOAD_MSGS,
                                        );
                                    }
                                    let _ = gui_tx_clone.send(GuiEvent::HistoryImported {
                                        uin,
                                        threads,
                                        report: res.map_err(|e| e.to_string()),
                                    });
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::ClearAllCaches => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let freed = crate::storage_manager::clear_all_caches();
                                crate::storage_manager::trigger_scan();
                                let _ = gui_tx_clone.send(GuiEvent::CachesCleared(freed));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::DownloadVideoToCache { uin, url } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                if crate::endpoints::validate_external_http_url(&url).is_err() {
                                    return;
                                }
                                let hash = crate::crypto::md5_hex(&url);
                                let target_path = crate::storage_manager::ensure_media_category_dir(
                                    &uin,
                                    crate::storage_manager::MediaCategory::Videos,
                                )
                                .join(format!("zlite_video_{hash}.mp4"));
                                let tp_check = target_path.clone();
                                let already_cached = tokio::task::spawn_blocking(move || {
                                    std::fs::metadata(&tp_check)
                                        .map(|m| m.len() > 0)
                                        .unwrap_or(false)
                                })
                                .await
                                .unwrap_or(false);
                                if already_cached {
                                    let _ = gui_tx_clone.send(GuiEvent::VideoDownloadReady {
                                        url,
                                        path: target_path,
                                    });
                                    ctx_clone.request_repaint();
                                    return;
                                }
                                if let Ok(resp) = crate::endpoints::shared_http_client()
                                    .get(&url)
                                    .timeout(std::time::Duration::from_secs(60))
                                    .send()
                                    .await
                                {
                                    if let Ok(bytes) = crate::endpoints::read_response_bytes_capped(
                                        resp,
                                        128 * 1024 * 1024,
                                    )
                                    .await
                                    {
                                        if !bytes.is_empty() {
                                            let tp = target_path.clone();
                                            let written = tokio::task::spawn_blocking(move || {
                                                std::fs::write(&tp, &bytes).is_ok()
                                            })
                                            .await
                                            .unwrap_or(false);
                                            if written {
                                                let _ = gui_tx_clone.send(
                                                    GuiEvent::VideoDownloadReady {
                                                        url,
                                                        path: target_path,
                                                    },
                                                );
                                                ctx_clone.request_repaint();
                                            }
                                        }
                                    }
                                }
                            });
                        }
                        WorkerCmd::CopyFileToDownloads {
                            src_path,
                            dest_name,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let download_dir = crate::account_manager::os_downloads_dir();
                                let _ = std::fs::create_dir_all(&download_dir);
                                let dest_path = download_dir.join(dest_name);
                                match std::fs::copy(&src_path, &dest_path) {
                                    Ok(_) => {
                                        let _ = gui_tx_clone.send(GuiEvent::ToastNotice(format!(
                                            "Đã lưu video vào {}",
                                            dest_path.display()
                                        )));
                                    }
                                    Err(_) => {
                                        let _ = gui_tx_clone.send(GuiEvent::ToastNotice(
                                            "Lỗi khi lưu video vào máy".into(),
                                        ));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::PlayVoiceAttachment {
                            url,
                            file_name,
                            msg_id,
                            uin,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                if let Err(e) = super::os_ops::play_voice_attachment_async(
                                    &url, &file_name, &msg_id, &uin,
                                )
                                .await
                                {
                                    let _ = gui_tx_clone.send(GuiEvent::ToastNotice(e));
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::OpenExternalUrl { url } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                if let Err(e) = super::os_ops::open_external_url(&url) {
                                    let _ = gui_tx_clone.send(GuiEvent::ToastNotice(e));
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::OpenLocalMedia { path, toast_on_ok } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                match super::os_ops::open_local_media_file(&path) {
                                    Ok(()) => {
                                        if let Some(t) = toast_on_ok {
                                            let _ = gui_tx_clone.send(GuiEvent::ToastNotice(t));
                                        }
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone.send(GuiEvent::ToastNotice(e));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::RevealInFileManager { path } => {
                            tokio::task::spawn_blocking(move || {
                                super::os_ops::reveal_in_file_manager(&path);
                            });
                        }
                        WorkerCmd::LaunchMultiProfile { profile, proxy } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                match super::os_ops::spawn_multi_profile_window(&profile, &proxy) {
                                    Ok(()) => {
                                        let _ = gui_tx_clone.send(GuiEvent::ToastNotice(format!(
                                            "🚀 Đã mở cửa sổ Zalo mới (Profile: {profile})"
                                        )));
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::ToastNotice(format!("⚠️ {e}")));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::ExportThemeTemplate { path, doc } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let msg = match super::os_ops::write_text_file(
                                    std::path::Path::new(&path),
                                    &doc,
                                ) {
                                    Ok(()) => format!(
                                        "Đã xuất mẫu giao diện ra {} (chỉnh mã màu hex và nhấn Tải lại trong Cài đặt)",
                                        path
                                    ),
                                    Err(e) => format!("Không xuất được {path}: {e}"),
                                };
                                let _ = gui_tx_clone.send(GuiEvent::ToastNotice(msg));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::LoadFonts {
                            font_choice,
                            with_cjk,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let defs = super::theme::build_font_definitions(
                                    &font_choice,
                                    with_cjk,
                                );
                                let _ = gui_tx_clone.send(GuiEvent::FontsPrepared(Box::new(defs)));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::ComputeGroupStats {
                            uin,
                            thread_id,
                            thread_snap,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                let store = crate::store::MessageStore::open(&db).ok();
                                let stats = crate::group_stats::compute_group_stats(
                                    store.as_ref(),
                                    thread_snap.as_ref(),
                                );
                                let _ = gui_tx_clone.send(GuiEvent::GroupStatsReady {
                                    thread_id,
                                    uin,
                                    stats,
                                });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SummarizeGroup {
                            uin,
                            thread_id,
                            threads_snap,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let db = crate::store::db_path_for_account(&uin);
                                let msg = match crate::store::MessageStore::open(&db) {
                                    Ok(store) => {
                                        let gctx = crate::group_llm::build_group_context(
                                            &store,
                                            &threads_snap,
                                            &thread_id,
                                        );
                                        let p = crate::group_llm::StubProvider;
                                        match crate::group_llm::LlmProvider::summarize(&p, &gctx) {
                                            Ok(s) => s,
                                            Err(e) => e.to_string(),
                                        }
                                    }
                                    Err(_) => {
                                        "chưa cấu hình LLM — tính năng tóm tắt nhóm sắp có"
                                            .to_string()
                                    }
                                };
                                let _ = gui_tx_clone
                                    .send(GuiEvent::GroupSummaryReady { message: msg });
                                ctx_clone.request_repaint();
                            });
                        }
                    }
                }
                let _ = persist_tx.send(PersistMsg::Shutdown);
                let _ = shutdown_tx.send(true);
            });
        })
    {
        let _ = gui_tx_spawn_err.send(GuiEvent::StatusUpdate(format!(
            "Không thể khởi tạo luồng nền zalo-worker: {err}"
        )));
    }
}
