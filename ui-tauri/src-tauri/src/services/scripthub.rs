use base64::Engine;
use serde_json::Value;

use crate::models::{ScriptbloxPage, ScriptbloxScript};

const BASE: &str = "https://scriptblox.com/";
const MAX_LISTING_BYTES: usize = 8 * 1024 * 1024;
const MAX_RAW_BYTES: usize = 10 * 1024 * 1024;
const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("SynapseX-ScriptHub/1.0")
        .build()
        .unwrap_or_default()
}

fn script_url(route: &str, query: &[(&str, String)]) -> Result<reqwest::Url, String> {
    let mut url = reqwest::Url::parse(BASE).map_err(|error| error.to_string())?;
    url.set_path(route.trim_start_matches('/'));
    if !query.is_empty() {
        let mut pairs = url.query_pairs_mut();
        for (key, value) in query {
            pairs.append_pair(key, value);
        }
    }
    Ok(url)
}

async fn get_text(
    client: &reqwest::Client,
    route: &str,
    query: &[(&str, String)],
    limit: usize,
    raw: bool,
) -> Result<String, String> {
    let url = script_url(route, query)?;
    let mut request = client.get(url);
    request = request.header(
        reqwest::header::ACCEPT,
        if raw { "text/plain" } else { "application/json" },
    );
    let response = request.send().await.map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("ScriptBlox request failed (HTTP {}).", response.status().as_u16()));
    }
    if let Some(length) = response.content_length() {
        if length > limit as u64 {
            return Err("ScriptBlox response exceeded the size limit.".to_string());
        }
    }
    let bytes = response.bytes().await.map_err(|error| error.to_string())?;
    if bytes.len() > limit {
        return Err("ScriptBlox response exceeded the size limit.".to_string());
    }
    String::from_utf8(bytes.to_vec()).map_err(|error| error.to_string())
}

fn read_string(parent: &Value, name: &str) -> String {
    parent
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn read_bool(parent: &Value, name: &str) -> bool {
    parent.get(name).and_then(Value::as_bool).unwrap_or(false)
}

fn read_int(parent: &Value, name: &str) -> i32 {
    parent.get(name).and_then(Value::as_i64).unwrap_or(0) as i32
}

fn read_long(parent: &Value, name: &str) -> Option<i64> {
    parent.get(name).and_then(Value::as_i64)
}

fn non_empty(value: &str, fallback: &str) -> String {
    if value.trim().is_empty() { fallback.to_string() } else { value.to_string() }
}

fn resolve_image(first: &str, fallback: &str) -> Option<String> {
    let value = non_empty(first, fallback);
    if value.trim().is_empty() {
        return None;
    }
    let mut value = value;
    if value.starts_with("//") {
        value = format!("https:{value}");
    }
    let url = match reqwest::Url::parse(&value) {
        Ok(url) => url,
        Err(_) => reqwest::Url::parse(BASE).ok()?.join(&value).ok()?,
    };
    if url.scheme() == "https" || url.scheme() == "http" {
        Some(url.to_string())
    } else {
        None
    }
}

fn parse_script(entry: &Value) -> Option<ScriptbloxScript> {
    if !entry.is_object() {
        return None;
    }
    let id = read_string(entry, "_id");
    if id.trim().is_empty() {
        return None;
    }
    let universal = read_bool(entry, "isUniversal");
    let game = entry.get("game").cloned().unwrap_or(Value::Null);
    let game_name = read_string(&game, "name");
    Some(ScriptbloxScript {
        id,
        slug: read_string(entry, "slug"),
        title: non_empty(&read_string(entry, "title"), "Untitled script"),
        game_name: non_empty(
            &game_name,
            if universal { "Universal" } else { "Unknown game" },
        ),
        game_id: read_long(&game, "gameId"),
        features: read_string(entry, "features"),
        script: read_string(entry, "script"),
        image_uri: resolve_image(&read_string(entry, "image"), &read_string(&game, "imageUrl")),
        is_verified: read_bool(entry, "verified"),
        is_patched: read_bool(entry, "isPatched"),
        is_universal: universal,
        requires_key: read_bool(entry, "key"),
        views: read_int(entry, "views"),
    })
}

fn api_error(root: &Value) -> Result<(), String> {
    if !root.is_object() {
        return Err("ScriptBlox returned invalid JSON.".to_string());
    }
    let message = read_string(root, "message");
    if message.trim().is_empty() {
        Ok(())
    } else {
        Err(message)
    }
}

async fn fetch_page(client: &reqwest::Client, page: i32, query: Option<&str>) -> Result<ScriptbloxPage, String> {
    if page < 1 {
        return Err("Page must be at least 1.".to_string());
    }
    let route = if let Some(query) = query {
        if query.trim().is_empty() {
            return Err("Search text is required.".to_string());
        }
        "api/script/search"
    } else {
        "api/script/fetch"
    };
    let mut params: Vec<(&str, String)> = Vec::new();
    if let Some(query) = query {
        params.push(("q", query.trim().to_string()));
    }
    params.push(("page", page.to_string()));
    params.push(("max", "20".to_string()));
    params.push(("mode", "free".to_string()));
    let text = get_text(client, route, &params, MAX_LISTING_BYTES, false).await?;
    let root: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    api_error(&root)?;
    let result = root.get("result").filter(|value| value.is_object()).ok_or("ScriptBlox returned no script list.")?;
    let scripts = result
        .get("scripts")
        .and_then(Value::as_array)
        .ok_or("ScriptBlox returned no script list.")?;
    let items: Vec<ScriptbloxScript> = scripts.iter().filter_map(parse_script).collect();
    let total_pages = read_int(result, "totalPages").max(0);
    let next = read_int(result, "nextPage");
    let next_page = if next > page {
        Some(next)
    } else if total_pages > page {
        Some(page + 1)
    } else {
        None
    };
    Ok(ScriptbloxPage { page, total_pages, next_page, scripts: items })
}

pub async fn browse(page: i32) -> Result<ScriptbloxPage, String> {
    fetch_page(&client(), page, None).await
}

pub async fn search(query: &str, page: i32) -> Result<ScriptbloxPage, String> {
    fetch_page(&client(), page, Some(query)).await
}

fn validate_identifier(id: &str) -> Result<String, String> {
    let id = id.trim();
    if id.is_empty() || id.len() > 200 {
        return Err("A ScriptBlox ID or slug is required.".to_string());
    }
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("The ScriptBlox ID or slug is invalid.".to_string());
    }
    Ok(id.to_string())
}

