use crate::colors;
use crate::config::Config;
use regex::Regex;

fn parse_duration(duration: &str) -> (String, String, String) {
    let re = Regex::new(r"PT(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?").unwrap();
    if let Some(caps) = re.captures(duration) {
        let h = caps.get(1).map_or("0", |m| m.as_str());
        let m = caps.get(2).map_or("0", |m| m.as_str());
        let s = caps.get(3).map_or("0", |m| m.as_str());
        let h_val: u32 = h.parse().unwrap_or(0);
        let m_val: u32 = m.parse().unwrap_or(0);
        let s_val: u32 = s.parse().unwrap_or(0);
        let h_str = if h_val > 0 { h_val.to_string() } else { String::new() };
        return (h_str, format!("{:02}", m_val), format!("{:02}", s_val));
    }
    (String::new(), "00".to_string(), "00".to_string())
}

fn extract_video_id(url: &str) -> Option<String> {
    let re = Regex::new(r"(?:v=|youtu\.be/|shorts/)([A-Za-z0-9_-]{11})").unwrap();
    re.captures(url).and_then(|caps| caps.get(1).map(|m| m.as_str().to_string()))
}

fn format_count(count_str: Option<&String>) -> String {
    let count: i64 = count_str.and_then(|s| s.parse().ok()).unwrap_or(0);
    if count > 1_000_000 {
        let val = (count as f64 / 1_000_000.0 * 100.0).round() / 100.0;
        format!("{}M", val)
    } else if count > 1_000 {
        let val = (count as f64 / 1_000.0 * 100.0).round() / 100.0;
        format!("{}K", val)
    } else {
        count.to_string()
    }
}

fn unescape_html(text: &str) -> String {
    text.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
}

fn format_date(date_str: &str) -> String {
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(date_str) {
        dt.format("%b %d, %Y").to_string()
    } else {
        date_str.to_string()
    }
}

fn build_video_message(
    title: &str, desc: &str, account: &str, date: &str,
    likes: Option<&String>, views: Option<&String>,
    duration: &str, id: Option<&str>,
) -> String {
    let likes_str = format_count(likes);
    let views_str = format_count(views);
    let (h, m, s) = parse_duration(duration);
    let desc_clean = unescape_html(&desc.replace('\n', " ").replace("  ", " "));
    let title_clean = unescape_html(title);
    let date_formatted = format_date(date);
    let time_str = if !h.is_empty() { format!("{}:{}:{}", h, m, s) } else { format!("{}:{}", m, s) };
    let id_part = if let Some(vid) = id { format!(" · https://youtube.com/watch?v={}", vid) } else { String::new() };
    let desc_part = if !desc_clean.is_empty() { format!(" · \"{}\"", desc_clean) } else { String::new() };

    let message = format!(
        "{} ({}) · {} views · {} · {} ·{}{}{}",
        colors::teal(&title_clean), time_str, views_str, account,
        date_formatted, colors::green(&format!(" 👍 {}", likes_str)), id_part, desc_part,
    );
    if message.len() > 350 {
        message[..346.min(message.len())].to_string() + "...\""
    } else {
        message
    }
}

fn extract_video_fields(json: &serde_json::Value) -> Option<(String, String, String, String, Option<String>, Option<String>, String)> {
    let first = json.get("items")?.as_array()?.first()?;
    let title = first.get("snippet")?.get("title")?.as_str()?.to_string();
    let desc = first.get("snippet").and_then(|s| s.get("description")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let account = first.get("snippet").and_then(|s| s.get("channelTitle")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let date = first.get("snippet").and_then(|s| s.get("publishedAt")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let likes = first.get("statistics").and_then(|s| s.get("likeCount")).and_then(|v| v.as_str()).map(|s| s.to_string());
    let views = first.get("statistics").and_then(|s| s.get("viewCount")).and_then(|v| v.as_str()).map(|s| s.to_string());
    let duration = first.get("contentDetails").and_then(|c| c.get("duration")).and_then(|v| v.as_str()).unwrap_or("PT0S").to_string();
    Some((title, desc, account, date, likes, views, duration))
}

pub async fn handle_youtube_link(
    config: &Config, client: &reqwest::Client, to: &str, message: &str,
    say_fn: &dyn Fn(&str, &str),
) {
    let video_id = match extract_video_id(message) { Some(id) => id, None => return };
    let url = format!("{}?part=statistics,snippet,contentDetails&id={}&key={}",
        config.youtube.videos_url, video_id, config.youtube.api_key);

    if let Ok(r) = client.get(&url).header("Accept-Language", "en-US").header("Accept", "application/json").send().await {
        if let Ok(json) = r.json().await {
            if let Some((title, desc, account, date, likes, views, duration)) = extract_video_fields(&json) {
                let msg = build_video_message(&title, &desc, &account, &date, likes.as_ref(), views.as_ref(), &duration, None);
                say_fn(to, &msg);
            }
        }
    }
}

pub async fn handle_youtube_search(
    config: &Config, client: &reqwest::Client, to: &str, from: &str, query: &str,
    say_fn: &dyn Fn(&str, &str), notice_fn: &dyn Fn(&str, &str),
) {
    if query.is_empty() { return; }
    let search_base = config.youtube.search_url.as_deref().unwrap_or("https://www.googleapis.com/youtube/v3/search");
    let search_url = format!("{}?part=snippet&maxResults=5&q={}&safeSearch=none&type=video&key={}",
        search_base, query, config.youtube.api_key);

    let search_json: serde_json::Value = match client.get(&search_url).header("Accept", "application/json").send().await {
        Ok(r) => r.json().await.unwrap_or_default(),
        Err(e) => { notice_fn(from, &format!("Error searching YouTube: {}", e)); return; }
    };

    let items = search_json.get("items").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if items.is_empty() {
        notice_fn(from, &format!("No YouTube results for '{}'", query));
        return;
    }

    let mut video_id = String::new();
    for item in &items {
        let title = item.get("snippet").and_then(|s| s.get("title")).and_then(|v| v.as_str()).unwrap_or("");
        if title == query {
            video_id = item.get("id").and_then(|i| i.get("videoId")).and_then(|v| v.as_str()).unwrap_or("").to_string();
            break;
        }
    }
    if video_id.is_empty() {
        video_id = items[0].get("id").and_then(|i| i.get("videoId")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    }

    let detail_url = format!("{}?part=statistics,snippet,contentDetails&id={}&key={}",
        config.youtube.videos_url, video_id, config.youtube.api_key);

    if let Ok(r) = client.get(&detail_url).header("Accept", "application/json").send().await {
        if let Ok(json) = r.json().await {
            if let Some((title, desc, account, date, likes, views, duration)) = extract_video_fields(&json) {
                let msg = build_video_message(&title, &desc, &account, &date, likes.as_ref(), views.as_ref(), &duration, Some(&video_id));
                say_fn(to, &msg);
            }
        }
    }
}
