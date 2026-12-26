//! Core pure-Rust engine for Sparkseed.
//!
//! Phase 1–4 implement SSRF/path-sandbox security guards, venue tier
//! classification & authority scoring, heuristic relevance ranking,
//! multi-source search normalization/deduplication & download URL guards,
//! scientific figure geometry QA & overlap resolution, secret-key/thinking/SVG
//! text hygiene, and Markdown outline/wikilink/tag/todo parsing.

pub mod layout;
pub mod markdown;
pub mod ranking;
pub mod search;
pub mod security;
pub mod text;
pub mod venue;

/// Returns the crate baseline version synchronized with `package.json`.
pub fn core_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_version_matches_baseline() {
        assert_eq!(core_version(), "0.7.4");
    }
}
