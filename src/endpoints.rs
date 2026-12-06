//! Working endpoint table, taken from a live Zalo Web session (2026-10-21).
//!
//! Replaces guesswork with observed values. Every entry below answered `error_code 0`
//! during a real QR-authenticated session.

/// Service map as returned by `zpw_service_map_v3` on `chat.zalo.me`.
///
/// Note the domains are `*.chat.zalo.me`, **not** `*.zaloapp.com` — the PC bundle's
/// default table is stale for the web/QR session flavour.
pub const SERVICE_MAP_V3: &[(&str, &str)] = &[
    ("profile", "https://tt-profile-wpa.chat.zalo.me"),
    ("friend", "https://tt-friend-wpa.chat.zalo.me"),
    ("conversation", "https://tt-convers-wpa.chat.zalo.me"),
    ("chat", "https://tt-chat3-wpa.chat.zalo.me"),
    ("group", "https://tt-group-wpa.chat.zalo.me"),
    ("sticker", "https://tt-sticker-wpa.chat.zalo.me"),
    ("alias", "https://tt-alias-wpa.chat.zalo.me"),
    ("label", "https://label-wpa.chat.zalo.me"),
    ("reaction", "https://reaction.chat.zalo.me"),
    ("emoji_status", "https://emoji-status.chat.zalo.me"),
    ("zcloud", "https://zcld.chat.zalo.me"),
    ("file", "https://tt-files-wpa.chat.zalo.me"),
    ("voice_call", "https://voicecall-wpa.chat.zalo.me"),
];

/// Origin and Referer header values expected by Zalo Web/PC API endpoints.
pub const CHAT_ORIGIN: &str = "https://chat.zalo.me";
pub const CHAT_REFERER: &str = "https://chat.zalo.me/";

/// QR authentication polling host.
pub const QR_ID: &str = "https://qr-id.zaloapp.com";

/// Default HTTP long-polling host for chat messages.
pub const LP_CHAT_DEFAULT: &str = "https://p4-msg-chat.zaloapp.com";

/// Default HTTP long-polling host for control / VoIP events.
pub const LP_CTL_DEFAULT: &str = "https://p4-ctl-chat.zaloapp.com";

/// Group cloud-message primary and fallback hosts.
pub const GROUP_CM_CHAT: &str = "https://tt-group-cm.chat.zalo.me";
pub const GROUP_CM_API: &str = "https://tt-group-cm.api.zaloapp.com";

/// Default service hosts (canonical `.chat.zalo.me` and `.zaloapp.com` fallbacks).
pub const VOICE_CALL_DEFAULT: &str = "https://voicecall-wpa.chat.zalo.me";
pub const STICKER_DEFAULT: &str = "https://tt-sticker-wpa.chat.zalo.me";
pub const STICKER_ZALOAPP: &str = "https://tt-sticker-wpa.zaloapp.com";
pub const STICKER_LEGACY: &str = "https://sticker-wpa.chat.zalo.me";
pub const CHAT_WPA_DEFAULT: &str = "https://tt-chat3-wpa.chat.zalo.me";
pub const CHAT1_WPA_DEFAULT: &str = "https://tt-chat1-wpa.chat.zalo.me";
pub const CHAT2_WPA_DEFAULT: &str = "https://tt-chat2-wpa.chat.zalo.me";
pub const CHAT_API_ZALOAPP: &str = "https://tt-chat3-wpa.api.zaloapp.com";
pub const FILE_WPA_CHAT: &str = "https://tt-files-wpa.chat.zalo.me";
pub const FILE_WPA_ZALOAPP: &str = "https://tt-files-wpa.zaloapp.com";
pub const FRIEND_WPA_CHAT: &str = "https://tt-friend-wpa.chat.zalo.me";
pub const FRIEND_WPA_ZALOAPP: &str = "https://tt-friend-wpa.zaloapp.com";
pub const PROFILE_WPA_CHAT: &str = "https://tt-profile-wpa.chat.zalo.me";
pub const PROFILE_WPA_ZALOAPP: &str = "https://tt-profile-wpa.zaloapp.com";
pub const CONVERS_WPA_CHAT: &str = "https://tt-convers-wpa.chat.zalo.me";
pub const CONVERSATION_ZALOAPP: &str = "https://tt-conversation-wpa.zaloapp.com";
pub const GROUP_WPA_CHAT: &str = "https://tt-group-wpa.chat.zalo.me";
pub const GROUP_WPA_ZALOAPP: &str = "https://tt-group-wpa.zaloapp.com";
pub const GROUP_WPA_API_ZALOAPP: &str = "https://tt-group-wpa.api.zaloapp.com";
pub const REACTION_API_ZALOAPP: &str = "https://reaction.api.zaloapp.com";
pub const ZWID_API: &str = "https://zwid.api.zalo.me";
pub const EMOTICON_CATALOG_FALLBACK_URL: &str =
    "https://zalo-api.zadn.vn/api/emoticon/pcweb/getAllCate";
