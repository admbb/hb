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

    fn visit(
        i: usize,
        parents: &[Vec<usize>],
        state: &mut [u8],
        old_to_new: &mut [usize],
        next_id: &mut usize,
    ) -> Result<(), &'static str> {
        if i >= parents.len() {
            return Err("INVALID_INDEX");
        }
        match state[i] {
            2 => return Ok(()),
            1 => return Err("CYCLE"),
            _ => {}
        }
        state[i] = 1;
        for &p in &parents[i] {
            if p >= parents.len() {
                return Err("INVALID_INDEX");
            }
            visit(p, parents, state, old_to_new, next_id)?;
        }
        state[i] = 2;
        old_to_new[i] = *next_id;
        *next_id += 1;
        Ok(())
    }

    for i in 0..n {
        if state[i] == 0 {
            visit(i, parents, &mut state, &mut old_to_new, &mut next_id)?;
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
