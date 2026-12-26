//! Academic search normalization, deduplication/merge, and download URL guards.
//!
//! Mirrors the deterministic core of `desktop/paper-search.mjs` without network
//! or third-party crate dependencies.

use std::collections::{HashMap, HashSet};

use crate::security::is_private_host;
use crate::venue::{AuthorityInput, classify_venue_tier, compute_authority_score};

const BLOCKED_PIRATE_MARKERS: &[&str] = &[
    "sci-hub.",
    "libgen.",
    "library.lol.",
    "annas-archive.",
    "z-lib.",
    "zlibrary.",
    "b-ok.",
    "pdfdrive.",
    "1lib.",
];

const TRUSTED_OA_HOSTS: &[&str] = &[
    "arxiv.org",
    "europepmc.org",
    "pmc.ncbi.nlm.nih.gov",
    "doaj.org",
    "biorxiv.org",
    "medrxiv.org",
    "openreview.net",
    "aclanthology.org",
    "proceedings.mlr.press",
    "proceedings.neurips.cc",
    "openaccess.thecvf.com",
    "hal.science",
    "archives-ouvertes.fr",
    "zenodo.org",
    "osf.io",
    "plos.org",
    "frontiersin.org",
    "mdpi.com",
    "biomedcentral.com",
    "elifesciences.org",
    "files.eric.ed.gov",
    "core.ac.uk",
];

fn parse_url_parts(raw: &str) -> Option<(&str, &str)> {
    let trimmed = raw.trim();
    let (scheme, rest) = trimmed.split_once("://")?;
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return None;
    }
    Some((scheme, authority))
}

fn extract_host_lowercase(authority: &str) -> Option<String> {
    if let Some(after_open) = authority.strip_prefix('[') {
        let end = after_open.find(']')?;
        Some(authority[..end + 2].to_ascii_lowercase())
    } else {
        let host = authority.split(':').next()?;
        if host.is_empty() {
            None
        } else {
            Some(host.to_ascii_lowercase())
        }
    }
}

fn is_blocked_pirate_host(host_lower: &str) -> bool {
    BLOCKED_PIRATE_MARKERS
        .iter()
        .any(|marker| host_lower.starts_with(marker) || host_lower.contains(&format!(".{marker}")))
}

fn is_trusted_oa_host(host_lower: &str) -> bool {
    TRUSTED_OA_HOSTS
        .iter()
        .any(|trusted| host_lower == *trusted || host_lower.ends_with(&format!(".{trusted}")))
}

/// Returns true if `value` points to a blocked non-authorized/shadow-library host.
pub fn is_blocked_pirate_url(value: &str) -> bool {
    let Some((_, authority)) = parse_url_parts(value) else {
        return false;
    };
    let host_part = authority.rsplit('@').next().unwrap_or(authority);
    let Some(host) = extract_host_lowercase(host_part) else {
        return false;
    };
    is_blocked_pirate_host(&host)
}

/// Returns true if `value` is an HTTP(S) URL on a trusted open-access host and not blocked.
pub fn is_trusted_oa_pdf_url(value: &str) -> bool {
    let Some((scheme, authority)) = parse_url_parts(value) else {
        return false;
    };
    let scheme_lower = scheme.to_ascii_lowercase();
    if scheme_lower != "http" && scheme_lower != "https" {
        return false;
    }
    let host_part = authority.rsplit('@').next().unwrap_or(authority);
    let Some(host) = extract_host_lowercase(host_part) else {
        return false;
    };
    if is_blocked_pirate_host(&host) {
        return false;
    }
    is_trusted_oa_host(&host)
}

/// Validates a PDF download URL against scheme, credentials, SSRF, and copyright rules.
pub fn validate_download_url(value: &str) -> Result<String, &'static str> {
    let trimmed = value.trim();
    let (scheme, authority) = parse_url_parts(trimmed).ok_or("下载地址无效。")?;
    let scheme_lower = scheme.to_ascii_lowercase();
    if (scheme_lower != "http" && scheme_lower != "https") || authority.contains('@') {
        return Err("下载地址无效。");
    }
    let host = extract_host_lowercase(authority).ok_or("下载地址无效。")?;
    if host == "localhost" || host == "[::1]" || is_private_host(&host) {
        return Err("不能从本机或私网地址下载。");
    }
    if is_blocked_pirate_host(&host) {
        return Err("出于版权合规要求，已拦截该非授权站点。");
    }
    Ok(trimmed.to_string())
}

