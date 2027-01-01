//! Constraint solver and expression sampling for the native geometry viewport.
//! Screen coordinates never enter this module. Both plots use the same t.
use crate::json::{parse, JsonValue as J};
use smapimath_core::dynexpr::{self, Node};
use std::collections::BTreeMap;
use std::f64::consts::PI;

type Map = BTreeMap<String, J>;
type Pt = [f64; 2];
const CIRCLE: [&str; 9] = ["PA", "PB", "PD", "DI", "PH", "AB", "R", "∠APB", "S△PAB"];
const TRI: [&str; 8] = ["PA", "PB", "PC", "PE", "PF", "BC", "S△PAB", "S△PAC"];
fn number(x: f64) -> J {
    if x.is_finite() {
        J::Number(x)
    } else {
        J::Null
    }
}
fn read(v: Option<&J>, x: f64) -> f64 {
    v.and_then(J::as_f64).filter(|v| v.is_finite()).unwrap_or(x)
}
fn point(p: Pt) -> J {
    J::Array(p.into_iter().map(number).collect())
}
fn distance(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn area(p: Pt, a: Pt, b: Pt) -> f64 {
    ((a[0] - p[0]) * (b[1] - p[1]) - (a[1] - p[1]) * (b[0] - p[0])).abs() / 2.
}
fn ratio(p: Pt, a: Pt, b: Pt) -> f64 {
    let [x, y] = [b[0] - a[0], b[1] - a[1]];
    let len = x * x + y * y;
    if len < 1e-9 {
        0.
    } else {
        ((p[0] - a[0]) * x + (p[1] - a[1]) * y) / len
    }
}
fn lerp(a: Pt, b: Pt, t: f64) -> Pt {
    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
}
fn dot_at(r: f64, deg: f64) -> Pt {
    let (s, c) = deg.to_radians().sin_cos();
    [r * c, r * s]
}
fn bounded(p: Pt) -> Pt {
    [p[0].clamp(-4.8, 4.8), p[1].clamp(-4.2, 4.2)]
}
fn pair(v: &J) -> Option<Pt> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
}

struct Scene {
    tri: bool,
    t: f64,
    r: f64,
    half: f64,
    vertices: [Pt; 3],
    edge: f64,
}
impl Scene {
    fn load(req: &J) -> Self {
        let tri = req.get("triangle").and_then(J::as_bool) == Some(true);
        let edge = if tri { 0.01 } else { 0.008 };
        let mut t = read(req.get("t"), if tri { 0.36 } else { 0.38 });
        let mut r = read(req.get("radius"), 4.).clamp(2.2, 4.6);
        let mut half = read(req.get("half"), 60.).clamp(24., 80.);
        let h = 3. * 3f64.sqrt();
        let mut vertices = [[0., h * 0.62], [-3., -h * 0.38], [3., -h * 0.38]];
        for (i, key) in ["A", "B", "C"].iter().enumerate() {
            if let Some(pt) = req.get("vertices").and_then(|v| v.get(key)).and_then(pair) {
                vertices[i] = bounded(pt)
            }
        }
        if let Some(p) = req.get("drag").and_then(pair) {
            match req.get("driver").and_then(J::as_str).unwrap_or("") {
                "graph" => t = edge + p[0].clamp(0., 1.) * (1. - 2. * edge),
                "P" if tri => t = ratio(p, vertices[1], vertices[2]),
                "P" => {
                    let span = 360. - 2. * half;
                    let rel = (p[1].atan2(p[0]).to_degrees() - 270. - half).rem_euclid(360.);
                    t = if rel > span + half { 0. } else { rel / span };
                }
                "A" | "B" if !tri => {
                    r = p[0].hypot(p[1]).clamp(2.2, 4.6);
                    half = p[0]
                        .abs()
                        .max(0.5)
                        .atan2((-p[1]).max(0.4))
                        .to_degrees()
                        .clamp(24., 80.);
                }
                k @ ("A" | "B" | "C") if tri => {
                    vertices[(k.as_bytes()[0] - b'A') as usize] = bounded(p)
                }
                _ => {}
            }
        }
        Self {
            tri,
            t: t.clamp(edge, 1. - edge),
            r,
            half,
            vertices,
            edge,
        }
    }
    fn at(&self, t: f64) -> ([Pt; 7], [f64; 9]) {
        if self.tri {
            let [a, b, c] = self.vertices;
            let p = lerp(b, c, t);
            let e = lerp(a, b, ratio(p, a, b));
            let f = lerp(a, c, ratio(p, a, c));
            (
                [a, b, c, p, e, f, [0., 0.]],
                [
                    distance(p, a),
                    distance(p, b),
                    distance(p, c),
                    distance(p, e),
                    distance(p, f),
                    distance(b, c),
                    area(p, a, b),
                    area(p, a, c),
                    0.,
                ],
            )
        } else {
            let a = dot_at(self.r, 270. - self.half);
            let b = dot_at(self.r, 270. + self.half);
            let p = dot_at(self.r, 270. + self.half + t * (360. - 2. * self.half));
            let d = [0., -self.r];
            let h = [p[0], a[1]];
            let (pa, pb, ab) = (distance(p, a), distance(p, b), distance(a, b));
            let i = std::array::from_fn(|k| (pb * a[k] + pa * b[k] + ab * p[k]) / (pa + pb + ab));
            // P is constrained to the major arc, so its inscribed angle is half the minor arc.
            (
                [a, b, d, p, h, i, [0., 0.]],
                [
                    pa,
                    pb,
                    distance(p, d),
                    distance(d, i),
                    distance(p, h),
                    ab,
                    self.r,
                    self.half,
                    area(p, a, b),
                ],
            )
        }
    }
    fn sample(&self, i: usize, n: usize) -> f64 {
        self.edge + (1. - 2. * self.edge) * i as f64 / (n - 1) as f64
    }
}

