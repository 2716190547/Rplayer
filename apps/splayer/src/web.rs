//! Web 预览只用两首 P0 样本，不访问旧版的 IndexedDB 和设置。
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/web/samples.js")]
extern "C" {
    #[cfg(feature = "legacy-vue")]
    #[wasm_bindgen(js_name = returnToVue)]
    pub fn return_to_vue();
    #[wasm_bindgen(js_name = saveSamples)]
    pub fn save_samples();
    #[wasm_bindgen(js_name = audioUrl)]
    pub fn audio_url(name: &str) -> String;
    #[wasm_bindgen(js_name = coverBytes)]
    pub fn cover_bytes(name: &str) -> Vec<u8>;
    #[wasm_bindgen(js_name = lyricsJson)]
    pub fn lyrics_json(name: &str) -> String;
    #[wasm_bindgen(js_name = syncMediaSession)]
    pub fn sync_media_session(title: &str, playing: bool, position_sec: f64, duration_sec: f64);
}
