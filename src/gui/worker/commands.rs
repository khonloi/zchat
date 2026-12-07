use super::*;

pub enum WorkerCmd {
    /// Read OS authorization without prompting.
    ReadNotificationAuthorization {
        request_id: u64,
    },
    /// Request OS authorization following an explicit Settings click.
    RequestNotificationAuthorization {
        request_id: u64,
    },
    RequestQr,
    LoginPassword {
        phone: String,
        pass: String,
    },
    RefreshThreads,
    RefreshThreadsManual,
    PollMessages {
        known_threads: Vec<(String, String, bool)>,
    },
    LoadGroupHistory {
        group_id: String,
        is_group: bool,
        /// Messages the GUI already holds. SQLite is read `have + 300` deep, so each
        /// "Tải thêm" reaches further back instead of re-reading the same newest 500.
        have: usize,
        /// `true` when triggered by an explicit user click ("Tải thêm" / "Đồng bộ"),
        /// `false` for background auto-hydration on thread open.
        user_initiated: bool,
    },
    /// Page group / Cloud history back from the server into SQLite: (id, name, is_group).
    SyncHistory {
        threads: Vec<(String, String, bool)>,
    },
    SendMessage {
        to_id: String,
        text: String,
        is_group: bool,
    },
    SendQuote {
        to_id: String,
        text: String,
        quoted: ChatMessage,
        is_group: bool,
    },
    Forward {
        target_id: String,
        target_is_group: bool,
        msg: ChatMessage,
        target_name: String,
    },
    React {
        to_id: String,
        is_group: bool,
        msg: ChatMessage,
        reaction: String,
    },
    DeleteForMe {
        to_id: String,
        is_group: bool,
        msg: ChatMessage,
    },
    RecallMessage {
        to_id: String,
        is_group: bool,
        msg: ChatMessage,
    },
    /// Sửa tin (WaveA3): recall tin cũ rồi gửi tin mới; worker báo
    /// `GuiEvent::MessageEdited` để GUI gắn cờ + lưu bản cũ.
    EditMessageCommit {
        to_id: String,
        is_group: bool,
        old_msg: ChatMessage,
        new_text: String,
    },
    SendSticker {
        to_id: String,
        sticker_id: u64,
        cate_id: u64,
        sticker_type: u32,
        is_group: bool,
    },
    /// Open a native picker and queue the chosen files in the composer.
    PickAttachments {
        mode: super::attachments::PickMode,
    },
    /// Decode previews for already-known paths (clipboard file list, drag-and-drop).
    PrepareAttachments {
        paths: Vec<std::path::PathBuf>,
    },
    /// Upload and send queued files one after another. Still photos are moved together to
    /// the first photo's position (see `attachments::album_send_order`) so they form one
    /// album; everything else keeps its order. `caption` goes on the first photo, or, when
    /// the queue has no photo, is sent as a text message after the files.
    SendAttachments {
        to_id: String,
        is_group: bool,
        paths: Vec<std::path::PathBuf>,
        caption: String,
        original_hd: bool,
    },
    TriggerScreenshot,
    SendVoice {
        to_id: String,
        is_group: bool,
        voice_path: std::path::PathBuf,
        voice_dir: Option<std::path::PathBuf>,
        mime: String,
        duration_secs: u64,
    },
    SendTyping {
        thread_id: String,
        is_group: bool,
    },
    FetchStickerImage {
        key: String,
        url: String,
    },
    FetchZInstantCard {
        msg_id: String,
        url: String,
        base_card: crate::chat::OaRichCard,
    },
    FetchStickerStore,
    FetchStickerPack {
        cate_id: u64,
        name: String,
    },
    SearchStickers {
        keyword: String,
    },
    SuggestComposerStickers {
        keyword: String,
    },
    ParseLinkPreview {
        url: String,
    },
    TranslateMessage {
        thread_id: String,
        msg_id: String,
        text: String,
        target_lang: String,
        /// Nguồn do user chọn ("auto" = heuristic), đi kèm để worker báo đúng.
        source_lang: String,
        /// Generation do GUI cấp, tăng mỗi lần bấm Dịch trên cùng tin.
        generation: u64,
    },
    LookupPhone {
        phone: String,
    },
    StartCall {
        partner_id: String,
        partner_name: String,
        partner_avatar: Option<String>,
        is_video: bool,
        is_group: bool,
    },
    AnswerCall {
        accept: bool,
        cam_start_off: bool,
    },
    SetCallMediaState {
        is_on_mic: bool,
        is_on_cam: bool,
    },
    InviteGroupCallMembers {
        user_ids: Vec<String>,
    },
    EndCall,
    AddFriend {
        user_id: String,
        user_name: String,
    },
    CheckFriendStatus {
        user_id: String,
    },
    AcceptFriend {
        user_id: String,
        user_name: String,
    },
    RejectFriend {
        user_id: String,
        user_name: String,
    },
    UndoFriend {
        user_id: String,
        user_name: String,
    },
    PersistThreads {
        uin: String,
        threads: Vec<Thread>,
    },
    /// Persist only dirty threads incrementally (avoids cloning all conversations per event).
    PersistDirtyThreads {
        uin: String,
        threads: Vec<Thread>,
    },
    /// Force-flush any buffered JSON thread cache snapshot before account switch or quit.
    FlushPersistedThreads {
        uin: String,
    },
    CheckForUpdates {
        silent: bool,
    },
    DownloadAndApplyUpdate {
        download_url: String,
        asset_name: String,
        target_version: String,
        expected_sha256: Option<String>,
    },
    Logout,
    /// Clear active credentials, `app_lock.json`, and all multi-account session snapshots,
    /// then sign out without preserving credentials (`Forgot passcode` flow).
    ForgetLockAndSignOutAll,
    /// Delete local message data (`zalo_history.db` + `threads_cache.json`) without
    /// touching credentials. Separate from [`WorkerCmd::Logout`] by design (#21).
    WipeLocalData,
    PinThread {
        thread_id: String,
        is_group: bool,
        pin: bool,
    },
    /// Reload pinned board items for one conversation (server is the source of truth).
    RefreshBoardPins {
        thread_id: String,
        is_group: bool,
    },
    /// Fetch one group poll (`/api/poll/detail`); answered by `GuiEvent::PollDetailLoaded`.
    FetchPoll {
        poll_id: String,
    },
    /// Submit the full new selection for a poll, then re-read it. Answered by
    /// `GuiEvent::PollVoted`, followed by `GuiEvent::PollDetailLoaded` when the vote succeeded.
    VotePoll {
        poll_id: String,
        option_ids: Vec<i64>,
    },
    /// Pin/unpin a single chat message through the group-board API (#119 follow-up).
    PinMessage {
        thread_id: String,
        is_group: bool,
        msg: crate::chat::ChatMessage,
        pin: bool,
        /// Board topic id, required to unpin a previously pinned message.
        topic_id: String,
    },
    MarkThreadUnread {
        thread_id: String,
        is_group: bool,
        unread: bool,
    },
    MuteThread {
        thread_id: String,
        is_group: bool,
        duration_sec: i64,
        mute: bool,
    },
    HideThread {
        thread_id: String,
        is_group: bool,
        hide: bool,
    },
    /// Bật/tắt tin nhắn tự xoá local-only (`duration_sec <= 0` = tắt).
    SetThreadVanish {
        thread_id: String,
        duration_sec: i64,
    },
    DeleteThread {
        thread_id: String,
        is_group: bool,
        last_cli_msg_id: String,
    },
    /// Rời nhóm Zalo (endpoint `/api/group/leave`, cmd 11189)
    LeaveGroup {
        group_id: String,
        silent: bool,
    },
    FetchSocialProfile {
        target_uid: String,
    },
    FetchGroupMembers {
        group_id: String,
    },
    FetchMySocialAvatars {
        page: u32,
        count: u32,
    },
    FetchTimelineFeed {
        friend_uids: Vec<String>,
        shared_media_by_uid: std::collections::HashMap<String, Vec<crate::feed::FeedMedia>>,
    },
    SyncPhoneMessages {
        threads: Vec<Thread>,
        send_phone_prompt: bool,
    },
    SetProxy {
        proxy_url: String,
    },
    DownloadFile {
        url: String,
        file_name: String,
        download_dir: String,
    },
    /// Save a photo or video into the OS user's Downloads folder
    /// ([`crate::account_manager::os_downloads_dir`]); answered with `GuiEvent::MediaSaved`.
    SaveMedia {
        url: String,
        /// Display name or title; used as the file name when it looks like one.
        file_name: String,
    },
    /// Tải bytes tài liệu (giới hạn 10MB) + trích text xem trước trong app.
    FetchDocPreview {
        msg_id: String,
        url: String,
        file_name: String,
    },
    FetchVideoThumbnail {
        key: String,
        url: String,
    },
    SendSeen {
        thread_id: String,
        is_group: bool,
        last_msg_id: String,
    },
    SwitchAccount {
        target_uin: String,
    },
    /// Reload cached workspace snapshots (schedules, saved items, drafts, reminders, privacy, script triggers) off UI thread.
    RefreshWorkspaceSnapshots {
        uin: String,
    },
    /// Run operator/keyword history search in SQLite off UI thread.
    SearchHistory {
        uin: String,
        query_raw: String,
        cache_key: String,
    },
    /// Persist read-point in SQLite off UI thread.
    MarkThreadRead {
        uin: String,
        thread_id: String,
        last_msg_id: String,
    },
    /// Persist or clear a thread draft in SQLite off UI thread.
    SaveDraft {
        uin: String,
        thread_id: String,
        text: String,
        reply_ref: String,
        now_sec: i64,
    },
    /// Load group note and watch keywords off UI thread.
    LoadGroupNote {
        uin: String,
        thread_id: String,
    },
    /// Save debounced group note off UI thread.
    SetGroupNote {
        uin: String,
        thread_id: String,
        note: String,
        now_sec: i64,
        now_ms: i64,
    },
    /// Add or remove a group watch keyword off UI thread.
    ModifyGroupWatch {
        uin: String,
        thread_id: String,
        keyword: String,
        add: bool,
    },
    /// Persist per-thread LLM privacy flag off UI thread.
    SetThreadPrivacy {
        uin: String,
        thread_id: String,
        allowed: bool,
    },
    /// Load per-thread LLM privacy flag if not yet cached in UI.
    LoadThreadPrivacy {
        uin: String,
        thread_id: String,
    },
    /// Save/unsave/update note+due on a saved message off UI thread.
    SetSavedItem {
        uin: String,
        thread_id: String,
        msg_id: String,
        starred: bool,
        note_and_due: Option<(String, i64)>,
        now_sec: i64,
    },
    /// Load message edit history off UI thread.
    LoadMessageEdits {
        uin: String,
        msg_id: String,
        current_text: String,
    },
    /// Add or delete a message reminder off UI thread.
    AddReminder {
        uin: String,
        thread_id: String,
        msg_id: String,
        due_at: i64,
        preview: String,
        now_sec: i64,
    },
    DeleteReminder {
        uin: String,
        id: i64,
    },
    /// Delete all local SQLite rows for a thread atomically off UI thread.
    DeleteLocalThread {
        uin: String,
        thread_id: String,
    },
    /// Load persisted vanish config for a newly opened thread.
    LoadThreadVanish {
        uin: String,
        thread_id: String,
    },
    /// Evaluate `on_message` / `on_keyword` scripts for incoming messages off UI thread.
    RunMessageScripts {
        uin: String,
        items: Vec<(String, Vec<ChatMessage>)>,
        snapshot: Vec<Thread>,
    },
    /// Per-thread script CRUD and sandbox execution off UI thread.
    ThreadScriptOp {
        uin: String,
        op: ThreadScriptAction,
    },
    /// Scheduled messages CRUD off UI thread.
    SchedulerOp {
        uin: String,
        op: SchedulerAction,
    },
    /// PBKDF2 unlock / passcode / hidden-PIN operations off UI thread.
    AppLockOp {
        op: AppLockWorkerOp,
    },
    /// Read clipboard file list or image bitmap and decode off UI thread.
    PasteClipboard,
    /// Open native folder picker for download dir, storage relocation, or folder history import.
    PickSettingsFolder {
        uin: String,
        kind: SettingsFolderKind,
        title: String,
    },
    /// Open native single-file picker and run history import off UI thread.
    PickAndImportHistory {
        uin: String,
    },
    /// Clear disk caches off UI thread.
    ClearAllCaches,
    /// Stream remote video into cached videos dir and notify UI when ready.
    DownloadVideoToCache {
        uin: String,
        url: String,
    },
    /// Copy cached media file to OS Downloads dir off UI thread.
    CopyFileToDownloads {
        src_path: std::path::PathBuf,
        dest_name: String,
    },
    /// Download and launch a voice attachment off UI thread.
    PlayVoiceAttachment {
        url: String,
        file_name: String,
        msg_id: String,
        uin: String,
    },
    /// Open an external HTTP/HTTPS URL or cached local media file off UI thread.
    OpenExternalUrl {
        url: String,
    },
    OpenLocalMedia {
        path: std::path::PathBuf,
        toast_on_ok: Option<String>,
    },
    /// Reveal a file path in the OS file manager off UI thread.
    RevealInFileManager {
        path: String,
    },
    /// Spawn another ctdozlite GUI profile instance off UI thread.
    LaunchMultiProfile {
        profile: String,
        proxy: String,
    },
    /// Export theme palette template JSON off UI thread.
    ExportThemeTemplate {
        path: String,
        doc: String,
    },
    /// Load CJK or user-selected font bytes off UI thread and return built `FontDefinitions`.
    LoadFonts {
        font_choice: String,
        with_cjk: bool,
    },
    /// Compute group message statistics off UI thread.
    ComputeGroupStats {
        uin: String,
        thread_id: String,
        thread_snap: Option<Thread>,
    },
    /// Build group LLM context and summary off UI thread.
    SummarizeGroup {
        uin: String,
        thread_id: String,
        threads_snap: Vec<Thread>,
    },
}

