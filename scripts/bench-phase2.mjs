import { execFileSync } from 'node:child_process';
import { performance } from 'node:perf_hooks';
import {
  isBlockedPirateUrl,
  isTrustedOaPdfUrl,
  mergeResults,
  validateDownloadUrl,
} from '../desktop/paper-search.mjs';
import { getRustSearchStatus } from '../desktop/rust-bridge.mjs';

const status = getRustSearchStatus();
if (!status.available) {
  console.error('Rust CLI binary not found. Run cargo build --release --workspace first.');
  process.exit(1);
}

function buildRows() {
  const sources = [
    'openalex', 'crossref', 'semantic', 'pubmed', 'europepmc', 'dblp', 'doaj', 'openaire',
    'arxiv', 'openreview', 'biorxiv', 'hal', 'datacite', 'zenodo', 'eric', 'plos', 'core',
    'web',
  ];
  const venues = [
    'Nature', 'NeurIPS', 'ICLR', 'CVPR', 'Bioinformatics', 'arXiv',
    'Science Advances', 'Frontiers in Plant Science',
  ];
  return Array.from({ length: 1800 }, (_, i) => {
    const group = i % 600;
    const src = sources[i % sources.length];
    const hasDoi = group % 3 !== 2;
    const isOa = i % 2 === 0;
    return {
      title: `Synthetic Multimodal Graph Study ${group}`,
      abstract: i % 4 === 0
        ? 'Extended synthetic abstract covering sparse attention, cross-modal grounding, and reproducible benchmarks.'
        : 'Short abstract.',
      authors: [`Author A${group}`, `Author B${group % 40}`],
      doi: hasDoi ? `10.1000/sparkseed.${group}` : '',
      arxiv: !hasDoi ? `2401.${String(group).padStart(5, '0')}` : '',
      venue: venues[group % venues.length],
      year: 2018 + (group % 8),
      url: `https://example.org/paper/${group}`,
      pdfUrl: i % 11 === 0
        ? `https://sci-hub.se/10.1000/sparkseed.${group}`
        : isOa
          ? `https://arxiv.org/pdf/2401.${String(group).padStart(5, '0')}.pdf`
          : '',
      openAccess: isOa,
      citationCount: (i * 13) % 900,
      source: src,
      sources: [src],
    };
  });
}

// 1. Differential parity check
const rustParity = JSON.parse(execFileSync(status.cliPath, ['--parity-search'], { encoding: 'utf8' }));
for (const entry of rustParity.urls) {
  let jsDownloadOk = true;
  try { validateDownloadUrl(entry.url); } catch { jsDownloadOk = false; }
  const jsPirate = isBlockedPirateUrl(entry.url);
  const jsOa = isTrustedOaPdfUrl(entry.url);
  if (jsDownloadOk !== entry.downloadOk || jsPirate !== entry.pirate || jsOa !== entry.trustedOa) {
    console.error('URL PARITY MISMATCH:', { entry, jsDownloadOk, jsPirate, jsOa });
    process.exit(1);
  }
}

const jsMerged = mergeResults(buildRows());
const jsTop = jsMerged[0];
if (
  jsMerged.length !== rustParity.mergedCount ||
  jsTop.citationCount !== rustParity.topCitations ||
  jsTop.venue !== rustParity.topVenue
) {
  console.error('MERGE PARITY MISMATCH:', {
    js: { count: jsMerged.length, title: jsTop.title, venue: jsTop.venue, citations: jsTop.citationCount },
    rust: rustParity,
  });
  process.exit(1);
}

// 2. Same-input benchmark (1800 rows across 18 sources -> 600 unique papers)
function percentile(sorted, p) {
  const idx = Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1));
  return sorted[idx];
}

const baseRows = buildRows();
mergeResults(baseRows.slice(0, 60));

const jsSamples = [];
for (let r = 0; r < 10; r++) {
  const t0 = performance.now();
  mergeResults(baseRows);
  jsSamples.push(performance.now() - t0);
}
jsSamples.sort((a, b) => a - b);

const rustBench = JSON.parse(execFileSync(status.cliPath, ['--bench-search'], { encoding: 'utf8' }));
const jsP50 = percentile(jsSamples, 50);
const jsP95 = percentile(jsSamples, 95);
const rustP50 = rustBench.merge_1800_rows.p50_ms;
const rustP95 = rustBench.merge_1800_rows.p95_ms;

console.log(JSON.stringify({
  phase: 'phase-2-search-parity-and-bench',
  bridge: status,
  url_parity_checked: rustParity.urls.length,
  merge_parity_count: jsMerged.length,
  parity_mismatches: 0,
  js_merge_1800_rows: {
    p50_ms: Number(jsP50.toFixed(3)),
    p95_ms: Number(jsP95.toFixed(3)),
  },
  rust_merge_1800_rows: rustBench.merge_1800_rows,
  speedup: {
    p50_x: Number((jsP50 / Math.max(rustP50, 0.001)).toFixed(2)),
    p95_x: Number((jsP95 / Math.max(rustP95, 0.001)).toFixed(2)),
  },
}, null, 2));
