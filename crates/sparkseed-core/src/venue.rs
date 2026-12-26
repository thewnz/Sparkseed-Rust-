//! Academic venue tier classification and authority scoring.
//!
//! Mirrors `desktop/venue-tiers.mjs` (`classifyVenueTier` and
//! `computeAuthorityScore`) for deterministic parity with the JS baseline.

/// Classification tier returned for a journal or conference venue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VenueTier {
    pub tier: &'static str,
    pub label: &'static str,
    pub weight: u32,
}

impl VenueTier {
    pub const NONE: Self = Self {
        tier: "",
        label: "",
        weight: 0,
    };
    pub const TOP_JOURNAL: Self = Self {
        tier: "top-journal",
        label: "顶刊",
        weight: 32,
    };
    pub const TOP_CONF: Self = Self {
        tier: "top-conf",
        label: "顶会",
        weight: 30,
    };
    pub const AUTHORITATIVE: Self = Self {
        tier: "authoritative",
        label: "权威",
        weight: 18,
    };
}

/// Minimal metadata required for `compute_authority_score`.
#[derive(Debug, Clone, Default)]
pub struct AuthorityInput<'a> {
    pub venue: &'a str,
    pub citation_count: f64,
    pub citation_rate: f64,
    pub impact_factor: f64,
    pub has_doi: bool,
    pub has_arxiv: bool,
    pub is_web_only: bool,
}

