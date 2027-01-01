use super::{
    analysis::slope,
    geometry::Path,
    inequality::{try_parse_inequality, IneqExpr},
    naming::{is_reserved_ident, normalize_greek},
    scene::MAX_PARAMS,
    symbolic, Shape, P,
};
use std::{
    f64::consts::{E, PI, TAU},
    sync::Arc,
};
pub(super) struct GeoEnv<'a> {
    pub values: &'a [Shape],
    pub metrics: &'a [f64],
    pub paths: &'a [Path],
}
impl GeoEnv<'_> {
    pub(super) fn eval_op(&self, op: &GeoOp) -> f64 {
        op.eval(self)
    }
}
pub(super) fn resolve_node_name(raw: &str, node_names: &[String]) -> Option<usize> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(i) = node_names.iter().position(|n| n == t) {
        return Some(i);
    }
    let lower = t.to_ascii_lowercase();
    let mut found = None;
    for (i, n) in node_names.iter().enumerate() {
        if n.to_ascii_lowercase() == lower {
            if found.is_some() {
                return None;
            }
            found = Some(i);
        }
    }
    found
}
#[derive(Debug, Clone)]
pub(super) enum GeoOp {
    X(usize),
    Y(usize),
    Distance(usize, usize),
    Length(usize),
    Slope(usize),
    Radius(usize),
    Area(usize),
    Perimeter(usize),
    Angle(usize, usize, usize),
    Dot(usize, usize),
    Cross(usize, usize),
    Scalar(usize),
}
impl GeoOp {
    fn eval(&self, env: &GeoEnv) -> f64 {
        let nan = f64::NAN;
        let val = |i: usize| env.values.get(i).copied().unwrap_or(Shape::Bad(1));
        let vec_of = |i: usize| match val(i) {
            Shape::Pt(p) => Some(p),
            Shape::Line(_, d, _) => Some(d),
            _ => None,
        };
        let z = match *self {
            GeoOp::X(i) => match val(i) {
                Shape::Pt(p) => p.0,
                _ => nan,
            },
            GeoOp::Y(i) => match val(i) {
                Shape::Pt(p) => p.1,
                _ => nan,
            },
            GeoOp::Distance(i, j) => match (val(i), val(j)) {
                (Shape::Pt(a), Shape::Pt(b)) => (a - b).len(),
                _ => nan,
            },
            GeoOp::Length(i) => match val(i) {
                Shape::Line(_, d, _) => d.len(),
                Shape::Pt(p) => p.len(),
                _ => env.metrics.get(i).copied().unwrap_or(nan),
            },
            GeoOp::Slope(i) => match val(i) {
                Shape::Line(_, d, _) if d.0.abs() > 1e-14 => d.1 / d.0,
                Shape::Line(..) => nan,
                _ => env.metrics.get(i).copied().unwrap_or(nan),
            },
            GeoOp::Radius(i) => match val(i) {
                Shape::Circle(_, r) => r,
                _ => nan,
            },
            GeoOp::Area(i) => match val(i) {
                Shape::Circle(_, r) => PI * r * r,
                _ => env.metrics.get(i).copied().unwrap_or(nan),
            },
            GeoOp::Perimeter(i) => match val(i) {
                Shape::Circle(_, r) => TAU * r,
                _ => match env.paths.get(i) {
                    Some(Path::Poly(pts, closed)) if pts.len() >= 2 => {
                        let mut sum = 0.;
                        let limit = if *closed { pts.len() } else { pts.len() - 1 };
                        for k in 0..limit {
                            sum += (pts[(k + 1) % pts.len()] - pts[k]).len();
                        }
                        sum
                    }
                    _ => nan,
                },
            },
            GeoOp::Angle(a, b, c) => match (val(a), val(b), val(c)) {
                (Shape::Pt(u), Shape::Pt(v), Shape::Pt(w)) => {
                    let l = u - v;
                    let h = w - v;
                    if l.len() < 1e-12 || h.len() < 1e-12 {
                        nan
                    } else {
                        l.normal().dot(h).atan2(l.dot(h)).rem_euclid(TAU).to_degrees()
                    }
                }
                _ => nan,
            },
            GeoOp::Dot(i, j) => match (vec_of(i), vec_of(j)) {
                (Some(a), Some(b)) => a.dot(b),
                _ => nan,
            },
            GeoOp::Cross(i, j) => match (vec_of(i), vec_of(j)) {
                (Some(a), Some(b)) => a.0 * b.1 - a.1 * b.0,
                _ => nan,
            },
            GeoOp::Scalar(i) => env.metrics.get(i).copied().unwrap_or(nan),
        };
        if z.is_finite() {
            z
        } else {
            nan
        }
    }
}
const BASE_PARAMS: [&str; 8] = ["a", "b", "c", "d", "k", "m", "n", "r"];
fn default_param_names() -> Vec<String> {
    BASE_PARAMS.iter().map(|s| (*s).to_owned()).collect()
}
fn is_greek_param(word: &str) -> bool {
    matches!(
        word,
        "alpha" | "beta" | "gamma" | "delta" | "theta" | "lambda" | "mu" | "phi" | "omega"
    )
}
fn is_indexed_param(word: &str) -> bool {
    let mut bytes = word.bytes();
    word.len() >= 2
        && bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && word.bytes().any(|b| b.is_ascii_digit() || b == b'_')
}
#[derive(Debug, Clone)]
pub(super) enum Tree {
    Num(f64),
    VarX,
    VarY,
    Param(usize),
    Geo(GeoOp),
    Op(u8, Box<Tree>, Box<Tree>),
    Call(String, Vec<Tree>),
    Compare(Vec<&'static str>, Vec<Tree>),
    Ref(Arc<Tree>, Box<Tree>, usize),
}
// Recover a small reduced rational only within floating-point roundoff.
// Continued-fraction convergents are coprime, so parity is unambiguous.
pub(super) fn real_pow(base: f64, exponent: f64) -> f64 {
    if base >= 0. || exponent.fract() == 0. { return base.powf(exponent); }
    let e = exponent.abs();
    let mut x = e;
    let (mut a, mut b, mut c, mut d) = (0., 1., 1., 0.);
    for _ in 0..20 {
        let k = x.floor();
        (a, b) = (b, a + k * b);
        (c, d) = (d, c + k * d);
        if d > 1023. || b > 1e12 { break; }
        if (e - b/d).abs() <= 4. * f64::EPSILON * e.min(1.) {
            if d as u64 % 2 == 0 { break; }
            let y = (-base).powf(exponent);
            return if b as u64 % 2 == 0 { y } else { -y };
        }
        x = (x-k).recip();
    }
    f64::NAN
}

fn nth_root(a: f64, k: f64) -> f64 {
    if !k.is_finite() || k == 0. { return f64::NAN; }
    if a >= 0. { return a.powf(1. / k); }
    if k.fract() != 0. || k.abs() >= (1u64 << 53) as f64 || k as i64 & 1 == 0 {
        return f64::NAN;
    }
    -(-a).powf(1. / k)
}

impl Tree {
    pub(super) fn calc(&self, x: f64, y: f64, p: &[f64], geo: Option<&GeoEnv>, deg: bool) -> f64 {
        let eval = |t: &Tree| t.calc(x, y, p, geo, deg);
        let nan = f64::NAN;
        let z = match self {
            Self::Num(n) => *n,
            Self::VarX => x,
            Self::VarY => y,
            Self::Param(i) => p.get(*i).copied().unwrap_or(nan),
            Self::Geo(op) => geo.map_or(nan, |g| op.eval(g)),
            Self::Op(op, a, b) => {
                let (l, r) = (eval(a), eval(b));
                if !l.is_finite() || !r.is_finite() {
                    return nan;
                }
                match op {
                    b'+' => l + r,
                    b'-' => l - r,
                    b'*' => l * r,
                    b'/' => l / r,
                    _ => real_pow(l, r),
                }
            }
            Self::Ref(tree, arg, k) => {
                let t = eval(arg);
                let f = |u| tree.calc(u, y, p, geo, deg);
                match k {
                    0 => f(t),
                    1 => tree.eval_deriv(t, y, p, geo, deg)
                        .map_or_else(|| slope(f, t), |(_, d)| d),
                    2 => {
                        // Differentiate the analytic first derivative, or use a
                        // single second-order stencil with a roundoff-aware step.
                        if tree.eval_deriv(t, y, p, geo, deg).is_some() {
                            slope(|u| tree.eval_deriv(u, y, p, geo, deg).map_or(nan, |v| v.1), t)
                        } else {
                            let h = f64::EPSILON.sqrt().sqrt() * (1. + t.abs());
                            ((f(t+h)-f(t)) + (f(t-h)-f(t))) / (h*h)
                        }
                    }
                    _ => nan,
                }
            }
            Self::Compare(ops, v) => {
                let mut a = eval(&v[0]);
                for (i, &op) in ops.iter().enumerate() {
                    let b = eval(&v[i + 1]);
                    if !a.is_finite() || !b.is_finite() { return 0.; }
                    if !(match op {
                        "<" => a < b,
                        ">" => a > b,
                        ">=" => a >= b,
                        "<=" => a <= b,
                        "!=" => a != b,
                        _ => a == b,
                    }) {
                        return 0.;
                    }
                    a = b
                }
                1.
            }
            Self::Call(name, v) => {
                if name == "function" {
                    return if x >= eval(&v[1]) && x <= eval(&v[2]) {
                        eval(&v[0])
                    } else {
                        nan
                    };
                }
                let a = eval(&v[0]);
                if name == "if" {
                    return if a.is_finite() && a != 0. {
                        eval(&v[1])
                    } else {
                        v.get(2).map_or(nan, eval)
                    };
                }
                if !a.is_finite() {
                    return nan;
                }
                let b = v.get(1).map_or(0., eval);
                if !b.is_finite() {
                    return nan;
                }
                let trig_arg = if deg { a * PI / 180. } else { a };
                let inv_scale = if deg { 180. / PI } else { 1. };
                match name.as_str() {
                    "-" => -a,
                    "deg" => {
                        if deg {
                            a
                        } else {
                            a * PI / 180.
                        }
                    }
                    "sin" => trig_arg.sin(),
                    "cos" => trig_arg.cos(),
                    "tan" if trig_arg.cos().abs() < 1e-14 => nan,
                    "tan" => trig_arg.tan(),
                    "asin" | "arcsin" => a.asin() * inv_scale,
                    "acos" | "arccos" => a.acos() * inv_scale,
                    "atan" | "arctan" => a.atan() * inv_scale,
                    "sinh" => a.sinh(),
                    "cosh" => a.cosh(),
                    "tanh" => a.tanh(),
                    "cot" | "csc" if trig_arg.sin().abs() < 1e-14 => nan,
                    "sec" if trig_arg.cos().abs() < 1e-14 => nan,
                    "cot" => trig_arg.cos() / trig_arg.sin(),
                    "sec" => 1. / trig_arg.cos(),
                    "csc" => 1. / trig_arg.sin(),
                    "sqrt" => a.sqrt(),
                    "cbrt" => a.cbrt(),
                    "exp" => a.exp(),
                    "abs" => a.abs(),
                    "ln" => a.ln(),
                    "log" if v.len() == 2 => b.log(a),
                    "lg" | "log" => a.log10(),
                    "floor" => a.floor(),
                    "ceil" => a.ceil(),
                    "round" => a.round(),
                    "sign" | "sgn" => {
                        if a == 0. {
                            0.
                        } else {
                            a.signum()
                        }
                    }
                    "min" => a.min(b),
                    "max" => a.max(b),
                    "mod" => a % b,
                    "pow" => real_pow(a, b),
                    "nroot" => nth_root(a, b),
                    _ => nan,
                }
            }
        };
        if z.is_finite() {
            z
        } else {
            nan
        }
    }

