import { execFileSync } from 'node:child_process';
import { performance } from 'node:perf_hooks';
import { stripThinkingBlocks } from '../desktop/agent-harness.mjs';
import {
  extractHeadings,
  extractInlineTags,
  extractWikiLinks,
  toggleCheckboxAtLine,
} from '../src/note-markdown.mjs';
import { getRustCoreStatus } from '../desktop/rust-bridge.mjs';

const status = getRustCoreStatus();
if (!status.available) {
  console.error('Rust CLI binary not found. Run cargo build --release --workspace first.');
  process.exit(1);
}

// 1. Differential parity check
const rustParity = JSON.parse(execFileSync(status.cliPath, ['--parity-text'], { encoding: 'utf8' }));
const sampleMd = [
  '# Research Overview',
  'See [[Paper A]] and [[paper a|Alias]] plus [[实验记录|Exp]] #research #ff00aa #多模态',
  '```md',
  '# Ignored Code Heading',
  '[[Ignored Link]] #ignored',
  '```',
  '## Experiments ##',
  '- [ ] run bench',
  '* [X] done',
].join('\n');

const jsHeadings = extractHeadings(sampleMd).map(h => `${h.level}:${h.text}:${h.line}`);
const jsLinks = extractWikiLinks(sampleMd).map(l => `${l.target}|${l.alias}`);
const jsTags = extractInlineTags(sampleMd);
const jsToggled = toggleCheckboxAtLine(sampleMd, 7);
const jsStripped = stripThinkingBlocks('<think>hidden</think><THINKING>chain</THINKING>Final result');

if (
  JSON.stringify(jsHeadings) !== JSON.stringify(rustParity.headings) ||
  JSON.stringify(jsLinks) !== JSON.stringify(rustParity.links) ||
  JSON.stringify(jsTags) !== JSON.stringify(rustParity.tags) ||
  jsToggled !== rustParity.toggled ||
  jsStripped !== rustParity.stripped
) {
  console.error('PHASE 4 PARITY MISMATCH:', {
    js: { jsHeadings, jsLinks, jsTags, jsStripped },
    rust: rustParity,
  });
  process.exit(1);
}

// 2. Same-input benchmark (big markdown note parsed 30 times x 10 rounds + 200 thinking strips)
const bigMd = Array.from({ length: 120 }, (_, i) => [
  `## Section ${i}`,
  `Body referencing [[Paper ${i % 20}]] and [[实验-${i % 10}|Exp ${i}]] #topic_${i % 8} #112233`,
  '- [ ] Verify baseline metric',
  '```js',
  '# comment inside code',
  '```',
].join('\n')).join('\n');

const thinkingBlob = `<think>${'internal reasoning step '.repeat(60)}</think>Clean verified answer with [[Ref A]].`;

function percentile(sorted, p) {
  const idx = Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1));
  return sorted[idx];
}

// Warmup
extractHeadings(sampleMd);
extractWikiLinks(sampleMd);
stripThinkingBlocks(thinkingBlob);

const jsTimes = [];
for (let r = 0; r < 10; r++) {
  const t0 = performance.now();
  for (let i = 0; i < 20; i++) {
    extractHeadings(bigMd);
    extractWikiLinks(bigMd);
    extractInlineTags(bigMd);
  }
  for (let i = 0; i < 200; i++) {
    stripThinkingBlocks(thinkingBlob);
  }
  jsTimes.push(performance.now() - t0);
}
jsTimes.sort((a, b) => a - b);

const rustBench = JSON.parse(execFileSync(status.cliPath, ['--bench-text'], { encoding: 'utf8' }));
const jsP50 = percentile(jsTimes, 50);
const jsP95 = percentile(jsTimes, 95);
const rustP50 = rustBench.text_and_markdown_batch.p50_ms;
const rustP95 = rustBench.text_and_markdown_batch.p95_ms;

console.log(JSON.stringify({
  phase: 'phase-4-text-markdown-parity-and-bench',
  bridge: status,
  secret_keys_checked: rustParity.secretKeysChecked,
  parity_mismatches: 0,
  js_text_and_markdown_batch: {
    p50_ms: Number(jsP50.toFixed(3)),
    p95_ms: Number(jsP95.toFixed(3)),
  },
  rust_text_and_markdown_batch: rustBench.text_and_markdown_batch,
  speedup: {
    p50_x: Number((jsP50 / Math.max(rustP50, 0.001)).toFixed(2)),
    p95_x: Number((jsP95 / Math.max(rustP95, 0.001)).toFixed(2)),
  },
}, null, 2));