#[derive(Debug, Clone)]
pub enum SettingsFolderKind {
    DownloadDir,
    StorageRoot,
    MigrateDir,
}

#[derive(Debug, Clone)]
pub enum SchedulerAction {
    Refresh,
    Schedule {
        thread_id: String,
        thread_name: String,
        is_group: bool,
        text: String,
        target_ts: i64,
        now_ts: i64,
    },
    Update {
        id: i64,
        text: String,
        target_ts: i64,
    },
    Cancel {
        id: i64,
    },
}

#[derive(Debug, Clone)]
pub enum ThreadScriptAction {
    Load {
        thread_id: String,
    },
    CreateTemplate {
        thread_id: String,
        name: String,
        code: String,
        trig_main: String,
        trig_arg: String,
        label: String,
    },
    Save {
        thread_id: String,
        edit_id: Option<i64>,
        name: String,
        code: String,
        trigger: String,
        trigger_arg: String,
    },
    SetEnabled {
        thread_id: String,
        id: i64,
        enabled: bool,
    },
    Delete {
        thread_id: String,
        id: i64,
        close_editor: bool,
    },
    ClearLogs {
        thread_id: String,
    },
    RunTest {
        thread_id: String,
        script: crate::thread_script::ThreadScript,
        snapshot: Vec<Thread>,
    },
}

