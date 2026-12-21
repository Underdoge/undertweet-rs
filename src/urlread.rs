use regex::Regex;

/// Handle URL reading: extract the <title> from a webpage.
pub async fn handle_url_read(
    client: &reqwest::Client,
    to: &str,
    message: &str,
    say_fn: &dyn Fn(&str, &str),
) {
    // Extract URL from message
    let url = extract_url(message);
    let url = match url { Some(u) => u, None => return };

    // Fetch the page
    let resp = client.get(&url)
        .header("User-Agent", "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36")
        .send().await;

    match resp {
        Ok(r) => {
            let body = r.text().await.unwrap_or_default();
            // Extract <title>...</title>
            let re = Regex::new(r"(?s)<title>(.*?)</title>").unwrap();
            if let Some(caps) = re.captures(&body) {
                if let Some(title) = caps.get(1) {
                    let title_clean = unescape_html(title.as_str().trim());
                    say_fn(to, &format!("Title: {}", title_clean));
                }
            }
        }
        Err(_) => {
            // Silently ignore errors for URL read
        }
    }
}

/// Extract the first URL from a message string.
fn extract_url(message: &str) -> Option<String> {
    let re = Regex::new(r"(https?://(?:www\.)?[-a-zA-Z0-9@:%._\+~#=]{2,256}\.[a-z]{2,6}\b(?:[-a-zA-Z0-9@:%_\+.~#?&//=]*))").unwrap();
    re.captures(message).and_then(|caps| caps.get(0).map(|m| m.as_str().to_string()))
}

/// Check if a message contains a URL (for module gating).
pub fn contains_url(message: &str) -> bool {
    let re = Regex::new(r"(https?://(?:www\.)?[-a-zA-Z0-9@:%._\+~#=]{2,256}\.[a-z]{2,6}\b)").unwrap();
    re.is_match(message)
}

/// Unescape HTML entities.
fn unescape_html(text: &str) -> String {
    text.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
}
