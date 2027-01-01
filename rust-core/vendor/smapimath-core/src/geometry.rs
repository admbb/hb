use super::*;
use std::f64::consts::PI;

impl P {
    fn unit(self) -> P {
        let n = self.0.hypot(self.1);
        if n == 0. || !n.is_finite() { return P(0., 0.); }
        P(self.0 / n, self.1 / n)
    }
    fn rot(self, a: f64) -> P {
        self * a.cos() + self.normal() * a.sin()
    }
    fn angle(self, q: P) -> f64 {
        self.normal().dot(q).atan2(self.dot(q)).rem_euclid(TAU)
    }
    pub(super) fn valid(self) -> bool {
        self.0.is_finite() && self.1.is_finite()
    }
}
fn through(a: P, b: P, c: P) -> P {
    let (v, w) = (b - a, c - a);
    let d = 2. * v.normal().dot(w);
    if d.abs() < 1e-12 * v.len() * w.len() {
        return P(f64::NAN, f64::NAN);
    }
    a + (v.normal() * w.dot(w) - w.normal() * v.dot(v)) * (1. / d)
}
#[derive(Clone, Default)]
pub(super) struct Spec {
    pub kind: String,
    pub refs: Vec<f64>,
    pub count: usize,
}
#[derive(Clone, Default)]
pub(super) enum Path {
    #[default]
    Empty,
    Poly(Vec<P>, bool),
    Arc(P, P, f64),
    Focus(P, P, f64, f64, f64),
    Five(Mat, Mat),
    Samples(Vec<f64>),
}
use Path::*;
impl Path {
    fn at(&self, t: f64) -> P {
        match *self {
            Arc(o, v, a) => o + v.rot(a * t.clamp(0., 1.)),
            Focus(f, u, d, k, h) => f + u.rot(t) * (d / (1. + k * t.cos() + h * t.sin())),
            Five(m, _) => {
                let w = component(m[0], t);
                P(component(m[1], t) / w, component(m[2], t) / w)
            }
            _ => P(f64::NAN, f64::NAN),
        }
    }
    fn limit(&self) -> f64 {
        match self {
            Arc(..) => 1.,

            _ => TAU,
        }
    }
    pub(super) fn edge(&self, i: usize) -> Shape {
        if let Poly(pts, closed) = self {
            if !pts.is_empty() && i < pts.len() && (*closed || i + 1 < pts.len()) {
                return line(pts[i], pts[(i + 1) % pts.len()], true);
            }
        }
        NONE
    }
    fn denom(&self, t: f64) -> f64 {
        match *self {
            Focus(_, _, _, k, h) => 1. + k * t.cos() + h * t.sin(),
            Five(m, _) => component(m[0], t),
            _ => 1.,
        }
    }
    fn denom_poles(&self) -> Vec<f64> {
        let (a_c, b_c, c_c) = match *self {
            Focus(_, _, _, k, h) => (1., k, h),
            Five(m, _) => (m[0][0], m[0][1], m[0][2]),
            _ => return vec![],
        };
        let amp = b_c.hypot(c_c);
        if amp <= 1e-12 || a_c.abs() > amp + 1e-12 {
            return vec![];
        }
        let phi = c_c.atan2(b_c);
        let alpha = (-a_c / amp).clamp(-1., 1.).acos();
        let mut poles = vec![(phi + alpha).rem_euclid(TAU), (phi - alpha).rem_euclid(TAU)];
        poles.sort_by(f64::total_cmp);
        poles.dedup_by(|x, y| (*x - *y).abs() < 1e-9 || (TAU - (*x - *y).abs()) < 1e-9);
        poles
    }
    pub fn sample_in_box(&self, box_rect: &[f64], scale: f64) -> Vec<f64> {
        if !matches!(self, Focus(..) | Five(..)) || box_rect.len() != 4 || scale <= 0. {
            return self.sample();
        }
        let (l, t_top, r, b_bot) = (box_rect[0], box_rect[1], box_rect[2], box_rect[3]);
        if !(r > l && t_top > b_bot && (l + t_top + r + b_bot).is_finite()) {
            return self.sample();
        }
        let pad = 6. / scale;
        let (xl, yt, xr, yb) = (l - pad, t_top + pad, r + pad, b_bot - pad);
        let span = (xr - xl).hypot(yt - yb);
        let (cx, cy) = ((xl + xr) * 0.5, (yb + yt) * 0.5);
        let near_box = |p: P| p.valid() && (p.0 - cx).hypot(p.1 - cy) <= 4. * span;
        let poles = self.denom_poles();
        let eps = 1e-5;
        let intervals: Vec<(f64, f64, bool)> = match poles.len() {
            0 => vec![(0., TAU, false)],
            1 => vec![(poles[0] + eps, poles[0] + TAU - eps, true)],
            _ => vec![
                (poles[0] + eps, poles[1] - eps, true),
                (poles[1] + eps, poles[0] + TAU - eps, true),
            ],
        };
        let mut out: Vec<f64> = Vec::new();
        let mut last_emitted: Option<P> = None;
        let chain_tol = 1e-3 / scale.max(1.);
        let mut budget = 14000usize;
        for (ia, ib, open) in intervals {
            if ib <= ia + 1e-9 {
                continue;
            }
            if !out.is_empty() && out.last().is_some_and(|v| v.is_finite()) {
                out.extend([f64::NAN, f64::NAN]);
                last_emitted = None;
            }
            let n_seed = 48usize;
            let map_u = |u: f64| -> f64 {
                if open {
                    // Cluster seeds near both pole endpoints so asymptotes reach viewport edges smoothly
                    let s = 0.5 * (1. - (PI * u).cos());
                    ia + (ib - ia) * s
                } else {
                    ia + (ib - ia) * u
                }
            };
            let mut stack: Vec<(f64, P, f64, P, u8)> = Vec::new();
            for j in (0..n_seed).rev() {
                let t0 = map_u(j as f64 / n_seed as f64);
                let t1 = map_u((j + 1) as f64 / n_seed as f64);
                let p0 = self.at(t0);
                let p1 = self.at(t1);
                stack.push((t0, p0, t1, p1, 0));
            }
            while let Some((t0, p0, t1, p1, depth)) = stack.pop() {
                if budget == 0 || out.len() >= 16370 {
                    return out;
                }
                budget -= 1;
                let tm = 0.5 * (t0 + t1);
                let pm = self.at(tm);
                let all_out = |cond: fn(P) -> bool| p0.valid() && pm.valid() && p1.valid() && cond(p0) && cond(pm) && cond(p1);
                if depth >= 3 {
                    let out_l = p0.valid() && pm.valid() && p1.valid() && p0.0 < xl && pm.0 < xl && p1.0 < xl;
                    let out_r = p0.valid() && pm.valid() && p1.valid() && p0.0 > xr && pm.0 > xr && p1.0 > xr;
                    let out_b = p0.valid() && pm.valid() && p1.valid() && p0.1 < yb && pm.1 < yb && p1.1 < yb;
                    let out_t = p0.valid() && pm.valid() && p1.valid() && p0.1 > yt && pm.1 > yt && p1.1 > yt;
                    let _ = all_out;
                    if out_l || out_r || out_b || out_t {
                        last_emitted = None;
                        continue;
                    }
                }
                let chord = p1 - p0;
                let clen = chord.len();
                let mid_err = if pm.valid() && p0.valid() && p1.valid() {
                    if clen > 1e-12 {
                        ((pm - p0).normal().dot(chord)).abs() / clen * scale
                    } else {
                        (pm - p0).len() * scale
                    }
                } else {
                    f64::INFINITY
                };
                let d0 = self.denom(t0);
                let d1 = self.denom(t1);
                let dm = self.denom(tm);
                let crosses_pole = (d0 * dm <= 0.) || (dm * d1 <= 0.) || !p0.valid() || !p1.valid() || !pm.valid();
                let any_near = near_box(p0) || near_box(pm) || near_box(p1);
                let need_sub = depth < 14
                    && (crosses_pole
                        || (any_near && (mid_err > 0.45 || clen * scale > 28.))
                        || depth < 5);
                if need_sub {
                    if crosses_pole && depth >= 11 {
                        last_emitted = None;
                        continue;
                    }
                    stack.push((tm, pm, t1, p1, depth + 1));
                    stack.push((t0, p0, tm, pm, depth + 1));
                    continue;
                }
                if crosses_pole || !p0.valid() || !p1.valid() {
                    last_emitted = None;
                    continue;
                }
                if let Some((ca, cb)) = clip_segment_to_box(p0, p1, xl, yt, xr, yb) {
                    if let Some(prev) = last_emitted {
                        if (ca - prev).len() > chain_tol {
                            out.extend([f64::NAN, f64::NAN, ca.0, ca.1]);
                        }
                    } else {
                        if !out.is_empty() && out.last().is_some_and(|v| v.is_finite()) {
                            out.extend([f64::NAN, f64::NAN]);
                        }
                        out.extend([ca.0, ca.1]);
                    }
                    out.extend([cb.0, cb.1]);
                    last_emitted = Some(cb);
                } else {
                    last_emitted = None;
                }
            }
        }
        out
    }
    pub fn sample(&self) -> Vec<f64> {
        let mut v = vec![];
        match self {
            Empty => {}
            Samples(pts) => return pts.clone(),
            Poly(pts, _) => {
                for p in pts {
                    v.extend([p.0, p.1])
                }
            }
            _ => {
                let n = if matches!(self, Arc(..)) { 192 } else { 900 };
                let mut prev = 0.;
                for i in 0..=n {
                    let t = self.limit() * i as f64 / n as f64;
                    let d = self.denom(t);
                    let p = self.at(t);
                    if d * prev < 0. || d.abs() < 1e-10 || !p.valid() {
                        v.extend([f64::NAN; 2])
                    }
                    if p.valid() && d.abs() >= 1e-10 {
                        v.extend([p.0, p.1])
                    }
                    prev = d;
                }
            }
        }
        v
    }
}
// Use the pencil of line pairs AB·CD and AC·BD through four points.
// Normalize the homogeneous quadratic form before diagonalizing it, so a
// saved angle uses the same principal-axis convention at every zoom level.
pub(super) type Mat = [[f64; 3]; 3];
fn five(p: &[P]) -> Path {
    if p.len() != 5 || p.iter().any(|q| !q.valid()) {
        return Empty;
    }
    let join = |i: usize, j: usize| {
        let a = p[i];
        let b = p[j];
        [a.normal().dot(b), a.1 - b.1, b.0 - a.0]
    };
    let pair = |a: [f64; 3], b: [f64; 3]| -> Mat {
        std::array::from_fn(|i| std::array::from_fn(|j| a[i] * b[j] + a[j] * b[i]))
    };
    let x = pair(join(0, 1), join(2, 3));
    let y = pair(join(0, 2), join(1, 3));
    let last = [1., p[4].0, p[4].1];
    let eval = |m: Mat| -> f64 {
        let mut v = 0.;
        for i in 0..3 {
            for j in 0..3 {
                v += m[i][j] * last[i] * last[j]
            }
        }
        v
    };
    let (a, b) = (eval(y), eval(x));
    let mut matrix: Mat =
        std::array::from_fn(|i| std::array::from_fn(|j| a * x[i][j] - b * y[i][j]));
    let scale = matrix.iter().flatten().map(|v| v.abs()).fold(0., f64::max);
    if scale == 0. {
        return Empty;
    }
    for v in matrix.iter_mut().flatten() {
        *v /= scale
    }
    let quad_matrix = matrix;
    let mut basis: Mat = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for _ in 0..32 {
        let mut done = true;
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            let cross = matrix[i][j];
            if cross.abs() < 1e-15 {
                continue;
            }
            done = false;
            let (s, c) = (0.5 * (2. * cross).atan2(matrix[i][i] - matrix[j][j])).sin_cos();
            let rotate = |u: f64, v: f64| (c * u + s * v, c * v - s * u);
            for row in matrix.iter_mut().chain(basis.iter_mut()) {
                (row[i], row[j]) = rotate(row[i], row[j])
            }
            for k in 0..3 {
                (matrix[i][k], matrix[j][k]) = rotate(matrix[i][k], matrix[j][k])
            }
            matrix[i][j] = 0.;
            matrix[j][i] = 0.;
        }
        if done {
            break;
        }
    }
    let d = [matrix[0][0], matrix[1][1], matrix[2][2]];
    if d.iter().any(|v| v.abs() < 1e-14) {
        return Empty;
    }
    let order = if d[1] * d[0] < 0. {
        if d[2] * d[0] < 0. {
            [0, 1, 2]
        } else {
            [1, 0, 2]
        }
    } else if d[2] * d[0] < 0. {
        [2, 1, 0]
    } else {
        return Empty;
    };
    Five(basis.map(|row| order.map(|j| row[j] / d[j].abs().sqrt())), quad_matrix)
}
fn component(row: [f64; 3], t: f64) -> f64 {
    row[0] + row[1] * t.cos() + row[2] * t.sin()
}
fn coefficient_line(n: P, k: f64) -> Shape {
    let d = n.normal() * (-1. / n.dot(n));
    let foot = n * (k / n.dot(n));
    line(foot - d * 2., foot - d, false)
}