#[derive(Debug, Clone)]
pub enum HiddenPinWorkerResult {
    Setup(Result<(String, String), String>),
    Change(Result<(String, String), String>),
    Disable(Result<(), String>),
    UnlockThread {
        ok: bool,
        idx: usize,
        thread_id: String,
        is_group: bool,
        unhide_only: bool,
    },
    SearchMatch {
        query: String,
        matched: bool,
    },
}

pub enum AppLockWorkerOp {
    Unlock {
        cfg: crate::app_lock::AppLockConfig,
        candidate: String,
        now_secs: i64,
    },
    Enable {
        mode: crate::app_lock::PasscodeMode,
        passcode: String,
        lock_on_sleep: bool,
        idle_timeout_secs: u64,
        hide_notifications: bool,
        is_onboarding: bool,
    },
    Change {
        cfg: crate::app_lock::AppLockConfig,
        current: String,
        mode: crate::app_lock::PasscodeMode,
        new_code: String,
        now_secs: i64,
    },
    Disable {
        cfg: crate::app_lock::AppLockConfig,
        current: String,
        now_secs: i64,
    },
    Persist {
        cfg: crate::app_lock::AppLockConfig,
    },
    HiddenPinSetup {
        new_pin: String,
    },
    HiddenPinChange {
        current_pin: String,
        salt: String,
        hash: String,
        new_pin: String,
    },
    HiddenPinDisable {
        current_pin: String,
        salt: String,
        hash: String,
    },
    HiddenPinUnlockThread {
        current_pin: String,
        salt: String,
        hash: String,
        idx: usize,
        thread_id: String,
        is_group: bool,
        unhide_only: bool,
    },
    HiddenPinCheckSearch {
        query: String,
        salt: String,
        hash: String,
    },
}

