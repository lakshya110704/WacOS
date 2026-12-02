//! "Search the web for ..." row: builds the URL here so the webview can only ask for a search, never an arbitrary link.

const ENGINE: &str = "https://www.google.com/search?q=";

/// Percent-encodes everything except unreserved characters; spaces become +.
fn encode(q: &str) -> String {
    q.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[tauri::command]
pub fn web_search(query: String) -> Result<(), String> {
    let q: String = query.chars().filter(|c| !c.is_control()).take(200).collect();
    let q = q.trim();
    if q.is_empty() {
        return Err("empty query".into());
    }
    #[cfg(windows)]
    {
        // explorer.exe given a web address opens the Documents folder instead, and cmd's "start" would
        // expand %...% in the encoded text, so use the URL handler the shell itself uses.
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", &format!("{ENGINE}{}", encode(q))])
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = (ENGINE, encode(q));
        Err("Windows only".into())
    }
}

#[cfg(test)]
mod tests {
    use super::encode;

    #[test]
    fn encodes_reserved_characters() {
        assert_eq!(encode("a b"), "a+b");
        assert_eq!(encode("rust & go?"), "rust+%26+go%3F");
        assert_eq!(encode("100%"), "100%25");
        assert_eq!(encode("caf\u{e9}"), "caf%C3%A9");
        assert_eq!(encode("x=1&y=2#z"), "x%3D1%26y%3D2%23z");
    }
}