fn clip_segment_to_box(p0: P, p1: P, l: f64, t_top: f64, r: f64, b_bot: f64) -> Option<(P, P)> {
    let dx = p1.0 - p0.0;
    let dy = p1.1 - p0.1;
    let mut u0 = 0.0f64;
    let mut u1 = 1.0f64;
    for (p, q) in [
        (-dx, p0.0 - l),
        (dx, r - p0.0),
        (-dy, p0.1 - b_bot),
        (dy, t_top - p0.1),
    ] {
        if p.abs() < 1e-15 {
            if q < 0. {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0. {
                if t > u1 {
                    return None;
                }
                if t > u0 {
                    u0 = t;
                }
            } else {
                if t < u0 {
                    return None;
                }
                if t < u1 {
                    u1 = t;
                }
            }
        }
    }
    if u0 > u1 {
        return None;
    }
    Some((
        P(p0.0 + u0 * dx, p0.1 + u0 * dy),
        P(p0.0 + u1 * dx, p0.1 + u1 * dy),
    ))
}

pub fn nearest(f: impl Fn(f64) -> P, p: P, l: f64, r: f64, n: usize) -> (f64, P) {
    let mut t = l;
    let mut best = f64::INFINITY;
    let mut w = (r - l) / n as f64;
    for pass in 0..10 {
        let center = t;
        let count = if pass == 0 { n } else { 16 };
        for j in 0..=count {
            let u = if pass == 0 {
                l + w * j as f64
            } else {
                (center + w * (j as f64 - 8.) / 8.).clamp(l, r)
            };
            let dist = (p - f(u)).len();
            if dist < best {
                best = dist;
                t = u
            }
        }
        if pass > 0 {
            w /= 6.
        }
    }
    (t, f(t))
}
impl World {
    pub fn define(&mut self, i: usize, k: &str, r: &[f64], count: usize) -> bool {
        if i >= MAX_NODES
            || r.len() > 32
            || count > r.len()
            || !r.iter().all(|v| v.is_finite())
            || r[..count]
                .iter()
                .any(|v| *v < 0. || *v >= i as f64 || v.fract() != 0.)
        {
            return false;
        }
        if self.specs.len() <= i {
            self.specs.resize_with(i + 1, Default::default);
        }
        self.specs[i] = Spec {
            kind: k.into(),
            refs: r.to_vec(),
            count,
        };
        self.inputs.clear();
        true
    }
    pub fn path(&self, i: usize) -> Vec<f64> {
        self.paths.get(i).map_or_else(Vec::new, Path::sample)
    }
    pub fn path_in_box(&self, i: usize, b: &[f64], scale: f64) -> Vec<f64> {
        self.paths
            .get(i)
            .map_or_else(Vec::new, |p| p.sample_in_box(b, scale))
    }
    pub fn limit(&self, i: usize) -> f64 {
        self.paths.get(i).map_or(1., Path::limit)
    }
    pub(super) fn bounded(&self, i: usize, q: P) -> bool {
        if self.kind(i) == "ray" {
            if let Line(p, d, _) = self.value(i) {
                return (q - p).dot(d) >= -1e-10;
            }
        }
        true
    }
    pub(super) fn kind(&self, i: usize) -> &str {
        self.specs.get(i).map_or("", |s| s.kind.as_str())
    }
    pub(super) fn on(&self, i: usize, e: f64, t: f64) -> Shape {
        if e >= 0. {
            return at(self.paths.get(i).map_or(NONE, |p| p.edge(e as usize)), t);
        }
        if let Some(p @ (Arc(..) | Focus(..) | Five(..))) = self.paths.get(i) {
            return point(p.at(t));
        }
        at(
            self.value(i),
            if self.kind(i) == "ray" { t.max(0.) } else { t },
        )
    }
    pub fn location(&self, i: usize, e: f64, t: f64) -> Vec<f64> {
        self.on(i, e, t).row()[1..3].to_vec()
    }
    pub fn projection(&self, i: usize, e: f64, x: f64, y: f64) -> Vec<f64> {
        let Some(path) = self.paths.get(i) else {
            return vec![];
        };
        let p = P(x, y);
        let (t, q) = if matches!(path, Arc(..) | Focus(..) | Five(..)) {
            nearest(
                |u| path.at(u),
                p,
                0.,
                path.limit(),
                if matches!(path, Arc(..)) { 20 } else { 240 },
            )
        } else {
            let s = if e >= 0. {
                path.edge(e as usize)
            } else {
                self.value(i)
            };
            let t = match s {
                Line(a, d, seg) => {
                    let u = (p - a).dot(d) / d.dot(d);
                    if seg {
                        u.clamp(0., 1.)
                    } else if self.kind(i) == "ray" {
                        u.max(0.)
                    } else {
                        u
                    }
                }
                Circle(c, _) => {
                    let v = p - c;
                    v.1.atan2(v.0) / TAU
                }
                _ => return vec![],
            };
            let Pt(q) = at(s, t) else { return vec![] };
            (t, q)
        };
        vec![t, q.0, q.1, (p - q).len()]
    }
    pub(super) fn extended(&mut self, i: usize) -> Shape {
        let Some(spec) = self.specs.get(i) else {
            return NONE;
        };
        let k = spec.kind.as_str();
        let r = &spec.refs;
        let val = |j: usize| r.get(j).copied().unwrap_or(0.);
        let (x, y, z) = (val(0), val(1), val(2));
        let (a, b) = (x as usize, y as usize);
        let pts: Vec<_> = r[..spec.count]
            .iter()
            .map(|v| match self.value(*v as usize) {
                Pt(p) => p,
                _ => P(f64::NAN, f64::NAN),
            })
            .collect();
        let p = |j: usize| pts.get(j).copied().unwrap_or(P(f64::NAN, f64::NAN));
        let (u, v, w) = (p(0), p(1), p(2));
        if k != "locus"
            && r[..spec.count]
                .iter()
                .any(|&parent| matches!(self.value(parent as usize), Bad(_)))
        {
            return NONE;
        }
        let mut path = Empty;
        let mut metric = f64::NAN;
        let shape = match k {
            "ray" | "arrow" => line(u, v, k == "arrow"),
            "distance" => {
                metric = (u - v).len();
                point((u + v) * 0.5)
            }
            "angle" | "bisector" => {
                let l = (u - v).unit();
                let h = (w - v).unit();
                if l.len() == 0. || h.len() == 0. { return DEGENERATE; }
                let ang = l.angle(h);
                if !ang.is_finite() {
                    return DEGENERATE;
                }
                if k == "angle" {
                    metric = ang.to_degrees();
                    path = if (metric - 90.).abs() < 1e-3 {
                        Poly(vec![v + l * 0.45, v + (l + h) * 0.45, v + h * 0.45], false)
                    } else {
                        Arc(v, l * 0.45, ang)
                    };
                    point(v)
                } else {
                    line(v, v + l.rot(ang / 2.), false)
                }
            }
            "normalBisector" => {
                let d = v - u;
                let n = d.normal() * (1. / d.dot(d));
                let m = d * ((v.dot(v) - u.dot(u)) / (2. * d.dot(d)));
                line(m - n * 2., m - n, false)
            }
            "fit" => {
                let avg = pts.iter().fold(P(0., 0.), |s, p| s + *p) * (1. / pts.len() as f64);
                let mut xx = 0.;
                let mut xy = 0.;
                for &q in &pts {
                    let d = q - avg;
                    xx += d.0 * d.0;
                    xy += d.0 * d.1
                }
                if xx < 1e-14 {
                    coefficient_line(P(1., 0.), avg.0)
                } else {
                    let m = xy / xx;
                    coefficient_line(P(m, -1.), m * avg.0 - avg.1)
                }
            }
            "poly" | "chain" => {
                if !pts.iter().all(|p| p.valid()) {
                    return NONE;
                }
                metric = pts
                    .iter()
                    .zip(pts.iter().cycle().skip(1))
                    .map(|(a, b)| a.normal().dot(*b))
                    .sum::<f64>()
                    .abs()
                    / 2.;
                path = Poly(pts, k == "poly");
                point(u)
            }
            "measureArea" | "slopeMark" => match self.value(a) {
                Line(p, d, _) => {
                    metric = d.1 / d.0;
                    point(p)
                }
                Circle(c, r) => {
                    metric = PI * r * r;
                    point(c)
                }
                Pt(p) => {
                    metric = self.metrics[a];
                    point(p)
                }
                _ => NONE,
            },
            "centerPoint" => {
                if let Circle(c, _) = self.value(a) {
                    point(c)
                } else if let Some(props) = conic::analyze_conic(
                    self.value(a),
                    self.paths.get(a).unwrap_or(&Empty),
                ) {
                    props.center.map_or(NONE, point)
                } else {
                    NONE
                }
            }
            "circumcircle" => {
                let c = through(u, v, w);
                circle(c, (u - c).len())
            }
            "incircle" => {
                let (l, m, n) = ((v - w).len(), (u - w).len(), (u - v).len());
                let s = l + m + n;
                circle(
                    (u * l + v * m + w * n) * (1. / s),
                    (v - u).normal().dot(w - u).abs() / s,
                )
            }
            "compass" => circle(w, (u - v).len()),
            "inverse" | "contactPoint" | "contactLine" | "polarLine" => {
                if let Circle(c, r) = self.value(b) {
                    let d = u - c;
                    let s = r * r / d.dot(d);
                    let foot = c + d * s;
                    match k {
                        "inverse" => point(foot),
                        "contactPoint" if s <= 1. + 1e-10 => {
                            point(foot + d.normal() * (z * (s * (1. - s)).max(0.).sqrt()))
                        }
                        "contactPoint" => NONE,
                        _ => coefficient_line(d * (-1.), -foot.dot(d)),
                    }
                } else if k != "inverse" {
                    if let Some(q) = conic::conic_matrix(
                        self.value(b),
                        self.paths.get(b).unwrap_or(&Empty),
                    ) {
                        match k {
                            "contactPoint" => {
                                let tpts = conic::tangent_points(u, &q);
                                if tpts.len() == 1 {
                                    if z <= 0. {
                                        point(tpts[0])
                                    } else {
                                        NONE
                                    }
                                } else if tpts.len() >= 2 {
                                    point(if z < 0. { tpts[0] } else { tpts[1] })
                                } else {
                                    NONE
                                }
                            }
                            _ => conic::polar_line(u, &q)
                                .map_or(NONE, |(p0, p1)| line(p0, p1, false)),
                        }
                    } else {
                        NONE
                    }
                } else {
                    NONE
                }
            }
            "shift" => point(u + P(y, z)),
            "scale" => point(v + (u - v) * z),
            "rotate" => point(v + (u - v).rot(z.to_radians())),
            "translated" => {
                if let Line(_, d, _) = self.value(b) {
                    point(u + d)
                } else {
                    NONE
                }
            }
            "commonTangent" => {
                let (Circle(o,r),Circle(q,s))=(self.value(a),self.value(b)) else {return NONE};
                let d=q-o;
                if d.len() < 1e-10 { return DEGENERATE; }
                let c=(r-z*s)/d.len();
                if c.abs()>1.+1e-10 {return DEGENERATE}
                let n=d.unit()*c+d.unit().normal()*(val(3)*(1.-c*c).max(0.).sqrt());
                let p=o+n*r;
                line(p,p+n.normal(),false)
            }
            "lineAngle" | "lineBisector" => {
                let (Line(o,d,_),Line(q,e,_))=(self.value(a),self.value(b)) else {return NONE};
                let l=d.unit();
                let h=e.unit()*if d.dot(e)<0. {-1.} else {1.};
                let cross=l.normal().dot(h);
                if cross.abs()<1e-10 {
                    if k=="lineAngle" {metric=0.;point(o)} else {return DEGENERATE}
                } else {
                    let c=o+l*((q-o).normal().dot(h)/cross);
                    if k=="lineAngle" {
                        metric=cross.abs().atan2(l.dot(h)).to_degrees();
                        point(c)
                    } else { line(c,c+l+h,false) }
                }
            }
            "foldPoint" | "footPoint" => {
                let Line(c,d,_)=self.value(b) else {return NONE};
                let h=c+d*((u-c).dot(d)/d.dot(d));
                let r=u-h;
                if r.len()<1e-12 || z==0. && k=="foldPoint" {point(u)}
                else if k=="footPoint" {point(h)}
                else if z==180. {point(h*2.-u)}
                else {
                    let theta=z.to_radians();
                    let lift=r.len()*theta.sin();
                    let scale=1./(1.-lift/(40.+4.*r.len()));
                    // Oblique view keeps a vertical crease legible at 90 degrees.
                    point(h+(r*theta.cos()+(P(0.,0.16)+r.unit()*0.09)*lift)*scale)
                }
            }
            "reflect" => {
                if let Line(c, d, _) = self.value(b) {
                    point((c + d * ((u - c).dot(d) / d.dot(d))) * 2. - u)
                } else {
                    NONE
                }
            }
            "semicircle" | "arc" | "sector" | "circumcirclearc" | "circumcirclesector" => {
                let (o, start, end) = if k == "semicircle" {
                    ((u + v) * 0.5, v, u)
                } else if k.starts_with("circum") {
                    let c = through(u, v, w);
                    if (u - c).angle(v - c) < (u - c).angle(w - c) {
                        (c, u, w)
                    } else {
                        (c, w, u)
                    }
                } else {
                    (u, v, w)
                };
                let sweep = (start - o).angle(end - o);
                if !sweep.is_finite()
                    || (start - o).len() < 1e-12
                    || (end - o).len() < 1e-12
                    || sweep < 1e-12
                {
                    return DEGENERATE;
                }
                path = Arc(o, start - o, sweep);
                point(o)
            }
            "ellipse" | "hyperbola" => {
                let d = (v - u).len() / 2.;
                let m = (u - w).len();
                let n = (v - w).len();
                let dir = if d == 0. { P(1., 0.) } else { (v - u).unit() };
                if k == "ellipse" {
                    let h = (m + n) / 2.;
                    if h <= d + 1e-12 {
                        return DEGENERATE;
                    }
                    path = Focus(u, dir, (h * h - d * d) / h, -d / h, 0.)
                } else {
                    let h = (m - n).abs() / 2.;
                    if h < 1e-12 || h >= d {
                        return DEGENERATE;
                    }
                    path = Focus(u, dir, (d * d - h * h) / h, d / h, 0.)
                }
                point(u)
            }
            "parabola" => {
                if let Line(l, d, _) = self.value(b) {
                    let normal = d.unit().normal();
                    let h = (u - l).dot(normal);
                    if h.abs() < 1e-12 {
                        return DEGENERATE;
                    }
                    path = Focus(u, d.unit(), h.abs(), 0., -h.signum());
                    point(u)
                } else {
                    NONE
                }
            }
            "conic" => {
                if pts.len() != 5 {
                    return NONE;
                }
                path = five(&pts);
                if matches!(path, Empty) {
                    return DEGENERATE;
                }
                point(u)
            }
            "pen" | "noteText" => point(P(x, y)),
            "exprPoint" => {
                let Some(exprs) = self.node_exprs.get(i).filter(|v| v.len() == 2) else {
                    return NONE;
                };
                let geo = self.geo_env();
                let px = exprs[0].value_full(0., 0., &self.param_values, Some(&geo), self.angle_deg);
                let py = exprs[1].value_full(0., 0., &self.param_values, Some(&geo), self.angle_deg);
                point(P(px, py))
            }
            "exprLine" => {
                let Some(exprs) = self.node_exprs.get(i).filter(|v| v.len() == 3) else {
                    return NONE;
                };
                let geo = self.geo_env();
                let ea = exprs[0].value_full(0., 0., &self.param_values, Some(&geo), self.angle_deg);
                let eb = exprs[1].value_full(0., 0., &self.param_values, Some(&geo), self.angle_deg);
                let ec = exprs[2].value_full(0., 0., &self.param_values, Some(&geo), self.angle_deg);
                if !(ea + eb + ec).is_finite() || ea.hypot(eb) < 1e-12 {
                    return DEGENERATE;
                }
                metric = if eb.abs() > 1e-14 {
                    -ea / eb
                } else {
                    f64::NAN
                };
                coefficient_line(P(ea, eb), ec)
            }
            "exprCircle" => {
                let Some(exprs) = self.node_exprs.get(i).filter(|v| v.len() == 3) else {
                    return NONE;
                };
                let geo = self.geo_env();
                let cx = exprs[0].value_full(0., 0., &self.param_values, Some(&geo), self.angle_deg);
                let cy = exprs[1].value_full(0., 0., &self.param_values, Some(&geo), self.angle_deg);
                let rr = exprs[2].value_full(0., 0., &self.param_values, Some(&geo), self.angle_deg);
                circle(P(cx, cy), rr)
            }
            "exprScalar" => {
                let Some(exprs) = self.node_exprs.get(i).filter(|v| v.len() == 1) else {
                    return NONE;
                };
                let geo = self.geo_env();
                let val = exprs[0].value_full(0., 0., &self.param_values, Some(&geo), self.angle_deg);
                if !val.is_finite() {
                    return Bad(4);
                }
                metric = val;
                point(P(0., 0.))
            }
            "conicFocus" | "conicVertex" | "conicAsymptote" | "conicDirectrix"
            | "conicEccentricity" => {
                let idx = if k == "conicEccentricity" {
                    0usize
                } else {
                    y.round().max(0.) as usize
                };
                if let Some(props) = conic::analyze_conic(
                    self.value(a),
                    self.paths.get(a).unwrap_or(&Empty),
                ) {
                    match k {
                        "conicFocus" => props.foci.get(idx).copied().map_or(NONE, point),
                        "conicVertex" => props.vertices.get(idx).copied().map_or(NONE, point),
                        "conicAsymptote" => props
                            .asymptotes
                            .get(idx)
                            .copied()
                            .map_or(NONE, |(p0, p1)| line(p0, p1, false)),
                        "conicDirectrix" => props
                            .directrices
                            .get(idx)
                            .copied()
                            .map_or(NONE, |(p0, p1)| line(p0, p1, false)),
                        _ => {
                            if props.eccentricity.is_finite() {
                                metric = props.eccentricity;
                                point(P(0., 0.))
                            } else {
                                NONE
                            }
                        }
                    }
                } else {
                    NONE
                }
            }
            "locus" => {
                let samples = locus::compute_locus(self, a, b);
                if samples.is_empty() {
                    NONE
                } else {
                    path = Samples(samples);
                    point(P(0., 0.))
                }
            }
            "axisCross" => {
                self.axis_cross_shape(a, y.round().max(0.) as usize, z.round().max(0.) as usize)
            }
            "root" | "extreme" | "meet" | "cross" | "deriv" | "area" | "tangent"
            | "dynTangent" | "dynArea" | "areaBetween" | "curveAxis" => {
                return self.analysis_node(i);
            }
            _ => NONE,
        };
        self.metrics[i] = metric;
        self.paths[i] = path;
        shape
    }
    pub(super) fn axis_cross_shape(&self, i: usize, axis: usize, branch: usize) -> Shape {
        let axis_line = if axis == 0 {
            Line(P(0., 0.), P(1., 0.), false)
        } else {
            Line(P(0., 0.), P(0., 1.), false)
        };
        let axis_dir = if axis == 0 { P(1., 0.) } else { P(0., 1.) };
        let empty = Empty;
        let path = self.paths.get(i).unwrap_or(&empty);
        let val = self.value(i);
        let is_ext = matches!(path, Arc(..) | Focus(..) | Five(..));
        if matches!(val, Line(..)) && !is_ext {
            if branch > 0 {
                return NONE;
            }
            let q = intersect_bounded(
                val,
                self.linear_bounds(i, val),
                axis_line,
                LinearBounds::Infinite,
                false,
            );
            if let Pt(p) = q {
                if !self.bounded(i, p) {
                    return NONE;
                }
            }
            q
        } else if let Some(q) = conic::conic_matrix(val, path) {
            let pts: Vec<P> = conic::intersect_line_conic(P(0., 0.), axis_dir, &q)
                .into_iter()
                .filter(|&pt| conic::path_contains(path, pt))
                .collect();
            pts.get(branch).copied().map_or(NONE, point)
        } else {
            NONE
        }
    }
}
