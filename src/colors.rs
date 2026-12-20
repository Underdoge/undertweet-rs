/// IRC color formatting utilities.
/// Maps the Node.js `irc-colors` library calls to IRC mIRC color codes.
///
/// IRC color codes: \x03<fg><optional ,bg>
/// We use named colors mapped to their numeric equivalents:
///   teal   = 13 (or use \x03 13)
///   green  = 9
///   red    = 4
///   yellow = 8
///   gray   = 14
///   white  = 0

/// Wrap text in IRC teal color (\x0313).
pub fn teal(text: &str) -> String {
    format!("\x0313{}\x03", text)
}

/// Wrap text in IRC green color (\x0309).
pub fn green(text: &str) -> String {
    format!("\x0309{}\x03", text)
}

/// Wrap text in IRC red color (\x0304).
pub fn red(text: &str) -> String {
    format!("\x0304{}\x03", text)
}

/// Wrap text in IRC yellow color (\x0308).
pub fn yellow(text: &str) -> String {
    format!("\x0308{}\x03", text)
}

/// Wrap text in IRC gray color (\x0314).
pub fn gray(text: &str) -> String {
    format!("\x0314{}\x03", text)
}

/// Wrap text in IRC white/bold.
pub fn white_bold(text: &str) -> String {
    format!("\x02\x0300{}\x03", text)
}

/// Strip all IRC color codes from a string (useful for length checks).
pub fn strip_colors(text: &str) -> String {
    let re = regex::Regex::new(r"\x03\d{1,2}(?:,\d{1,2})?").unwrap();
    re.replace_all(text, "").to_string()
}

/// Format a number with locale-style comma separators (en-US).
pub fn format_number(n: i64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut result = String::with_capacity(s.len() + s.len() / 3);
    for (i, b) in bytes.iter().enumerate().rev() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            result.insert(0, ',');
        }
        result.insert(0, *b as char);
    }
    result
}