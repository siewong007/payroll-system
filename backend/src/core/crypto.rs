use std::fmt::Write as _;

use aes_gcm::aead::{Aead, Generate, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use aws_lc_rs::hkdf;
use aws_lc_rs::rand::{SecureRandom, SystemRandom};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD as BASE64, URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::error::{AppError, AppResult};

/// Lowercase hexadecimal encoding without intermediate string allocations.
pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Lowercase hex SHA-256 digest of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex_encode(&digest)
}

/// Cryptographically random token of `num_bytes` OS CSPRNG bytes encoded as
/// unpadded base64url (e.g. 32 bytes -> 43 chars for PKCE/OAuth state).
pub fn random_token_b64url(num_bytes: usize) -> String {
    let mut bytes = vec![0u8; num_bytes];
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("OS CSPRNG available");
    URL_SAFE_NO_PAD.encode(&bytes)
}

const NONCE_LEN: usize = 12;
const V3_PREFIX: &str = "v3:";
const V4_PREFIX: &str = "v4:";

/// Domain string for the legacy SHA-256 v2/v3 derivation, from `TOTP_ENCRYPTION_KEY`.
const KEY_DOMAIN: &[u8] = b"totp-secret-encryption-key:v2:";
/// Domain string for HKDF-SHA256 v4 derivation, from `TOTP_ENCRYPTION_KEY`.
const V4_HKDF_SALT: &[u8] = b"payroll-system-totp-salt-v4";
const V4_HKDF_INFO: &[u8] = b"totp-secret-encryption-key:v4:";
/// Domain string of the pre-v2 derivation, which keyed off `JWT_SECRET`.
/// Kept only so [`decrypt_with_legacy_jwt_derivation`] can migrate rows that
/// were written before the dedicated key existed.
const LEGACY_KEY_DOMAIN: &[u8] = b"totp-secret-encryption-key:";

/// Derives a symmetric key from key material, scoped by domain (v2/v3 compatibility).
fn derive_key(domain: &[u8], material: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(domain);
    hasher.update(material.as_bytes());
    hasher.finalize().into()
}

struct HkdfLen32;
impl hkdf::KeyType for HkdfLen32 {
    fn len(&self) -> usize {
        32
    }
}

/// Derives a 256-bit key using HKDF-SHA256 (RFC 5869) scoped to v4.
fn derive_v4_key(material: &str) -> AppResult<[u8; 32]> {
    let salt = hkdf::Salt::new(hkdf::HKDF_SHA256, V4_HKDF_SALT);
    let prk = salt.extract(material.as_bytes());
    let okm = prk
        .expand(&[V4_HKDF_INFO], HkdfLen32)
        .map_err(|_| AppError::Internal("HKDF key expansion failed".into()))?;
    let mut out = [0u8; 32];
    okm.fill(&mut out)
        .map_err(|_| AppError::Internal("HKDF key fill failed".into()))?;
    Ok(out)
}

/// Fills all 12 bytes straight from the OS CSPRNG. This used to truncate a
/// UUIDv4, whose fixed version/variant bits left only ~90 bits of variability.
fn random_nonce() -> [u8; NONCE_LEN] {
    <[u8; NONCE_LEN]>::generate()
}

/// Encrypts a secret at rest (AES-256-GCM) under the dedicated TOTP
/// encryption key. Returns base64(nonce || ciphertext).
///
/// The key is deliberately *not* derived from `JWT_SECRET`: rotating the JWT
/// secret after a leak must not turn every 2FA enrolment into ciphertext
/// nobody can open, which is exactly what the old shared derivation did.
pub fn encrypt_secret(plaintext: &str, totp_encryption_key: &str) -> AppResult<String> {
    encrypt_with_domain(KEY_DOMAIN, plaintext, totp_encryption_key)
}