/// Collapses ASCII/Unicode whitespace and trims both ends.
pub fn normalize_text(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Normalizes a DOI or `https://doi.org/...` URL to lowercase canonical form.
pub fn clean_doi(value: &str) -> String {
    let text = normalize_text(value);
    let lower = text.to_ascii_lowercase();
    let candidate = if let Some(rest) = lower.strip_prefix("https://dx.doi.org/") {
        rest
    } else if let Some(rest) = lower.strip_prefix("http://dx.doi.org/") {
        rest
    } else if let Some(rest) = lower.strip_prefix("https://doi.org/") {
        rest
    } else if let Some(rest) = lower.strip_prefix("http://doi.org/") {
        rest
    } else {
        &lower
    };

    let Some(after_prefix) = candidate.strip_prefix("10.") else {
        return String::new();
    };
    let Some((reg, suffix)) = after_prefix.split_once('/') else {
        return String::new();
    };
    if (4..=9).contains(&reg.len())
        && reg.bytes().all(|b| b.is_ascii_digit())
        && !suffix.is_empty()
        && !suffix.chars().any(char::is_whitespace)
    {
        candidate.to_string()
    } else {
        String::new()
    }
}

/// Normalizes an arXiv identifier or arXiv abs/pdf URL.
pub fn clean_arxiv(value: &str) -> String {
    let text = normalize_text(value);
    if is_modern_arxiv_id(&text) {
        return text;
    }
    let lower = text.to_ascii_lowercase();
    for marker in ["arxiv.org/abs/", "arxiv.org/pdf/"] {
        if let Some(pos) = lower.find(marker) {
            let start = pos + marker.len();
            let raw = &text[start..];
            let end = raw.find(['?', '#']).unwrap_or(raw.len());
            let id = &raw[..end];
            let stripped = id
                .strip_suffix(".pdf")
                .or_else(|| id.strip_suffix(".PDF"))
                .unwrap_or(id);
            if !stripped.is_empty() {
                return stripped.to_string();
            }
        }
    }
    String::new()
}

fn is_modern_arxiv_id(text: &str) -> bool {
    let Some((ym, seq_ver)) = text.split_once('.') else {
        return false;
    };
    if ym.len() != 4 || !ym.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let (seq, ver) = match seq_ver.split_once('v') {
        Some((s, v)) => (s, Some(v)),
        None => (seq_ver, None),
    };
    if !(4..=5).contains(&seq.len()) || !seq.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    match ver {
        Some(v) => !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()),
        None => true,
    }
}

/// Converts a title to the deduplication slug used by `desktop/paper-search.mjs`.
pub fn slug_title(value: &str) -> String {
    let norm = normalize_text(value).to_lowercase();
    let mut out = String::with_capacity(norm.len().min(120));
    let mut prev_dash = false;
    for ch in norm.chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
        if out.chars().count() >= 120 {
            break;
        }
    }
    out
}

/// Normalized academic search record for multi-source deduplication & ranking.
#[derive(Debug, Clone, Default)]
pub struct SearchRow {
    pub title: String,
    pub abstract_text: String,
    pub authors: Vec<String>,
    pub doi: String,
    pub arxiv: String,
    pub venue: String,
    pub venue_tier: String,
    pub venue_tier_label: String,
    pub year: Option<i32>,
    pub url: String,
    pub pdf_url: String,
    pub open_access: bool,
    pub citation_count: Option<u32>,
    pub citation_rate: f64,
    pub impact_factor: f64,
    pub source: String,
    pub sources: Vec<String>,
}

/// Computes the canonical deduplication identity key (`doi:` / `arxiv:` / `title:`).
pub fn identity_key(row: &SearchRow) -> String {
    if !row.doi.is_empty() {
        return format!("doi:{}", row.doi.to_ascii_lowercase());
    }
    if !row.arxiv.is_empty() {
        return format!("arxiv:{}", row.arxiv.to_ascii_lowercase());
    }
    let year_part = row.year.map(|y| y.to_string()).unwrap_or_default();
    format!("title:{}|{}", slug_title(&row.title), year_part)
}

fn dedup_strings(values: impl Iterator<Item = String>, limit: Option<usize>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in values {
        let item = normalize_text(&raw);
        if item.is_empty() || !seen.insert(item.clone()) {
            continue;
        }
        out.push(item);
        if let Some(max) = limit
            && out.len() >= max
        {
            break;
        }
    }
    out
}

fn row_authority(row: &SearchRow) -> u32 {
    let is_web_only = row.source == "网页" && !row.sources.iter().any(|s| s != "网页");
    compute_authority_score(&AuthorityInput {
        venue: &row.venue,
        citation_count: f64::from(row.citation_count.unwrap_or(0)),
        citation_rate: row.citation_rate,
        impact_factor: row.impact_factor,
        has_doi: !row.doi.is_empty(),
        has_arxiv: !row.arxiv.is_empty(),
        is_web_only,
    })
}

