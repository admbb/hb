//! View-scaled construction marks. Coordinates stay in world space for vector export.
use super::{board::Board, *};

#[derive(Clone, Copy)]
pub struct Mark {
    pub ends: [f64; 4],
    pub auxiliary: bool,
}

struct Marks {
    unit: f64,
    mode: u8,
    lines: Vec<Mark>,
}
impl Marks {
    fn segment(&mut self, a: P, b: P, auxiliary: bool) {
        if a.valid() && b.valid() {
            self.lines.push(Mark {
                ends: [a.0, a.1, b.0, b.1],
                auxiliary,
            });
        }
    }
    fn square(&mut self, h: P, u: P, v: P) {
        let a = u * (11. * self.unit / u.len());
        let b = v * (11. * self.unit / v.len());
        self.segment(h + a, h + a + b, false);
        self.segment(h + b, h + a + b, false);
    }
    fn ticks(&mut self, a: P, b: P, count: usize) {
        let d = (b - a) * (self.unit / (b - a).len());
        for j in 0..count {
            let mid = (a + b) * 0.5 + d * (4. * j as f64 - 2. * (count - 1) as f64);
            self.segment(mid - d.normal() * 4., mid + d.normal() * 4., false);
        }
    }
    fn arc(&mut self, c: P, r: P, angle: f64, aux: bool) {
        let n = ((r.len() / self.unit * angle.abs() / 3.).ceil() as usize).clamp(8, 256);
        let mut last = c + r;
        for i in 1..=n {
            let (s, b) = (angle * i as f64 / n as f64).sin_cos();
            let next = c + r * b + r.normal() * s;
            self.segment(last, next, aux);
            last = next;
        }
    }
    fn compass(&mut self, c: P, i: P) {
        let v = i - c;
        match self.mode {
            1 => self.arc(c, v, TAU, true),
            2 => (),
            _ => self.arc(
                c,
                v * 0.24f64.cos() - v.normal() * 0.24f64.sin(),
                0.48,
                true,
            ),
        }
    }
    fn pair(&mut self, a: P, b: P) {
        let h = (a + b) * 0.5;
        let n = (b - a).normal() * 0.55;
        for c in [a, b] {
            self.compass(c, h + n);
            if self.mode == 0 {
                self.compass(c, h - n)
            }
        }
    }
}
impl Board {
    pub fn construction_marks(&self, i: usize, z: f64) -> Vec<Mark> {
        let doc = self.document();
        let Some(node) = doc.nodes.get(i) else {
            return vec![];
        };
        let key = (!doc.mark_overrides.is_empty() || !doc.compass_overrides.is_empty())
            .then(|| format!("n{i}"));
        let mut m = Marks {
            unit: 1. / z,
            mode: key
                .as_ref()
                .and_then(|k| doc.compass_overrides.get(k))
                .copied()
                .unwrap_or(doc.compass_mode),
            lines: vec![],
        };
        let mark = key
            .as_ref()
            .and_then(|k| doc.mark_overrides.get(k))
            .copied()
            .unwrap_or(doc.auto_mark);
        let p = |j| {
            let [_, x, y, ..] = self.value(j);
            P(x, y)
        };
        let l = |j| {
            let [_, x, y, u, v] = self.value(j);
            P(u - x, v - y)
        };
        let idx = |slot: usize| node.nums[slot] as usize;
        let unit = |v: P| v * (1. / v.len());
        let group = || {
            1 + doc.nodes[..i]
                .iter()
                .filter(|n| matches!(n.kind.as_str(), "midpoint" | "reflect" | "compass"))
                .count()
                % 3
        };
        match node.kind.as_str() {
            "midpoint" if mark => {
                for j in [0, 1] {
                    m.ticks(p(idx(j)), p(i), group())
                }
            }
            "normalBisector" => {
                let (a, b) = (p(idx(0)), p(idx(1)));
                m.pair(a, b);
                if mark {
                    m.square((a + b) * 0.5, b - a, (b - a).normal())
                }
            }
            "segment" | "angle"
                if mark
                    && node
                        .nums
                        .iter()
                        .all(|&v| doc.nodes[v as usize].kind == "reflect") =>
            {
                let original = |j| doc.nodes[idx(j)].nums[0] as usize;
                let axis = doc.nodes[idx(0)].nums[1];
                if node
                    .nums
                    .iter()
                    .all(|&v| doc.nodes[v as usize].nums[1] == axis)
                {
                    if node.kind == "segment" {
                        m.ticks(p(original(0)), p(original(1)), group());
                        m.ticks(p(idx(0)), p(idx(1)), group());
                    } else {
                        for [a, o, b] in [
                            [p(original(0)), p(original(1)), p(original(2))],
                            [p(idx(0)), p(idx(1)), p(idx(2))],
                        ] {
                            let u = unit(a - o);
                            let v = unit(b - o);
                            m.arc(o, u * (17. / z), u.normal().dot(v).atan2(u.dot(v)), false);
                        }
                    }
                }
            }
            "parallel" if mark => {
                let d = unit(l(idx(0))) * m.unit;
                for h in [p(idx(0)) + l(idx(0)) * 0.5, p(idx(1)) + d * 24.] {
                    for s in [-1., 1.] {
                        m.segment(h + d * 4., h - d * 4. + d.normal() * (s * 4.), false)
                    }
                }
            }
            "perpendicular" | "footPoint" | "reflect" | "foldPoint" => {
                let a = usize::from(node.kind == "perpendicular");
                let (q, o, d) = (p(idx(a)), p(idx(1 - a)), l(idx(1 - a)));
                let h = o + d * ((q - o).dot(d) / d.dot(d));
                let v = if (q - h).len() < 1e-9 {
                    d.normal()
                } else {
                    q - h
                };
                let u = if (h - o).dot(d) > d.dot(d) * 0.5 {
                    d * (-1.)
                } else {
                    d
                };
                if node.kind == "foldPoint" {
                    if node.nums[2] <= 90. || (q - h).len() < 1e-9 {
                        return vec![];
                    }
                    let n = ((q - h).len() * z / 4.).ceil().clamp(1., 256.) as usize;
                    for j in 0..n {
                        m.segment(
                            q + (h - q) * (2. * j as f64 / n as f64),
                            q + (h - q) * ((2. * j as f64 + 1.) / n as f64),
                            true,
                        );
                    }
                }
                if mark {
                    m.square(h, u, v);
                    if node.kind == "reflect" {
                        for x in [q, p(i)] {
                            m.ticks(x, h, group())
                        }
                    }
                }
                if node.kind == "perpendicular" {
                    let off = unit(d) * (q - h).len().max(32. / z) * 0.75;
                    m.pair(h - off, h + off);
                }
            }
            "bisector" | "lineBisector" => {
                let (o, a, b) = if node.kind == "bisector" {
                    (
                        p(idx(1)),
                        unit(p(idx(0)) - p(idx(1))),
                        unit(p(idx(2)) - p(idx(1))),
                    )
                } else {
                    let a = unit(l(idx(0)));
                    let b = unit(l(idx(1)));
                    (p(i), a, if a.dot(b) < 0. { b * (-1.) } else { b })
                };
                let half = if node.kind == "bisector" {
                    let theta = a.normal().dot(b).atan2(a.dot(b)).rem_euclid(TAU) * 0.5;
                    a * theta.cos() + a.normal() * theta.sin()
                } else {
                    unit(a + b)
                };
                if mark {
                    for v in [a, b] {
                        let angle = v.normal().dot(half).atan2(v.dot(half));
                        m.arc(o, v * (19. / z), angle, false);
                        if doc.nodes[..i]
                            .iter()
                            .filter(|n| matches!(n.kind.as_str(), "bisector" | "lineBisector"))
                            .count()
                            % 2
                            == 1
                        {
                            m.arc(o, v * (23. / z), angle, false);
                        }
                    }
                }
                for v in [a, b] {
                    m.compass(o + v * (35. / z), o + half * (58. / z))
                }
            }
            "compass" => {
                let (a, b, c) = (p(idx(0)), p(idx(1)), p(idx(2)));
                let end = c + (b - a);
                if mark {
                    m.ticks(a, b, group());
                    m.ticks(c, end, group())
                }
                m.compass(c, end);
            }
            k if mark && board::is_poly_kind(k) && node.nums.len() == 3 => {
                for j in 0..3 {
                    let h = p(idx(j));
                    let u = p(idx((j + 1) % 3)) - h;
                    let v = p(idx((j + 2) % 3)) - h;
                    if unit(u).dot(unit(v)).abs() < 1e-9 {
                        m.square(h, u, v)
                    }
                }
            }
            _ => (),
        }
        m.lines
    }
}

