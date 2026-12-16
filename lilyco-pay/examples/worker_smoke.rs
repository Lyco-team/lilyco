//! Offline test vectors only. Never expose this fixture as a payment endpoint.
use base64::{engine::general_purpose::STANDARD, Engine};
use lilyco_pay::wechat::{ExpectedOrder, Headers, Platform};

#[no_mangle]
pub extern "C" fn verify_sample(mode: u32) -> u32 {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../tests/wechat-vector.json")).unwrap();
    let field = |k: &str| data[k].as_str().unwrap();
    let der = STANDARD.decode(field("public")).unwrap();
    let platform = Platform {
        serial: "test",
        public_key_der: &der,
    };
    let notice = mode == 1;
    let headers = Headers {
        serial: "test",
        timestamp: "1700000000",
        nonce: "test",
        signature: field(if notice { "notice_sig" } else { "query_sig" }),
    };
    let expected = ExpectedOrder {
        app_id: "wxTEST",
        merchant_id: "1112214792",
        order_no: "WX000000000000000000000001",
        amount_fen: if mode == 2 { 999 } else { 1000 },
    };
    let bytes = field(if notice { "notice" } else { "query" }).as_bytes();
    platform
        .verify(&headers, bytes, 1700000000)
        .and_then(|body| {
            if notice {
                body.notification(&[7; 32], &expected)
            } else {
                body.query(&expected)
            }
        })
        .map_or(0, |payment| payment.amount_fen as u32)
}
