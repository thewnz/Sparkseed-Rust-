import { performance } from 'node:perf_hooks';
import { openStore } from '../desktop/store.mjs';
import { classifyVenueTier, computeAuthorityScore } from '../desktop/venue-tiers.mjs';
import { rankPapersByCriterionHeuristic } from '../desktop/paper-domain-search.mjs';

function percentile(sorted, p) {
  if (!sorted.length) return 0;
  const idx = Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1));
  return sorted[idx];
}

function stats(samples) {
  const sorted = [...samples].sort((a, b) => a - b);
  return {
    p50_ms: Number(percentile(sorted, 50).toFixed(3)),
    p95_ms: Number(percentile(sorted, 95).toFixed(3)),
    min_ms: Number(sorted[0].toFixed(3)),
    max_ms: Number(sorted[sorted.length - 1].toFixed(3)),
  };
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

// Warmup
classifyVenueTier('Nature');
rankPapersByCriterionHeuristic(samplePapers.slice(0, 20), 'multimodal graph reasoning');

const rankTimes = [];
for (let r = 0; r < 10; r++) {
  const t0 = performance.now();
  for (const p of samplePapers) {
    const tier = classifyVenueTier(p.venue);
    computeAuthorityScore(p, tier);
  }
  rankPapersByCriterionHeuristic(samplePapers, 'multimodal graph reasoning');
  rankTimes.push(performance.now() - t0);
}

const storeTimes = [];
const store = openStore(':memory:');
for (let i = 0; i < 500; i++) {
  store.create({
    body: `Synthetic research idea #${i} exploring baseline performance`,
    excerpt: 'Synthetic excerpt',
    paper: `paper-${i % 50}`,
    page: String((i % 12) + 1),
  });
}
for (let r = 0; r < 15; r++) {
  const t0 = performance.now();
  const rows = store.list();
  if (rows.length !== 500) throw new Error(`Unexpected count: ${rows.length}`);
  storeTimes.push(performance.now() - t0);
}

const mem = process.memoryUsage();
console.log(JSON.stringify({
  phase: 'phase-0-baseline',
  node: process.version,
  platform: `${process.platform}-${process.arch}`,
  venue_and_rank_1000_papers: stats(rankTimes),
  sqlite_list_500_ideas: stats(storeTimes),
  memory_mb: {
    rss: Number((mem.rss / 1048576).toFixed(2)),
    heapUsed: Number((mem.heapUsed / 1048576).toFixed(2)),
  },
}, null, 2));
