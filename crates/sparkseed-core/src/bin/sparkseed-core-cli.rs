//! Minimal zero-dependency CLI for Phase 1–2 benchmarking and parity testing.

use std::env;
use std::time::Instant;

use sparkseed_core::layout::{
    Rect, Segment, count_label_stroke_collisions, count_overlaps, resolve_label_overlaps,
    wrap_flow_node_label,
};
use sparkseed_core::markdown::{
    extract_headings, extract_inline_tags, extract_wiki_links, toggle_checkbox_at_line,
};
use sparkseed_core::ranking::{RankPaper, rank_papers_heuristic};
use sparkseed_core::search::{
    SearchRow, clean_arxiv, clean_doi, is_blocked_pirate_url, is_trusted_oa_pdf_url, merge_results,
    validate_download_url,
};
use sparkseed_core::security::{is_private_host, validate_web_url};
use sparkseed_core::text::{
    escape_svg_text, is_secret_key, strip_thinking_blocks, svg_has_xss_risk,
};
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

fn build_synthetic_search_rows() -> Vec<SearchRow> {
    let sources = [
        "openalex",
        "crossref",
        "semantic",
        "pubmed",
        "europepmc",
        "dblp",
        "doaj",
        "openaire",
        "arxiv",
        "openreview",
        "biorxiv",
        "hal",
        "datacite",
        "zenodo",
        "eric",
        "plos",
        "core",
        "web",
    ];
    let venues = [
        "Nature",
        "NeurIPS",
        "ICLR",
        "CVPR",
        "Bioinformatics",
        "arXiv",
        "Science Advances",
        "Frontiers in Plant Science",
    ];
    (0..1800)
        .map(|i| {
            let group = i % 600;
            let src = sources[i % sources.len()];
            let has_doi = group % 3 != 2;
            let is_oa = i % 2 == 0;
            SearchRow {
                title: format!("Synthetic Multimodal Graph Study {group}"),
                abstract_text: if i % 4 == 0 {
                    "Extended synthetic abstract covering sparse attention, cross-modal grounding, and reproducible benchmarks.".to_string()
                } else {
                    "Short abstract.".to_string()
                },
                authors: vec![format!("Author A{group}"), format!("Author B{}", group % 40)],
                doi: if has_doi {
                    format!("10.1000/sparkseed.{group}")
                } else {
                    String::new()
                },
                arxiv: if !has_doi {
                    format!("2401.{:05}", group)
                } else {
                    String::new()
                },
                venue: venues[group % venues.len()].to_string(),
                year: Some(2018 + (group as i32 % 8)),
                url: format!("https://example.org/paper/{group}"),
                pdf_url: if i % 11 == 0 {
                    format!("https://sci-hub.se/10.1000/sparkseed.{group}")
                } else if is_oa {
                    format!("https://arxiv.org/pdf/2401.{:05}.pdf", group)
                } else {
                    String::new()
                },
                open_access: is_oa,
                citation_count: Some(((i * 13) % 900) as u32),
                source: src.to_string(),
                sources: vec![src.to_string()],
                ..Default::default()
            }
        })
        .collect()
}

fn run_bench_search() {
    let base = build_synthetic_search_rows();
    // Warmup
    let _ = merge_results(base[..60].to_vec());

    let mut samples = Vec::with_capacity(10);
    let mut merged_len = 0usize;
    let mut top_cite = 0u32;
    for _ in 0..10 {
        let input = base.clone();
        let t0 = Instant::now();
        let merged = merge_results(input);
        samples.push(t0.elapsed().as_secs_f64() * 1000.0);
        merged_len = merged.len();
        top_cite = merged.first().and_then(|r| r.citation_count).unwrap_or(0);
    }

    samples.sort_by(f64::total_cmp);
    println!(
        "{{\"phase\":\"phase-2-rust\",\"merge_1800_rows\":{{\"p50_ms\":{:.3},\"p95_ms\":{:.3},\"min_ms\":{:.3},\"max_ms\":{:.3}}},\"merged_count\":{},\"top_citation\":{}}}",
        percentile(&samples, 50.0),
        percentile(&samples, 95.0),
        samples[0],
        samples[samples.len() - 1],
        merged_len,
        top_cite
    );
}