/// Encrypts a secret at rest (AES-256-GCM with HKDF-SHA256 key) bound to
/// `user_id` via AAD (`v4:` envelope), preventing ciphertext swapping across rows.
pub fn encrypt_secret_for_user(
    plaintext: &str,
    totp_encryption_key: &str,
    user_id: Uuid,
) -> AppResult<String> {
    let key = derive_v4_key(totp_encryption_key)?;
    let encoded = encrypt_with_raw_key_and_aad(&key, plaintext, user_id.as_bytes())?;
    Ok(format!("{V4_PREFIX}{encoded}"))
}

/// Reverses [`encrypt_secret_for_user`] (`v4:` HKDF + AAD, or `v3:` legacy
/// SHA-256 + AAD). Unbound `v2` ciphertexts without `user_id` AAD are rejected
/// on live paths; startup `reencrypt_all` migrates them to `v4:`.
pub fn decrypt_secret_for_user(
    encoded: &str,
    totp_encryption_key: &str,
    user_id: Uuid,
) -> AppResult<String> {
    if let Some(rest) = encoded.strip_prefix(V4_PREFIX) {
        let key = derive_v4_key(totp_encryption_key)?;
        decrypt_with_raw_key_and_aad(&key, rest, user_id.as_bytes())
    } else if let Some(rest) = encoded.strip_prefix(V3_PREFIX) {
        decrypt_with_domain_and_aad(KEY_DOMAIN, rest, totp_encryption_key, user_id.as_bytes())
    } else {
        Err(AppError::Internal(
            "TOTP secret envelope lacks user-bound AAD".into(),
        ))
    }
}

/// Reverses `encrypt_secret`.
pub fn decrypt_secret(encoded: &str, totp_encryption_key: &str) -> AppResult<String> {
    decrypt_with_domain(KEY_DOMAIN, encoded, totp_encryption_key)
}

/// Decrypts rows written before TOTP had its own key, when the AES key was
/// `SHA256("totp-secret-encryption-key:" ‖ jwt_secret)`. Used only by the
/// startup re-encryption pass; live paths never accept this derivation.
pub fn decrypt_with_legacy_jwt_derivation(encoded: &str, jwt_secret: &str) -> AppResult<String> {
    decrypt_with_domain(LEGACY_KEY_DOMAIN, encoded, jwt_secret)
}

/// Encrypts under the legacy domain — test-only, standing in for the pre-v2
/// writer so migration tests can produce genuine legacy rows.
#[cfg(test)]
pub(crate) fn encrypt_with_legacy_jwt_derivation(
    plaintext: &str,
    jwt_secret: &str,
) -> AppResult<String> {
    encrypt_with_domain(LEGACY_KEY_DOMAIN, plaintext, jwt_secret)
}

fn encrypt_with_domain(domain: &[u8], plaintext: &str, key_material: &str) -> AppResult<String> {
    encrypt_with_domain_and_aad(domain, plaintext, key_material, b"")
}

fn encrypt_with_domain_and_aad(
    domain: &[u8],
    plaintext: &str,
    key_material: &str,
    aad: &[u8],
) -> AppResult<String> {
    let key = derive_key(domain, key_material);
    encrypt_with_raw_key_and_aad(&key, plaintext, aad)
}

fn encrypt_with_raw_key_and_aad(key: &[u8; 32], plaintext: &str, aad: &[u8]) -> AppResult<String> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| AppError::Internal(format!("Failed to init cipher: {e}")))?;

    let nonce_bytes = random_nonce();
    let nonce = Nonce::from(nonce_bytes);

    let ciphertext = cipher
        .encrypt(
            &nonce,
            Payload {
                msg: plaintext.as_bytes(),
                aad,
            },
        )
        .map_err(|e| AppError::Internal(format!("Failed to encrypt secret: {e}")))?;

    let mut combined = nonce_bytes.to_vec();
    combined.extend_from_slice(&ciphertext);
    Ok(BASE64.encode(combined))
}

fn decrypt_with_domain(domain: &[u8], encoded: &str, key_material: &str) -> AppResult<String> {
    decrypt_with_domain_and_aad(domain, encoded, key_material, b"")
}