    /// Evaluates `(value, running_abs_error_bound)` for rigorous near-zero confirmation.
    pub(super) fn eval_with_bound(
        &self,
        x: f64,
        y: f64,
        p: &[f64],
        geo: Option<&GeoEnv>,
        deg: bool,
    ) -> (f64, f64) {
        const EPS: f64 = f64::EPSILON;
        let nan = (f64::NAN, f64::INFINITY);
        let go = |t: &Tree| t.eval_with_bound(x, y, p, geo, deg);
        let fin = |v: f64, e: f64| {
            if v.is_finite() && e.is_finite() {
                (v, e.max(0.))
            } else {
                nan
            }
        };
        match self {
            Self::Num(n) => fin(*n, 0.),
            Self::VarX => fin(x, EPS * x.abs()),
            Self::VarY => fin(y, EPS * y.abs()),
            Self::Param(i) => {
                let v = p.get(*i).copied().unwrap_or(f64::NAN);
                fin(v, EPS * v.abs())
            }
            Self::Geo(op) => {
                let v = geo.map_or(f64::NAN, |g| op.eval(g));
                fin(v, 4. * EPS * v.abs())
            }
            Self::Op(op, a, b) => {
                let (va, ea) = go(a);
                let (vb, eb) = go(b);
                if !va.is_finite() || !vb.is_finite() {
                    return nan;
                }
                match op {
                    b'+' => {
                        let v = va + vb;
                        fin(v, ea + eb + EPS * (va.abs() + vb.abs() + v.abs()))
                    }
                    b'-' => {
                        let v = va - vb;
                        fin(v, ea + eb + EPS * (va.abs() + vb.abs() + v.abs()))
                    }
                    b'*' => {
                        let v = va * vb;
                        fin(v, va.abs() * eb + vb.abs() * ea + ea * eb + EPS * v.abs())
                    }
                    b'/' => {
                        if vb == 0. {
                            nan
                        } else {
                            let v = va / vb;
                            let denom_min = (vb.abs() - eb).max(vb.abs() * 0.5);
                            fin(v, (ea + v.abs() * eb) / denom_min + EPS * v.abs())
                        }
                    }
                    _ => {
                        let v = real_pow(va, vb);
                        if !v.is_finite() {
                            return nan;
                        }
                        if eb == 0. && vb == 0. {
                            return (1., 0.);
                        }
                        let mut err = 4. * EPS * v.abs();
                        if va != 0. && ea > 0. {
                            let d_a = (vb * real_pow(va, vb - 1.)).abs();
                            if d_a.is_finite() {
                                err += d_a * ea;
                            }
                        }
                        if va > 0. && eb > 0. {
                            let d_b = (v * va.ln()).abs();
                            if d_b.is_finite() {
                                err += d_b * eb;
                            }
                        }
                        fin(v, err)
                    }
                }
            }
            Self::Ref(tree, arg, 0) => {
                let (t, et) = go(arg);
                if !t.is_finite() {
                    return nan;
                }
                let (v, ev) = tree.eval_with_bound(t, y, p, geo, deg);
                let mut err = ev;
                if et > 0. {
                    if let Some((_, dv)) = tree.eval_deriv(t, y, p, geo, deg) {
                        if dv.is_finite() {
                            err += dv.abs() * et;
                        }
                    }
                }
                fin(v, err)
            }
            Self::Ref(..) | Self::Compare(..) => {
                let v = self.calc(x, y, p, geo, deg);
                fin(v, 4. * EPS * (1. + v.abs()))
            }
            Self::Call(name, args) => {
                if args.is_empty() {
                    return nan;
                }
                if name == "function" || name == "if" {
                    let v = self.calc(x, y, p, geo, deg);
                    return fin(v, 4. * EPS * (1. + v.abs()));
                }
                let (a, ea) = go(&args[0]);
                if !a.is_finite() {
                    return nan;
                }
                let v = self.calc(x, y, p, geo, deg);
                if !v.is_finite() {
                    return nan;
                }
                let k_trig = if deg { PI / 180. } else { 1. };
                let trig_arg = a * k_trig;
                let extra = match name.as_str() {
                    "-" => ea,
                    "sin" => trig_arg.cos().abs() * k_trig * ea + 2. * EPS * (1. + a.abs()),
                    "cos" => trig_arg.sin().abs() * k_trig * ea + 2. * EPS * (1. + a.abs()),
                    "tan" => {
                        let c = trig_arg.cos();
                        if c.abs() < 1e-14 {
                            return nan;
                        }
                        (k_trig / (c * c)) * ea + 4. * EPS * (1. + v.abs())
                    }
                    "exp" => v.abs() * ea + 2. * EPS * v.abs(),
                    "ln" => ea / a.abs().max(1e-300) + 2. * EPS * (1. + v.abs()),
                    "abs" => ea,
                    "sqrt" => {
                        if a == 0. {
                            ea.sqrt()
                        } else {
                            ea / (2. * a.sqrt()) + 2. * EPS * v.abs()
                        }
                    }
                    _ => {
                        if let Some((_, dv)) = self.eval_deriv(x, y, p, geo, deg) {
                            if dv.is_finite() {
                                dv.abs() * ea + 4. * EPS * (1. + v.abs())
                            } else {
                                4. * EPS * (1. + v.abs())
                            }
                        } else {
                            4. * EPS * (1. + v.abs())
                        }
                    }
                };
                fin(v, extra)
            }
        }
    }

