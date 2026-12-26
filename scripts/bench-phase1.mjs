import { execFileSync } from 'node:child_process';
import { performance } from 'node:perf_hooks';
import { classifyVenueTier, computeAuthorityScore } from '../desktop/venue-tiers.mjs';
import { rankPapersByCriterionHeuristic } from '../desktop/paper-domain-search.mjs';
import { getRustCoreStatus } from '../desktop/rust-bridge.mjs';

const status = getRustCoreStatus();
if (!status.available) {
  console.error('Rust CLI binary not found. Build with cargo build --release --workspace first.');
  process.exit(1);
}

// 1. Differential parity check: Rust vs JS baseline
const rustParityRaw = execFileSync(status.cliPath, ['--parity'], { encoding: 'utf8' });
const rustParity = JSON.parse(rustParityRaw);
const mismatches = [];
for (const row of rustParity) {
  const jsTier = classifyVenueTier(row.venue);
  const jsScore = computeAuthorityScore({
    venue: row.venue,
    citationCount: 120,
    citationRate: 24,
    impactFactor: 10.5,
    doi: '10.1000/test',
    source: row.venue === '网页' ? '网页' : 'openalex',
    sources: row.venue === '网页' ? ['网页'] : ['openalex'],
  });
  if (
    jsTier.tier !== row.tier ||
    jsTier.label !== row.label ||
    jsTier.weight !== row.weight ||
    jsScore !== row.authority
  ) {
    mismatches.push({ venue: row.venue, js: { ...jsTier, authority: jsScore }, rust: row });
  }
}

if (mismatches.length) {
  console.error('PARITY MISMATCH:', JSON.stringify(mismatches, null, 2));
  process.exit(1);
}

// 2. Same-input benchmark: JS vs Rust
function percentile(sorted, p) {
  const idx = Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1));
  return sorted[idx];
}

const venues = [
  'Nature', 'Science Advances', 'IEEE Transactions on Pattern Analysis and Machine Intelligence',
  'NeurIPS', 'ICLR', 'CVPR', 'Bioinformatics', 'arXiv', 'Frontiers in Plant Science', 'Journal of Machine Learning Research',
];
const samplePapers = Array.from({ length: 1000 }, (_, i) => ({
  id: `paper-${i}`,
  title: `Synthetic Benchmark Paper ${i} on Multimodal Representation and Graph Reasoning`,
  abstract: 'We evaluate sparse attention, retrieval augmented synthesis, and cross-modal alignment across synthetic datasets.',
  venue: venues[i % venues.length],
  year: 2018 + (i % 8),
  citationCount: (i * 17) % 1200,
  isOpenAccess: i % 3 === 0,
}));

classifyVenueTier('Nature');
rankPapersByCriterionHeuristic(samplePapers.slice(0, 20), 'multimodal graph reasoning');

const jsSamples = [];
for (let r = 0; r < 10; r++) {
  const t0 = performance.now();
  for (const p of samplePapers) {
    classifyVenueTier(p.venue);
    computeAuthorityScore(p);
  }
  rankPapersByCriterionHeuristic(samplePapers, 'multimodal graph reasoning');
  jsSamples.push(performance.now() - t0);
}
jsSamples.sort((a, b) => a - b);

const rustBench = JSON.parse(execFileSync(status.cliPath, ['--bench'], { encoding: 'utf8' }));
const jsP50 = percentile(jsSamples, 50);
const jsP95 = percentile(jsSamples, 95);
const rustP50 = rustBench.venue_and_rank_1000_papers.p50_ms;
const rustP95 = rustBench.venue_and_rank_1000_papers.p95_ms;

console.log(JSON.stringify({
  phase: 'phase-1-parity-and-bench',
  bridge: status,
  parity_checked: rustParity.length,
  parity_mismatches: 0,
  js_venue_and_rank_1000: {
    p50_ms: Number(jsP50.toFixed(3)),
    p95_ms: Number(jsP95.toFixed(3)),
  },
  rust_venue_and_rank_1000: rustBench.venue_and_rank_1000_papers,
  speedup: {
    p50_x: Number((jsP50 / Math.max(rustP50, 0.001)).toFixed(2)),
    p95_x: Number((jsP95 / Math.max(rustP95, 0.001)).toFixed(2)),
  },
}, null, 2));
