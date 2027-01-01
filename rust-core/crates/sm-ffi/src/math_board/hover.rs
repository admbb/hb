use super::*;
type Fields = BTreeMap<String, J>;

fn pair(kind: &str, a: Option<usize>, b: usize) -> Fields {
    let mut p = Fields::from([
        ("kind".into(), J::String(kind.into())),
        ("b".into(), J::Number(b as f64)),
    ]);
    if let Some(a) = a {
        p.insert("a".into(), J::Number(a as f64));
    }
    p
}

// Only consider visible geometry. Keep the parent indices and solution branch so
// a later tap cannot silently resolve to another nearby curve or grid position.
pub(super) fn probe(s: &Session, req: &J, r: f64) -> Fields {
    let board = &s.board;
    let doc = board.document();
    let num = |k| req.get(k).and_then(J::as_f64);
    let (Some(x), Some(y)) = (num("x"), num("y")) else {
        return Fields::new();
    };
    let src = num("source").map(|n| n as usize);
    let source = if let Some(i) = src {
        doc.nodes
            .get(i)
            .filter(|n| is_point_kind(&n.kind))
            .and_then(|_| {
                let v = board.value(i);
                (v[0] == 0.).then_some((v[1], v[2]))
            })
    } else {
        num("sx").zip(num("sy"))
    };
    let sketch = sketch_nodes(s);
    let states = director_states_map(s);
    let mode = req.get("mode").and_then(J::as_str).unwrap_or("point");
    let mut near = Vec::new();
    let mut count = 0;
    let mut best = r;
    let mut target = None;
    let mut existing = false;
    let mut offer = |u: f64, v: f64, label: &str, pick: Fields| {
        let dist = (x - u).hypot(y - v);
        let node = pick.contains_key("index");
        if dist <= best + 1e-9 && (dist < best - 1e-9 || target.is_none() || (node && !existing)) {
            existing = node;
            best = dist;
            target = Some((u, v, label.to_owned(), pick));
        }
    };
    for (i, node) in doc.nodes.iter().enumerate() {
        if doc.is_hidden_node(i)
            || (sketch[i] && s.construction_vis == "hidden" && !s.peeking)
            || (s.director_enabled && states.get(&format!("n{i}")) == Some(&0))
        {
            continue;
        }
        let [status, a, b, c, d] = board.value(i);
        if status != 0. {
            continue;
        }
        let k = node.kind.as_str();
        if is_point_kind(k) {
            if mode == "density" || mode == "intersection" || (x - a).hypot(y - b) > r {
                continue;
            }
            let label = match k {
                "intersection" | "cross" | "meet" => "交点",
                "midpoint" => "中点",
                "footPoint" => "垂足",
                "contactPoint" => "切点",
                _ => "点",
            };
            offer(
                a,
                b,
                label,
                Fields::from([
                    ("kind".into(), J::String("node".into())),
                    ("index".into(), J::Number(i as f64)),
                ]),
            );
            continue;
        }
        if is_poly_kind(k) && mode == "point" {
            for (e, &n) in node.nums.iter().enumerate() {
                let m = node.nums[(e + 1) % node.nums.len()] as usize;
                let u = board.value(n as usize);
                let v = board.value(m);
                if ((u[1] + v[1]) / 2. - x).hypot((u[2] + v[2]) / 2. - y) <= r {
                    offer(
                        (u[1] + v[1]) / 2.,
                        (u[2] + v[2]) / 2.,
                        "中点",
                        pair("midpoint", Some(n as usize), m),
                    );
                }
            }
        }
        if !smapimath_core::board::accepts('l', k) && !is_circle_kind(k) {
            continue;
        }
        let q = board.world().projection(i, -1., x, y);
        if q.len() != 4 || q[3] > r * 1.5 {
            continue;
        }
        count += 1;
        if q[3] <= r {
            near.push((q[3], i));
        }
        if mode != "point" {
            continue;
        }
        if is_finite_line_kind(k) && node.nums.len() >= 2 {
            offer(
                (a + c) / 2.,
                (b + d) / 2.,
                "中点",
                pair(
                    "midpoint",
                    Some(node.nums[0] as usize),
                    node.nums[1] as usize,
                ),
            );
        }
        let Some((u, v)) = source else { continue };
        if is_line_kind(k) {
            let (dx, dy) = (c - a, d - b);
            let t = ((u - a) * dx + (v - b) * dy) / (dx * dx + dy * dy);
            if (is_finite_line_kind(k) && !(0. ..=1.).contains(&t)) || (k == "ray" && t < 0.) {
                continue;
            }
            offer(a + t * dx, b + t * dy, "垂足", pair("footPoint", src, i));
        } else {
            let (dx, dy) = (u - a, v - b);
            let ratio = c * c / (dx * dx + dy * dy);
            if ratio > 1. {
                continue;
            }
            for sign in [-1., 1.] {
                let h = sign * (ratio * (1. - ratio)).sqrt();
                let mut p = pair("contactPoint", src, i);
                p.insert("sign".into(), J::Number(sign));
                offer(a + dx * ratio - dy * h, b + dy * ratio + dx * h, "切点", p);
            }
        }
    }
    if mode == "point" || mode == "intersection" {
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(10);
        for (n, &(_, i)) in near.iter().enumerate() {
            for &(_, j) in &near[..n] {
                let (i, j) = (i.min(j), i.max(j));
                let branches =
                    if is_line_kind(&doc.nodes[i].kind) && is_line_kind(&doc.nodes[j].kind) {
                        1
                    } else {
                        2
                    };
                for branch in 0..branches {
                    let p = board.world().crossing_index(i, j, branch);
                    if p.first() != Some(&0.) {
                        continue;
                    }
                    let mut pick = pair("intersection", Some(i), j);
                    pick.insert("branch".into(), J::Number(branch as f64));
                    offer(p[1], p[2], "交点", pick);
                }
            }
        }
    }
    let mut out = Fields::from([("crowded".into(), J::Bool(count >= 3))]);
    if let Some((x, y, label, mut p)) = target {
        p.insert("x".into(), J::Number(x));
        p.insert("y".into(), J::Number(y));
        p.insert("label".into(), J::String(label));
        out.insert("target".into(), J::Object(p));
    }
    out
}

