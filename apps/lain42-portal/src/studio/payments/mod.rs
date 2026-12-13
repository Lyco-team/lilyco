//! 支付渠道子模块：每个渠道一个文件，互不干扰。

pub(crate) mod afdian;
pub(crate) mod alipay;
pub(crate) mod creem;
pub(crate) mod google_play;
pub(crate) mod stripe;

pub(crate) use afdian::*;
pub(crate) use alipay::*;
pub(crate) use creem::*;
pub(crate) use google_play::*;
pub(crate) use stripe::*;
