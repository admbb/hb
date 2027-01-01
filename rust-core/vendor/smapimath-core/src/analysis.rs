use super::*;
use geometry::{nearest, Path};
use std::cmp::Ordering;
use std::collections::BinaryHeap;
const NAN: f64 = f64::NAN;
pub fn slope(f: impl Fn(f64) -> f64, x: f64) -> f64 {
    let y = f(x);
    if !y.is_finite() { return NAN; }
    // A smooth steep curve's one-sided slopes converge as the step shrinks.
    // At a corner they stay separated.
    let mut h = (1e-5 * (1. + x.abs())).min(0.01).max(32. * f64::EPSILON * x.abs());
    for _ in 0..10 {
        let (l, r) = (x-h, x+h);
        if l == x || r == x { break; }
        let a = (y-f(l))/(x-l);
        let b = (f(r)-y)/(r-x);
        if a.is_finite() && b.is_finite() && (a-b).abs() <= 0.005 * (1. + a.abs() + b.abs()) {
            return a * 0.5 + b * 0.5;
        }
        h *= 0.25;
    }
    NAN
}
fn bisect_sign_change(f: &impl Fn(f64) -> f64, mut u: f64, mut v: f64, fu: f64) -> f64 {
    let sign_u = fu.signum();
    for _ in 0..64 {
        let m = 0.5 * (u + v);
        if m == u || m == v || (v - u) <= 4. * f64::EPSILON * (1. + m.abs()) {
            return m;
        }
        let fm = f(m);
        if !fm.is_finite() {
            return NAN;
        }
        if fm == 0. {
            return m;
        }
        if fm.signum() == sign_u {
            u = m;
        } else {
            v = m;
        }
    }
    0.5 * (u + v)
}
fn golden_min(f: &impl Fn(f64) -> f64, a: f64, b: f64) -> f64 {
    golden_min_at(f, a, b, 0.5 * (a + b))
}
fn golden_min_at(f: &impl Fn(f64) -> f64, mut a: f64, mut b: f64, seed: f64) -> f64 {
    const INV_PHI: f64 = 0.618_033_988_749_894_9;
    let mut best_x = seed.clamp(a, b);
    let mut best_f = f(best_x);
    if !best_f.is_finite() {
        best_f = f64::INFINITY;
    }
    if !best_f.is_finite() {
        for i in 0..=16 {
            let x = (a + (b-a) * (i as f64 / 16.)).clamp(a,b);
            let v = f(x);
            if v.is_finite() && v < best_f { best_x = x; best_f = v; }
        }
    }
    let mut c = b - INV_PHI * (b - a);
    let mut d = a + INV_PHI * (b - a);
    let mut fc = f(c);
    let mut fd = f(d);
    if fc.is_finite() && fc < best_f {
        best_f = fc;
        best_x = c;
    }
    if fd.is_finite() && fd < best_f {
        best_f = fd;
        best_x = d;
    }
    for _ in 0..72 {
        if !fc.is_finite() && !fd.is_finite() && !best_f.is_finite() { break; }
        if (b - a) <= 4. * f64::EPSILON * (1. + (0.5 * (a + b)).abs()) {
            break;
        }
        let left = match (fc.is_finite(), fd.is_finite()) {
            (true, true) => fc <= fd,
            (false, false) => best_x <= (c+d)*0.5,
            (valid, _) => valid,
        };
        if left {
            b = d;
            d = c;
            fd = fc;
            c = b - INV_PHI * (b - a);
            fc = f(c);
            if fc.is_finite() && fc < best_f {
                best_f = fc;
                best_x = c;
            }
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + INV_PHI * (b - a);
            fd = f(d);
            if fd.is_finite() && fd < best_f {
                best_f = fd;
                best_x = d;
            }
        }
    }
    let m = 0.5 * (a + b);
    let fm = f(m);
    if fm.is_finite() && fm < best_f {
        best_x = m;
        best_f = fm;
    }
    if best_f.is_finite() { best_x } else { NAN }
}
fn refine(f: &impl Fn(f64) -> f64, mut x: f64) -> f64 {
    let mut prev_step = f64::INFINITY;
    for _ in 0..64 {
        let y = f(x);
        if !y.is_finite() {
            break;
        }
        if y == 0. {
            return x;
        }
        let h = (1e-6 * (1. + x.abs())).min(0.01).max(16. * f64::EPSILON * x.abs());
        let fp = f(x + h);
        let fm = f(x - h);
        let d = (fp - fm) / ((x+h) - (x-h));
        if !d.is_finite() || d == 0. { break; }
        let step = y / d;
        if step.abs() <= 4. * f64::EPSILON * (1. + x.abs()) {
            let z = x - step;
            let residual = f(z).abs();
            if residual <= y.abs() && residual <= 16. * f64::EPSILON * (1. + x.abs()) * d.abs() {
                return z;
            }
            break;
        }
        if step.abs() > 1e4 * (1. + x.abs()) || (step.abs() > prev_step * 2. && y.abs() > 1.) {
            break;
        }
        prev_step = step.abs();
        x -= step;
        if !x.is_finite() {
            break;
        }
    }
    NAN
}
fn poly_eval(coeffs: &[f64], x: f64) -> f64 {
    let mut acc = 0.0_f64;
    for &c in coeffs.iter().rev() {
        acc = acc.mul_add(x, c);
    }
    acc
}
fn poly_deriv(coeffs: &[f64]) -> Vec<f64> {
    if coeffs.len() <= 1 {
        return vec![0.];
    }
    coeffs
        .iter()
        .enumerate()
        .skip(1)
        .map(|(i, &c)| c * i as f64)
        .collect()
}
fn poly_trim(coeffs: &[f64]) -> &[f64] {
    let mut end = coeffs.len();
    while end > 1 && coeffs[end - 1] == 0. {
        end -= 1;
    }
    &coeffs[..end]
}
fn confirm_zero_with_bound(x: f64, eval_bound: &impl Fn(f64) -> (f64, f64)) -> bool {
    let (y, eb) = eval_bound(x);
    if !y.is_finite() || !eb.is_finite() {
        return false;
    }
    y == 0. || y.abs() <= 16. * eb
}
fn normalize_zero(z: f64) -> f64 {
    if z == 0. { 0. } else { z }
}
fn poly_eval_bound(coeffs: &[f64], x: f64) -> (f64, f64) {
    let mut val = 0.0_f64;
    let mut err = 0.0_f64;
    let ax = x.abs();
    for &c in coeffs.iter().rev() {
        let prod = val * x;
        let next = prod + c;
        err = err * ax + f64::EPSILON * (prod.abs() + c.abs() + next.abs());
        val = next;
    }
    (val, err)
}
fn poly_roots_in(
    raw: &[f64],
    l: f64,
    r: f64,
    eval_bound: &impl Fn(f64) -> (f64, f64),
    is_top: bool,
) -> Vec<f64> {
    let coeffs = poly_trim(raw);
    let deg = coeffs.len().saturating_sub(1);
    let in_range = |z: f64| z.is_finite() && z >= l && z <= r;
    let mut out = Vec::new();
    match deg {
        0 => return out,
        1 => {
            let z = -coeffs[0] / coeffs[1];
            if in_range(z) {
                out.push(normalize_zero(z.clamp(l, r)));
            }
            return out;
        }
        2 => {
            // A common power-of-two scale preserves significands and keeps
            // the discriminant finite for uniformly tiny or large inputs.
            let max = coeffs.iter().copied().map(f64::abs).fold(0., f64::max);
            if !max.is_finite() { return out; }
            let scale = 2_f64.powi((max.log2().floor() as i32).clamp(-1022, 1023));
            let (c, b, a) = (coeffs[0] / scale, coeffs[1] / scale, coeffs[2] / scale);
            if a == 0. || (c == 0. && coeffs[0] != 0.) { return out; }
            // Use fused multiply-add to avoid catastrophic cancellation in b^2 - 4ac.
            let ac = 4. * a * c;
            let disc = b.mul_add(b, -ac) - (4. * a).mul_add(c, -ac);
            // Near cancellation, expansion may have rounded away the entire
            // vertex height. Recover it from the original expression.
            if is_top && disc.abs() <= 16. * f64::EPSILON * (b * b + ac.abs()) {
                let vertex = -b / (2. * a);
                let (height, _) = eval_bound(vertex);
                let offset = (-height / coeffs[2]).sqrt();
                for z in [vertex - offset, vertex + offset] {
                    if in_range(z) && !out.contains(&z) {
                        out.push(normalize_zero(z));
                    }
                }
                return out;
            }
            if disc > 0. {
                let s = disc.sqrt();
                let q = if b >= 0. { -0.5 * (b + s) } else { -0.5 * (b - s) };
                let r1 = if q != 0. { q / a } else { 0. };
                let r2 = if q != 0. { c / q } else { -b / a };
                for z in [r1, r2] {
                    if in_range(z) {
                        out.push(normalize_zero(z.clamp(l, r)));
                    }
                }
            } else {
                let v = -b / (2. * a);
                if in_range(v) {
                    let disc_scale = b * b + (4. * a * c).abs();
                    if disc == 0.
                        || (-disc <= 16. * f64::EPSILON * disc_scale
                            && (!is_top || confirm_zero_with_bound(v, eval_bound)))
                    {
                        out.push(normalize_zero(v.clamp(l, r)));
                    }
                }
            }
        }
        _ => {
            let deriv = poly_deriv(coeffs);
            let mut crits = poly_roots_in(&deriv, l, r, eval_bound, false);
            crits.sort_by(f64::total_cmp);
            crits.dedup_by(|a, b| (*a - *b).abs() <= 1e-12 * (1. + a.abs().max(b.abs())));
            let mut pts = Vec::with_capacity(crits.len() + 2);
            pts.push(l);
            pts.extend(crits.iter().copied());
            pts.push(r);
            let p_fn = |x: f64| poly_eval(coeffs, x);
            let dp_fn = |x: f64| poly_eval(&deriv, x);
            // Check each critical point for even/higher multiplicity root.
            for &c in &crits {
                if is_top {
                    // Check c directly, then polish via multiplicity-tolerant Newton & golden search.
                    let mut best_x = c.clamp(l, r);
                    let (mut best_y, _) = eval_bound(best_x);
                    let mut nx = best_x;
                    for _ in 0..96 {
                        let y = p_fn(nx);
                        let dy = dp_fn(nx);
                        if !y.is_finite() || !dy.is_finite() || dy == 0. {
                            break;
                        }
                        let step = y / dy;
                        let cand = (nx - step).clamp(l, r);
                        let (cy, _) = eval_bound(cand);
                        if cy.is_finite() && cy.abs() < best_y.abs() {
                            best_x = cand;
                            best_y = cy;
                        }
                        if cand == nx || step.abs() <= 4. * f64::EPSILON * (1. + nx.abs()) {
                            break;
                        }
                        nx = cand;
                    }
                    let hw = 1e-6 * (1. + best_x.abs());
                    let gm = golden_min_at(&|u| eval_bound(u).0.abs(), (best_x - hw).max(l), (best_x + hw).min(r), best_x);
                    if gm.is_finite() && eval_bound(gm).0.abs() < best_y.abs() {
                        best_x = gm;
                    }
                    let (orig_y, orig_eb) = eval_bound(best_x);
                    let (py, peb) = poly_eval_bound(coeffs, best_x);
                    let orig_ok = orig_y == 0. || orig_y.abs() <= 16. * orig_eb;
                    let poly_ok = py == 0. || py.abs() <= 16. * peb;
                    // Require AST running bound confirmation, or exact vanishing inside polynomial bound
                    // when the AST value is also strictly indistinguishable from zero at this multiplicity.
                    let scale_est = coeffs
                        .iter()
                        .enumerate()
                        .map(|(k, &a)| a.abs() * best_x.abs().powi(k as i32))
                        .fold(0., f64::max);
                    if orig_ok || (poly_ok && orig_y.abs() <= 16. * f64::EPSILON * scale_est) {
                        out.push(normalize_zero(best_x.clamp(l, r)));
                    }
                } else {
                    let (py, peb) = poly_eval_bound(coeffs, c);
                    let scale_c = coeffs
                        .iter()
                        .enumerate()
                        .map(|(k, &a)| a.abs() * c.abs().powi(k as i32))
                        .fold(0., f64::max);
                    if py.abs() <= (16. * peb).max(64. * f64::EPSILON * scale_c) {
                        out.push(normalize_zero(c));
                    }
                }
            }
            for w in pts.windows(2) {
                let (u, v) = (w[0], w[1]);
                if v <= u {
                    continue;
                }
                let fu = p_fn(u);
                let fv = p_fn(v);
                if fu == 0. && in_range(u) {
                    out.push(normalize_zero(u));
                }
                if fv == 0. && in_range(v) {
                    out.push(normalize_zero(v));
                }
                if fu.is_finite() && fv.is_finite() && fu * fv < 0. {
                    let z = bisect_sign_change(&p_fn, u, v, fu);
                    if in_range(z) {
                        out.push(normalize_zero(z.clamp(l, r)));
                    }
                }
            }
        }
    }
    out.sort_by(f64::total_cmp);
    if deg == 2 {
        out.dedup();
    } else {
        out.dedup_by(|a, b| (*a - *b).abs() <= 1e-10 * (1. + a.abs().max(b.abs())));
    }
    out
}

