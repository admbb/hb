pub const MAX_NODES: usize = 4096;
pub const MAX_CURVES: usize = 256;
pub const MAX_PARAMS: usize = 128;

pub fn decode_adj_lists(flat: &[i32]) -> Result<Vec<Vec<usize>>, &'static str> {
    let mut out = Vec::new();
    let mut idx = 0;
    while idx < flat.len() {
        let len = flat[idx];
        if len < 0 {
            return Err("INVALID_LIST");
        }
        let len = len as usize;
        idx += 1;
        if idx + len > flat.len() {
            return Err("TRUNCATED");
        }
        let mut row = Vec::with_capacity(len);
        for &v in &flat[idx..idx + len] {
            if v < 0 {
                return Err("INVALID_INDEX");
            }
            row.push(v as usize);
        }
        out.push(row);
        idx += len;
    }
    Ok(out)
}

pub fn topological_reorder(parents: &[Vec<usize>]) -> Result<Vec<usize>, &'static str> {
    let n = parents.len();
    if n > MAX_NODES {
        return Err("LIMIT");
    }
    let mut state = vec![0u8; n]; // 0 = unvisited, 1 = visiting, 2 = visited
    let mut old_to_new = vec![0usize; n];
    let mut next_id = 0usize;

    let mut stack = Vec::with_capacity(n);
    for root in 0..n {
        if state[root] != 0 { continue; }
        state[root] = 1;
        stack.push((root, 0usize));
        while let Some(&mut (i, ref mut pos)) = stack.last_mut() {
            if let Some(&p) = parents[i].get(*pos) {
                *pos += 1;
                match state.get(p) {
                    None => return Err("INVALID_INDEX"),
                    Some(1) => return Err("CYCLE"),
                    Some(0) => {
                        state[p] = 1;
                        stack.push((p, 0));
                    }
                    _ => {}
                }
            } else {
                stack.pop();
                state[i] = 2;
                old_to_new[i] = next_id;
                next_id += 1;
            }
        }
    }
    Ok(old_to_new)
}

pub fn cascade_delete(
    node_parents: &[Vec<usize>],
    node_curve_refs: &[Vec<usize>],
    curve_deps: &[Vec<usize>],
    remove_node: Option<usize>,
    remove_curve: Option<usize>,
) -> Result<Vec<usize>, &'static str> {
    if node_parents.len() != node_curve_refs.len() {
        return Err("MISMATCH");
    }
    if let Some(ci) = remove_curve {
        if ci >= curve_deps.len() {
            return Err("INVALID_INDEX");
        }
        for (j, deps) in curve_deps.iter().enumerate() {
            if j != ci && deps.contains(&ci) {
                return Err("CURVE_IN_USE");
            }
        }
    }
    let n = node_parents.len();
    let mut alive = vec![false; n];
    let mut kept = Vec::new();
    for i in 0..n {
        if remove_node == Some(i) {
            continue;
        }
        if let Some(ci) = remove_curve {
            if node_curve_refs[i].contains(&ci) {
                continue;
            }
        }
        if node_parents[i].iter().any(|&p| p >= n || !alive[p]) {
            continue;
        }
        alive[i] = true;
        kept.push(i);
    }
    Ok(kept)
}

pub fn compute_formal_ref_counts(
    node_parents: &[Vec<usize>],
    is_construction: &[bool],
) -> Vec<u32> {
    let n = node_parents.len();
    if is_construction.len() != n {
        return vec![0; n];
    }
    let mut counts = vec![0u32; n];
    let mut last_child = vec![n; n];
    for i in 0..n {
        if is_construction[i] {
            continue;
        }
        for &p in &node_parents[i] {
            if p < n && last_child[p] != i {
                last_child[p] = i;
                counts[p] = counts[p].saturating_add(1);
            }
        }
    }
    counts
}

