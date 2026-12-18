use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use crate::unm;

#[derive(Serialize, Deserialize)]
pub struct NeteaseApiResponse {
    pub status: u16,
    pub body: String,
    pub cookie: Vec<String>,
}

#[tauri::command]
pub async fn fetch_netease_api(
    url: String,
    body_params: HashMap<String, String>,
    headers: HashMap<String, String>,
) -> Result<NeteaseApiResponse, String> {
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| e.to_string())?;

    let mut req = client.post(&url);
    for (k, v) in headers {
        if k.to_lowercase() == "x-cookie" || k.to_lowercase() == "cookie" {
            req = req.header("Cookie", v);
        } else {
            req = req.header(&k, &v);
        }
    }
    req = req.form(&body_params);

    let resp = req.send().await.map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();

    let mut cookies = Vec::new();
    for val in resp.headers().get_all(reqwest::header::SET_COOKIE) {
        if let Ok(s) = val.to_str() {
            cookies.push(s.to_string());
        }
    }

    let text = resp.text().await.map_err(|e| e.to_string())?;

    Ok(NeteaseApiResponse {
        status,
        body: text,
        cookie: cookies,
    })
}

#[tauri::command]
pub async fn resolve_unm_source(
    title: String,
    artist: String,
    duration: Option<u64>,
    album: Option<String>,
    song_id: Option<String>,
) -> Result<String, String> {
    let res = unm::resolve_source(
        &title,
        &artist,
        duration,
        album.as_deref(),
        song_id.as_deref(),
    ).await;
    if res.ok && res.url.is_some() {
        Ok(res.url.unwrap())
    } else {
        Err("No playable audio source found".to_string())
    }
}