    /// Extracts polynomial coefficients `[c0, c1, ..., cd]` in `x` (degree `<= 12`)
    /// when the AST is purely polynomial in `x`. Returns `None` otherwise.
    pub(super) fn extract_poly(
        &self,
        p: &[f64],
        geo: Option<&GeoEnv>,
        deg: bool,
    ) -> Option<Vec<f64>> {
        const MAX_DEG: usize = 32;
        fn trim(mut v: Vec<f64>) -> Vec<f64> {
            while v.len() > 1 && *v.last().unwrap() == 0. {
                v.pop();
            }
            v
        }
        fn add_p(a: &[f64], b: &[f64], sign: f64) -> Vec<f64> {
            let n = a.len().max(b.len());
            let mut out = vec![0.; n];
            for (i, &v) in a.iter().enumerate() {
                out[i] += v;
            }
            for (i, &v) in b.iter().enumerate() {
                out[i] += sign * v;
            }
            trim(out)
        }
        fn mul_p(a: &[f64], b: &[f64]) -> Option<Vec<f64>> {
            let d = (a.len() - 1) + (b.len() - 1);
            if d > MAX_DEG {
                return None;
            }
            let mut out = vec![0.; d + 1];
            for (i, &va) in a.iter().enumerate() {
                for (j, &vb) in b.iter().enumerate() {
                    out[i + j] += va * vb;
                }
            }
            if out.iter().any(|v| !v.is_finite()) {
                return None;
            }
            Some(trim(out))
        }
        fn pow_p(base: &[f64], mut exp: usize) -> Option<Vec<f64>> {
            if (base.len() - 1).saturating_mul(exp) > MAX_DEG {
                return None;
            }
            let mut acc = vec![1.];
            let mut cur = base.to_vec();
            while exp > 0 {
                if exp & 1 == 1 {
                    acc = mul_p(&acc, &cur)?;
                }
                exp >>= 1;
                if exp > 0 {
                    cur = mul_p(&cur, &cur)?;
                }
            }
            Some(trim(acc))
        }
        match self {
            Self::Num(n) => n.is_finite().then(|| vec![*n]),
            Self::VarX => Some(vec![0., 1.]),
            Self::VarY => None,
            Self::Param(i) => {
                let v = p.get(*i).copied()?;
                v.is_finite().then(|| vec![v])
            }
            Self::Geo(op) => {
                let v = geo?.eval_op(op);
                v.is_finite().then(|| vec![v])
            }
            Self::Op(op, a, b) => {
                let pa = a.extract_poly(p, geo, deg)?;
                let pb = b.extract_poly(p, geo, deg)?;
                match op {
                    b'+' => Some(add_p(&pa, &pb, 1.)),
                    b'-' => Some(add_p(&pa, &pb, -1.)),
                    b'*' => mul_p(&pa, &pb),
                    b'/' => {
                        if pb.len() != 1 || pb[0] == 0. {
                            return None;
                        }
                        let inv = pb[0];
                        let out: Vec<f64> = pa.into_iter().map(|c| c / inv).collect();
                        out.iter().all(|v| v.is_finite()).then(|| trim(out))
                    }
                    b'^' => {
                        if pb.len() != 1 {
                            return None;
                        }
                        let e = pb[0];
                        if !e.is_finite() || e < 0. || e.fract() != 0. || e > MAX_DEG as f64 {
                            return None;
                        }
                        pow_p(&pa, e as usize)
                    }
                    _ => None,
                }
            }
            Self::Call(name, args) if name == "-" && args.len() == 1 => {
                let pa = args[0].extract_poly(p, geo, deg)?;
                Some(pa.into_iter().map(|c| -c).collect())
            }
            Self::Call(..) => {
                // Constant call with no x dependency reduces to degree-0 polynomial.
                if self.has_var_x() {
                    None
                } else {
                    let v = self.calc(0., 0., p, geo, deg);
                    v.is_finite().then(|| vec![v])
                }
            }
            Self::Ref(inner, arg, 0) => {
                let pa = arg.extract_poly(p, geo, deg)?;
                let p_in = inner.extract_poly(p, geo, deg)?;
                // Horner composition p_in(pa(x))
                let mut acc = vec![*p_in.last()?];
                for &c in p_in.iter().rev().skip(1) {
                    acc = mul_p(&acc, &pa)?;
                    acc[0] += c;
                    acc = trim(acc);
                }
                Some(acc)
            }
            Self::Ref(..) | Self::Compare(..) => None,
        }
    }

    fn has_var_x(&self) -> bool {
        match self {
            Self::VarX => true,
            Self::Num(_) | Self::VarY | Self::Param(_) | Self::Geo(_) => false,
            Self::Op(_, a, b) => a.has_var_x() || b.has_var_x(),
            Self::Call(_, v) | Self::Compare(_, v) => v.iter().any(Tree::has_var_x),
            Self::Ref(_, arg, _) => arg.has_var_x(),
        }
    }