fn clean_collapse(value: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(value.len().min(max_chars));
    let mut prev_space = true;
    let mut count = 0usize;
    for ch in value.chars() {
        if ch.is_whitespace() {
            if !prev_space && count < max_chars {
                out.push(' ');
                count += 1;
            }
            prev_space = true;
        } else {
            if count >= max_chars {
                break;
            }
            out.push(ch);
            count += 1;
            prev_space = false;
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

fn is_preprint_or_empty(lower: &str) -> bool {
    matches!(
        lower,
        "" | "arxiv" | "biorxiv" | "medrxiv" | "ssrn" | "preprints" | "网页"
    )
}

fn is_word_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn contains_word_ci(haystack_lower: &str, word_lower: &str) -> bool {
    let h = haystack_lower.as_bytes();
    let n = word_lower.as_bytes();
    if n.is_empty() || n.len() > h.len() {
        return false;
    }
    let mut start = 0;
    while let Some(pos) = haystack_lower[start..].find(word_lower) {
        let abs = start + pos;
        let end = abs + n.len();
        let left_ok = abs == 0 || !is_word_char(h[abs - 1]);
        let right_ok = end == h.len() || !is_word_char(h[end]);
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
        if start >= h.len() {
            break;
        }
    }
    false
}

fn is_top_journal(lower: &str) -> bool {
    const EXACT: &[&str] = &[
        "nature",
        "science",
        "cell",
        "pnas",
        "nejm",
        "ieee tpami",
        "ieee tac",
        "ieee tnnls",
        "ieee tip",
        "ieee tsp",
        "ieee tit",
        "ieee tkde",
        "ieee tro",
        "ieee tmi",
        "ieee tgrs",
        "proceedings of the ieee",
        "acm computing surveys",
        "journal of machine learning research",
        "jmlr",
        "artificial intelligence",
        "international journal of computer vision",
        "ijcv",
        "automatica",
        "siam review",
        "physical review letters",
        "reviews of modern physics",
        "chemical reviews",
        "journal of the american chemical society",
        "the plant cell",
        "plant cell",
        "plant physiology",
        "new phytologist",
        "molecular plant",
        "plant biotechnology journal",
        "plant journal",
        "the plant journal",
        "plant phenomics",
        "computers and electronics in agriculture",
        "agricultural systems",
        "field crops research",
        "agronomy for sustainable development",
        "remote sensing of environment",
        "journal of experimental botany",
        "trends in plant science",
        "annual review of plant biology",
        "global change biology",
    ];
    if EXACT.contains(&lower) {
        return true;
    }

    if lower.starts_with("proceedings of the national academy of sciences")
        || lower.starts_with("the lancet")
        || lower.starts_with("new england journal of medicine")
        || lower.starts_with("siam journal on")
        || lower.starts_with("angewandte chemie")
        || lower.starts_with("isprs journal of photogrammetry")
        || contains_word_ci(lower, "lancet") && lower.starts_with("lancet")
        || contains_word_ci(lower, "jama") && lower.starts_with("jama")
        || contains_word_ci(lower, "bmj") && lower.starts_with("bmj")
    {
        return true;
    }

    if let Some(rest) = lower.strip_prefix("nature ") {
        const NATURE_SUB: &[&str] = &[
            "communications",
            "methods",
            "biotechnology",
            "machine intelligence",
            "plants",
            "medicine",
            "physics",
            "chemistry",
            "genetics",
            "neuroscience",
            "materials",
            "energy",
            "food",
            "ecology",
            "sustainability",
            "climate change",
            "microbiology",
            "electronics",
            "computational science",
            "catalysis",
            "photonics",
            "nanotechnology",
        ];
        if NATURE_SUB.iter().any(|s| rest.starts_with(s)) {
            return true;
        }
    }

    if let Some(rest) = lower.strip_prefix("science ") {
        const SCI_SUB: &[&str] = &[
            "advances",
            "robotics",
            "immunology",
            "signaling",
            "translational medicine",
        ];
        if SCI_SUB.iter().any(|s| rest.starts_with(s)) {
            return true;
        }
    }

    if let Some(rest) = lower.strip_prefix("cell ") {
        const CELL_SUB: &[&str] = &[
            "reports",
            "systems",
            "metabolism",
            "stem cell",
            "host",
            "genomics",
            "chemical biology",
        ];
        if CELL_SUB.iter().any(|s| rest.starts_with(s)) {
            return true;
        }
    }

    if let Some(rest) = lower.strip_prefix("ieee transactions on ") {
        const IEEE_SUB: &[&str] = &[
            "pattern analysis",
            "automatic control",
            "neural networks",
            "image processing",
            "signal processing",
            "information theory",
            "cybernetics",
            "knowledge and data engineering",
            "software engineering",
            "robotics",
            "communications",
            "medical imaging",
            "multimedia",
            "fuzzy systems",
            "industrial informatics",
            "geoscience and remote sensing",
            "visualization and computer graphics",
        ];
        if IEEE_SUB.iter().any(|s| rest.starts_with(s)) {
            return true;
        }
    }

    if let Some(rest) = lower.strip_prefix("acm transactions on ") {
        const ACM_SUB: &[&str] = &[
            "graphics",
            "computer systems",
            "database systems",
            "information systems",
            "software engineering",
            "intelligent systems",
            "embedded computing",
            "mathematical software",
        ];
        if ACM_SUB.iter().any(|s| rest.starts_with(s)) {
            return true;
        }
    }

    false
}

fn is_top_conf(lower: &str) -> bool {
    const TERMS: &[&str] = &[
        "neurips",
        "nips",
        "advances in neural information processing systems",
        "icml",
        "international conference on machine learning",
        "iclr",
        "international conference on learning representations",
        "cvpr",
        "computer vision and pattern recognition",
        "iccv",
        "international conference on computer vision",
        "eccv",
        "european conference on computer vision",
        "aaai",
        "association for the advancement of artificial intelligence",
        "ijcai",
        "international joint conference on artificial intelligence",
        "acl",
        "association for computational linguistics",
        "emnlp",
        "empirical methods in natural language processing",
        "naacl",
        "coling",
        "kdd",
        "sigkdd",
        "knowledge discovery and data mining",
        "sigir",
        "www",
        "the web conference",
        "wsdm",
        "icde",
        "vldb",
        "pvldb",
        "sigmod",
        "siggraph",
        "chi",
        "uist",
        "ubicomp",
        "mobicom",
        "sigcomm",
        "nsdi",
        "sosp",
        "osdi",
        "asplos",
        "isca",
        "micro",
        "hpca",
        "icse",
        "fse",
        "ase",
        "issta",
        "ccs",
        "s&p",
        "sp",
        "usenix security",
        "ndss",
        "stoc",
        "focs",
        "soda",
        "popl",
        "pldi",
        "icra",
        "iros",
        "rss",
        "corl",
        "miccai",
    ];
    TERMS.iter().any(|term| contains_word_ci(lower, term))
}

fn is_authoritative(lower: &str) -> bool {
    if contains_word_ci(lower, "ieee transactions")
        || contains_word_ci(lower, "acm transactions")
        || contains_word_ci(lower, "springer nature")
    {
        return true;
    }

    if let Some(pos) = lower.find("journal of") {
        let after = &lower[pos + "journal of".len()..];
        const TOPICS: &[&str] = &[
            "machine learning",
            "artificial intelligence",
            "agricultural",
            "agronomy",
            "control",
            "robotics",
            "optimization",
            "statistical",
            "computational",
        ];
        if TOPICS.iter().any(|t| after.contains(t)) {
            return true;
        }
    }

    const NAMES: &[&str] = &[
        "bioinformatics",
        "nucleic acids research",
        "genome research",
        "genome biology",
        "plos biology",
        "plos computational biology",
        "elife",
        "international journal of forecasting",
        "neural computation",
        "pattern recognition",
        "information sciences",
        "expert systems with applications",
        "knowledge-based systems",
        "applied soft computing",
        "agronomy",
        "horticulture research",
        "food chemistry",
        "postharvest biology and technology",
        "soil biology and biochemistry",
        "european journal of agronomy",
        "precision agriculture",
        "biosystems engineering",
        "frontiers in plant science",
        "interspeech",
        "icassp",
        "cikm",
        "ecml",
        "pkdd",
        "wacv",
        "bmvc",
        "iros",
        "cdc",
        "acc",
    ];
    NAMES.iter().any(|term| contains_word_ci(lower, term))
}

/// Classifies a publication venue into `top-journal`, `top-conf`, `authoritative`, or empty.
pub fn classify_venue_tier(venue: &str) -> VenueTier {
    let cleaned = clean_collapse(venue, 200);
    let lower = cleaned.to_lowercase();
    if is_preprint_or_empty(&lower) {
        return VenueTier::NONE;
    }
    if is_top_journal(&lower) {
        return VenueTier::TOP_JOURNAL;
    }
    if is_top_conf(&lower) {
        return VenueTier::TOP_CONF;
    }
    if is_authoritative(&lower) {
        return VenueTier::AUTHORITATIVE;
    }
    VenueTier::NONE
}

/// Computes the 0–100 authority score matching `desktop/venue-tiers.mjs`.
pub fn compute_authority_score(input: &AuthorityInput<'_>) -> u32 {
    let tier_info = classify_venue_tier(input.venue);
    let cites = if input.citation_count.is_finite() && input.citation_count > 0.0 {
        input.citation_count
    } else {
        0.0
    };
    let rate = if input.citation_rate.is_finite() && input.citation_rate > 0.0 {
        input.citation_rate
    } else {
        0.0
    };
    let impact = if input.impact_factor.is_finite() && input.impact_factor > 0.0 {
        input.impact_factor
    } else {
        0.0
    };

    let cite_score = if cites > 0.0 {
        ((1.0 + cites).log10() * 9.5).min(28.0)
    } else {
        0.0
    };
    let rate_score = if rate > 0.0 {
        ((1.0 + rate).log10() * 10.0).min(18.0)
    } else {
        0.0
    };
    let if_score = if impact > 0.0 {
        ((1.0 + impact).log10() * 16.0).min(22.0)
    } else {
        0.0
    };
    let id_bonus = if input.has_doi {
        4.0
    } else if input.has_arxiv {
        2.0
    } else {
        0.0
    };
    let web_penalty = if input.is_web_only { 10.0 } else { 0.0 };

    let total = (f64::from(tier_info.weight) + cite_score + rate_score + if_score + id_bonus
        - web_penalty)
        .min(100.0);
    // Match JavaScript Math.round (half toward +infinity).
    let rounded = (total + 0.5).floor();
    if rounded <= 0.0 { 0 } else { rounded as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_top_and_authoritative_and_preprints() {
        assert_eq!(classify_venue_tier("Nature"), VenueTier::TOP_JOURNAL);
        assert_eq!(
            classify_venue_tier("Science Advances"),
            VenueTier::TOP_JOURNAL
        );
        assert_eq!(
            classify_venue_tier("IEEE Transactions on Pattern Analysis and Machine Intelligence"),
            VenueTier::TOP_JOURNAL
        );
        assert_eq!(classify_venue_tier("NeurIPS 2024"), VenueTier::TOP_CONF);
        assert_eq!(classify_venue_tier("CVPR"), VenueTier::TOP_CONF);
        assert_eq!(
            classify_venue_tier("Bioinformatics"),
            VenueTier::AUTHORITATIVE
        );
        assert_eq!(
            classify_venue_tier("Frontiers in Plant Science"),
            VenueTier::AUTHORITATIVE
        );
        assert_eq!(classify_venue_tier("arXiv"), VenueTier::NONE);
        assert_eq!(classify_venue_tier("网页"), VenueTier::NONE);
        assert_eq!(classify_venue_tier(""), VenueTier::NONE);
    }

    #[test]
    fn authority_score_clamps_and_penalizes_web_only() {
        let top = compute_authority_score(&AuthorityInput {
            venue: "Nature",
            citation_count: 500.0,
            citation_rate: 100.0,
            impact_factor: 64.0,
            has_doi: true,
            ..Default::default()
        });
        assert!(top > 80 && top <= 100);

        let web = compute_authority_score(&AuthorityInput {
            venue: "网页",
            is_web_only: true,
            ..Default::default()
        });
        assert_eq!(web, 0);
    }
}