fn exact(v: f64, dim: &str) -> String {
    if !v.is_finite() {
        return "未定义".into();
    }
    let suffix = if dim == "angle" { "°" } else { "" };
    for (unit, label) in [
        (1., ""),
        (3f64.sqrt(), "√3"),
        (2f64.sqrt(), "√2"),
        (5f64.sqrt(), "√5"),
        (PI, "π"),
    ] {
        for q in 1..=if label.is_empty() { 12 } else { 6 } {
            let p = (v.abs() * q as f64 / unit).round();
            if p > 1e6 || (v.abs() - unit * p / q as f64).abs() > 1e-9 {
                continue;
            }
            let sign = if v < 0. && p != 0. { "−" } else { "" };
            let num = if p == 1. && !label.is_empty() {
                String::new()
            } else {
                format!("{p:.0}")
            };
            let den = if q == 1 {
                String::new()
            } else {
                format!("/{q}")
            };
            return format!("{sign}{num}{label}{den}{suffix}");
        }
    }
    format!("{v:.3}{suffix}")
}

// Map the editor's aliases to canonical names before calling the shared parser.
fn normalize(expr: &str, keys: &[String]) -> Result<String, String> {
    if expr.chars().count() > 256 {
        return Err("表达式过长".into());
    }
    let text = expr
        .replace("ANG_APB", "∠APB")
        .replace("S_PAB", "S△PAB")
        .replace("S_PAC", "S△PAC")
        .replace('–', "-")
        .replace('²', "^2")
        .replace('³', "^3");
    let mut src = text.as_str();
    let mut out = String::new();
    let mut bars = false;
    let mut ref_end = false;
    while let Some(ch) = src.chars().next() {
        if ch.is_whitespace() {
            src = &src[ch.len_utf8()..];
            continue;
        }
        if ch == '[' {
            let end = src.find(']').ok_or("缺少 ]")?;
            let id = src[1..end].trim();
            if !keys.iter().any(|k| k == id) {
                return Err(format!("未知图元 {id}"));
            }
            if ref_end {
                out.push('*')
            }
            out.push_str(id);
            src = &src[end + 1..];
            ref_end = true;
            continue;
        }
        if ch == '|' {
            if !bars && ref_end {
                out.push('*')
            }
            out.push_str(if bars { ")" } else { "abs(" });
            bars = !bars;
            ref_end = false;
        } else if let Some(key) = keys.iter().find(|key| src.starts_with(key.as_str())) {
            if ref_end {
                out.push('*')
            }
            out.push_str(key);
            src = &src[key.len()..];
            ref_end = true;
            continue;
        } else if let Some(name) =
            ["sqrt", "abs", "sin", "cos", "tan", "pi"]
                .into_iter()
                .find(|name| {
                    src.get(..name.len())
                        .is_some_and(|s| s.eq_ignore_ascii_case(name))
                })
        {
            if ref_end {
                out.push('*')
            }
            out.push_str(name);
            src = &src[name.len()..];
            ref_end = false;
            continue;
        } else {
            let is_param = "kabcmn".contains(ch);
            if ref_end && is_param {
                out.push('*')
            }
            out.push(ch);
            ref_end = is_param;
        }
        src = &src[ch.len_utf8()..];
    }
    if bars {
        return Err("缺少闭合 |".into());
    }
    Ok(out)
}