pub const DEFAULT_STICKER_CDN: &str = "https://stc-chat.zdn.vn";
pub const EMOTICON_API_ZALOAPP: &str = "https://api.zaloapp.com";
pub const WS1_MSG_CHAT: &str = "wss://ws1-msg.chat.zalo.me";

/// Default `wss://ws{1..8}-msg.chat.zalo.me` socket cluster endpoints.
pub const DEFAULT_WS_HOSTS: &[&str] = &[
    "wss://ws1-msg.chat.zalo.me",
    "wss://ws2-msg.chat.zalo.me",
    "wss://ws3-msg.chat.zalo.me",
    "wss://ws4-msg.chat.zalo.me",
    "wss://ws5-msg.chat.zalo.me",
    "wss://ws6-msg.chat.zalo.me",
    "wss://ws7-msg.chat.zalo.me",
    "wss://ws8-msg.chat.zalo.me",
];

/// Domain-scoped `zpw_sek` cookie seed pairs `(origin_url, cookie_domain)`.
pub const SEK_COOKIE_DOMAIN_SEEDS: &[(&str, &str)] = &[
    (AUTH, "zaloapp.com"),
    (QR_ID, "zaloapp.com"),
    (CHAT_ORIGIN, "chat.zalo.me"),
    (CHAT_ORIGIN, "zalo.me"),
];

/// Hosts probed when recovering `zpw_sek` from an existing cookie jar.
pub const SEK_PROBE_HOSTS: &[&str] = &[
    QR_ID,
    AUTH,
    CHAT_ORIGIN,
    WPA_CHAT,
    PROFILE_WPA_CHAT,
    PROFILE_WPA_ZALOAPP,
    FRIEND_WPA_CHAT,
    FRIEND_WPA_ZALOAPP,
];

/// Static host list seeded with `zpw_sek` for cross-subdomain requests.
pub const SEK_SEED_HOSTS: &[&str] = &[
    CHAT_ORIGIN,
    AUTH,
    QR_ID,
    WPA_CHAT,
    PROFILE_WPA_CHAT,
    PROFILE_WPA_ZALOAPP,
    FRIEND_WPA_CHAT,
    FRIEND_WPA_ZALOAPP,
    CONVERS_WPA_CHAT,
    CONVERSATION_ZALOAPP,
    GROUP_WPA_CHAT,
    GROUP_WPA_API_ZALOAPP,
    CHAT1_WPA_DEFAULT,
    CHAT2_WPA_DEFAULT,
    CHAT_WPA_DEFAULT,
    CHAT_API_ZALOAPP,
    FILE_WPA_CHAT,
    FILE_WPA_ZALOAPP,
    STICKER_DEFAULT,
    STICKER_ZALOAPP,
    STICKER_LEGACY,
];

/// Return `primary` trimmed of trailing `/` if non-empty, otherwise `fallback`.
pub fn host_or<'a>(primary: &'a str, fallback: &'static str) -> &'a str {
    let trimmed = primary.trim_end_matches('/');
    if trimmed.is_empty() {
        fallback
    } else {
        trimmed
    }
}

/// Build the static thumbnail URL for a built-in or emoticon sticker.
pub fn sticker_thumb_url(cate_id: u64, sticker_id: u64) -> String {
    if cate_id == 0 && (1..=30).contains(&sticker_id) {
        format!("{DEFAULT_STICKER_CDN}/images/stickers/default/thumb/{sticker_id}.png")
    } else {
        format!("{EMOTICON_API_ZALOAPP}/api/emoticon/sticker/webpc?eid={sticker_id}&size=130")
    }
}

/// `zpw_ctrs_new[0]` — conversation control plane.
pub const CONVERS_CTL: &str = "https://p5-ctl-chat.zaloapp.com";

/// `zpw_chts_new[0]` — message plane.
pub const MSG_CHAT: &str = "https://p5-msg-chat.zaloapp.com";

/// Auth host for `reqqr` / password login.
pub const AUTH: &str = "https://wpa.zaloapp.com";

/// Base host that serves `getServerInfo` for an authenticated web session.
pub const WPA_CHAT: &str = "https://wpa.chat.zalo.me";

/// Group board (pinned messages / notes / reminders). Zalo PC resolves this through
/// `apiGroupBoard = https://groupboard-wpa.api.${domain}`; web sessions answer on the
/// `chat.zalo.me` flavour, which is what the live capture came from (`friendboard-wpa.chat.zalo.me`).
pub const GROUP_BOARD: &str = "https://groupboard-wpa.chat.zalo.me";

/// Friend board (pinned messages in a 1-1 chat). Confirmed by a live Zalo Web capture:
/// `GET https://friendboard-wpa.chat.zalo.me/api/friendboard/create?...&params=<AES>`.
pub const FRIEND_BOARD: &str = "https://friendboard-wpa.chat.zalo.me";

/// Legacy board host (`apiBoardDomain`); kept as a fallback for `/api/board/pin`.
pub const BOARD: &str = "https://board-wpa.chat.zalo.me";

/// Look up a service domain by key.
pub fn service(key: &str) -> Option<&'static str> {
    SERVICE_MAP_V3
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
}

