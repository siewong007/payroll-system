use aws_lc_rs::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
#[cfg(test)]
use aws_lc_rs::agreement::PrivateKey;
use aws_lc_rs::agreement::{self, ECDH_P256, UnparsedPublicKey};
use aws_lc_rs::hkdf::{self, HKDF_SHA256, KeyType};
use aws_lc_rs::rand::{SecureRandom, SystemRandom};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use time::{Duration as TimeDuration, OffsetDateTime};
use url::Url;

use super::{PushClientInner, internal_err};
use crate::core::error::{AppError, AppResult};

pub const MAX_PLAINTEXT_BYTES: usize = 3900;
const RECORD_SIZE: u32 = 4096;

pub(super) struct HkdfLen(pub(super) usize);

impl KeyType for HkdfLen {
    fn len(&self) -> usize {
        self.0
    }
}

/// Encrypts `plaintext` for Web Push (`aes128gcm`, RFC 8291) using a fresh
/// random 16-byte salt and ephemeral P-256 keypair.
pub fn encrypt_aes128gcm(
    ua_public_65: &[u8],
    auth_16: &[u8],
    plaintext: &[u8],
) -> AppResult<Vec<u8>> {
    let rng = SystemRandom::new();
    let mut salt = [0u8; 16];
    rng.fill(&mut salt)
        .map_err(|_| internal_err("RNG failure"))?;

    let as_key = agreement::EphemeralPrivateKey::generate(&ECDH_P256, &rng)
        .map_err(|_| internal_err("ECDH keygen failed"))?;
    let as_public = as_key
        .compute_public_key()
        .map_err(|_| internal_err("ECDH public key failed"))?;

    let peer = UnparsedPublicKey::new(&ECDH_P256, ua_public_65);
    let ecdh_secret = agreement::agree_ephemeral(
        as_key,
        peer,
        AppError::BadRequest("Invalid push subscriber public key".into()),
        |secret| Ok(secret.to_vec()),
    )?;

    seal_aes128gcm(
        ua_public_65,
        auth_16,
        plaintext,
        &salt,
        as_public.as_ref(),
        &ecdh_secret,
    )
}

/// Deterministic variant of RFC 8291 encryption for known-answer unit tests.
#[cfg(test)]
pub(super) fn encrypt_aes128gcm_deterministic(
    ua_public_65: &[u8],
    auth_16: &[u8],
    plaintext: &[u8],
    salt_16: &[u8; 16],
    as_private_32: &[u8; 32],
) -> AppResult<Vec<u8>> {
    let as_key = PrivateKey::from_private_key(&ECDH_P256, as_private_32)
        .map_err(|_| internal_err("Invalid deterministic P-256 scalar"))?;
    let as_public = as_key
        .compute_public_key()
        .map_err(|_| internal_err("ECDH public key failed"))?;
    let peer = UnparsedPublicKey::new(&ECDH_P256, ua_public_65);
    let ecdh_secret = agreement::agree(
        &as_key,
        peer,
        AppError::BadRequest("Invalid push subscriber public key".into()),
        |secret| Ok(secret.to_vec()),
    )?;

    seal_aes128gcm(
        ua_public_65,
        auth_16,
        plaintext,
        salt_16,
        as_public.as_ref(),
        &ecdh_secret,
    )
}