// These lessons measure angles in degrees, whereas the kernel's AST uses radians.
fn degrees(node: &mut Node) {
    match node {
        Node::Call(name, arg) => {
            degrees(arg);
            if matches!(name.as_str(), "sin" | "cos" | "tan") {
                let raw = std::mem::replace(arg, Box::new(Node::Num(0.)));
                **arg = Node::Bin('*', raw, Box::new(Node::Num(PI / 180.)));
            }
        }
        Node::Neg(x) => degrees(x),
        Node::Bin(_, l, r) => {
            degrees(l);
            degrees(r)
        }
        _ => {}
    }
}

pub fn frame(req: &J) -> Result<Map, String> {
    let mut s = Scene::load(req);
    if let Some(targets)=req.get("targets").and_then(J::as_array) {
        if let Some(t)=targets.iter().filter_map(J::as_f64)
            .filter(|t|(*t-s.t).abs()<0.015 && *t>=s.edge && *t<=1.-s.edge)
            .min_by(|a,b| (a-s.t).abs().total_cmp(&(b-s.t).abs())) { s.t=t; }
    }
    let names: &[&str] = if s.tri { &TRI } else { &CIRCLE };
    let labels: &[&str] = if s.tri {
        &["A", "B", "C", "P", "E", "F"]
    } else {
        &["A", "B", "D", "P", "H", "I", "O"]
    };
    let keys: Vec<String> = names.iter().map(|k| k.to_string()).collect();
    let dims = keys
        .iter()
        .map(|k| {
            if k.starts_with('S') {
                "area"
            } else if k.starts_with('∠') {
                "angle"
            } else {
                "length"
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    let (coords, vals) = s.at(s.t);
    let pts = labels
        .iter()
        .zip(coords)
        .map(|(&k, p)| (k.into(), point(p)))
        .collect();
    let metrics = keys
        .iter()
        .cloned()
        .zip(vals.into_iter().map(number))
        .collect();
    let vertices = ["A", "B", "C"]
        .into_iter()
        .zip(s.vertices)
        .map(|(k, p)| (k.into(), point(p)))
        .collect();
    // △ is a display glyph, not an identifier continuation in dynexpr.
    let ids: Vec<_> = keys.iter().map(|k| k.replace('△', "_")).collect();
    let csv = ids.join(",");
    let exprs = req.get("exprs").and_then(J::as_array).unwrap_or_default();
    if exprs.len() > 128 {
        return Err("最多同时显示 128 条算式".into());
    }
    let n = req
        .get("samples")
        .and_then(J::as_i64)
        .unwrap_or(0)
        .clamp(0, 1024) as usize;
    let n = if n == 1 { 2 } else { n };
    let discover = req.get("discover").and_then(J::as_bool) == Some(true);
    let grid = if discover { n.max(241) } else { n };
    let samples: Vec<_> = (0..grid).map(|i| s.at(s.sample(i, grid)).1).collect();
    let parameters = req.get("params");
    let mut discoveries = Map::new();
    let mut results = vec![];
    let candidates: &[&str] = if !discover {
        &[]
    } else if s.tri {
        &["PA", "PB", "PC", "PE", "PF", "S△PAB", "S△PAC", "PE+PF"]
    } else {
        &[
            "PA",
            "PB",
            "PD",
            "DI",
            "PH",
            "∠APB",
            "S△PAB",
            "(PA+PB)/PD",
            "PA*PB/(2*R*PH)",
        ]
    };
    for (idx, raw) in exprs
        .iter()
        .map(|j| j.as_str().unwrap_or_default())
        .chain(candidates.iter().copied())
        .enumerate()
    {
        let candidate = idx >= exprs.len();
        let parsed = normalize(raw, &keys)
            .map(|v| v.replace('△', "_"))
            .and_then(|src| dynexpr::parse_ast(&src, &ids).map(|ast| (src, ast)));
        let (src, (mut ast, _, params)) = match parsed {
            Ok(v) => v,
            Err(msg) => {
                if !candidate {
                    results.push(J::Object(Map::from([("error".into(), J::String(msg))])))
                }
                continue;
            }
        };
        degrees(&mut ast);
        let meta = parse(&dynexpr::parse_dyn_expr_json(&src, &csv, &dims)).ok();
        let dim = meta
            .as_ref()
            .and_then(|j| j.get("dim"))
            .and_then(J::as_str)
            .unwrap_or("mixed");
        let pv: Vec<_> = params
            .iter()
            .map(|k| {
                read(
                    parameters.and_then(|p| p.get(k)),
                    match k.as_str() {
                        "k" => 0.5,
                        "c" => 0.,
                        _ => 1.,
                    },
                )
            })
            .collect();
        let eval = |v: &[f64; 9]| crate::classroom::value(&ast, &ids, v, &params, &pv);
        let value = eval(&vals);
        let ys: Vec<f64> = samples.iter().map(eval).collect();
        let (min, max) = ys
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &y| {
                (a.min(y), b.max(y))
            });
        let constant = ys.len() >= 3
            && ys.iter().all(|v| v.is_finite())
            && value.is_finite()
            && max - min <= 1e-8 * (1. + value.abs());
        if candidate {
            if constant {
                discoveries.insert(raw.into(), J::String(exact(value, dim)));
            }
            continue;
        }
        let (lo, hi, clipped) = if ys.is_empty() && value.is_finite() {
            (value - 0.5, value + 0.5, false)
        } else {
            crate::classroom::bounds(&mut ys.iter().copied().filter(|v|v.is_finite()).collect::<Vec<_>>())
        };
        let extrema = if !constant && grid>=3 {
            smapimath_core::extrema(s.edge,1.-s.edge,|t|eval(&s.at(t).1))
        } else { vec![] };
        let critical = extrema.iter().map(|e|number(e[0])).collect();
        let extrema = extrema.into_iter().map(|e|J::Array(e.into_iter().map(number).collect())).collect();
        let line = if n == grid {
            ys.into_iter().map(number).collect()
        } else {
            (0..n)
                .map(|i| number(eval(&s.at(s.sample(i, n)).1)))
                .collect()
        };
        results.push(J::Object(Map::from([
            ("value".into(), number(value)),
            ("exact".into(), J::String(exact(value, dim))),
            ("dim".into(), J::String(dim.into())),
            (
                "params".into(),
                J::Array(params.into_iter().map(J::String).collect()),
            ),
            ("ys".into(), J::Array(line)),
            ("lo".into(), number(lo)),
            ("hi".into(), number(hi)),
            ("clipped".into(), J::Bool(clipped)),
            ("extrema".into(),J::Array(extrema)),
            ("critical".into(), J::Array(critical)),
            ("constant".into(), J::Bool(constant)),
        ])));
    }
    Ok(Map::from([
        ("points".into(), J::Object(pts)),
        ("metrics".into(), J::Object(metrics)),
        ("vertices".into(), J::Object(vertices)),
        ("t".into(), number(s.t)),
        ("radius".into(), number(s.r)),
        ("half".into(), number(s.half)),
        ("results".into(), J::Array(results)),
        ("discoveries".into(), J::Object(discoveries)),
    ]))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn render(src: &str) -> Map {
        frame(&parse(src).unwrap()).unwrap()
    }
    #[test]
    fn circle_identities_degrees_and_parameters() {
        let data = render(
            r#"{"samples":240,"discover":true,"exprs":["(PA+PB)/PD","PA*PB/(2R*PH)","sin(∠APB)","kPA+√2/2*PB","|[PA]-[PB]|","S△PAB","180-ANG_APB","π","PA+2","PA+S_PAB"],"params":{"k":0.8660254037844386}}"#,
        );
        let out = data["results"].as_array().unwrap();
        for row in out {
            assert!(row.get("error").is_none(), "{row:?}");
            assert_eq!(row.get("ys").unwrap().as_array().unwrap().len(), 240);
        }
        let exact = |i: usize| out[i].get("exact").unwrap().as_str().unwrap();
        assert_eq!(exact(0), "√3");
        assert_eq!(exact(1), "1");
        assert_eq!(exact(2), "√3/2");
        assert_eq!(exact(6), "120°");
        assert_eq!(exact(7), "π");
        assert_eq!(out[5].get("dim").unwrap().as_str(), Some("area"));
        assert_eq!(out[8].get("dim").unwrap().as_str(), Some("length"));
        assert_eq!(out[9].get("dim").unwrap().as_str(), Some("mixed"));
        let metrics = data["metrics"].as_object().unwrap();
        let (pa, pb) = (
            metrics["PA"].as_f64().unwrap(),
            metrics["PB"].as_f64().unwrap(),
        );
        assert!(
            (out[3].get("value").unwrap().as_f64().unwrap()
                - (pa * 3f64.sqrt() + pb * 2f64.sqrt()) / 2.)
                .abs()
                < 1e-9
        );
        assert_eq!(out[4].get("value").unwrap().as_f64(), Some((pa - pb).abs()));
        assert_eq!(
            data["discoveries"].get("(PA+PB)/PD").unwrap().as_str(),
            Some("√3")
        );
    }
    #[test]
    fn triangle_discovery_and_critical_point_follow_vertices() {
        let data =
            render(r#"{"triangle":true,"discover":true,"exprs":["PA","PE+PF"],"samples":241}"#);
        assert_eq!(
            data["discoveries"].get("PE+PF").unwrap().as_str(),
            Some("3√3")
        );
        let out = data["results"].as_array().unwrap();
        assert_eq!(out[1].get("constant"), Some(&J::Bool(true)));
        assert_eq!(
            out[0].get("critical").unwrap().as_array().unwrap()[0].as_f64(),
            Some(0.5)
        );
        let moved = render(r#"{"triangle":true,"discover":true,"driver":"A","drag":[-1,3]}"#);
        assert!(moved["discoveries"].get("PE+PF").is_none());
    }
    #[test]
    fn drag_is_bidirectional_and_constrained() {
        for tri in [false, true] {
            let edge = if tri { 0.01 } else { 0.008 };
            for x in [0., 0.22, 0.5, 1.] {
                let d = render(&format!(
                    r#"{{"triangle":{tri},"driver":"graph","drag":[{x},0]}}"#
                ));
                let p = d["points"].get("P").unwrap().to_json_string();
                let inverse = render(&format!(r#"{{"triangle":{tri},"driver":"P","drag":{p}}}"#));
                assert!(
                    (inverse["t"].as_f64().unwrap() - (edge + x * (1. - 2. * edge))).abs() < 1e-10
                );
            }
        }
    }
    #[test]
    fn preview_and_errors_are_per_formula() {
        let d = render(r#"{"exprs":["√3/2","PA+???","1/(PA-PA)","|PA","PB","[bad]","ZZZ"]}"#);
        let out = d["results"].as_array().unwrap();
        assert_eq!(out[0].get("exact").unwrap().as_str(), Some("√3/2"));
        assert_eq!(out[0].get("ys").unwrap().as_array().unwrap().len(), 0);
        for i in [1, 3, 5, 6] {
            assert!(out[i].get("error").is_some())
        }
        assert_eq!(out[2].get("value"), Some(&J::Null));
        assert!(out[4].get("value").unwrap().as_f64().unwrap() > 0.);
    }
}
