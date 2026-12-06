use flate2::write::{DeflateEncoder, GzEncoder, ZlibEncoder};
use flate2::Compression;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use zalo_rust::endpoints;
use zalo_rust::session::{Session, SessionError};

#[test]
fn endpoints_service_map_and_sticker_urls_are_valid_https() {
    assert!(!endpoints::SERVICE_MAP_V3.is_empty());
    for (name, url) in endpoints::SERVICE_MAP_V3 {
        assert_eq!(
            endpoints::service(name),
            Some(*url),
            "service lookup mismatch for {name}"
        );
        assert!(
            endpoints::is_trusted_zalo_https_url(url),
            "SERVICE_MAP_V3 entry {name} -> {url} must be trusted https"
        );
    }
    assert_eq!(endpoints::service("nonexistent_key"), None);

    assert_eq!(
        endpoints::host_or(
            "https://tt-chat3-wpa.chat.zalo.me/",
            endpoints::CHAT_API_ZALOAPP
        ),
        "https://tt-chat3-wpa.chat.zalo.me"
    );
    assert_eq!(
        endpoints::host_or("", endpoints::CHAT_API_ZALOAPP),
        endpoints::CHAT_API_ZALOAPP
    );

    let builtin_sticker = endpoints::sticker_thumb_url(0, 7);
    assert!(builtin_sticker.starts_with(endpoints::DEFAULT_STICKER_CDN));
    let pack_sticker = endpoints::sticker_thumb_url(10130, 18009);
    assert!(pack_sticker.starts_with(endpoints::EMOTICON_API_ZALOAPP));
}

#[test]
fn socket_inflate_payload_supports_all_codecs_and_rejects_bomb() {
    let sample = br#"{"error_code":0,"data":{"ok":true}}"#;

    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(sample).unwrap();
    let gz_bytes = gz.finish().unwrap();
    assert_eq!(
        zalo_rust::socket::inflate_payload(&gz_bytes).unwrap(),
        sample
    );

    let mut zl = ZlibEncoder::new(Vec::new(), Compression::default());
    zl.write_all(sample).unwrap();
    let zl_bytes = zl.finish().unwrap();
    assert_eq!(
        zalo_rust::socket::inflate_payload(&zl_bytes).unwrap(),
        sample
    );

    let mut df = DeflateEncoder::new(Vec::new(), Compression::default());
    df.write_all(sample).unwrap();
    let df_bytes = df.finish().unwrap();
    assert_eq!(
        zalo_rust::socket::inflate_payload(&df_bytes).unwrap(),
        sample
    );

    let mut bomb = GzEncoder::new(Vec::new(), Compression::fast());
    let chunk = vec![0u8; 64 * 1024];
    for _ in 0..260 {
        bomb.write_all(&chunk).unwrap();
    }
    let bomb_bytes = bomb.finish().unwrap();
    let err = zalo_rust::socket::inflate_payload(&bomb_bytes)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("16777216") || err.contains("cap"),
        "expected size cap error, got: {err}"
    );
}

async fn spawn_http_sequence(responses: Vec<&'static str>) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_clone = Arc::clone(&hits);
    let total = responses.len();
    tokio::spawn(async move {
        for raw_resp in responses.into_iter().take(total) {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            hits_clone.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf).await;
            let _ = stream.write_all(raw_resp.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });
    (format!("http://127.0.0.1:{}", addr.port()), hits)
}

#[tokio::test]
async fn read_response_bytes_capped_enforces_limit_on_chunked_and_content_length() {
    let (base, _) = spawn_http_sequence(vec![
        "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
        "HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n0123456789",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n10\r\n0123456789abcdef\r\n0\r\n\r\n",
    ])
    .await;

    let client = endpoints::shared_http_client();
    let ok_resp = client.get(&base).send().await.unwrap();
    let ok_bytes = endpoints::read_response_bytes_capped(ok_resp, 16)
        .await
        .unwrap();
    assert_eq!(ok_bytes, b"hello");

    let cl_resp = client.get(&base).send().await.unwrap();
    assert!(endpoints::read_response_bytes_capped(cl_resp, 16)
        .await
        .is_err());

    let chunk_resp = client.get(&base).send().await.unwrap();
    assert!(endpoints::read_response_bytes_capped(chunk_resp, 10)
        .await
        .is_err());
}

#[tokio::test]
async fn session_send_retries_429_and_never_retries_session_error_or_post_500() {
    let (base_429, hits_429) = spawn_http_sequence(vec![
        "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 27\r\nConnection: close\r\n\r\n{\"error_code\":0,\"data\":123}",
    ])
    .await;

    let sess = Session::new(false, false, false).unwrap();
    let v = sess.get(&format!("{base_429}/api/test")).await.unwrap();
    assert_eq!(v["data"], 123);
    assert_eq!(hits_429.load(Ordering::SeqCst), 2);

    let (base_err, hits_err) = spawn_http_sequence(vec![
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 42\r\nConnection: close\r\n\r\n{\"error_code\":-1,\"error_message\":\"denied\"}",
    ])
    .await;
    let err = sess.get(&format!("{base_err}/api/test")).await.unwrap_err();
    let se = err.downcast_ref::<SessionError>().expect("SessionError");
    assert_eq!(se.code, -1);
    assert_eq!(hits_err.load(Ordering::SeqCst), 1);

    let (base_post, hits_post) = spawn_http_sequence(vec![
        "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 4\r\nConnection: close\r\n\r\nfail",
    ])
    .await;
    assert!(sess
        .post_form(&format!("{base_post}/api/post"), "k=v".into())
        .await
        .is_err());
    assert_eq!(hits_post.load(Ordering::SeqCst), 1);
}