fn seal_aes128gcm(
    ua_public_65: &[u8],
    auth_16: &[u8],
    plaintext: &[u8],
    salt_16: &[u8; 16],
    as_public: &[u8],
    ecdh_secret: &[u8],
) -> AppResult<Vec<u8>> {
    if ua_public_65.len() != 65 || ua_public_65[0] != 0x04 {
        return Err(AppError::BadRequest("Invalid push p256dh key".into()));
    }
    if auth_16.len() != 16 {
        return Err(AppError::BadRequest("Invalid push auth secret".into()));
    }
    if as_public.len() != 65 || as_public[0] != 0x04 {
        return Err(internal_err("Unexpected AS public key length"));
    }
    if plaintext.len() > MAX_PLAINTEXT_BYTES {
        return Err(AppError::BadRequest(
            "Push notification payload exceeds maximum size".into(),
        ));
    }

    // IKM = HKDF-SHA256(salt=auth_secret, ikm=ecdh_secret, info="WebPush: info\0" || ua_public || as_public, L=32)
    let auth_salt = hkdf::Salt::new(HKDF_SHA256, auth_16);
    let auth_prk = auth_salt.extract(ecdh_secret);
    let mut ikm = [0u8; 32];
    auth_prk
        .expand(&[b"WebPush: info\0", ua_public_65, as_public], HkdfLen(32))
        .and_then(|okm| okm.fill(&mut ikm))
        .map_err(|_| internal_err("WebPush HKDF IKM failed"))?;

    // PRK = HKDF-Extract(salt=salt_16, ikm=ikm)
    let content_salt = hkdf::Salt::new(HKDF_SHA256, salt_16);
    let content_prk = content_salt.extract(&ikm);

    let mut cek = [0u8; 16];
    content_prk
        .expand(&[b"Content-Encoding: aes128gcm\0"], HkdfLen(16))
        .and_then(|okm| okm.fill(&mut cek))
        .map_err(|_| internal_err("WebPush HKDF CEK failed"))?;

    let mut nonce_bytes = [0u8; 12];
    content_prk
        .expand(&[b"Content-Encoding: nonce\0"], HkdfLen(12))
        .and_then(|okm| okm.fill(&mut nonce_bytes))
        .map_err(|_| internal_err("WebPush HKDF nonce failed"))?;

    let unbound =
        UnboundKey::new(&AES_128_GCM, &cek).map_err(|_| internal_err("AES-128-GCM key error"))?;
    let key = LessSafeKey::new(unbound);
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);

    let mut buffer = Vec::with_capacity(plaintext.len() + 1 + AES_128_GCM.tag_len());
    buffer.extend_from_slice(plaintext);
    buffer.push(0x02); // Final record delimiter per RFC 8188 / RFC 8291
    key.seal_in_place_append_tag(nonce, Aad::empty(), &mut buffer)
        .map_err(|_| internal_err("AES-128-GCM seal failed"))?;

    let mut body = Vec::with_capacity(16 + 4 + 1 + 65 + buffer.len());
    body.extend_from_slice(salt_16);
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    body.push(65);
    body.extend_from_slice(as_public);
    body.extend_from_slice(&buffer);
    Ok(body)
}

pub(super) fn build_vapid_authorization(
    inner: &PushClientInner,
    endpoint: &Url,
) -> Result<String, String> {
    let host = endpoint.host_str().ok_or("Endpoint missing host")?;
    let aud = match endpoint.port() {
        Some(port) => format!("{}://{host}:{port}", endpoint.scheme()),
        None => format!("{}://{host}", endpoint.scheme()),
    };

    let header_json = serde_json::json!({ "typ": "JWT", "alg": "ES256" }).to_string();
    let exp = (OffsetDateTime::now_utc() + TimeDuration::hours(12)).unix_timestamp();
    let claims_json = serde_json::json!({
        "aud": aud,
        "exp": exp,
        "sub": inner.vapid_subject,
    })
    .to_string();

    let signing_input = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(header_json.as_bytes()),
        URL_SAFE_NO_PAD.encode(claims_json.as_bytes())
    );
    let rng = SystemRandom::new();
    let sig = inner
        .vapid_key
        .sign(&rng, signing_input.as_bytes())
        .map_err(|_| "VAPID ECDSA signing failed".to_string())?;
    let jwt = format!("{signing_input}.{}", URL_SAFE_NO_PAD.encode(sig.as_ref()));
    Ok(format!("vapid t={jwt}, k={}", inner.vapid_public_key_b64))
}
