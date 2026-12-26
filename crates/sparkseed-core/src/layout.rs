//! Scientific figure geometry QA, label wrapping, and overlap resolution.
//!
//! Mirrors deterministic helpers from `desktop/figure-quality.mjs` and
//! `desktop/flow-layout.mjs` with zero external dependencies.

/// Axis-aligned bounding box in canvas coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    /// Returns true if two boxes overlap with positive area (or margin padding).
    pub fn overlaps(&self, other: &Self, pad: f64) -> bool {
        self.x - pad < other.right()
            && self.right() + pad > other.x
            && self.y - pad < other.bottom()
            && self.bottom() + pad > other.y
    }

    /// Returns true if the box exceeds `[0, canvas_w] x [0, canvas_h]`.
    pub fn is_clipped(&self, canvas_w: f64, canvas_h: f64) -> bool {
        self.x < 0.0 || self.y < 0.0 || self.right() > canvas_w || self.bottom() > canvas_h
    }
}

/// 2D line segment used for label-stroke collision detection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

fn orient(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> f64 {
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

fn on_segment(ax: f64, ay: f64, bx: f64, by: f64, px: f64, py: f64) -> bool {
    px >= ax.min(bx) - 1e-9
        && px <= ax.max(bx) + 1e-9
        && py >= ay.min(by) - 1e-9
        && py <= ay.max(by) + 1e-9
}

/// Returns true if two 2D segments intersect (including touching endpoints).
pub fn segments_intersect(a: &Segment, b: &Segment) -> bool {
    let o1 = orient(a.x1, a.y1, a.x2, a.y2, b.x1, b.y1);
    let o2 = orient(a.x1, a.y1, a.x2, a.y2, b.x2, b.y2);
    let o3 = orient(b.x1, b.y1, b.x2, b.y2, a.x1, a.y1);
    let o4 = orient(b.x1, b.y1, b.x2, b.y2, a.x2, a.y2);

    if (o1 > 0.0) != (o2 > 0.0) && (o3 > 0.0) != (o4 > 0.0) {
        return true;
    }
    if o1.abs() <= 1e-9 && on_segment(a.x1, a.y1, a.x2, a.y2, b.x1, b.y1) {
        return true;
    }
    if o2.abs() <= 1e-9 && on_segment(a.x1, a.y1, a.x2, a.y2, b.x2, b.y2) {
        return true;
    }
    if o3.abs() <= 1e-9 && on_segment(b.x1, b.y1, b.x2, b.y2, a.x1, a.y1) {
        return true;
    }
    if o4.abs() <= 1e-9 && on_segment(b.x1, b.y1, b.x2, b.y2, a.x2, a.y2) {
        return true;
    }
    false
}

/// Returns true if a segment passes through or touches a rectangle.
pub fn segment_intersects_rect(seg: &Segment, rect: &Rect) -> bool {
    let inside =
        |x: f64, y: f64| x >= rect.x && x <= rect.right() && y >= rect.y && y <= rect.bottom();
    if inside(seg.x1, seg.y1) || inside(seg.x2, seg.y2) {
        return true;
    }
    let edges = [
        Segment {
            x1: rect.x,
            y1: rect.y,
            x2: rect.right(),
            y2: rect.y,
        },
        Segment {
            x1: rect.right(),
            y1: rect.y,
            x2: rect.right(),
            y2: rect.bottom(),
        },
        Segment {
            x1: rect.right(),
            y1: rect.bottom(),
            x2: rect.x,
            y2: rect.bottom(),
        },
        Segment {
            x1: rect.x,
            y1: rect.bottom(),
            x2: rect.x,
            y2: rect.y,
        },
    ];
    edges.iter().any(|edge| segments_intersect(seg, edge))
}

/// Counts overlapping pairs among `rects`.
pub fn count_overlaps(rects: &[Rect], pad: f64) -> usize {
    let mut count = 0;
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            if rects[i].overlaps(&rects[j], pad) {
                count += 1;
            }
        }
    }
    count
}

/// Counts label-stroke collisions across all `(rect, segment)` pairs.
pub fn count_label_stroke_collisions(rects: &[Rect], segments: &[Segment]) -> usize {
    let mut count = 0;
    for rect in rects {
        for seg in segments {
            if segment_intersects_rect(seg, rect) {
                count += 1;
            }
        }
    }
    count
}

/// Deterministic iterative vertical nudging to resolve overlapping label boxes
/// within `[0, canvas_h]`. Returns the adjusted boxes and remaining overlaps.
pub fn resolve_label_overlaps(
    rects: &[Rect],
    canvas_h: f64,
    pad: f64,
    max_iters: usize,
) -> (Vec<Rect>, usize) {
    let mut out = rects.to_vec();
    for _ in 0..max_iters {
        let mut moved = false;
        for i in 0..out.len() {
            for j in (i + 1)..out.len() {
                if out[i].overlaps(&out[j], pad) {
                    let overlap_y =
                        (out[i].bottom() + pad).min(out[j].bottom() + pad) - out[i].y.max(out[j].y);
                    let shift = (overlap_y.abs() * 0.5 + 1.0).max(1.0);
                    if out[i].y <= out[j].y {
                        out[i].y = (out[i].y - shift).max(0.0);
                        out[j].y = (out[j].y + shift).min((canvas_h - out[j].h).max(0.0));
                    } else {
                        out[j].y = (out[j].y - shift).max(0.0);
                        out[i].y = (out[i].y + shift).min((canvas_h - out[i].h).max(0.0));
                    }
                    moved = true;
                }
            }
        }
        if !moved {
            break;
        }
    }
    let remaining = count_overlaps(&out, pad);
    (out, remaining)
}

