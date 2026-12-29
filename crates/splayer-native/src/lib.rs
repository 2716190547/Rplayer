pub mod netease_client;

#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod cue;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod db;
#[cfg(not(target_arch = "wasm32"))]
pub mod legacy_account;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod migration;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod offline_cache;
pub mod proxy;
pub mod source_health;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod scanner;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod tag_editor;
pub mod unm;
#[cfg(not(target_os = "ios"))]
pub mod update;
pub use splayer_zh as zh;