    /// Forward-mode automatic differentiation returning `(value, d/dx)` while preserving
    /// every subexpression's real domain. Returns `None` for piecewise/discrete constructs
    /// where finite-difference fallback is needed.
    pub(super) fn eval_deriv(
        &self,
        x: f64,
        y: f64,
        p: &[f64],
        geo: Option<&GeoEnv>,
        deg: bool,
    ) -> Option<(f64, f64)> {
        let nan = f64::NAN;
        let go = |t: &Tree| t.eval_deriv(x, y, p, geo, deg);
        let fin_pair = |v: f64, d: f64| {
            let vv = if v.is_finite() { v } else { nan };
            let dd = if vv.is_finite() && d.is_finite() { d } else { nan };
            (vv, dd)
        };
        match self {
            Self::Num(n) => Some(fin_pair(*n, 0.)),
            Self::VarX => Some(fin_pair(x, 1.)),
            Self::VarY => Some(fin_pair(y, 0.)),
            Self::Param(i) => Some(fin_pair(p.get(*i).copied().unwrap_or(nan), 0.)),
            Self::Geo(op) => Some(fin_pair(geo.map_or(nan, |g| op.eval(g)), 0.)),
            Self::Op(op, a, b) => {
                let (va, da) = go(a)?;
                let (vb, db) = go(b)?;
                if !va.is_finite() || !vb.is_finite() {
                    return Some((nan, nan));
                }
                Some(match op {
                    b'+' => fin_pair(va + vb, da + db),
                    b'-' => fin_pair(va - vb, da - db),
                    b'*' => fin_pair(va * vb, da * vb + va * db),
                    b'/' => {
                        if vb == 0. {
                            (nan, nan)
                        } else {
                            fin_pair(va / vb, (da * vb - va * db) / (vb * vb))
                        }
                    }
                    _ => {
                        if db == 0. {
                            if vb == 0. {
                                (1., 0.)
                            } else if vb == 1. {
                                fin_pair(va, da)
                            } else {
                                let val = real_pow(va, vb);
                                if !val.is_finite() {
                                    (nan, nan)
                                } else if va == 0. {
                                    if vb > 1. && da.is_finite() {
                                        (0., 0.)
                                    } else {
                                        (val, nan)
                                    }
                                } else {
                                    fin_pair(val, vb * real_pow(va, vb - 1.) * da)
                                }
                            }
                        } else if da == 0. {
                            let val = real_pow(va, vb);
                            if !val.is_finite() || va <= 0. {
                                (if val.is_finite() { val } else { nan }, nan)
                            } else {
                                fin_pair(val, val * va.ln() * db)
                            }
                        } else {
                            let val = real_pow(va, vb);
                            if !val.is_finite() || va <= 0. {
                                (if val.is_finite() { val } else { nan }, nan)
                            } else {
                                fin_pair(val, val * (db * va.ln() + vb * da / va))
                            }
                        }
                    }
                })
            }
            Self::Ref(tree, arg, 0) => {
                let (t, dt) = go(arg)?;
                if !t.is_finite() {
                    return Some((nan, nan));
                }
                let (v, dv) = tree.eval_deriv(t, y, p, geo, deg)?;
                Some(fin_pair(v, dv * dt))
            }
            Self::Ref(..) | Self::Compare(..) => None,
            Self::Call(name, v) => {
                if v.is_empty() {
                    return None;
                }
                match name.as_str() {
                    "if" | "function" | "floor" | "ceil" | "round" | "sign" | "sgn" | "min"
                    | "max" | "mod" => return None,
                    _ => {}
                }
                let (a, da) = go(&v[0])?;
                if !a.is_finite() {
                    return Some((nan, nan));
                }
                let k_trig = if deg { PI / 180. } else { 1. };
                let k_inv = if deg { 180. / PI } else { 1. };
                let trig_arg = a * k_trig;
                Some(match name.as_str() {
                    "-" => fin_pair(-a, -da),
                    "deg" => {
                        let k = if deg { 1. } else { PI / 180. };
                        fin_pair(a * k, da * k)
                    }
                    "sin" => fin_pair(trig_arg.sin(), trig_arg.cos() * k_trig * da),
                    "cos" => fin_pair(trig_arg.cos(), -trig_arg.sin() * k_trig * da),
                    "tan" => {
                        let c = trig_arg.cos();
                        if c.abs() < 1e-14 {
                            (nan, nan)
                        } else {
                            fin_pair(trig_arg.tan(), (k_trig / (c * c)) * da)
                        }
                    }
                    "cot" => {
                        let s = trig_arg.sin();
                        if s.abs() < 1e-14 {
                            (nan, nan)
                        } else {
                            fin_pair(trig_arg.cos() / s, (-k_trig / (s * s)) * da)
                        }
                    }
                    "sec" => {
                        let c = trig_arg.cos();
                        if c.abs() < 1e-14 {
                            (nan, nan)
                        } else {
                            let sc = 1. / c;
                            fin_pair(sc, k_trig * sc * trig_arg.tan() * da)
                        }
                    }
                    "csc" => {
                        let s = trig_arg.sin();
                        if s.abs() < 1e-14 {
                            (nan, nan)
                        } else {
                            let cs = 1. / s;
                            fin_pair(cs, -k_trig * cs * (trig_arg.cos() / s) * da)
                        }
                    }
                    "asin" | "arcsin" => {
                        let denom = (1. - a * a).sqrt();
                        if !denom.is_finite() || denom == 0. {
                            (a.asin() * k_inv, nan)
                        } else {
                            fin_pair(a.asin() * k_inv, (k_inv / denom) * da)
                        }
                    }
                    "acos" | "arccos" => {
                        let denom = (1. - a * a).sqrt();
                        if !denom.is_finite() || denom == 0. {
                            (a.acos() * k_inv, nan)
                        } else {
                            fin_pair(a.acos() * k_inv, (-k_inv / denom) * da)
                        }
                    }
                    "atan" | "arctan" => {
                        fin_pair(a.atan() * k_inv, (k_inv / (1. + a * a)) * da)
                    }
                    "sinh" => fin_pair(a.sinh(), a.cosh() * da),
                    "cosh" => fin_pair(a.cosh(), a.sinh() * da),
                    "tanh" => {
                        let ch = a.cosh();
                        fin_pair(a.tanh(), da / (ch * ch))
                    }
                    "sqrt" => {
                        if a < 0. {
                            (nan, nan)
                        } else if a == 0. {
                            (0., nan)
                        } else {
                            let s = a.sqrt();
                            fin_pair(s, da / (2. * s))
                        }
                    }
                    "cbrt" => {
                        let c = a.cbrt();
                        if c == 0. {
                            if da == 0. {
                                return None;
                            }
                            (0., nan)
                        } else {
                            fin_pair(c, da / (3. * c * c))
                        }
                    }
                    "exp" => {
                        let ev = a.exp();
                        fin_pair(ev, ev * da)
                    }
                    "abs" => {
                        if a > 0. {
                            fin_pair(a, da)
                        } else if a < 0. {
                            fin_pair(-a, -da)
                        } else if da == 0. {
                            (0., 0.)
                        } else {
                            (0., nan)
                        }
                    }
                    "ln" => {
                        if a <= 0. {
                            (nan, nan)
                        } else {
                            fin_pair(a.ln(), da / a)
                        }
                    }
                    "lg" => {
                        if a <= 0. {
                            (nan, nan)
                        } else {
                            fin_pair(a.log10(), da / (a * 10f64.ln()))
                        }
                    }
                    "log" if v.len() == 2 => {
                        let (b, db) = go(&v[1])?;
                        if !b.is_finite() || a <= 0. || a == 1. || b <= 0. {
                            (nan, nan)
                        } else {
                            let lna = a.ln();
                            let lnb = b.ln();
                            let d = (db / b * lna - lnb * da / a) / (lna * lna);
                            fin_pair(lnb / lna, d)
                        }
                    }
                    "log" => {
                        if a <= 0. {
                            (nan, nan)
                        } else {
                            fin_pair(a.log10(), da / (a * 10f64.ln()))
                        }
                    }
                    "pow" if v.len() == 2 => {
                        let pow_node = Tree::Op(b'^', Box::new(v[0].clone()), Box::new(v[1].clone()));
                        return pow_node.eval_deriv(x, y, p, geo, deg);
                    }
                    "nroot" if v.len() == 2 => {
                        let (k, dk) = go(&v[1])?;
                        if !k.is_finite() || k == 0. {
                            return Some((nan, nan));
                        }
                        if dk != 0. {
                            return None;
                        }
                        let val = nth_root(a, k);
                        if k == 1. { return Some(fin_pair(val, da)); }
                        if !val.is_finite() {
                            return Some((nan, nan));
                        }
                        if val == 0. {
                            if da == 0. {
                                return None;
                            }
                            return Some((0., nan));
                        }
                        let denom_pow = if k.fract() == 0. && k.abs() <= 1e6 {
                            val.powi(k as i32 - 1)
                        } else {
                            val.powf(k - 1.)
                        };
                        fin_pair(val, da / (k * denom_pow))
                    }
                    _ => return None,
                })
            }
        }
    }
}
type Parse = Result<Tree, &'static str>;

struct Reader<'a> {
    src: &'a str,
    scope: &'a [Option<Expr>],
    allow_y: bool,
    allow_t: bool,
    args: u16,
    deps: u16,
    cost: usize,
    param_names: &'a mut Vec<String>,
    param_indices: Vec<usize>,
    curve_deps: Vec<usize>,
    node_names: &'a [String],
    scalar_nodes: &'a [bool],
    node_deps: Vec<usize>,
}
impl Reader<'_> {
    fn record_param(&mut self, name: &str) -> Result<usize, &'static str> {
        let idx = if let Some(pos) = self.param_names.iter().position(|n| n == name) {
            pos
        } else {
            if self.param_names.len() >= MAX_PARAMS {
                return Err("LIMIT");
            }
            let pos = self.param_names.len();
            self.param_names.push(name.to_owned());
            pos
        };
        if idx < 8 {
            self.args |= 2 << idx;
        }
        if !self.param_indices.contains(&idx) {
            self.param_indices.push(idx);
        }
        Ok(idx)
    }
    fn merge_param(&mut self, idx: usize) {
        if idx < 8 {
            self.args |= 2 << idx;
        }
        if !self.param_indices.contains(&idx) {
            self.param_indices.push(idx);
        }
    }
    fn merge_curve(&mut self, idx: usize) {
        if idx < 16 {
            self.deps |= 1 << idx;
        }
        if !self.curve_deps.contains(&idx) {
            self.curve_deps.push(idx);
        }
    }
    fn merge_node(&mut self, idx: usize) {
        if !self.node_deps.contains(&idx) {
            self.node_deps.push(idx);
        }
    }
    fn read_geo_args(&mut self) -> Result<Vec<usize>, &'static str> {
        let mut depth = 0usize;
        let mut start = 0usize;
        let mut raw_args = Vec::new();
        let bytes = self.src;
        let mut end_idx = None;
        for (i, ch) in bytes.char_indices() {
            match ch {
                '(' => depth += 1,
                ')' if depth == 0 => {
                    raw_args.push(bytes[start..i].trim());
                    end_idx = Some(i + 1);
                    break;
                }
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    raw_args.push(bytes[start..i].trim());
                    start = i + 1;
                }
                _ => {}
            }
        }
        let Some(end) = end_idx else {
            return Err("PAREN");
        };
        self.src = &self.src[end..];
        let mut indices = Vec::with_capacity(raw_args.len());
        for arg in raw_args {
            let Some(ni) = resolve_node_name(arg, self.node_names) else {
                return Err("OBJECT");
            };
            self.merge_node(ni);
            indices.push(ni);
        }
        Ok(indices)
    }
    fn peek(&mut self) -> u8 {
        self.src = self.src.trim_start();
        self.src.bytes().next().unwrap_or(0)
    }
    fn eat(&mut self, s: &str) -> bool {
        if let Some(t) = self.src.strip_prefix(s) {
            self.src = t;
            true
        } else {
            false
        }
    }
    fn condition(&mut self, d: usize) -> Parse {
        let mut xs = vec![self.read(0, d)?];
        let mut ops = vec![];
        loop {
            self.peek();
            let Some(op) = ["<=", ">=", "==", "!=", "=", "<", ">"]
                .into_iter()
                .find(|op| self.eat(op))
            else {
                break;
            };
            ops.push(op);
            xs.push(self.read(0, d)?)
        }
        if ops.is_empty() {
            Ok(xs.remove(0))
        } else {
            Ok(Tree::Compare(ops, xs))
        }
    }
    fn read(&mut self, min: u8, depth: usize) -> Parse {
        if depth > 48 {
            return Err("DEPTH");
        }
        let c = self.peek();
        let mut left = if self.eat("-") {
            Tree::Call("-".into(), vec![self.read(3, depth + 1)?])
        } else if self.eat("+") {
            self.read(3, depth + 1)?
        } else if self.eat("(") {
            let t = self.condition(depth + 1)?;
            self.peek();
            if !self.eat(")") {
                return Err("PAREN");
            }
            t
        } else if c.is_ascii_digit() || c == b'.' {
            let src = self.src;
            let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
            self.src = &self.src[digits(self.src)..];
            if self.eat(".") {
                self.src = &self.src[digits(self.src)..]
            }
            if let Some(s) = self.src.strip_prefix('e') {
                let s = s.strip_prefix(['+', '-']).unwrap_or(s);
                if digits(s) > 0 {
                    self.src = &s[digits(s)..]
                }
            }
            let v = src[..src.len() - self.src.len()]
                .parse::<f64>()
                .map_err(|_| "NUMBER")?;
            if !v.is_finite() {
                return Err("RANGE");
            }
            Tree::Num(v)
        } else if c.is_ascii_alphabetic() {
            let n = self
                .src
                .bytes()
                .take_while(|v| v.is_ascii_alphanumeric() || *v == b'_' || *v == 39)
                .count();
            let raw_word = &self.src[..n];
            let word_lower = raw_word.to_ascii_lowercase();
            let word = word_lower.as_str();
            let after = self.src[n..].trim_start();
            if after.starts_with('(') {
                self.src = &after[1..];
                if !self.node_names.is_empty()
                    && matches!(
                        word,
                        "x" | "y"
                            | "distance"
                            | "length"
                            | "slope"
                            | "radius"
                            | "area"
                            | "perimeter"
                            | "angle"
                            | "dot"
                            | "cross"
                    )
                {
                    let ids = self.read_geo_args()?;
                    let op = match (word, ids.as_slice()) {
                        ("x", &[a]) => GeoOp::X(a),
                        ("y", &[a]) => GeoOp::Y(a),
                        ("distance", &[a, b]) => GeoOp::Distance(a, b),
                        ("length", &[a]) => GeoOp::Length(a),
                        ("slope", &[a]) => GeoOp::Slope(a),
                        ("radius", &[a]) => GeoOp::Radius(a),
                        ("area", &[a]) => GeoOp::Area(a),
                        ("perimeter", &[a]) => GeoOp::Perimeter(a),
                        ("angle", &[a, b, c]) => GeoOp::Angle(a, b, c),
                        ("dot", &[a, b]) => GeoOp::Dot(a, b),
                        ("cross", &[a, b]) => GeoOp::Cross(a, b),
                        _ => return Err("ARGS"),
                    };
                    Tree::Geo(op)
                } else {
                    let mut args = vec![];
                    loop {
                        args.push(self.condition(depth + 1)?);
                        self.peek();
                        if self.eat(")") {
                            break;
                        }
                        if !self.eat(",") || args.len() >= 3 {
                            return Err("ARGS");
                        }
                    }
                    let name = word.trim_end_matches(char::from(39));
                    if let Some((i, f)) = self.scope.iter().enumerate().rev().find_map(|(i, s)| {
                        s.as_ref()
                            .filter(|f| f.name == name && !name.is_empty())
                            .map(|f| (i, f))
                    }) {
                        let order = word.len() - name.len();
                        if order > 2 || args.len() != 1 {
                            return Err("CALL");
                        }
                        self.cost += f.cost * [1, 6, 36][order];
                        if self.cost > 1600 {
                            return Err("COST");
                        }
                        self.args |= f.args;
                        for &pi in &f.param_indices {
                            self.merge_param(pi);
                        }
                        for &ni in &f.node_deps {
                            self.merge_node(ni);
                        }
                        self.merge_curve(i);
                        Tree::Ref(f.first.clone(), Box::new(args.remove(0)), order)
                    } else {
                        let ok = match word {
                            "if" => args.len() >= 2,
                            "function" => args.len() == 3,
                            "log" => args.len() <= 2,
                            "min" | "max" | "mod" | "pow" | "nroot" => args.len() == 2,
                            "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "arcsin"
                            | "arccos" | "arctan" | "sinh" | "cosh" | "tanh" | "cot" | "sec"
                            | "csc" | "sqrt" | "cbrt" | "exp" | "abs" | "ln" | "lg" | "floor"
                            | "ceil" | "round" | "sign" | "sgn" => args.len() == 1,
                            _ => false,
                        };
                        if !ok {
                            return Err("FUNCTION");
                        }
                        Tree::Call(word.into(), args)
                    }
                }
            } else {
                // Non-call identifier: check scalar geometry node name first (exact case match!)
                if let Some(ni) = self
                    .node_names
                    .iter()
                    .enumerate()
                    .find(|(idx, nm)| {
                        nm.as_str() == raw_word
                            && self.scalar_nodes.get(*idx).copied().unwrap_or(false)
                    })
                    .map(|(idx, _)| idx)
                {
                    self.src = &self.src[raw_word.len()..];
                    self.merge_node(ni);
                    Tree::Geo(GeoOp::Scalar(ni))
                } else if word.contains('\'') {
                    return Err("FUNCTION");
                } else if word == "pi" {
                    self.src = &self.src[2..];
                    Tree::Num(PI)
                } else if word == "e" {
                    self.src = &self.src[1..];
                    Tree::Num(E)
                } else if word == "x" {
                    self.src = &self.src[1..];
                    Tree::VarX
                } else if word == "y" {
                    if !self.allow_y {
                        return Err("VARIABLE");
                    }
                    self.src = &self.src[1..];
                    Tree::VarY
                } else if word == "t" {
                    if !self.allow_t {
                        return Err("VARIABLE");
                    }
                    self.src = &self.src[1..];
                    Tree::VarX
                } else if !is_reserved_ident(word)
                    && (self.param_names.iter().any(|p| p == word)
                        || is_greek_param(word)
                        || is_indexed_param(word)
                        || (word.len() == 1 && b"abcdhkmnpqrsuvwz".contains(&c.to_ascii_lowercase())))
                {
                    let idx = self.record_param(word)?;
                    self.src = &self.src[raw_word.len()..];
                    Tree::Param(idx)
                } else if !is_reserved_ident(word)
                    && word.bytes().all(|v| b"xabcdhkmnpqrsuvwzyt".contains(&v))
                    && !matches!(word, "atan" | "tan" | "max")
                {
                    // Multi-letter implicit multiplication like `ax`, `bx`, `hx`, `ab`
                    let cl = c.to_ascii_lowercase();
                    self.src = &self.src[1..];
                    match cl {
                        b'x' => Tree::VarX,
                        b'y' => {
                            if !self.allow_y {
                                return Err("VARIABLE");
                            }
                            Tree::VarY
                        }
                        b't' => {
                            if !self.allow_t {
                                return Err("VARIABLE");
                            }
                            Tree::VarX
                        }
                        _ => {
                            let name = (cl as char).to_string();
                            let idx = self.record_param(&name)?;
                            Tree::Param(idx)
                        }
                    }
                } else if word.starts_with("pi")
                    && word.as_bytes().get(2).is_some_and(|b| b.is_ascii_lowercase())
                {
                    self.src = &self.src[2..];
                    Tree::Num(PI)
                } else {
                    return Err("FUNCTION");
                }
            }
        } else {
            return Err("SYNTAX");
        };
        if self.peek() != 0 && self.src.starts_with('°') {
            self.src = &self.src['°'.len_utf8()..];
            left = Tree::Call("deg".into(), vec![left]);
        }
        loop {
            let op = self.peek();
            let prec = match op {
                b'+' | b'-' => 1,
                b'*' | b'/' => 2,
                b'^' => 4,
                b'(' | b'a'..=b'z' | b'A'..=b'Z' => 2,
                _ => break,
            };
            if prec < min {
                break;
            }
            let op = if op == b'(' || op.is_ascii_alphabetic() {
                b'*'
            } else {
                self.src = &self.src[1..];
                op
            };
            let right = self.read(if op == b'^' { prec } else { prec + 1 }, depth + 1)?;
            left = Tree::Op(op, Box::new(left), Box::new(right));
            if self.peek() != 0 && self.src.starts_with('°') {
                self.src = &self.src['°'.len_utf8()..];
                left = Tree::Call("deg".into(), vec![left]);
            }
        }
        Ok(left)
    }
}
fn can_open_abs(prev: Option<char>) -> bool {
    matches!(
        prev,
        None | Some(
            '(' | '[' | ',' | '+' | '-' | '*' | '/' | '^' | '=' | '<' | '>' | '&' | '∧' | '∨'
        )
    )
}

