use super::crypto::{HkdfLen, build_vapid_authorization, encrypt_aes128gcm_deterministic};
use super::ssrf::{PublicOnlyResolver, ensure_endpoint_safe_to_dial, is_allowed_push_host};
use super::*;
use aws_lc_rs::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::agreement::{self, ECDH_P256, PrivateKey, UnparsedPublicKey};
use aws_lc_rs::hkdf::{self, HKDF_SHA256};
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey as SigPublicKey};
use axum::{
    Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use std::sync::Mutex;
use tokio::net::TcpListener;

fn decrypt_aes128gcm_for_test(
    ua_private_32: &[u8; 32],
    ua_public_65: &[u8],
    auth_16: &[u8],
    packet: &[u8],
) -> Vec<u8> {
    assert!(packet.len() > 86, "packet too short");
    let salt = &packet[0..16];
    let rs = u32::from_be_bytes(packet[16..20].try_into().unwrap());
    assert_eq!(rs, 4096);
    let idlen = packet[20] as usize;
    assert_eq!(idlen, 65);
    let as_public = &packet[21..86];
    let mut ciphertext = packet[86..].to_vec();

    let ua_priv = PrivateKey::from_private_key(&ECDH_P256, ua_private_32).unwrap();
    let peer = UnparsedPublicKey::new(&ECDH_P256, as_public);
    let ecdh_secret = agreement::agree(&ua_priv, peer, (), |s| Ok(s.to_vec())).unwrap();

    let auth_salt = hkdf::Salt::new(HKDF_SHA256, auth_16);
    let auth_prk = auth_salt.extract(&ecdh_secret);
    let mut ikm = [0u8; 32];
    auth_prk
        .expand(&[b"WebPush: info\0", ua_public_65, as_public], HkdfLen(32))
        .unwrap()
        .fill(&mut ikm)
        .unwrap();

    let content_salt = hkdf::Salt::new(HKDF_SHA256, salt);
    let content_prk = content_salt.extract(&ikm);
    let mut cek = [0u8; 16];
    content_prk
        .expand(&[b"Content-Encoding: aes128gcm\0"], HkdfLen(16))
        .unwrap()
        .fill(&mut cek)
        .unwrap();
    let mut nonce_bytes = [0u8; 12];
    content_prk
        .expand(&[b"Content-Encoding: nonce\0"], HkdfLen(12))
        .unwrap()
        .fill(&mut nonce_bytes)
        .unwrap();

    let key = LessSafeKey::new(UnboundKey::new(&AES_128_GCM, &cek).unwrap());
    let plain = key
        .open_in_place(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::empty(),
            &mut ciphertext,
        )
        .unwrap();
    assert_eq!(plain.last().copied(), Some(0x02));
    plain[..plain.len() - 1].to_vec()
}

#[test]
fn rfc8291_aes128gcm_round_trip_and_deterministic_vector() {
    let ua_priv_bytes: [u8; 32] = [
        0x71, 0x77, 0x5d, 0x45, 0xab, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa,
        0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a,
        0x0b, 0x0c,
    ];
    let ua_key = PrivateKey::from_private_key(&ECDH_P256, &ua_priv_bytes).unwrap();
    let ua_pub = ua_key.compute_public_key().unwrap();

    let as_priv_bytes: [u8; 32] = [
        0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77,
        0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06,
        0x07, 0x08,
    ];
    let salt: [u8; 16] = [0xaa; 16];
    let auth: [u8; 16] = [0xbb; 16];
    let msg = b"When I grow up, I want to be a watermelon";

    let pkt1 = encrypt_aes128gcm_deterministic(ua_pub.as_ref(), &auth, msg, &salt, &as_priv_bytes)
        .unwrap();
    let pkt2 = encrypt_aes128gcm_deterministic(ua_pub.as_ref(), &auth, msg, &salt, &as_priv_bytes)
        .unwrap();
    assert_eq!(pkt1, pkt2);

    let decrypted = decrypt_aes128gcm_for_test(&ua_priv_bytes, ua_pub.as_ref(), &auth, &pkt1);
    assert_eq!(decrypted, msg);

    // Random ephemeral encryption also round-trips cleanly.
    let random_pkt = encrypt_aes128gcm(ua_pub.as_ref(), &auth, msg).unwrap();
    let decrypted_random =
        decrypt_aes128gcm_for_test(&ua_priv_bytes, ua_pub.as_ref(), &auth, &random_pkt);
    assert_eq!(decrypted_random, msg);
}

#[test]
fn vapid_jwt_signature_verifies_with_es256_public_key() {
    let priv_bytes: [u8; 32] = [
        0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f,
        0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e,
        0x3f, 0x40,
    ];
    let ec_key = PrivateKey::from_private_key(&ECDH_P256, &priv_bytes).unwrap();
    let pub_bytes = ec_key.compute_public_key().unwrap();

    let pub_b64 = URL_SAFE_NO_PAD.encode(pub_bytes.as_ref());
    let priv_b64 = URL_SAFE_NO_PAD.encode(priv_bytes);

    let client = SharedPushClient::for_test(&pub_b64, &priv_b64, "https://payrollmy.com", false);
    let inner = client.inner.as_deref().unwrap();
    let endpoint = Url::parse("https://fcm.googleapis.com/fcm/send/abc123").unwrap();
    let header = build_vapid_authorization(inner, &endpoint).unwrap();

    let rest = header.strip_prefix("vapid t=").unwrap();
    let (jwt, k_part) = rest.split_once(", k=").unwrap();
    assert_eq!(k_part, pub_b64);

    let parts: Vec<&str> = jwt.split('.').collect();
    assert_eq!(parts.len(), 3);
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let sig = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
    assert_eq!(sig.len(), 64);

    let verifier = SigPublicKey::new(&ECDSA_P256_SHA256_FIXED, pub_bytes.as_ref());
    verifier.verify(signing_input.as_bytes(), &sig).unwrap();

    let claims: serde_json::Value =
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
    assert_eq!(claims["aud"], "https://fcm.googleapis.com");
    assert_eq!(claims["sub"], "https://payrollmy.com");
}

#[test]
fn endpoint_validation_rejects_ssrf_and_invalid_keys() {
    let valid_pub = URL_SAFE_NO_PAD.encode({
        let k = PrivateKey::from_private_key(&ECDH_P256, &[7u8; 32]).unwrap();
        k.compute_public_key().unwrap().as_ref().to_vec()
    });
    let valid_auth = URL_SAFE_NO_PAD.encode([9u8; 16]);

    assert!(
        validate_push_subscription(
            "https://fcm.googleapis.com/fcm/send/token-1",
            &valid_pub,
            &valid_auth,
        )
        .is_ok()
    );

    for bad_url in [
        "http://fcm.googleapis.com/send/1",
        "https://127.0.0.1/send/1",
        "https://169.254.169.254/latest/meta-data",
        "https://localhost/send/1",
        "https://push.internal/send/1",
        "https://user:pass@fcm.googleapis.com/send/1",
        "https://fcm.googleapis.com:8443/send/1",
        "https://push.example.com/send/1",
        "https://evilfcm.googleapis.com.attacker.net/send/1",
        "https://notfcm.googleapis.com.evil/send/1",
        "https://xpush.apple.com/send/1",
    ] {
        assert!(
            validate_push_subscription(bad_url, &valid_pub, &valid_auth).is_err(),
            "expected {bad_url} to be rejected"
        );
    }

    assert!(
        validate_push_subscription(
            "https://fcm.googleapis.com/send/1",
            "not-65-bytes",
            &valid_auth,
        )
        .is_err()
    );
    assert!(
        validate_push_subscription("https://fcm.googleapis.com/send/1", &valid_pub, "short",)
            .is_err()
    );
}

#[test]
fn push_host_allow_list_matches_real_services_only() {
    for ok in [
        "fcm.googleapis.com",
        "FCM.googleapis.com.",
        "updates.push.services.mozilla.com",
        "web.push.apple.com",
        "wns2-par02p.notify.windows.com",
    ] {
        assert!(is_allowed_push_host(ok), "expected {ok} to be allowed");
    }
    for bad in [
        "googleapis.com",
        "evilfcm.googleapis.com",
        "fcm.googleapis.com.evil.net",
        "xpush.apple.com",
        "apple.com",
        "localhost",
    ] {
        assert!(!is_allowed_push_host(bad), "expected {bad} to be refused");
    }
}

#[test]
fn stored_endpoint_outside_allow_list_is_not_dialed() {
    let parsed = Url::parse("https://attacker.example/push").unwrap();
    assert!(ensure_endpoint_safe_to_dial(&parsed, false).is_err());
    let userinfo = Url::parse("https://user:pass@fcm.googleapis.com/fcm/send/x").unwrap();
    assert!(ensure_endpoint_safe_to_dial(&userinfo, false).is_err());
    let parsed = Url::parse("https://fcm.googleapis.com/fcm/send/x").unwrap();
    assert!(ensure_endpoint_safe_to_dial(&parsed, false).is_ok());
}

#[tokio::test]
async fn resolver_refuses_names_that_resolve_internally() {
    use reqwest::dns::Resolve;
    let name: reqwest::dns::Name = "localhost".parse().unwrap();
    assert!(PublicOnlyResolver.resolve(name).await.is_err());
}

#[tokio::test]
async fn mock_push_server_handles_201_410_and_503() {
    let vapid_priv = [5u8; 32];
    let vapid_pub = PrivateKey::from_private_key(&ECDH_P256, &vapid_priv)
        .unwrap()
        .compute_public_key()
        .unwrap();
    let client = SharedPushClient::for_test(
        &URL_SAFE_NO_PAD.encode(vapid_pub.as_ref()),
        &URL_SAFE_NO_PAD.encode(vapid_priv),
        "mailto:ops@payrollmy.com",
        true,
    );

    let ua_priv = [8u8; 32];
    let ua_pub = PrivateKey::from_private_key(&ECDH_P256, &ua_priv)
        .unwrap()
        .compute_public_key()
        .unwrap();
    let ua_pub_b64 = URL_SAFE_NO_PAD.encode(ua_pub.as_ref());
    let auth_bytes = [3u8; 16];
    let auth_b64 = URL_SAFE_NO_PAD.encode(auth_bytes);

    type CapturedRequests = Arc<Mutex<Vec<(String, Vec<u8>)>>>;
    let captured: CapturedRequests = Arc::new(Mutex::new(Vec::new()));
    let captured_clone = captured.clone();

    let app = Router::new()
        .route(
            "/ok",
            post(
                |State(store): State<CapturedRequests>,
                 headers: HeaderMap,
                 body: axum::body::Bytes| async move {
                    let auth_hdr = headers
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    store.lock().unwrap().push((auth_hdr, body.to_vec()));
                    StatusCode::CREATED
                },
            ),
        )
        .route("/gone", post(|| async { StatusCode::GONE }))
        .route("/busy", post(|| async { StatusCode::SERVICE_UNAVAILABLE }))
        .with_state(captured_clone);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let payload = WebPushPayload {
        title: "Leave Approved",
        body: "Your annual leave was approved.",
        url: "/portal/leave",
        tag: Some("leave-1"),
        icon: "/icons/icon-192.png",
        badge: "/icons/badge-72.png",
        unread_count: Some(2),
    };

    let ok_res = send_encrypted_push(
        &client,
        &format!("http://{addr}/ok"),
        &ua_pub_b64,
        &auth_b64,
        &payload,
        "normal",
    )
    .await;
    assert_eq!(ok_res, PushDeliveryOutcome::Sent);

    let gone_res = send_encrypted_push(
        &client,
        &format!("http://{addr}/gone"),
        &ua_pub_b64,
        &auth_b64,
        &payload,
        "normal",
    )
    .await;
    assert!(matches!(gone_res, PushDeliveryOutcome::Gone(_)));

    let retry_res = send_encrypted_push(
        &client,
        &format!("http://{addr}/busy"),
        &ua_pub_b64,
        &auth_b64,
        &payload,
        "normal",
    )
    .await;
    assert!(matches!(retry_res, PushDeliveryOutcome::Retryable(_)));

    let items = captured.lock().unwrap();
    assert_eq!(items.len(), 1);
    assert!(items[0].0.starts_with("vapid t="));
    let plain = decrypt_aes128gcm_for_test(&ua_priv, ua_pub.as_ref(), &auth_bytes, &items[0].1);
    let decoded: serde_json::Value = serde_json::from_slice(&plain).unwrap();
    assert_eq!(decoded["title"], "Leave Approved");
    assert_eq!(decoded["url"], "/portal/leave");
    assert_eq!(decoded["unread_count"], 2);

    server.abort();
}