fn run_parity_search() {
    let urls = [
        ("https://arxiv.org/pdf/2401.00001.pdf", true, false, true),
        ("https://sci-hub.se/10.1000/abc", false, true, false),
        ("https://libgen.is/paper.pdf", false, true, false),
        (
            "https://files.eric.ed.gov/fulltext/ED1.pdf",
            true,
            false,
            true,
        ),
        ("http://127.0.0.1:8080/a.pdf", false, false, false),
        ("https://169.254.169.254/latest", false, false, false),
        ("https://[::ffff:127.0.0.1]/a.pdf", false, false, false),
        ("https://user:pass@arxiv.org/a.pdf", false, false, true),
        ("https://example.org/paper.pdf", true, false, false),
    ];

    let mut out = Vec::new();
    for (url, exp_dl, exp_pirate, exp_oa) in urls {
        let dl_ok = validate_download_url(url).is_ok();
        let pirate = is_blocked_pirate_url(url);
        let oa = is_trusted_oa_pdf_url(url);
        if dl_ok != exp_dl || pirate != exp_pirate || oa != exp_oa {
            eprintln!("SEARCH_PARITY_FAIL url={url} dl={dl_ok} pirate={pirate} oa={oa}");
            std::process::exit(1);
        }
        out.push(format!(
            "{{\"url\":\"{url}\",\"downloadOk\":{dl_ok},\"pirate\":{pirate},\"trustedOa\":{oa}}}"
        ));
    }

    if clean_doi("https://doi.org/10.1038/NATURE12373") != "10.1038/nature12373"
        || clean_arxiv("https://arxiv.org/pdf/2401.12345.pdf") != "2401.12345"
    {
        eprintln!("SEARCH_PARITY_FAIL id normalization");
        std::process::exit(1);
    }

    let merged = merge_results(build_synthetic_search_rows());
    let first = &merged[0];
    println!(
        "{{\"urls\":[{}],\"mergedCount\":{},\"topTitle\":\"{}\",\"topVenue\":\"{}\",\"topCitations\":{},\"topSourcesCount\":{}}}",
        out.join(","),
        merged.len(),
        first.title,
        first.venue,
        first.citation_count.unwrap_or(0),
        first.sources.len()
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

fn build_layout_scene() -> (Vec<Rect>, Vec<Segment>) {
    let rects = (0..300)
        .map(|i| Rect {
            x: ((i * 37) % 900) as f64,
            y: ((i * 19) % 520) as f64,
            w: (72 + (i % 4) * 12) as f64,
            h: 18.0,
        })
        .collect();
    let segs = (0..40)
        .map(|i| Segment {
            x1: 0.0,
            y1: ((i * 15) % 600) as f64,
            x2: 1000.0,
            y2: (((i * 23) + 60) % 600) as f64,
        })
        .collect();
    (rects, segs)
}

fn run_bench_layout() {
    let (rects, segs) = build_layout_scene();
    // Warmup
    let _ = count_overlaps(&rects[..30], 0.0);
    let _ = count_label_stroke_collisions(&rects[..30], &segs[..10]);

    let mut samples = Vec::with_capacity(10);
    let mut overlaps = 0usize;
    let mut collisions = 0usize;
    for _ in 0..10 {
        let t0 = Instant::now();
        overlaps = count_overlaps(&rects, 0.0);
        collisions = count_label_stroke_collisions(&rects, &segs);
        samples.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    samples.sort_by(f64::total_cmp);

    let (_, remaining) = resolve_label_overlaps(&rects[..40], 600.0, 2.0, 30);
    println!(
        "{{\"phase\":\"phase-3-rust\",\"geometry_qa_300x40\":{{\"p50_ms\":{:.3},\"p95_ms\":{:.3},\"min_ms\":{:.3},\"max_ms\":{:.3}}},\"overlaps\":{},\"collisions\":{},\"resolved_40_remaining\":{}}}",
        percentile(&samples, 50.0),
        percentile(&samples, 95.0),
        samples[0],
        samples[samples.len() - 1],
        overlaps,
        collisions,
        remaining
    );
}

fn run_parity_layout() {
    let samples = [
        "多模态表征对齐 Multimodal Alignment Pipeline",
        "Sparse Attention with Retrieval-Augmented Synthesis",
        "图推理与跨模态证据核验",
        "Supercalifragilisticexpialidocious",
    ];
    let wrapped: Vec<String> = samples
        .iter()
        .map(|s| {
            let lines: Vec<String> = wrap_flow_node_label(s, 96.0, 12.0)
                .into_iter()
                .map(|l| format!("\"{}\"", l.replace('\\', "\\\\").replace('"', "\\\"")))
                .collect();
            format!("[{}]", lines.join(","))
        })
        .collect();
    let (rects, segs) = build_layout_scene();
    let overlaps = count_overlaps(&rects, 0.0);
    let collisions = count_label_stroke_collisions(&rects, &segs);
    println!(
        "{{\"wrapped\":[{}],\"overlaps\":{overlaps},\"collisions\":{collisions}}}",
        wrapped.join(",")
    );
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn run_bench_text() {
    let mut big_md = String::new();
    for i in 0..120 {
        big_md.push_str(&format!(
            "## Section {i}\nBody referencing [[Paper {}]] and [[实验-{}|Exp {i}]] #topic_{} #112233\n- [ ] Verify baseline metric\n```js\n# comment inside code\n```\n",
            i % 20,
            i % 10,
            i % 8
        ));
    }
    let thinking_blob = format!(
        "<think>{}</think>Clean verified answer with [[Ref A]].",
        "internal reasoning step ".repeat(60)
    );

    // Warmup
    let _ = extract_headings(&big_md);
    let _ = extract_wiki_links(&big_md);
    let _ = strip_thinking_blocks(&thinking_blob);

    let mut samples = Vec::with_capacity(10);
    let mut checksum = 0usize;
    for _ in 0..10 {
        let t0 = Instant::now();
        for _ in 0..20 {
            checksum += extract_headings(&big_md).len();
            checksum += extract_wiki_links(&big_md).len();
            checksum += extract_inline_tags(&big_md).len();
        }
        for _ in 0..200 {
            checksum += strip_thinking_blocks(&thinking_blob).len();
        }
        samples.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    samples.sort_by(f64::total_cmp);

    println!(
        "{{\"phase\":\"phase-4-rust\",\"text_and_markdown_batch\":{{\"p50_ms\":{:.3},\"p95_ms\":{:.3},\"min_ms\":{:.3},\"max_ms\":{:.3}}},\"checksum\":{checksum}}}",
        percentile(&samples, 50.0),
        percentile(&samples, 95.0),
        samples[0],
        samples[samples.len() - 1],
    );
}

fn run_parity_text() {
    let secret_cases = [
        ("apiKey", true),
        ("openaiApiKey", true),
        ("accessToken", true),
        ("clientSecret", true),
        ("password", true),
        ("Authorization", true),
        ("x-api-key", true),
        ("hasKey", false),
        ("hasToken", false),
        ("sortKey", false),
        ("publicKey", false),
        ("keyboard", false),
    ];
    for (k, exp) in secret_cases {
        if is_secret_key(k) != exp {
            eprintln!("TEXT_PARITY_FAIL secret_key={k}");
            std::process::exit(1);
        }
    }
    if !svg_has_xss_risk("<svg><script>alert(1)</script></svg>")
        || escape_svg_text("<a>&\"'</a>") != "&lt;a&gt;&amp;&quot;&apos;&lt;/a&gt;"
    {
        eprintln!("TEXT_PARITY_FAIL svg_xss");
        std::process::exit(1);
    }

    let sample_md = [
        "# Research Overview",
        "See [[Paper A]] and [[paper a|Alias]] plus [[实验记录|Exp]] #research #ff00aa #多模态",
        "```md",
        "# Ignored Code Heading",
        "[[Ignored Link]] #ignored",
        "```",
        "## Experiments ##",
        "- [ ] run bench",
        "* [X] done",
    ]
    .join("\n");

    let headings: Vec<String> = extract_headings(&sample_md)
        .into_iter()
        .map(|h| {
            format!(
                "\"{}\"",
                json_escape(&format!("{}:{}:{}", h.level, h.text, h.line))
            )
        })
        .collect();
    let links: Vec<String> = extract_wiki_links(&sample_md)
        .into_iter()
        .map(|l| format!("\"{}\"", json_escape(&format!("{}|{}", l.target, l.alias))))
        .collect();
    let tags: Vec<String> = extract_inline_tags(&sample_md)
        .into_iter()
        .map(|t| format!("\"{}\"", json_escape(&t)))
        .collect();
    let toggled = json_escape(&toggle_checkbox_at_line(&sample_md, 7));
    let stripped = json_escape(&strip_thinking_blocks(
        "<think>hidden</think><THINKING>chain</THINKING>Final result",
    ));

    println!(
        "{{\"secretKeysChecked\":{},\"headings\":[{}],\"links\":[{}],\"tags\":[{}],\"toggled\":\"{toggled}\",\"stripped\":\"{stripped}\"}}",
        secret_cases.len(),
        headings.join(","),
        links.join(","),
        tags.join(",")
    );
}

fn main() {
    let arg = env::args().nth(1).unwrap_or_else(|| "--bench".to_string());
    match arg.as_str() {
        "--bench" => run_bench(),
        "--bench-search" => run_bench_search(),
        "--bench-layout" => run_bench_layout(),
        "--bench-text" => run_bench_text(),
        "--parity" => run_parity(),
        "--parity-search" => run_parity_search(),
        "--parity-layout" => run_parity_layout(),
        "--parity-text" => run_parity_text(),
        _ => {
            eprintln!(
                "Usage: sparkseed-core-cli [--bench|--bench-search|--bench-layout|--bench-text|--parity|--parity-search|--parity-layout|--parity-text]"
            );
            std::process::exit(2);
        }
    }
}