/// Deduplicates, complements metadata, preserves trusted OA PDF priority, and
/// sorts search results deterministically by authority, citations, year, and title.
pub fn merge_results(rows: Vec<SearchRow>) -> Vec<SearchRow> {
    let mut found: HashMap<String, SearchRow> = HashMap::new();

    for row in rows {
        let title = normalize_text(&row.title);
        if title.is_empty() {
            continue;
        }
        let venue = normalize_text(&row.venue);
        let tier = classify_venue_tier(&venue);
        let abstract_text: String = normalize_text(&row.abstract_text)
            .chars()
            .take(2400)
            .collect();
        let authors = dedup_strings(row.authors.into_iter(), Some(20));
        let mut source_iter = row.sources;
        if !row.source.is_empty() {
            source_iter.push(row.source.clone());
        }
        let sources = dedup_strings(source_iter.into_iter(), None);

        let item = SearchRow {
            title,
            abstract_text,
            authors,
            doi: row.doi,
            arxiv: row.arxiv,
            venue,
            venue_tier: if !row.venue_tier.is_empty() {
                row.venue_tier
            } else {
                tier.tier.to_string()
            },
            venue_tier_label: if !row.venue_tier_label.is_empty() {
                row.venue_tier_label
            } else {
                tier.label.to_string()
            },
            year: row.year,
            url: row.url,
            pdf_url: row.pdf_url,
            open_access: row.open_access,
            citation_count: row.citation_count,
            citation_rate: row.citation_rate,
            impact_factor: row.impact_factor,
            source: row.source,
            sources,
        };

        let key = identity_key(&item);
        let Some(prev) = found.remove(&key) else {
            found.insert(key, item);
            continue;
        };

        let merged_venue = if !prev.venue.is_empty() {
            prev.venue
        } else {
            item.venue
        };
        let merged_tier = classify_venue_tier(&merged_venue);

        let prev_safe = if !prev.pdf_url.is_empty() && !is_blocked_pirate_url(&prev.pdf_url) {
            prev.pdf_url.as_str()
        } else {
            ""
        };
        let item_safe = if !item.pdf_url.is_empty() && !is_blocked_pirate_url(&item.pdf_url) {
            item.pdf_url.as_str()
        } else {
            ""
        };
        let prev_oa =
            if !prev_safe.is_empty() && (prev.open_access || is_trusted_oa_pdf_url(prev_safe)) {
                prev_safe
            } else {
                ""
            };
        let item_oa =
            if !item_safe.is_empty() && (item.open_access || is_trusted_oa_pdf_url(item_safe)) {
                item_safe
            } else {
                ""
            };
        let merged_open_access = prev.open_access || item.open_access;
        let merged_pdf = if is_trusted_oa_pdf_url(prev_oa) {
            prev_oa.to_string()
        } else if is_trusted_oa_pdf_url(item_oa) {
            item_oa.to_string()
        } else if !prev_oa.is_empty() {
            prev_oa.to_string()
        } else if !item_oa.is_empty() {
            item_oa.to_string()
        } else if !merged_open_access {
            if !prev_safe.is_empty() {
                prev_safe.to_string()
            } else {
                item_safe.to_string()
            }
        } else {
            String::new()
        };

        let merged_cites = prev
            .citation_count
            .unwrap_or(0)
            .max(item.citation_count.unwrap_or(0));
        let merged_sources = dedup_strings(prev.sources.into_iter().chain(item.sources), None);

        let merged = SearchRow {
            title: if !prev.title.is_empty() {
                prev.title
            } else {
                item.title
            },
            abstract_text: if item.abstract_text.len() > prev.abstract_text.len() {
                item.abstract_text
            } else {
                prev.abstract_text
            },
            authors: if !item.authors.is_empty() {
                item.authors
            } else {
                prev.authors
            },
            doi: if !prev.doi.is_empty() {
                prev.doi
            } else {
                item.doi
            },
            arxiv: if !prev.arxiv.is_empty() {
                prev.arxiv
            } else {
                item.arxiv
            },
            venue: merged_venue,
            venue_tier: if !prev.venue_tier.is_empty() {
                prev.venue_tier
            } else if !item.venue_tier.is_empty() {
                item.venue_tier
            } else {
                merged_tier.tier.to_string()
            },
            venue_tier_label: if !prev.venue_tier_label.is_empty() {
                prev.venue_tier_label
            } else if !item.venue_tier_label.is_empty() {
                item.venue_tier_label
            } else {
                merged_tier.label.to_string()
            },
            year: prev.year.or(item.year),
            url: if !prev.url.is_empty() {
                prev.url
            } else {
                item.url
            },
            pdf_url: merged_pdf,
            open_access: merged_open_access,
            citation_count: if merged_cites > 0 {
                Some(merged_cites)
            } else {
                None
            },
            citation_rate: item.citation_rate.max(prev.citation_rate),
            impact_factor: item.impact_factor.max(prev.impact_factor),
            source: if !item.source.is_empty() {
                item.source
            } else {
                prev.source
            },
            sources: merged_sources,
        };
        found.insert(key, merged);
    }

    let mut scored: Vec<(u32, SearchRow)> = found
        .into_values()
        .map(|row| (row_authority(&row), row))
        .collect();
    scored.sort_by(|(auth_a, a), (auth_b, b)| {
        auth_b
            .cmp(auth_a)
            .then_with(|| {
                b.citation_count
                    .unwrap_or(0)
                    .cmp(&a.citation_count.unwrap_or(0))
            })
            .then_with(|| b.year.unwrap_or(0).cmp(&a.year.unwrap_or(0)))
            .then_with(|| a.title.cmp(&b.title))
    });
    scored.into_iter().map(|(_, row)| row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_pirate_hosts_and_private_downloads() {
        assert!(is_blocked_pirate_url("https://sci-hub.se/10.1000/abc"));
        assert!(is_blocked_pirate_url("https://sub.libgen.is/paper.pdf"));
        assert!(!is_blocked_pirate_url(
            "https://arxiv.org/pdf/2401.00001.pdf"
        ));

        assert!(is_trusted_oa_pdf_url(
            "https://arxiv.org/pdf/2401.00001.pdf"
        ));
        assert!(is_trusted_oa_pdf_url(
            "https://files.eric.ed.gov/fulltext/ED1.pdf"
        ));
        assert!(!is_trusted_oa_pdf_url("https://example.com/paper.pdf"));

        assert!(validate_download_url("https://arxiv.org/pdf/2401.00001.pdf").is_ok());
        assert!(validate_download_url("http://127.0.0.1:8080/a.pdf").is_err());
        assert!(validate_download_url("http://localhost/a.pdf").is_err());
        assert!(validate_download_url("https://169.254.169.254/latest").is_err());
        assert!(validate_download_url("https://[::ffff:10.0.0.1]/a.pdf").is_err());
        assert!(validate_download_url("https://sci-hub.st/10.1000/xyz").is_err());
        assert!(validate_download_url("https://user:pass@arxiv.org/a.pdf").is_err());
    }

    #[test]
    fn cleans_doi_and_arxiv_identifiers() {
        assert_eq!(
            clean_doi("https://doi.org/10.1038/NATURE12373"),
            "10.1038/nature12373"
        );
        assert_eq!(
            clean_doi("http://dx.doi.org/10.1145/123456"),
            "10.1145/123456"
        );
        assert_eq!(clean_doi("not-a-doi"), "");

        assert_eq!(clean_arxiv("2401.12345v2"), "2401.12345v2");
        assert_eq!(
            clean_arxiv("https://arxiv.org/pdf/2401.12345.pdf"),
            "2401.12345"
        );
        assert_eq!(
            clean_arxiv("https://arxiv.org/abs/cs/0501001v1"),
            "cs/0501001v1"
        );
    }

    #[test]
    fn merges_duplicates_prefers_trusted_oa_pdf_and_longer_abstract() {
        let rows = vec![
            SearchRow {
                title: "Multimodal Reasoning".to_string(),
                abstract_text: "Short abstract.".to_string(),
                doi: "10.1000/mr2024".to_string(),
                venue: "NeurIPS".to_string(),
                year: Some(2024),
                pdf_url: "https://sci-hub.se/10.1000/mr2024".to_string(),
                open_access: false,
                citation_count: Some(12),
                source: "crossref".to_string(),
                ..Default::default()
            },
            SearchRow {
                title: "Multimodal Reasoning".to_string(),
                abstract_text:
                    "Much longer abstract describing multimodal graph reasoning across datasets."
                        .to_string(),
                doi: "10.1000/mr2024".to_string(),
                year: Some(2024),
                pdf_url: "https://arxiv.org/pdf/2401.00001.pdf".to_string(),
                open_access: true,
                citation_count: Some(45),
                source: "arxiv".to_string(),
                ..Default::default()
            },
        ];

        let merged = merge_results(rows);
        assert_eq!(merged.len(), 1);
        let item = &merged[0];
        assert_eq!(item.pdf_url, "https://arxiv.org/pdf/2401.00001.pdf");
        assert_eq!(item.venue, "NeurIPS");
        assert_eq!(item.venue_tier, "top-conf");
        assert_eq!(item.citation_count, Some(45));
        assert!(item.open_access);
        assert!(item.abstract_text.starts_with("Much longer"));
        assert_eq!(item.sources, vec!["crossref", "arxiv"]);
    }
}
