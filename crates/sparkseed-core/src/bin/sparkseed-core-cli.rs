//! Minimal zero-dependency CLI for Phase 1 benchmarking and parity testing.

use std::env;
use std::time::Instant;

use sparkseed_core::ranking::{RankPaper, rank_papers_heuristic};
use sparkseed_core::security::{is_private_host, validate_web_url};
use sparkseed_core::venue::{AuthorityInput, classify_venue_tier, compute_authority_score};

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((p / 100.0) * sorted.len() as f64).ceil() as isize - 1;
    let clamped = idx.clamp(0, sorted.len() as isize - 1) as usize;
    sorted[clamped]
}

fn run_bench() {
    let venues = [
        "Nature",
        "Science Advances",
        "IEEE Transactions on Pattern Analysis and Machine Intelligence",
        "NeurIPS",
        "ICLR",
        "CVPR",
        "Bioinformatics",
        "arXiv",
        "Frontiers in Plant Science",
        "Journal of Machine Learning Research",
    ];

    let titles: Vec<String> = (0..1000)
        .map(|i| {
            format!(
                "Synthetic Benchmark Paper {i} on Multimodal Representation and Graph Reasoning"
            )
        })
        .collect();
    let ids: Vec<String> = (0..1000).map(|i| format!("paper-{i}")).collect();
    let abstract_text = "We evaluate sparse attention, retrieval augmented synthesis, and cross-modal alignment across synthetic datasets.";

    let papers: Vec<RankPaper<'_>> = (0..1000)
        .map(|i| RankPaper {
            id: &ids[i],
            title: &titles[i],
            abstract_text,
            venue: venues[i % venues.len()],
            relevance_score: None,
            citation_count: ((i * 17) % 1200) as f64,
            citation_rate: 0.0,
            impact_factor: 0.0,
            year: 2018 + (i as i32 % 8),
            open_access: i % 3 == 0,
            has_pdf: false,
            has_venue_tier: false,
        })
        .collect();

    // Warmup
    let _ = classify_venue_tier("Nature");
    let _ = rank_papers_heuristic(&papers[..20], "multimodal graph reasoning");

    let mut samples = Vec::with_capacity(10);
    let mut checksum: u64 = 0;
    for _ in 0..10 {
        let t0 = Instant::now();
        for p in &papers {
            let tier = classify_venue_tier(p.venue);
            let score = compute_authority_score(&AuthorityInput {
                venue: p.venue,
                citation_count: p.citation_count,
                citation_rate: p.citation_rate,
                impact_factor: p.impact_factor,
                has_doi: false,
                has_arxiv: false,
                is_web_only: false,
            });
            checksum = checksum.wrapping_add(u64::from(tier.weight) + u64::from(score));
        }
        let ranked = rank_papers_heuristic(&papers, "multimodal graph reasoning");
        checksum = checksum.wrapping_add(ranked.first().map_or(0, |r| u64::from(r.score)));
        samples.push(t0.elapsed().as_secs_f64() * 1000.0);
    }

    samples.sort_by(f64::total_cmp);
    println!(
        "{{\"phase\":\"phase-1-rust\",\"venue_and_rank_1000_papers\":{{\"p50_ms\":{:.3},\"p95_ms\":{:.3},\"min_ms\":{:.3},\"max_ms\":{:.3}}},\"checksum\":{}}}",
        percentile(&samples, 50.0),
        percentile(&samples, 95.0),
        samples[0],
        samples[samples.len() - 1],
        checksum
    );
}

fn run_parity() {
    let venues = [
        "Nature",
        "Science Advances",
        "Cell Reports",
        "IEEE Transactions on Pattern Analysis and Machine Intelligence",
        "NeurIPS 2024",
        "CVPR",
        "Bioinformatics",
        "Frontiers in Plant Science",
        "arXiv",
        "网页",
        "",
    ];
    let hosts = [
        ("127.0.0.1", true),
        ("10.0.0.5", true),
        ("172.16.0.1", true),
        ("172.32.0.1", false),
        ("100.64.0.1", true),
        ("100.128.0.1", false),
        ("169.254.169.254", true),
        ("::ffff:127.0.0.1", true),
        ("::ffff:7f00:1", true),
        ("::ffff:8.8.8.8", false),
        ("fc00::1", true),
        ("fe80::1", true),
        ("metadata.google.internal", true),
        ("arxiv.org", false),
    ];

    for (host, expected) in hosts {
        let got = is_private_host(host);
        if got != expected {
            eprintln!("PARITY_FAIL host={host} expected={expected} got={got}");
            std::process::exit(1);
        }
    }

    if validate_web_url("https://arxiv.org/abs/2401.00001", true).is_err()
        || validate_web_url("https://[::ffff:127.0.0.1]/", true).is_ok()
    {
        eprintln!("PARITY_FAIL validate_web_url");
        std::process::exit(1);
    }

    let mut items = Vec::new();
    for v in venues {
        let t = classify_venue_tier(v);
        let score = compute_authority_score(&AuthorityInput {
            venue: v,
            citation_count: 120.0,
            citation_rate: 24.0,
            impact_factor: 10.5,
            has_doi: true,
            has_arxiv: false,
            is_web_only: v == "网页",
        });
        items.push(format!(
            "{{\"venue\":\"{v}\",\"tier\":\"{}\",\"label\":\"{}\",\"weight\":{},\"authority\":{}}}",
            t.tier, t.label, t.weight, score
        ));
    }
    println!("[{}]", items.join(","));
}

fn main() {
    let arg = env::args().nth(1).unwrap_or_else(|| "--bench".to_string());
    match arg.as_str() {
        "--bench" => run_bench(),
        "--parity" => run_parity(),
        _ => {
            eprintln!("Usage: sparkseed-core-cli [--bench|--parity]");
            std::process::exit(2);
        }
    }
}
