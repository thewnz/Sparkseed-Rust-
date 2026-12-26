//! Heuristic relevance scoring and token extraction.
//!
//! Mirrors the core deterministic logic from `desktop/paper-domain-search.mjs`.

use std::collections::HashSet;

const STOP_WORDS: &[&str] = &[
    "the", "and", "for", "with", "from", "that", "this", "into", "via", "using", "based", "over",
    "under", "about", "study", "paper", "papers", "research", "analysis", "method", "methods",
    "approach", "review", "survey", "novel", "deep", "learning", "model", "models", "system",
    "systems", "data", "new", "研究", "论文", "关于", "相关", "方法", "基于", "模型", "系统",
    "分析", "综述", "应用", "的", "与", "和", "及", "在", "中", "对",
];

/// Returns true if the input contains any CJK Unified Ideograph (`U+4E00..=U+9FFF`).
pub fn is_cjk_query(text: &str) -> bool {
    text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

/// Extracts up to 24 unique lowercase tokens (ASCII alphanumeric or CJK runs of length >= 2).
pub fn extract_tokens(text: &str) -> Vec<String> {
    let source: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(400)
        .collect::<String>()
        .to_lowercase();

    if source.is_empty() {
        return Vec::new();
    }

    let chars: Vec<char> = source.chars().collect();
    let mut i = 0;
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    while i < chars.len() && out.len() < 24 {
        let ch = chars[i];
        if ch.is_ascii_alphanumeric() {
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || matches!(chars[i], '+' | '.' | '-'))
            {
                i += 1;
            }
            let tok: String = chars[start..i].iter().collect();
            if tok.chars().count() >= 2 && !is_stop_word(&tok) && seen.insert(tok.clone()) {
                out.push(tok);
            }
        } else if ('\u{4e00}'..='\u{9fff}').contains(&ch) {
            let start = i;
            i += 1;
            while i < chars.len() && ('\u{4e00}'..='\u{9fff}').contains(&chars[i]) {
                i += 1;
            }
            let tok: String = chars[start..i].iter().collect();
            if tok.chars().count() >= 2 && !is_stop_word(&tok) && seen.insert(tok.clone()) {
                out.push(tok);
            }
        } else {
            i += 1;
        }
    }

    out
}

fn is_stop_word(token: &str) -> bool {
    STOP_WORDS.contains(&token)
}

fn is_short_ascii_term(needle: &str) -> bool {
    needle.len() <= 4
        && needle
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'))
}

fn count_term_hits(haystack_lower: &str, term: &str) -> bool {
    let needle = term.trim().to_lowercase();
    if haystack_lower.is_empty() || needle.is_empty() {
        return false;
    }
    if is_short_ascii_term(&needle) {
        let h = haystack_lower.as_bytes();
        let n = needle.as_bytes();
        let mut start = 0;
        while let Some(pos) = haystack_lower[start..].find(&needle) {
            let abs = start + pos;
            let end = abs + n.len();
            let left_ok = abs == 0 || !h[abs - 1].is_ascii_alphanumeric();
            let right_ok = end == h.len() || !h[end].is_ascii_alphanumeric();
            if left_ok && right_ok {
                return true;
            }
            start = abs + 1;
            if start >= h.len() {
                break;
            }
        }
        false
    } else {
        haystack_lower.contains(&needle)
    }
}

/// Paper input fields for heuristic relevance scoring.
#[derive(Debug, Clone, Default)]
pub struct RankPaper<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub abstract_text: &'a str,
    pub venue: &'a str,
    pub relevance_score: Option<f64>,
    pub citation_count: f64,
    pub citation_rate: f64,
    pub impact_factor: f64,
    pub year: i32,
    pub open_access: bool,
    pub has_pdf: bool,
    pub has_venue_tier: bool,
}

/// Domain query plan matching `computeRelevanceScore` in JS.
#[derive(Debug, Clone, Default)]
pub struct DomainPlan<'a> {
    pub core_terms: &'a [&'a str],
    pub sub_topics: &'a [&'a str],
    pub expanded_queries: &'a [&'a str],
    pub exclude_terms: &'a [&'a str],
    pub venue_hints: &'a [&'a str],
}

/// Relevance scoring result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelevanceResult {
    pub score: u32,
    pub matched_terms: Vec<String>,
}