pub(in crate::gui) static WORKER_TX: std::sync::OnceLock<
    tokio::sync::mpsc::UnboundedSender<WorkerCmd>,
> = std::sync::OnceLock::new();

pub(super) static QR_LOGIN_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Cached idle auto-lock timeout in seconds (`0` suppresses non-wake watchdog repaints).
pub(super) static IDLE_LOCK_TIMEOUT_SECS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// Update the worker watchdog's cached idle auto-lock timeout (`0` disables idle ticks).
pub(in crate::gui) fn set_idle_lock_timeout_secs(secs: u64) {
    IDLE_LOCK_TIMEOUT_SECS.store(secs, std::sync::atomic::Ordering::Relaxed);
}

pub enum SettingsRequest {
    Save(String),
    Flush,
}

static SETTINGS_TX: std::sync::OnceLock<std::sync::mpsc::Sender<SettingsRequest>> =
    std::sync::OnceLock::new();

pub fn save_app_settings_with(
    slot: &std::sync::OnceLock<std::sync::mpsc::Sender<SettingsRequest>>,
    json: String,
    fallback_path: &std::path::Path,
) {
    let mut unsent_json = Some(json);
    if let Some(tx) = slot.get() {
        if let Some(payload) = unsent_json.take() {
            match tx.send(SettingsRequest::Save(payload)) {
                Ok(()) => return,
                Err(std::sync::mpsc::SendError(SettingsRequest::Save(returned))) => {
                    unsent_json = Some(returned);
                }
                Err(_) => {}
            }
        }
    }
    if let Some(payload) = unsent_json {
        if let Err(err) = crate::data_dir::write_private_atomic(fallback_path, payload.as_bytes()) {
            crate::logger::log_error("gui::save_app_settings", &err.to_string());
        }
    }
}

