//! WeChat Pay API v3. Always authenticate the exact response bytes first.
//! Callers supply a pinned PKCS#1 DER public key, server time and a local order.
//! Settle in one DB transaction with unique provider transaction and order IDs.

use crate::PayError;
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::{aead, signature};
use serde::Deserialize;

pub struct Platform<'a> {
    pub serial: &'a str,
    pub public_key_der: &'a [u8],
}

pub struct Headers<'a> {
    pub serial: &'a str,
    pub timestamp: &'a str,
    pub nonce: &'a str,
    pub signature: &'a str,
}

pub struct ExpectedOrder<'a> {
    pub app_id: &'a str,
    pub merchant_id: &'a str,
    pub order_no: &'a str,
    pub amount_fen: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Settlement {
    pub transaction_id: String,
    pub order_no: String,
    pub amount_fen: u64,
}

pub struct VerifiedBody<'a>(&'a [u8]);

fn invalid() -> PayError {
    PayError::VerifyFailed("微信支付凭证校验失败".into())
}

impl Platform<'_> {
    pub fn verify<'a>(
        &self,
        h: &Headers<'_>,
        body: &'a [u8],
        now: u64,
    ) -> Result<VerifiedBody<'a>, PayError> {
        let ts = h.timestamp.parse::<u64>().map_err(|_| invalid())?;
        if self.serial.is_empty()
            || h.serial != self.serial
            || ts.abs_diff(now) > 300
            || h.nonce.is_empty()
            || h.nonce.contains(['\n', '\r'])
            || body.len() > 1_048_576
        {
            return Err(invalid());
        }
        let signed = [
            h.timestamp.as_bytes(),
            b"\n",
            h.nonce.as_bytes(),
            b"\n",
            body,
            b"\n",
        ]
        .concat();
        let sig = STANDARD.decode(h.signature).map_err(|_| invalid())?;
        signature::UnparsedPublicKey::new(
            &signature::RSA_PKCS1_2048_8192_SHA256,
            self.public_key_der,
        )
        .verify(&signed, &sig)
        .map_err(|_| invalid())?;
        Ok(VerifiedBody(body))
    }
}

#[derive(Deserialize)]
struct Notice {
    event_type: String,
    resource: Resource,
}
#[derive(Deserialize)]
struct Resource {
    algorithm: String,
    nonce: String,
    associated_data: String,
    ciphertext: String,
}
#[derive(Deserialize)]
struct Detail {
    appid: String,
    mchid: String,
    out_trade_no: String,
    transaction_id: String,
    trade_state: String,
    amount: Amount,
}
#[derive(Deserialize)]
struct Amount {
    currency: String,
    total: u64,
}

impl VerifiedBody<'_> {
    pub fn query(self, expected: &ExpectedOrder<'_>) -> Result<Settlement, PayError> {
        check(self.0, expected)
    }

    pub fn notification(
        self,
        key: &[u8; 32],
        expected: &ExpectedOrder<'_>,
    ) -> Result<Settlement, PayError> {
        let notice: Notice = serde_json::from_slice(self.0).map_err(|_| invalid())?;
        let r = notice.resource;
        if notice.event_type != "TRANSACTION.SUCCESS" || r.algorithm != "AEAD_AES_256_GCM" {
            return Err(invalid());
        }
        let key = aead::UnboundKey::new(&aead::AES_256_GCM, key).map_err(|_| invalid())?;
        let mut sealed = STANDARD.decode(r.ciphertext).map_err(|_| invalid())?;
        let nonce =
            aead::Nonce::try_assume_unique_for_key(r.nonce.as_bytes()).map_err(|_| invalid())?;
        let plain = aead::LessSafeKey::new(key)
            .open_in_place(
                nonce,
                aead::Aad::from(r.associated_data.as_bytes()),
                &mut sealed,
            )
            .map_err(|_| invalid())?;
        check(plain, expected)
    }
}

fn check(bytes: &[u8], expected: &ExpectedOrder<'_>) -> Result<Settlement, PayError> {
    let d: Detail = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    if d.appid.is_empty()
        || d.mchid.is_empty()
        || d.out_trade_no.is_empty()
        || d.appid != expected.app_id
        || d.mchid != expected.merchant_id
        || d.out_trade_no != expected.order_no
        || d.trade_state != "SUCCESS"
        || d.amount.currency != "CNY"
        || d.amount.total == 0
        || d.amount.total != expected.amount_fen
        || !(10..=64).contains(&d.transaction_id.len())
        || !d.transaction_id.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(invalid());
    }
    Ok(Settlement {
        transaction_id: d.transaction_id,
        order_no: d.out_trade_no,
        amount_fen: d.amount.total,
    })
}
