#![cfg(feature = "wechat")]
use base64::{engine::general_purpose::STANDARD, Engine};
use lilyco_pay::wechat::*;

#[test]
fn studio_v3_signed_query_and_notification_agree() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("wechat-vector.json")).unwrap();
    let field = |k: &str| fixture[k].as_str().unwrap();
    let der = STANDARD.decode(field("public")).unwrap();
    let platform = Platform {
        serial: "test",
        public_key_der: &der,
    };
    let expected = ExpectedOrder {
        app_id: "wxTEST",
        merchant_id: "1112214792",
        order_no: "WX000000000000000000000001",
        amount_fen: 1000,
    };
    let h = Headers {
        serial: "test",
        timestamp: "1700000000",
        nonce: "test",
        signature: field("query_sig"),
    };
    let body = field("query").as_bytes();
    let verified = || platform.verify(&h, body, 1700000000).unwrap();
    let paid = verified().query(&expected).unwrap();
    assert_eq!(paid.amount_fen, 1000);
    assert!(platform.verify(&h, body, 1700000301).is_err());
    assert!(platform
        .verify(
            &Headers {
                serial: "other",
                ..h
            },
            body,
            1700000000
        )
        .is_err());
    assert!(platform
        .verify(&h, &[body, b" "].concat(), 1700000000)
        .is_err());
    assert!(verified()
        .query(&ExpectedOrder {
            amount_fen: 999,
            ..expected
        })
        .is_err());
    assert!(verified()
        .query(&ExpectedOrder {
            order_no: "other",
            ..expected
        })
        .is_err());
    assert!(verified()
        .query(&ExpectedOrder {
            merchant_id: "other",
            ..expected
        })
        .is_err());
    assert!(verified()
        .query(&ExpectedOrder {
            app_id: "other",
            ..expected
        })
        .is_err());
    let notice = || {
        platform
            .verify(
                &Headers {
                    signature: field("notice_sig"),
                    ..h
                },
                field("notice").as_bytes(),
                1700000000,
            )
            .unwrap()
    };
    assert_eq!(notice().notification(&[7; 32], &expected).unwrap(), paid);
    assert!(notice().notification(&[8; 32], &expected).is_err());
}
