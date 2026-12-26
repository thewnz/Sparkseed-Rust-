//! Text hygiene, secret key detection, reasoning-tag stripping, and SVG XSS guards.
//!
//! Mirrors deterministic rules from `desktop/app-control-tools.mjs`,
//! `desktop/agent-harness.mjs`, and `desktop/figure-quality.mjs`.

/// Returns true if a configuration/object key represents a sensitive credential
/// that must be scrubbed before returning to an Agent or logs.
pub fn is_secret_key(key: &str) -> bool {
    let lower = key.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }

    const NON_SECRET_EXACT: &[&str] = &[
        "haskey",
        "hastoken",
        "keyboard",
        "keybinding",
        "keybindings",
        "hotkey",
        "hotkeys",
        "publickey",
        "primarykey",
        "sortkey",
        "groupkey",
        "shortcutkey",
        "cachekey",
        "workkey",
        "sourcekey",
    ];
    if NON_SECRET_EXACT.contains(&lower.as_str()) {
        return false;
    }

    const SECRET_EXACT: &[&str] = &[
        "key",
        "apikey",
        "api_key",
        "api-key",
        "accesstoken",
        "access_token",
        "access-token",
        "refreshtoken",
        "refresh_token",
        "refresh-token",
        "clientsecret",
        "client_secret",
        "client-secret",
        "token",
        "secret",
        "password",
        "authorization",
        "cookie",
        "credential",
        "bearer",
        "x-api-key",
    ];
    if SECRET_EXACT.contains(&lower.as_str()) {
        return true;
    }

    const SECRET_SUFFIXES: &[&str] = &["apikey", "key", "token", "secret", "password"];
    SECRET_SUFFIXES.iter().any(|suffix| lower.ends_with(suffix))
}

/// Strips `<think>...</think>`, `<thinking>...</thinking>` (case-insensitive),
/// and any orphaned leading prefix ending with `</think>` or `</thinking>`.
pub fn strip_thinking_blocks(raw: &str) -> String {
    let mut cur = raw.to_string();

    loop {
        let lower = cur.to_ascii_lowercase();
        let start = find_open_think_tag(&lower);
        let Some((open_idx, open_len)) = start else {
            break;
        };
        let after_open = &lower[open_idx + open_len..];
        let Some((close_rel, close_len)) = find_close_think_tag(after_open) else {
            break;
        };
        let end_idx = open_idx + open_len + close_rel + close_len;
        cur.replace_range(open_idx..end_idx, "");
    }

    let lower = cur.to_ascii_lowercase();
    if let Some((close_idx, close_len)) = find_last_close_think_tag(&lower) {
        cur.drain(..close_idx + close_len);
    }

    cur.trim().to_string()
}

fn find_open_think_tag(lower: &str) -> Option<(usize, usize)> {
    const TAGS: &[&str] = &["<thinking>", "<think>"];
    let mut best: Option<(usize, usize)> = None;
    for tag in TAGS {
        if let Some(pos) = lower.find(tag) {
            match best {
                None => best = Some((pos, tag.len())),
                Some((best_pos, _)) if pos < best_pos => best = Some((pos, tag.len())),
                _ => {}
            }
        }
    }
    best
}

fn find_close_think_tag(lower: &str) -> Option<(usize, usize)> {
    const TAGS: &[&str] = &["</thinking>", "</think>"];
    let mut best: Option<(usize, usize)> = None;
    for tag in TAGS {
        if let Some(pos) = lower.find(tag) {
            match best {
                None => best = Some((pos, tag.len())),
                Some((best_pos, _)) if pos < best_pos => best = Some((pos, tag.len())),
                _ => {}
            }
        }
    }
    best
}

fn find_last_close_think_tag(lower: &str) -> Option<(usize, usize)> {
    const TAGS: &[&str] = &["</thinking>", "</think>"];
    let mut best: Option<(usize, usize)> = None;
    for tag in TAGS {
        if let Some(pos) = lower.rfind(tag) {
            match best {
                None => best = Some((pos, tag.len())),
                Some((best_pos, _)) if pos > best_pos => best = Some((pos, tag.len())),
                _ => {}
            }
        }
    }
    best
}

/// Escapes untrusted text for safe insertion into SVG / XML elements and attributes.
pub fn escape_svg_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Returns true if an SVG fragment contains potentially executable script tags,
/// `foreignObject`, event-handler attributes (`on*=`), or `javascript:` URIs.
pub fn svg_has_xss_risk(svg: &str) -> bool {
    let lower = svg.to_ascii_lowercase();
    if lower.contains("<script")
        || lower.contains("<foreignobject")
        || lower.contains("javascript:")
    {
        return true;
    }
    // Scan for inline event handler attributes such as ` onload=` / ` onclick=`
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i].is_ascii_whitespace() && bytes[i + 1] == b'o' && bytes[i + 2] == b'n' {
            let mut j = i + 3;
            while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                j += 1;
            }
            if j > i + 3 {
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'=' {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_key_detection_matches_js_rules() {
        assert!(is_secret_key("apiKey"));
        assert!(is_secret_key("api_key"));
        assert!(is_secret_key("openaiApiKey"));
        assert!(is_secret_key("accessToken"));
        assert!(is_secret_key("clientSecret"));
        assert!(is_secret_key("password"));
        assert!(is_secret_key("Authorization"));
        assert!(is_secret_key("x-api-key"));
        assert!(is_secret_key("customToken"));

        assert!(!is_secret_key("hasKey"));
        assert!(!is_secret_key("hasToken"));
        assert!(!is_secret_key("sortKey"));
        assert!(!is_secret_key("publicKey"));
        assert!(!is_secret_key("keyboard"));
        assert!(!is_secret_key("hotkeys"));
        assert!(!is_secret_key("title"));
    }

    #[test]
    fn strips_think_and_thinking_and_orphan_prefixes() {
        assert_eq!(
            strip_thinking_blocks("<think>secret chain</think>Final answer"),
            "Final answer"
        );
        assert_eq!(
            strip_thinking_blocks("<THINKING>step 1\nstep 2</THINKING>\nResult"),
            "Result"
        );
        assert_eq!(
            strip_thinking_blocks("unclosed reasoning</think>Clean output"),
            "Clean output"
        );
        assert_eq!(strip_thinking_blocks("  Plain reply  "), "Plain reply");
    }

    #[test]
    fn escapes_and_detects_svg_xss() {
        assert_eq!(
            escape_svg_text("<script>alert(\"x\" & 'y')</script>"),
            "&lt;script&gt;alert(&quot;x&quot; &amp; &apos;y&apos;)&lt;/script&gt;"
        );
        assert!(svg_has_xss_risk("<svg><script>alert(1)</script></svg>"));
        assert!(svg_has_xss_risk("<svg onload=\"alert(1)\"></svg>"));
        assert!(svg_has_xss_risk(
            "<svg><a href=\"javascript:void(0)\"></a></svg>"
        ));
        assert!(svg_has_xss_risk(
            "<svg><foreignObject></foreignObject></svg>"
        ));
        assert!(!svg_has_xss_risk(
            "<svg width=\"400\" height=\"200\"><rect x=\"0\" y=\"0\" width=\"100\" height=\"50\"/><text>Action one</text></svg>"
        ));
    }
}
