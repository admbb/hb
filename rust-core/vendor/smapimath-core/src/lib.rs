mod analysis;
pub mod command;
mod conic;
pub mod dynexpr;
mod export;
mod expr;
mod geometry;
mod inequality;
mod locus;
pub mod naming;
pub mod scene;
pub mod solid3d;
mod symbolic;
pub use expr::Expr;
use expr::GeoEnv;
use geometry::{Path, Spec};
pub use scene::{MAX_CURVES, MAX_NODES, MAX_PARAMS};
use std::f64::consts::TAU;
use std::ops::{Add, Mul, Sub};
#[derive(Clone, Copy, Debug, PartialEq)]
struct P(f64, f64);
impl Add for P {
    type Output = P;
    fn add(self, b: P) -> P {
        P(self.0 + b.0, self.1 + b.1)
    }
}
impl Sub for P {
    type Output = P;
    fn sub(self, b: P) -> P {
        P(self.0 - b.0, self.1 - b.1)
    }
}
impl Mul<f64> for P {
    type Output = P;
    fn mul(self, k: f64) -> P {
        P(self.0 * k, self.1 * k)
    }
}
impl P {
    fn dot(self, b: P) -> f64 {
        self.0 * b.0 + self.1 * b.1
    }
    fn normal(self) -> P {
        P(-self.1, self.0)
    }
    fn len(self) -> f64 {
        self.0.hypot(self.1)
    }
}
#[derive(Clone, Copy, Debug)]
enum Shape {
    Pt(P),
    Line(P, P, bool),
    Circle(P, f64),
    Bad(u8),
}
use Shape::*;
const NONE: Shape = Bad(1);
const MULTIPLE: Shape = Bad(2);
const DEGENERATE: Shape = Bad(3);
fn point(p: P) -> Shape {
    if p.0.is_finite() && p.1.is_finite() {
        Pt(p)
    } else {
        Bad(4)
    }
}
fn line(a: P, b: P, seg: bool) -> Shape {
    if !a.valid() || !b.valid() || (a - b).len() < 1e-12 {
        DEGENERATE
    } else {
        Line(a, b - a, seg)
    }
}
fn circle(a: P, r: f64) -> Shape {
    if !a.valid() || !r.is_finite() || r <= 1e-12 {
        DEGENERATE
    } else {
        Circle(a, r)
    }
}
fn at(s: Shape, t: f64) -> Shape {
    match s {
        Line(a, d, seg) => point(a + d * if seg { t.clamp(0., 1.) } else { t }),
        Circle(c, r) => point(c + P((TAU * t).cos(), (TAU * t).sin()) * r),
        _ => NONE,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LinearBounds {
    Infinite,
    Ray,
    Segment,
}

fn in_linear_bounds(bounds: LinearBounds, t: f64) -> bool {
    match bounds {
        LinearBounds::Infinite => true,
        LinearBounds::Ray => t >= -1e-10,
        LinearBounds::Segment => (-1e-10..=1. + 1e-10).contains(&t),
    }
}

fn project_interval(origin: P, dir: P, bounds: LinearBounds, base: P, axis_u: P) -> (f64, f64) {
    let s0 = (origin - base).dot(axis_u);
    match bounds {
        LinearBounds::Infinite => (f64::NEG_INFINITY, f64::INFINITY),
        LinearBounds::Ray => {
            if dir.dot(axis_u) >= 0. {
                (s0, f64::INFINITY)
            } else {
                (f64::NEG_INFINITY, s0)
            }
        }
        LinearBounds::Segment => {
            let s1 = (origin + dir - base).dot(axis_u);
            (s0.min(s1), s0.max(s1))
        }
    }
}

fn intersect_bounded(
    a: Shape,
    ba: LinearBounds,
    b: Shape,
    bb: LinearBounds,
    second: bool,
) -> Shape {
    let pair = |base: P, dir: P, h2: f64, r: f64| {
        let eps = 1e-12 * r * r;
        if h2 < -eps || second && h2 <= eps {
            NONE
        } else if h2 <= eps {
            point(base)
        } else {
            point(base + dir * (if second { -1. } else { 1. } * h2.sqrt()))
        }
    };
    match (a, b) {
        (Line(p, d, _), Line(q, e, _)) => {
            let dl = d.len();
            let el = e.len();
            if dl < 1e-15 || el < 1e-15 {
                return DEGENERATE;
            }
            let det = d.normal().dot(e);
            let v = q - p;
            if det.abs() <= 1e-12 * dl * el {
                let scale = dl.max(el).max(v.len());
                let perp_dist = d.normal().dot(v).abs() / dl;
                if perp_dist > 16. * f64::EPSILON * scale {
                    return NONE;
                }
                let u = d * (1. / dl);
                let (a0, a1) = project_interval(p, d, ba, p, u);
                let (b0, b1) = project_interval(q, e, bb, p, u);
                let lo = a0.max(b0);
                let hi = a1.min(b1);
                let eps = 16. * f64::EPSILON * scale;
                if hi < lo - eps {
                    return NONE;
                }
                if lo.is_finite() && hi.is_finite() && hi <= lo + eps {
                    return if second {
                        NONE
                    } else {
                        point(p + u * (0.5 * (lo + hi)))
                    };
                }
                return MULTIPLE;
            }
            let u = v.normal().dot(e) / det;
            let t = v.normal().dot(d) / det;
            if !second && in_linear_bounds(ba, u) && in_linear_bounds(bb, t) {
                point(p + d * u)
            } else {
                NONE
            }
        }
        (Line(p, d, _), Circle(c, r)) | (Circle(c, r), Line(p, d, _)) => {
            let lb = if matches!(a, Line(..)) { ba } else { bb };
            let unit = d * (1. / d.len());
            let base = p + unit * (c - p).dot(unit);
            let v = base - c;
            let h = pair(base, unit, r * r - v.dot(v), r);
            if let Pt(z) = h {
                if !in_linear_bounds(lb, (z - p).dot(d) / d.dot(d)) {
                    return NONE;
                }
            }
            h
        }
        (Circle(p, r), Circle(q, s)) => {
            let d = (q - p).len();
            if d <= 1e-12 {
                return if (r - s).abs() < 1e-12 {
                    MULTIPLE
                } else {
                    NONE
                };
            }
            let u = (q - p) * (1. / d);
            let t = (r * r - s * s + d * d) / (2. * d);
            pair(p + u * t, u.normal() * -1., r * r - t * t, r)
        }
        _ => NONE,
    }
}

#[cfg(test)]
fn intersect(a: Shape, b: Shape, second: bool) -> Shape {
    let bounds_of = |s: Shape| match s {
        Line(_, _, true) => LinearBounds::Segment,
        _ => LinearBounds::Infinite,
    };
    intersect_bounded(a, bounds_of(a), b, bounds_of(b), second)
}
impl Shape {
    fn row(self) -> [f64; 5] {
        let n = f64::NAN;
        match self {
            Pt(P(x, y)) => [0., x, y, n, n],
            Line(P(x, y), P(u, v), _) => [0., x, y, x + u, y + v],
            Circle(P(x, y), r) => [0., x, y, r, n],
            Bad(k) => [k as f64, n, n, n, n],
        }
    }
}
#[derive(Clone)]
pub struct World {
    formulas: Vec<Option<Expr>>,
    sources: Vec<String>,
    node_sources: Vec<Option<String>>,
    inputs: Vec<[f64; 4]>,
    values: Vec<Shape>,
    param_names: Vec<String>,
    param_values: Vec<f64>,
    param_dirty: Vec<bool>,
    node_names: Vec<String>,
    scalar_nodes: Vec<bool>,
    node_exprs: Vec<Vec<Expr>>,
    angle_deg: bool,
    continuity_tracking: bool,
    specs: Vec<Spec>,
    paths: Vec<Path>,
    metrics: Vec<f64>,
    trace: Option<(usize, P)>,
    pub changed: Vec<usize>,
}
impl Default for World {
    fn default() -> Self {
        Self {
            formulas: Vec::new(),
            sources: Vec::new(),
            node_sources: Vec::new(),
            inputs: Vec::new(),
            values: Vec::new(),
            param_names: ["a", "b", "c", "d", "k", "m", "n", "r"]
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            param_values: vec![1., 1., 0., 1., 1., 1., 1., 1.],
            param_dirty: vec![false; 8],
            node_names: Vec::new(),
            scalar_nodes: Vec::new(),
            node_exprs: Vec::new(),
            angle_deg: false,
            continuity_tracking: true,
            specs: Vec::new(),
            paths: Vec::new(),
            metrics: Vec::new(),
            trace: None,
            changed: Vec::new(),
        }
    }
}
impl World {
    pub fn set_param(&mut self, name: &str, value: f64) -> i32 {
        if !value.is_finite() {
            return -1;
        }
        let norm = naming::normalize_greek(&name.trim().to_ascii_lowercase());
        if !naming::is_valid_label(&norm) {
            return -1;
        }
        let idx = if let Some(pos) = self.param_names.iter().position(|n| n == &norm) {
            pos
        } else {
            if self.param_names.len() >= MAX_PARAMS {
                return -1;
            }
            let pos = self.param_names.len();
            self.param_names.push(norm);
            self.param_values.push(value);
            self.param_dirty.push(true);
            return pos as i32;
        };
        if self.param_values[idx] != value {
            self.param_values[idx] = value;
            self.param_dirty[idx] = true;
        }
        idx as i32
    }
    pub fn get_param(&self, name: &str) -> f64 {
        let norm = naming::normalize_greek(&name.trim().to_ascii_lowercase());
        self.param_names
            .iter()
            .position(|n| n == &norm)
            .map_or(f64::NAN, |i| self.param_values[i])
    }
    pub fn param_names_csv(&self) -> String {
        self.param_names.join(",")
    }
    pub fn curve_params_csv(&self, i: usize) -> String {
        self.expr(i).map_or_else(String::new, |e| {
            e.param_indices
                .iter()
                .filter_map(|&pi| self.param_names.get(pi).map(String::as_str))
                .collect::<Vec<_>>()
                .join(",")
        })
    }
    pub fn curve_deps(&self, i: usize) -> Vec<u32> {
        self.expr(i).map_or_else(Vec::new, |e| {
            e.curve_deps.iter().map(|&d| d as u32).collect()
        })
    }
    pub fn curve_name(&self, i: usize) -> String {
        self.expr(i).map_or_else(String::new, |e| e.name.clone())
    }
    pub fn set_angle_unit(&mut self, deg: bool) {
        if self.angle_deg != deg {
            self.angle_deg = deg;
            self.inputs.clear();
        }
    }
    pub fn angle_unit(&self) -> bool {
        self.angle_deg
    }
    pub fn set_continuity_tracking(&mut self, on: bool) {
        self.continuity_tracking = on;
    }
    pub fn continuity_tracking(&self) -> bool {
        self.continuity_tracking
    }
    pub fn format_exact(&self, v: f64) -> String {
        symbolic::format_exact(v)
    }
    pub fn format_exact_point(&self, x: f64, y: f64) -> String {
        symbolic::format_exact_point(x, y)
    }
    pub fn render_3d(&self, cfg_json: &str) -> String {
        solid3d::render_3d_json(cfg_json)
    }
    pub fn export_3d_tikz(&self, cfg_json: &str) -> String {
        solid3d::export_3d_tikz(cfg_json)
    }
    pub fn parse_dyn_expr(
        &self,
        expr: &str,
        token_names_csv: &str,
        token_dims_csv: &str,
    ) -> String {
        dynexpr::parse_dyn_expr_json(expr, token_names_csv, token_dims_csv)
    }
    pub fn eval_dyn_expr(
        &self,
        expr: &str,
        token_names_csv: &str,
        token_vals: &[f64],
        param_names_csv: &str,
        param_vals: &[f64],
    ) -> f64 {
        dynexpr::eval_dyn_expr(expr, token_names_csv, token_vals, param_names_csv, param_vals)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn sweep_dyn_exprs(
        &self,
        driver_idx: usize,
        steps: usize,
        exprs_sep: &str,
        token_names_csv: &str,
        token_node_ids: &[i32],
        param_names_csv: &str,
        param_vals: &[f64],
        x_expr: &str,
    ) -> String {
        dynexpr::sweep_dyn_exprs_json(
            self,
            driver_idx,
            steps,
            exprs_sep,
            token_names_csv,
            token_node_ids,
            param_names_csv,
            param_vals,
            x_expr,
        )
    }
    pub fn symbolic_derivative(&self, i: usize, order: usize) -> String {
        let Some(expr) = self.expr(i) else {
            return String::new();
        };
        if expr.kind != 0 {
            return String::new();
        }
        let tree = if self.angle_deg {
            let Some(d1) = symbolic::differentiate(expr.tree(), true).map(symbolic::simplify) else {
                return String::new();
            };
            if order == 2 {
                let Some(d2) = symbolic::differentiate(&d1, true).map(symbolic::simplify) else {
                    return String::new();
                };
                d2
            } else {
                d1
            }
        } else if order == 2 {
            let Some(d2) = &expr.symbolic_d2 else {
                return String::new();
            };
            (**d2).clone()
        } else {
            let Some(d1) = &expr.symbolic_d1 else {
                return String::new();
            };
            (**d1).clone()
        };
        symbolic::format_tree(&tree, &self.param_names, &self.node_names)
    }
    pub fn format_equation(&self, i: usize, form: usize) -> String {
        match self.value(i) {
            Circle(c, r) => symbolic::format_circle_eq(c.0, c.1, r, form != 0),
            Line(p, d, _) => symbolic::format_line_eq(p, d, form != 0),
            _ => self
                .paths
                .get(i)
                .map_or_else(String::new, symbolic::format_conic_eq),
        }
    }
    pub fn fill_region(&self, i: usize, b: &[f64], scale: f64) -> Vec<f64> {
        let Some(expr) = self.expr(i) else {
            return vec![];
        };
        let Some(ineq) = &expr.ineq else {
            return vec![];
        };
        if b.len() != 4 || scale <= 0. {
            return vec![];
        }
        let geo = self.geo_env();
        ineq.sample_fill(&self.param_values, Some(&geo), self.angle_deg, b, scale)
    }
    pub fn curve_strict(&self, i: usize) -> bool {
        self.expr(i)
            .and_then(|e| e.ineq.as_ref())
            .is_some_and(|iq| iq.all_strict())
    }
    pub fn value_table(&self, i: usize, start: f64, end: f64, step: f64) -> Vec<f64> {
        if !(start.is_finite() && end.is_finite() && step.is_finite()) || step <= 0. || end < start
        {
            return vec![];
        }
        let mut out = Vec::new();
        let mut k = 0usize;
        while k <= 200 {
            let x = start + step * k as f64;
            if x > end + step * 1e-6 {
                break;
            }
            out.push(x);
            out.push(self.eval(i, x));
            k += 1;
        }
        out
    }
    fn geo_env(&self) -> GeoEnv<'_> {
        GeoEnv {
            values: &self.values,
            metrics: &self.metrics,
            paths: &self.paths,
        }
    }
    pub fn set_node_meta(&mut self, names_csv: &str, kinds_csv: &str) {
        self.node_names = if names_csv.is_empty() {
            Vec::new()
        } else {
            names_csv.split(',').map(str::to_owned).collect()
        };
        self.scalar_nodes = if kinds_csv.is_empty() {
            Vec::new()
        } else {
            kinds_csv
                .split(',')
                .map(|k| {
                    matches!(
                        k,
                        "exprScalar"
                            | "distance"
                            | "measureArea"
                            | "slopeMark"
                            | "area"
                            | "dynArea"
                            | "areaBetween"
                            | "conicEccentricity"
                    )
                })
                .collect()
        };
    }
    pub fn curve_node_deps(&self, i: usize) -> Vec<u32> {
        self.expr(i).map_or_else(Vec::new, |e| {
            e.node_deps.iter().map(|&d| d as u32).collect()
        })
    }
    pub fn define_expr(
        &mut self,
        i: usize,
        kind: &str,
        exprs_sep: &str,
        refs: &[f64],
        count: usize,
    ) -> bool {
        if !self.define(i, kind, refs, count) {
            return false;
        }
        let prev_len = self.param_names.len();
        let mut compiled = Vec::new();
        for part in exprs_sep.split('\n') {
            let Ok(e) = Expr::compile_full(
                part,
                &self.formulas,
                &mut self.param_names,
                &self.node_names,
                &self.scalar_nodes,
            ) else {
                self.param_names.truncate(prev_len);
                return false;
            };
            if e.node_deps.iter().any(|&ni| ni >= i) {
                self.param_names.truncate(prev_len);
                return false;
            }
            compiled.push(e);
        }
        if self.param_values.len() < self.param_names.len() {
            self.param_values.resize(self.param_names.len(), 1.);
            self.param_dirty.resize(self.param_names.len(), false);
        }
        if self.node_exprs.len() <= i {
            self.node_exprs.resize_with(i + 1, Vec::new);
        }
        if self.node_sources.len() <= i {
            self.node_sources.resize(i + 1, None);
        }
        self.node_sources[i] = Some(exprs_sep.to_owned());
        self.node_exprs[i] = compiled;
        true
    }
    pub fn node_expr_params(&self, i: usize) -> String {
        let Some(list) = self.node_exprs.get(i) else {
            return String::new();
        };
        let mut out: Vec<&str> = Vec::new();
        for e in list {
            for &pi in &e.param_indices {
                if let Some(nm) = self.param_names.get(pi) {
                    if !out.contains(&nm.as_str()) {
                        out.push(nm.as_str());
                    }
                }
            }
        }
        out.join(",")
    }
    pub fn node_expr_node_deps(&self, i: usize) -> Vec<u32> {
        let Some(list) = self.node_exprs.get(i) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for e in list {
            for &ni in &e.node_deps {
                let u = ni as u32;
                if !out.contains(&u) {
                    out.push(u);
                }
            }
        }
        out
    }
    pub fn node_expr_curve_deps(&self, i: usize) -> Vec<u32> {
        let Some(list) = self.node_exprs.get(i) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for e in list {
            for &ci in &e.curve_deps {
                let u = ci as u32;
                if !out.contains(&u) {
                    out.push(u);
                }
            }
        }
        out
    }
    pub fn compile(&mut self, i: usize, s: &str) -> i32 {
        if i >= MAX_CURVES {
            return -1;
        }
        // Ref owns a snapshot. Rebind in lexical order, including previously
        // invalid descendants so a repaired definition restores the chain.
        if self.sources.len() <= i {
            self.sources.resize(i + 1, String::new());
        }
        self.sources[i] = if s.len() <= 2048 { s.to_owned() } else { String::new() };
        let result = self.compile_slot(i, s);
        for j in i + 1..self.sources.len() {
            let source = self.sources[j].clone();
            self.compile_slot(j, &source);
        }
        for j in 0..self.node_sources.len() {
            if let Some(source) = self.node_sources[j].clone() {
                let spec = self.specs[j].clone();
                self.node_exprs[j].clear();
                self.define_expr(j, &spec.kind, &source, &spec.refs, spec.count);
            }
        }
        result
    }
    fn compile_slot(&mut self, i: usize, s: &str) -> i32 {
        if self.formulas.len() <= i {
            self.formulas.resize_with(i + 1, || None);
        }
        let prev_len = self.param_names.len();
        let compiled = Expr::compile_full(
            s,
            &self.formulas[..i],
            &mut self.param_names,
            &self.node_names,
            &self.scalar_nodes,
        );
        match compiled {
            Ok(expr) => {
                if self.param_values.len() < self.param_names.len() {
                    self.param_values.resize(self.param_names.len(), 1.);
                    self.param_dirty.resize(self.param_names.len(), false);
                }
                let args = expr.args as i32;
                self.formulas[i] = Some(expr);
                self.inputs.clear();
                args
            }
            Err(_) => {
                self.param_names.truncate(prev_len);
                self.formulas[i] = None;
                self.inputs.clear();
                -1
            }
        }
    }
    fn expr(&self, i: usize) -> Option<&Expr> {
        self.formulas.get(i)?.as_ref()
    }
    pub fn eval(&self, i: usize, x: f64) -> f64 {
        let geo = self.geo_env();
        self.expr(i).map_or(f64::NAN, |f| {
            f.value_full(x, 0., &self.param_values, Some(&geo), self.angle_deg)
        })
    }
    pub fn sample(&self, i: usize, l: f64, r: f64, sx: f64, sy: f64) -> Vec<f64> {
        let geo = self.geo_env();
        self.expr(i).map_or_else(Vec::new, |f| {
            Expr::adaptive(
                |x| f.value_full(x, 0., &self.param_values, Some(&geo), self.angle_deg),
                l,
                r,
                sx,
                sy,
            )
        })
    }
    fn value(&self, i: usize) -> Shape {
        self.values.get(i).copied().unwrap_or(NONE)
    }
    pub fn old_parallel_ratio(&self, i: usize, t: f64) -> f64 {
        // Old importer interpolates towards the ideal point as if finite, then projects.
        match self.value(i) {
            Line(p, u, _) => t * (1. - p.dot(u)),
            _ => t,
        }
    }
    pub fn crossing(&self, i: usize, j: usize, branch: bool) -> Vec<f64> {
        self.cross(i, j, usize::from(branch)).row().to_vec()
    }
    pub fn crossing_index(&self, i: usize, j: usize, branch: usize) -> Vec<f64> {
        self.cross(i, j, branch).row().to_vec()
    }
    pub fn axis_crossing(&self, i: usize, axis: usize, branch: usize) -> Vec<f64> {
        self.axis_cross_shape(i, axis, branch).row().to_vec()
    }
    pub fn export_tikz(
        &self,
        b: &[f64],
        names: &[String],
        kinds: &[String],
        axes: bool,
        grid: bool,
    ) -> String {
        export::export_tikz(self, b, names, kinds, axes, grid)
    }
    pub fn project(&self, i: usize, curve: bool, x: f64, y: f64, span: f64) -> Vec<f64> {
        if curve {
            self.curve_project(i, P(x, y), span)
        } else {
            self.projection(i, -1., x, y)
        }
    }
    fn linear_bounds(&self, i: usize, shape: Shape) -> LinearBounds {
        match shape {
            Line(_, _, true) => LinearBounds::Segment,
            Line(..) if self.kind(i) == "ray" => LinearBounds::Ray,
            _ => LinearBounds::Infinite,
        }
    }
    fn all_crossings(&self, i: usize, j: usize) -> Vec<P> {
        let a = self.value(i);
        let b = self.value(j);
        let empty = Path::Empty;
        let pa = self.paths.get(i).unwrap_or(&empty);
        let pb = self.paths.get(j).unwrap_or(&empty);
        let is_ext = |p: &Path| matches!(p, Path::Arc(..) | Path::Focus(..) | Path::Five(..));
        if !is_ext(pa) && !is_ext(pb) {
            let ba = self.linear_bounds(i, a);
            let bb = self.linear_bounds(j, b);
            let mut out = Vec::new();
            for br in [false, true] {
                if let Pt(p) = intersect_bounded(a, ba, b, bb, br) {
                    if self.bounded(i, p)
                        && self.bounded(j, p)
                        && out.iter().all(|prev: &P| (*prev - p).len() > 1e-7)
                    {
                        out.push(p);
                    }
                }
            }
            return out;
        }
        let qa = conic::conic_matrix(a, pa);
        let qb = conic::conic_matrix(b, pb);
        match (a, b, qa, qb) {
            (Line(p, d, s), _, _, Some(q)) => conic::intersect_line_conic(p, d, &q)
                .into_iter()
                .filter(|&pt| {
                    let t = (pt - p).dot(d) / d.dot(d);
                    (!s || (-1e-10..=1. + 1e-10).contains(&t))
                        && self.bounded(i, pt)
                        && conic::path_contains(pb, pt)
                })
                .collect(),
            (_, Line(p, d, s), Some(q), _) => conic::intersect_line_conic(p, d, &q)
                .into_iter()
                .filter(|&pt| {
                    let t = (pt - p).dot(d) / d.dot(d);
                    (!s || (-1e-10..=1. + 1e-10).contains(&t))
                        && self.bounded(j, pt)
                        && conic::path_contains(pa, pt)
                })
                .collect(),
            (_, _, Some(q1), Some(q2)) => conic::intersect_conic_conic(&q1, &q2)
                .into_iter()
                .filter(|&pt| conic::path_contains(pa, pt) && conic::path_contains(pb, pt))
                .collect(),
            _ => vec![],
        }
    }
    fn all_contact_points(&self, pt_idx: usize, conic_idx: usize) -> Vec<P> {
        let Pt(u) = self.value(pt_idx) else {
            return vec![];
        };
        if let Circle(c, r) = self.value(conic_idx) {
            let d = u - c;
            let dd = d.dot(d);
            if dd < 1e-14 {
                return vec![];
            }
            let s = r * r / dd;
            if s > 1. + 1e-10 {
                return vec![];
            }
            let foot = c + d * s;
            if (1. - s).abs() < 1e-10 {
                return vec![foot];
            }
            let off = d.normal() * (s * (1. - s)).max(0.).sqrt();
            return vec![foot - off, foot + off];
        }
        let empty = Path::Empty;
        if let Some(q) = conic::conic_matrix(
            self.value(conic_idx),
            self.paths.get(conic_idx).unwrap_or(&empty),
        ) {
            conic::tangent_points(u, &q)
        } else {
            vec![]
        }
    }
    fn assign_continuous_branches(
        candidates: &[P],
        siblings: &[(usize, usize, Option<P>)],
    ) -> Vec<(usize, Shape)> {
        let canonical = |sibs: &[(usize, usize, Option<P>)]| -> Vec<(usize, Shape)> {
            sibs.iter()
                .map(|&(ni, br, _)| (ni, candidates.get(br).copied().map_or(NONE, point)))
                .collect()
        };
        if candidates.len() < 2
            || siblings.is_empty()
            || siblings.iter().all(|s| s.2.is_none())
            || siblings.len() > 4
            || candidates.len() > 4
        {
            return canonical(siblings);
        }
        let canon_cost: f64 = siblings
            .iter()
            .map(|&(_, br, prev)| match (prev, candidates.get(br)) {
                (Some(p), Some(&c)) => (p - c).len(),
                (Some(_), None) => 1e6,
                _ => 0.,
            })
            .sum();
        let m = siblings.len();
        let k = candidates.len();
        let mut used = [false; 4];
        let mut cur = [usize::MAX; 4];
        let mut best_cost = f64::INFINITY;
        let mut best_assign = [usize::MAX; 4];
        #[allow(clippy::too_many_arguments)]
        fn search(
            idx: usize,
            m: usize,
            k: usize,
            cost: f64,
            candidates: &[P],
            siblings: &[(usize, usize, Option<P>)],
            used: &mut [bool; 4],
            cur: &mut [usize; 4],
            best_cost: &mut f64,
            best_assign: &mut [usize; 4],
        ) {
            if cost >= *best_cost {
                return;
            }
            if idx == m {
                *best_cost = cost;
                *best_assign = *cur;
                return;
            }
            let prev = siblings[idx].2;
            for c_idx in 0..k {
                if used[c_idx] {
                    continue;
                }
                let step = prev.map_or(0., |p| (p - candidates[c_idx]).len());
                used[c_idx] = true;
                cur[idx] = c_idx;
                search(
                    idx + 1,
                    m,
                    k,
                    cost + step,
                    candidates,
                    siblings,
                    used,
                    cur,
                    best_cost,
                    best_assign,
                );
                used[c_idx] = false;
            }
            // Allow leaving a sibling unassigned if there are fewer candidates than siblings
            if m > k {
                cur[idx] = usize::MAX;
                let step = if prev.is_some() { 1e6 } else { 0. };
                search(
                    idx + 1,
                    m,
                    k,
                    cost + step,
                    candidates,
                    siblings,
                    used,
                    cur,
                    best_cost,
                    best_assign,
                );
            }
        }
        search(
            0,
            m,
            k,
            0.,
            candidates,
            siblings,
            &mut used,
            &mut cur,
            &mut best_cost,
            &mut best_assign,
        );
        if best_cost < 0.72 * canon_cost {
            siblings
                .iter()
                .enumerate()
                .map(|(idx, &(ni, _, _))| {
                    let ci = best_assign[idx];
                    (ni, if ci < k { point(candidates[ci]) } else { NONE })
                })
                .collect()
        } else {
            canonical(siblings)
        }
    }
    fn cross(&self, i: usize, j: usize, branch: usize) -> Shape {
        let a = self.value(i);
        let b = self.value(j);
        let empty = Path::Empty;
        let pa = self.paths.get(i).unwrap_or(&empty);
        let pb = self.paths.get(j).unwrap_or(&empty);
        let is_ext = |p: &Path| matches!(p, Path::Arc(..) | Path::Focus(..) | Path::Five(..));
        if !is_ext(pa) && !is_ext(pb) {
            if branch >= 2 {
                return NONE;
            }
            let ba = self.linear_bounds(i, a);
            let bb = self.linear_bounds(j, b);
            let q = intersect_bounded(a, ba, b, bb, branch != 0);
            if let Pt(p) = q {
                if !self.bounded(i, p) || !self.bounded(j, p) {
                    return NONE;
                }
            }
            return q;
        }
        let pts = self.all_crossings(i, j);
        pts.get(branch).copied().map_or(NONE, point)
    }
    pub fn metric(&self, i: usize) -> f64 {
        self.metrics.get(i).copied().unwrap_or(f64::NAN)
    }
    pub fn extras(&mut self, p: &[f64]) {
        if p.len() == 5 && p.iter().all(|x| x.is_finite()) {
            for (j, &x) in p.iter().enumerate() {
                if self.param_values[j + 3] != x {
                    self.param_values[j + 3] = x;
                    self.param_dirty[j + 3] = true;
                }
            }
        }
    }
    // Topological input order is checked before any mutation. Only dirty descendants evaluate.
    pub fn batch(&mut self, data: &[f64]) -> Vec<f64> {
        self.batch_motion(data, None)
    }
    // During phase-only previews the driver's entire locus is invariant.
    // Scratch sampling skips all loci to avoid recursively resampling earlier paths.
    fn batch_motion(&mut self, data: &[f64], driver: Option<usize>) -> Vec<f64> {
        if data.len() < 3
            || (data.len() - 3) % 4 != 0
            || (data.len() - 3) / 4 > MAX_NODES
            || !data.iter().all(|x| x.is_finite())
        {
            return vec![];
        }
        let rows = data[3..].chunks_exact(4);
        for (i, row) in rows.clone().enumerate() {
            let forward = |ci: f64| self.expr(ci as usize)
                .is_some_and(|e| e.node_deps.iter().any(|&p| p >= i));
            if (row[0] == 10. && forward(row[1]))
                || (row[0] == 12. && self.specs.get(i).is_some_and(|spec| {
                    board::function_slots(&spec.kind).iter().any(|&slot|
                        spec.refs.get(slot).is_some_and(|&ci| forward(ci)))
                }))
            {
                return vec![];
            }
            let count = match row[0] as usize {
                0 | 1 | 10 | 12 => 0,
                2..=8 => 2,
                9 | 11 => 1,
                _ => return vec![],
            };
            if row[1..1 + count]
                .iter()
                .any(|x| *x < 0. || x.fract() != 0. || *x >= i as f64)
            {
                return vec![];
            }
        }
        for j in 0..3 {
            if self.param_values[j] != data[j] {
                self.param_values[j] = data[j];
                self.param_dirty[j] = true;
            }
        }
        let dirty_params = std::mem::replace(&mut self.param_dirty, vec![false; self.param_names.len()]);
        let any_param_dirty = dirty_params.iter().any(|&d| d);
        let expr_dirty = |expr: &Expr, dirty_nodes: &[bool]| -> bool {
            (any_param_dirty
                && expr
                    .param_indices
                    .iter()
                    .any(|&pi| dirty_params.get(pi).copied().unwrap_or(false)))
                || expr
                    .node_deps
                    .iter()
                    .any(|&ni| dirty_nodes.get(ni).copied().unwrap_or(false))
        };
        self.changed.clear();
        let n = rows.len();
        let had_prev = self.inputs.len() == n;
        let prev_values = if had_prev {
            self.values.clone()
        } else {
            Vec::new()
        };
        let all_rows: Vec<[f64; 4]> = rows
            .clone()
            .map(|r| r.try_into().unwrap())
            .collect();
        let mut cross_cache: Vec<(usize, Shape)> = Vec::new();
        let mut contact_cache: Vec<(usize, Shape)> = Vec::new();
        let mut dirty = vec![false; n];
        self.values.resize(n, NONE);
        self.paths.resize(n, Path::Empty);
        self.metrics.resize(n, f64::NAN);
        self.inputs.truncate(n);
        let mut result = Vec::new();
        for (i, r) in rows.enumerate() {
            let row: [f64; 4] = r.try_into().unwrap();
            let [op, x, y, z] = row;
            let (a, b) = (x as usize, y as usize);
            let needs = self.inputs.get(i) != Some(&row)
                || match op as usize {
                    2..=8 => dirty[a] || dirty[b],
                    9 | 11 => dirty[a],
                    12 => {
                        self.specs.get(i).is_some_and(|s| {
                            if s.kind == "locus" {
                                if driver.is_some_and(|j| j == usize::MAX || s.refs.get(1) == Some(&(j as f64))) {
                                    return false;
                                }
                                return any_param_dirty || dirty[..i].iter().any(|&d| d);
                            }
                            s.refs[..s.count].iter().any(|&j| dirty[j as usize])
                                || {
                                    let slots = board::function_slots(&s.kind);
                                    slots.iter().any(|j| {
                                        s.refs
                                            .get(*j)
                                            .and_then(|v| self.expr(*v as usize))
                                            .is_some_and(|e| expr_dirty(e, &dirty))
                                    })
                                }
                        }) || self
                            .node_exprs
                            .get(i)
                            .is_some_and(|list| list.iter().any(|e| expr_dirty(e, &dirty)))
                    }
                    10 => self.expr(a).is_some_and(|e| expr_dirty(e, &dirty)),
                    _ => false,
                };
            if i == self.inputs.len() {
                self.inputs.push(row)
            } else {
                self.inputs[i] = row
            }
            if !needs {
                continue;
            }
            dirty[i] = true;
            self.changed.push(i);
            self.paths[i] = Path::Empty;
            self.metrics[i] = f64::NAN;
            let v = match (op as usize, self.value(a), self.value(b)) {
                (0, _, _) => Bad(5),
                (1, _, _) => point(P(x, y)),
                (2 | 3, Pt(p), Pt(q)) => line(p, q, op == 2.),
                (4, Pt(p), Pt(q)) => circle(p, (p - q).len()),
                (5, Pt(p), Pt(q)) => point((p + q) * 0.5),
                (6 | 7, Line(_, d, _), Pt(p)) => {
                    // v1 uses the opposite direction for a parallel's ideal second point.
                    let u = d * (1. / d.len());
                    if op == 6. {
                        Line(p, u * (-1.), false)
                    } else {
                        let foot = u * u.dot(p);
                        Line(foot + u.normal() * 2., u.normal() * (-1.), false)
                    }
                }
                (8, _, _) => {
                    if let Some(&(_, cached)) = cross_cache.iter().find(|(idx, _)| *idx == i) {
                        cached
                    } else if self.continuity_tracking && had_prev {
                        let cands = self.all_crossings(a, b);
                        if cands.len() < 2 {
                            self.cross(a, b, z.round().max(0.) as usize)
                        } else {
                            let sibs: Vec<(usize, usize, Option<P>)> = all_rows
                                .iter()
                                .enumerate()
                                .filter(|(_, sr)| {
                                    sr[0] == 8.
                                        && ((sr[1] as usize == a && sr[2] as usize == b)
                                            || (sr[1] as usize == b && sr[2] as usize == a))
                                })
                                .map(|(si, sr)| {
                                    let br = sr[3].round().max(0.) as usize;
                                    let prev = prev_values.get(si).and_then(|s| match s {
                                        Pt(p) => Some(*p),
                                        _ => None,
                                    });
                                    (si, br, prev)
                                })
                                .collect();
                            let assigned = Self::assign_continuous_branches(&cands, &sibs);
                            let mut mine = NONE;
                            for (si, sh) in assigned {
                                if si == i {
                                    mine = sh;
                                }
                                cross_cache.push((si, sh));
                            }
                            mine
                        }
                    } else {
                        self.cross(a, b, z.round().max(0.) as usize)
                    }
                }
                (9, _, _) => self.on(a, y, z),
                (10, _, _) => {
                    let geo = self.geo_env();
                    self.expr(a).map_or(NONE, |f| {
                        point(f.xy_full(y, &self.param_values, Some(&geo), self.angle_deg))
                    })
                }
                (11, Pt(p), _) => circle(p, y),
                (12, _, _) => {
                    let is_contact = self.specs.get(i).is_some_and(|s| s.kind == "contactPoint");
                    if is_contact && self.continuity_tracking && had_prev {
                        if let Some(&(_, cached)) = contact_cache.iter().find(|(idx, _)| *idx == i)
                        {
                            self.metrics[i] = f64::NAN;
                            self.paths[i] = Path::Empty;
                            cached
                        } else {
                            let (u_idx, c_idx) = {
                                let s = &self.specs[i];
                                (
                                    s.refs.first().copied().unwrap_or(0.) as usize,
                                    s.refs.get(1).copied().unwrap_or(0.) as usize,
                                )
                            };
                            let cands = self.all_contact_points(u_idx, c_idx);
                            let sibs: Vec<(usize, usize, Option<P>)> = self
                                .specs
                                .iter()
                                .enumerate()
                                .filter(|(si, sp)| {
                                    *si < n
                                        && sp.kind == "contactPoint"
                                        && sp.refs.first().copied().unwrap_or(-1.) as usize == u_idx
                                        && sp.refs.get(1).copied().unwrap_or(-1.) as usize == c_idx
                                })
                                .map(|(si, sp)| {
                                    let z_val = sp.refs.get(2).copied().unwrap_or(0.);
                                    let br = if z_val < 0. { 0 } else { 1 };
                                    let prev = prev_values.get(si).and_then(|s| match s {
                                        Pt(p) => Some(*p),
                                        _ => None,
                                    });
                                    (si, br, prev)
                                })
                                .collect();
                            let assigned = Self::assign_continuous_branches(&cands, &sibs);
                            let mut mine = NONE;
                            for (si, sh) in assigned {
                                if si == i {
                                    mine = sh;
                                }
                                contact_cache.push((si, sh));
                            }
                            self.metrics[i] = f64::NAN;
                            self.paths[i] = Path::Empty;
                            mine
                        }
                    } else {
                        self.extended(i)
                    }
                }
                _ => NONE,
            };
            if let Line(_, d, _) = v {
                self.metrics[i] = if op == 2. { d.len() } else { d.1 / d.0 };
            }
            self.values[i] = v;
            result.push(i as f64);
            result.extend(v.row())
        }
        result
    }
}

#[cfg(test)]
mod tests;
impl World {
    pub fn clear_trace(&mut self) {
        self.trace = None
    }
    pub fn trace(&mut self, i: usize, scale: f64) -> Vec<f64> {
        let Pt(q) = self.value(i) else {
            self.trace = None;
            return vec![];
        };
        if let Some((last, p)) = self.trace {
            let dist = (q - p).len() * scale;
            if last == i && dist < 0.35 {
                return vec![];
            }
            self.trace = Some((i, q));
            if last == i && dist < 180. {
                return vec![p.0, p.1, q.0, q.1];
            }
        } else {
            self.trace = Some((i, q))
        }
        vec![]
    }
    pub fn equation(&self, i: usize) -> Vec<f64> {
        if let Line(p, d, _) = self.value(i) {
            let n = d.normal() * (1. / d.len());
            vec![-p.dot(n), n.0, n.1]
        } else {
            vec![f64::NAN; 3]
        }
    }
}
pub mod board;
mod teaching;
pub use teaching::extrema;
