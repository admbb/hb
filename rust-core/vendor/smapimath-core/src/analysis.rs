use super::*;
use geometry::{nearest, Path};
const NAN: f64 = f64::NAN;
pub fn slope(f: impl Fn(f64) -> f64, x: f64) -> f64 {
    let h = 1e-5 * (1. + x.abs());
    let y = f(x);
    if !y.is_finite() {
        return NAN;
    }
    let a = (y - f(x - h)) / h;
    let b = (f(x + h) - y) / h;
    if (a - b).abs() > 0.005 * (1. + a.abs() + b.abs()) {
        return NAN;
    }
    (a + b) / 2.
}
fn refine(f: &impl Fn(f64) -> f64, mut x: f64) -> f64 {
    for _ in 0..50 {
        let y = f(x);
        if !y.is_finite() {
            break;
        }
        let h = 1e-5 * (1. + x.abs());
        let d = (f(x + h) - f(x - h)) / (2. * h);
        if y.abs() < 1e-11 && (y == 0. || d.abs() < 1e-14 || (y / d).abs() < 1e-9) {
            return x;
        }
        if !d.is_finite() || d.abs() < 1e-15 {
            break;
        }
        x -= y / d;
        if !x.is_finite() || x.abs() > 1e7 {
            break;
        }
    }
    NAN
}
fn integral(f: impl Fn(f64) -> f64, a: f64, b: f64) -> f64 {
    if a == b {
        return 0.;
    }
    let mut last = NAN;
    for n in [64, 128, 256, 512, 1024, 2048, 4096] {
        let h = (b - a) / n as f64;
        let mut sum = f(a) + f(b);
        for j in 1..n {
            sum += f(a + j as f64 * h) * if j % 2 == 0 { 2. } else { 4. }
        }
        let v = sum * h / 3.;
        if !v.is_finite() {
            return NAN;
        }
        if (v - last).abs() < 1e-7 * (1. + v.abs()) {
            return v + (v - last) / 15.;
        }
        last = v
    }
    NAN
}
fn contour(expr: &Expr, p: &[f64], b: &[f64], scale: f64, geo: &GeoEnv, deg: bool) -> Vec<f64> {
    let (l, t, r, bot) = (b[0], b[1], b[2], b[3]);
    let w = (((r - l) * scale / 6.) as usize).clamp(32, 240);
    let h = (((t - bot) * scale / 6.) as usize).clamp(32, 180);
    let mut out = vec![];
    let mut row = vec![0.; w + 1];
    let dx = (r - l) / w as f64;
    let dy = (t - bot) / h as f64;
    for j in 0..=h {
        let y = bot + j as f64 * dy;
        let mut prev = NAN;
        for i in 0..=w {
            let x = l + i as f64 * dx;
            let cur = expr.value_full(x, y, p, Some(geo), deg);
            if j > 0 && i > 0 {
                let z = [prev, row[i], cur, row[i - 1]];
                let pts = [P(x - dx, y - dy), P(x, y - dy), P(x, y), P(x - dx, y)];
                let mut hits = vec![];
                for a in 0..4 {
                    let b = (a + 1) % 4;
                    if (z[a] < 0.) != (z[b] < 0.) && (z[a] + z[b]).is_finite() {
                        let mut u = pts[a];
                        let mut v = pts[b];
                        for _ in 0..9 {
                            let m = (u + v) * 0.5;
                            if (expr.value_full(m.0, m.1, p, Some(geo), deg) < 0.) == (z[a] < 0.) {
                                u = m
                            } else {
                                v = m
                            }
                        }
                        let q = (u + v) * 0.5;
                        if expr.value_full(q.0, q.1, p, Some(geo), deg).abs()
                            <= 0.02 * (z[a] - z[b]).abs() + 1e-10
                        {
                            hits.push(q)
                        }
                    }
                }
                if hits.len() == 4
                    && (expr.value_full(x - dx / 2., y - dy / 2., p, Some(geo), deg) < 0.)
                        != (z[0] < 0.)
                {
                    hits.rotate_left(1)
                }
                for pair in hits.chunks_exact(2) {
                    out.extend([pair[0].0, pair[0].1, pair[1].0, pair[1].1, NAN, NAN]);
                    if out.len() >= 49152 {
                        return out;
                    }
                }
            }
            prev = row[i];
            row[i] = cur;
        }
    }
    out
}
impl World {
    pub fn metadata(&self, i: usize) -> Vec<f64> {
        self.expr(i).map_or_else(Vec::new, |e| {
            vec![e.kind as f64, e.lo, e.hi, e.args as f64, e.deps as f64]
        })
    }
    pub fn plot(&self, i: usize, b: &[f64], scale: f64, derivative: bool) -> Vec<f64> {
        let Some(expr) = self.expr(i) else {
            return vec![];
        };
        if b.len() != 4 || scale <= 0. {
            return vec![];
        }
        let geo = self.geo_env();
        match expr.kind {
            4 => expr.ineq.as_ref().map_or_else(Vec::new, |iq| {
                iq.sample_boundaries(&self.param_values, Some(&geo), self.angle_deg, b, scale)
            }),
            3 => contour(expr, &self.param_values, b, scale, &geo, self.angle_deg),
            1 | 2 => {
                let n = (((b[2] - b[0]) * scale * 2.) as usize).clamp(720, 7500);
                let mut out = vec![];
                let mut prev = P(NAN, NAN);
                for j in 0..=n {
                    let t = expr.lo + (expr.hi - expr.lo) * j as f64 / n as f64;
                    let q = expr.xy_full(t, &self.param_values, Some(&geo), self.angle_deg);
                    if !q.valid() || (q - prev).len() * scale > 300. {
                        out.extend([NAN, NAN])
                    }
                    if q.valid() {
                        out.extend([q.0, q.1])
                    }
                    prev = q
                }
                out
            }
            _ => Expr::adaptive(
                |x| {
                    if derivative {
                        self.derivative(i, x)
                    } else {
                        self.eval(i, x)
                    }
                },
                b[0],
                b[2],
                scale,
                scale,
            ),
        }
    }
    pub fn derivative(&self, i: usize, x: f64) -> f64 {
        if let Some(expr) = self.expr(i) {
            if expr.kind == 0 {
                let geo = self.geo_env();
                if self.angle_deg {
                    if let Some(d1) = symbolic::differentiate(expr.tree(), true) {
                        return d1.calc(x, 0., &self.param_values, Some(&geo), true);
                    }
                } else if let Some(d1) = &expr.symbolic_d1 {
                    return d1.calc(x, 0., &self.param_values, Some(&geo), false);
                }
            }
        }
        slope(|t| self.eval(i, t), x)
    }
    pub fn integrate(&self, i: usize, a: f64, b: f64) -> f64 {
        integral(|x| self.eval(i, x), a, b)
    }
    fn extreme(&self, i: usize, x: f64) -> bool {
        let h = 0.0005 * (1. + x.abs());
        let y = self.eval(i, x);
        (self.eval(i, x - h) - y) * (self.eval(i, x + h) - y) > 0.
    }
    pub fn roots(&self, i: usize, l: f64, r: f64, extreme: bool) -> Vec<f64> {
        let f = |x| {
            if extreme {
                self.derivative(i, x)
            } else {
                self.eval(i, x)
            }
        };
        Self::scan(l, r, f, |z| !extreme || self.extreme(i, z))
    }
    pub fn discontinuities(&self, i: usize, l: f64, r: f64) -> Vec<f64> {
        let Some(expr) = self.expr(i) else {
            return vec![];
        };
        if expr.kind != 0 || !(l.is_finite() && r.is_finite() && r > l) {
            return vec![];
        }
        let n = 512usize;
        let dx = (r - l) / n as f64;
        let mut out: Vec<f64> = Vec::new();
        let mut found_x: Vec<f64> = Vec::new();
        let mut push_disc = |x: f64, yl: f64, yr: f64, kind: f64| {
            if found_x.iter().any(|&px| (px - x).abs() < 1e-4) || found_x.len() >= 32 {
                return;
            }
            found_x.push(x);
            out.extend([x, yl, yr, kind]);
        };
        for j in 0..n {
            let mut a = l + dx * j as f64;
            let mut b = a + dx;
            let ya = self.eval(i, a);
            let yb = self.eval(i, b);
            // 1. Vertical asymptote candidate (large sign change or exact pole hit)
            let asym_cand = (ya.is_finite()
                && yb.is_finite()
                && ya * yb < 0.
                && (ya.abs().min(yb.abs()) > 8. || (yb - ya).abs() > 80.))
                || (ya.is_finite() != yb.is_finite());
            if asym_cand {
                let xm = if ya.is_finite() && yb.is_finite() {
                    let sign_a = ya.signum();
                    for _ in 0..32 {
                        let m = 0.5 * (a + b);
                        let ym = self.eval(i, m);
                        if !ym.is_finite() {
                            a = m;
                            b = m;
                            break;
                        }
                        if ym.signum() == sign_a {
                            a = m;
                        } else {
                            b = m;
                        }
                        if b - a < 1e-7 {
                            break;
                        }
                    }
                    0.5 * (a + b)
                } else if !ya.is_finite() {
                    a
                } else {
                    b
                };
                let eps = 1e-4 * (1. + xm.abs());
                let yl = self.eval(i, xm - eps);
                let yr = self.eval(i, xm + eps);
                if (!yl.is_finite() || yl.abs() > 20.) && (!yr.is_finite() || yr.abs() > 20.) {
                    push_disc(xm, NAN, NAN, 0.0);
                    continue;
                }
            }
            // 2. Finite jump discontinuity candidate (e.g., piecewise If)
            if ya.is_finite() && yb.is_finite() && (yb - ya).abs() > 0.2 {
                let mut ja = a;
                let mut jb = b;
                let mut yja = ya;
                let mut yjb = yb;
                for _ in 0..28 {
                    let m = 0.5 * (ja + jb);
                    let ym = self.eval(i, m);
                    if !ym.is_finite() {
                        ja = jb;
                        break;
                    }
                    if (ym - yja).abs() > (yjb - ym).abs() {
                        jb = m;
                        yjb = ym;
                    } else {
                        ja = m;
                        yja = ym;
                    }
                    if jb - ja < 1e-6 {
                        break;
                    }
                }
                let xm = 0.5 * (ja + jb);
                let jump = (yjb - yja).abs();
                if jb - ja < 1e-5 && jump > 0.2 {
                    let eps = 2e-4 * (1. + xm.abs());
                    let l1 = self.eval(i, xm - eps);
                    let l2 = self.eval(i, xm - 2. * eps);
                    let r1 = self.eval(i, xm + eps);
                    let r2 = self.eval(i, xm + 2. * eps);
                    if l1.is_finite()
                        && l2.is_finite()
                        && r1.is_finite()
                        && r2.is_finite()
                        && (r1 - l1).abs() > 0.2
                        && (l1 - l2).abs() < 0.05 * (r1 - l1).abs()
                        && (r2 - r1).abs() < 0.05 * (r1 - l1).abs()
                    {
                        push_disc(xm, l1, r1, 1.0);
                    }
                }
            }
        }
        out
    }
    pub fn axis_crossings(&self, curve_idx: usize, axis: usize, lo: f64, hi: f64) -> Vec<f64> {
        let Some(expr) = self.expr(curve_idx) else {
            return vec![];
        };
        match expr.kind {
            0 => {
                if axis == 0 {
                    if lo < hi {
                        self.roots(curve_idx, lo, hi, false)
                    } else {
                        vec![]
                    }
                } else if self.eval(curve_idx, 0.).is_finite() {
                    vec![0.]
                } else {
                    vec![]
                }
            }
            1 | 2 => {
                let geo = self.geo_env();
                Self::scan(
                    expr.lo,
                    expr.hi,
                    |t| {
                        let p = expr.xy_full(t, &self.param_values, Some(&geo), self.angle_deg);
                        if axis == 0 {
                            p.1
                        } else {
                            p.0
                        }
                    },
                    |_| true,
                )
            }
            3 => {
                if !(lo < hi) {
                    return vec![];
                }
                let geo = self.geo_env();
                Self::scan(
                    lo,
                    hi,
                    |s| {
                        if axis == 0 {
                            expr.value_full(s, 0., &self.param_values, Some(&geo), self.angle_deg)
                        } else {
                            expr.value_full(0., s, &self.param_values, Some(&geo), self.angle_deg)
                        }
                    },
                    |_| true,
                )
            }
            _ => vec![],
        }
    }
    fn scan(l: f64, r: f64, f: impl Fn(f64) -> f64, accept: impl Fn(f64) -> bool) -> Vec<f64> {
        let mut out = vec![];
        let n = 1024;
        let step = (r - l) / n as f64;
        let mut a = NAN;
        let mut b = f(l);
        for j in 0..=n {
            let x = l + step * j as f64;
            let c = f(x + step);
            if b == 0. || b * c < 0. || b.abs() < a.abs() && b.abs() < c.abs() {
                let mut z = refine(&f, x);
                if !z.is_finite() && b * c < 0. {
                    let (mut u, mut v) = (x, x + step);
                    for _ in 0..56 {
                        let m = (u + v) / 2.;
                        if f(m) * b > 0. {
                            u = m
                        } else {
                            v = m
                        }
                    }
                    z = (u + v) / 2.
                }
                if z >= l - 1e-9
                    && z <= r + 1e-9
                    && f(z).abs() < 1e-7
                    && (f(z + 1e-4) != 0. || f(z - 1e-4) != 0.)
                    && accept(z)
                    && !out.iter().any(|q: &f64| (q - z).abs() < 1e-6)
                {
                    out.push(z);
                    if out.len() == 128 {
                        break;
                    }
                }
            }
            a = b;
            b = c
        }
        out.sort_by(f64::total_cmp);
        out
    }
    fn residual(&self, kind: &str, i: usize, j: usize, shape: Shape, x: f64) -> f64 {
        let f = |v| self.eval(i, v);
        match kind {
            "cross" => match self.expr(j) {
                Some(g) if g.kind == 3 => {
                    let geo = self.geo_env();
                    g.value_full(x, f(x), &self.param_values, Some(&geo), self.angle_deg)
                }
                _ => f(x) - self.eval(j, x),
            },
            "extreme" => self.derivative(i, x),
            "meet" => match shape {
                Circle(c, r) => (P(x, f(x)) - c).len() - r,
                Line(a, d, _) => (P(x, f(x)) - a).dot(d.normal()) / d.len(),
                _ => NAN,
            },
            _ => f(x),
        }
    }
    pub fn crossings(&self, kind: &str, i: usize, j: usize, l: f64, r: f64) -> Vec<f64> {
        if !matches!(kind, "meet" | "cross") || !(l < r) {
            return vec![];
        }
        let shape = if kind == "meet" { self.value(j) } else { NONE };
        Self::scan(
            l,
            r,
            |x| self.residual(kind, i, j, shape, x),
            |x| {
                let q = self.solve(kind, i, j, x, -1.);
                q[0].is_finite() && (q[0] - x).abs() < 1e-6
            },
        )
    }
    pub fn solve(&self, kind: &str, i: usize, j: usize, seed: f64, edge: f64) -> Vec<f64> {
        let shape = if edge >= 0. {
            self.paths.get(j).map_or(NONE, |p| p.edge(edge as usize))
        } else {
            self.value(j)
        };
        let f = |x| self.eval(i, x);
        let diff = |x| self.residual(kind, i, j, shape, x);
        let x = refine(&diff, seed);
        let y = f(x);
        if !x.is_finite()
            || !y.is_finite()
            || diff(x + 1e-4) == 0. && diff(x - 1e-4) == 0.
            || kind == "extreme" && !self.extreme(i, x)
        {
            return vec![NAN, NAN];
        }
        if kind == "meet" {
            if !self.bounded(j, P(x, y)) {
                return vec![NAN, NAN];
            }
            if let Line(a, d, true) = shape {
                let t = (P(x, y) - a).dot(d) / d.dot(d);
                if !(-1e-9..=1. + 1e-9).contains(&t) {
                    return vec![NAN, NAN];
                }
            }
        }
        vec![x, y]
    }
    pub(super) fn analysis_node(&mut self, i: usize) -> Shape {
        let s = &self.specs[i];
        let k = s.kind.as_str();
        let r = &s.refs;
        let a = r.first().copied().unwrap_or(0.) as usize;
        let b = r.get(1).copied().unwrap_or(0.);
        let c = r.get(2).copied().unwrap_or(0.);
        match k {
            "tangent" => {
                let d = self.derivative(a, b);
                self.metrics[i] = d;
                let p = P(b, self.eval(a, b));
                line(p, p + P(1., d), false)
            }
            "dynTangent" => {
                let Some(exprs) = self.node_exprs.get(i).filter(|v| v.len() == 1) else {
                    return NONE;
                };
                let geo = self.geo_env();
                let x0 = exprs[0].value_full(0., 0., &self.param_values, Some(&geo), self.angle_deg);
                if !x0.is_finite() {
                    return Bad(4);
                }
                let d = self.derivative(a, x0);
                let y0 = self.eval(a, x0);
                if !d.is_finite() || !y0.is_finite() {
                    return Bad(4);
                }
                self.metrics[i] = d;
                let p = P(x0, y0);
                line(p, p + P(1., d), false)
            }
            "deriv" => point(P(0., 0.)),
            "area" => {
                let v = self.integrate(a, b, c);
                if !v.is_finite() {
                    return Bad(4);
                }
                self.metrics[i] = v;
                let mut pts = vec![P(b, 0.)];
                for j in 0..=320 {
                    let x = b + (c - b) * j as f64 / 320.;
                    pts.push(P(x, self.eval(a, x)))
                }
                pts.push(P(c, 0.));
                self.paths[i] = Path::Poly(pts, true);
                point(P(b, 0.))
            }
            "dynArea" => {
                let Some(exprs) = self.node_exprs.get(i).filter(|v| v.len() == 2) else {
                    return NONE;
                };
                let geo = self.geo_env();
                let lo = exprs[0].value_full(0., 0., &self.param_values, Some(&geo), self.angle_deg);
                let hi = exprs[1].value_full(0., 0., &self.param_values, Some(&geo), self.angle_deg);
                if !lo.is_finite() || !hi.is_finite() {
                    return Bad(4);
                }
                let v = self.integrate(a, lo, hi);
                if !v.is_finite() {
                    return Bad(4);
                }
                self.metrics[i] = v;
                let mut pts = vec![P(lo, 0.)];
                for j in 0..=320 {
                    let x = lo + (hi - lo) * j as f64 / 320.;
                    pts.push(P(x, self.eval(a, x)))
                }
                pts.push(P(hi, 0.));
                self.paths[i] = Path::Poly(pts, true);
                point(P(lo, hi))
            }
            "areaBetween" => {
                let Some(exprs) = self.node_exprs.get(i).filter(|v| v.len() == 2) else {
                    return NONE;
                };
                let g_idx = b as usize;
                let geo = self.geo_env();
                let lo = exprs[0].value_full(0., 0., &self.param_values, Some(&geo), self.angle_deg);
                let hi = exprs[1].value_full(0., 0., &self.param_values, Some(&geo), self.angle_deg);
                if !lo.is_finite() || !hi.is_finite() {
                    return Bad(4);
                }
                let v = integral(|x| self.eval(a, x) - self.eval(g_idx, x), lo, hi);
                if !v.is_finite() {
                    return Bad(4);
                }
                self.metrics[i] = v;
                let mut pts = Vec::with_capacity(482);
                for j in 0..=240 {
                    let x = lo + (hi - lo) * j as f64 / 240.;
                    pts.push(P(x, self.eval(a, x)));
                }
                for j in (0..=240).rev() {
                    let x = lo + (hi - lo) * j as f64 / 240.;
                    pts.push(P(x, self.eval(g_idx, x)));
                }
                self.paths[i] = Path::Poly(pts, true);
                point(P(lo, hi))
            }
            "curveAxis" => {
                let axis = b.round().max(0.) as usize;
                let seed = c;
                let Some(expr) = self.expr(a) else {
                    return NONE;
                };
                match expr.kind {
                    0 => {
                        if axis == 1 {
                            let y = self.eval(a, 0.);
                            if y.is_finite() {
                                point(P(0., y))
                            } else {
                                NONE
                            }
                        } else {
                            let x = refine(&|v| self.eval(a, v), seed);
                            if x.is_finite() {
                                point(P(x, 0.))
                            } else {
                                NONE
                            }
                        }
                    }
                    1 | 2 => {
                        let geo = self.geo_env();
                        let t = refine(
                            &|u| {
                                let p =
                                    expr.xy_full(u, &self.param_values, Some(&geo), self.angle_deg);
                                if axis == 0 {
                                    p.1
                                } else {
                                    p.0
                                }
                            },
                            seed,
                        );
                        if t.is_finite() && t >= expr.lo - 1e-6 && t <= expr.hi + 1e-6 {
                            point(expr.xy_full(t, &self.param_values, Some(&geo), self.angle_deg))
                        } else {
                            NONE
                        }
                    }
                    3 => {
                        let geo = self.geo_env();
                        let s = refine(
                            &|u| {
                                if axis == 0 {
                                    expr.value_full(
                                        u,
                                        0.,
                                        &self.param_values,
                                        Some(&geo),
                                        self.angle_deg,
                                    )
                                } else {
                                    expr.value_full(
                                        0.,
                                        u,
                                        &self.param_values,
                                        Some(&geo),
                                        self.angle_deg,
                                    )
                                }
                            },
                            seed,
                        );
                        if s.is_finite() {
                            if axis == 0 {
                                point(P(s, 0.))
                            } else {
                                point(P(0., s))
                            }
                        } else {
                            NONE
                        }
                    }
                    _ => NONE,
                }
            }
            _ => {
                let (f, j, t) = match k {
                    "meet" => (b as usize, a, c),
                    "cross" => (a, b as usize, c),
                    _ => (a, 0, b),
                };
                let q = self.solve(k, f, j, t, r.get(3).copied().unwrap_or(-1.));
                point(P(q[0], q[1]))
            }
        }
    }
    pub fn curve_at(&self, i: usize, t: f64) -> Vec<f64> {
        let geo = self.geo_env();
        let q = self
            .expr(i)
            .map_or(P(NAN, NAN), |f| f.xy_full(t, &self.param_values, Some(&geo), self.angle_deg));
        vec![q.0, q.1]
    }
    pub(super) fn curve_project(&self, i: usize, p: P, span: f64) -> Vec<f64> {
        let Some(f) = self.expr(i) else { return vec![] };
        let geo = self.geo_env();
        let (l, r, n) = if f.kind == 0 {
            (p.0 - span, p.0 + span, 24)
        } else {
            (f.lo, f.hi, 360)
        };
        let (t, q) = nearest(
            |x| f.xy_full(x, &self.param_values, Some(&geo), self.angle_deg),
            p,
            l,
            r,
            n,
        );
        vec![t, q.0, q.1, (p - q).len()]
    }
    pub fn phase(&self, start: f64, seconds: f64, l: f64, r: f64, cycle: bool) -> f64 {
        if cycle {
            start + seconds / 6.
        } else if r > l {
            l + (r - l) * (1. - (((start - l) / (r - l) + seconds / 4.).rem_euclid(2.) - 1.).abs())
        } else {
            start
        }
    }
}
