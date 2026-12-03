use aes_gcm::{
    aead::{Aead, KeyInit, OsRng},
    Aes256Gcm, Nonce,
};

use crate::error::{ApiError, Result};

pub fn encrypt(secret: &[u8], key: &[u8; 32]) -> Result<(Vec<u8>, Vec<u8>)> {
    let cipher =
        Aes256Gcm::new_from_slice(key).map_err(|_| ApiError::internal("bad encryption key"))?;
    let mut nonce_bytes = [0u8; 12];
    use aes_gcm::aead::rand_core::RngCore;
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, secret)
        .map_err(|_| ApiError::internal("encrypt failed"))?;
    Ok((ciphertext, nonce_bytes.to_vec()))
}

pub fn decrypt(ciphertext: &[u8], nonce: &[u8], key: &[u8; 32]) -> Result<Vec<u8>> {
    let cipher =
        Aes256Gcm::new_from_slice(key).map_err(|_| ApiError::internal("bad encryption key"))?;
    let nonce: &Nonce<::aes_gcm::aead::generic_array::typenum::U12> = Nonce::from_slice(nonce);
    let plain = cipher
        .decrypt(nonce, ciphertext)
        .map_err(|_| ApiError::bad_request("凭证解密失败"))?;
    Ok(plain)
}

pub fn random_api_key() -> Result<String> {
    let mut bytes = [0u8; 32];
    use aes_gcm::aead::rand_core::RngCore;
    OsRng.fill_bytes(&mut bytes);
    use base64::Engine;
    Ok(format!(
        "lpool_{}",
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
    ))
}

pub fn hash_api_key(token: &str, auth_secret: &str) -> Result<(String, String)> {
    use base64::Engine;
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    let prefix = token.chars().take(16).collect::<String>();
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(auth_secret.as_bytes())
        .map_err(|_| ApiError::internal("bad api key hash secret"))?;
    mac.update(token.as_bytes());
    let sig = mac.finalize().into_bytes();
    Ok((
        prefix,
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sig),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypt_decrypt_roundtrip() {
        let key = [7u8; 32];
        let (cipher, nonce) = encrypt(b"hello", &key).unwrap();
        assert_eq!(decrypt(&cipher, &nonce, &key).unwrap(), b"hello");
    }
}
