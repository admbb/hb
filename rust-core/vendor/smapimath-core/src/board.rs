//! Topologically ordered sfgraph document model, full 51-tool engine, and transactional history.
//! IDs survive history changes, reorders, and cascade deletions independently of slot indices.
use super::*;
use std::sync::Arc;
use std::collections::{BTreeMap, HashSet};

pub const OPS: [&str; 22] = [
    "",
    "point",
    "segment",
    "line",
    "circle",
    "midpoint",
    "parallel",
    "perpendicular",
    "intersection",
    "glider",
    "curvePoint",
    "circleRadius",
    "cross",
    "meet",
    "ray",
    "normalBisector",
    "root",
    "extreme",
    "tangent",
    "area",
    "locus",
    "deriv",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub kind: String,
    pub nums: Vec<f64>,
    pub exprs: Vec<String>,
    pub stroke: Vec<[f64; 2]>,
}

impl Node {
    pub fn basic(op: usize, a: f64, b: f64, c: f64) -> Self {
        let kind = OPS.get(op).copied().unwrap_or("").to_owned();
        let nums = match op {
            8 | 9 | 12 | 19 => vec![a, b, c],
            13 => vec![a, b, c, -1.],
            21 => vec![a],
            _ => vec![a, b],
        };
        Self {
            kind,
            nums,
            exprs: Vec::new(),
            stroke: Vec::new(),
        }
    }

    pub fn new(kind: impl Into<String>, nums: Vec<f64>) -> Self {
        Self {
            kind: kind.into(),
            nums,
            exprs: Vec::new(),
            stroke: Vec::new(),
        }
    }

    pub fn with_exprs(kind: impl Into<String>, nums: Vec<f64>, exprs: Vec<String>) -> Self {
        Self {
            kind: kind.into(),
            nums,
            exprs,
            stroke: Vec::new(),
        }
    }

    pub fn pen(stroke: Vec<[f64; 2]>) -> Self {
        Self {
            kind: "pen".into(),
            nums: Vec::new(),
            exprs: Vec::new(),
            stroke,
        }
    }

    pub fn note(x: f64, y: f64, text: impl Into<String>) -> Self {
        Self {
            kind: "noteText".into(),
            nums: vec![x, y],
            exprs: vec![text.into()],
            stroke: Vec::new(),
        }
    }

    pub fn op_code(&self) -> usize {
        OPS.iter()
            .skip(1)
            .position(|k| *k == self.kind)
            .map_or(0, |i| i + 1)
    }

