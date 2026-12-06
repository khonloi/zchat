//! Known-answer tests (KAT) and round-trip checks for `crypto` and `param_cipher`.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Map};
use zalo_rust::crypto::{decode_aes, encode_aes, md5_hex, parse_secret_key, sign_key};
use zalo_rust::param_cipher::{random_base62, random_hex, ParamCipher, PARAM_CIPHER_KEY};

#[test]
fn md5_hex_matches_rfc1321_kat_vectors() {
    assert_eq!(md5_hex(""), "d41d8cd98f00b204e9800998ecf8427e");
    assert_eq!(md5_hex("a"), "0cc175b9c0f1b6a831c399e269772661");
    assert_eq!(md5_hex("abc"), "900150983cd24fb0d6963f7d28e17f72");
    assert_eq!(
        md5_hex("message digest"),
        "f96b697d7cb7938d525a2f31aaf161d0"
    );
}

#[test]
fn sign_key_orders_keys_lexicographically_and_ignores_extra_fields() {
    let mut m1 = Map::new();
    m1.insert("zcid".into(), json!("ZCID"));
    m1.insert("enc_ver".into(), json!("v2"));
    m1.insert("params".into(), json!("CIPHER"));
    m1.insert("type".into(), json!("30"));

    let mut m2 = Map::new();
    m2.insert("type".into(), json!("30"));
    m2.insert("params".into(), json!("CIPHER"));
    m2.insert("zcid".into(), json!("ZCID"));
    m2.insert("enc_ver".into(), json!("v2"));

    let sig1 = sign_key("getlogininfo", &m1);
    let sig2 = sign_key("getlogininfo", &m2);
    assert_eq!(sig1, sig2);
    // Expected concat: "zsecuregetlogininfo" + enc_ver("v2") + params("CIPHER") + type("30") + zcid("ZCID")
    assert_eq!(sig1, md5_hex("zsecuregetlogininfov2CIPHER30ZCID"));
}

#[test]
fn aes_cbc_zero_iv_pkcs7_roundtrip_128_and_256_bit() {
    let key16 = b"0123456789abcdef";
    let key32 = PARAM_CIPHER_KEY;
    let plain = r#"{"msg":"Xin chào ctdozlite 🔒","n":42}"#;

    let enc16 = encode_aes(key16, plain).expect("AES-128 encrypt");
    assert_eq!(decode_aes(key16, &enc16).expect("AES-128 decrypt"), plain);

    let enc32 = encode_aes(key32, plain).expect("AES-256 encrypt");
    assert_eq!(decode_aes(key32, &enc32).expect("AES-256 decrypt"), plain);

    assert!(encode_aes(b"short", plain).is_err());
    assert!(decode_aes(b"short", &enc16).is_err());
    assert!(decode_aes(key32, &enc16).is_err());
}

#[test]
fn parse_secret_key_handles_raw_and_base64_lengths() {
    let raw16 = "0123456789abcdef";
    assert_eq!(parse_secret_key(raw16), raw16.as_bytes());

    let b64_16 = B64.encode(b"sixteenbytekey!!");
    assert_eq!(parse_secret_key(&b64_16), b"sixteenbytekey!!");

    let b64_32 = B64.encode(PARAM_CIPHER_KEY);
    assert_eq!(parse_secret_key(&b64_32), PARAM_CIPHER_KEY);
}

#[test]
fn param_cipher_build_body_signs_and_decrypts_payload() {
    let cipher = ParamCipher::new(
        "30",
        "00000000-0000-4000-8000-000000000000",
        1_795_000_000_000,
    )
    .expect("ParamCipher::new");
    assert_eq!(cipher.zcid_ext.len(), 10);
    assert_eq!(cipher.enc_ver, "v2");
    assert_eq!(cipher.key().len(), 32);

    let payload = json!({"imei": "test-imei", "computer_name": "ctdoz"});
    let body = cipher
        .build_body("30", "674", &payload, "getlogininfo")
        .expect("build_body");
    let obj = body.as_object().expect("JSON object");
    let enc_params = obj.get("params").and_then(|v| v.as_str()).expect("params");
    let decoded = decode_aes(cipher.key().as_bytes(), enc_params).expect("decrypt params");
    let roundtrip: serde_json::Value = serde_json::from_str(&decoded).unwrap();
    assert_eq!(roundtrip, payload);

    // Recompute signkey without the signkey field itself.
    let mut unsigned = obj.clone();
    let sig = unsigned
        .remove("signkey")
        .and_then(|v| v.as_str().map(str::to_string))
        .expect("signkey");
    assert_eq!(sig, sign_key("getlogininfo", &unsigned));
}

#[test]
fn random_generators_produce_valid_charset_and_length() {
    let b62 = random_base62(32);
    assert_eq!(b62.len(), 32);
    assert!(b62.bytes().all(|b| b.is_ascii_alphanumeric()));

    let hex = random_hex(17);
    assert_eq!(hex.len(), 17);
    assert!(hex
        .bytes()
        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
}
