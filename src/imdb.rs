use crate::colors;
use regex::Regex;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct ImdbItem {
    pub id: Option<String>,
    pub l: Option<String>,
    pub qid: Option<String>,
    pub y: Option<i64>,
    pub s: Option<String>,
    pub rank: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ImdbResponse {
    pub d: Option<Vec<ImdbItem>>,
}

#[derive(Debug, Deserialize)]
pub struct CinemetaResponse {
    pub meta: Option<CinemetaMeta>,
}

#[derive(Debug, Deserialize)]
pub struct CinemetaMeta {
    #[serde(rename = "imdbRating")]
    pub imdb_rating: Option<String>,
}

/// Simple URL encoding for query strings.
fn urlencoding(s: &str) -> String {
    s.chars().map(|c| {
        if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' || c == '~' {
            c.to_string()
        } else {
            format!("%{:02X}", c as u8)
        }
    }).collect()
}

/// Fetch IMDb rating from cinemeta and format as stars.
/// Handle an `.imdb` search command.
pub async fn handle_imdb_search(
    client: &reqwest::Client, to: &str, from: &str, message: &str,
    say_fn: &dyn Fn(&str, &str), notice_fn: &dyn Fn(&str, &str),
) {
    let title_raw = match message.strip_prefix(".imdb ") { Some(t) => t.trim().to_string(), None => return };
    let re_modifiers = Regex::new(r"\s-(?:m|tv|y(?:\s+\d{4})?)\b.*$").unwrap();
    let title = re_modifiers.replace(&title_raw, "").trim().to_string();
    let normalized_title = title.to_lowercase().chars().filter(|c| !matches!(*c as u32, 0x0300..=0x036f)).collect::<String>();
    let movie_only = Regex::new(r"(?:^|\s)-m(?:\s|$)").unwrap().is_match(message);
    let tv_only = Regex::new(r"(?:^|\s)-tv(?:\s|$)").unwrap().is_match(message);
    let year_match = Regex::new(r"(?:^|\s)-y\s+((?:19|20)\d{2})(?:\s|$)").unwrap().captures(message);
    let year: Option<i64> = year_match.and_then(|m| m.get(1).and_then(|g| g.as_str().parse().ok()));
    let slug = normalized_title.replace(' ', "_");
    let suggestion_url = format!("https://v2.sg.media-imdb.com/suggestion/titles/t/{}.json", slug);

    let resp = client.get(&suggestion_url).header("Accept-Language", "en-US").header("User-Agent", "undertweet/3.0").send().await;
    let response: ImdbResponse = match resp {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or(ImdbResponse { d: None }),
        _ => { notice_fn(from, "IMDb search is temporarily unavailable."); return; }
    };

    let mut results: Vec<ImdbItem> = response.d.unwrap_or_default();
    results.retain(|item| {
        if item.id.is_none() || item.l.is_none() { return false; }
        if movie_only && item.qid.as_deref() != Some("movie") { return false; }
        if tv_only && item.qid.as_deref() != Some("tvSeries") && item.qid.as_deref() != Some("tvMiniSeries") { return false; }
        if let Some(y) = year {
            if let Some(item_year) = item.y {
                if item_year != y { return false; }
            }
        }
        true
    });

    results.sort_by(|a, b| {
        let a_title = a.l.as_deref().unwrap_or("").to_lowercase().chars().filter(|c| !matches!(*c as u32, 0x0300..=0x036f)).collect::<String>();
        let b_title = b.l.as_deref().unwrap_or("").to_lowercase().chars().filter(|c| !matches!(*c as u32, 0x0300..=0x036f)).collect::<String>();
        if a_title == normalized_title && b_title != normalized_title { return std::cmp::Ordering::Less; }
        if b_title == normalized_title && a_title != normalized_title { return std::cmp::Ordering::Greater; }
        (a.rank.unwrap_or(0)).cmp(&(b.rank.unwrap_or(0)))
    });

    if results.is_empty() { say_fn(to, &format!("No results for '{}'", title)); return; }

    for item in results.iter().take(3) {
        let result_title = item.l.as_deref().unwrap_or(&title);
        let result_year = item.y.map(|y| format!(" ({})", y)).unwrap_or_default();
        let cast = item.s.as_ref().map(|s| format!(" · {}", s)).unwrap_or_default();
        let url = format!("https://www.imdb.com/title/{}/", item.id.as_deref().unwrap_or(""));
        let content_type = if item.qid.as_deref() == Some("tvSeries") || item.qid.as_deref() == Some("tvMiniSeries") { "series" } else { "movie" };
        let rating_url = format!("https://v3-cinemeta.strem.io/meta/{}/{}.json", content_type, item.id.as_deref().unwrap_or(""));
        let stars = fetch_rating(client, &rating_url).await;
        let out = format!("{}{}{}{} · {}", result_title, result_year, stars, cast, url);
        if out.len() > 350 {
            say_fn(to, &format!("{}{}{}{}", result_title, result_year, stars, cast));
            say_fn(to, &url);
        } else { say_fn(to, &out); }
    }

    if results.len() > 3 {
        let imdb_query = format!("https://www.imdb.com/find/?q={}", urlencoding(&title));
        notice_fn(from, &format!("To view all the results visit: {}", imdb_query));
    }
}
async fn fetch_rating(client: &reqwest::Client, url: &str) -> String {
    println!("fetch_rating: requesting {}", url);
    match client.get(url).header("Accept-Language", "en-US").header("User-Agent", "undertweet/3.0").send().await {
        Ok(r) => {
            println!("fetch_rating: status {}", r.status());
            if r.status().is_success() {
                match r.json::<CinemetaResponse>().await {
                    Ok(data) => {
                        println!("fetch_rating: deserialized meta={:?}", data.meta.is_some());
                        if let Some(meta) = data.meta {
                            println!("fetch_rating: imdb_rating={:?}", meta.imdb_rating);
                            if let Some(rating_str) = meta.imdb_rating {
                                if let Ok(rating) = rating_str.parse::<f64>() {
                                    let filled = (rating / 2.0).round() as usize;
                                    let filled_stars = "★".repeat(filled.min(5));
                                    let empty_stars = "☆".repeat(5 - filled.min(5));
                                    return format!(" · {:.1} {}", rating, colors::yellow(&filled_stars) + &colors::gray(&empty_stars));
                                } else {
                                    println!("fetch_rating: failed to parse rating string '{}'", rating_str);
                                }
                            } else {
                                println!("fetch_rating: imdb_rating was None");
                            }
                        }
                    }
                    Err(e) => {
                        println!("fetch_rating: JSON parse error: {}", e);
                    }
                }
            }
        }
        Err(e) => {
            println!("fetch_rating: request error: {}", e);
        }
    }
    String::new()
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cinemeta_deserialize() {
        let json = r#"{"meta":{"imdbRating":"8.7","name":"The Matrix"}}"#;
        let data: CinemetaResponse = serde_json::from_str(json).unwrap();
        assert!(data.meta.is_some());
        let meta = data.meta.unwrap();
        assert!(meta.imdb_rating.is_some());
        let rating_str = meta.imdb_rating.unwrap();
        assert_eq!(rating_str, "8.7");
        let rating: f64 = rating_str.parse().unwrap();
        assert!((rating - 8.7).abs() < 0.01);
    }
}
