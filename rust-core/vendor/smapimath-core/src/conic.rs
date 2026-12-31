use super::{geometry::Mat, geometry::Path, Shape, P};
use std::f64::consts::TAU;

#[derive(Clone, Debug)]
pub(super) struct ConicProps {
    pub center: Option<P>,
    pub foci: Vec<P>,
    pub vertices: Vec<P>,
    pub asymptotes: Vec<(P, P)>,
    pub directrices: Vec<(P, P)>,
    pub eccentricity: f64,
}

fn normalize_mat(mut m: Mat) -> Option<Mat> {
    let scale = m.iter().flatten().map(|v| v.abs()).fold(0., f64::max);
    if !scale.is_finite() || scale < 1e-18 {
        return None;
    }
    for v in m.iter_mut().flatten() {
        *v /= scale;
    }
    Some(m)
}

pub(super) fn conic_matrix(shape: Shape, path: &Path) -> Option<Mat> {
    let m = match (shape, path) {
        (Shape::Circle(c, r), _) if r.is_finite() && r > 1e-12 => [
            [c.0 * c.0 + c.1 * c.1 - r * r, -c.0, -c.1],
            [-c.0, 1., 0.],
            [-c.1, 0., 1.],
        ],
        (_, Path::Arc(o, v, _)) => {
            let r = v.len();
            if !r.is_finite() || r <= 1e-12 {
                return None;
            }
            [
                [o.0 * o.0 + o.1 * o.1 - r * r, -o.0, -o.1],
                [-o.0, 1., 0.],
                [-o.1, 0., 1.],
            ]
        }
        (_, Path::Focus(f, u, d_val, k, h)) => {
            let px = k * u.0 - h * u.1;
            let py = k * u.1 + h * u.0;
            let a = 1. - px * px;
            let b = -px * py;
            let c = 1. - py * py;
            let s0 = d_val + px * f.0 + py * f.1;
            let d = -f.0 + s0 * px;
            let e = -f.1 + s0 * py;
            let ff = f.0 * f.0 + f.1 * f.1 - s0 * s0;
            [[ff, d, e], [d, a, b], [e, b, c]]
        }
        (_, Path::Five(_, q)) => *q,
        _ => return None,
    };
    normalize_mat(m)
}

pub(super) fn path_contains(path: &Path, p: P) -> bool {
    if let Path::Arc(o, v, sweep) = *path {
        if !p.valid() {
            return false;
        }
        let d = p - o;
        if d.len() < 1e-12 {
            return false;
        }
        let ang = v.0.mul_add(d.1, -v.1 * d.0).atan2(v.dot(d)).rem_euclid(TAU);
        ang <= sweep + 1e-6 || (TAU - ang) <= 1e-6
    } else {
        true
    }
}

fn eval_quad(q: &Mat, p: P) -> f64 {
    let v = [1., p.0, p.1];
    let mut s = 0.;
    for i in 0..3 {
        for j in 0..3 {
            s += q[i][j] * v[i] * v[j];
        }
    }
    s
}