/// Return true if `host` belongs to an official Zalo domain suffix.
pub fn is_zalo_domain(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    matches!(
        h.as_str(),
        "zalo.me" | "zaloapp.com" | "zdn.vn" | "zadn.vn" | "zalo.vn" | "zalo.ai"
    ) || h.ends_with(".zalo.me")
        || h.ends_with(".zaloapp.com")
        || h.ends_with(".zdn.vn")
        || h.ends_with(".zadn.vn")
        || h.ends_with(".zalo.vn")
        || h.ends_with(".zalo.ai")
}

/// Return true only for `https://` URLs targeting an official Zalo domain.
pub fn is_trusted_zalo_https_url(raw: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(raw.trim()) else {
        return false;
    };
    u.scheme() == "https" && u.host_str().is_some_and(is_zalo_domain)
}

/// Return true only for `wss://` URLs targeting an official Zalo domain.
pub fn is_trusted_zalo_wss_url(raw: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(raw.trim()) else {
        return false;
    };
    u.scheme() == "wss" && u.host_str().is_some_and(is_zalo_domain)
}

/// Return true if `ip` is globally routable (rejects loopback, private, link-local, ULA, multicast, unspecified).
pub fn is_ip_publicly_routable(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            !v4.is_private()
                && !v4.is_loopback()
                && !v4.is_link_local()
                && !v4.is_broadcast()
                && !v4.is_documentation()
                && !v4.is_unspecified()
                && !v4.is_multicast()
        }
        std::net::IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_ip_publicly_routable(std::net::IpAddr::V4(mapped));
            }
            let segs = v6.segments();
            let is_ula = (segs[0] & 0xfe00) == 0xfc00;
            let is_link_local = (segs[0] & 0xffc0) == 0xfe80;
            !v6.is_loopback()
                && !v6.is_unspecified()
                && !v6.is_multicast()
                && !is_ula
                && !is_link_local
        }
    }
}

/// Validate a remote HTTP/HTTPS URL against SSRF targets (loopback, private IPs, internal hostnames).
pub fn validate_public_http_url(raw: &str) -> anyhow::Result<reqwest::Url> {
    let parsed =
        reqwest::Url::parse(raw.trim()).map_err(|_| anyhow::anyhow!("URL không hợp lệ"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        anyhow::bail!("chỉ cho phép http/https");
    }
    let host = parsed
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| anyhow::anyhow!("URL thiếu tên miền"))?;
    let lower = host.trim_end_matches('.').to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
    {
        anyhow::bail!("từ chối truy cập địa chỉ nội bộ");
    }
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<std::net::IpAddr>() {
        if !is_ip_publicly_routable(ip) {
            anyhow::bail!("từ chối truy cập IP nội bộ/loopback");
        }
    }
    Ok(parsed)
}

/// Validate and normalize an untrusted external URL, permitting only `http://` and `https://`.
pub fn validate_external_http_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Liên kết trống".into());
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("Liên kết không hợp lệ".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    let has_drive_prefix = trimmed.len() >= 3
        && trimmed.as_bytes()[0].is_ascii_alphabetic()
        && trimmed.as_bytes()[1] == b':'
        && (trimmed.as_bytes()[2] == b'\\' || trimmed.as_bytes()[2] == b'/');
    if lower.starts_with("file:")
        || has_drive_prefix
        || trimmed.starts_with(r"\\")
        || trimmed.starts_with('/')
        || trimmed.contains('\\')
    {
        return Err("Không cho phép mở đường dẫn cục bộ từ liên kết".into());
    }

    let candidate = if lower.starts_with("https://") || lower.starts_with("http://") {
        trimmed.to_string()
    } else if !trimmed.contains(':') && !trimmed.contains("://") && trimmed.contains('.') {
        format!("https://{trimmed}")
    } else {
        return Err(format!("Không mở được liên kết không hợp lệ: {trimmed}"));
    };

    let parsed = reqwest::Url::parse(&candidate)
        .map_err(|_| format!("Không mở được liên kết: {trimmed}"))?;
    match parsed.scheme() {
        "http" | "https" if parsed.host_str().is_some_and(|h| !h.is_empty()) => {
            Ok(parsed.to_string())
        }
        _ => Err("Chỉ cho phép mở liên kết http/https".into()),
    }
}

/// Shared cookie-free `reqwest::Client` for public metadata, LLM, and media downloads.
pub fn shared_http_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::LazyLock<reqwest::Client> = std::sync::LazyLock::new(|| {
        reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    });
    &CLIENT
}

/// Stream an HTTP response body into memory while enforcing a hard `max_bytes` limit.
pub async fn read_response_bytes_capped(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> anyhow::Result<Vec<u8>> {
    if !resp.status().is_success() {
        anyhow::bail!("HTTP {}", resp.status());
    }
    if resp.content_length().is_some_and(|n| n > max_bytes as u64) {
        anyhow::bail!("dữ liệu vượt quá giới hạn {} bytes", max_bytes);
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        if out.len() + chunk.len() > max_bytes {
            anyhow::bail!("dữ liệu vượt quá giới hạn {} bytes", max_bytes);
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}
