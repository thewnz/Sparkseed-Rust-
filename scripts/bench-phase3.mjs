import { execFileSync } from 'node:child_process';
import { performance } from 'node:perf_hooks';
import { wrapFlowNodeLabel } from '../desktop/flow-layout.mjs';
import { getRustFigureStatus } from '../desktop/rust-bridge.mjs';

const status = getRustFigureStatus();
if (!status.available) {
  console.error('Rust CLI binary not found. Run cargo build --release --workspace first.');
  process.exit(1);
}

// 1. Differential parity check for wrapFlowNodeLabel
const samples = [
  '多模态表征对齐 Multimodal Alignment Pipeline',
  'Sparse Attention with Retrieval-Augmented Synthesis',
  '图推理与跨模态证据核验',
  'Supercalifragilisticexpialidocious',
];
const rustParity = JSON.parse(execFileSync(status.cliPath, ['--parity-layout'], { encoding: 'utf8' }));
for (let i = 0; i < samples.length; i++) {
  const jsLines = wrapFlowNodeLabel(samples[i], 96, 12);
  const rustLines = rustParity.wrapped[i];
  if (JSON.stringify(jsLines) !== JSON.stringify(rustLines)) {
    console.error('WRAP PARITY MISMATCH:', { sample: samples[i], jsLines, rustLines });
    process.exit(1);
  }
}

// 2. Same-input geometry QA benchmark (300 label boxes x 40 stroke segments, 10 rounds)
function buildRects() {
  return Array.from({ length: 300 }, (_, i) => ({
    x: (i * 37) % 900,
    y: (i * 19) % 520,
    w: 72 + (i % 4) * 12,
    h: 18,
  }));
}
function buildSegments() {
  return Array.from({ length: 40 }, (_, i) => ({
    x1: 0,
    y1: (i * 15) % 600,
    x2: 1000,
    y2: ((i * 23) + 60) % 600,
  }));
}
function orient(ax, ay, bx, by, cx, cy) {
  return (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
}
function onSeg(ax, ay, bx, by, px, py) {
  return px >= Math.min(ax, bx) - 1e-9 && px <= Math.max(ax, bx) + 1e-9
    && py >= Math.min(ay, by) - 1e-9 && py <= Math.max(ay, by) + 1e-9;
}
function segIntersect(a, b) {
  const o1 = orient(a.x1, a.y1, a.x2, a.y2, b.x1, b.y1);
  const o2 = orient(a.x1, a.y1, a.x2, a.y2, b.x2, b.y2);
  const o3 = orient(b.x1, b.y1, b.x2, b.y2, a.x1, a.y1);
  const o4 = orient(b.x1, b.y1, b.x2, b.y2, a.x2, a.y2);
  if ((o1 > 0) !== (o2 > 0) && (o3 > 0) !== (o4 > 0)) return true;
  if (Math.abs(o1) <= 1e-9 && onSeg(a.x1, a.y1, a.x2, a.y2, b.x1, b.y1)) return true;
  if (Math.abs(o2) <= 1e-9 && onSeg(a.x1, a.y1, a.x2, a.y2, b.x2, b.y2)) return true;
  if (Math.abs(o3) <= 1e-9 && onSeg(b.x1, b.y1, b.x2, b.y2, a.x1, a.y1)) return true;
  if (Math.abs(o4) <= 1e-9 && onSeg(b.x1, b.y1, b.x2, b.y2, a.x2, a.y2)) return true;
  return false;
}
function segHitsRect(seg, r) {
  const rx = r.x + r.w;
  const ry = r.y + r.h;
  const inside = (x, y) => x >= r.x && x <= rx && y >= r.y && y <= ry;
  if (inside(seg.x1, seg.y1) || inside(seg.x2, seg.y2)) return true;
  return segIntersect(seg, { x1: r.x, y1: r.y, x2: rx, y2: r.y })
    || segIntersect(seg, { x1: rx, y1: r.y, x2: rx, y2: ry })
    || segIntersect(seg, { x1: rx, y1: ry, x2: r.x, y2: ry })
    || segIntersect(seg, { x1: r.x, y1: ry, x2: r.x, y2: r.y });
}
function runJsGeometry(rects, segs) {
  let overlaps = 0;
  for (let i = 0; i < rects.length; i++) {
    for (let j = i + 1; j < rects.length; j++) {
      const a = rects[i];
      const b = rects[j];
      if (a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y) overlaps++;
    }
  }
  let collisions = 0;
  for (const r of rects) {
    for (const s of segs) {
      if (segHitsRect(s, r)) collisions++;
    }
  }
  return { overlaps, collisions };
}
function percentile(sorted, p) {
  const idx = Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1));
  return sorted[idx];
}

const rects = buildRects();
const segs = buildSegments();
const jsCounts = runJsGeometry(rects, segs);
if (jsCounts.overlaps !== rustParity.overlaps || jsCounts.collisions !== rustParity.collisions) {
  console.error('GEOMETRY PARITY MISMATCH:', { jsCounts, rustParity });
  process.exit(1);
}

const jsTimes = [];
for (let r = 0; r < 10; r++) {
  const t0 = performance.now();
  runJsGeometry(rects, segs);
  jsTimes.push(performance.now() - t0);
}
jsTimes.sort((a, b) => a - b);

const rustBench = JSON.parse(execFileSync(status.cliPath, ['--bench-layout'], { encoding: 'utf8' }));
const jsP50 = percentile(jsTimes, 50);
const jsP95 = percentile(jsTimes, 95);
const rustP50 = rustBench.geometry_qa_300x40.p50_ms;
const rustP95 = rustBench.geometry_qa_300x40.p95_ms;

console.log(JSON.stringify({
  phase: 'phase-3-layout-parity-and-bench',
  bridge: status,
  wrap_parity_checked: samples.length,
  geometry_counts: jsCounts,
  parity_mismatches: 0,
  js_geometry_qa_300x40: {
    p50_ms: Number(jsP50.toFixed(3)),
    p95_ms: Number(jsP95.toFixed(3)),
  },
  rust_geometry_qa_300x40: rustBench.geometry_qa_300x40,
  speedup: {
    p50_x: Number((jsP50 / Math.max(rustP50, 0.001)).toFixed(2)),
    p95_x: Number((jsP95 / Math.max(rustP95, 0.001)).toFixed(2)),
  },
}, null, 2));
