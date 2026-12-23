use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rand::Rng;
use serde::{de::DeserializeOwned, Serialize};
use sha2::{Digest, Sha256};

const SALT_PREFIX: &str = "PhyBrowser-Vault-v1-";

/// Derives a 256-bit key from a machine-bound secret seed stored locally
/// (or a user-provided master password).
pub fn derive_key(secret: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(SALT_PREFIX.as_bytes());
    hasher.update(secret.as_bytes());
    let mut key: [u8; 32] = hasher.finalize().into();

    // Key stretching (20,000 rounds of SHA-256) for brute-force resistance
    for _ in 0..20_000 {
        let mut h = Sha256::new();
        h.update(key);
        h.update(secret.as_bytes());
        key = h.finalize().into();
    }
    key
}

pub fn encrypt_json<T: Serialize>(value: &T, key: &[u8; 32]) -> Result<String, String> {
    let plaintext = serde_json::to_vec(value).map_err(|e| format!("Serialize error: {e}"))?;
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| format!("Cipher init error: {e}"))?;

    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, plaintext.as_ref())
        .map_err(|e| format!("Encrypt error: {e}"))?;

    let mut combined = Vec::with_capacity(12 + ciphertext.len());
    combined.extend_from_slice(&nonce_bytes);
    combined.extend_from_slice(&ciphertext);

    Ok(B64.encode(combined))
}

pub fn decrypt_json<T: DeserializeOwned>(encoded: &str, key: &[u8; 32]) -> Result<T, String> {
    let combined = B64
        .decode(encoded.trim())
        .map_err(|e| format!("Base64 decode error: {e}"))?;
    if combined.len() < 13 {
        return Err("Corrupted vault data".to_string());
    }

    let (nonce_bytes, ciphertext) = combined.split_at(12);
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| format!("Cipher init error: {e}"))?;
    let nonce = Nonce::from_slice(nonce_bytes);

    let plaintext = cipher
        .decrypt(nonce, ciphertext)
        .map_err(|_| "Failed to decrypt vault (invalid key or corrupted file)".to_string())?;

    serde_json::from_slice(&plaintext).map_err(|e| format!("Deserialize error: {e}"))
}

pub fn generate_strong_password(length: usize) -> String {
    let len = length.clamp(12, 64);
    const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
    const DIGITS: &[u8] = b"23456789";
    const SYMBOLS: &[u8] = b"!@#$%^&*-_+=";
    const ALL: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%^&*-_+=";

    let mut rng = rand::thread_rng();
    let mut chars = Vec::with_capacity(len);
    chars.push(UPPER[rng.gen_range(0..UPPER.len())] as char);
    chars.push(LOWER[rng.gen_range(0..LOWER.len())] as char);
    chars.push(DIGITS[rng.gen_range(0..DIGITS.len())] as char);
    chars.push(SYMBOLS[rng.gen_range(0..SYMBOLS.len())] as char);

    for _ in 4..len {
        chars.push(ALL[rng.gen_range(0..ALL.len())] as char);
    }

    // Fisher-Yates shuffle
    for i in (1..chars.len()).rev() {
        let j = rng.gen_range(0..=i);
        chars.swap(i, j);
    }

    chars.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_aes_gcm_roundtrip() {
        let key = derive_key("super-secret-seed-123");
        let payload = vec!["alice@example.com".to_string(), "P@ssw0rd!".to_string()];
        let enc = encrypt_json(&payload, &key).expect("encrypt should succeed");
        let dec: Vec<String> = decrypt_json(&enc, &key).expect("decrypt should succeed");
        assert_eq!(payload, dec);

        let wrong_key = derive_key("wrong-seed");
        assert!(decrypt_json::<Vec<String>>(&enc, &wrong_key).is_err());
    }

    #[test]
    fn test_strong_password_generator() {
        let pw = generate_strong_password(20);
        assert_eq!(pw.len(), 20);
        assert!(pw.chars().any(|c| c.is_ascii_uppercase()));
        assert!(pw.chars().any(|c| c.is_ascii_lowercase()));
        assert!(pw.chars().any(|c| c.is_ascii_digit()));
    }
}