/// Computes relevance score (0–100) matching `desktop/paper-domain-search.mjs`.
pub fn compute_relevance_score(
    paper: &RankPaper<'_>,
    plan: &DomainPlan<'_>,
    original_query: &str,
) -> RelevanceResult {
    let title = paper.title.to_lowercase();
    let abstract_text = paper.abstract_text.to_lowercase();
    let venue = paper.venue.to_lowercase();
    let combined = format!("{title} {abstract_text}");

    let mut core_pool: Vec<String> = Vec::new();
    let mut core_seen = HashSet::new();
    for raw in plan
        .core_terms
        .iter()
        .copied()
        .map(str::to_string)
        .chain(extract_tokens(original_query))
    {
        let trimmed = raw.trim().chars().take(60).collect::<String>();
        if !trimmed.is_empty() && core_seen.insert(trimmed.to_lowercase()) {
            core_pool.push(trimmed);
            if core_pool.len() >= 10 {
                break;
            }
        }
    }

    let mut expanded_tokens: Vec<String> = Vec::new();
    let mut exp_seen = HashSet::new();
    for q in plan.expanded_queries {
        for tok in extract_tokens(q) {
            if exp_seen.insert(tok.to_lowercase()) {
                expanded_tokens.push(tok);
                if expanded_tokens.len() >= 10 {
                    break;
                }
            }
        }
        if expanded_tokens.len() >= 10 {
            break;
        }
    }

    if core_pool.is_empty() && expanded_tokens.is_empty() {
        return RelevanceResult {
            score: 50,
            matched_terms: Vec::new(),
        };
    }

    let mut matched = Vec::new();
    let mut seen_match = HashSet::new();
    let mut record = |term: &str| {
        if matched.len() < 5 && seen_match.insert(term.to_lowercase()) {
            matched.push(term.to_string());
        }
    };

    let mut weighted_hits = 0.0_f64;
    let mut max_possible = 0.0_f64;

    for term in &core_pool {
        max_possible += 10.0;
        if count_term_hits(&title, term) {
            weighted_hits += 10.0;
            record(term);
        } else if count_term_hits(&abstract_text, term) {
            weighted_hits += 6.0;
            record(term);
        }
    }

    for term in &expanded_tokens {
        if core_seen.contains(&term.to_lowercase()) {
            continue;
        }
        max_possible += 4.0;
        if count_term_hits(&title, term) {
            weighted_hits += 4.0;
            record(term);
        } else if count_term_hits(&abstract_text, term) {
            weighted_hits += 2.5;
        }
    }

    let mut bonus = 0.0_f64;
    for term in plan.sub_topics.iter().take(6) {
        if count_term_hits(&title, term) {
            bonus += 5.0;
            record(term);
        } else if count_term_hits(&abstract_text, term) {
            bonus += 2.5;
        }
    }

    for hint in plan.venue_hints.iter().take(6) {
        if count_term_hits(&venue, hint) {
            bonus += 6.0;
            break;
        }
    }

    let exact = original_query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(100)
        .collect::<String>()
        .to_lowercase();
    if exact.chars().count() >= 4 {
        if title.contains(&exact) {
            bonus += 12.0;
        } else if abstract_text.contains(&exact) {
            bonus += 6.0;
        }
    }

    let mut penalty = 0.0_f64;
    for bad in plan.exclude_terms.iter().take(6) {
        if count_term_hits(&title, bad) {
            penalty += 20.0;
        } else if count_term_hits(&combined, bad) {
            penalty += 8.0;
        }
    }

    let ratio = if max_possible > 0.0 {
        weighted_hits / max_possible
    } else {
        0.4
    };
    let raw = ratio.min(1.0).powf(0.72) * 86.0 + bonus - penalty;
    let rounded = (raw + 0.5).floor();
    let score = rounded.clamp(0.0, 100.0) as u32;

    RelevanceResult {
        score,
        matched_terms: matched,
    }
}

/// Output item for heuristic reranking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankedItem {
    pub id: String,
    pub score: u32,
}

/// Fast heuristic reranking over a slice of papers (used for benchmarking and Phase 1 parity).
pub fn rank_papers_heuristic(papers: &[RankPaper<'_>], criterion: &str) -> Vec<RankedItem> {
    let extra_tokens = extract_tokens(criterion);
    let mut ranked: Vec<RankedItem> = papers
        .iter()
        .map(|paper| {
            let mut score = paper.relevance_score.unwrap_or(50.0);
            let title = paper.title.to_lowercase();
            let abstract_text = paper.abstract_text.to_lowercase();
            for tok in &extra_tokens {
                if count_term_hits(&title, tok) {
                    score += 10.0;
                } else if count_term_hits(&abstract_text, tok) {
                    score += 5.0;
                }
            }
            if paper.open_access || paper.has_pdf {
                score += 2.0;
            }
            if paper.has_venue_tier {
                score += 3.0;
            }
            let clamped = (score + 0.5).floor().clamp(0.0, 100.0) as u32;
            RankedItem {
                id: paper.id.to_string(),
                score: clamped,
            }
        })
        .collect();
    ranked.sort_by_key(|a| std::cmp::Reverse(a.score));
    ranked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_cjk_and_extracts_tokens() {
        assert!(is_cjk_query("多模态 图推理"));
        assert!(!is_cjk_query("multimodal graph reasoning"));
        let tokens = extract_tokens("The deep learning model for multimodal graph reasoning");
        assert!(tokens.contains(&"multimodal".to_string()));
        assert!(tokens.contains(&"graph".to_string()));
        assert!(tokens.contains(&"reasoning".to_string()));
        assert!(!tokens.contains(&"the".to_string()));
        assert!(!tokens.contains(&"deep".to_string()));
    }

    #[test]
    fn relevance_score_rewards_title_and_penalizes_exclusions() {
        let paper = RankPaper {
            id: "p1",
            title: "Multimodal Graph Reasoning for Robotics",
            abstract_text: "Sparse attention improves planning.",
            venue: "NeurIPS",
            ..Default::default()
        };
        let plan = DomainPlan {
            core_terms: &["multimodal", "graph"],
            venue_hints: &["neurips"],
            ..Default::default()
        };
        let res = compute_relevance_score(&paper, &plan, "multimodal graph");
        assert!(res.score >= 90);

        let excluded = DomainPlan {
            core_terms: &["multimodal", "graph"],
            exclude_terms: &["robotics"],
            ..Default::default()
        };
        let res_penalized = compute_relevance_score(&paper, &excluded, "multimodal graph");
        assert!(res_penalized.score < res.score);
    }
}