fn has_cmp_or_logic(s: &str) -> bool {
    s.contains(['<', '>', '=', '∧', '∨']) || s.contains("&&")
}

fn rewrite_abs_bars(s: &str) -> Result<String, &'static str> {
    let allow_or = has_cmp_or_logic(s);
    let mut out = String::with_capacity(s.len());
    let mut abs_depth = 0usize;
    let mut prev_non_ws: Option<char> = None;
    let mut skip_until = 0usize;
    for (i, ch) in s.char_indices() {
        if i < skip_until {
            continue;
        }
        if ch == '|' {
            if abs_depth == 0
                && allow_or
                && !can_open_abs(prev_non_ws)
                && s[i..].starts_with("||")
            {
                out.push_str("||");
                skip_until = i + 2;
                prev_non_ws = Some('∨');
            } else if abs_depth > 0 && !can_open_abs(prev_non_ws) {
                out.push(')');
                abs_depth -= 1;
                prev_non_ws = Some(')');
            } else {
                out.push_str("abs(");
                abs_depth += 1;
                prev_non_ws = Some('(');
            }
        } else {
            out.push(ch);
            if !ch.is_whitespace() {
                prev_non_ws = Some(ch);
            }
        }
    }
    if abs_depth != 0 {
        return Err("BAR");
    }
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct Expr {
    first: Arc<Tree>,
    second: Option<Tree>,
    pub(super) ineq: Option<IneqExpr>,
    pub(super) symbolic_d1: Option<Arc<Tree>>,
    pub(super) symbolic_d2: Option<Arc<Tree>>,
    pub args: u16,
    pub deps: u16,
    pub param_indices: Vec<usize>,
    pub curve_deps: Vec<usize>,
    pub node_deps: Vec<usize>,
    pub kind: u8,
    pub lo: f64,
    pub hi: f64,
    pub name: String,
    pub cost: usize,
}
impl Expr {
    pub fn parse(s: &str) -> Result<Self, &'static str> {
        Self::compile(s, &[])
    }
    pub fn compile(src: &str, scope: &[Option<Expr>]) -> Result<Self, &'static str> {
        let mut names = default_param_names();
        Self::compile_full(src, scope, &mut names, &[], &[])
    }
    pub fn compile_with_params(
        src: &str,
        scope: &[Option<Expr>],
        param_names: &mut Vec<String>,
    ) -> Result<Self, &'static str> {
        Self::compile_full(src, scope, param_names, &[], &[])
    }
    pub fn compile_full(
        src: &str,
        scope: &[Option<Expr>],
        param_names: &mut Vec<String>,
        node_names: &[String],
        scalar_nodes: &[bool],
    ) -> Result<Self, &'static str> {
        if src.to_ascii_lowercase().contains("nan") {
            return Err("NUMBER");
        }
        if src.chars().count() > 512 {
            return Err("LIMIT");
        }
        let mut s = normalize_greek(
            &src.trim()
                .replace('²', "^2")
                .replace('³', "^3")
                .replace(['−', '–'], "-")
                .replace(['×', '·'], "*")
                .replace('÷', "/")
                .replace('√', "sqrt")
                .replace('≤', "<=")
                .replace('≥', ">=")
                .replace('≠', "!=")
                .replace('[', "(")
                .replace(']', ")"),
        );
        s = rewrite_abs_bars(&s)?;
        // Check for top-level 1D/2D/compound inequalities before equation parsing.
        // Comparisons inside `If(x<0, ...)` are NOT top-level, so piecewise functions stay kind=0.
        if let Some(parsed) =
            try_parse_inequality(&s, scope, param_names, node_names, scalar_nodes)?
        {
            return Ok(Self {
                first: Arc::new(Tree::Num(0.)),
                second: None,
                ineq: Some(parsed.ineq),
                symbolic_d1: None,
                symbolic_d2: None,
                args: parsed.args,
                deps: parsed.deps,
                param_indices: parsed.param_indices,
                curve_deps: parsed.curve_deps,
                node_deps: parsed.node_deps,
                kind: 4,
                lo: 0.,
                hi: 0.,
                name: String::new(),
                cost: s.len(),
            });
        }
        let mut name = String::new();
        let mut kind = 0;
        let mut lo = 0.;
        let mut hi = 0.;
        if let Some((a, b)) = s.split_once('=') {
            let lhs = a.split_whitespace().collect::<String>().to_ascii_lowercase();
            if lhs == "y" {
                s = b.to_owned()
            } else if let Some(fname) = lhs.strip_suffix("(x)") {
                let valid_fname = !fname.is_empty()
                    && fname.bytes().next().is_some_and(|ch| ch.is_ascii_lowercase())
                    && fname.bytes().all(|ch| ch.is_ascii_alphanumeric() || ch == b'_')
                    && !matches!(fname, "x" | "y" | "t" | "e")
                    && !is_reserved_ident(fname);
                if valid_fname {
                    name = fname.to_owned();
                    s = b.to_owned()
                }
            } else if !s.contains(['<', '>', '!'])
                && s.matches('=').count() == 1
                && !a.contains('(' /* handled below */)
            {
                kind = 3;
                s = format!("({a})-({b})")
            }
        }
        if kind == 0 && name.is_empty() && !s.contains(['<', '>', '!']) {
            let mut d = 0;
            for (i, c) in s.char_indices() {
                match c {
                    '(' => d += 1,
                    ')' => d -= 1,
                    '=' if d == 0 && s.matches('=').count() == 1 => {
                        kind = 3;
                        s = format!("({})-({})", &s[..i], &s[i + 1..]);
                        break;
                    }
                    _ => {}
                }
            }
        }
        let mut parts = vec![];
        let s_low = s.to_ascii_lowercase();
        if (s_low.starts_with("curve(") || s_low.starts_with("polar(")) && s.ends_with(')') {
            kind = if s_low.starts_with("polar") { 2 } else { 1 };
            let mut d = 0;
            let mut j = 6;
            for (i, c) in s.char_indices().skip(6) {
                match c {
                    '(' => d += 1,
                    ')' if d == 0 => {
                        parts.push(&s[j..i]);
                        if i != s.len() - 1 {
                            return Err("PAREN");
                        }
                    }
                    ')' => d -= 1,
                    ',' if d == 0 => {
                        parts.push(&s[j..i]);
                        j = i + 1
                    }
                    _ => {}
                }
            }
            if (kind == 1 && (parts.len() != 5 || !parts[2].trim().eq_ignore_ascii_case("t")))
                || (kind == 2 && parts.len() != 3)
            {
                return Err("CURVE");
            }
        } else {
            parts.push(&s)
        }
        let mut args = 0;
        let mut deps = 0;
        let mut param_indices = Vec::new();
        let mut curve_deps = Vec::new();
        let mut node_deps = Vec::new();
        let mut cost = s.len();
        let mut parse = |text: &str| -> Parse {
            let mut r = Reader {
                src: text,
                scope,
                allow_y: kind == 3,
                allow_t: kind == 1 || kind == 2,
                args: 0,
                deps: 0,
                cost,
                param_names,
                param_indices: Vec::new(),
                curve_deps: Vec::new(),
                node_names,
                scalar_nodes,
                node_deps: Vec::new(),
            };
            let tree = r.condition(0)?;
            if r.peek() != 0 {
                return Err("TRAILING");
            }
            args |= r.args;
            deps |= r.deps;
            for pi in r.param_indices {
                if !param_indices.contains(&pi) {
                    param_indices.push(pi);
                }
            }
            for ci in r.curve_deps {
                if !curve_deps.contains(&ci) {
                    curve_deps.push(ci);
                }
            }
            for ni in r.node_deps {
                if !node_deps.contains(&ni) {
                    node_deps.push(ni);
                }
            }
            cost = r.cost;
            Ok(tree)
        };
        let first = Arc::new(parse(parts[0])?);
        let second = if kind == 1 {
            Some(parse(parts[1])?)
        } else {
            None
        };
        if kind == 1 || kind == 2 {
            let bounds = [f64::NAN; 8];
            lo = parse(parts[parts.len() - 2])?.calc(f64::NAN, 0., &bounds, None, false);
            hi = parse(parts[parts.len() - 1])?.calc(f64::NAN, 0., &bounds, None, false);
            if !(lo < hi && hi - lo < 1e5) {
                return Err("BOUNDS");
            }
        }
        if kind == 3 && cost > 200 {
            return Err("COST");
        }
        let symbolic_d1 = if kind == 0 {
            symbolic::differentiate(&first, false).map(|d| Arc::new(symbolic::simplify(d)))
        } else {
            None
        };
        let symbolic_d2 = symbolic_d1
            .as_ref()
            .and_then(|d1| symbolic::differentiate(d1, false).map(|d| Arc::new(symbolic::simplify(d))));
        param_indices.sort_unstable();
        curve_deps.sort_unstable();
        node_deps.sort_unstable();
        Ok(Self {
            first,
            second,
            ineq: None,
            symbolic_d1,
            symbolic_d2,
            args,
            deps,
            param_indices,
            curve_deps,
            node_deps,
            kind,
            lo,
            hi,
            name,
            cost,
        })
    }
    pub(super) fn first_rc(&self) -> Arc<Tree> {
        self.first.clone()
    }
    pub(super) fn tree(&self) -> &Tree {
        &self.first
    }
    pub(super) fn has_xy_y(&self) -> bool {
        fn walk(t: &Tree) -> bool {
            match t {
                Tree::VarY => true,
                Tree::Num(_) | Tree::VarX | Tree::Param(_) | Tree::Geo(_) => false,
                Tree::Op(_, a, b) => walk(a) || walk(b),
                Tree::Call(_, v) | Tree::Compare(_, v) => v.iter().any(walk),
                Tree::Ref(_, arg, _) => walk(arg),
            }
        }
        walk(&self.first) || self.second.as_ref().is_some_and(walk)
    }
    pub fn value(&self, t: f64, y: f64, p: &[f64]) -> f64 {
        self.first.calc(t, y, p, None, false)
    }
    pub(super) fn value_full(
        &self,
        t: f64,
        y: f64,
        p: &[f64],
        geo: Option<&GeoEnv>,
        deg: bool,
    ) -> f64 {
        self.first.calc(t, y, p, geo, deg)
    }
    pub(super) fn xy_full(&self, t: f64, p: &[f64], geo: Option<&GeoEnv>, deg: bool) -> P {
        let a = self.value_full(t, 0., p, geo, deg);
        match self.kind {
            1 => P(a, self.second.as_ref().unwrap().calc(t, 0., p, geo, deg)),
            2 => P(a * t.cos(), a * t.sin()),
            _ => P(t, a),
        }
    }
    pub fn eval(&self, x: f64, p: [f64; 3]) -> f64 {
        self.value(x, 0., &[p[0], p[1], p[2], 1., 1., 1., 1., 1.])
    }
    pub(super) fn is_pure_const(&self) -> bool {
        self.param_indices.is_empty() && self.curve_deps.is_empty() && self.node_deps.is_empty()
    }
    pub(super) fn has_xy(&self) -> bool {
        fn walk(t: &Tree) -> bool {
            match t {
                Tree::VarX | Tree::VarY => true,
                Tree::Num(_) | Tree::Param(_) | Tree::Geo(_) => false,
                Tree::Op(_, a, b) => walk(a) || walk(b),
                Tree::Call(_, v) | Tree::Compare(_, v) => v.iter().any(walk),
                Tree::Ref(_, arg, _) => walk(arg),
            }
        }
        walk(&self.first) || self.second.as_ref().is_some_and(walk)
    }
    pub(super) fn as_xy_poly(&self, param_names: &[String], node_names: &[String]) -> Option<XyPoly> {
        let mut p = XyPoly::from_tree(&self.first, param_names, node_names)?;
        p.clean();
        Some(p)
    }

    // Breaks are encoded as pairs of NaNs, never as scene coordinates.
    pub fn sample(&self, p: [f64; 3], l: f64, r: f64, sx: f64, sy: f64) -> Vec<f64> {
        if !(l < r && sx > 0. && sy > 0. && (l + r + sx + sy).is_finite()) {
            return vec![];
        }
        Self::adaptive(|x| self.eval(x, p), l, r, sx, sy)
    }
    pub fn adaptive(f: impl Fn(f64) -> f64, l: f64, r: f64, sx: f64, sy: f64) -> Vec<f64> {
        let mut out: Vec<f64> = Vec::new();
        let n = (((r - l) * sx / 7.).ceil() as usize).clamp(32, 1024);
        let mut budget = 16384;
        let mut stack = Vec::new();
        for i in 0..n {
            let a = l + (r - l) * i as f64 / n as f64;
            let b = l + (r - l) * (i + 1) as f64 / n as f64;
            stack.push((a, f(a), b, f(b), 0));
            while let Some((x, y, u, v, d)) = stack.pop() {
                if budget == 0 || out.len() >= 16380 {
                    return out;
                }
                budget -= 1;
                let m = (x + u) / 2.;
                let h = f(m);
                let error = (h - (y + v) / 2.).abs() * sy;
                let steep_jump = d >= 8
                    && ((y.is_finite()
                        && v.is_finite()
                        && y * v < 0.
                        && (y - v).abs() * sy > 800.)
                        || (y.is_finite()
                            && v.is_finite()
                            && (y - v).abs() * sy > 180.
                            && (u - x).abs() * sx < 0.35));
                if steep_jump {
                    if !out.is_empty() && out.last().unwrap().is_finite() {
                        out.extend([f64::NAN; 2]);
                    }
                } else if error <= 0.38 && !(d < 6 && (y - v).abs() * sy > 64.) {
                    if out.is_empty() || out.last().unwrap().is_nan() {
                        out.extend([x, y])
                    }
                    out.extend([u, v])
                } else if d < 13 && (y.is_finite() || v.is_finite() || h.is_finite()) {
                    stack.push((m, h, u, v, d + 1));
                    stack.push((x, y, m, h, d + 1))
                } else if !out.is_empty() && out.last().unwrap().is_finite() {
                    out.extend([f64::NAN; 2])
                }
            }
        }
        out
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct XyPoly {
    // Represents c0 + cx*x + cy*y + cxx*x^2 + cxy*x*y + cyy*y^2
    pub c0: String,
    pub cx: String,
    pub cy: String,
    pub cxx: String,
    pub cxy: String,
    pub cyy: String,
}
impl XyPoly {
    fn is_zero_expr(s: &str) -> bool {
        s.is_empty() || s == "0"
    }
    fn add_s(a: &str, b: &str) -> String {
        if Self::is_zero_expr(a) {
            b.to_owned()
        } else if Self::is_zero_expr(b) {
            a.to_owned()
        } else {
            format!("(({a})+({b}))")
        }
    }
    fn sub_s(a: &str, b: &str) -> String {
        if Self::is_zero_expr(b) {
            a.to_owned()
        } else if Self::is_zero_expr(a) {
            Self::neg_s(b)
        } else {
            format!("(({a})-({b}))")
        }
    }
    fn neg_s(a: &str) -> String {
        if Self::is_zero_expr(a) {
            "0".into()
        } else if let Some(rest) = a.strip_prefix("-(").and_then(|s| s.strip_suffix(')')) {
            rest.to_owned()
        } else {
            format!("-({a})")
        }
    }
    fn mul_s(a: &str, b: &str) -> String {
        if Self::is_zero_expr(a) || Self::is_zero_expr(b) {
            "0".into()
        } else if a == "1" {
            b.to_owned()
        } else if b == "1" {
            a.to_owned()
        } else {
            format!("(({a})*({b}))")
        }
    }
    fn div_s(a: &str, b: &str) -> String {
        if Self::is_zero_expr(a) {
            "0".into()
        } else if b == "1" {
            a.to_owned()
        } else {
            format!("(({a})/({b}))")
        }
    }
    fn clean(&mut self) {
        for s in [&mut self.c0, &mut self.cx, &mut self.cy, &mut self.cxx, &mut self.cxy, &mut self.cyy] {
            if s.is_empty() {
                *s = "0".into();
            }
        }
    }
    fn is_const(&self) -> bool {
        Self::is_zero_expr(&self.cx)
            && Self::is_zero_expr(&self.cy)
            && Self::is_zero_expr(&self.cxx)
            && Self::is_zero_expr(&self.cxy)
            && Self::is_zero_expr(&self.cyy)
    }
    fn is_linear(&self) -> bool {
        Self::is_zero_expr(&self.cxx)
            && Self::is_zero_expr(&self.cxy)
            && Self::is_zero_expr(&self.cyy)
            && (!Self::is_zero_expr(&self.cx) || !Self::is_zero_expr(&self.cy))
    }
    pub fn is_zero_all(s: &str) -> bool {
        Self::is_zero_expr(s)
    }
    fn fmt_const(t: &Tree, params: &[String], nodes: &[String]) -> Option<String> {
        let go = |x: &Tree| Self::fmt_const(x, params, nodes);
        Some(match t {
            Tree::Num(n) => {
                if !n.is_finite() {
                    return None;
                }
                if *n == 0. {
                    "0".into()
                } else {
                    format!("{n}")
                }
            }
            Tree::VarX | Tree::VarY => return None,
            Tree::Param(i) => params.get(*i)?.clone(),
            Tree::Geo(op) => match *op {
                GeoOp::X(i) => format!("x({})", nodes.get(i)?),
                GeoOp::Y(i) => format!("y({})", nodes.get(i)?),
                GeoOp::Distance(i, j) => format!("Distance({},{})", nodes.get(i)?, nodes.get(j)?),
                GeoOp::Length(i) => format!("Length({})", nodes.get(i)?),
                GeoOp::Slope(i) => format!("Slope({})", nodes.get(i)?),
                GeoOp::Radius(i) => format!("Radius({})", nodes.get(i)?),
                GeoOp::Area(i) => format!("Area({})", nodes.get(i)?),
                GeoOp::Perimeter(i) => format!("Perimeter({})", nodes.get(i)?),
                GeoOp::Angle(a, b, c) => {
                    format!("Angle({},{},{})", nodes.get(a)?, nodes.get(b)?, nodes.get(c)?)
                }
                GeoOp::Dot(i, j) => format!("Dot({},{})", nodes.get(i)?, nodes.get(j)?),
                GeoOp::Cross(i, j) => format!("Cross({},{})", nodes.get(i)?, nodes.get(j)?),
                GeoOp::Scalar(i) => nodes.get(i)?.clone(),
            },
            Tree::Op(op, a, b) => format!("(({}){}({}))", go(a)?, *op as char, go(b)?),
            Tree::Call(name, args) if name == "-" && args.len() == 1 => {
                format!("-({})", go(&args[0])?)
            }
            Tree::Call(name, args) => {
                let mut inner = Vec::with_capacity(args.len());
                for a in args {
                    inner.push(go(a)?);
                }
                format!("{name}({})", inner.join(","))
            }
            Tree::Compare(..) | Tree::Ref(..) => return None,
        })
    }
    fn from_tree(t: &Tree, params: &[String], nodes: &[String]) -> Option<Self> {
        let mut p = Self::default();
        p.clean();
        match t {
            Tree::VarX => {
                p.cx = "1".into();
                Some(p)
            }
            Tree::VarY => {
                p.cy = "1".into();
                Some(p)
            }
            Tree::Num(_) | Tree::Param(_) | Tree::Geo(_) => {
                p.c0 = Self::fmt_const(t, params, nodes)?;
                Some(p)
            }
            Tree::Call(name, args) if name == "-" && args.len() == 1 => {
                let a = Self::from_tree(&args[0], params, nodes)?;
                Some(Self {
                    c0: Self::neg_s(&a.c0),
                    cx: Self::neg_s(&a.cx),
                    cy: Self::neg_s(&a.cy),
                    cxx: Self::neg_s(&a.cxx),
                    cxy: Self::neg_s(&a.cxy),
                    cyy: Self::neg_s(&a.cyy),
                })
            }
            Tree::Op(b'+', a, b) => {
                let l = Self::from_tree(a, params, nodes)?;
                let r = Self::from_tree(b, params, nodes)?;
                Some(Self {
                    c0: Self::add_s(&l.c0, &r.c0),
                    cx: Self::add_s(&l.cx, &r.cx),
                    cy: Self::add_s(&l.cy, &r.cy),
                    cxx: Self::add_s(&l.cxx, &r.cxx),
                    cxy: Self::add_s(&l.cxy, &r.cxy),
                    cyy: Self::add_s(&l.cyy, &r.cyy),
                })
            }
            Tree::Op(b'-', a, b) => {
                let l = Self::from_tree(a, params, nodes)?;
                let r = Self::from_tree(b, params, nodes)?;
                Some(Self {
                    c0: Self::sub_s(&l.c0, &r.c0),
                    cx: Self::sub_s(&l.cx, &r.cx),
                    cy: Self::sub_s(&l.cy, &r.cy),
                    cxx: Self::sub_s(&l.cxx, &r.cxx),
                    cxy: Self::sub_s(&l.cxy, &r.cxy),
                    cyy: Self::sub_s(&l.cyy, &r.cyy),
                })
            }
            Tree::Op(b'*', a, b) => {
                let l = Self::from_tree(a, params, nodes)?;
                let r = Self::from_tree(b, params, nodes)?;
                if l.is_const() {
                    let k = &l.c0;
                    Some(Self {
                        c0: Self::mul_s(k, &r.c0),
                        cx: Self::mul_s(k, &r.cx),
                        cy: Self::mul_s(k, &r.cy),
                        cxx: Self::mul_s(k, &r.cxx),
                        cxy: Self::mul_s(k, &r.cxy),
                        cyy: Self::mul_s(k, &r.cyy),
                    })
                } else if r.is_const() {
                    let k = &r.c0;
                    Some(Self {
                        c0: Self::mul_s(&l.c0, k),
                        cx: Self::mul_s(&l.cx, k),
                        cy: Self::mul_s(&l.cy, k),
                        cxx: Self::mul_s(&l.cxx, k),
                        cxy: Self::mul_s(&l.cxy, k),
                        cyy: Self::mul_s(&l.cyy, k),
                    })
                } else if l.is_linear() && r.is_linear() {
                    Some(Self {
                        c0: Self::mul_s(&l.c0, &r.c0),
                        cx: Self::add_s(&Self::mul_s(&l.c0, &r.cx), &Self::mul_s(&l.cx, &r.c0)),
                        cy: Self::add_s(&Self::mul_s(&l.c0, &r.cy), &Self::mul_s(&l.cy, &r.c0)),
                        cxx: Self::mul_s(&l.cx, &r.cx),
                        cxy: Self::add_s(&Self::mul_s(&l.cx, &r.cy), &Self::mul_s(&l.cy, &r.cx)),
                        cyy: Self::mul_s(&l.cy, &r.cy),
                    })
                } else {
                    None
                }
            }
            Tree::Op(b'/', a, b) => {
                let l = Self::from_tree(a, params, nodes)?;
                let r = Self::from_tree(b, params, nodes)?;
                if !r.is_const() {
                    return None;
                }
                let k = &r.c0;
                Some(Self {
                    c0: Self::div_s(&l.c0, k),
                    cx: Self::div_s(&l.cx, k),
                    cy: Self::div_s(&l.cy, k),
                    cxx: Self::div_s(&l.cxx, k),
                    cxy: Self::div_s(&l.cxy, k),
                    cyy: Self::div_s(&l.cyy, k),
                })
            }
            Tree::Op(b'^', a, b) => {
                if let Tree::Num(n) = b.as_ref() {
                    if *n == 2. {
                        let l = Self::from_tree(a, params, nodes)?;
                        if l.is_const() {
                            p.c0 = format!("(({})^2)", l.c0);
                            return Some(p);
                        }
                        if l.is_linear() {
                            return Some(Self {
                                c0: Self::mul_s(&l.c0, &l.c0),
                                cx: Self::mul_s("2", &Self::mul_s(&l.c0, &l.cx)),
                                cy: Self::mul_s("2", &Self::mul_s(&l.c0, &l.cy)),
                                cxx: Self::mul_s(&l.cx, &l.cx),
                                cxy: Self::mul_s("2", &Self::mul_s(&l.cx, &l.cy)),
                                cyy: Self::mul_s(&l.cy, &l.cy),
                            });
                        }
                    } else if *n == 1. {
                        return Self::from_tree(a, params, nodes);
                    } else if *n == 0. {
                        p.c0 = "1".into();
                        return Some(p);
                    }
                }
                p.c0 = Self::fmt_const(t, params, nodes)?;
                Some(p)
            }
            Tree::Call(..) => {
                p.c0 = Self::fmt_const(t, params, nodes)?;
                Some(p)
            }
            Tree::Op(..) | Tree::Compare(..) | Tree::Ref(..) => None,
        }
    }
    pub fn as_linear(&self) -> Option<(String, String, String)> {
        if Self::is_zero_expr(&self.cxx)
            && Self::is_zero_expr(&self.cxy)
            && Self::is_zero_expr(&self.cyy)
            && (!Self::is_zero_expr(&self.cx) || !Self::is_zero_expr(&self.cy))
        {
            // cx*x + cy*y + c0 = 0  =>  cx*x + cy*y = -c0
            Some((self.cx.clone(), self.cy.clone(), Self::neg_s(&self.c0)))
        } else {
            None
        }
    }
    pub fn as_circle(&self) -> Option<(String, String, String, bool)> {
        if !Self::is_zero_expr(&self.cxy)
            || Self::is_zero_expr(&self.cxx)
            || Self::is_zero_expr(&self.cyy)
        {
            return None;
        }
        // Check cxx == cyy structurally (normalized strings) OR both are equal constants.
        let equal = self.cxx == self.cyy
            || (self.cxx.parse::<f64>().ok().zip(self.cyy.parse::<f64>().ok()))
                .is_some_and(|(a, b)| (a - b).abs() < 1e-12 && a.abs() > 1e-12);
        if !equal {
            return None;
        }
        let a = &self.cxx;
        let cx = Self::neg_s(&Self::div_s(&self.cx, &Self::mul_s("2", a)));
        let cy = Self::neg_s(&Self::div_s(&self.cy, &Self::mul_s("2", a)));
        let r2 = Self::sub_s(
            &Self::add_s(&Self::mul_s(&cx, &cx), &Self::mul_s(&cy, &cy)),
            &Self::div_s(&self.c0, a),
        );
        let r = format!("sqrt({r2})");
        let shifted = !Self::is_zero_expr(&self.cx) || !Self::is_zero_expr(&self.cy);
        Some((cx, cy, r, shifted))
    }
}