fn decrypt_with_domain_and_aad(
    domain: &[u8],
    encoded: &str,
    key_material: &str,
    aad: &[u8],
) -> AppResult<String> {
    let key = derive_key(domain, key_material);
    decrypt_with_raw_key_and_aad(&key, encoded, aad)
}

fn decrypt_with_raw_key_and_aad(key: &[u8; 32], encoded: &str, aad: &[u8]) -> AppResult<String> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| AppError::Internal(format!("Failed to init cipher: {e}")))?;

    let combined = BASE64
        .decode(encoded)
        .map_err(|e| AppError::Internal(format!("Failed to decode secret: {e}")))?;

    if combined.len() < NONCE_LEN {
        return Err(AppError::Internal("Corrupt encrypted secret".into()));
    }
    let (nonce_bytes, ciphertext) = combined.split_at(NONCE_LEN);
    let nonce_arr: [u8; NONCE_LEN] = nonce_bytes
        .try_into()
        .map_err(|_| AppError::Internal("Corrupt encrypted secret".into()))?;
    let nonce = Nonce::from(nonce_arr);

    let plaintext = cipher
        .decrypt(
            &nonce,
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| AppError::Internal("Failed to decrypt secret".into()))?;

    String::from_utf8(plaintext).map_err(|e| AppError::Internal(format!("Corrupt secret: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let secret = "JBSWY3DPEHPK3PXP";
        let totp_key = "test-totp-encryption-key";

        let encrypted = encrypt_secret(secret, totp_key).unwrap();
        assert_ne!(encrypted, secret);

        let decrypted = decrypt_secret(&encrypted, totp_key).unwrap();
        assert_eq!(decrypted, secret);
    }

    #[test]
    fn different_nonces_each_call() {
        let secret = "JBSWY3DPEHPK3PXP";
        let totp_key = "test-totp-encryption-key";

        let a = encrypt_secret(secret, totp_key).unwrap();
        let b = encrypt_secret(secret, totp_key).unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn nonce_has_no_fixed_bits() {
        // Guards against reintroducing a nonce derived from a structured source
        // (e.g. UUIDv4, whose version/variant bits are constant).
        let mut ever_set = [0u8; NONCE_LEN];
        let mut ever_clear = [0u8; NONCE_LEN];

        for _ in 0..256 {
            let nonce = random_nonce();
            for i in 0..NONCE_LEN {
                ever_set[i] |= nonce[i];
                ever_clear[i] |= !nonce[i];
            }
        }

        assert_eq!(ever_set, [0xffu8; NONCE_LEN], "some bit was never set");
        assert_eq!(ever_clear, [0xffu8; NONCE_LEN], "some bit was never clear");
    }

    #[test]
    fn wrong_key_fails_to_decrypt() {
        let secret = "JBSWY3DPEHPK3PXP";
        let encrypted = encrypt_secret(secret, "key-a").unwrap();
        assert!(decrypt_secret(&encrypted, "key-b").is_err());
    }

    #[test]
    fn legacy_rows_still_decrypt_under_the_jwt_derivation() {
        let secret = "JBSWY3DPEHPK3PXP";
        let jwt_secret = "the-rotated-away-jwt-secret";

        // A row written by the pre-v2 writer (key derived from JWT_SECRET).
        let legacy = encrypt_with_legacy_jwt_derivation(secret, jwt_secret).unwrap();

        assert_eq!(
            decrypt_with_legacy_jwt_derivation(&legacy, jwt_secret).unwrap(),
            secret
        );
        // …and the current key cannot read it, which is why the migration pass
        // must run before live paths see the row.
        assert!(decrypt_secret(&legacy, "any-totp-key").is_err());
    }

    #[test]
    fn hex_and_sha256_match_standard_vectors() {
        assert_eq!(hex_encode(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn random_token_b64url_uses_csprng_and_unpadded_alphabet() {
        let a = random_token_b64url(32);
        let b = random_token_b64url(32);
        assert_eq!(a.len(), 43);
        assert!(
            a.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        );
        assert_ne!(a, b);
    }
}
