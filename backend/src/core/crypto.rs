use std::fmt::Write as _;

use aes_gcm::aead::{Aead, Generate, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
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

/// Domain string for the current derivation, from `TOTP_ENCRYPTION_KEY`.
const KEY_DOMAIN: &[u8] = b"totp-secret-encryption-key:v2:";
/// Domain string of the pre-v2 derivation, which keyed off `JWT_SECRET`.
/// Kept only so [`decrypt_with_legacy_jwt_derivation`] can migrate rows that
/// were written before the dedicated key existed.
const LEGACY_KEY_DOMAIN: &[u8] = b"totp-secret-encryption-key:";

/// Derives a symmetric key from key material, scoped by domain.
fn derive_key(domain: &[u8], material: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(domain);
    hasher.update(material.as_bytes());
    hasher.finalize().into()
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

/// Encrypts a secret at rest (AES-256-GCM) bound to `user_id` via AAD (`v3:`
/// envelope), preventing ciphertext swapping across `user_totp` rows.
pub fn encrypt_secret_for_user(
    plaintext: &str,
    totp_encryption_key: &str,
    user_id: Uuid,
) -> AppResult<String> {
    let encoded = encrypt_with_domain_and_aad(
        KEY_DOMAIN,
        plaintext,
        totp_encryption_key,
        user_id.as_bytes(),
    )?;
    Ok(format!("{V3_PREFIX}{encoded}"))
}

/// Reverses [`encrypt_secret_for_user`] (and falls back to unprefixed v2
/// ciphertext when reading pre-v3 rows prior to startup migration).
pub fn decrypt_secret_for_user(
    encoded: &str,
    totp_encryption_key: &str,
    user_id: Uuid,
) -> AppResult<String> {
    if let Some(rest) = encoded.strip_prefix(V3_PREFIX) {
        decrypt_with_domain_and_aad(KEY_DOMAIN, rest, totp_encryption_key, user_id.as_bytes())
    } else {
        decrypt_secret(encoded, totp_encryption_key)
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
    let cipher = Aes256Gcm::new_from_slice(&derive_key(domain, key_material))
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
    let cipher = Aes256Gcm::new_from_slice(&derive_key(domain, key_material))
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