pub async fn get_script(id: &str) -> Result<ScriptbloxScript, String> {
    let id = validate_identifier(id)?;
    let text = get_text(&client(), &format!("api/script/{id}"), &[], MAX_LISTING_BYTES, false).await?;
    let root: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    api_error(&root)?;
    root.get("script")
        .and_then(parse_script)
        .ok_or_else(|| "ScriptBlox returned no script details.".to_string())
}

pub async fn get_raw(id: &str) -> Result<String, String> {
    let id = validate_identifier(id)?;
    get_text(&client(), &format!("api/script/raw/{id}"), &[], MAX_RAW_BYTES, true).await
}

fn sniff_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "application/octet-stream"
    }
}

pub async fn fetch_image_data_url(url: &str) -> Result<String, String> {
    let parsed = reqwest::Url::parse(url).map_err(|error| error.to_string())?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return Err("Only http(s) images are loaded.".to_string());
    }
    let response = client()
        .get(parsed)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("Image request failed (HTTP {}).", response.status().as_u16()));
    }
    if response.content_length().map(|length| length > MAX_IMAGE_BYTES as u64).unwrap_or(false) {
        return Err("Image exceeded the size limit.".to_string());
    }
    let bytes = response.bytes().await.map_err(|error| error.to_string())?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("Image exceeded the size limit.".to_string());
    }
    let mime = sniff_mime(&bytes);
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

pub async fn fetch_player_headshot(user_id: i64) -> Result<String, String> {
    let url = format!(
        "https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds={user_id}&size=150x150&format=Png&isCircular=false"
    );
    let response = client()
        .get(url)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let root: Value = response.json().await.map_err(|error| error.to_string())?;
    let image = root
        .get("data")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .and_then(|item| item.get("imageUrl"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if image.is_empty() {
        return Err("Roblox returned no headshot.".to_string());
    }
    fetch_image_data_url(image).await
}