pub(super) fn preview(s: &Session, req: &J, r: f64, view: [f64; 4]) -> Result<Fields, String> {
    let tool = req.get("tool").and_then(J::as_str).unwrap_or("");
    let picks: Vec<_> = req
        .get("picks")
        .and_then(J::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(parse_pick)
        .collect();
    let mut b = Board::default();
    let start = s.board.document().nodes.len();
    b.replace(s.board.document().clone())
        .map_err(str::to_owned)?;
    b.construct_tool(tool, &picks, 0., "", &[], r, view)
        .map_err(str::to_owned)?;
    if tool == "fold" {
        b.set_fold(b.document().nodes.len() - 1, 180.);
    }
    let mut paths = vec![];
    for (i, n) in b.document().nodes.iter().enumerate().skip(start) {
        let [status, x, y, u, v] = b.value(i);
        if status != 0. {
            continue;
        }
        let k = n.kind.as_str();
        let shape = if is_point_kind(k) {
            vec![0., x, y]
        } else if is_finite_line_kind(k) {
            vec![1., x, y, u, v]
        } else if k == "lineAngle" {
            let a = b.value(n.nums[0] as usize);
            let c = b.value(n.nums[1] as usize);
            let start = (a[4] - a[2]).atan2(a[3] - a[1]);
            let end = (c[4] - c[2]).atan2(c[3] - c[1]);
            let pi = std::f64::consts::PI;
            let angle = (end - start + pi / 2.).rem_euclid(pi) - pi / 2.;
            if angle.abs() < 1e-9 {
                continue;
            }
            vec![5., x, y, start, angle]
        } else if is_line_kind(k) {
            vec![2., x, y, u, v]
        } else if is_circle_kind(k) {
            vec![3., x, y, u]
        } else if is_poly_kind(k) {
            let mut p = vec![4.];
            for &id in &n.nums {
                let a = b.value(id as usize);
                p.extend([a[1], a[2]]);
            }
            p
        } else {
            continue;
        };
        if shape.iter().all(|v| v.is_finite()) {
            paths.push(J::Array(shape.into_iter().map(J::Number).collect()));
        }
    }
    Ok(Fields::from([("paths".into(), J::Array(paths))]))
}