fn mat_mul_vec(m: &Mat, v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn det3(m: &Mat) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn adj3(m: &Mat) -> Mat {
    [
        [
            m[1][1] * m[2][2] - m[1][2] * m[2][1],
            m[0][2] * m[2][1] - m[0][1] * m[2][2],
            m[0][1] * m[1][2] - m[0][2] * m[1][1],
        ],
        [
            m[1][2] * m[2][0] - m[1][0] * m[2][2],
            m[0][0] * m[2][2] - m[0][2] * m[2][0],
            m[0][2] * m[1][0] - m[0][0] * m[1][2],
        ],
        [
            m[1][0] * m[2][1] - m[1][1] * m[2][0],
            m[0][1] * m[2][0] - m[0][0] * m[2][1],
            m[0][0] * m[1][1] - m[0][1] * m[1][0],
        ],
    ]
}

fn trace_mul(a: &Mat, b: &Mat) -> f64 {
    let mut s = 0.;
    for i in 0..3 {
        for j in 0..3 {
            s += a[i][j] * b[j][i];
        }
    }
    s
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn line_from_coeffs(l: [f64; 3]) -> Option<(P, P)> {
    let norm = l[1].hypot(l[2]);
    if !norm.is_finite() || norm < 1e-12 {
        return None;
    }
    let nx = l[1] / norm;
    let ny = l[2] / norm;
    let c = l[0] / norm;
    let foot = P(-nx * c, -ny * c);
    let dir = P(-ny, nx);
    Some((foot, foot + dir))
}

fn qnorm(q: &Mat) -> f64 {
    q.iter().flatten().map(|v| v.abs()).fold(0., f64::max)
}

pub(super) fn intersect_line_conic(p: P, d: P, q: &Mat) -> Vec<P> {
    let len = d.len();
    if !p.valid() || !d.valid() || len < 1e-12 {
        return vec![];
    }
    let u = d * (1. / len);
    let v0 = [1., p.0, p.1];
    let v1 = [0., u.0, u.1];
    let qv0 = mat_mul_vec(q, v0);
    let qv1 = mat_mul_vec(q, v1);
    let a = dot3(v1, qv1);
    let b = 2. * dot3(v0, qv1);
    let c = dot3(v0, qv0);
    let scale = qnorm(q).max(1e-15);
    let mut ts = Vec::new();
    if a.abs() <= 1e-11 * scale {
        if b.abs() > 1e-12 * scale {
            ts.push(-c / b);
        }
    } else {
        let disc = b * b - 4. * a * c;
        let tol = 1e-9 * (b * b + 4. * (a * c).abs() + scale * scale);
        if disc >= -tol {
            if disc <= tol {
                ts.push(-b / (2. * a));
            } else {
                let s = disc.sqrt();
                let mut t1 = (-b - s) / (2. * a);
                let mut t2 = (-b + s) / (2. * a);
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                }
                ts.push(t1);
                ts.push(t2);
            }
        }
    }
    let mut out = Vec::new();
    for t in ts {
        let pt = p + u * t;
        if pt.valid() {
            if out.iter().all(|prev: &P| (*prev - pt).len() > 1e-7) {
                out.push(pt);
            }
        }
    }
    out
}

fn solve_quadratic(a: f64, b: f64, c: f64) -> Vec<f64> {
    if a.abs() < 1e-14 {
        return if b.abs() > 1e-14 {
            vec![-c / b]
        } else {
            vec![]
        };
    }
    let disc = b * b - 4. * a * c;
    let tol = 1e-12 * (b * b + (a * c).abs() + 1.);
    if disc < -tol {
        vec![]
    } else if disc <= tol {
        vec![-b / (2. * a)]
    } else {
        let s = disc.sqrt();
        vec![(-b - s) / (2. * a), (-b + s) / (2. * a)]
    }
}

fn solve_cubic(c3: f64, c2: f64, c1: f64, c0: f64) -> Vec<f64> {
    let scale = [c3, c2, c1, c0]
        .iter()
        .map(|v| v.abs())
        .fold(0., f64::max);
    if scale < 1e-16 {
        return vec![];
    }
    let (a, b, c, d) = (c3 / scale, c2 / scale, c1 / scale, c0 / scale);
    if a.abs() < 1e-11 {
        return solve_quadratic(b, c, d);
    }
    let b = b / a;
    let c = c / a;
    let d = d / a;
    let p = c - b * b / 3.;
    let q = 2. * b * b * b / 27. - b * c / 3. + d;
    let disc = q * q / 4. + p * p * p / 27.;
    let shift = -b / 3.;
    let mut roots = Vec::new();
    if disc > 1e-13 {
        let s = disc.sqrt();
        let u = (-q / 2. + s).cbrt();
        let v = (-q / 2. - s).cbrt();
        roots.push(u + v + shift);
    } else if disc >= -1e-13 {
        if q.abs() < 1e-14 {
            roots.push(shift);
        } else {
            let u = (-q / 2.).cbrt();
            roots.push(2. * u + shift);
            roots.push(-u + shift);
        }
    } else {
        let r = (-p / 3.).max(0.).sqrt();
        let phi = ((-q / (2. * r * r * r)).clamp(-1., 1.)).acos();
        for k in 0..3 {
            roots.push(2. * r * ((phi + TAU * k as f64) / 3.).cos() + shift);
        }
    }
    // Polish roots with Newton iterations
    for root in &mut roots {
        let mut x = *root;
        for _ in 0..8 {
            let f = ((x + b) * x + c) * x + d;
            let df = (3. * x + 2. * b) * x + c;
            if df.abs() < 1e-14 {
                break;
            }
            let step = f / df;
            x -= step;
            if step.abs() < 1e-13 {
                break;
            }
        }
        if x.is_finite() {
            *root = x;
        }
    }
    roots.sort_by(|x, y| x.total_cmp(y));
    roots.dedup_by(|x, y| (*x - *y).abs() < 1e-8);
    roots
}

fn factor_degenerate_conic(m_raw: &Mat) -> (Vec<[f64; 3]>, Option<P>) {
    let Some(m) = normalize_mat(*m_raw) else {
        return (vec![], None);
    };
    let adj = adj3(&m);
    let b = adj.map(|row| row.map(|v| -v));
    let (mut k, mut best_abs) = (0usize, b[0][0].abs());
    for i in 1..3 {
        if b[i][i].abs() > best_abs {
            best_abs = b[i][i].abs();
            k = i;
        }
    }
    // Rank-1 (double line): take largest-magnitude row of M
    if best_abs < 1e-11 {
        let mut r_idx = 0usize;
        let mut r_norm = 0.;
        for i in 0..3 {
            let n = m[i][0].abs() + m[i][1].abs() + m[i][2].abs();
            if n > r_norm {
                r_norm = n;
                r_idx = i;
            }
        }
        if r_norm > 1e-12 {
            return (vec![m[r_idx]], None);
        }
        return (vec![], None);
    }
    // Complex conjugate lines meeting at a single real point
    if b[k][k] < -1e-11 {
        let s = (-b[k][k]).sqrt();
        let pv = [b[0][k] / s, b[1][k] / s, b[2][k] / s];
        let pt = if pv[0].abs() > 1e-12 {
            Some(P(pv[1] / pv[0], pv[2] / pv[0]))
        } else {
            None
        };
        return (vec![], pt);
    }
    let s = b[k][k].max(0.).sqrt();
    let p = [b[0][k] / s, b[1][k] / s, b[2][k] / s];
    let skew = [
        [0., -p[2], p[1]],
        [p[2], 0., -p[0]],
        [-p[1], p[0], 0.],
    ];
    let r: Mat = std::array::from_fn(|i| std::array::from_fn(|j| m[i][j] + skew[i][j]));
    let mut best_i = 0usize;
    let mut best_j = 0usize;
    let mut best_v = 0.;
    for i in 0..3 {
        for j in 0..3 {
            if r[i][j].abs() > best_v {
                best_v = r[i][j].abs();
                best_i = i;
                best_j = j;
            }
        }
    }
    if best_v < 1e-13 {
        return (vec![], None);
    }
    let l1 = r[best_i];
    let l2 = [r[0][best_j], r[1][best_j], r[2][best_j]];
    (vec![l1, l2], None)
}

fn newton_polish(q1: &Mat, q2: &Mat, mut p: P) -> P {
    for _ in 0..8 {
        let v = [1., p.0, p.1];
        let g1 = mat_mul_vec(q1, v);
        let g2 = mat_mul_vec(q2, v);
        let f1 = dot3(v, g1);
        let f2 = dot3(v, g2);
        let j11 = 2. * g1[1];
        let j12 = 2. * g1[2];
        let j21 = 2. * g2[1];
        let j22 = 2. * g2[2];
        let det = j11 * j22 - j12 * j21;
        if det.abs() < 1e-14 {
            break;
        }
        let dx = (f1 * j22 - f2 * j12) / det;
        let dy = (j11 * f2 - j21 * f1) / det;
        let next = P(p.0 - dx, p.1 - dy);
        if !next.valid() {
            break;
        }
        p = next;
        if dx.hypot(dy) < 1e-13 {
            break;
        }
    }
    p
}

pub(super) fn intersect_conic_conic(q1: &Mat, q2: &Mat) -> Vec<P> {
    let n1 = qnorm(q1);
    let n2 = qnorm(q2);
    if n1 < 1e-15 || n2 < 1e-15 {
        return vec![];
    }
    // Try both pencil orientations if det(q2) is tiny relative to det(q1)
    let mut candidates_mat: Vec<Mat> = Vec::new();
    let d1 = det3(q1);
    let d2 = det3(q2);
    let (a, b) = if d2.abs() < d1.abs() {
        (q2, q1)
    } else {
        (q1, q2)
    };
    let c0 = det3(a);
    let c3 = det3(b);
    let c1 = trace_mul(&adj3(a), b);
    let c2 = trace_mul(&adj3(b), a);
    for lam in solve_cubic(c3, c2, c1, c0) {
        let m: Mat = std::array::from_fn(|i| std::array::from_fn(|j| a[i][j] + lam * b[i][j]));
        candidates_mat.push(m);
    }
    if d1.abs() < 1e-9 {
        candidates_mat.push(*q1);
    }
    if d2.abs() < 1e-9 {
        candidates_mat.push(*q2);
    }

    let mut raw_pts = Vec::new();
    for m in &candidates_mat {
        let (lines, iso) = factor_degenerate_conic(m);
        if let Some(p) = iso {
            raw_pts.push(p);
        }
        for l in lines {
            if let Some((p0, p1)) = line_from_coeffs(l) {
                raw_pts.extend(intersect_line_conic(p0, p1 - p0, q1));
                raw_pts.extend(intersect_line_conic(p0, p1 - p0, q2));
            }
        }
    }

    let mut out: Vec<P> = Vec::new();
    for mut p in raw_pts {
        if !p.valid() {
            continue;
        }
        let scale = (1. + p.0 * p.0 + p.1 * p.1).max(1.);
        let r1 = eval_quad(q1, p).abs() / (n1 * scale);
        let r2 = eval_quad(q2, p).abs() / (n2 * scale);
        if r1.max(r2) > 1e-4 {
            continue;
        }
        if r1.max(r2) > 1e-12 {
            p = newton_polish(q1, q2, p);
        }
        let scale2 = (1. + p.0 * p.0 + p.1 * p.1).max(1.);
        let r1 = eval_quad(q1, p).abs() / (n1 * scale2);
        let r2 = eval_quad(q2, p).abs() / (n2 * scale2);
        if r1.max(r2) > 1e-6 {
            continue;
        }
        if out.iter().all(|prev| (*prev - p).len() > 1e-6) {
            out.push(p);
        }
    }
    out.sort_by(|a, b| {
        if (a.0 - b.0).abs() > 1e-6 {
            a.0.total_cmp(&b.0)
        } else {
            a.1.total_cmp(&b.1)
        }
    });
    out.truncate(4);
    out
}

pub(super) fn polar_line(p: P, q: &Mat) -> Option<(P, P)> {
    if !p.valid() {
        return None;
    }
    let l = mat_mul_vec(q, [1., p.0, p.1]);
    line_from_coeffs(l)
}

pub(super) fn tangent_points(p: P, q: &Mat) -> Vec<P> {
    if !p.valid() {
        return vec![];
    }
    let scale = qnorm(q) * (1. + p.0 * p.0 + p.1 * p.1).max(1.);
    if eval_quad(q, p).abs() <= 1e-7 * scale {
        return vec![p];
    }
    let Some((a, b)) = polar_line(p, q) else {
        return vec![];
    };
    let mut pts = intersect_line_conic(a, b - a, q);
    pts.sort_by(|u, v| {
        if (u.0 - v.0).abs() > 1e-6 {
            u.0.total_cmp(&v.0)
        } else {
            u.1.total_cmp(&v.1)
        }
    });
    pts
}

pub(super) fn analyze_conic(shape: Shape, path: &Path) -> Option<ConicProps> {
    if let Shape::Circle(c, r) = shape {
        if c.valid() && r.is_finite() && r > 1e-12 {
            return Some(ConicProps {
                center: Some(c),
                foci: vec![c],
                vertices: vec![
                    P(c.0 + r, c.1),
                    P(c.0 - r, c.1),
                    P(c.0, c.1 + r),
                    P(c.0, c.1 - r),
                ],
                asymptotes: vec![],
                directrices: vec![],
                eccentricity: 0.,
            });
        }
    }
    let q = conic_matrix(shape, path)?;
    let (a, b, c) = (q[1][1], q[1][2], q[2][2]);
    let (dx, dy) = (q[0][1], q[0][2]);
    let f0 = q[0][0];

    let theta = if b.abs() < 1e-15 {
        0.
    } else {
        0.5 * (2. * b).atan2(a - c)
    };
    let (sn, cs) = theta.sin_cos();
    let mut u1 = P(cs, sn);
    let mut u2 = P(-sn, cs);
    let mut l1 = cs * cs * a + 2. * cs * sn * b + sn * sn * c;
    let mut l2 = sn * sn * a - 2. * cs * sn * b + cs * cs * c;

    let det_a = l1 * l2;
    let tr2 = l1 * l1 + l2 * l2;
    if tr2 < 1e-18 {
        return None;
    }

    // Parabola
    if det_a.abs() <= 1e-9 * tr2 {
        if l1.abs() < l2.abs() {
            std::mem::swap(&mut l1, &mut l2);
            std::mem::swap(&mut u1, &mut u2);
        }
        let beta1 = dx * u1.0 + dy * u1.1;
        let beta2 = dx * u2.0 + dy * u2.1;
        if beta2.abs() < 1e-10 {
            return Some(ConicProps {
                center: None,
                foci: vec![],
                vertices: vec![],
                asymptotes: vec![],
                directrices: vec![],
                eccentricity: f64::NAN,
            });
        }
        let s0 = -beta1 / l1;
        let c0 = f0 - beta1 * beta1 / l1;
        let t0 = -c0 / (2. * beta2);
        let vertex = u1 * s0 + u2 * t0;
        let p_param = -beta2 / (2. * l1);
        let focus = vertex + u2 * p_param;
        let dir_pt = vertex - u2 * p_param;
        return Some(ConicProps {
            center: None,
            foci: vec![focus],
            vertices: vec![vertex],
            asymptotes: vec![],
            directrices: vec![(dir_pt, dir_pt + u1)],
            eccentricity: 1.,
        });
    }

    // Central conic: solve A * center = -b
    let d_raw = a * c - b * b;
    let center = P((-c * dx + b * dy) / d_raw, (b * dx - a * dy) / d_raw);
    let k = -(f0 + dx * center.0 + dy * center.1);
    if k.abs() < 1e-11 {
        return Some(ConicProps {
            center: Some(center),
            foci: vec![],
            vertices: vec![],
            asymptotes: vec![],
            directrices: vec![],
            eccentricity: f64::NAN,
        });
    }
    let mut mu1 = l1 / k;
    let mut mu2 = l2 / k;

    if mu1 > 0. && mu2 > 0. {
        // Ellipse: ensure mu1 <= mu2 so semi-major axis a is along u1
        if mu1 > mu2 {
            std::mem::swap(&mut mu1, &mut mu2);
            std::mem::swap(&mut u1, &mut u2);
        }
        let sa = (1. / mu1).sqrt();
        let sb = (1. / mu2).sqrt();
        let sc = (sa * sa - sb * sb).max(0.).sqrt();
        let ecc = sc / sa;
        if (sa - sb).abs() < 1e-8 * sa {
            return Some(ConicProps {
                center: Some(center),
                foci: vec![center],
                vertices: vec![
                    center + u1 * sa,
                    center - u1 * sa,
                    center + u2 * sa,
                    center - u2 * sa,
                ],
                asymptotes: vec![],
                directrices: vec![],
                eccentricity: 0.,
            });
        }
        let directrices = if ecc > 1e-9 {
            let dd = sa / ecc;
            let p1 = center + u1 * dd;
            let p2 = center - u1 * dd;
            vec![(p1, p1 + u2), (p2, p2 + u2)]
        } else {
            vec![]
        };
        Some(ConicProps {
            center: Some(center),
            foci: vec![center + u1 * sc, center - u1 * sc],
            vertices: vec![
                center + u1 * sa,
                center - u1 * sa,
                center + u2 * sb,
                center - u2 * sb,
            ],
            asymptotes: vec![],
            directrices,
            eccentricity: ecc,
        })
    } else if mu1 * mu2 < 0. {
        // Hyperbola: ensure mu1 > 0 and mu2 < 0 so transverse axis is u1
        if mu1 < 0. {
            std::mem::swap(&mut mu1, &mut mu2);
            std::mem::swap(&mut u1, &mut u2);
        }
        let sa = (1. / mu1).sqrt();
        let sb = (1. / (-mu2)).sqrt();
        let sc = (sa * sa + sb * sb).sqrt();
        let ecc = sc / sa;
        let dd = sa / ecc;
        let dp1 = center + u1 * dd;
        let dp2 = center - u1 * dd;
        Some(ConicProps {
            center: Some(center),
            foci: vec![center + u1 * sc, center - u1 * sc],
            vertices: vec![center + u1 * sa, center - u1 * sa],
            asymptotes: vec![
                (center, center + u1 * sa + u2 * sb),
                (center, center + u1 * sa - u2 * sb),
            ],
            directrices: vec![(dp1, dp1 + u2), (dp2, dp2 + u2)],
            eccentricity: ecc,
        })
    } else {
        None
    }
}