    pub fn world_row(&self) -> [f64; 4] {
        if self.kind.is_empty() {
            return [
                0.,
                self.nums.first().copied().unwrap_or(0.),
                0.,
                0.,
            ];
        }
        let op = self.op_code();
        if (1..=11).contains(&op) {
            [
                op as f64,
                self.nums.first().copied().unwrap_or(0.),
                self.nums.get(1).copied().unwrap_or(0.),
                self.nums.get(2).copied().unwrap_or(0.),
            ]
        } else {
            [12., 0., 0., 0.]
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub color: String,
    pub width: u8,
    pub hidden: bool,
    pub hide_label: bool,
    pub dash: u8,
    pub fill_opacity: Option<f64>,
    pub len: usize,
}

impl Style {
    pub fn simple(color: impl Into<String>, width: u8) -> Self {
        Self {
            color: color.into(),
            width,
            hidden: false,
            hide_label: false,
            dash: 0,
            fill_opacity: None,
            len: 5,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub mode: String,
    pub curves: Vec<String>,
    pub nodes: Vec<Node>,
    pub ids: Vec<String>,
    pub functions: Vec<String>,
    pub names: Option<(Vec<String>, Vec<String>)>,
    pub version_two: bool,
    pub sm_parallel: bool,
    pub auto_mark: bool,
    pub compass_mode: u8,
    pub mark_overrides: BTreeMap<String,bool>,
    pub compass_overrides: BTreeMap<String,u8>,
    pub grid: Option<bool>,
    pub snap_grid: Option<bool>,
    pub hide_axes: bool,
    pub angle_deg: Option<bool>,
    pub params: BTreeMap<String, f64>,
    pub ranges: BTreeMap<String, [f64; 3]>,
    pub sliders: Vec<String>,
    pub styles: BTreeMap<String, Style>,
    pub label_modes: BTreeMap<String, u8>,
    pub label_offsets: BTreeMap<String, [f64; 2]>,
    pub eq_forms: BTreeMap<String, u8>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            mode: "graphing".into(),
            curves: Vec::new(),
            nodes: Vec::new(),
            ids: Vec::new(),
            functions: Vec::new(),
            names: None,
            version_two: false,
            sm_parallel: true,
            auto_mark: true,
            compass_mode: 0,
            mark_overrides: BTreeMap::new(),
            compass_overrides: BTreeMap::new(),
            grid: None,
            snap_grid: None,
            hide_axes: false,
            angle_deg: None,
            params: BTreeMap::new(),
            ranges: BTreeMap::new(),
            sliders: Vec::new(),
            styles: BTreeMap::new(),
            label_modes: BTreeMap::new(),
            label_offsets: BTreeMap::new(),
            eq_forms: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Node(usize),
    Curve(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    Midpoint(usize, usize),
    Foot(Option<usize>, usize),
    Contact(Option<usize>, usize, i8),
    Crossing(usize, usize, usize),
    World(f64, f64),
    Exact(f64, f64),
    Node(usize),
    Curve(usize),
    XAxis,
    YAxis,
}

type Result<T> = std::result::Result<T, &'static str>;

fn is_valid_index(n: f64, len: usize) -> bool {
    n.is_finite() && n >= 0. && n.fract() == 0. && n < len as f64
}

fn valid_num(n: f64) -> bool {
    n.is_finite() && n.abs() <= 1e7
}

pub fn is_poly_kind(k: &str) -> bool {
    if k == "polygon" {
        return true;
    }
    k.strip_prefix("poly")
        .and_then(|s| s.parse::<usize>().ok())
        .is_some_and(|n| (3..=32).contains(&n) && k == format!("poly{n}"))
}

pub fn is_chain_kind(k: &str) -> bool {
    k.strip_prefix("chain")
        .and_then(|s| s.parse::<usize>().ok())
        .is_some_and(|n| (2..=32).contains(&n) && k == format!("chain{n}"))
}

pub fn is_fit_kind(k: &str) -> bool {
    k.strip_prefix("fit")
        .and_then(|s| s.parse::<usize>().ok())
        .is_some_and(|n| (2..=32).contains(&n) && k == format!("fit{n}"))
}

pub fn is_circle_kind(k: &str) -> bool {
    matches!(
        k,
        "circle" | "exprCircle" | "circumcircle" | "circleRadius" | "incircle" | "compass"
    )
}

pub fn is_arc_kind(k: &str) -> bool {
    matches!(
        k,
        "arc" | "sector" | "semicircle" | "circumcirclearc" | "circumcirclesector"
    )
}

pub fn is_conic_kind(k: &str) -> bool {
    matches!(k, "ellipse" | "hyperbola" | "parabola" | "conic")
}

pub fn is_finite_line_kind(k: &str) -> bool {
    matches!(k, "segment" | "arrow")
}

pub fn is_point_kind(k: &str) -> bool {
    matches!(
        k,
        "point"
            | "glider"
            | "curvePoint"
            | "midpoint" | "foldPoint" | "footPoint"
            | "intersection"
            | "exprPoint"
            | "conicFocus"
            | "conicVertex"
            | "translated"
            | "inverse"
            | "centerPoint"
            | "contactPoint"
            | "cross"
            | "meet"
            | "axisCross"
            | "curveAxis"
            | "root"
            | "extreme"
            | "shift"
            | "rotate"
            | "scale"
            | "reflect"
    )
}

pub fn is_line_kind(k: &str) -> bool {
    is_fit_kind(k)
        || matches!(
            k,
            "ray"
                | "arrow"
                | "normalBisector" | "lineBisector" | "commonTangent"
                | "contactLine"
                | "polarLine"
                | "bisector"
                | "line"
                | "exprLine"
                | "segment"
                | "parallel"
                | "perpendicular"
                | "tangent"
                | "dynTangent"
                | "conicAsymptote"
                | "conicDirectrix"
        )
}

pub fn edge_count(node: &Node) -> usize {
    if is_poly_kind(&node.kind) {
        node.nums.len()
    } else if is_chain_kind(&node.kind) {
        node.nums.len().saturating_sub(1)
    } else {
        0
    }
}

pub fn is_dynamic_expr_kind(k: &str) -> bool {
    matches!(
        k,
        "exprPoint"
            | "exprLine"
            | "exprCircle"
            | "exprScalar"
            | "dynTangent"
            | "dynArea"
            | "areaBetween"
    )
}

pub fn accepts(kind: char, node_kind: &str) -> bool {
    match kind {
        'p' => is_point_kind(node_kind),
        'v' => node_kind == "arrow",
        'c' => is_circle_kind(node_kind) || is_conic_kind(node_kind),
        'g' => is_poly_kind(node_kind),
        'm' => is_poly_kind(node_kind) || is_circle_kind(node_kind),
        'l' => {
            is_fit_kind(node_kind)
                || matches!(
                    node_kind,
                    "ray"
                        | "arrow"
                        | "normalBisector" | "lineBisector" | "commonTangent"
                        | "contactLine"
                        | "polarLine"
                        | "bisector"
                        | "line"
                        | "exprLine"
                        | "segment"
                        | "parallel"
                        | "perpendicular"
                        | "dynTangent"
                        | "conicAsymptote"
                        | "conicDirectrix"
                )
        }
        's' => accepts('l', node_kind) || is_circle_kind(node_kind) || is_arc_kind(node_kind) || is_conic_kind(node_kind),
        _ => false,
    }
}

pub fn node_pattern(k: &str) -> Option<String> {
    if k == "polygon" {
        return Some("ppp".into());
    }
    if is_poly_kind(k) {
        let n = k[4..].parse::<usize>().ok()?;
        return Some("p".repeat(n));
    }
    if is_chain_kind(k) {
        let n = k[5..].parse::<usize>().ok()?;
        return Some("p".repeat(n));
    }
    if is_fit_kind(k) {
        let n = k[3..].parse::<usize>().ok()?;
        return Some("p".repeat(n));
    }
    let s = match k {
        "segment" | "line" | "circle" | "midpoint" | "distance" | "ray" | "arrow"
        | "normalBisector" | "semicircle" | "locus" => "pp",
        "parallel" | "perpendicular" => "lp",
        "foldPoint" => "pln",
        "footPoint" => "pl",
        "commonTangent" => "ccnn",
        "lineAngle" | "lineBisector" => "ll",
        "intersection" => "ssn",
        "circumcircle" | "angle" | "bisector" | "arc" | "sector" | "circumcirclearc"
        | "circumcirclesector" | "compass" | "incircle" | "ellipse" | "hyperbola" => "ppp",
        "parabola" => "pl",
        "conic" => "ppppp",
        "slopeMark" => "l",
        "measureArea" => "m",
        "polarLine" | "inverse" | "contactLine" => "pc",
        "centerPoint" | "conicEccentricity" => "c",
        "translated" => "pv",
        "contactPoint" => "pcn",
        "conicFocus" | "conicVertex" | "conicAsymptote" | "conicDirectrix" => "cn",
        "circleRadius" => "pn",
        "cross" => "ffn",
        "meet" => "ofnn",
        "axisCross" => "snn",
        "curveAxis" => "fnn",
        "root" | "extreme" | "tangent" => "fn",
        "deriv" => "f",
        "area" => "fnn",
        "shift" => "pnn",
        "rotate" | "scale" => "ppn",
        "reflect" => "pl",
        "glider" => "onn",
        "curvePoint" => "fn",
        _ => return None,
    };
    Some(s.into())
}

pub fn parent_count(k: &str) -> usize {
    if k == "glider" || k == "meet" {
        return 1;
    }
    let Some(pat) = node_pattern(k) else {
        return 0;
    };
    pat.bytes()
        .take_while(|b| matches!(b, b'p' | b'l' | b'c' | b'v' | b's' | b'm'))
        .count()
}

pub fn function_slots(k: &str) -> &'static [usize] {
    match k {
        "curvePoint" | "cross" => match k {
            "cross" => &[0, 1],
            _ => &[0],
        },
        "meet" => &[1],
        "curveAxis" | "root" | "extreme" | "deriv" | "area" | "tangent" | "dynTangent"
        | "dynArea" => &[0],
        "areaBetween" => &[0, 1],
        _ => &[],
    }
}

pub fn tool_pattern(tool: &str) -> Option<&'static str> {
    Some(match tool {
        "segment" | "line" | "circle" | "midpoint" | "ray" | "arrow" | "normalBisector"
        | "semicircle" | "distance" | "fixedAngle" | "regular" | "mirrorPoint" | "rotateTool"
        | "scaleTool" | "locus" => "pp",
        "diameter" => "pp",
        "pointDistance" => "pl",
        "lineAngle" | "lineBisector" => "ll",
        "centerJoin" => "pc",
        "centerPair" | "tangents" => "cc",
        "fold" => "gl",
        "intersection" => "ss",
        "parallel" | "perpendicular" => "lp",
        "polygon" | "circumcircle" | "angle" | "bisector" | "arc" | "sector"
        | "circumcirclearc" | "circumcirclesector" | "compass" | "incircle" | "ellipse"
        | "hyperbola" => "ppp",
        "parabola" | "reflect" => "pl",
        "conic" => "ppppp",
        "vectorFrom" => "vp",
        "circleRadius" | "fixedSegment" => "p",
        "slopeMark" => "l",
        "measureArea" => "m",
        "polarLine" | "inverse" | "contact" => "pc",
        "centerPoint" => "c",
        _ => return None,
    })
}

pub fn is_numeric_tool(tool: &str) -> bool {
    matches!(
        tool,
        "circleRadius" | "fixedSegment" | "fixedAngle" | "regular" | "rotateTool" | "scaleTool"
    )
}

pub fn is_multi_tool(tool: &str) -> bool {
    matches!(tool, "many" | "chain" | "fit")
}

fn validate_object_key(key: &str, nodes_len: usize, curves_len: usize) -> bool {
    if let Some(rest) = key.strip_prefix('f') {
        rest.parse::<usize>()
            .is_ok_and(|i| i < curves_len && key == format!("f{i}"))
    } else if let Some(rest) = key.strip_prefix('n') {
        rest.parse::<usize>()
            .is_ok_and(|i| i < nodes_len && key == format!("n{i}"))
    } else {
        false
    }
}

fn valid_hex_color(color: &str) -> bool {
    color.len() == 7
        && color.starts_with('#')
        && color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}

fn mapped_world_kind(k: &str) -> &str {
    if is_poly_kind(k) {
        "poly"
    } else if is_chain_kind(k) {
        "chain"
    } else if is_fit_kind(k) {
        "fit"
    } else {
        k
    }
}

fn is_two_conic_like(ka: &str, kb: &str) -> bool {
    (is_conic_kind(ka) && (is_conic_kind(kb) || is_circle_kind(kb)))
        || (is_conic_kind(kb) && is_circle_kind(ka))
}

impl Document {
    pub fn range(&self, name: &str) -> [f64; 3] {
        self.ranges.get(name).copied().unwrap_or([-10., 10., 0.1])
    }

    pub fn is_hidden_node(&self, i: usize) -> bool {
        self.styles.get(&format!("n{i}")).is_some_and(|s| s.hidden)
    }

    pub fn is_hidden_curve(&self, i: usize) -> bool {
        self.styles.get(&format!("f{i}")).is_some_and(|s| s.hidden)
    }

    fn inputs(&self) -> Vec<f64> {
        let mut rows = vec![1., 1., 0.];
        for (i, k) in ["a", "b", "c"].iter().enumerate() {
            if let Some(v) = self.params.get(*k) {
                rows[i] = *v
            }
        }
        rows
    }

    fn ensure_names(&mut self) {
        let (nodes, curves) = self.names.get_or_insert_with(|| (Vec::new(), Vec::new()));
        let mut used: HashSet<String> = nodes.iter().chain(curves.iter()).cloned().collect();
        while nodes.len() < self.nodes.len() {
            let i = nodes.len();
            let label = naming::next_label(naming::role_for_node(&self.nodes[i].kind), &used);
            used.insert(label.clone());
            nodes.push(label);
        }
        nodes.truncate(self.nodes.len());
        while curves.len() < self.curves.len() {
            let label = naming::next_label(naming::ObjectRole::Curve, &used);
            used.insert(label.clone());
            curves.push(label);
        }
        curves.truncate(self.curves.len());
    }

    fn extend_names(&mut self) {
        if self.names.is_some() {
            self.ensure_names();
        }
    }

    pub fn build(&self) -> Result<World> {
        if !matches!(self.mode.as_str(), "graphing" | "geometry") {
            return Err("mode");
        }
        let mut w = World::default();
        let n = self.curves.len();
        if n > MAX_CURVES
            || self.nodes.len() > MAX_NODES
            || self.ids.len() != self.nodes.len()
            || self.functions.len() != n
        {
            return Err("capacity");
        }
        if let Some((nodes, curves)) = &self.names {
            let mut seen = HashSet::new();
            if nodes.len() != self.nodes.len()
                || curves.len() != n
                || nodes
                    .iter()
                    .chain(curves)
                    .any(|name| !naming::is_valid_label(name) || !seen.insert(name))
            {
                return Err("names");
            }
            w.set_node_meta(
                &nodes.join(","),
                &self
                    .nodes
                    .iter()
                    .map(|r| r.kind.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
            );
        } else {
            w.set_node_meta(
                &vec![""; self.nodes.len()].join(","),
                &self
                    .nodes
                    .iter()
                    .map(|r| r.kind.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
        let mut unique = HashSet::new();
        for ids in [&self.ids, &self.functions] {
            if ids
                .iter()
                .any(|id| id.is_empty() || id.len() > 128 || !unique.insert(id))
            {
                return Err("id");
            }
        }
        w.set_angle_unit(self.angle_deg == Some(true));
        if self.params.len() > MAX_PARAMS
            || self.ranges.len() > MAX_PARAMS
            || self.sliders.len() > MAX_PARAMS
        {
            return Err("capacity");
        }
        for s in &self.sliders {
            if !naming::is_valid_label(s) {
                return Err("slider");
            }
        }
        let mut implicit_count = 0usize;
        let mut curve_kinds = Vec::with_capacity(n);
        for (i, s) in self.curves.iter().enumerate() {
            if s.len() > 512 || w.compile(i, s) < 0 {
                return Err("formula");
            }
            let meta = w.metadata(i);
            let ck = meta.first().copied().unwrap_or(-1.) as i32;
            if ck == 3 {
                implicit_count += 1;
            }
            curve_kinds.push(ck);
        }
        if implicit_count > 16 {
            return Err("implicit_limit");
        }
        for name in self.params.keys().chain(self.ranges.keys()) {
            let [lo, hi, step] = self.range(name);
            let value = self.params.get(name).copied().unwrap_or(1.);
            if ![lo, hi, step, value].iter().all(|x| valid_num(*x))
                || lo >= hi
                || step <= 0.
                || step > hi - lo
                || !(lo..=hi).contains(&value)
                || !naming::is_valid_label(name)
                || w.set_param(name, value) < 0
            {
                return Err("range");
            }
        }
        for (key, style) in &self.styles {
            if !validate_object_key(key, self.nodes.len(), n)
                || !valid_hex_color(&style.color)
                || !matches!(style.width, 1 | 2 | 4 | 6)
                || style.dash > 3
                || !matches!(style.len, 2 | 4 | 5 | 6)
                || style
                    .fill_opacity
                    .is_some_and(|op| !op.is_finite() || !(0.0..=1.0).contains(&op))
            {
                return Err("style");
            }
        }
        for (key, &mode) in &self.label_modes {
            if !validate_object_key(key, self.nodes.len(), n) || mode > 3 {
                return Err("label_mode");
            }
        }
        for (key, off) in &self.label_offsets {
            if !validate_object_key(key, self.nodes.len(), n)
                || !off.iter().all(|v| v.is_finite() && v.abs() <= 2000.)
            {
                return Err("label_offset");
            }
        }
        for (key, &form) in &self.eq_forms {
            if !key.starts_with('n')
                || !validate_object_key(key, self.nodes.len(), n)
                || form > 1
            {
                return Err("eq_form");
            }
        }

        let mut data = self.inputs();
        for (i, node) in self.nodes.iter().enumerate() {
            let k = node.kind.as_str();
            if node.nums.iter().any(|x| !x.is_finite() || x.abs() > 1e9) {
                return Err("number");
            }
            // Curve calls inherit the geometric reads of their callees.
            for &slot in function_slots(k) {
                let ci = *node.nums.get(slot).ok_or("dependency")?;
                if !is_valid_index(ci, n)
                    || w.curve_node_deps(ci as usize).iter().any(|&p| p as usize >= i)
                {
                    return Err("dependency");
                }
            }
            let kind_of = |j: usize| self.nodes[j].kind.as_str();
            match k {
                "point" => {
                    if node.nums.len() != 2 || !node.nums.iter().all(|v| valid_num(*v)) {
                        return Err("dependency");
                    }
                }
                "noteText" => {
                    if node.nums.len() != 2
                        || !node.nums.iter().all(|v| valid_num(*v))
                        || node.exprs.len() != 1
                        || node.exprs[0].is_empty()
                        || node.exprs[0].chars().count() > 80
                        || node.exprs[0].chars().any(|c| matches!(c, '<' | '>' | '&'))
                    {
                        return Err("noteText");
                    }
                    if !w.define(i, "noteText", &node.nums, 0) {
                        return Err("dependency");
                    }
                }
                "pen" => {
                    if node.stroke.len() < 2
                        || node.stroke.len() > 600
                        || node.stroke.iter().any(|p| !p.iter().all(|v| valid_num(*v)))
                    {
                        return Err("pen");
                    }
                    if !w.define(i, "pen", &[], 0) {
                        return Err("dependency");
                    }
                }
                "exprPoint" | "exprLine" | "exprCircle" | "exprScalar" | "dynTangent"
                | "dynArea" | "areaBetween" => {
                    let (want_exprs, want_refs) = match k {
                        "exprPoint" => (2, 0),
                        "exprLine" | "exprCircle" => (3, 0),
                        "exprScalar" => (1, 0),
                        "dynTangent" => (1, 1),
                        "dynArea" => (2, 1),
                        "areaBetween" => (2, 2),
                        _ => unreachable!(),
                    };
                    if node.exprs.len() != want_exprs
                        || node.nums.len() != want_refs
                        || node
                            .exprs
                            .iter()
                            .any(|e| e.trim().is_empty() || e.len() > 256 || e.contains('\n'))
                        || node.nums.iter().any(|&v| !is_valid_index(v, n))
                    {
                        return Err("dependency");
                    }
                    if !w.define_expr(i, k, &node.exprs.join("\n"), &node.nums, 0) {
                        return Err("expr");
                    }
                }
                "glider" => {
                    if node.nums.len() != 3 || !valid_num(node.nums[2]) {
                        return Err("dependency");
                    }
                    let [parent, edge, t] = [node.nums[0], node.nums[1], node.nums[2]];
                    if !is_valid_index(parent, i) {
                        return Err("dependency");
                    }
                    let pi = parent as usize;
                    let base = kind_of(pi);
                    let ec = edge_count(&self.nodes[pi]);
                    if ec > 0 {
                        if !is_valid_index(edge, ec) || !(0.0..=1.0).contains(&t) {
                            return Err("dependency");
                        }
                    } else {
                        if edge != -1.
                            || !(accepts('s', base) || is_arc_kind(base) || is_conic_kind(base))
                        {
                            return Err("dependency");
                        }
                        if (is_finite_line_kind(base) && !(0.0..=1.0).contains(&t))
                            || (base == "ray" && t < 0.)
                        {
                            return Err("dependency");
                        }
                    }
                }
                "curvePoint" => {
                    if node.nums.len() != 2
                        || !is_valid_index(node.nums[0], n)
                        || !valid_num(node.nums[1])
                    {
                        return Err("dependency");
                    }
                    let ck = curve_kinds[node.nums[0] as usize];
                    if ck == 3 || ck == 4 {
                        return Err("dependency");
                    }
                }
                _ => {
                    let pat = node_pattern(k).ok_or("unknown")?;
                    if node.nums.len() != pat.len() {
                        return Err("dependency");
                    }
                    let pbytes = pat.as_bytes();
                    for (slot, &ch) in pbytes.iter().enumerate() {
                        let v = node.nums[slot];
                        match ch {
                            b'n' => {
                                if !valid_num(v) {
                                    return Err("dependency");
                                }
                            }
                            b'f' => {
                                if !is_valid_index(v, n) {
                                    return Err("dependency");
                                }
                                let ck = curve_kinds[v as usize];
                                if ck != 0
                                    && !(k == "cross" && slot == 1 && ck == 3)
                                    && !(k == "curveAxis" && ck != 4)
                                {
                                    return Err("dependency");
                                }
                            }
                            b'o' => {
                                if !is_valid_index(v, i) {
                                    return Err("dependency");
                                }
                                let pi = v as usize;
                                let ec = edge_count(&self.nodes[pi]);
                                let eidx = node.nums.get(3).copied().unwrap_or(-1.);
                                if ec > 0 {
                                    if !is_valid_index(eidx, ec) {
                                        return Err("dependency");
                                    }
                                } else if eidx != -1. || !accepts('s', kind_of(pi)) {
                                    return Err("dependency");
                                }
                            }
                            ch => {
                                if !is_valid_index(v, i) || !accepts(ch as char, kind_of(v as usize))
                                {
                                    return Err("dependency");
                                }
                            }
                        }
                    }
                    if k == "foldPoint" && !(0.0..=180.).contains(&node.nums[2]) {
                        return Err("angle");
                    }
                    if k == "intersection" && !matches!(node.nums[2] as i32, 0..=3) {
                        return Err("dependency");
                    }
                    if k == "axisCross"
                        && (!matches!(node.nums[1], 0. | 1.) || !matches!(node.nums[2], 0. | 1.))
                    {
                        return Err("dependency");
                    }
                    if k == "curveAxis" && !matches!(node.nums[1], 0. | 1.) {
                        return Err("dependency");
                    }
                    if k == "locus" {
                        let driver = node.nums[1] as usize;
                        if driver >= node.nums[0] as usize
                            || !matches!(kind_of(driver), "glider" | "curvePoint")
                        {
                            return Err("dependency");
                        }
                    }
                    let op = node.op_code();
                    if !(1..=11).contains(&op) {
                        let pc = parent_count(k);
                        let mapped = mapped_world_kind(k);
                        if !w.define(i, mapped, &node.nums, pc) {
                            return Err("dependency");
                        }
                    }
                }
            }
            data.extend_from_slice(&node.world_row());
        }
        w.batch(&data);
        Ok(w)
    }
}

#[derive(Default)]
pub struct Board {
    doc: Arc<Document>,
    external_history: bool,
    world: World,
    undo: Vec<Arc<Document>>,
    redo: Vec<Arc<Document>>,
    next: u64,
    grid_scale: (f64, f64),
    scale_vertices: Vec<usize>,
    scaling: bool,
    drag: Option<(usize, Vec<f64>, Option<[f64; 2]>)>,
    sliding: Option<(String, Vec<f64>, f64)>,
}

impl Board {
    pub fn document(&self) -> &Document {
        &self.doc
    }
    pub fn world(&self) -> &World {
        &self.world
    }
    pub fn set_continuity_tracking(&mut self, on: bool) {
        self.world.set_continuity_tracking(on);
    }
    pub fn value(&self, i: usize) -> [f64; 5] {
        self.world.value(i).row()
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn dragged_node(&self) -> Option<usize> {
        self.drag.as_ref().map(|drag| drag.0)
    }

    pub fn is_busy(&self) -> bool {
        self.drag.is_some() || self.sliding.is_some()
    }

    fn id(&mut self) -> String {
        loop {
            self.next += 1;
            let id = format!("sm-{}", self.next);
            if !self.doc.ids.contains(&id) && !self.doc.functions.contains(&id) {
                return id;
            }
        }
    }

    fn next_id_for(d: &Document, counter: &mut u64) -> String {
        loop {
            *counter += 1;
            let id = format!("sm-{}", *counter);
            if !d.ids.contains(&id) && !d.functions.contains(&id) {
                return id;
            }
        }
    }

    fn push_node(&mut self, d: &mut Document, node: Node) -> usize {
        d.nodes.push(node);
        let id = Self::next_id_for(d, &mut self.next);
        d.ids.push(id);
        d.nodes.len() - 1
    }

    fn push_undo(&mut self, prev: Arc<Document>) {
        if self.external_history { return; }
        if self.undo.len() >= 64 {
            self.undo.remove(0);
        }
        self.undo.push(prev);
        self.redo.clear();
    }

    pub fn with_external_history() -> Self {
        Self { external_history: true, ..Self::default() }
    }

    pub fn snapshot(&self) -> Arc<Document> {
        self.doc.clone()
    }

    pub fn replace(&mut self, d: Document) -> Result<()> {
        self.replace_snapshot(Arc::new(d))
    }

    pub fn replace_snapshot(&mut self, d: Arc<Document>) -> Result<()> {
        if self.is_busy() {
            return Err("drag");
        }
        let w = d.build()?;
        if d != self.doc {
            let prev = std::mem::replace(&mut self.doc, d);
            self.push_undo(prev);
            self.world = w;
        }
        Ok(())
    }

    pub fn history(&mut self, redo: bool) -> Result<()> {
        if self.is_busy() {
            return Err("drag");
        }
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let d = from.pop().ok_or("empty")?;
        self.world = d.build()?;
        to.push(std::mem::replace(&mut self.doc, d));
        Ok(())
    }

    pub fn clear(&mut self) -> Result<()> {
        let d = Document {
            mode: self.doc.mode.clone(),
            grid: self.doc.grid,
            snap_grid: self.doc.snap_grid,
            hide_axes: self.doc.hide_axes,
            angle_deg: self.doc.angle_deg,
            ..Default::default()
        };
        self.replace(d)
    }

    pub fn curve(&mut self, slot: Option<usize>, s: &str) -> Result<()> {
        let mut d = self.document().clone();
        if let Some(i) = slot {
            *d.curves.get_mut(i).ok_or("index")? = s.into();
        } else {
            d.curves.push(s.into());
            d.functions.push(self.id());
        }
        d.extend_names();
        self.replace(d)
    }

    /// Solve once to obtain seeds. Re-evaluate the definitions on every formula edit.
    pub fn analyze(&mut self, slot: usize, op: usize, a: f64, b: f64) -> Result<()> {
        if slot >= self.doc.curves.len() || ![a, b].iter().all(|v| valid_num(*v)) {
            return Err("range");
        }
        let seeds = match op {
            16 | 17 if a < b => self.world.roots(slot, a, b, op == 17),
            18 if self.world.derivative(slot, a).is_finite() => vec![a],
            21 => vec![0.],
            19 if a != b && self.world.integrate(slot, a, b).is_finite() => vec![a],
            _ => return Err("domain"),
        };
        if seeds.is_empty() || seeds.len() > 256 {
            return Err("solutions");
        }
        let mut d = self.document().clone();
        for seed in seeds {
            let node = Node::basic(op, slot as f64, seed, if op == 19 { b } else { 0. });
            if !d.nodes.contains(&node) {
                self.push_node(&mut d, node);
            }
        }
        if d.nodes.len() == self.doc.nodes.len() {
            return Err("duplicate");
        }
        d.extend_names();
        self.replace(d)
    }

    pub fn point_at(&self, x: f64, y: f64, r: f64) -> Option<usize> {
        self.world
            .values
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                if self.doc.is_hidden_node(i) {
                    return None;
                }
                if !is_point_kind(&self.doc.nodes[i].kind) {
                    return None;
                }
                if let Pt(p) = s {
                    let d = (*p - P(x, y)).len();
                    (d <= r).then_some((i, d))
                } else {
                    None
                }
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|v| v.0)
    }

    /// Return the prospective node and its screen-independent anchor.
    pub fn snap(&self, x: f64, y: f64, r: f64) -> ([f64; 4], [f64; 2]) {
        let (node, anchor) = self.snap_node(x, y, r);
        (node.world_row(), anchor)
    }

    pub fn snap_node(&self, x: f64, y: f64, r: f64) -> (Node, [f64; 2]) {
        let w = &self.world;
        if let Some(i) = self.point_at(x, y, r) {
            let v = self.value(i);
            return (Node::new("", vec![i as f64]), [v[1], v[2]]);
        }
        let grid = |a: f64| {
            let (step, tolerance) = self.grid_scale;
            if self.doc.snap_grid == Some(true) && step > 0. {
                let b = (a / step).round() * step;
                if (a - b).abs() <= tolerance {
                    return b;
                }
            }
            a
        };
        let (u, v) = (grid(x), grid(y));
        let mut best = (Node::basic(1, u, v, 0.), [u, v]);
        // (dist, is_curve, index, edge, t, qx, qy)
        let mut paths = Vec::new();
        for (i, nd) in self.doc.nodes.iter().enumerate() {
            if self.doc.is_hidden_node(i) || self.value(i)[0] != 0. {
                continue;
            }
            let ec = edge_count(nd);
            if ec == 0
                && !accepts('s', &nd.kind)
                && !is_arc_kind(&nd.kind)
                && !is_conic_kind(&nd.kind)
            {
                continue;
            }
            if ec > 0 {
                for e in 0..ec {
                    let p = w.project(i, false, x, y, r);
                    let _ = p;
                    let q = w.projection(i, e as f64, x, y);
                    if q.len() == 4 && q[3] <= r {
                        paths.push((q[3], false, i, e as f64, q[0], q[1], q[2]));
                    }
                }
            } else {
                let q = w.projection(i, -1., x, y);
                if q.len() == 4 && q[3] <= r {
                    paths.push((q[3], false, i, -1., q[0], q[1], q[2]));
                }
            }
        }
        for i in 0..self.doc.curves.len() {
            if self.doc.is_hidden_curve(i) {
                continue;
            }
            let ck = w.metadata(i).first().copied().unwrap_or(0.) as i32;
            if ck == 3 || ck == 4 {
                continue;
            }
            let q = w.project(i, true, x, y, r);
            if q.len() == 4 && q[3] <= r {
                paths.push((q[3], true, i, -1., q[0], q[1], q[2]));
            }
        }
        paths.sort_by(|a, b| a.0.total_cmp(&b.0));
        paths.truncate(8);
        if let Some(&(_, curve, i, edge, t, qx, qy)) = paths.first() {
            best = (
                if curve {
                    Node::basic(10, i as f64, t, 0.)
                } else {
                    Node::basic(9, i as f64, edge, t)
                },
                [qx, qy],
            );
        }
        let mut distance = r;
        let mut take = |node: Node, qx: f64, qy: f64| {
            let d = (qx - x).hypot(qy - y);
            if d.is_finite() && d <= distance {
                distance = d;
                best = (node, [qx, qy]);
            }
        };
        for (a, &(_, f, i, ei, t, _, _)) in paths.iter().enumerate() {
            for &(_, g, j, ej, s, _, _) in &paths[..a] {
                if !f && !g && ei < 0. && ej < 0. {
                    let ki = &self.doc.nodes[i].kind;
                    let kj = &self.doc.nodes[j].kind;
                    let branches = if is_two_conic_like(ki, kj) { 4 } else { 2 };
                    for branch in 0..branches {
                        let q = w.crossing_index(i, j, branch);
                        if q[0] == 0. {
                            take(
                                Node::basic(8, i as f64, j as f64, branch as f64),
                                q[1],
                                q[2],
                            );
                        }
                    }
                } else if f || g {
                    let (m, n, seed, edge) = if f { (i, j, t, ej) } else { (j, i, s, ei) };
                    let q = w.solve(if f && g { "cross" } else { "meet" }, m, n, seed, edge);
                    if q.len() == 2 && q[0].is_finite() && q[1].is_finite() {
                        let node = if f && g {
                            Node::new("cross", vec![m as f64, n as f64, q[0]])
                        } else {
                            Node::new("meet", vec![n as f64, m as f64, q[0], edge])
                        };
                        take(node, q[0], q[1]);
                    }
                }
            }
        }
        best
    }

    pub fn hit_test(&self, filter: &str, x: f64, y: f64, r: f64, view: [f64; 4]) -> Option<Pick> {
        let wants = |f: &str| f.is_empty() || f == "any" || f == "all";
        if filter == "p" || wants(filter) {
            if let Some(i) = self.point_at(x, y, r) {
                return Some(Pick::Node(i));
            }
            if filter == "p" {
                return None;
            }
        }
        let mut best: Option<(f64, Pick)> = None;
        let mut offer = |d: f64, pick: Pick| {
            if d.is_finite() && d <= r && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, pick));
            }
        };
        let want_node = |k: &str| -> bool {
            if filter.is_empty() || filter == "any" || filter == "all" {
                true
            } else if filter.len() == 1 {
                accepts(filter.as_bytes()[0] as char, k)
            } else {
                k == filter
            }
        };
        for (i, nd) in self.doc.nodes.iter().enumerate() {
            if self.doc.is_hidden_node(i) || matches!(nd.kind.as_str(), "exprScalar" | "conicEccentricity") {
                continue;
            }
            if !want_node(&nd.kind) {
                continue;
            }
            let row = self.value(i);
            if row[0] != 0. {
                continue;
            }
            match nd.kind.as_str() {
                "noteText" => {
                    let dx = (x - row[1]).abs();
                    let dy = (y - row[2]).abs();
                    if dx <= r * 4. && dy <= r * 1.6 {
                        offer(dx.hypot(dy) * 0.5, Pick::Node(i));
                    }
                }
                "pen" => {
                    for seg in nd.stroke.windows(2) {
                        let d = dist_to_segment(x, y, seg[0][0], seg[0][1], seg[1][0], seg[1][1]);
                        offer(d, Pick::Node(i));
                    }
                }
                "locus" => {
                    for seg in self.locus_samples(i).chunks_exact(2).collect::<Vec<_>>().windows(2) {
                        if seg[0][0].is_finite() && seg[1][0].is_finite() {
                            offer(
                                dist_to_segment(x, y, seg[0][0], seg[0][1], seg[1][0], seg[1][1]),
                                Pick::Node(i),
                            );
                        }
                    }
                }
                "deriv" => {
                    let scale = 60. / ((view[2] - view[0]).abs() / 12.).max(0.01);
                    let pts = self.world.plot(nd.nums[0] as usize, &view, scale, true);
                    for seg in pts.chunks_exact(2).collect::<Vec<_>>().windows(2) {
                        if seg[0][0].is_finite() && seg[1][0].is_finite() {
                            offer(
                                dist_to_segment(x, y, seg[0][0], seg[0][1], seg[1][0], seg[1][1]),
                                Pick::Node(i),
                            );
                        }
                    }
                }
                "area" | "dynArea" | "areaBetween" => {
                    if let Some(geometry::Path::Poly(pts, _)) = self.world.paths.get(i) {
                        if point_in_poly(x, y, pts) {
                            offer(r * 0.75, Pick::Node(i));
                        }
                    }
                }
                _ => {
                    let ec = edge_count(nd);
                    if ec > 0 {
                        for e in 0..ec {
                            let q = self.world.projection(i, e as f64, x, y);
                            if q.len() == 4 {
                                offer(q[3], Pick::Node(i));
                            }
                        }
                        if is_poly_kind(&nd.kind) {
                            if let Some(geometry::Path::Poly(pts, true)) = self.world.paths.get(i) {
                                if point_in_poly(x, y, pts) {
                                    offer(r * 0.85, Pick::Node(i));
                                }
                            }
                        }
                    } else if accepts('s', &nd.kind) || is_arc_kind(&nd.kind) || is_conic_kind(&nd.kind) {
                        let q = self.world.projection(i, -1., x, y);
                        if q.len() == 4 {
                            offer(q[3], Pick::Node(i));
                        }
                    } else if matches!(nd.kind.as_str(), "distance" | "lineAngle" | "measureArea" | "slopeMark" | "angle") {
                        offer((x - row[1]).hypot(y - row[2]), Pick::Node(i));
                    }
                }
            }
        }
        if filter.is_empty() || filter == "any" || filter == "all" || filter == "s" {
            let scale = 100. / ((view[2] - view[0]).abs() / 12.).max(0.01);
            for i in 0..self.doc.curves.len() {
                if self.doc.is_hidden_curve(i) {
                    continue;
                }
                let ck = self.world.metadata(i).first().copied().unwrap_or(0.) as i32;
                if filter == "s" && ck == 4 {
                    continue;
                }
                if ck == 3 || ck == 4 {
                    let pts = self.world.plot(i, &view, scale, false);
                    for seg in pts.chunks_exact(2).collect::<Vec<_>>().windows(2) {
                        if seg[0][0].is_finite()
                            && seg[0][1].is_finite()
                            && seg[1][0].is_finite()
                            && seg[1][1].is_finite()
                        {
                            offer(
                                dist_to_segment(x, y, seg[0][0], seg[0][1], seg[1][0], seg[1][1]),
                                Pick::Curve(i),
                            );
                        }
                    }
                } else {
                    let q = self.world.project(i, true, x, y, r);
                    if q.len() == 4 {
                        offer(q[3], Pick::Curve(i));
                    }
                }
            }
        }
        if best.is_none() && !self.doc.hide_axes && (filter == "s" || filter == "l") {
            if y.abs() <= r {
                return Some(Pick::XAxis);
            }
            if x.abs() <= r {
                return Some(Pick::YAxis);
            }
        }
        best.map(|(_, p)| p)
    }

    pub fn set_grid_scale(&mut self, step: f64, tolerance: f64) {
        self.grid_scale = (step, tolerance);
    }

    pub fn toggle_display(&mut self, option: usize) -> Result<()> {
        let mut d = self.document().clone();
        match option {
            0 => d.grid = Some(!d.grid.unwrap_or(true)),
            1 => d.snap_grid = Some(!d.snap_grid.unwrap_or(false)),
            2 => d.hide_axes = !d.hide_axes,
            _ => return Err("option"),
        }
        self.replace(d)
    }

    pub fn toggle_angle_unit(&mut self) -> Result<()> {
        let mut d = self.document().clone();
        d.angle_deg = Some(d.angle_deg != Some(true));
        self.replace(d)
    }

    pub fn construct(&mut self, tool: usize, xy: [f64; 4], r: f64) -> Result<()> {
        if !matches!(tool, 1..=8 | 14 | 15) {
            return Err("tool");
        }
        let mut d = self.document().clone();
        let mut refs = [0.; 2];
        for (i, p) in xy
            .chunks_exact(2)
            .take(if matches!(tool, 1 | 8) { 1 } else { 2 })
            .enumerate()
        {
            if i == 0 && matches!(tool, 6 | 7) {
                let hit = self
                    .doc
                    .nodes
                    .iter()
                    .enumerate()
                    .filter(|(idx, row)| !self.doc.is_hidden_node(*idx) && accepts('l', &row.kind))
                    .filter_map(|(j, _)| {
                        let q = self.world.project(j, false, p[0], p[1], r);
                        q.get(3).filter(|&&d| d <= r).map(|&d| (j, d))
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .ok_or("line")?;
                refs[0] = hit.0 as f64;
                continue;
            }
            let (node, _) = self.snap_node(p[0], p[1], r);
            if tool == 8 && !matches!(node.kind.as_str(), "intersection" | "cross" | "meet") {
                return Err("intersection");
            }
            refs[i] = if node.kind.is_empty() {
                node.nums[0]
            } else {
                self.push_node(&mut d, node) as f64
            };
        }
        if !matches!(tool, 1 | 8) {
            if refs[0] == refs[1] {
                return Err("degenerate");
            }
            self.push_node(&mut d, Node::basic(tool, refs[0], refs[1], 0.));
        }
        d.extend_names();
        self.replace(d)
    }

    pub fn resolve_pick_for_tool(
        &self,
        expected: char,
        x: f64,
        y: f64,
        r: f64,
        view: [f64; 4],
    ) -> Option<Pick> {
        match expected {
            'p' => {
                if let Some(i) = self.point_at(x, y, r) {
                    Some(Pick::Node(i))
                } else {
                    Some(Pick::World(x, y))
                }
            }
            'l' | 'c' | 'v' | 'm' | 'g' | 's' => self.hit_test(&expected.to_string(), x, y, r, view),
            _ => None,
        }
    }

    fn resolve_into_doc(
        &mut self,
        d: &mut Document,
        pick: Pick,
        expected: char,
        r: f64,
        previous: Option<usize>,
    ) -> Result<usize> {
        // Resolve a Pencil target in the same transaction as the tool using it.
        // A missing source means the preceding pick, possibly a newly created point.
        let valid = |i: usize, kind| d.nodes.get(i).is_some_and(|n| accepts(kind, &n.kind));
        let target = match pick {
            Pick::Midpoint(a, b) if a != b && valid(a, 'p') && valid(b, 'p') =>
                Some(Node::new("midpoint", vec![a as f64, b as f64])),
            Pick::Foot(source, b) if valid(b, 'l') => {
                let a = source.or(previous).filter(|&i| valid(i, 'p')).ok_or("source")?;
                Some(Node::new("footPoint", vec![a as f64, b as f64]))
            }
            Pick::Contact(source, b, sign) if valid(b, 'c') && matches!(sign, -1 | 1) => {
                let a = source.or(previous).filter(|&i| valid(i, 'p')).ok_or("source")?;
                Some(Node::new("contactPoint", vec![a as f64, b as f64, sign as f64]))
            }
            Pick::Crossing(a, b, branch) if a != b && valid(a, 's') && valid(b, 's') && branch < 4 =>
                Some(Node::new("intersection", vec![a as f64, b as f64, branch as f64])),
            _ => None,
        };
        if let Some(node) = target {
            if expected != 'p' { return Err("pick_type"); }
            return Ok(self.push_node(d, node));
        }
        match pick {
            Pick::Node(i) => {
                if i >= d.nodes.len() || !accepts(expected, &d.nodes[i].kind) {
                    return Err("pick_type");
                }
                Ok(i)
            }
            // Shift has already resolved the coordinate. Do not snap it again to a nearby path.
            Pick::Exact(x, y) if expected == 'p' && x.abs() <= 1e9 && y.abs() <= 1e9 => {
                if let Some(i) = self.point_at(x, y, 1e-10) { return Ok(i); }
                Ok(self.push_node(d, Node::basic(1, x, y, 0.)))
            }
            Pick::World(x, y) if expected == 'p' => {
                let (node, _) = self.snap_node(x, y, r);
                if node.kind.is_empty() {
                    Ok(node.nums[0] as usize)
                } else {
                    Ok(self.push_node(d, node))
                }
            }
            _ => Err("pick_type"),
        }
    }

    pub fn construct_tool(
        &mut self,
        tool: &str,
        picks: &[Pick],
        value: f64,
        text: &str,
        stroke: &[[f64; 2]],
        r: f64,
        view: [f64; 4],
    ) -> Result<()> {
        let mut d = self.document().clone();
        if let [pick] = picks {
            if (tool == "point" && !matches!(pick, Pick::World(..)))
                || (tool == "intersection" && matches!(pick, Pick::Crossing(..))) {
                if matches!(pick, Pick::Node(_)) { return Err("existing"); }
                self.resolve_into_doc(&mut d, *pick, 'p', r, None)?;
                d.extend_names();
                return self.replace(d);
            }
        }
        match tool {
            "point" => {
                let Some(&Pick::World(x, y)) = picks.first() else {
                    return Err("pick");
                };
                let (node, _) = self.snap_node(x, y, r);
                if !node.kind.is_empty() {
                    self.push_node(&mut d, node);
                }
                d.extend_names();
                return self.replace(d);
            }
            "noteText" => {
                let Some(&Pick::World(x, y)) = picks.first() else {
                    return Err("pick");
                };
                self.push_node(&mut d, Node::note(x, y, text.trim()));
                d.extend_names();
                return self.replace(d);
            }
            "pen" => {
                self.push_node(&mut d, Node::pen(stroke.to_vec()));
                d.extend_names();
                return self.replace(d);
            }
            "intersection" => {
                if picks.len() == 1 {
                    if let Pick::World(x, y) = picks[0] {
                        let (node, _) = self.snap_node(x, y, r);
                        if matches!(node.kind.as_str(), "intersection" | "cross" | "meet") {
                            self.push_node(&mut d, node);
                            d.extend_names();
                            return self.replace(d);
                        }
                    }
                    return Err("intersection");
                }
                if picks.len() != 2 {
                    return Err("pick");
                }
                self.add_intersections(&mut d, picks[0], picks[1], view)?;
                d.extend_names();
                return self.replace(d);
            }
            "many" | "chain" | "fit" => {
                let min = if tool == "many" { 3 } else { 2 };
                if picks.len() < min || picks.len() > 32 {
                    return Err("pick_count");
                }
                let mut refs = Vec::with_capacity(picks.len());
                for &p in picks {
                    let idx = self.resolve_into_doc(&mut d, p, 'p', r, refs.last().copied())?;
                    if refs.contains(&idx) {
                        return Err("duplicate_point");
                    }
                    refs.push(idx);
                }
                let kind = format!(
                    "{}{}",
                    if tool == "many" { "poly" } else { tool },
                    refs.len()
                );
                self.push_node(
                    &mut d,
                    Node::new(kind, refs.into_iter().map(|i| i as f64).collect()),
                );
                d.extend_names();
                return self.replace(d);
            }
            _ => {}
        }

        let pat = tool_pattern(tool).ok_or("tool")?;
        if picks.len() != pat.len() {
            return Err("pick_count");
        }
        if is_numeric_tool(tool) {
            if tool == "rotateTool" {
                if !value.is_finite() || value.abs() > 10000. {
                    return Err("value");
                }
            } else if tool == "scaleTool" {
                if !value.is_finite() || value.abs() > 10000. || value == 0. {
                    return Err("value");
                }
            } else if !value.is_finite() || value.abs() > 10000. || value <= 0. {
                return Err("value");
            }
        }
        let mut refs = Vec::with_capacity(pat.len());
        for (&p, ch) in picks.iter().zip(pat.bytes()) {
            let idx = self.resolve_into_doc(&mut d, p, ch as char, r, refs.last().copied())?;
            if refs.contains(&idx) {
                return Err("degenerate");
            }
            refs.push(idx);
        }
        let a = refs[0] as f64;
        let b = refs.get(1).copied().unwrap_or(0) as f64;
        match tool {
            "diameter" => {
                let m = self.push_node(&mut d, Node::new("midpoint", vec![a,b]));
                self.push_node(&mut d, Node::new("circle", vec![m as f64,a]));
            }
            "pointDistance" => {
                let h = self.push_node(&mut d, Node::new("footPoint", vec![a,b])) as f64;
                self.push_node(&mut d, Node::new("segment", vec![a,h]));
                self.push_node(&mut d, Node::new("distance", vec![a,h]));
            }
            "centerJoin" | "centerPair" => {
                let from = if tool=="centerPair" { self.push_node(&mut d,Node::new("centerPoint",vec![a])) as f64 } else { a };
                let to = self.push_node(&mut d,Node::new("centerPoint",vec![b])) as f64;
                self.push_node(&mut d,Node::new("segment",vec![from,to]));
            }
            "lineBisector" => {
                let [_,x,y,u,v]=self.value(refs[0]);
                let [_,a0,b0,c,d0]=self.value(refs[1]);
                if ((u-x)*(d0-b0)-(v-y)*(c-a0)).abs()<1e-10 {return Err("parallel")}
                self.push_node(&mut d,Node::new(tool,vec![a,b]));
            }
            "tangents" => {
                let [_,x,y,r,_] = self.value(refs[0]);
                let [_,u,v,s,_] = self.value(refs[1]);
                let dist = (x-u).hypot(y-v);
                if !dist.is_finite() || dist<=1e-10 || dist<(r-s).abs() {return Err("degenerate")}
                for side in [1.,-1.] {
                    let gap=(r-side*s).abs();
                    if gap>dist {continue}
                    for sign in [1.,-1.] {
                        self.push_node(&mut d,Node::new("commonTangent",vec![a,b,side,sign]));
                        if (gap-dist).abs()<1e-10 {break}
                    }
                }
            }
            "fold" => {
                if !is_poly_kind(&d.nodes[refs[0]].kind) {return Err("polygon")}
                let mut image=vec![];
                for vertex in d.nodes[refs[0]].nums.clone() {
                    image.push(self.push_node(&mut d,Node::new("foldPoint",vec![vertex,b,0.])) as f64);
                }
                self.push_node(&mut d,Node::new(format!("poly{}",image.len()),image));
            }
            "contact" => {
                let (px, py) = if refs[0] < self.doc.nodes.len() {
                    let p = self.value(refs[0]);
                    if p[0] != 0. {
                        return Err("undefined");
                    }
                    (p[1], p[2])
                } else {
                    let tmp = d.build()?;
                    let p = tmp.value(refs[0]).row();
                    if p[0] != 0. {
                        return Err("undefined");
                    }
                    (p[1], p[2])
                };
                let target = refs[1];
                if is_circle_kind(&self.doc.nodes[target].kind) {
                    let c = self.value(target);
                    if c[0] != 0. {
                        return Err("undefined");
                    }
                    let dist = (px - c[1]).hypot(py - c[2]) - c[3];
                    if dist < -1e-7 {
                        return Err("inside_circle");
                    }
                    if dist.abs() < 1e-7 {
                        self.push_node(&mut d, Node::new("contactLine", vec![a, b]));
                    } else {
                        for sign in [-1., 1.] {
                            let tp = self.push_node(
                                &mut d,
                                Node::new("contactPoint", vec![a, b, sign]),
                            );
                            self.push_node(&mut d, Node::new("contactLine", vec![tp as f64, b]));
                        }
                    }
                } else {
                    for sign in [-1., 1.] {
                        let tp =
                            self.push_node(&mut d, Node::new("contactPoint", vec![a, b, sign]));
                        self.push_node(&mut d, Node::new("contactLine", vec![tp as f64, b]));
                    }
                }
            }
            "vectorFrom" => {
                let shifted = self.push_node(&mut d, Node::new("translated", vec![b, a]));
                self.push_node(&mut d, Node::new("arrow", vec![b, shifted as f64]));
            }
            "circleRadius" => {
                self.push_node(&mut d, Node::new("circleRadius", vec![a, value]));
            }
            "fixedSegment" => {
                let shifted = self.push_node(&mut d, Node::new("shift", vec![a, value, 0.]));
                self.push_node(&mut d, Node::new("segment", vec![a, shifted as f64]));
            }
            "fixedAngle" => {
                let rot = self.push_node(&mut d, Node::new("rotate", vec![a, b, value]));
                self.push_node(&mut d, Node::new("angle", vec![a, b, rot as f64]));
            }
            "regular" => {
                let n = value.round() as i32;
                if (value - n as f64).abs() > 1e-9 || !(3..=32).contains(&n) {
                    return Err("sides");
                }
                let mut pts = vec![refs[0], refs[1]];
                while pts.len() < n as usize {
                    let prev2 = pts[pts.len() - 2] as f64;
                    let prev1 = pts[pts.len() - 1] as f64;
                    let nxt = self.push_node(
                        &mut d,
                        Node::new("rotate", vec![prev2, prev1, 360. / n as f64 - 180.]),
                    );
                    pts.push(nxt);
                }
                self.push_node(
                    &mut d,
                    Node::new(format!("poly{n}"), pts.into_iter().map(|i| i as f64).collect()),
                );
            }
            "mirrorPoint" => {
                self.push_node(&mut d, Node::new("rotate", vec![a, b, 180.]));
            }
            "rotateTool" => {
                self.push_node(&mut d, Node::new("rotate", vec![a, b, value]));
            }
            "scaleTool" => {
                self.push_node(&mut d, Node::new("scale", vec![a, b, value]));
            }
            "locus" => {
                if refs[1] >= refs[0]
                    || !matches!(d.nodes[refs[1]].kind.as_str(), "glider" | "curvePoint")
                {
                    return Err("locus");
                }
                self.push_node(&mut d, Node::new("locus", vec![a, b]));
            }
            _ => {
                self.push_node(
                    &mut d,
                    Node::new(tool, refs.into_iter().map(|i| i as f64).collect()),
                );
            }
        }
        d.extend_names();
        self.replace(d)
    }

    fn add_intersections(&mut self, d: &mut Document, p1: Pick, p2: Pick, view: [f64; 4]) -> Result<()> {
        let lo_x = view[0];
        let top = view[1];
        let hi_x = view[2];
        let bot = view[3];
        let before = d.nodes.len();
        let in_box = |x: f64, y: f64| {
            x.is_finite() && y.is_finite() && x >= lo_x - 1e-8 && x <= hi_x + 1e-8 && y >= bot - 1e-8 && y <= top + 1e-8
        };
        let add_axis_curve = |this: &mut Self, d: &mut Document, f: usize, axis: usize| {
            let lo = if axis == 0 { lo_x } else { bot };
            let hi = if axis == 0 { hi_x } else { top };
            let ck = this.world.metadata(f).first().copied().unwrap_or(0.) as i32;
            let seeds = this.world.axis_crossings(f, axis, lo, hi);
            if ck == 0 {
                if axis == 0 {
                    for x in seeds {
                        this.push_node(d, Node::new("root", vec![f as f64, x]));
                    }
                } else if !seeds.is_empty() && this.world.eval(f, 0.).is_finite() {
                    this.push_node(d, Node::new("curveAxis", vec![f as f64, 1., 0.]));
                }
            } else {
                for s in seeds {
                    let ok = if ck == 3 {
                        s >= lo - 1e-8 && s <= hi + 1e-8
                    } else {
                        let xy = this.world.curve_at(f, s);
                        xy.len() == 2 && in_box(xy[0], xy[1])
                    };
                    if ok {
                        this.push_node(d, Node::new("curveAxis", vec![f as f64, axis as f64, s]));
                    }
                }
            }
        };
        let add_axis_shape = |this: &mut Self, d: &mut Document, s: usize, axis: usize| {
            for br in 0..2 {
                let q = this.world.axis_crossing(s, axis, br);
                if q[0] == 0. {
                    this.push_node(
                        d,
                        Node::new("axisCross", vec![s as f64, axis as f64, br as f64]),
                    );
                }
            }
        };
        match (p1, p2) {
            (Pick::Node(a), Pick::Node(b)) if a != b => {
                let ka = d.nodes.get(a).ok_or("index")?.kind.clone();
                let kb = d.nodes.get(b).ok_or("index")?.kind.clone();
                if !accepts('s', &ka) || !accepts('s', &kb) {
                    return Err("pick_type");
                }
                let branches = if is_two_conic_like(&ka, &kb) {
                    4
                } else if is_circle_kind(&ka)
                    || is_circle_kind(&kb)
                    || is_conic_kind(&ka)
                    || is_conic_kind(&kb)
                    || is_arc_kind(&ka)
                    || is_arc_kind(&kb)
                {
                    2
                } else {
                    1
                };
                for br in 0..branches {
                    self.push_node(d, Node::basic(8, a as f64, b as f64, br as f64));
                }
            }
            (Pick::Curve(f), Pick::Curve(g)) if f != g => {
                for x in self.world.crossings("cross", f, g, lo_x, hi_x) {
                    let y = self.world.eval(f, x);
                    if in_box(x, y) {
                        self.push_node(d, Node::new("cross", vec![f as f64, g as f64, x]));
                    }
                }
            }
            (Pick::Curve(f), Pick::Node(s)) | (Pick::Node(s), Pick::Curve(f)) => {
                if !accepts('s', &d.nodes.get(s).ok_or("index")?.kind) {
                    return Err("pick_type");
                }
                for x in self.world.crossings("meet", f, s, lo_x, hi_x) {
                    let y = self.world.eval(f, x);
                    if in_box(x, y) {
                        self.push_node(d, Node::new("meet", vec![s as f64, f as f64, x, -1.]));
                    }
                }
            }
            (Pick::Curve(f), Pick::XAxis) | (Pick::XAxis, Pick::Curve(f)) => {
                add_axis_curve(self, d, f, 0)
            }
            (Pick::Curve(f), Pick::YAxis) | (Pick::YAxis, Pick::Curve(f)) => {
                add_axis_curve(self, d, f, 1)
            }
            (Pick::Node(s), Pick::XAxis) | (Pick::XAxis, Pick::Node(s)) => {
                add_axis_shape(self, d, s, 0)
            }
            (Pick::Node(s), Pick::YAxis) | (Pick::YAxis, Pick::Node(s)) => {
                add_axis_shape(self, d, s, 1)
            }
            _ => return Err("intersection"),
        }
        if d.nodes.len() == before {
            return Err("no_intersection");
        }
        Ok(())
    }

    pub fn add_locus(&mut self, target: usize, driver: usize) -> Result<()> {
        let mut d = self.document().clone();
        let node = Node::new("locus", vec![target as f64, driver as f64]);
        if d.nodes.contains(&node) {
            return Err("duplicate");
        }
        self.push_node(&mut d, node);
        d.extend_names();
        self.replace(d)
    }

    pub fn locus_samples(&self, i: usize) -> &[f64] {
        match self.world.paths.get(i) {
            Some(Path::Samples(v)) => v,
            _ => &[],
        }
    }

    pub fn circle_driver(&self, i: usize) -> bool {
        self.doc.nodes.get(i).is_some_and(|r| {
            r.kind == "glider"
                && r.nums.first().is_some_and(|&p| {
                    matches!(
                        self.doc.nodes.get(p as usize).map(|n| n.kind.as_str()),
                        Some("circle" | "circleRadius")
                    )
                })
        })
    }

    pub fn begin_orbit(&mut self, i: usize) -> Result<()> {
        if self.is_busy() || !self.circle_driver(i) {
            return Err("orbit");
        }
        self.drag = Some((i, self.rows(), None));
        Ok(())
    }

    pub fn orbit(&mut self, seconds: f64) -> Result<(usize, f64)> {
        let i = self.drag.as_ref().ok_or("idle")?.0;
        if !self.circle_driver(i) || !seconds.is_finite() || seconds < 0. {
            return Err("orbit");
        }
        let t = self
            .world
            .phase(self.doc.nodes[i].nums[2], seconds, 0., 1., true);
        if t.abs() > 1e9 {
            return Err("range");
        }
        let rows = &mut self.drag.as_mut().unwrap().1;
        rows[6 + 4 * i] = t;
        self.world.batch_motion(rows, Some(i));
        Ok((i, t))
    }

    pub fn begin_drag(&mut self, x: f64, y: f64, r: f64) -> Result<()> {
        if self.is_busy() {
            return Err("drag");
        }
        if let Some(i) = self.point_at(x, y, r) {
            if matches!(
                self.doc.nodes[i].kind.as_str(),
                "point" | "glider" | "curvePoint"
            ) {
                self.drag = Some((i, self.rows(), None));
                return Ok(());
            }
            return Err("fixed");
        }
        // Allow dragging noteText annotations directly.
        if let Some((i, _)) = self
            .doc
            .nodes
            .iter()
            .enumerate()
            .filter(|(idx, n)| n.kind == "noteText" && !self.doc.is_hidden_node(*idx))
            .filter_map(|(i, n)| {
                let d = (x - n.nums[0]).hypot(y - n.nums[1]);
                (d <= r * 3.5).then_some((i, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
        {
            self.drag = Some((i, self.rows(), Some([self.doc.nodes[i].nums[0], self.doc.nodes[i].nums[1]])));
            return Ok(());
        }
        Err("missing")
    }

    pub fn fold_angle(&self, index: usize) -> Option<f64> {
        let poly=self.doc.nodes.get(index)?;
        if !is_poly_kind(&poly.kind) {return None}
        let mut angle=None;
        for &v in &poly.nums {
            let n=self.doc.nodes.get(v as usize)?;
            if n.kind!="foldPoint" {return None}
            angle=Some(n.nums[2]);
        }
        angle
    }

    // The session owns the gesture checkpoint. Re-evaluate in place without per-frame undo copies.
    pub fn set_fold(&mut self, index:usize, angle:f64)->bool {
        if self.is_busy() || !(0.0..=180.).contains(&angle) || self.fold_angle(index).is_none(){return false}
        for v in self.doc.nodes[index].nums.clone() {
            let n=&mut Arc::make_mut(&mut self.doc).nodes[v as usize];
            n.nums[2]=angle;
            self.world.define(v as usize,"foldPoint",&n.nums,2);
        }
        self.world.batch(&self.rows());
        true
    }

    fn rows(&self) -> Vec<f64> {
        let mut rows = self.doc.inputs();
        for node in &self.doc.nodes {
            rows.extend_from_slice(&node.world_row());
        }
        rows
    }

    pub fn sliders(&self) -> Vec<String> {
        let mut names = std::collections::BTreeSet::new();
        for i in 0..self.doc.curves.len() {
            for name in self
                .world
                .curve_params_csv(i)
                .split(',')
                .filter(|n| !n.is_empty())
            {
                names.insert(name.to_owned());
            }
        }
        for i in 0..self.doc.nodes.len() {
            for name in self
                .world
                .node_expr_params(i)
                .split(',')
                .filter(|n| !n.is_empty())
            {
                names.insert(name.to_owned());
            }
        }
        for s in &self.doc.sliders {
            names.insert(s.clone());
        }
        names.into_iter().collect()
    }

    pub fn configure_slider(&mut self, index: usize, range: [f64; 3], value: f64) -> Result<()> {
        let name = self.sliders().into_iter().nth(index).ok_or("index")?;
        let mut d = self.document().clone();
        d.params.insert(name.clone(), value);
        d.ranges.insert(name, range);
        self.replace(d)
    }

    pub fn set_curve_style(&mut self, index: usize, color: &str, width: u8) -> Result<()> {
        let mut d = self.document().clone();
        let key = format!("f{index}");
        let mut style = d
            .styles
            .get(&key)
            .cloned()
            .unwrap_or_else(|| Style::simple(color, width));
        style.color = color.into();
        style.width = width;
        style.len = style.len.max(5);
        d.styles.insert(key, style);
        self.replace(d)
    }

    pub fn update_style(
        &mut self,
        key: &str,
        color: Option<&str>,
        width: Option<u8>,
        hidden: Option<bool>,
        hide_label: Option<bool>,
        dash: Option<u8>,
        fill_opacity: Option<f64>,
    ) -> Result<()> {
        if !validate_object_key(key, self.doc.nodes.len(), self.doc.curves.len()) {
            return Err("key");
        }
        let mut d = self.document().clone();
        let mut style = d
            .styles
            .get(key)
            .cloned()
            .unwrap_or_else(|| Style::simple("#2563eb", 2));
        if let Some(c) = color {
            style.color = c.into();
        }
        if let Some(w) = width {
            style.width = w;
        }
        if let Some(h) = hidden {
            style.hidden = h;
        }
        if let Some(hl) = hide_label {
            style.hide_label = hl;
        }
        if let Some(da) = dash {
            style.dash = da;
            style.len = style.len.max(5);
        }
        if let Some(op) = fill_opacity {
            style.fill_opacity = Some(op.clamp(0., 1.));
            style.len = 6;
        }
        if style.len < 4 && (style.hidden || style.hide_label) {
            style.len = 4;
        }
        d.styles.insert(key.into(), style);
        self.replace(d)
    }

    pub fn set_label_mode(&mut self, key: &str, mode: u8) -> Result<()> {
        if !validate_object_key(key, self.doc.nodes.len(), self.doc.curves.len()) || mode > 3 {
            return Err("label_mode");
        }
        let mut d = self.document().clone();
        d.label_modes.insert(key.into(), mode);
        if let Some(st) = d.styles.get_mut(key) {
            st.hide_label = mode == 0;
        }
        self.replace(d)
    }

    pub fn toggle_eq_form(&mut self, node_idx: usize) -> Result<()> {
        if node_idx >= self.doc.nodes.len() {
            return Err("index");
        }
        let mut d = self.document().clone();
        let key = format!("n{node_idx}");
        let cur = d.eq_forms.get(&key).copied().unwrap_or(0);
        d.eq_forms.insert(key, 1 - cur);
        self.replace(d)
    }

    pub fn rename_object(&mut self, target: Target, new_name: &str) -> Result<()> {
        let name = new_name.trim();
        if !naming::is_valid_label(name) {
            return Err("name");
        }
        let mut d = self.document().clone();
        d.ensure_names();
        let (nodes, curves) = d.names.as_ref().unwrap();
        let old_name = match target {
            Target::Node(i) => nodes.get(i).cloned().ok_or("index")?,
            Target::Curve(i) => curves.get(i).cloned().ok_or("index")?,
        };
        if old_name == name {
            return Ok(());
        }
        if nodes.iter().chain(curves.iter()).any(|n| n == name) {
            return Err("duplicate_name");
        }
        let (nodes_mut, curves_mut) = d.names.as_mut().unwrap();
        match target {
            Target::Node(i) => nodes_mut[i] = name.into(),
            Target::Curve(i) => curves_mut[i] = name.into(),
        }
        for c in &mut d.curves {
            *c = naming::rewrite_expr_identifier(c, &old_name, name);
        }
        for nd in &mut d.nodes {
            for e in &mut nd.exprs {
                *e = naming::rewrite_expr_identifier(e, &old_name, name);
            }
        }
        self.replace(d)
    }

    fn geometry_parents(&self, i: usize, nd: &Node) -> Vec<usize> {
        let mut refs: Vec<usize> = if is_dynamic_expr_kind(&nd.kind) {
            self.world.node_expr_node_deps(i).into_iter().map(|u| u as usize).collect()
        } else {
            nd.nums[..parent_count(&nd.kind)].iter().map(|&v| v as usize).collect()
        };
        for &slot in function_slots(&nd.kind) {
            refs.extend(self.world.curve_node_deps(nd.nums[slot] as usize)
                .into_iter().map(|u| u as usize));
        }
        refs.sort_unstable();
        refs.dedup();
        refs
    }

    pub fn delete_object(&mut self, target: Target) -> Result<()> {
        let (remove_node, remove_curve) = match target {
            Target::Node(i) => {
                if i >= self.doc.nodes.len() {
                    return Err("index");
                }
                (Some(i), None)
            }
            Target::Curve(i) => {
                if i >= self.doc.curves.len() {
                    return Err("index");
                }
                (None, Some(i))
            }
        };
        let node_parents: Vec<Vec<usize>> = self
            .doc
            .nodes
            .iter()
            .enumerate()
            .map(|(i, nd)| self.geometry_parents(i, nd))
            .collect();
        let node_curve_refs: Vec<Vec<usize>> = self
            .doc
            .nodes
            .iter()
            .enumerate()
            .map(|(i, nd)| {
                let mut refs: Vec<usize> = function_slots(&nd.kind)
                    .iter()
                    .filter_map(|&s| nd.nums.get(s).map(|&v| v as usize))
                    .collect();
                if is_dynamic_expr_kind(&nd.kind) {
                    for ci in self.world.node_expr_curve_deps(i) {
                        let u = ci as usize;
                        if !refs.contains(&u) {
                            refs.push(u);
                        }
                    }
                }
                refs
            })
            .collect();
        let curve_deps: Vec<Vec<usize>> = (0..self.doc.curves.len())
            .map(|i| {
                self.world
                    .curve_deps(i)
                    .into_iter()
                    .map(|u| u as usize)
                    .collect()
            })
            .collect();
        let kept = scene::cascade_delete(
            &node_parents,
            &node_curve_refs,
            &curve_deps,
            remove_node,
            remove_curve,
        )?;
        let mut d = self.document().clone();
        if let Some(ci) = remove_curve {
            d.curves.remove(ci);
            d.functions.remove(ci);
        }
        let mut map = BTreeMap::new();
        let mut new_nodes = Vec::with_capacity(kept.len());
        let mut new_ids = Vec::with_capacity(kept.len());
        for old_idx in kept {
            let mut nd = d.nodes[old_idx].clone();
            if let Some(ci) = remove_curve {
                for &slot in function_slots(&nd.kind) {
                    if let Some(v) = nd.nums.get_mut(slot) {
                        if *v as usize > ci {
                            *v -= 1.;
                        }
                    }
                }
            }
            let pc = parent_count(&nd.kind);
            for slot in 0..pc {
                if let Some(&mapped) = map.get(&(nd.nums[slot] as usize)) {
                    nd.nums[slot] = mapped as f64;
                }
            }
            map.insert(old_idx, new_nodes.len());
            new_nodes.push(nd);
            new_ids.push(d.ids[old_idx].clone());
        }
        d.nodes = new_nodes;
        d.ids = new_ids;
        remap_doc_metadata(&mut d, &map, remove_curve);
        self.replace(d)
    }

    pub fn update_point_coords(&mut self, node_idx: usize, x: f64, y: f64) -> Result<()> {
        let mut d = self.document().clone();
        let nd = d.nodes.get_mut(node_idx).ok_or("index")?;
        if nd.kind != "point" || !valid_num(x) || !valid_num(y) {
            return Err("fixed");
        }
        nd.nums = vec![x, y];
        self.replace(d)
    }

    pub fn update_analysis_params(&mut self, node_idx: usize, a: f64, b: f64) -> Result<()> {
        let mut d = self.document().clone();
        let nd = d.nodes.get_mut(node_idx).ok_or("index")?;
        if !valid_num(a) {
            return Err("range");
        }
        match nd.kind.as_str() {
            "tangent" => nd.nums[1] = a,
            "area" => {
                if !valid_num(b) || a == b {
                    return Err("range");
                }
                nd.nums[1] = a;
                nd.nums[2] = b;
            }
            "dynTangent" => nd.exprs[0] = format!("{a}"),
            "dynArea" | "areaBetween" => {
                if !valid_num(b) || a == b {
                    return Err("range");
                }
                nd.exprs[0] = format!("{a}");
                nd.exprs[1] = format!("{b}");
            }
            _ => return Err("unsupported"),
        }
        self.replace(d)
    }

    pub fn snap_path(&self, x: f64, y: f64, r: f64) -> Option<(Node, [f64; 2])> {
        let w = &self.world;
        let mut best: Option<(f64, Node, [f64; 2])> = None;
        let mut offer = |d: f64, node: Node, qx: f64, qy: f64| {
            if d.is_finite() && d <= r && best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((d, node, [qx, qy]));
            }
        };
        for (i, nd) in self.doc.nodes.iter().enumerate() {
            if self.doc.is_hidden_node(i) || self.value(i)[0] != 0. {
                continue;
            }
            let ec = edge_count(nd);
            if ec == 0
                && !accepts('s', &nd.kind)
                && !is_arc_kind(&nd.kind)
                && !is_conic_kind(&nd.kind)
            {
                continue;
            }
            if ec > 0 {
                for e in 0..ec {
                    let q = w.projection(i, e as f64, x, y);
                    if q.len() == 4 {
                        offer(q[3], Node::basic(9, i as f64, e as f64, q[0]), q[1], q[2]);
                    }
                }
            } else {
                let q = w.projection(i, -1., x, y);
                if q.len() == 4 {
                    offer(q[3], Node::basic(9, i as f64, -1., q[0]), q[1], q[2]);
                }
            }
        }
        for i in 0..self.doc.curves.len() {
            if self.doc.is_hidden_curve(i) {
                continue;
            }
            let ck = w.metadata(i).first().copied().unwrap_or(0.) as i32;
            if ck == 3 || ck == 4 {
                continue;
            }
            let q = w.project(i, true, x, y, r);
            if q.len() == 4 {
                offer(q[3], Node::basic(10, i as f64, q[0], 0.), q[1], q[2]);
            }
        }
        best.map(|(_, n, p)| (n, p))
    }

    pub fn attach_point(&mut self, node_idx: usize, x: f64, y: f64, r: f64) -> Result<()> {
        if node_idx >= self.doc.nodes.len() || self.doc.nodes[node_idx].kind != "point" {
            return Err("fixed");
        }
        let (target_node, _) = self.snap_path(x, y, r).ok_or("no_path")?;
        let mut d = self.document().clone();
        d.nodes[node_idx] = target_node;
        let parents: Vec<Vec<usize>> = d
            .nodes
            .iter()
            .enumerate()
            .map(|(i, nd)| self.geometry_parents(i, nd))
            .collect();
        let old_to_new = scene::topological_reorder(&parents)?;
        let mut map = BTreeMap::new();
        for (old, &new_i) in old_to_new.iter().enumerate() {
            map.insert(old, new_i);
        }
        let mut sorted_nodes = d.nodes.clone();
        let mut sorted_ids = d.ids.clone();
        for (old, mut nd) in d.nodes.into_iter().enumerate() {
            let pc = parent_count(&nd.kind);
            for slot in 0..pc {
                nd.nums[slot] = map[&(nd.nums[slot] as usize)] as f64;
            }
            let new_i = map[&old];
            sorted_nodes[new_i] = nd;
            sorted_ids[new_i] = d.ids[old].clone();
        }
        d.nodes = sorted_nodes;
        d.ids = sorted_ids;
        remap_doc_metadata(&mut d, &map, None);
        self.replace(d)
    }

    pub fn fit_bounds(&self, fallback: [f64; 4], aspect: f64) -> [f64; 4] {
        let mut bounds = [f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY];
        let expand = |bounds: &mut [f64; 4], x: f64, y: f64| {
            if x.is_finite() && y.is_finite() && x.abs() <= 1e5 && y.abs() <= 1e5 {
                bounds[0] = bounds[0].min(x);
                bounds[1] = bounds[1].max(x);
                bounds[2] = bounds[2].min(y);
                bounds[3] = bounds[3].max(y);
            }
        };
        for (i, nd) in self.doc.nodes.iter().enumerate() {
            if self.doc.is_hidden_node(i)
                || matches!(nd.kind.as_str(), "exprScalar" | "conicEccentricity")
            {
                continue;
            }
            let [status, x, y, u, v] = self.value(i);
            if status != 0. {
                continue;
            }
            if is_circle_kind(&nd.kind) {
                expand(&mut bounds, x - u, y - u);
                expand(&mut bounds, x + u, y + u);
            } else if is_poly_kind(&nd.kind)
                || is_chain_kind(&nd.kind)
                || is_arc_kind(&nd.kind)
                || is_conic_kind(&nd.kind)
                || nd.kind == "locus"
            {
                for q in self.world.path(i).chunks_exact(2) {
                    expand(&mut bounds, q[0], q[1]);
                }
            } else if is_finite_line_kind(&nd.kind) {
                expand(&mut bounds, x, y);
                expand(&mut bounds, u, v);
            } else {
                expand(&mut bounds, x, y);
            }
        }
        if bounds[0] > bounds[1] || bounds[2] > bounds[3] {
            for i in 0..self.doc.curves.len() {
                if self.doc.is_hidden_curve(i) {
                    continue;
                }
                for q in self.world.plot(i, &fallback, 32., false).chunks_exact(2) {
                    expand(&mut bounds, q[0], q[1]);
                }
            }
        }
        let [min_x, max_x, min_y, max_y] = bounds;
        if min_x > max_x || min_y > max_y {
            return [-6., 4., 6., -4.];
        }
        let mut span_x = (max_x - min_x).max(2.) * 1.36;
        let mut span_y = (max_y - min_y).max(2.) * 1.36;
        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;
        let asp = if aspect.is_finite() && aspect > 0.1 {
            aspect
        } else {
            1.5
        };
        if span_x / span_y < asp {
            span_x = span_y * asp;
        } else {
            span_y = span_x / asp;
        }
        [cx - span_x * 0.5, cy + span_y * 0.5, cx + span_x * 0.5, cy - span_y * 0.5]
    }

    pub fn add_command_items(
        &mut self,
        nodes: Vec<(Node, Option<String>)>,
        curve: Option<(String, Option<String>)>,
        param: Option<(String, f64)>,
    ) -> Result<()> {
        let mut d = self.document().clone();
        if !nodes.is_empty() || curve.as_ref().is_some_and(|(_, n)| n.is_some()) {
            d.ensure_names();
        }
        if let Some((name, val)) = param {
            let key = name.to_ascii_lowercase();
            d.params.insert(key.clone(), val);
            if !d.sliders.contains(&key) {
                d.sliders.push(key.clone());
            }
            let cur = d.range(&key);
            if val < cur[0] || val > cur[1] {
                let span = (val.abs() * 1.5).max(10.).ceil();
                d.ranges.insert(key, [-span, span, cur[2]]);
            }
        }
        if let Some((expr, label)) = curve {
            d.curves.push(expr);
            let id = Self::next_id_for(&d, &mut self.next);
            d.functions.push(id);
            if let Some(lbl) = label.filter(|s| !s.is_empty()) {
                d.ensure_names();
                let (ns, cs) = d.names.as_ref().unwrap();
                if ns.iter().chain(cs.iter()).any(|n| n == &lbl) {
                    return Err("duplicate_name");
                }
                let (_, cs_mut) = d.names.as_mut().unwrap();
                cs_mut.push(lbl);
            }
        }
        for (node, label) in nodes {
            let idx = self.push_node(&mut d, node);
            if let Some(lbl) = label.filter(|s| !s.is_empty()) {
                d.ensure_names();
                let (ns, cs) = d.names.as_ref().unwrap();
                if ns.iter().chain(cs.iter()).any(|n| n == &lbl) {
                    return Err("duplicate_name");
                }
                let (ns_mut, _) = d.names.as_mut().unwrap();
                if idx < ns_mut.len() {
                    ns_mut[idx] = lbl;
                } else {
                    ns_mut.push(lbl);
                }
            }
        }
        d.extend_names();
        self.replace(d)
    }

    pub fn animate_slider(&mut self, seconds: f64) -> Result<f64> {
        if !seconds.is_finite() || seconds < 0. {
            return Err("time");
        }
        let (name, _, start) = self.sliding.as_ref().ok_or("inactive")?;
        let [lo, hi, _] = self.doc.range(name);
        self.slide(self.world.phase(*start, seconds / 1.5, lo, hi, false))
    }

    pub fn begin_slider(&mut self, index: usize) -> Result<()> {
        if self.is_busy() {
            return Err("busy");
        }
        let name = self.sliders().into_iter().nth(index).ok_or("index")?;
        let value = self.world.get_param(&name);
        self.sliding = Some((name, self.rows(), value));
        Ok(())
    }

    pub fn slide(&mut self, wanted: f64) -> Result<f64> {
        let (name, rows, _) = self.sliding.as_mut().ok_or("inactive")?;
        let [lo, hi, step] = self.doc.range(name);
        if !wanted.is_finite() {
            return Err("number");
        }
        let value = (lo + ((wanted.clamp(lo, hi) - lo) / step).round() * step).clamp(lo, hi);
        if value == self.world.get_param(name) {
            return Ok(value);
        }
        let i = self.world.set_param(name, value);
        if i < 0 {
            return Err("param");
        }
        if i < 3 {
            rows[i as usize] = value;
        }
        self.world.batch(rows);
        Ok(value)
    }

    pub fn end_slider(&mut self, commit: bool) -> Result<()> {
        let (name, mut rows, old) = self.sliding.take().ok_or("inactive")?;
        let new = self.world.get_param(&name);
        if !commit {
            let i = self.world.set_param(&name, old);
            if (0..3).contains(&i) {
                rows[i as usize] = old
            }
            self.world.batch(&rows);
        } else if new != old {
            self.push_undo(self.doc.clone());
            Arc::make_mut(&mut self.doc).params.insert(name, new);
        }
        Ok(())
    }

    // Resolve the group once per gesture. The saved document remains the baseline
    // even when the thumb toggles several times during the same drag.
    pub fn prepare_scale(&mut self, polygon: usize) -> Result<()> {
        let handle = self.dragged_node().ok_or("idle")?;
        let shape = self.doc.nodes.get(polygon).ok_or("polygon")?;
        if !is_poly_kind(&shape.kind) || self.scaling { return Err("polygon"); }
        let ids: Vec<_> = shape.nums.iter().map(|&v| v as usize).collect();
        if !ids.contains(&handle) || ids.iter().any(|&i| self.doc.nodes[i].kind != "point") {
            return Err("fixed");
        }
        self.scale_vertices = ids;
        Ok(())
    }

    pub fn preview_scale(&mut self, x: f64, y: f64) -> Result<()> {
        let (handle, rows, _) = self.drag.as_mut().ok_or("idle")?;
        let ids = &self.scale_vertices;
        if ids.is_empty() { return Err("polygon"); }
        let xy = |i: usize| {
            let v = &self.doc.nodes[i].nums;
            P(v[0], v[1])
        };
        let center = ids.iter().fold(P(0., 0.), |sum, &i| sum + xy(i)) * (1. / ids.len() as f64);
        let radius = (xy(*handle) - center).len();
        if radius < 1e-10 { return Err("degenerate"); }
        let factor = ((P(x, y) - center).len() / radius).max(0.001);
        let scaled = |i| center + (xy(i) - center) * factor;
        for &i in ids {
            let P(u, v) = scaled(i);
            if !(u.abs() <= 1e9 && v.abs() <= 1e9) { return Err("number"); }
        }
        for &i in ids {
            let P(u, v) = scaled(i);
            rows[4 + 4*i] = u;
            rows[5 + 4*i] = v;
        }
        self.scaling = true;
        self.world.batch(rows);
        Ok(())
    }

    pub fn preview_drag(&mut self, x: f64, y: f64, r: f64) -> Result<()> {
        self.preview_drag_with(x,y,r,|_,t|t)
    }

    pub fn preview_drag_with(&mut self,x:f64,y:f64,r:f64,snap:impl FnOnce(usize,f64)->f64)->Result<()> {
        let (i, rows, note_pos) = self.drag.as_mut().ok_or("idle")?;
        if ![x, y, r].iter().all(|v| v.is_finite() && v.abs() <= 1e9) || r <= 0. {
            return Err("number");
        }
        if let Some(pos) = note_pos {
            *pos = [x, y];
            self.world.define(*i, "noteText", &[x, y], 0);
            self.world.batch(rows);
            return Ok(());
        }
        if self.scaling {
            for &j in &self.scale_vertices {
                rows[4+4*j..6+4*j].copy_from_slice(&self.doc.nodes[j].nums[..2]);
            }
            self.scaling = false;
        }
        let offset = 3 + 4 * *i;
        let row = &mut rows[offset..offset + 4];
        if row[0] == 1. {
            row[1] = x;
            row[2] = y;
        } else {
            let curve = row[0] == 10.;
            let edge = if curve { -1. } else { row[2] };
            let q = if curve {
                self.world.project(row[1] as usize, true, x, y, r)
            } else {
                self.world.projection(row[1] as usize, edge, x, y)
            };
            let t = *q
                .first()
                .filter(|t| t.is_finite() && t.abs() <= 1e9)
                .ok_or("projection")?;
            if curve { row[2]=t; } else { row[3]=snap(*i,t); }
        }
        self.world.batch(rows);
        Ok(())
    }

    pub fn end_drag(&mut self, commit: bool) -> Result<()> {
        let (i, mut rows, note_pos) = self.drag.take().ok_or("idle")?;
        let group = std::mem::take(&mut self.scale_vertices);
        if std::mem::take(&mut self.scaling) {
            if !commit {
                self.world.batch(&self.rows());
            } else if group.iter().any(|&j| rows[4+4*j..6+4*j] != self.doc.nodes[j].nums[..2]) {
                self.push_undo(self.doc.clone());
                for j in group {
                    Arc::make_mut(&mut self.doc).nodes[j].nums[..2].copy_from_slice(&rows[4+4*j..6+4*j]);
                }
            }
            return Ok(());
        }
        if let Some(pos) = note_pos {
            let old = [self.doc.nodes[i].nums[0], self.doc.nodes[i].nums[1]];
            if !commit {
                self.world.define(i, "noteText", &old, 0);
                self.world.batch(&rows);
            } else if pos != old {
                self.push_undo(self.doc.clone());
                Arc::make_mut(&mut self.doc).nodes[i].nums[0] = pos[0];
                Arc::make_mut(&mut self.doc).nodes[i].nums[1] = pos[1];
            }
            return Ok(());
        }
        let offset = 3 + 4 * i;
        let row = &mut rows[offset..offset + 4];
        let orig = self.doc.nodes[i].world_row();
        if !commit {
            row.copy_from_slice(&orig);
            self.world.batch(&rows);
        } else if row != orig {
            self.push_undo(self.doc.clone());
            match self.doc.nodes[i].kind.as_str() {
                "point" => {
                    Arc::make_mut(&mut self.doc).nodes[i].nums[0] = row[1];
                    Arc::make_mut(&mut self.doc).nodes[i].nums[1] = row[2];
                }
                "curvePoint" => {
                    Arc::make_mut(&mut self.doc).nodes[i].nums[1] = row[2];
                }
                "glider" => {
                    Arc::make_mut(&mut self.doc).nodes[i].nums[2] = row[3];
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn move_point(&mut self, i: usize, x: f64, y: f64, r: f64, detach: bool) -> Result<()> {
        let mut d = self.document().clone();
        let nd = d.nodes.get_mut(i).ok_or("index")?;
        match nd.kind.as_str() {
            "glider" | "curvePoint" if detach => {
                let v = self.value(i);
                *nd = Node::basic(1, v[1], v[2], 0.);
            }
            "point" => {
                *nd = Node::basic(1, x, y, 0.);
            }
            "glider" => {
                let p = self.world.projection(nd.nums[0] as usize, nd.nums[1], x, y);
                nd.nums[2] = *p.first().ok_or("undefined")?;
            }
            "curvePoint" => {
                let p = self.world.project(nd.nums[0] as usize, true, x, y, r);
                nd.nums[1] = *p.first().ok_or("undefined")?;
            }
            _ => return Err("fixed"),
        }
        d.extend_names();
        self.replace(d)
    }
}

fn remap_doc_metadata(d: &mut Document, map: &BTreeMap<usize, usize>, removed_curve: Option<usize>) {
    if let Some((nodes, curves)) = &mut d.names {
        let mut new_names = vec![String::new(); map.len()];
        for (&src, &dst) in map {
            if src < nodes.len() && dst < new_names.len() {
                new_names[dst] = nodes[src].clone();
            }
        }
        *nodes = new_names;
        if let Some(ci) = removed_curve {
            if ci < curves.len() {
                curves.remove(ci);
            }
        }
    }
    fn remap_map<T: Clone>(src: &BTreeMap<String, T>, map: &BTreeMap<usize, usize>, removed_curve: Option<usize>, nodes_only: bool) -> BTreeMap<String, T> {
        let mut out = BTreeMap::new();
        for (key, val) in src {
            if let Some(rest) = key.strip_prefix('f') {
                if nodes_only {
                    continue;
                }
                if let Ok(i) = rest.parse::<usize>() {
                    if removed_curve != Some(i) {
                        let ni = removed_curve.map_or(i, |ci| if i > ci { i - 1 } else { i });
                        out.insert(format!("f{ni}"), val.clone());
                    }
                }
            } else if let Some(rest) = key.strip_prefix('n') {
                if let Ok(i) = rest.parse::<usize>() {
                    if let Some(&dst) = map.get(&i) {
                        out.insert(format!("n{dst}"), val.clone());
                    }
                }
            }
        }
        out
    }
    d.styles = remap_map(&d.styles, map, removed_curve, false);
    d.mark_overrides = remap_map(&d.mark_overrides, map, removed_curve, false);
    d.compass_overrides = remap_map(&d.compass_overrides, map, removed_curve, false);
    d.label_modes = remap_map(&d.label_modes, map, removed_curve, false);
    d.label_offsets = remap_map(&d.label_offsets, map, removed_curve, false);
    d.eq_forms = remap_map(&d.eq_forms, map, removed_curve, true);
}

fn dist_to_segment(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let dx = bx - ax;
    let dy = by - ay;
    let len2 = dx * dx + dy * dy;
    if len2 < 1e-18 {
        return (px - ax).hypot(py - ay);
    }
    let t = (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0., 1.);
    (px - (ax + t * dx)).hypot(py - (ay + t * dy))
}

fn point_in_poly(px: f64, py: f64, pts: &[P]) -> bool {
    if pts.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (xi, yi) = (pts[i].0, pts[i].1);
        let (xj, yj) = (pts[j].0, pts[j].1);
        if ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}