pub fn delete_guard_affected(
    node_parents: &[Vec<usize>],
    is_construction: &[bool],
    is_point: &[bool],
    target: usize,
) -> Vec<usize> {
    let n = node_parents.len();
    if target >= n
        || is_construction.len() != n
        || is_point.len() != n
        || !is_construction[target]
    {
        return Vec::new();
    }
    let ref_counts = compute_formal_ref_counts(node_parents, is_construction);
    let mut dead = vec![false; n];
    dead[target] = true;
    loop {
        let mut changed = false;
        for i in 0..n {
            if !dead[i] && node_parents[i].iter().any(|&p| p < n && dead[p]) {
                dead[i] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    (0..n)
        .filter(|&d| {
            d != target
                && dead[d]
                && (!is_construction[d] || (is_point[d] && ref_counts[d] > 0))
        })
        .collect()
}

pub fn resolve_director_states(
    item_count: usize,
    beat_focus: &[Vec<usize>],
    beat_muted: &[Vec<usize>],
    beat_dismiss: &[Vec<usize>],
    auto_dimming: bool,
    target_beat: usize,
) -> Vec<u8> {
    if beat_focus.is_empty() {
        return vec![1u8; item_count];
    }
    let end = target_beat.min(beat_focus.len() - 1);
    let mut states = vec![0u8; item_count];
    for b in 0..=end {
        if auto_dimming && b > 0 {
            for s in &mut states {
                if *s == 1 {
                    *s = 2;
                }
            }
        }
        if let Some(muted) = beat_muted.get(b) {
            for &id in muted {
                if id < item_count {
                    states[id] = 2;
                }
            }
        }
        for &id in &beat_focus[b] {
            if id < item_count {
                states[id] = 1;
            }
        }
        if let Some(dismiss) = beat_dismiss.get(b) {
            for &id in dismiss {
                if id < item_count {
                    states[id] = 0;
                }
            }
        }
    }
    states
}

pub fn auto_split_beats(node_parents: &[Vec<usize>], is_construction: &[bool]) -> Vec<i32> {
    let n = node_parents.len();
    if n == 0 || is_construction.len() != n {
        return vec![-1; n];
    }
    let mut depth = vec![0usize; n];
    for _ in 0..n {
        let mut changed = false;
        for i in 0..n {
            let mut next = 0usize;
            for &p in &node_parents[i] {
                if p < n && p != i {
                    next = next.max(depth[p] + 1);
                }
            }
            if next > depth[i] {
                depth[i] = next;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut formal_depths: Vec<usize> = (0..n)
        .filter(|&i| !is_construction[i])
        .map(|i| depth[i])
        .collect();
    formal_depths.sort_unstable();
    formal_depths.dedup();
    let max_beats = 5usize;
    let total_levels = formal_depths.len();
    let mut out = vec![-1i32; n];
    if total_levels == 0 {
        return out;
    }
    for i in 0..n {
        if is_construction[i] {
            continue;
        }
        let pos = formal_depths.binary_search(&depth[i]).unwrap_or(0);
        let beat = if total_levels <= max_beats {
            pos
        } else {
            (pos * max_beats) / total_levels
        };
        out[i] = beat as i32;
    }
    out
}

pub fn resolve_anchor_effective_beats(
    node_parents: &[Vec<usize>],
    is_construction: &[bool],
    is_point: &[bool],
    born_beats: &[i32],
) -> Vec<i32> {
    let n = node_parents.len();
    let mut eff = vec![-1i32; n];
    for (i, v) in born_beats.iter().take(n).enumerate() {
        eff[i] = *v;
    }
    if is_construction.len() != n || is_point.len() != n {
        return eff;
    }
    // A formal child overrides the anchor's own birth, even when it is later.
    let mut inherited = vec![false; n];
    for (c, parents) in node_parents.iter().enumerate() {
        let beat = born_beats.get(c).copied().unwrap_or(-1);
        if is_construction[c] || beat < 0 { continue; }
        for &p in parents {
            if p < n && is_construction[p] && is_point[p] && (!inherited[p] || beat < eff[p]) {
                eff[p] = beat;
                inherited[p] = true;
            }
        }
    }
    eff
}

#[allow(clippy::too_many_arguments)]
pub fn resolve_unified_director_states(
    item_count: usize,
    curve_count: usize,
    node_parents: &[Vec<usize>],
    is_construction: &[bool],
    is_point: &[bool],
    beat_focus: &[Vec<usize>],
    beat_muted: &[Vec<usize>],
    beat_dismiss: &[Vec<usize>],
    auto_dimming: bool,
    target_beat: usize,
) -> Vec<u8> {
    let n = node_parents.len();
    let mut born_beats = vec![-1i32; n];
    for (b, focus) in beat_focus.iter().enumerate() {
        for &idx in focus {
            if idx >= curve_count {
                let ni = idx - curve_count;
                if ni < n && born_beats[ni] < 0 {
                    born_beats[ni] = b as i32;
                }
            }
        }
    }
    let ref_counts = compute_formal_ref_counts(node_parents, is_construction);
    let eff = resolve_anchor_effective_beats(node_parents, is_construction, is_point, &born_beats);
    resolve_director_with_anchors(item_count, curve_count, is_construction, is_point,
        &ref_counts, &eff, beat_focus, beat_muted, beat_dismiss, auto_dimming, target_beat)
}

/// Resolve from an existing graph snapshot without repeating dependency analysis.
#[allow(clippy::too_many_arguments)]
pub fn resolve_director_with_anchors(
    item_count: usize,
    curve_count: usize,
    is_construction: &[bool],
    is_point: &[bool],
    ref_counts: &[u32],
    eff: &[i32],
    beat_focus: &[Vec<usize>],
    beat_muted: &[Vec<usize>],
    beat_dismiss: &[Vec<usize>],
    auto_dimming: bool,
    target_beat: usize,
) -> Vec<u8> {
    let mut states = resolve_director_states(
        item_count,
        beat_focus,
        beat_muted,
        beat_dismiss,
        auto_dimming,
        target_beat,
    );
    if beat_focus.is_empty() {
        return states;
    }
    let n = eff.len();
    if is_construction.len() != n || is_point.len() != n || ref_counts.len() != n {
        return states;
    }
    let end = target_beat.min(beat_focus.len() - 1);
    for p in 0..n {
        if !(is_construction[p] && is_point[p] && ref_counts[p] > 0) || eff[p] < 0 {
            continue;
        }
        let idx = curve_count + p;
        if idx >= item_count {
            continue;
        }
        let eb = eff[p] as usize;
        if eb > end {
            states[idx] = 0;
        } else if eb == end {
            if !beat_dismiss.get(end).is_some_and(|d| d.contains(&idx)) {
                states[idx] = 1;
            }
        } else {
            let mut st: u8 = if auto_dimming { 2 } else { 1 };
            for b in (eb + 1)..=end {
                if auto_dimming && b > eb + 1 && st == 1 {
                    st = 2;
                }
                if beat_muted.get(b).is_some_and(|m| m.contains(&idx)) {
                    st = 2;
                }
                if beat_focus.get(b).is_some_and(|f| f.contains(&idx)) {
                    st = 1;
                }
                if beat_dismiss.get(b).is_some_and(|d| d.contains(&idx)) {
                    st = 0;
                }
            }
            states[idx] = st;
        }
    }
    states
}

pub fn cross_beat_delete_guard(
    node_parents: &[Vec<usize>],
    is_construction: &[bool],
    is_point: &[bool],
    born_beats: &[i32],
    current_beat: i32,
    target: usize,
) -> Vec<usize> {
    let n = node_parents.len();
    if target >= n || is_construction.len() != n || is_point.len() != n {
        return Vec::new();
    }
    let ref_counts = compute_formal_ref_counts(node_parents, is_construction);
    let mut dead = vec![false; n];
    dead[target] = true;
    loop {
        let mut changed = false;
        for i in 0..n {
            if !dead[i] && node_parents[i].iter().any(|&p| p < n && dead[p]) {
                dead[i] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    if is_construction[target] {
        (0..n)
            .filter(|&d| {
                d != target
                    && dead[d]
                    && (!is_construction[d] || (is_point[d] && ref_counts[d] > 0))
            })
            .collect()
    } else if current_beat >= 0 {
        (0..n)
            .filter(|&d| {
                d != target
                    && dead[d]
                    && !is_construction[d]
                    && born_beats.get(d).copied().unwrap_or(-1) > current_beat
            })
            .collect()
    } else {
        Vec::new()
    }
}

#[test]
fn deep_topology_and_anchor_cost() {
    let n = 4096;
    let mut edges: Vec<_> = (1..=n).map(|i| if i < n { vec![i] } else { vec![] }).collect();
    assert_eq!(topological_reorder(&edges), Ok((0..n).rev().collect()));
    edges[n-1].push(0);
    assert_eq!(topological_reorder(&edges), Err("CYCLE"));
    let sketch: Vec<_> = (0..n).map(|i| i % 2 == 1).collect();
    let points = vec![true; n];
    let born: Vec<_> = (0..n as i32).collect();
    let start = std::time::Instant::now();
    let effective = resolve_anchor_effective_beats(&edges, &sketch, &points, &born);
    let elapsed = start.elapsed();
    assert_eq!(effective[4095], 4094);
    eprintln!("4096 anchor resolution: {elapsed:?}");
    if !cfg!(debug_assertions) { assert!(elapsed.as_micros() < 5000); }
}
