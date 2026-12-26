//! Markdown outline, wikilink, tag, and todo-checkbox parsing.
//!
//! Mirrors deterministic parsing helpers in `src/note-markdown.mjs` with zero
//! external crate dependencies.

use std::collections::HashSet;

/// Outline heading extracted from a Markdown document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub line: usize,
    pub id: String,
}

/// Wikilink (`[[target]]` or `[[target|alias]]`) extracted from Markdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WikiLink {
    pub target: String,
    pub alias: String,
}

/// Extracts level 1–4 headings outside fenced code blocks.
pub fn extract_headings(md: &str) -> Vec<Heading> {
    let mut headings = Vec::new();
    let mut in_code = false;

    for (line_idx, line) in md.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        let hashes = line.bytes().take_while(|&b| b == b'#').count();
        if (1..=4).contains(&hashes) {
            let rest = &line[hashes..];
            if let Some(after_ws) = rest.strip_prefix(' ').or_else(|| rest.strip_prefix('\t')) {
                let text = after_ws.trim().trim_end_matches('#').trim();
                if !text.is_empty() {
                    headings.push(Heading {
                        level: hashes as u8,
                        text: text.to_string(),
                        line: line_idx,
                        id: format!("md-h-{line_idx}"),
                    });
                }
            }
        }
    }

    headings
}

fn strip_fenced_code_blocks(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    let mut rest = md;
    while let Some(open) = rest.find("```") {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 3..];
        if let Some(close) = after_open.find("```") {
            rest = &after_open[close + 3..];
        } else {
            out.push_str(&rest[open..]);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

/// Extracts unique `[[target]]` and `[[target|alias]]` wikilinks outside code blocks.
pub fn extract_wiki_links(md: &str) -> Vec<WikiLink> {
    let text = strip_fenced_code_blocks(md);
    let mut links = Vec::new();
    let mut seen = HashSet::new();
    let mut rest = text.as_str();

    while let Some(open) = rest.find("[[") {
        let after_open = &rest[open + 2..];
        let Some(close) = after_open.find("]]") else {
            break;
        };
        let inner = &after_open[..close];
        rest = &after_open[close + 2..];

        let (raw_target, raw_alias) = match inner.split_once('|') {
            Some((t, a)) => (t, a),
            None => (inner, ""),
        };
        let target = raw_target.trim();
        let alias = raw_alias.trim();
        if target.is_empty() {
            continue;
        }
        let key = target.to_lowercase();
        if seen.insert(key) {
            links.push(WikiLink {
                target: target.to_string(),
                alias: if alias.is_empty() {
                    target.to_string()
                } else {
                    alias.to_string()
                },
            });
        }
    }

    links
}

/// Extracts unique inline `#tag` labels (ignoring hex colors and code blocks).
pub fn extract_inline_tags(md: &str) -> Vec<String> {
    let without_fences = strip_fenced_code_blocks(md);
    let mut stripped = String::with_capacity(without_fences.len());
    let mut in_inline = false;
    for ch in without_fences.chars() {
        if ch == '`' {
            in_inline = !in_inline;
            continue;
        }
        if !in_inline {
            stripped.push(ch);
        }
    }

    let chars: Vec<char> = stripped.chars().collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for i in 0..chars.len() {
        if chars[i] != '#' {
            continue;
        }
        let prev_ok = i == 0 || chars[i - 1].is_whitespace() || matches!(chars[i - 1], '(' | '（');
        if !prev_ok {
            continue;
        }
        let mut j = i + 1;
        while j < chars.len()
            && (chars[j].is_alphanumeric() || matches!(chars[j], '_' | '/' | '-'))
            && j - (i + 1) < 28
        {
            j += 1;
        }
        if j == i + 1 {
            continue;
        }
        let candidate: String = chars[i + 1..j].iter().collect();
        let is_hex =
            (3..=8).contains(&candidate.len()) && candidate.bytes().all(|b| b.is_ascii_hexdigit());
        if is_hex {
            continue;
        }
        if seen.insert(candidate.clone()) {
            out.push(candidate);
        }
    }

    out
}

/// Toggles `- [ ]` <-> `- [x]` (also `*` / `+`) at `line_index`, preserving indentation.
pub fn toggle_checkbox_at_line(md: &str, line_index: usize) -> String {
    let mut lines: Vec<String> = md
        .split('\n')
        .map(|s| s.strip_suffix('\r').unwrap_or(s).to_string())
        .collect();
    if line_index >= lines.len() {
        return md.to_string();
    }
    let line = &lines[line_index];
    let trimmed = line.trim_start();
    let indent_len = line.len() - trimmed.len();
    let indent = &line[..indent_len];

    if let Some(marker) = trimmed.chars().next()
        && matches!(marker, '-' | '*' | '+')
    {
        let after_marker = &trimmed[1..];
        let ws_len = after_marker
            .bytes()
            .take_while(u8::is_ascii_whitespace)
            .count();
        if ws_len > 0 {
            let prefix = &after_marker[..ws_len];
            let body = &after_marker[ws_len..];
            if let Some(rest) = body.strip_prefix("[ ]") {
                lines[line_index] = format!("{indent}{marker}{prefix}[x]{rest}");
            } else if let Some(rest) = body
                .strip_prefix("[x]")
                .or_else(|| body.strip_prefix("[X]"))
            {
                lines[line_index] = format!("{indent}{marker}{prefix}[ ]{rest}");
            }
        }
    }

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_headings_outside_code_fences() {
        let md =
            "# Title\n```md\n# Not a heading\n```\n## Section A ##\n### Sub B\n##### Too Deep\n";
        let headings = extract_headings(md);
        assert_eq!(headings.len(), 3);
        assert_eq!(headings[0].level, 1);
        assert_eq!(headings[0].text, "Title");
        assert_eq!(headings[1].level, 2);
        assert_eq!(headings[1].text, "Section A");
        assert_eq!(headings[2].level, 3);
        assert_eq!(headings[2].text, "Sub B");
    }

    #[test]
    fn extracts_wikilinks_and_tags_and_toggles_todos() {
        let md = "See [[Paper A]] and [[paper a|Alias]] plus [[实验记录|Exp]] #research #ff00aa #多模态\n- [ ] run bench\n* [X] done\n";
        let links = extract_wiki_links(md);
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].target, "Paper A");
        assert_eq!(links[1].target, "实验记录");
        assert_eq!(links[1].alias, "Exp");

        let tags = extract_inline_tags(md);
        assert_eq!(tags, vec!["research", "多模态"]);

        let toggled = toggle_checkbox_at_line(md, 1);
        assert!(toggled.contains("- [x] run bench"));
        let toggled_back = toggle_checkbox_at_line(&toggled, 2);
        assert!(toggled_back.contains("* [ ] done"));
    }
}
