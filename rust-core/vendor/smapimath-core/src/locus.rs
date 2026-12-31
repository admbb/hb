use super::{geometry::Path, Shape, World, P};

pub(super) fn compute_locus(world: &World, q_idx: usize, p_idx: usize) -> Vec<f64> {
    if p_idx >= q_idx || q_idx >= world.inputs.len() {
        return vec![];
    }
    let p_row = world.inputs[p_idx];
    let op = p_row[0] as usize;
    if op != 9 && op != 10 {
        return vec![];
    }
    let (lo, hi, closed, steps) = if op == 9 {
        let host = p_row[1] as usize;
        let edge = p_row[2];
        if edge >= 0. {
            (0., 1., false, 96usize)
        } else {
            let lim = world.limit(host);
            let is_circle = matches!(world.value(host), Shape::Circle(..))
                || matches!(world.paths.get(host), Some(Path::Focus(..) | Path::Five(..)));
            if is_circle {
                (0., lim, true, 160usize)
            } else if matches!(world.paths.get(host), Some(Path::Arc(..))) {
                (0., lim, false, 120usize)
            } else if world.kind(host) == "segment" || world.kind(host) == "arrow" {
                (0., 1., false, 96usize)
            } else if world.kind(host) == "ray" {
                (0., 8., false, 160usize)
            } else {
                (-8., 8., false, 160usize)
            }
        }
    } else {
        // curvePoint on curve host
        let host = p_row[1] as usize;
        let Some(e) = world.expr(host) else {
            return vec![];
        };
        if e.kind == 1 || e.kind == 2 {
            (e.lo, e.hi, false, 160usize)
        } else {
            (-6., 6., false, 160usize)
        }
    };

    let n_nodes = q_idx + 1;
    let mut scratch = world.clone();
    scratch.specs.truncate(n_nodes);
    scratch.node_exprs.truncate(n_nodes);

    let mut data = Vec::with_capacity(3 + n_nodes * 4);
    data.push(scratch.param_values[0]);
    data.push(scratch.param_values[1]);
    data.push(scratch.param_values[2]);
    for row in &scratch.inputs[..n_nodes] {
        data.extend_from_slice(row);
    }

    let t_slot = 3 + p_idx * 4 + if op == 9 { 3 } else { 2 };
    let mut out: Vec<f64> = Vec::with_capacity((steps + 1) * 2);
    let mut prev: Option<P> = None;
    let mut prev_step: Option<f64> = None;

    let count = if closed { steps } else { steps };
    for k in 0..=count {
        let t = lo + (hi - lo) * (k as f64 / steps as f64);
        data[t_slot] = t;
        scratch.batch_motion(&data, Some(usize::MAX));
        if let Shape::Pt(pt) = scratch.value(q_idx) {
            if pt.valid() {
                if let Some(last) = prev {
                    let jump = (pt - last).len();
                    let limit = prev_step.map_or(6.0, |s| (8.0 * s).max(6.0));
                    if jump > limit {
                        out.push(f64::NAN);
                        out.push(f64::NAN);
                        prev_step = None;
                    } else {
                        prev_step = Some(jump);
                    }
                }
                out.push(pt.0);
                out.push(pt.1);
                prev = Some(pt);
                continue;
            }
        }
        if prev.is_some() {
            out.push(f64::NAN);
            out.push(f64::NAN);
            prev = None;
            prev_step = None;
        }
    }
    out
}