/// Returns true if a `#rgb` / `#rrggbb` / `#rrggbbaa` color is neutral gray
/// (max RGB channel delta `<= 18`), matching `desktop/figure-quality.mjs`.
pub fn is_neutral_hex(color: &str) -> bool {
    let raw = color.trim().trim_start_matches('#');
    let full = if raw.len() == 3 {
        let mut s = String::with_capacity(6);
        for c in raw.chars() {
            s.push(c);
            s.push(c);
        }
        s
    } else if raw.len() >= 6 {
        raw[..6].to_string()
    } else {
        return true;
    };
    let r = u8::from_str_radix(&full[0..2], 16).unwrap_or(0);
    let g = u8::from_str_radix(&full[2..4], 16).unwrap_or(0);
    let b = u8::from_str_radix(&full[4..6], 16).unwrap_or(0);
    r.max(g).max(b) - r.min(g).min(b) <= 18
}

/// Wraps a flowchart node label using the same ASCII/CJK advance metrics as
/// `wrapFlowNodeLabel` in `desktop/flow-layout.mjs`.
pub fn wrap_flow_node_label(value: &str, width: f64, size: f64) -> Vec<String> {
    let max_width = width.max(24.0);
    let advance = |ch: char| {
        if ('\u{0020}'..='\u{007e}').contains(&ch) {
            size * 0.58
        } else {
            size * 0.96
        }
    };
    let token_width = |tok: &str| tok.chars().map(advance).sum::<f64>();

    let mut lines = Vec::new();
    let mut line = String::new();
    let mut used = 0.0_f64;

    let flush = |lines: &mut Vec<String>, line: &mut String, used: &mut f64| {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            lines.push(trimmed.to_string());
        }
        line.clear();
        *used = 0.0;
    };

    for tok in tokenize_flow_label(value) {
        let is_ws = tok.chars().all(char::is_whitespace);
        if line.is_empty() && is_ws {
            continue;
        }
        let w = token_width(&tok);
        if !is_ws && w > max_width {
            if !line.trim().is_empty() {
                flush(&mut lines, &mut line, &mut used);
            }
            for ch in tok.chars() {
                let cw = advance(ch);
                if used + cw > max_width && !line.is_empty() {
                    flush(&mut lines, &mut line, &mut used);
                }
                line.push(ch);
                used += cw;
            }
            continue;
        }
        if used + w > max_width && !line.trim().is_empty() {
            flush(&mut lines, &mut line, &mut used);
        }
        if line.is_empty() && is_ws {
            continue;
        }
        line.push_str(&tok);
        used += w;
    }
    flush(&mut lines, &mut line, &mut used);

    if lines.is_empty() {
        vec![String::new()]
    } else {
        lines
    }
}

fn tokenize_flow_label(value: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = value.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ('!'..='~').contains(&ch) {
            let start = i;
            i += 1;
            while i < chars.len() && ('!'..='~').contains(&chars[i]) {
                i += 1;
            }
            tokens.push(chars[start..i].iter().collect());
        } else if ch.is_whitespace() {
            let start = i;
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            tokens.push(chars[start..i].iter().collect());
        } else {
            tokens.push(ch.to_string());
            i += 1;
        }
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_overlaps_and_collisions() {
        let a = Rect {
            x: 10.0,
            y: 10.0,
            w: 50.0,
            h: 20.0,
        };
        let b = Rect {
            x: 40.0,
            y: 20.0,
            w: 50.0,
            h: 20.0,
        };
        let c = Rect {
            x: 200.0,
            y: 200.0,
            w: 40.0,
            h: 20.0,
        };
        assert_eq!(count_overlaps(&[a, b, c], 0.0), 1);
        assert!(c.is_clipped(220.0, 220.0));
        assert!(!a.is_clipped(220.0, 220.0));

        let crossing = Segment {
            x1: 0.0,
            y1: 20.0,
            x2: 100.0,
            y2: 20.0,
        };
        let distant = Segment {
            x1: 0.0,
            y1: 100.0,
            x2: 100.0,
            y2: 100.0,
        };
        assert_eq!(
            count_label_stroke_collisions(&[a, b], &[crossing, distant]),
            2
        );
    }

    #[test]
    fn resolves_overlapping_label_stack() {
        let stacked = vec![
            Rect {
                x: 20.0,
                y: 100.0,
                w: 80.0,
                h: 18.0,
            },
            Rect {
                x: 20.0,
                y: 102.0,
                w: 80.0,
                h: 18.0,
            },
            Rect {
                x: 20.0,
                y: 104.0,
                w: 80.0,
                h: 18.0,
            },
        ];
        assert!(count_overlaps(&stacked, 2.0) > 0);
        let (_, remaining) = resolve_label_overlaps(&stacked, 400.0, 2.0, 40);
        assert_eq!(remaining, 0);
    }

    #[test]
    fn classifies_neutral_hex_and_wraps_mixed_cjk_labels() {
        assert!(is_neutral_hex("#333538"));
        assert!(is_neutral_hex("#fff"));
        assert!(!is_neutral_hex("#111827")); // delta = 39 - 17 = 22 > 18
        assert!(!is_neutral_hex("#e85d3f"));

        let lines =
            wrap_flow_node_label("多模态表征对齐 Multimodal Alignment Pipeline", 96.0, 12.0);
        assert!(lines.len() >= 2);
        assert!(lines.iter().all(|l| !l.trim().is_empty()));
    }
}
