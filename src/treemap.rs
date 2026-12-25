use serde::Serialize;

#[derive(Debug, Clone)]
pub struct TreemapInput {
    pub id: u32,
    pub label: String,
    pub size: u64,
    pub is_dir: bool,
    pub file_count: u64,
    pub has_bidi: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TreemapRect {
    pub id: Option<u32>,
    pub label: String,
    pub size: u64,
    pub percent: f64,
    pub kind: &'static str,
    pub file_count: u64,
    pub other_count: usize,
    pub has_bidi: bool,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

struct LayoutItem {
    id: Option<u32>,
    label: String,
    size: u64,
    area: f64,
    kind: &'static str,
    file_count: u64,
    other_count: usize,
    has_bidi: bool,
}

/// Computes a normalized `[0.0..=1.0]` squarified treemap layout (Bruls, Huizing, van Wijk)
/// in `O(N)` selection time for the top `max_tiles` non-zero items, folding any tail into an
/// aggregated `"Other (K items)"` tile.
pub fn compute_squarified_treemap(inputs: &[TreemapInput], max_tiles: usize) -> Vec<TreemapRect> {
    let cap = max_tiles.clamp(2, 64);
    let mut nonzero: Vec<&TreemapInput> = inputs.iter().filter(|it| it.size > 0).collect();
    if nonzero.is_empty() {
        return Vec::new();
    }

    let total_size_f64: f64 = nonzero.iter().map(|it| it.size as f64).sum();
    if !total_size_f64.is_finite() || total_size_f64 <= 0.0 {
        return Vec::new();
    }

    let mut chosen: Vec<LayoutItem> = if nonzero.len() > cap {
        let keep = cap - 1;
        nonzero.select_nth_unstable_by(keep, |a, b| b.size.cmp(&a.size).then(a.id.cmp(&b.id)));
        let (top, tail) = nonzero.split_at_mut(keep);
        top.sort_by(|a, b| b.size.cmp(&a.size).then(a.id.cmp(&b.id)));

        let mut items: Vec<LayoutItem> = top
            .iter()
            .map(|it| LayoutItem {
                id: Some(it.id),
                label: it.label.clone(),
                size: it.size,
                area: (it.size as f64) / total_size_f64,
                kind: if it.is_dir { "dir" } else { "file" },
                file_count: it.file_count,
                other_count: 0,
                has_bidi: it.has_bidi,
            })
            .collect();

        if tail.len() == 1 {
            let it = tail[0];
            items.push(LayoutItem {
                id: Some(it.id),
                label: it.label.clone(),
                size: it.size,
                area: (it.size as f64) / total_size_f64,
                kind: if it.is_dir { "dir" } else { "file" },
                file_count: it.file_count,
                other_count: 0,
                has_bidi: it.has_bidi,
            });
        } else if !tail.is_empty() {
            let other_size = tail
                .iter()
                .fold(0u64, |acc, it| acc.saturating_add(it.size));
            let other_area: f64 = tail
                .iter()
                .map(|it| (it.size as f64) / total_size_f64)
                .sum();
            let other_files = tail
                .iter()
                .fold(0u64, |acc, it| acc.saturating_add(it.file_count));
            let count = tail.len();
            if other_area > 0.0 {
                items.push(LayoutItem {
                    id: None,
                    label: format!("Other ({count} items)"),
                    size: other_size,
                    area: other_area,
                    kind: "other",
                    file_count: other_files,
                    other_count: count,
                    has_bidi: false,
                });
            }
        }
        items.sort_by(|a, b| b.area.total_cmp(&a.area));
        items
    } else {
        nonzero.sort_by(|a, b| b.size.cmp(&a.size).then(a.id.cmp(&b.id)));
        nonzero
            .into_iter()
            .map(|it| LayoutItem {
                id: Some(it.id),
                label: it.label.clone(),
                size: it.size,
                area: (it.size as f64) / total_size_f64,
                kind: if it.is_dir { "dir" } else { "file" },
                file_count: it.file_count,
                other_count: 0,
                has_bidi: it.has_bidi,
            })
            .collect()
    };

    // Re-normalize areas to sum strictly to 1.0 to eliminate floating-point drift.
    let area_sum: f64 = chosen.iter().map(|it| it.area).sum();
    if area_sum > 0.0 && (area_sum - 1.0).abs() > 1e-12 {
        for it in &mut chosen {
            it.area /= area_sum;
        }
    }

    let mut out = Vec::with_capacity(chosen.len());
    let mut rx = 0.0_f64;
    let mut ry = 0.0_f64;
    let mut rw = 1.0_f64;
    let mut rh = 1.0_f64;
    let mut idx = 0usize;

    while idx < chosen.len() && rw > 0.0 && rh > 0.0 {
        let short_side = rw.min(rh);
        let mut row_end = idx + 1;
        let mut row_sum = chosen[idx].area;
        let mut cur_worst = worst_ratio(&chosen[idx..row_end], row_sum, short_side);

        while row_end < chosen.len() {
            let next_sum = row_sum + chosen[row_end].area;
            let next_worst = worst_ratio(&chosen[idx..=row_end], next_sum, short_side);
            if next_worst <= cur_worst {
                row_end += 1;
                row_sum = next_sum;
                cur_worst = next_worst;
            } else {
                break;
            }
        }

        let horizontal_split = rw >= rh;
        if horizontal_split {
            let strip_w = if row_end == chosen.len() {
                rw
            } else {
                (row_sum / rh).clamp(0.0, rw)
            };
            let mut cy = ry;
            let row_slice = &chosen[idx..row_end];
            for (offset, it) in row_slice.iter().enumerate() {
                let is_last = offset + 1 == row_slice.len();
                let tile_h = if is_last {
                    (ry + rh - cy).max(0.0)
                } else if row_sum > 0.0 {
                    (rh * (it.area / row_sum)).clamp(0.0, (ry + rh - cy).max(0.0))
                } else {
                    0.0
                };
                out.push(make_rect(it, rx, cy, strip_w, tile_h));
                cy += tile_h;
            }
            rx = (rx + strip_w).min(1.0);
            rw = (1.0 - rx).max(0.0);
        } else {
            let strip_h = if row_end == chosen.len() {
                rh
            } else {
                (row_sum / rw).clamp(0.0, rh)
            };
            let mut cx = rx;
            let row_slice = &chosen[idx..row_end];
            for (offset, it) in row_slice.iter().enumerate() {
                let is_last = offset + 1 == row_slice.len();
                let tile_w = if is_last {
                    (rx + rw - cx).max(0.0)
                } else if row_sum > 0.0 {
                    (rw * (it.area / row_sum)).clamp(0.0, (rx + rw - cx).max(0.0))
                } else {
                    0.0
                };
                out.push(make_rect(it, cx, ry, tile_w, strip_h));
                cx += tile_w;
            }
            ry = (ry + strip_h).min(1.0);
            rh = (1.0 - ry).max(0.0);
        }

        idx = row_end;
    }

    out
}

fn worst_ratio(row: &[LayoutItem], sum: f64, side: f64) -> f64 {
    if row.is_empty() || sum <= 0.0 || side <= 0.0 {
        return f64::INFINITY;
    }
    let s2 = side * side;
    let sum2 = sum * sum;
    let mut max_a = 0.0_f64;
    let mut min_a = f64::INFINITY;
    for it in row {
        if it.area > max_a {
            max_a = it.area;
        }
        if it.area < min_a {
            min_a = it.area;
        }
    }
    if min_a <= 0.0 {
        return f64::INFINITY;
    }
    ((s2 * max_a) / sum2).max(sum2 / (s2 * min_a))
}

fn make_rect(it: &LayoutItem, x: f64, y: f64, w: f64, h: f64) -> TreemapRect {
    let cx = x.clamp(0.0, 1.0);
    let cy = y.clamp(0.0, 1.0);
    let cw = w.clamp(0.0, 1.0 - cx);
    let ch = h.clamp(0.0, 1.0 - cy);
    TreemapRect {
        id: it.id,
        label: it.label.clone(),
        size: it.size,
        percent: (it.area * 100.0).clamp(0.0, 100.0),
        kind: it.kind,
        file_count: it.file_count,
        other_count: it.other_count,
        has_bidi: it.has_bidi,
        x: cx,
        y: cy,
        w: cw,
        h: ch,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects_overlap(a: &TreemapRect, b: &TreemapRect) -> bool {
        const EPS: f64 = 1e-9;
        a.x < b.x + b.w - EPS
            && a.x + a.w > b.x + EPS
            && a.y < b.y + b.h - EPS
            && a.y + a.h > b.y + EPS
    }

    #[test]
    fn test_treemap_empty_and_zero_inputs() {
        assert!(compute_squarified_treemap(&[], 24).is_empty());
        let zeros = vec![TreemapInput {
            id: 1,
            label: "empty.bin".to_string(),
            size: 0,
            is_dir: false,
            file_count: 1,
            has_bidi: false,
        }];
        assert!(compute_squarified_treemap(&zeros, 24).is_empty());
    }

    #[test]
    fn test_treemap_single_and_other_bucket_non_overlapping() {
        let single = vec![TreemapInput {
            id: 7,
            label: "only".to_string(),
            size: 4096,
            is_dir: true,
            file_count: 3,
            has_bidi: false,
        }];
        let s_rects = compute_squarified_treemap(&single, 12);
        assert_eq!(s_rects.len(), 1);
        assert!((s_rects[0].x).abs() < 1e-9);
        assert!((s_rects[0].y).abs() < 1e-9);
        assert!((s_rects[0].w - 1.0).abs() < 1e-9);
        assert!((s_rects[0].h - 1.0).abs() < 1e-9);

        let many: Vec<TreemapInput> = (1..=50)
            .map(|i| TreemapInput {
                id: i,
                label: format!("item-{i}"),
                size: (i as u64) * 100,
                is_dir: i % 2 == 0,
                file_count: 1,
                has_bidi: false,
            })
            .collect();
        let rects = compute_squarified_treemap(&many, 10);
        assert_eq!(rects.len(), 10);
        assert!(rects
            .iter()
            .any(|r| r.kind == "other" && r.other_count == 41));
        let mut area_total = 0.0;
        for (i, r) in rects.iter().enumerate() {
            assert!(r.x.is_finite() && r.y.is_finite() && r.w.is_finite() && r.h.is_finite());
            assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 1.0 + 1e-9 && r.y + r.h <= 1.0 + 1e-9);
            area_total += r.w * r.h;
            for other in &rects[i + 1..] {
                assert!(
                    !rects_overlap(r, other),
                    "overlap between {r:?} and {other:?}"
                );
            }
        }
        assert!(
            (area_total - 1.0).abs() < 1e-6,
            "total area was {area_total}"
        );
    }

    #[test]
    fn test_treemap_handles_u64_scale_values() {
        let huge = vec![
            TreemapInput {
                id: 1,
                label: "a".to_string(),
                size: u64::MAX / 2,
                is_dir: false,
                file_count: 1,
                has_bidi: false,
            },
            TreemapInput {
                id: 2,
                label: "b".to_string(),
                size: u64::MAX / 2,
                is_dir: false,
                file_count: 1,
                has_bidi: false,
            },
            TreemapInput {
                id: 3,
                label: "c".to_string(),
                size: u64::MAX / 4,
                is_dir: false,
                file_count: 1,
                has_bidi: false,
            },
        ];
        let rects = compute_squarified_treemap(&huge, 2);
        assert_eq!(rects.len(), 2);
        let area: f64 = rects.iter().map(|r| r.w * r.h).sum();
        assert!((area - 1.0).abs() < 1e-6);
    }
}