#[derive(Clone, Copy)]
struct QuadPanel {
    a: f64,
    b: f64,
    val: f64,
    err: f64,
    abs_val: f64,
    depth: u16,
}
impl PartialEq for QuadPanel {
    fn eq(&self, other: &Self) -> bool {
        self.err == other.err
    }
}
impl Eq for QuadPanel {}
impl PartialOrd for QuadPanel {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for QuadPanel {
    fn cmp(&self, other: &Self) -> Ordering {
        self.err.total_cmp(&other.err)
    }
}

fn gk15_panel(f: &impl Fn(f64) -> f64, a: f64, b: f64, depth: u16) -> Option<QuadPanel> {
    // Standard 17-digit QUADPACK G7-K15 nodes & weights on [-1, 1].
    const XGK: [f64; 8] = [
        0.991_455_371_120_812_6,
        0.949_107_912_342_758_5,
        0.864_864_423_359_769_1,
        0.741_531_185_599_394_4,
        0.586_087_235_437_691_1,
        0.405_845_151_377_397_2,
        0.207_784_955_007_898_5,
        0.0,
    ];
    const WGK: [f64; 8] = [
        0.022_935_322_010_529_224,
        0.063_092_092_629_978_56,
        0.104_790_010_322_250_18,
        0.140_653_259_715_525_92,
        0.169_004_726_639_267_9,
        0.190_350_578_064_785_42,
        0.204_432_940_075_298_89,
        0.209_482_141_084_727_82,
    ];
    const WG: [f64; 4] = [
        0.129_484_966_168_869_7,
        0.279_705_391_489_276_64,
        0.381_830_050_505_118_9,
        0.417_959_183_673_469_4,
    ];
    let center = 0.5 * (a + b);
    let half = 0.5 * (b - a);
    let fc = f(center);
    if !fc.is_finite() {
        return None;
    }
    let mut resg = WG[3] * fc;
    let mut resk = WGK[7] * fc;
    let mut resabs = WGK[7] * fc.abs();
    for j in 0..7 {
        let dx = half * XGK[j];
        let f1 = f(center - dx);
        let f2 = f(center + dx);
        if !f1.is_finite() || !f2.is_finite() {
            return None;
        }
        let fsum = f1 + f2;
        resk += WGK[j] * fsum;
        resabs += WGK[j] * (f1.abs() + f2.abs());
        if j % 2 == 1 {
            resg += WG[j / 2] * fsum;
        }
    }
    let val = resk * half;
    let g_val = resg * half;
    let abs_val = resabs * half;
    let err = (val - g_val).abs();
    if !(val.is_finite() && abs_val.is_finite() && err.is_finite()) {
        return None;
    }
    Some(QuadPanel {
        a,
        b,
        val,
        err,
        abs_val,
        depth,
    })
}

fn integral(f: impl Fn(f64) -> f64, a_raw: f64, b_raw: f64) -> f64 {
    if !(a_raw.is_finite() && b_raw.is_finite()) {
        return NAN;
    }
    if a_raw == b_raw {
        return if f(a_raw).is_finite() { 0. } else { NAN };
    }
    let (a, b, sign) = if a_raw < b_raw {
        (a_raw, b_raw, 1.)
    } else {
        (b_raw, a_raw, -1.)
    };
    // High-precision incommensurate breakpoints avoid periodic aliasing & pole symmetry cancellation.
    const BREAKS: [f64; 7] = [
        0.0,
        0.137_192_837_465_192_3,
        0.311_948_271_635_491_2,
        0.523_718_492_615_384_1,
        0.719_384_726_154_928_3,
        0.883_147_295_163_847_2,
        1.0,
    ];
    const PROBE_U: [f64; 3] = [
        0.183_471_926_358_142_7,
        0.461_829_374_615_283_9,
        0.817_263_948_152_736_4,
    ];
    let mut heap = BinaryHeap::new();
    let mut total_val = 0.;
    let mut total_err = 0.;
    let mut total_abs = 0.;
    for w in BREAKS.windows(2) {
        let u = a + (b - a) * w[0];
        let v = a + (b - a) * w[1];
        let Some(mut p) = gk15_panel(&f, u, v, 0) else {
            return NAN;
        };
        // Independent non-nested probe sets an initial error floor to catch aliased periodic functions.
        let mut probe_sum = 0.;
        for &pu in &PROBE_U {
            let y = f(u + (v - u) * pu);
            if !y.is_finite() {
                return NAN;
            }
            probe_sum += y;
        }
        let probe_est = (probe_sum / PROBE_U.len() as f64) * (v - u);
        p.err = p.err.max((probe_est - p.val).abs() * 0.25);
        total_val += p.val;
        total_err += p.err;
        total_abs += p.abs_val;
        heap.push(p);
    }
    let max_splits = 2048usize;
    let mut splits = 0usize;
    loop {
        let tol = 1e-10 + 1e-10 * total_val.abs().max(total_abs);
        if !total_err.is_finite() || !tol.is_finite() || !total_val.is_finite() { return NAN; }
        if total_err <= tol {
            return sign * total_val;
        }
        let Some(top) = heap.pop() else {
            return NAN;
        };
        let m = 0.5 * (top.a + top.b);
        if splits >= max_splits || top.depth >= 40 || m == top.a || m == top.b {
            return NAN;
        }
        let Some(left) = gk15_panel(&f, top.a, m, top.depth + 1) else {
            return NAN;
        };
        let Some(right) = gk15_panel(&f, m, top.b, top.depth + 1) else {
            return NAN;
        };
        total_val += left.val + right.val - top.val;
        total_err = (total_err + left.err + right.err - top.err).max(0.);
        total_abs += left.abs_val + right.abs_val - top.abs_val;
        heap.push(left);
        heap.push(right);
        splits += 1;
    }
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
        let y0 = self.eval(i, x);
        if !y0.is_finite() {
            return NAN;
        }
        // Reject domain boundary points where a two-sided neighborhood is not finite.
        let h_dom = if x == 0. {
            1e-30
        } else {
            (x.abs() * 1e-14).max(4. * f64::EPSILON * x.abs())
        };
        if !self.eval(i, x - h_dom).is_finite() || !self.eval(i, x + h_dom).is_finite() {
            return NAN;
        }
        if let Some(expr) = self.expr(i) {
            if expr.kind == 0 {
                let geo = self.geo_env();
                if let Some((v, d)) =
                    expr.tree()
                        .eval_deriv(x, 0., &self.param_values, Some(&geo), self.angle_deg)
                {
                    return if v.is_finite() && d.is_finite() { d } else { NAN };
                }
            }
        }
        slope(|t| self.eval(i, t), x)
    }
    pub fn integrate(&self, i: usize, a: f64, b: f64) -> f64 {
        integral(|x| self.eval(i, x), a, b)
    }
    fn extreme(&self, i: usize, x: f64) -> bool {
        self.is_strict_extremum(i, x, f64::NEG_INFINITY, f64::INFINITY)
    }
    fn is_strict_extremum(&self, i: usize, z: f64, l: f64, r: f64) -> bool {
        if !z.is_finite() || z < l || z > r {
            return false;
        }
        let y = self.eval(i, z);
        if !y.is_finite() {
            return false;
        }
        let base = 1. + z.abs();
        let h_tiny = 1e-8 * base;
        let h_med = 1e-5 * base;
        let h_big = 1e-4 * base;
        let avail = (z - l).min(r - z);
        let h_hi = if avail.is_finite() && avail > 0. {
            h_big.min(avail * 0.45)
        } else {
            h_big
        };
        if h_hi <= h_tiny * 4. {
            return false;
        }
        let h_mid = h_med.min(h_hi * 0.5);
        let (lt, rt) = (self.eval(i, z - h_tiny), self.eval(i, z + h_tiny));
        let (lm, rm) = (self.eval(i, z - h_mid), self.eval(i, z + h_mid));
        let (lb, rb) = (self.eval(i, z - h_hi), self.eval(i, z + h_hi));
        if ![lt, rt, lm, rm, lb, rb].iter().all(|v| v.is_finite()) {
            return false;
        }
        // Multi-scale strict local minimum or maximum without opposite-sign oscillation.
        let is_min = lb > y && rb > y && lm >= y && rm >= y && lt >= y && rt >= y;
        let is_max = lb < y && rb < y && lm <= y && rm <= y && lt <= y && rt <= y;
        if !(is_min || is_max) {
            return false;
        }
        // Reject jump discontinuities and removable point spikes via continuity growth check.
        let dl_t = (lt - y).abs();
        let dr_t = (rt - y).abs();
        let dl_b = (lb - y).abs();
        let dr_b = (rb - y).abs();
        let eps_c = 1e-11 * (1. + y.abs());
        dl_t <= 0.25 * dl_b + eps_c && dr_t <= 0.25 * dr_b + eps_c
    }
    pub fn roots(&self, i: usize, l: f64, r: f64, extreme: bool) -> Vec<f64> {
        if !(l.is_finite() && r.is_finite()) || l >= r {
            return vec![];
        }
        let Some(expr) = self.expr(i) else {
            return vec![];
        };
        let geo = self.geo_env();
        if expr.kind == 0 {
            if let Some(coeffs) = expr.tree().extract_poly(&self.param_values, Some(&geo), self.angle_deg) {
                let eval_bound = |x: f64| {
                    expr.tree()
                        .eval_with_bound(x, 0., &self.param_values, Some(&geo), self.angle_deg)
                };
                if extreme {
                    let deriv = poly_deriv(&coeffs);
                    let mut out = poly_roots_in(&deriv, l, r, &eval_bound, false);
                    out.retain(|&z| self.is_strict_extremum(i, z, l, r));
                    out.sort_by(f64::total_cmp);
                    out.dedup_by(|a, b| (*a - *b).abs() <= 1e-8 * (1. + a.abs().max(b.abs())));
                    return out;
                } else {
                    return poly_roots_in(&coeffs, l, r, &eval_bound, true);
                }
            }
        }
        if !extreme {
            return self.general_roots(i, l, r);
        }
        // Smooth stationary points from derivative zero-crossings
        let mut cands = self.general_deriv_roots(i, l, r);
        // Non-smooth / cusp / kink extrema from monotonicity reversal & value brackets
        let f = |x: f64| self.eval(i, x);
        let df = |x: f64| self.derivative(i, x);
        let n = 1024usize;
        let step = (r - l) / n as f64;
        let mut xs = Vec::with_capacity(n + 1);
        let mut ys = Vec::with_capacity(n + 1);
        let mut ds = Vec::with_capacity(n + 1);
        for j in 0..=n {
            let x = l + step * j as f64;
            xs.push(x);
            ys.push(f(x));
            ds.push(df(x));
        }
        for j in 1..n {
            let (ym, y0, yp) = (ys[j - 1], ys[j], ys[j + 1]);
            if ym.is_finite() && y0.is_finite() && yp.is_finite() {
                if y0 <= ym && y0 <= yp && (y0 < ym || y0 < yp) {
                    let z = golden_min_at(&f, xs[j - 1], xs[j + 1], xs[j]);
                    if z.is_finite() {
                        cands.push(normalize_zero(z));
                    }
                } else if y0 >= ym && y0 >= yp && (y0 > ym || y0 > yp) {
                    let z = golden_min_at(&|x| -f(x), xs[j - 1], xs[j + 1], xs[j]);
                    if z.is_finite() {
                        cands.push(normalize_zero(z));
                    }
                }
            }
            // Derivative sign reversal across a non-differentiable point (where ds[j] may be NaN).
            if ds[j - 1].is_finite() && ds[j + 1].is_finite() && ds[j - 1] * ds[j + 1] < 0. {
                let z = if ds[j - 1] < 0. {
                    golden_min_at(&f, xs[j - 1], xs[j + 1], xs[j])
                } else {
                    golden_min_at(&|x| -f(x), xs[j - 1], xs[j + 1], xs[j])
                };
                if z.is_finite() {
                    cands.push(normalize_zero(z));
                }
            }
        }
        for j in 0..n {
            if ds[j].is_finite() && ds[j + 1].is_finite() && ds[j] * ds[j + 1] < 0. {
                let z = if ds[j] < 0. {
                    golden_min(&f, xs[j], xs[j + 1])
                } else {
                    golden_min(&|x| -f(x), xs[j], xs[j + 1])
                };
                if z.is_finite() {
                    cands.push(z);
                }
            }
        }
        cands.retain(|&z| self.is_strict_extremum(i, z, l, r));
        cands.sort_by(f64::total_cmp);
        cands.dedup_by(|a, b| (*a - *b).abs() <= 1e-8 * (1. + a.abs().max(b.abs())));
        cands
    }
    fn general_deriv_roots(&self, i: usize, l: f64, r: f64) -> Vec<f64> {
        let df = |x: f64| self.derivative(i, x);
        let n = 1024usize;
        let step = (r - l) / n as f64;
        let mut out = Vec::new();
        let mut prev_x = l;
        let mut prev_d = df(l);
        for j in 1..=n {
            let x = l + step * j as f64;
            let d = df(x);
            if prev_d == 0. {
                out.push(prev_x);
            } else if prev_d.is_finite() && d.is_finite() && prev_d * d < 0. {
                let z = bisect_sign_change(&df, prev_x, x, prev_d);
                if z.is_finite() {
                    out.push(z);
                }
            }
            prev_x = x;
            prev_d = d;
        }
        out
    }
    fn general_roots(&self, i: usize, l: f64, r: f64) -> Vec<f64> {
        let Some(expr) = self.expr(i) else {
            return vec![];
        };
        let geo = self.geo_env();
        let f = |x: f64| self.eval(i, x);
        let df = |x: f64| self.derivative(i, x);
        let eval_bound = |x: f64| {
            expr.tree()
                .eval_with_bound(x, 0., &self.param_values, Some(&geo), self.angle_deg)
        };
        let pad = 1e-11 * (1. + l.abs().max(r.abs()));
        let check_sign_root = |u: f64, v: f64, fu: f64, fv: f64| -> Option<f64> {
            let z = bisect_sign_change(&f, u, v, fu);
            if !z.is_finite() || z < l - pad || z > r + pad {
                return None;
            }
            let yz = f(z);
            let scale = fu.abs().max(fv.abs()).max(1e-15);
            if yz.is_finite() && (yz == 0. || yz.abs() <= 1e-4 * scale) {
                Some(z.clamp(l, r))
            } else {
                None
            }
        };
        let n = 1024usize;
        let step = (r - l) / n as f64;
        let mut xs = Vec::with_capacity(n + 1);
        let mut ys = Vec::with_capacity(n + 1);
        let mut ds = Vec::with_capacity(n + 1);
        for j in 0..=n {
            let x = l + step * j as f64;
            xs.push(x);
            ys.push(f(x));
            ds.push(df(x));
        }
        let mut out = Vec::new();
        let check_same_sign_cell =
            |u: f64, v: f64, fu: f64, fv: f64, du: f64, dv: f64, out: &mut Vec<f64>| {
                let xm = if du.is_finite() && dv.is_finite() && du * dv < 0. {
                    let z = bisect_sign_change(&df, u, v, du);
                    if z.is_finite() {
                        z
                    } else {
                        golden_min(&|x| f(x).abs(), u, v)
                    }
                } else {
                    golden_min(&|x| f(x).abs(), u, v)
                };
                if !xm.is_finite() {
                    return;
                }
                let ym = f(xm);
                if !ym.is_finite() {
                    return;
                }
                if ym * fu < 0. {
                    if let Some(z1) = check_sign_root(u, xm, fu, ym) {
                        out.push(z1);
                    }
                    if let Some(z2) = check_sign_root(xm, v, ym, fv) {
                        out.push(z2);
                    }
                } else if confirm_zero_with_bound(xm, &eval_bound) {
                    out.push(xm.clamp(l, r));
                }
            };
        for j in 0..n {
            let (u, v) = (xs[j], xs[j + 1]);
            let (fu, fv) = (ys[j], ys[j + 1]);
            if fu == 0. {
                out.push(u);
                continue;
            }
            if !fu.is_finite() || !fv.is_finite() {
                continue;
            }
            if fu * fv < 0. {
                if let Some(z) = check_sign_root(u, v, fu, fv) {
                    out.push(z);
                }
                continue;
            }
            let (du, dv) = (ds[j], ds[j + 1]);
            let deriv_turn = du.is_finite() && dv.is_finite() && du * dv < 0.;
            let cusp_turn = j > 0
                && j + 1 < n
                && ys[j - 1].is_finite()
                && ys[j + 1].is_finite()
                && fu.abs() <= ys[j - 1].abs()
                && fu.abs() <= fv.abs();
            let dup_turn = j + 2 <= n
                && ys[j + 2].is_finite()
                && fv.abs() < fu.abs()
                && fv.abs() <= ys[j + 2].abs();
            if deriv_turn || cusp_turn || dup_turn {
                check_same_sign_cell(u, v, fu, fv, du, dv, &mut out);
            }
        }
        let non_flat = |z: f64| {
            let d = 1e-4 * (r - l).min(1.0);
            f(z + d) != 0. || f(z - d) != 0.
        };
        if ys[n] == 0. {
            out.push(r);
        }
        out.retain(|&z| non_flat(z));
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() <= 1e-10 * (1. + a.abs().max(b.abs())));
        out.truncate(128);
        out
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
                if lo >= hi || !lo.is_finite() || !hi.is_finite() {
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
        let width = r-l;
        if !width.is_finite() || width <= 0. { return out; }
        let n = (width.ceil() as usize).saturating_mul(32).clamp(1024, 8192);
        let step = width / n as f64;
        let sample = |j: usize| {
            let x = if j == n { r } else { (l + step * j as f64).clamp(l,r) };
            (x, f(x))
        };
        let mut prev = (l,NAN);
        let mut cur = sample(0);
        for j in 0..=n {
            let next = if j == n { (r,NAN) } else { sample(j+1) };
            let (x,y) = cur;
            let (v,fv) = next;
            let (u,fu) = prev;
            let mut consider = |z: f64, scale: f64, span: f64| {
                if !z.is_finite() || z < l || z > r || span <= 0. || out.len() >= 128 { return; }
                let tol = 32. * f64::EPSILON * (1. + z.abs());
                if out.iter().any(|q: &f64| (q-z).abs() <= tol.max(1e-10)) { return; }
                let residual = f(z).abs();
                // Require a real reduction relative to the bracket, even at a pole.
                let relative = (tol / span).clamp(1e-11, 1e-3);
                if residual.is_finite() && residual <= scale * relative && accept(z) {
                    out.push(z);
                }
            };
            if y.is_finite() {
                if y == 0. {
                    if (fu.is_finite() && fu != 0.) || (fv.is_finite() && fv != 0.) {
                        consider(x, 0., step);
                    }
                } else if fv.is_finite() && fv != 0. && y.is_sign_positive() != fv.is_sign_positive() {
                    consider(bisect_sign_change(&f, x, v, y), y.abs().max(fv.abs()), v-x);
                } else if fu.is_finite() && fv.is_finite() && fu.signum() == y.signum()
                    && fv.signum() == y.signum() && y.abs() <= fu.abs() && y.abs() < fv.abs() {
                    // Same-sign neighbors can bracket an even root or a tangency.
                    let z = golden_min_at(&|t| f(t).abs(), u, v, x);
                    consider(z, fu.abs().max(fv.abs()), v-u);
                }
            }
            if out.len() >= 128 { break; }
            prev = cur;
            cur = next;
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
                Line(a, d, _) if d.len() > 0. => (P(x, f(x)) - a).dot(d.normal()) / d.len(),
                _ => NAN,
            },
            _ => f(x),
        }
    }
    pub fn crossings(&self, kind: &str, i: usize, j: usize, l: f64, r: f64) -> Vec<f64> {
        if !matches!(kind, "meet" | "cross") || l >= r || !l.is_finite() || !r.is_finite() {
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
        let mut x = refine(&diff, seed);
        if !x.is_finite() && kind == "extreme" {
            let w = 0.05 * (1. + seed.abs());
            let z_min = golden_min(&f, seed - w, seed + w);
            let z_max = golden_min(&|t| -f(t), seed - w, seed + w);
            if self.is_strict_extremum(i, z_min, f64::NEG_INFINITY, f64::INFINITY) {
                x = z_min;
            } else if self.is_strict_extremum(i, z_max, f64::NEG_INFINITY, f64::INFINITY) {
                x = z_max;
            }
        }
        let y = f(x);
        if !x.is_finite()
            || !y.is_finite()
            || (kind != "extreme" && diff(x + 1e-4) == 0. && diff(x - 1e-4) == 0.)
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

#[cfg(test)]
mod stability_tests {
    use super::*;

    #[test]
    fn bounded_scan_handles_poles_tangencies_and_scale() {
        for scale in [1e-16, 1., 1e10] {
            let scan = |f: fn(f64) -> f64| World::scan(-1., 2., |x| {
                assert!((-1.0..=2.0).contains(&x));
                scale * f(x)
            }, |_| true);
            for roots in [scan(|x| x - 0.1234), scan(|x| (x - 0.1234).powi(2))] {
                assert_eq!(roots.len(), 1);
                assert!((roots[0] - 0.1234).abs() < 1e-10);
            }
            assert!(scan(|x| 1./(x - 0.1234)).is_empty());
            assert!(scan(|x| (x - 0.1234).powi(2) + 1e-8).is_empty());
            assert_eq!(scan(|x| (x+1.)*(x-2.)), vec![-1., 2.]);
        }
        assert!(World::scan(-1., 1., |x| 1./x, |_| true).is_empty());
        assert!(bisect_sign_change(&|x| 1./x, -1., 1., -1.).is_nan());
    }

    #[test]
    fn domain_and_large_coordinate_refinement() {
        let m = golden_min(&|x| if x < 0.85 { NAN } else { (x-0.94).powi(2) }, 0., 1.);
        assert!((m-0.94).abs() < 1e-9);
        assert!(slope(f64::abs, 0.).is_nan());
        assert!((slope(|x| (1e4*x).exp(), 0.) / 1e4 - 1.).abs() < 1e-5);
        assert_eq!(refine(&|x| x - 1e9, 1e9 - 20.), 1e9);
    }
}