/// [parameter, value, sign], with -1 for a minimum, +1 for a maximum.
pub fn extrema(lo: f64, hi: f64, mut f: impl FnMut(f64) -> f64) -> Vec<[f64; 3]> {
    let step = (hi - lo) / 64.;
    let y: [f64; 65] = std::array::from_fn(|i| f(lo + step * i as f64));
    let mut out = vec![];
    let (min, max) = y
        .iter()
        .copied()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        });
    if max - min < 1e-10 * (1. + min.abs().max(max.abs())) {
        return out;
    }
    for i in 1..64 {
        let (a, b, c) = (y[i - 1], y[i], y[i + 1]);
        if ![a, b, c].iter().all(|v| v.is_finite()) {
            continue;
        }
        let sign = if b > a && b >= c {
            1.
        } else if b < a && b <= c {
            -1.
        } else {
            continue;
        };
        let mid = lo + step * i as f64;
        let (mut l, mut r) = (mid - step, mid + step);
        let phi = 0.6180339887498949;
        let (mut x, mut z) = (r - phi * (r - l), l + phi * (r - l));
        let mut score = |t| sign * f(t);
        let (mut u, mut v) = (score(x), score(z));
        // A 2/64 bracket needs 16 reductions to bound midpoint error below 1e-5.
        for _ in 0..18 {
            if u < v {
                l = x;
                x = z;
                u = v;
                z = l + phi * (r - l);
                v = score(z)
            } else {
                r = z;
                z = x;
                v = u;
                x = r - phi * (r - l);
                u = score(x)
            }
        }
        let t = (l + r) * 0.5;
        let val = f(t);
        if !val.is_finite() || !u.is_finite() || !v.is_finite() {
            continue;
        }
        out.push(if sign * b >= sign * val {
            [mid, b, sign]
        } else {
            [t, val, sign]
        });
    }
    out
}
#[cfg(test)]
mod tests {
    #[test]
    fn off_grid_extrema() {
        for s in [-1., 1.] {
            let result = super::extrema(0., 1., |x| s * (x - 0.38123).powi(2));
            assert_eq!(result.len(), 1);
            assert!((result[0][0] - 0.38123).abs() < 1e-5);
            assert_eq!(result[0][2], -s);
        }
    }
}

impl World {
    /// Isolated evaluation of a glider's descendants; skip recursive locus sampling.
    pub fn sample_glider(&mut self, index: usize, t: f64) -> bool {
        if self.inputs.get(index).is_none_or(|row| row[0] != 9.) {
            return false;
        }
        let mut data = self.param_values[..3].to_vec();
        data.extend(self.inputs.iter().flatten().copied());
        data[6 + 4 * index] = t;
        self.batch_motion(&data, Some(usize::MAX));
        true
    }
    pub fn glider_t(&self, i: usize) -> Option<f64> {
        self.inputs.get(i).filter(|r| r[0] == 9.).map(|r| r[3])
    }
}