/// Queue a complete settings snapshot for ordered off-UI persistence.
pub(in crate::gui) fn save_app_settings(json: String) {
    save_app_settings_with(
        &SETTINGS_TX,
        json,
        std::path::Path::new("app_settings.json"),
    );
}

pub fn flush_app_settings_with(
    slot: &std::sync::OnceLock<std::sync::mpsc::Sender<SettingsRequest>>,
) -> bool {
    slot.get()
        .is_some_and(|tx| tx.send(SettingsRequest::Flush).is_ok())
}

/// Request an acknowledgment after the settings writer drains its queued saves.
pub(in crate::gui) fn flush_app_settings() -> bool {
    flush_app_settings_with(&SETTINGS_TX)
}

pub fn write_app_settings(
    requests: std::sync::mpsc::Receiver<SettingsRequest>,
    gui_tx: GuiTx,
    path: &std::path::Path,
) {
    for request in requests {
        match request {
            SettingsRequest::Save(json) => {
                if crate::data_dir::write_private_atomic(path, json.as_bytes()).is_err() {
                    crate::logger::log_error(
                        "gui::save_app_settings",
                        "Could not persist settings",
                    );
                    let _ = gui_tx.send(GuiEvent::SettingsSaveFailed);
                }
            }
            SettingsRequest::Flush => {
                let _ = gui_tx.send(GuiEvent::SettingsFlushed);
                break;
            }
        }
    }
}

pub fn start_settings_writer_with(
    slot: &std::sync::OnceLock<std::sync::mpsc::Sender<SettingsRequest>>,
    gui_tx: &GuiTx,
    path: std::path::PathBuf,
) {
    if slot.get().is_some() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let writer_tx = gui_tx.clone();
    match std::thread::Builder::new()
        .name("zalo-settings".into())
        .spawn(move || write_app_settings(rx, writer_tx, &path))
    {
        Ok(_) => {
            let _ = slot.set(tx);
        }
        Err(err) => {
            crate::logger::log_error("gui::start_settings_writer", &err.to_string());
            let _ = gui_tx.send(GuiEvent::SettingsSaveFailed);
        }
    }
}

/// Start the settings writer once at GUI startup; subsequent calls are no-ops.
pub(in crate::gui) fn start_settings_writer(gui_tx: &GuiTx) {
    start_settings_writer_with(
        &SETTINGS_TX,
        gui_tx,
        std::path::PathBuf::from("app_settings.json"),
    );
}
