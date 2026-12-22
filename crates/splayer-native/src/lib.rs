pub mod netease_client;

#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod cue;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod db;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod legacy_account;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod migration;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod offline_cache;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod proxy;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod scanner;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod tag_editor;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod unm;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub mod update;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub use splayer_zh as zh;
