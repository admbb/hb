use super::SFBytesResult;
use std::sync::{Arc, Mutex};
mod hover;
use crate::json::{parse, JsonValue as J};
use smapimath_core::{
    board::{
        is_arc_kind, is_chain_kind, is_circle_kind, is_conic_kind, is_finite_line_kind,
        is_fit_kind, is_line_kind, is_point_kind, is_poly_kind, node_pattern, parent_count, Board,
        Document, Node, Pick, Style, Target,
    },
    command::{command_catalog_json, parse_command},
    scene::{
        auto_split_beats, compute_formal_ref_counts, cross_beat_delete_guard,
        delete_guard_affected, resolve_director_with_anchors,
    },
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    sync::atomic::{AtomicU64, Ordering},
};

const LIMIT: usize = 2 * 1024 * 1024;
const BASE: &str = r#"{"format":"sfgraph","smParallel":1,"version":1,"mode":"graphing","axes":true,"params":{"a":1,"b":1,"c":0,"d":1,"k":1,"m":1,"n":1,"r":1}}"#;
const DEFAULT_CURVE_COLORS: [[f32; 3]; 5] = [
    [0.145, 0.388, 0.922], // #2563eb
    [0.882, 0.114, 0.282], // #e11d48
    [0.051, 0.580, 0.533], // #0d9488
    [0.486, 0.227, 0.929], // #7c3aed
    [0.851, 0.467, 0.024], // #d97706
];

#[derive(Clone, Default)]
struct DraftPreview {
    tool: String,
    anchors: Vec<[f64; 2]>,
    cursor: Option<[f64; 2]>,
    stroke: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, Default)]
struct FuncViewportSpec {
    open: bool,
    expr: String,
    title: String,
    compares: Vec<String>,
    deriv_order: usize,
    trace_mode: bool,
}

#[derive(Clone, Debug, Default)]
struct PinnedFormula {
    sketch: bool,
    temporary: bool,
    id: String,
    expr: String,
    x: f64,
    y: f64,
    scale: String, // "M" | "L" | "XL"
    show_exact: bool,
    param_vals: BTreeMap<String, f64>,
}

#[derive(Clone, Debug, Default)]
struct DirectorBeat {
    geometry: Option<J>,
    sketch_visibility: Option<String>,
    id: String,
    title: String,
    callout: String,
    focus: Vec<String>,
    muted: Vec<String>,
    dismiss: Vec<String>,
    params: BTreeMap<String, f64>,
    glider_ts: BTreeMap<String, f64>,
    formula_params: BTreeMap<String, BTreeMap<String, f64>>,
    pinned_formula_ids: Option<Vec<String>>,
    func_viewport: Option<FuncViewportSpec>,
    auto_dismiss_next: Vec<String>,
}

#[path = "history.rs"]
mod history;
#[path = "measurements.rs"]
mod measurements;
#[derive(Default)]
struct SceneMemo {
    cache: RefCell<Option<DerivedSceneCache>>,
    #[cfg(test)]
    builds: std::cell::Cell<usize>,
}

struct DerivedSceneCache {
    key: (u64, bool, bool, usize),
    parents: Vec<Vec<usize>>,
    is_constr: Vec<bool>,
    points: Vec<bool>,
    formal_refs: Vec<u32>,
    sketch: Vec<bool>,
    states: BTreeMap<String, u8>,
    effective: Vec<i32>,
    names: Vec<String>,
    only_current: std::collections::BTreeSet<String>,
}

struct Session {
    derived: SceneMemo,
    measurements: measurements::Measurements,
    history: history::History,
    reveal: f64,
    peeking: bool,
    ink: BTreeMap<String,Arc<str>>,
    highlight: BTreeMap<String,[f32;3]>,
    geometry: Option<J>,
    board: Board,
    rev: u64,
    view: [f64; 4],
    fixed_view: bool,
    orbit: bool,
    trail: VecDeque<[f64; 2]>,
    selected: Option<String>,
    draft: Option<DraftPreview>,
    table_overlay: Option<(Vec<[f64; 2]>, [f32; 3])>,
    // m10: sketch/construction layer + director mode
    layers: BTreeMap<String, String>,
    draw_layer: String,
    construction_vis: String,
    director_enabled: bool,
    director_mode: String, // "off" | "author" | "present"
    only_this_beat: bool,
    director_auto_dimming: bool,
    director_beat: usize,
    director_beats: Arc<Vec<DirectorBeat>>,
    // m11: analytic & symbolic options
    exact_labels: bool,
    dual_view: bool,
    dual_view_curve: usize,
    deriv_order: usize,
    continuity_tracking: bool,
    // m14: SSOT frameless pinned formulas & dirty beat tracking
    pinned_formulas: Vec<PinnedFormula>,
    director_dirty: bool,
}

// Frame counts are signed so a negative result requests a larger buffer.
fn frame_count(count: usize, capacity: usize) -> i32 {
    let n = i32::try_from(count).unwrap_or(i32::MAX);
    if count > capacity { -n } else { n }
}

static NEXT: AtomicU64 = AtomicU64::new(1);
static LIVE: Mutex<BTreeMap<u64, Arc<Mutex<Session>>>> = Mutex::new(BTreeMap::new());
thread_local! {
    // A synchronous visitor may call back into the ABI. Fail at the panic boundary
    // instead of attempting to lock a session recursively.
    static IN_SESSION: RefCell<()> = const { RefCell::new(()) };
}

fn access<T: Default>(h: u64, f: impl FnOnce(&mut Session) -> T) -> T {
    let session = LIVE.lock().unwrap_or_else(|e| e.into_inner()).get(&h).cloned();
    let Some(session) = session else { return T::default() };
    IN_SESSION.with(|active| {
        let _guard = active.borrow_mut();
        let mut s = session.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut s)
    })
}

fn owned_bytes(bytes: Vec<u8>) -> SFBytesResult {
    let data = bytes.into_boxed_slice();
    let len = data.len();
    let ptr = if len == 0 {
        std::ptr::null_mut()
    } else {
        Box::into_raw(data).cast()
    };
    SFBytesResult { ptr, len }
}

fn json_vec(v: J) -> Vec<u8> {
    v.to_json_string().into_bytes()
}

fn ok_vec(mut map: BTreeMap<String, J>) -> Vec<u8> {
    map.insert("ok".into(), J::Bool(true));
    json_vec(J::Object(map))
}

fn err_vec(msg: &str) -> Vec<u8> {
    json_vec(J::Object(BTreeMap::from([
        ("ok".into(), J::Bool(false)),
        ("error".into(), J::String(msg.into())),
    ])))
}

fn err_json(msg: &str) -> SFBytesResult {
    owned_bytes(err_vec(msg))
}

#[no_mangle]
pub extern "C" fn sf_math_abi_version() -> u32 {
    crate::boundary(Default::default(), || {
        1
    })
}

#[no_mangle]
pub extern "C" fn sf_math_create() -> u64 {
    crate::boundary(Default::default(), || create_impl())
}

fn create_impl() -> u64 {
    #[allow(deprecated)]
    let Ok(h) = NEXT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1)) else {
        return 0;
    };
    LIVE.lock().unwrap_or_else(|e| e.into_inner()).insert(
            h,
            Arc::new(Mutex::new(Session {
                board: Board::with_external_history(),
                rev: 1,
                fixed_view: false,
                orbit: false,
                trail: VecDeque::new(),
                view: [-6., 4., 6., -4.],
                selected: None,
                draft: None,
                table_overlay: None,
                layers: BTreeMap::new(),
                draw_layer: "formal".into(),
                construction_vis: "visible".into(),
                director_enabled: false,
                director_mode: "off".into(),
                only_this_beat: false,
                director_auto_dimming: true,
                director_beat: 0,
                geometry: None,
                director_beats: Default::default(),
                derived: Default::default(),
                exact_labels: false,
                dual_view: false,
                dual_view_curve: 0,
                deriv_order: 1,
                continuity_tracking: true,
                pinned_formulas: Vec::new(),
                director_dirty: false,
                measurements: Default::default(), history: Default::default(), reveal:1., peeking:false, ink: Default::default(), highlight: Default::default(),
            })),
        );
    h
}

#[no_mangle]
pub extern "C" fn sf_math_destroy(h: u64) {
    crate::boundary(Default::default(), || {
        let _removed = LIVE.lock().unwrap_or_else(|e| e.into_inner()).remove(&h);
    })
}

#[no_mangle]
pub extern "C" fn sf_math_revision(h: u64) -> u64 {
    crate::boundary(Default::default(), || {
        access(h, |s| s.rev)
    })
}

fn strings(j: &J) -> Option<Vec<String>> {
    j.as_array()?
        .iter()
        .map(|v| Some(v.as_str()?.into()))
        .collect()
}

fn decode_node(arr: &[J]) -> Option<Node> {
    let kind = arr.first()?.as_str()?;
    let rest = &arr[1..];
    match kind {
        "noteText" => {
            if rest.len() != 3 {
                return None;
            }
            Some(Node::note(
                rest[0].as_f64()?,
                rest[1].as_f64()?,
                rest[2].as_str()?,
            ))
        }
        "pen" => {
            if rest.len() != 1 {
                return None;
            }
            let pts = rest[0]
                .as_array()?
                .iter()
                .map(|p| {
                    let pair = p.as_array()?;
                    if pair.len() != 2 {
                        return None;
                    }
                    Some([pair[0].as_f64()?, pair[1].as_f64()?])
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Node::pen(pts))
        }
        "point" => {
            if rest.len() != 2 {
                return None;
            }
            Some(Node::new(
                "point",
                vec![rest[0].as_f64()?, rest[1].as_f64()?],
            ))
        }
        "exprPoint" => {
            if rest.len() != 2 {
                return None;
            }
            Some(Node::with_exprs(
                "exprPoint",
                vec![],
                vec![rest[0].as_str()?.into(), rest[1].as_str()?.into()],
            ))
        }
        "exprLine" | "exprCircle" => {
            if rest.len() != 3 {
                return None;
            }
            Some(Node::with_exprs(
                kind,
                vec![],
                vec![
                    rest[0].as_str()?.into(),
                    rest[1].as_str()?.into(),
                    rest[2].as_str()?.into(),
                ],
            ))
        }
        "exprScalar" => {
            if rest.len() != 1 {
                return None;
            }
            Some(Node::with_exprs(
                "exprScalar",
                vec![],
                vec![rest[0].as_str()?.into()],
            ))
        }
        "dynTangent" => {
            if rest.len() != 2 {
                return None;
            }
            Some(Node::with_exprs(
                "dynTangent",
                vec![rest[0].as_f64()?],
                vec![rest[1].as_str()?.into()],
            ))
        }
        "dynArea" => {
            if rest.len() != 3 {
                return None;
            }
            Some(Node::with_exprs(
                "dynArea",
                vec![rest[0].as_f64()?],
                vec![rest[1].as_str()?.into(), rest[2].as_str()?.into()],
            ))
        }
        "areaBetween" => {
            if rest.len() != 4 {
                return None;
            }
            Some(Node::with_exprs(
                "areaBetween",
                vec![rest[0].as_f64()?, rest[1].as_f64()?],
                vec![rest[2].as_str()?.into(), rest[3].as_str()?.into()],
            ))
        }
        _ => {
            let pat = node_pattern(kind)?;
            if rest.len() != pat.len() {
                return None;
            }
            let nums = rest.iter().map(J::as_f64).collect::<Option<Vec<_>>>()?;
            Some(Node::new(kind, nums))
        }
    }
}

fn encode_node(node: &Node) -> J {
    let mut a = Vec::with_capacity(1 + node.nums.len() + node.exprs.len());
    a.push(J::String(node.kind.clone()));
    match node.kind.as_str() {
        "noteText" => {
            a.push(J::Number(node.nums.first().copied().unwrap_or(0.)));
            a.push(J::Number(node.nums.get(1).copied().unwrap_or(0.)));
            a.push(J::String(node.exprs.first().cloned().unwrap_or_default()));
        }
        "pen" => {
            a.push(J::Array(
                node.stroke
                    .iter()
                    .map(|p| J::Array(vec![J::Number(p[0]), J::Number(p[1])]))
                    .collect(),
            ));
        }
        _ => {
            for &n in &node.nums {
                a.push(J::Number(n));
            }
            for e in &node.exprs {
                a.push(J::String(e.clone()));
            }
        }
    }
    J::Array(a)
}

fn decode(text: &str) -> Option<(Document, [f64; 4])> {
    if text.len() > LIMIT {
        return None;
    }
    let j = parse(text).ok()?;
    let base = parse(BASE).ok()?;
    for (k, v) in j.as_object()? {
        if !matches!(
            k.as_str(),
            "mode"
                | "curves"
                | "grid"
                | "snapGrid"
                | "angleUnit"
                | "axes"
                | "nodes"
                | "smIds"
                | "autoMark" | "compassMode" | "markOverrides" | "compassOverrides"
                | "smParallel"
                | "box"
                | "version"
                | "names"
                | "ranges"
                | "sliders"
                | "styles"
                | "labelModes"
                | "labelOffsets"
                | "eqForms"
                | "layers"
                | "constructionVis"
                | "director"
                | "freeGeometry"
                | "pinnedFormulas"
                | "exactLabels"
                | "params"
                | "format"
        ) && base.get(k) != Some(v)
        {
            return None;
        }
    }
    if j.get("format") != base.get("format") {
        return None;
    }
    let mode = j.get("mode")?.as_str()?;
    if !matches!(mode, "graphing" | "geometry") {
        return None;
    }
    if !matches!(j.get("version")?.as_i64()?, 1 | 2) {
        return None;
    }
    let mut view = [0.; 4];
    let bounds = j.get("box")?.as_array()?;
    if bounds.len() != 4 {
        return None;
    }
    for (a, v) in view.iter_mut().zip(bounds) {
        *a = v.as_f64()?;
        if !a.is_finite() || a.abs() > 1e7 {
            return None;
        }
    }
    if view[2] - view[0] < 1e-6 || view[1] - view[3] < 1e-6 {
        return None;
    }
    let mut d = Document {
        auto_mark:j.get("autoMark").and_then(J::as_bool).unwrap_or(true),
        compass_mode:j.get("compassMode").and_then(J::as_i64).unwrap_or(0).clamp(0,2) as u8,
        mode: mode.into(),
        curves: strings(j.get("curves")?)?,
        hide_axes: !j.get("axes")?.as_bool()?,
        sm_parallel: true,
        version_two: j.get("version")?.as_i64()? == 2,
        ..Default::default()
    };
    if let Some(v) = j.get("grid") {
        d.grid = Some(v.as_bool()?);
    }
    if let Some(v) = j.get("snapGrid") {
        d.snap_grid = Some(v.as_bool()?);
    }
    if let Some(v) = j.get("angleUnit") {
        d.angle_deg = Some(match v.as_str()? {
            "deg" => true,
            "rad" => false,
            _ => return None,
        });
    }
    let nodes = j.get("nodes")?.as_array()?;
    if nodes.len() > 4096 || d.curves.len() > 256 {
        return None;
    }
    for node in nodes {
        d.nodes.push(decode_node(node.as_array()?)?);
    }
    // Older files use a different parameterization for parallel-line gliders.
    if j.get("smParallel").is_none()
        && d.nodes.iter().any(|n| {
            n.kind == "glider"
                && n.nums
                    .first()
                    .and_then(|&p| d.nodes.get(p as usize))
                    .is_some_and(|p| p.kind == "parallel")
        })
    {
        return None;
    }
    if let Some(ids) = j.get("smIds") {
        if ids.as_object()?.len() != 2 {
            return None;
        }
        d.ids = strings(ids.get("n")?)?;
        d.functions = strings(ids.get("f")?)?;
    } else {
        d.ids = (0..nodes.len()).map(|i| format!("n{i}")).collect();
        d.functions = (0..d.curves.len()).map(|i| format!("f{i}")).collect();
    }
    for (key, value) in j.get("params")?.as_object()? {
        d.params.insert(key.clone(), value.as_f64()?);
    }
    if let Some(sliders) = j.get("sliders") {
        d.sliders = strings(sliders)?;
    }
    if let Some(ranges) = j.get("ranges") {
        for (key, value) in ranges.as_object()? {
            let [a, b, c] = value.as_array()? else {
                return None;
            };
            d.ranges
                .insert(key.clone(), [a.as_f64()?, b.as_f64()?, c.as_f64()?]);
        }
    }
    for (name,is_mark) in [("markOverrides",true),("compassOverrides",false)] {
        if let Some(entries)=j.get(name) {
            for (key,v) in entries.as_object()? {
                let i=key.strip_prefix('n')?.parse::<usize>().ok()?;
                if i>=d.nodes.len(){return None}
                if is_mark {d.mark_overrides.insert(key.clone(),v.as_bool()?);}
                else {d.compass_overrides.insert(key.clone(),v.as_i64()?.clamp(0,2) as u8);}
            }
        }
    }
    if let Some(styles) = j.get("styles") {
        for (key, value) in styles.as_object()? {
            let a = value.as_array()?;
            if !matches!(a.len(), 2 | 4 | 5 | 6) {
                return None;
            }
            let hidden = if a.len() >= 4 { a[2].as_bool()? } else { false };
            let hide_label = if a.len() >= 4 { a[3].as_bool()? } else { false };
            let dash = if a.len() >= 5 {
                u8::try_from(a[4].as_i64()?).ok()?
            } else {
                0
            };
            let fill_opacity = if a.len() == 6 {
                Some(a[5].as_f64()?)
            } else {
                None
            };
            d.styles.insert(
                key.clone(),
                Style {
                    color: a[0].as_str()?.into(),
                    width: u8::try_from(a[1].as_i64()?).ok()?,
                    hidden,
                    hide_label,
                    dash,
                    fill_opacity,
                    len: a.len(),
                },
            );
        }
    }
    if let Some(modes) = j.get("labelModes") {
        for (key, value) in modes.as_object()? {
            d.label_modes
                .insert(key.clone(), u8::try_from(value.as_i64()?).ok()?);
        }
    }
    if let Some(offsets) = j.get("labelOffsets") {
        for (key, value) in offsets.as_object()? {
            let [dx, dy] = value.as_array()? else {
                return None;
            };
            d.label_offsets
                .insert(key.clone(), [dx.as_f64()?, dy.as_f64()?]);
        }
    }
    if let Some(eqs) = j.get("eqForms") {
        for (key, value) in eqs.as_object()? {
            d.eq_forms
                .insert(key.clone(), u8::try_from(value.as_i64()?).ok()?);
        }
    }
    if let Some(names) = j.get("names") {
        if names.as_object()?.len() != 2 {
            return None;
        }
        d.names = Some((strings(names.get("n")?)?, strings(names.get("f")?)?));
    }
    Some((d, view))
}

fn encode(s: &Session) -> Option<Vec<u8>> {
    let J::Object(mut map) = parse(BASE).ok()? else {
        return None;
    };
    let d = s.board.document();
    if !d.mark_overrides.is_empty() {
        map.insert("markOverrides".into(),J::Object(d.mark_overrides.iter().map(|(k,v)|(k.clone(),J::Bool(*v))).collect()));
    }
    if !d.compass_overrides.is_empty() {
        map.insert("compassOverrides".into(),J::Object(d.compass_overrides.iter().map(|(k,v)|(k.clone(),J::Number(*v as f64))).collect()));
    }
    if !d.auto_mark {map.insert("autoMark".into(),J::Bool(false));}
    if d.compass_mode!=0 {map.insert("compassMode".into(),J::Number(d.compass_mode as f64));}
    map.insert("mode".into(), J::String(d.mode.clone()));
    map.insert("axes".into(), J::Bool(!d.hide_axes));
    if let Some(on) = d.grid {
        map.insert("grid".into(), J::Bool(on));
    }
    if let Some(on) = d.snap_grid {
        map.insert("snapGrid".into(), J::Bool(on));
    }
    if let Some(deg) = d.angle_deg {
        map.insert(
            "angleUnit".into(),
            J::String(if deg { "deg" } else { "rad" }.into()),
        );
    }
    let list = |a: &[String]| J::Array(a.iter().cloned().map(J::String).collect());
    let J::Object(params) = map.get_mut("params")? else {
        return None;
    };
    for (key, value) in &d.params {
        params.insert(key.clone(), J::Number(*value));
    }
    if !d.sliders.is_empty() {
        map.insert("sliders".into(), list(&d.sliders));
    }
    if !d.ranges.is_empty() {
        map.insert(
            "ranges".into(),
            J::Object(
                d.ranges
                    .iter()
                    .map(|(k, r)| {
                        (
                            k.clone(),
                            J::Array(r.iter().copied().map(J::Number).collect()),
                        )
                    })
                    .collect(),
            ),
        );
    }
    if !d.styles.is_empty() {
        map.insert(
            "styles".into(),
            J::Object(
                d.styles
                    .iter()
                    .map(|(k, st)| {
                        let mut row = vec![
                            J::String(st.color.clone()),
                            J::Number(st.width as f64),
                            J::Bool(st.hidden),
                            J::Bool(st.hide_label),
                            J::Number(st.dash as f64),
                        ];
                        if let Some(op) = st.fill_opacity {
                            row.push(J::Number(op));
                            (k.clone(), J::Array(row))
                        } else {
                            let target_len = st.len.clamp(2, 5);
                            row.truncate(target_len);
                            (k.clone(), J::Array(row))
                        }
                    })
                    .collect(),
            ),
        );
    }
    if !d.label_modes.is_empty() {
        map.insert(
            "labelModes".into(),
            J::Object(
                d.label_modes
                    .iter()
                    .map(|(k, &v)| (k.clone(), J::Number(v as f64)))
                    .collect(),
            ),
        );
    }
    if !d.label_offsets.is_empty() {
        map.insert(
            "labelOffsets".into(),
            J::Object(
                d.label_offsets
                    .iter()
                    .map(|(k, v)| (k.clone(), J::Array(vec![J::Number(v[0]), J::Number(v[1])])))
                    .collect(),
            ),
        );
    }
    if !d.eq_forms.is_empty() {
        map.insert(
            "eqForms".into(),
            J::Object(
                d.eq_forms
                    .iter()
                    .map(|(k, &v)| (k.clone(), J::Number(v as f64)))
                    .collect(),
            ),
        );
    }
    if d.version_two {
        map.insert("version".into(), J::Number(2.));
    }
    if let Some((nodes, curves)) = &d.names {
        map.insert(
            "names".into(),
            J::Object(BTreeMap::from([
                ("n".into(), list(nodes)),
                ("f".into(), list(curves)),
            ])),
        );
    }
    if !s.ink.is_empty() {
        map.insert("beatInk".into(), J::Object(s.ink.iter().map(|(k,v)| (k.clone(),J::String(v.to_string()))).collect()));
    }
    if !s.layers.is_empty() {
        map.insert(
            "layers".into(),
            J::Object(
                s.layers
                    .iter()
                    .map(|(k, v)| (k.clone(), J::String(v.clone())))
                    .collect(),
            ),
        );
    }
    if s.construction_vis != "visible" {
        map.insert(
            "constructionVis".into(),
            J::String(s.construction_vis.clone()),
        );
    }
    if !s.director_beats.is_empty() {
        let beats_json = s
            .director_beats
            .iter()
            .map(encode_director_beat)
            .collect();
        map.insert(
            "director".into(),
            J::Object(BTreeMap::from([
                ("autoDimming".into(), J::Bool(s.director_auto_dimming)),
                ("lockViewport".into(), J::Bool(false)),
                ("beats".into(), J::Array(beats_json)),
            ])),
        );
    }
    if let Some(geometry) = linked_geometry(s) {
        map.insert("freeGeometry".into(), geometry);
    }
    if !s.pinned_formulas.is_empty() {
        map.insert(
            "pinnedFormulas".into(),
            J::Array(s.pinned_formulas.iter().map(encode_pinned_formula).collect()),
        );
    }
    if s.exact_labels {
        map.insert("exactLabels".into(), J::Bool(true));
    }
    map.insert("curves".into(), list(&d.curves));
    map.insert(
        "box".into(),
        J::Array(s.view.into_iter().map(J::Number).collect()),
    );
    map.insert(
        "smIds".into(),
        J::Object(BTreeMap::from([
            ("n".into(), list(&d.ids)),
            ("f".into(), list(&d.functions)),
        ])),
    );
    map.insert(
        "nodes".into(),
        J::Array(d.nodes.iter().map(encode_node).collect()),
    );
    let bytes = J::Object(map).to_json_string().into_bytes();
    (bytes.len() <= LIMIT).then_some(bytes)
}

#[no_mangle]
pub extern "C" fn sf_math_save(h: u64) -> SFBytesResult {
    crate::boundary(Default::default(), || {
        owned_bytes(access(h, |s| encode(s)).unwrap_or_default())
    })
}

#[no_mangle]
pub extern "C" fn sf_math_analysis(h: u64, slot: u32) -> SFBytesResult {
    crate::boundary(Default::default(), || analysis_impl(h, slot))
}

fn analysis_impl(h: u64, slot: u32) -> SFBytesResult {
    let data = access(h, |s| {
        let b = &s.board;
        let k = slot as usize;
        if k >= b.document().curves.len() {
            return Vec::new();
        }
        let mut lines = Vec::new();
        let derivative = b.world().symbolic_derivative(k, 1);
        if !derivative.is_empty() {
            lines.push(format!("f′(x) = {derivative}"));
        }
        let disc = b.world().discontinuities(k, s.view[0], s.view[2]);
        if !disc.is_empty() {
            let formatted: Vec<String> = disc
                .iter()
                .take(8)
                .map(|&d| {
                    let ex = b.world().format_exact(d);
                    if ex.is_empty() {
                        fmt_num(d)
                    } else {
                        ex
                    }
                })
                .collect();
            lines.push(format!("间断点  x = {}", formatted.join(", ")));
        }
        for (i, nd) in b.document().nodes.iter().enumerate() {
            if !matches!(
                nd.kind.as_str(),
                "root" | "extreme" | "tangent" | "area" | "dynTangent" | "dynArea"
            ) {
                continue;
            }
            if nd.nums.first().copied().unwrap_or(-1.) != k as f64 {
                continue;
            }
            if lines.len() >= 48 {
                lines.push("…".into());
                break;
            }
            let [status, x, y, _, _] = b.value(i);
            if status != 0. {
                lines.push("未定义或无解".into());
                continue;
            }
            match nd.kind.as_str() {
                "root" => {
                    let ex = b.world().format_exact(x);
                    if ex.is_empty() {
                        lines.push(format!("零点  x ≈ {x:.6}"))
                    } else {
                        lines.push(format!("零点  x = {ex} (≈ {x:.6})"))
                    }
                }
                "extreme" => {
                    let ep = b.world().format_exact_point(x, y);
                    if ep.is_empty() {
                        lines.push(format!("极值点  ({x:.6}, {y:.6})"))
                    } else {
                        lines.push(format!("极值点  {ep} (≈ {x:.4}, {y:.4})"))
                    }
                }
                "tangent" => {
                    let m = b.world().metric(i);
                    let c = y - m * x;
                    lines.push(format!("切线  y ≈ {m:.6}x {c:+.6}"));
                }
                "dynTangent" => {
                    let m = b.world().metric(i);
                    let c = y - m * x;
                    lines.push(format!("切线  y ≈ {m:.6}x {c:+.6}"));
                }
                "area" => lines.push(format!(
                    "∫ [{}, {}] ≈ {:.8}",
                    nd.nums[1],
                    nd.nums[2],
                    b.world().metric(i)
                )),
                "dynArea" => lines.push(format!("∫ [{x:.4}, {y:.4}] ≈ {:.8}", b.world().metric(i))),
                _ => {}
            }
        }
        lines.join("\n").into_bytes()
    });
    owned_bytes(data)
}

#[no_mangle]
pub extern "C" fn sf_math_sliders(h: u64) -> SFBytesResult {
    crate::boundary(Default::default(), || {
        owned_bytes(access(h, |s| {
            J::Array(
                s.board
                    .sliders()
                    .iter()
                    .map(|name| {
                        let mut row = vec![
                            J::String(name.clone()),
                            J::Number(s.board.world().get_param(name)),
                        ];
                        row.extend(s.board.document().range(name).into_iter().map(J::Number));
                        J::Array(row)
                    })
                    .collect(),
            )
            .to_json_string()
            .into_bytes()
        }))
    })
}

#[no_mangle]
pub extern "C" fn sf_math_tick(h: u64, rev: u64, seconds: f64) -> f64 {
    crate::boundary(f64::NAN, || {
        access(h, |s| {
            if s.rev == rev {
                if s.orbit {
                    let (i, t) = s.board.orbit(seconds).ok()?;
                    let [status, x, y, ..] = s.board.value(i);
                    if status != 0. {
                        return None;
                    }
                    if s.trail.len() >= 512 {
                        s.trail.pop_front();
                    }
                    s.trail.push_back([x, y]);
                    Some(t)
                } else {
                    s.board.animate_slider(seconds).ok()
                }
            } else {
                None
            }
        })
        .unwrap_or(f64::NAN)
    })
}

#[no_mangle]
pub unsafe extern "C" fn sf_math_object_value(h: u64, index: u32, out: *mut f64) -> i32 {
    crate::boundary(Default::default(), || {
        if out.is_null() || !out.is_aligned() {
            return 0;
        }
        access(h, |s| {
            if index as usize >= s.board.document().nodes.len() {
                return 0;
            }
            let row = s.board.value(index as usize);
            if row[0] != 0. {
                return 0;
            }
            std::ptr::copy_nonoverlapping(row.as_ptr().add(1), out, 4);
            1
        })
    })
}

#[no_mangle]
pub extern "C" fn sf_math_eval(h: u64, index: u32, x: f64) -> f64 {
    crate::boundary(f64::NAN, || {
        if !x.is_finite() {
            return f64::NAN;
        }
        access(h, |s| Some(s.board.world().eval(index as usize, x))).unwrap_or(f64::NAN)
    })
}

#[no_mangle]
pub unsafe extern "C" fn sf_math_apply(
    h: u64,
    rev: u64,
    op: u32,
    id: i32,
    x: f64,
    y: f64,
    u: f64,
    v: f64,
    r: f64,
    ptr: *const u8,
    len: u32,
) -> i32 {
    crate::boundary(-3, || apply_impl(h, rev, op, id, x, y, u, v, r, ptr, len))
}

unsafe fn apply_impl(
    h: u64,
    rev: u64,
    op: u32,
    id: i32,
    x: f64,
    y: f64,
    u: f64,
    v: f64,
    r: f64,
    ptr: *const u8,
    len: u32,
) -> i32 {
    if ![x, y, u, v, r]
        .iter()
        .all(|x| x.is_finite() && x.abs() <= 1e9)
        || r <= 0.
        || len as usize > LIMIT
        || len != 0 && ptr.is_null()
    {
        return -1;
    }
    let text = if len == 0 {
        ""
    } else {
        let Ok(t) = std::str::from_utf8(std::slice::from_raw_parts(ptr, len as usize)) else {
            return -1;
        };
        t
    };
    access(h, |s| {
        if s.rev != rev {
            return -2;
        }
        if matches!(op, 8 | 9) {
            return if s.restore_history(op == 9) { 1 } else { -3 };
        }
        if op==38 {s.reveal=x.clamp(0.,1.);return 1}
        // Fold motion is one undoable edit, even across many display-link ticks.
        if matches!(op,36|37) && id>=0 && !s.orbit {
            let first = s.history.pending.is_none().then(||s.checkpoint());
            if !s.board.set_fold(id as usize,x) {return -3}
            if let Some(old)=first {s.history.pending=Some(old)}
            if op==37 {
                if let Some(old)=s.history.pending.take(){s.history.push(old)}
            }
            s.rev+=1;
            return 1;
        }
        if op == 43 && id >= 0 {
            let i = id as usize;
            let Some(shape) = s.board.document().nodes.get(i) else { return -3 };
            if !is_poly_kind(&shape.kind) || !interactive(s, "n", i, false)
                || shape.nums.iter().any(|&j| !interactive(s, "n", j as usize, false)) { return -3; }
            return if s.board.prepare_scale(i).is_ok() { 1 } else { -3 };
        }
        if op == 44 {
            let b = &mut s.board;
            if !b.dragged_node().is_some_and(|i| b.circle_driver(i)) { return -3; }
            s.measurements.badge = 0;
            return if b.preview_drag_with(x,y,r,|_,t| (t*24.).round()/24.).is_ok() { 1 } else { -3 };
        }
        if op == 42 {
            return if s.board.preview_scale(x,y).is_ok() { 1 } else { -3 };
        }
        if op == 16 {
            s.measurements.badge=0;
            if let Some(i) = s.board.point_at(x,y,r) {
                if !interactive(s, "n", i, false) { return -3; }
            }
        }
        let checkpoint = match op {
            17 | 19 | 25 | 27 | 28 | 34 | 11 => None,
            18 | 26 | 33 => s.history.pending.take(),
            _ => Some(s.checkpoint()),
        };
        let before = (s.board.document().nodes.len(), s.board.document().curves.len());
        let b = &mut s.board;
        if s.orbit && !matches!(op, 33 | 34) {
            return -3;
        }
        let res = match op {
            31 if x >= 0. && x.fract() == 0. && id >= 0 => b.add_locus(x as usize, id as usize),
            32 if id >= 0 => {
                if b.begin_orbit(id as usize).is_err() {
                    return -3;
                }
                s.history.pending = checkpoint;
                s.orbit = true;
                s.trail.clear();
                return 1;
            }
            33 if s.orbit => {
                s.orbit = false;
                b.end_drag(true)
            }
            34 => {
                s.trail.clear();
                return 1;
            }
            36..=38 => b.construct((op - 30) as usize, [x, y, u, v], r),
            39..=41 => b.toggle_display((op - 39) as usize),
            1..=5 | 14 | 15 => b.construct(op as usize, [x, y, u, v], r),
            6 | 7 => {
                let Some(i) = b.point_at(x, y, r) else {
                    return -3;
                };
                b.move_point(i, u, v, r, op == 7)
            }
            16 => return if b.begin_drag(x, y, r).is_ok() { s.history.pending = checkpoint; 1 } else { -3 },
            17 => {
                return if b.preview_drag_with(x, y, r, |i,t|s.measurements.snap(i,t)).is_ok() {
                    1
                } else {
                    -3
                }
            }
            18 => {
                let res = b.end_drag(true);
                if res.is_ok() && s.director_enabled && !s.director_beats.is_empty() {
                    s.director_dirty = true;
                }
                res
            }
            19 => return if b.end_drag(false).is_ok() { s.history.pending=None; 1 } else { -3 },
            20..=23 if id >= 0 => b.analyze(id as usize, op as usize - 4, x, y),
            24 => {
                return if b.begin_slider(id as usize).is_ok() { s.history.pending = checkpoint;
                    1
                } else {
                    -3
                }
            }
            25 => return if b.slide(x).is_ok() { 1 } else { -3 },
            26 => {
                let res = b.end_slider(true);
                if res.is_ok() && s.director_enabled && !s.director_beats.is_empty() {
                    s.director_dirty = true;
                }
                res
            }
            27 => return if b.end_slider(false).is_ok() { 1 } else { -3 },
            28 if u - x >= 1e-6 && y - v >= 1e-6 && [x, y, u, v].iter().all(|a| a.abs() <= 1e7) => {
                s.view = [x, y, u, v];
                s.fixed_view = true;
                Ok(())
            }
            35 if id >= 0 => b.analyze(id as usize, 21, 0., 0.),
            29 => b.configure_slider(id as usize, [x, y, u], v),
            30 if x.fract() == 0. => b.set_curve_style(id as usize, text, x as u8),

            10 => b.curve(usize::try_from(id).ok(), text),
            11 => {
                let Some((d, view)) = decode(text) else {
                    return -4;
                };
                let mut fresh = Board::with_external_history();
                if fresh.replace(d).is_err() {
                    return -4;
                }
                s.history = Default::default();
                s.peeking=false; s.reveal=1.;
                s.highlight.clear();
                s.dual_view = false;
                s.board = fresh;
                s.view = view;
                s.selected = None;
                s.draft = None;
                s.table_overlay = None;
                s.draw_layer = "formal".into();
                apply_session_meta(s, text);
                s.fixed_view = true;
                s.selected = None;
                s.draft = None;
                s.table_overlay = None;
                Ok(())
            }
            _ => return -5,
        };
        if res.is_err() {
            return -3;
        }
        if let Some(old) = checkpoint { s.history.push(old); }
        if !matches!(op, 8 | 9 | 11 | 28) {
            record_new_objects(s, before.0, before.1);
            if matches!(op, 6 | 7 | 10 | 18 | 26 | 33) {
                save_author_snapshot(s);
            }
        }
        if !matches!(op, 28 | 33) {
            s.trail.clear();
        }
        s.rev += 1;
        1
    })
}

fn parse_target_key(key: &str) -> Option<Target> {
    if let Some(rest) = key.strip_prefix('n') {
        Some(Target::Node(rest.parse().ok()?))
    } else if let Some(rest) = key.strip_prefix('f') {
        Some(Target::Curve(rest.parse().ok()?))
    } else {
        None
    }
}

fn parse_pick(v: &J) -> Option<Pick> {
    let kind = v.get("kind")?.as_str()?;
    let index = |key| usize::try_from(v.get(key)?.as_i64()?).ok();
    match kind {
        "midpoint" => Some(Pick::Midpoint(index("a")?, index("b")?)),
        "footPoint" => Some(Pick::Foot(index("a"), index("b")?)),
        "contactPoint" => Some(Pick::Contact(index("a"), index("b")?, v.get("sign")?.as_i64()?.try_into().ok()?)),
        "intersection" => Some(Pick::Crossing(index("a")?, index("b")?, index("branch")?)),
        "exact" => Some(Pick::Exact(v.get("x")?.as_f64()?, v.get("y")?.as_f64()?)),
        "world" => Some(Pick::World(v.get("x")?.as_f64()?, v.get("y")?.as_f64()?)),
        "node" => Some(Pick::Node(usize::try_from(v.get("index")?.as_i64()?).ok()?)),
        "curve" => Some(Pick::Curve(
            usize::try_from(v.get("index")?.as_i64()?).ok()?,
        )),
        "xAxis" => Some(Pick::XAxis),
        "yAxis" => Some(Pick::YAxis),
        _ => None,
    }
}

fn parse_view(v: Option<&J>, fallback: [f64; 4]) -> [f64; 4] {
    let Some(arr) = v.and_then(J::as_array) else {
        return fallback;
    };
    if arr.len() != 4 {
        return fallback;
    }
    let mut out = fallback;
    for (dst, item) in out.iter_mut().zip(arr) {
        let Some(f) = item.as_f64().filter(|x| x.is_finite() && x.abs() <= 1e7) else {
            return fallback;
        };
        *dst = f;
    }
    if out[2] - out[0] >= 1e-6 && out[1] - out[3] >= 1e-6 {
        out
    } else {
        fallback
    }
}

fn hex_to_rgb(hex: &str) -> [f32; 3] {
    if hex.len() == 7 && hex.starts_with('#') {
        if let Ok(rgb) = u32::from_str_radix(&hex[1..], 16) {
            return [16, 8, 0].map(|shift| ((rgb >> shift) & 255) as f32 / 255.);
        }
    }
    [0.145, 0.388, 0.922]
}

fn rgb_to_hex(c: [f32; 3]) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (c[0].clamp(0., 1.) * 255.).round() as u8,
        (c[1].clamp(0., 1.) * 255.).round() as u8,
        (c[2].clamp(0., 1.) * 255.).round() as u8
    )
}

fn fmt_num(x: f64) -> String {
    if !x.is_finite() {
        return "未定义".into();
    }
    let s = format!("{x:.5}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() {
        "0".into()
    } else {
        s.into()
    }
}

fn node_type_label(k: &str) -> &'static str {
    if is_poly_kind(k) {
        return "多边形";
    }
    if is_chain_kind(k) {
        return "折线";
    }
    if is_fit_kind(k) {
        return "拟合直线";
    }
    match k {
        "point" => "点",
        "foldPoint" => "翻折像点",
        "footPoint" => "垂足",
        "commonTangent" => "公切线",
        "lineBisector" => "两线角平分线",
        "lineAngle" => "两线夹角",
        "glider" => "对象上的点",
        "curvePoint" => "曲线动点",
        "segment" => "线段",
        "line" | "exprLine" => "直线",
        "ray" => "射线",
        "arrow" => "向量",
        "circle" | "exprCircle" => "圆",
        "circleRadius" => "定半径圆",
        "midpoint" => "中点",
        "parallel" => "平行线",
        "perpendicular" => "垂线",
        "normalBisector" => "中垂线",
        "bisector" => "角平分线",
        "intersection" => "交点",
        "cross" => "函数交点",
        "meet" => "曲线交点",
        "axisCross" | "curveAxis" => "交点",
        "circumcircle" => "外接圆",
        "incircle" => "内切圆",
        "compass" => "圆规",
        "semicircle" => "半圆",
        "arc" => "圆弧",
        "sector" => "扇形",
        "circumcirclearc" => "三点弧",
        "circumcirclesector" => "三点扇形",
        "ellipse" => "椭圆",
        "hyperbola" => "双曲线",
        "parabola" => "抛物线",
        "conic" => "五点曲线",
        "distance" => "距离",
        "angle" => "角度",
        "measureArea" => "面积",
        "slopeMark" => "斜率",
        "noteText" => "文字",
        "pen" => "画笔",
        "polarLine" => "极线",
        "inverse" => "反演",
        "centerPoint" => "圆心",
        "contactLine" => "圆切线",
        "contactPoint" => "切点",
        "translated" => "向量平移",
        "shift" => "平移",
        "rotate" => "旋转",
        "scale" => "位似",
        "reflect" => "轴对称",
        "locus" => "轨迹",
        "root" => "零点",
        "extreme" => "极值点",
        "deriv" => "导函数",
        "area" | "dynArea" => "定积分",
        "areaBetween" => "区域积分",
        "tangent" | "dynTangent" => "切线",
        "exprPoint" => "点",
        "exprScalar" => "数值",
        "conicFocus" => "焦点",
        "conicVertex" => "顶点",
        "conicAsymptote" => "渐近线",
        "conicDirectrix" => "准线",
        "conicEccentricity" => "离心率",
        _ => "对象",
    }
}

fn node_color(doc: &Document, i: usize, nd: &Node) -> [f32; 3] {
    if let Some(st) = doc.styles.get(&format!("n{i}")) {
        return hex_to_rgb(&st.color);
    }
    let k = nd.kind.as_str();
    if k == "locus" {
        return [0.49, 0.23, 0.84];
    }
    if k == "deriv" {
        return [0.55, 0.18, 0.78];
    }
    if k == "area" || k == "dynArea" || k == "areaBetween" {
        return [0.0, 0.514, 0.447];
    }
    if k == "tangent" || k == "dynTangent" {
        return [0.608, 0.282, 0.671];
    }
    if matches!(k, "distance" | "measureArea" | "slopeMark") {
        return [0.706, 0.278, 0.063];
    }
    if is_point_kind(k) {
        return match k {
            "point" => [0.078, 0.459, 0.859],
            "glider" | "curvePoint" => [0.0, 0.514, 0.447],
            _ => [0.863, 0.345, 0.141],
        };
    }
    [0.157, 0.310, 0.502]
}

fn curve_color(doc: &Document, i: usize) -> [f32; 3] {
    if let Some(st) = doc.styles.get(&format!("f{i}")) {
        return hex_to_rgb(&st.color);
    }
    DEFAULT_CURVE_COLORS[i % DEFAULT_CURVE_COLORS.len()]
}

fn node_display_names(doc: &Document) -> Vec<String> {
    let mut points = 0usize;
    let mut lines = 0usize;
    doc.nodes.iter().enumerate().map(|(i, node)| {
        let point = is_point_kind(&node.kind);
        let count = if point { points } else { lines };
        // Named objects still participate in the ordinal of subsequent objects.
        points += usize::from(point);
        lines += usize::from(is_line_kind(&node.kind));
        if let Some(name) = doc.names.as_ref().and_then(|(names, _)| names.get(i))
            .filter(|name| !name.is_empty()) {
            return name.clone();
        }
        let base = if point { b'A' } else { b'a' };
        let ch = (base + (count % 26) as u8) as char;
        if point && count >= 26 { format!("{ch}{}", count / 26) } else { ch.to_string() }
    }).collect()
}

fn curve_display_name(doc: &Document, world: &smapimath_core::World, i: usize) -> String {
    if let Some((_, names)) = &doc.names {
        if let Some(nm) = names.get(i).filter(|s| !s.is_empty()) {
            return nm.clone();
        }
    }
    let wn = world.curve_name(i);
    if !wn.is_empty() {
        wn
    } else {
        format!("f{}", i + 1)
    }
}

fn error_label(code: f64) -> &'static str {
    match code as i32 {
        1 => "无解",
        2 => "非唯一",
        3 => "退化（未定义）",
        _ => "未定义",
    }
}

#[no_mangle]
pub unsafe extern "C" fn sf_math_exec(
    h: u64,
    rev: u64,
    json_ptr: *const u8,
    json_len: u32,
) -> SFBytesResult {
    crate::boundary(Default::default(), || exec_impl(h, rev, json_ptr, json_len))
}

unsafe fn exec_impl(
    h: u64,
    rev: u64,
    json_ptr: *const u8,
    json_len: u32,
) -> SFBytesResult {
    if json_len == 0 || json_len as usize > LIMIT || json_ptr.is_null() {
        return err_json("请求无效");
    }
    let Ok(text) = std::str::from_utf8(std::slice::from_raw_parts(json_ptr, json_len as usize))
    else {
        return err_json("编码无效");
    };
    let Ok(req) = parse(text) else {
        return err_json("JSON 无效");
    };
    let Some(action) = req.get("action").and_then(J::as_str) else {
        return err_json("缺少 action");
    };
    owned_bytes(access(h, |s| {
        let read_only = matches!(
            action,
            "hit" | "anchor" | "hover" | "preview_tool"
                | "reveal" | "peek" | "ink_state" | "highlight" | "live_metrics" | "bind_measurements"
                | "draft"
                | "clear_draft"
                | "select"
                | "fit_all"
                | "value_table"
                | "clear_table_overlay"
                | "export_tikz"
                | "delete_guard"
                | "render_3d"
                | "export_3d_tikz"
                | "parse_dyn_expr"
                | "eval_dyn_expr"
                | "sweep_dyn_exprs"
                | "geometry_frame"
                | "geometry_state"
                | "command_catalog"
        );
        if !read_only && s.rev != rev {
            return err_vec("画板状态已变化，请重试");
        }
        if s.orbit && !read_only {
            return err_vec("请先暂停动画");
        }
        let view = parse_view(req.get("view"), s.view);
        let radius = req
            .get("radius")
            .and_then(J::as_f64)
            .unwrap_or(0.2)
            .max(1e-6);
        // Some commands can exit early after changing author metadata.
        if !read_only { s.derived.cache.get_mut().take(); }
        let checkpoint = (!read_only && !matches!(action,"director_step" | "director_restore_beat")).then(|| s.checkpoint());
        let prev_nodes_len = s.board.document().nodes.len();
        let prev_curves_len = s.board.document().curves.len();
        let mut mutated = false;
        let res: Result<BTreeMap<String, J>, String> = match action {
            "teaching" => {
                let mut d=s.board.document().clone();
                let enabled=req.get("autoMark").and_then(J::as_bool);
                let mode=req.get("compassMode").and_then(J::as_i64).map(|v|v.clamp(0,2) as u8);
                if let Some(i)=req.get("index").and_then(J::as_i64) {
                    if i as usize>=d.nodes.len(){return err_vec("对象不存在")}
                    if let Some(v)=enabled {d.mark_overrides.insert(format!("n{i}"),v);}
                    if let Some(v)=mode {d.compass_overrides.insert(format!("n{i}"),v);}
                } else {
                    if let Some(v)=enabled {d.auto_mark=v;d.mark_overrides.clear();}
                    if let Some(v)=mode {d.compass_mode=v;d.compass_overrides.clear();}
                }
                if s.board.replace(d).is_err(){return err_vec("请先结束拖动")}
                mutated=true;
                Ok(BTreeMap::new())
            }
            "reveal" => {
                s.reveal = req.get("progress").and_then(J::as_f64).unwrap_or(1.).clamp(0.,1.);
                Ok(BTreeMap::new())
            }
            "peek" => {
                s.peeking = req.get("enabled").and_then(J::as_bool).unwrap_or(false);
                Ok(BTreeMap::new())
            }
            "bind_measurements" => {
                s.measurements.bind(&req,&s.board);
                Ok(BTreeMap::new())
            }
            "live_metrics" => Ok(BTreeMap::from([("values".into(),J::Array((0..prev_nodes_len).map(|i| {
                let v = s.board.world().metric(i);
                if v.is_finite() { J::Number(v) } else { J::Null }
            }).collect()))])),
            "highlight" => {
                s.highlight.clear();
                for (part,color) in [("numerator",[0.114,0.306,0.847]),("denominator",[0.863,0.149,0.149])] {
                    for key in req.get(part).and_then(J::as_array).unwrap_or(&[]).iter().filter_map(J::as_str) {
                        s.highlight.insert(key.into(),color);
                    }
                }
                Ok(BTreeMap::new())
            }
            "ink_state" => Ok(BTreeMap::from([("drawings".into(), J::Object(s.ink.iter().map(|(k,v)| (k.clone(),J::String(v.to_string()))).collect()))])),
            "ink_commit" => {
                let key = req.get("key").and_then(J::as_str).unwrap_or("");
                let data = req.get("data").and_then(J::as_str).unwrap_or("");
                if key != "*" && !s.director_beats.iter().any(|b|b.id==key) { return err_vec("分镜不存在"); }
                let old = s.ink.insert(key.into(),data.into());
                if encode(s).is_none_or(|v| v.len()>LIMIT) {
                    s.ink.remove(key);
                    if let Some(v)=old { s.ink.insert(key.into(),v); }
                    return err_vec("墨迹超过工程容量");
                }
                mutated = true;
                Ok(BTreeMap::new())
            }
            "drive" => {
                let i = req.get("index").and_then(J::as_i64).unwrap_or(-1) as usize;
                let Some(t) = req.get("t").and_then(J::as_f64) else { return err_vec("缺少参数"); };
                let mut d = s.board.document().clone();
                let Some(node) = d.nodes.get_mut(i) else { return err_vec("动点不存在"); };
                let slot = match node.kind.as_str() { "glider"=>2, "curvePoint"=>1, _=>return err_vec("非动点") };
                node.nums[slot]=t;
                if s.board.replace(d).is_err() { return err_vec("反驱失败"); }
                s.director_dirty = s.director_enabled;
                if req.get("end").and_then(J::as_bool)==Some(true) { save_author_snapshot(s); }
                mutated=true;
                Ok(BTreeMap::new())
            }
            "command" => {
                let raw = req.get("text").and_then(J::as_str).unwrap_or("").trim();
                if raw.is_empty() {
                    Err("请输入表达式".into())
                } else {
                    let doc = s.board.document();
                    let kinds: Vec<String> = doc.nodes.iter().map(|n| n.kind.clone()).collect();
                    let cnames: Vec<String> = (0..doc.curves.len())
                        .map(|i| curve_display_name(doc, s.board.world(), i))
                        .collect();
                    let parsed_str = parse_command(raw, s.board.world(), &kinds, &cnames);
                    let Ok(parsed) = parse(&parsed_str) else {
                        return err_vec("指令解析失败");
                    };
                    if parsed.get("ok").and_then(J::as_bool) != Some(true) {
                        Err(parsed
                            .get("error")
                            .and_then(J::as_str)
                            .unwrap_or("表达式格式无效")
                            .to_owned())
                    } else {
                        let act = parsed.get("action").and_then(J::as_str).unwrap_or("");
                        let opt_label = |v: Option<&J>| {
                            v.and_then(J::as_str)
                                .filter(|s| !s.is_empty())
                                .map(str::to_owned)
                        };
                        let r = match act {
                            "param" => {
                                let name = parsed.get("name").and_then(J::as_str).unwrap_or("");
                                let val = parsed.get("value").and_then(J::as_f64).unwrap_or(0.);
                                s.board
                                    .add_command_items(vec![], None, Some((name.into(), val)))
                            }
                            "curve" => {
                                let expr = parsed.get("expr").and_then(J::as_str).unwrap_or("");
                                let name = opt_label(parsed.get("name"));
                                s.board
                                    .add_command_items(vec![], Some((expr.into(), name)), None)
                            }
                            "nodes" => {
                                let arr = parsed.get("nodes").and_then(J::as_array).unwrap_or(&[]);
                                let narr = parsed.get("names").and_then(J::as_array).unwrap_or(&[]);
                                let mut items = Vec::with_capacity(arr.len());
                                for (idx, nj) in arr.iter().enumerate() {
                                    let Some(nd) = nj.as_array().and_then(decode_node) else {
                                        return err_vec("指令生成对象无效");
                                    };
                                    let nm = opt_label(narr.get(idx));
                                    items.push((nd, nm));
                                }
                                s.board.add_command_items(items, None, None)
                            }
                            "intersectCurves" => {
                                let kind =
                                    parsed.get("kind").and_then(J::as_str).unwrap_or("cross");
                                let f =
                                    parsed.get("curve").and_then(J::as_i64).unwrap_or(0) as usize;
                                let o =
                                    parsed.get("other").and_then(J::as_i64).unwrap_or(0) as usize;
                                let lbl = opt_label(parsed.get("label"));
                                let xs = s.board.world().crossings(kind, f, o, view[0], view[2]);
                                let mut items = Vec::new();
                                for (idx, x) in xs.into_iter().enumerate() {
                                    let y = s.board.world().eval(f, x);
                                    if y.is_finite() && y >= view[3] - 1e-8 && y <= view[1] + 1e-8 {
                                        let nd = if kind == "cross" {
                                            Node::new("cross", vec![f as f64, o as f64, x])
                                        } else {
                                            Node::new("meet", vec![o as f64, f as f64, x, -1.])
                                        };
                                        let nm = lbl.as_ref().map(|l| {
                                            if idx == 0 {
                                                l.clone()
                                            } else {
                                                format!("{l}_{idx}")
                                            }
                                        });
                                        items.push((nd, nm));
                                    }
                                }
                                if items.is_empty() {
                                    Err("no_intersection")
                                } else {
                                    s.board.add_command_items(items, None, None)
                                }
                            }
                            "intersectAxisCurve" => {
                                let f =
                                    parsed.get("curve").and_then(J::as_i64).unwrap_or(0) as usize;
                                let axis =
                                    parsed.get("axis").and_then(J::as_i64).unwrap_or(0) as usize;
                                let lbl = opt_label(parsed.get("label"));
                                let (lo, hi) = if axis == 0 {
                                    (view[0], view[2])
                                } else {
                                    (view[3], view[1])
                                };
                                let ck = s.board.world().metadata(f).first().copied().unwrap_or(0.)
                                    as i32;
                                let seeds = s.board.world().axis_crossings(f, axis, lo, hi);
                                let mut items = Vec::new();
                                if ck == 0 {
                                    if axis == 0 {
                                        for (idx, x) in seeds.into_iter().enumerate() {
                                            let nm = lbl.as_ref().map(|l| {
                                                if idx == 0 {
                                                    l.clone()
                                                } else {
                                                    format!("{l}_{idx}")
                                                }
                                            });
                                            items.push((Node::new("root", vec![f as f64, x]), nm));
                                        }
                                    } else if !seeds.is_empty()
                                        && s.board.world().eval(f, 0.).is_finite()
                                    {
                                        items.push((
                                            Node::new("curveAxis", vec![f as f64, 1., 0.]),
                                            lbl,
                                        ));
                                    }
                                } else {
                                    for (idx, seed) in seeds.into_iter().enumerate() {
                                        let ok = if ck == 3 {
                                            seed >= lo - 1e-8 && seed <= hi + 1e-8
                                        } else {
                                            let xy = s.board.world().curve_at(f, seed);
                                            xy.len() == 2
                                                && xy[0] >= view[0] - 1e-8
                                                && xy[0] <= view[2] + 1e-8
                                                && xy[1] >= view[3] - 1e-8
                                                && xy[1] <= view[1] + 1e-8
                                        };
                                        if ok {
                                            let nm = lbl.as_ref().map(|l| {
                                                if idx == 0 {
                                                    l.clone()
                                                } else {
                                                    format!("{l}_{idx}")
                                                }
                                            });
                                            items.push((
                                                Node::new(
                                                    "curveAxis",
                                                    vec![f as f64, axis as f64, seed],
                                                ),
                                                nm,
                                            ));
                                        }
                                    }
                                }
                                if items.is_empty() {
                                    Err("no_intersection")
                                } else {
                                    s.board.add_command_items(items, None, None)
                                }
                            }
                            "roots" => {
                                let f =
                                    parsed.get("curve").and_then(J::as_i64).unwrap_or(0) as usize;
                                let ext =
                                    parsed.get("extreme").and_then(J::as_bool).unwrap_or(false);
                                let lbl = opt_label(parsed.get("label"));
                                let xs = s.board.world().roots(f, view[0], view[2], ext);
                                if xs.is_empty() {
                                    Err("solutions")
                                } else {
                                    let kind = if ext { "extreme" } else { "root" };
                                    let items = xs
                                        .into_iter()
                                        .enumerate()
                                        .map(|(idx, x)| {
                                            let nm = lbl.as_ref().map(|l| {
                                                if idx == 0 {
                                                    l.clone()
                                                } else {
                                                    format!("{l}_{idx}")
                                                }
                                            });
                                            (Node::new(kind, vec![f as f64, x]), nm)
                                        })
                                        .collect();
                                    s.board.add_command_items(items, None, None)
                                }
                            }
                            _ => Err("unsupported"),
                        };
                        r.map(|_| {
                            mutated = true;
                            BTreeMap::new()
                        })
                        .map_err(|e| match e {
                            "duplicate_name" => "名称已被占用".into(),
                            "no_intersection" => "当前视图内未找到孤立交点".into(),
                            "solutions" => "当前横轴范围内未找到孤立解".into(),
                            _ => format!("无法添加对象（{e}）"),
                        })
                    }
                }
            }
            "tool" => {
                let tool = req.get("tool").and_then(J::as_str).unwrap_or("");
                let picks: Vec<Pick> = req
                    .get("picks")
                    .and_then(J::as_array)
                    .map(|a| a.iter().filter_map(parse_pick).collect())
                    .unwrap_or_default();
                let value = req.get("value").and_then(J::as_f64).unwrap_or(0.);
                let note = req.get("text").and_then(J::as_str).unwrap_or("");
                let stroke: Vec<[f64; 2]> = req
                    .get("stroke")
                    .and_then(J::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|p| {
                                let pair = p.as_array()?;
                                if pair.len() == 2 {
                                    Some([pair[0].as_f64()?, pair[1].as_f64()?])
                                } else {
                                    None
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                s.board
                    .construct_tool(tool, &picks, value, note, &stroke, radius, view)
                    .map(|_| {
                        mutated = true;
                        s.draft = None;
                        BTreeMap::new()
                    })
                    .map_err(|e| match e {
                        "parallel" => "平行线没有唯一交点".into(),
                        "inside_circle" => "圆内的点没有实切线".into(),
                        "locus" => "请先选从动点，再选先于它创建的路径动点".into(),
                        "sides" => "边数应为 3 到 32 的整数".into(),
                        "no_intersection" => "未找到交点".into(),
                        "intersection" => "请点选两条图形的交叉处".into(),
                        "duplicate_point" | "degenerate" => "请选择不同的对象".into(),
                        "noteText" => "请输入 1 到 80 字且不含 < > & 的文字".into(),
                        "pen" => "画笔轨迹点过少或过多".into(),
                        _ => "构造无效，请按提示选择对象".into(),
                    })
            }
            "hover" => Ok(hover::probe(s, &req, radius)),
            "preview_tool" => hover::preview(s, &req, radius, view),
            "anchor" => {
                let x = req.get("x").and_then(J::as_f64).unwrap_or(0.);
                let y = req.get("y").and_then(J::as_f64).unwrap_or(0.);
                let (_, [u,v]) = s.board.snap(x,y,radius);
                Ok(BTreeMap::from([("x".into(), J::Number(u)), ("y".into(), J::Number(v))]))
            }
            "hit" => {
                let filter = req.get("filter").and_then(J::as_str).unwrap_or("any");
                let x = req.get("x").and_then(J::as_f64).unwrap_or(0.);
                let y = req.get("y").and_then(J::as_f64).unwrap_or(0.);
                let pick = s.board.hit_test(filter, x, y, radius, view).filter(|p| match p {
                    Pick::Node(i) => interactive(s,"n",*i,filter!="any"),
                    Pick::Curve(i) => interactive(s,"f",*i,filter!="any"),
                    _=>true,
                });
                let val = match pick {
                    None | Some(Pick::Exact(..) | Pick::Midpoint(..) | Pick::Foot(..) | Pick::Contact(..) | Pick::Crossing(..)) => J::Null,
                    Some(Pick::Node(i)) => J::Object(BTreeMap::from([
                        ("kind".into(), J::String("node".into())),
                        ("index".into(), J::Number(i as f64)),
                        ("key".into(), J::String(format!("n{i}"))),
                    ])),
                    Some(Pick::Curve(i)) => J::Object(BTreeMap::from([
                        ("kind".into(), J::String("curve".into())),
                        ("index".into(), J::Number(i as f64)),
                        ("key".into(), J::String(format!("f{i}"))),
                    ])),
                    Some(Pick::XAxis) => {
                        J::Object(BTreeMap::from([("kind".into(), J::String("xAxis".into()))]))
                    }
                    Some(Pick::YAxis) => {
                        J::Object(BTreeMap::from([("kind".into(), J::String("yAxis".into()))]))
                    }
                    Some(Pick::World(wx, wy)) => J::Object(BTreeMap::from([
                        ("kind".into(), J::String("world".into())),
                        ("x".into(), J::Number(wx)),
                        ("y".into(), J::Number(wy)),
                    ])),
                };
                Ok(BTreeMap::from([("pick".into(), val)]))
            }
            "draft" => {
                let tool = req.get("tool").and_then(J::as_str).unwrap_or("").to_owned();
                let mut anchors = Vec::new();
                if let Some(arr) = req.get("picks").and_then(J::as_array) {
                    for item in arr {
                        let Some(p) = parse_pick(item) else { continue };
                        match p {
                            Pick::World(x, y) | Pick::Exact(x, y) => anchors.push([x, y]),
                            Pick::Midpoint(..) | Pick::Foot(..) | Pick::Crossing(..) | Pick::Contact(..) => {
                                if let (Some(x), Some(y)) = (item.get("x").and_then(J::as_f64), item.get("y").and_then(J::as_f64)) {
                                    anchors.push([x,y]);
                                }
                            }
                            Pick::Node(i) => {
                                let row = s.board.value(i);
                                if row[0] == 0. && is_point_kind(&s.board.document().nodes[i].kind)
                                {
                                    anchors.push([row[1], row[2]]);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                let cursor = req.get("cursor").and_then(J::as_array).and_then(|a| {
                    if a.len() == 2 {
                        Some([a[0].as_f64()?, a[1].as_f64()?])
                    } else {
                        None
                    }
                });
                let stroke = req
                    .get("stroke")
                    .and_then(J::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|p| {
                                let pair = p.as_array()?;
                                if pair.len() == 2 {
                                    Some([pair[0].as_f64()?, pair[1].as_f64()?])
                                } else {
                                    None
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                s.draft = Some(DraftPreview {
                    tool,
                    anchors,
                    cursor,
                    stroke,
                });
                Ok(BTreeMap::new())
            }
            "clear_draft" => {
                s.draft = None;
                Ok(BTreeMap::new())
            }
            "select" => {
                s.selected = req.get("key").and_then(J::as_str).map(str::to_owned);
                Ok(BTreeMap::new())
            }
            "delete_guard" | "delete" => {
                let key=req.get("key").and_then(J::as_str).unwrap_or("");
                let Some(target)=parse_target_key(key) else {return err_vec("对象无效")};
                let force=req.get("force").and_then(J::as_bool)==Some(true);
                if !force || action=="delete_guard" {
                    let cache = derived(s);
                    let DerivedSceneCache { parents, is_constr: sketch, points, .. } = &*cache;
                    let born=node_born_beats(s);
                    let mut refs=0;
                    let mut affected=vec![];
                    let mut cross=vec![];
                    match target {
                        Target::Node(i)=>{
                            refs=cache.formal_refs.get(i).copied().unwrap_or(0);
                            affected=delete_guard_affected(&parents,&sketch,&points,i);
                            if !s.director_beats.is_empty() {
                                cross=cross_beat_delete_guard(&parents,&sketch,&points,&born,s.director_beat as i32,i);
                                cross.retain(|&j|born[j]>s.director_beat as i32);
                            }
                        }
                        Target::Curve(ci)=>{
                            let mut dead=vec![false;parents.len()];
                            for (i,nd) in s.board.document().nodes.iter().enumerate() {
                                dead[i]=smapimath_core::board::function_slots(&nd.kind).iter()
                                    .any(|&k|nd.nums.get(k)==Some(&(ci as f64)))
                                    || s.board.world().node_expr_curve_deps(i).contains(&(ci as u32))
                                    || parents[i].iter().any(|&j|dead[j]);
                                if dead[i] && !sketch[i] {
                                    if s.layers.contains_key(key){ affected.push(i); refs+=1; }
                                    if born[i]>s.director_beat as i32 {cross.push(i);}
                                }
                            }
                        }
                    }
                    affected.extend_from_slice(&cross);
                    affected.sort_unstable(); affected.dedup();
                    let guarded=!affected.is_empty();
                    let is_cross=!cross.is_empty();
                    let keys=|items:Vec<usize>|J::Array(items.into_iter().map(|i|J::String(format!("n{i}"))).collect());
                    if guarded || action=="delete_guard" {
                        let mut result=BTreeMap::from([
                            ("guarded".into(),J::Bool(guarded)),
                            ("crossBeat".into(),J::Bool(is_cross)),
                            ("affected".into(),keys(affected)),
                            ("crossBeatAffected".into(),keys(cross)),
                            ("refCount".into(),J::Number(refs as f64)),
                            ("revision".into(),J::Number(s.rev as f64)),
                        ]);
                        if action=="delete_guard" {return ok_vec(result);}
                        result.insert("ok".into(),J::Bool(false));
                        result.insert("error".into(),J::String("此操作会删除依赖对象，请确认".into()));
                        return json_vec(J::Object(result));
                    }
                }
                let old_doc = s.board.document();
                let old_n_ids = old_doc.ids.clone();
                let old_f_ids = old_doc.functions.clone();
                s.board
                    .delete_object(target)
                    .map(|_| {
                        remap_session_metadata(s, &old_n_ids, &old_f_ids);
                        mutated = true;
                        s.selected = None;
                        BTreeMap::new()
                    })
                    .map_err(|e| match e {
                        "CURVE_IN_USE" => "请先删除或修改引用此函数的表达式".into(),
                        _ => "无法删除对象".into(),
                    })
            }
            "rename" => {
                let key = req.get("key").and_then(J::as_str).unwrap_or("");
                let name = req.get("name").and_then(J::as_str).unwrap_or("");
                let Some(target) = parse_target_key(key) else {
                    return err_vec("对象无效");
                };
                s.board
                    .rename_object(target, name)
                    .map(|_| {
                        mutated = true;
                        BTreeMap::new()
                    })
                    .map_err(|_| "名称无效或已被占用".into())
            }
            "style" => {
                let key = req.get("key").and_then(J::as_str).unwrap_or("");
                let color = req.get("color").and_then(J::as_str);
                let width = req
                    .get("width")
                    .and_then(J::as_i64)
                    .and_then(|v| u8::try_from(v).ok());
                let hidden = req.get("hidden").and_then(J::as_bool);
                let hide_label = req.get("hideLabel").and_then(J::as_bool);
                let dash = req
                    .get("dash")
                    .and_then(J::as_i64)
                    .and_then(|v| u8::try_from(v).ok());
                let fill_opacity = req.get("fillOpacity").and_then(J::as_f64);
                s.board
                    .update_style(key, color, width, hidden, hide_label, dash, fill_opacity)
                    .map(|_| {
                        mutated = true;
                        BTreeMap::new()
                    })
                    .map_err(|_| "样式参数无效".into())
            }
            "label_mode" => {
                let key = req.get("key").and_then(J::as_str).unwrap_or("");
                let mode = req.get("mode").and_then(J::as_i64).unwrap_or(0) as u8;
                s.board
                    .set_label_mode(key, mode)
                    .map(|_| {
                        mutated = true;
                        BTreeMap::new()
                    })
                    .map_err(|_| "标签模式无效".into())
            }
            "toggle_eq_form" => {
                let idx = req.get("index").and_then(J::as_i64).unwrap_or(-1) as usize;
                s.board
                    .toggle_eq_form(idx)
                    .map(|_| {
                        mutated = true;
                        BTreeMap::new()
                    })
                    .map_err(|_| "无法切换方程形式".into())
            }
            "toggle_angle_unit" => s
                .board
                .toggle_angle_unit()
                .map(|_| {
                    mutated = true;
                    BTreeMap::new()
                })
                .map_err(|_| "无法切换角度制".into()),
            "set_point" => {
                let idx = req.get("index").and_then(J::as_i64).unwrap_or(-1) as usize;
                let x = req.get("x").and_then(J::as_f64).unwrap_or(f64::NAN);
                let y = req.get("y").and_then(J::as_f64).unwrap_or(f64::NAN);
                s.board
                    .update_point_coords(idx, x, y)
                    .map(|_| {
                        mutated = true;
                        BTreeMap::new()
                    })
                    .map_err(|_| "仅自由点可修改坐标".into())
            }
            "set_analysis" => {
                let idx = req.get("index").and_then(J::as_i64).unwrap_or(-1) as usize;
                let a = req.get("a").and_then(J::as_f64).unwrap_or(f64::NAN);
                let b = req.get("b").and_then(J::as_f64).unwrap_or(0.);
                s.board
                    .update_analysis_params(idx, a, b)
                    .map(|_| {
                        mutated = true;
                        BTreeMap::new()
                    })
                    .map_err(|_| "分析参数无效".into())
            }
            "attach" => {
                let idx = req.get("index").and_then(J::as_i64).unwrap_or(-1) as usize;
                let x = req.get("x").and_then(J::as_f64).unwrap_or(0.);
                let y = req.get("y").and_then(J::as_f64).unwrap_or(0.);
                s.board
                    .attach_point(idx, x, y, radius)
                    .map(|_| {
                        mutated = true;
                        BTreeMap::new()
                    })
                    .map_err(|e| match e {
                        "CYCLE" => "无法附着到依赖此点的对象".into(),
                        _ => "请点选要附着的曲线、直线或圆".into(),
                    })
            }
            "detach" => {
                let idx = req.get("index").and_then(J::as_i64).unwrap_or(-1) as usize;
                s.board
                    .move_point(idx, 0., 0., radius, true)
                    .map(|_| {
                        mutated = true;
                        BTreeMap::new()
                    })
                    .map_err(|_| "仅路径或曲线动点可脱离".into())
            }
            "clear" => s
                .board
                .clear()
                .map(|_| {
                    mutated = true;
                    s.selected = None;
                    s.draft = None;
                    s.table_overlay = None;
                    s.layers.clear();
                    s.draw_layer = "formal".into();
                    s.construction_vis = "visible".into();
                    s.director_enabled = false;
                    s.director_mode = "off".into();
                    s.only_this_beat = false;
                    s.geometry = None;
                    s.ink.clear();
                    s.pinned_formulas.clear();
                    s.director_beat = 0;
                    s.director_beats = Arc::default();
                    s.dual_view_curve = 0;
                    BTreeMap::new()
                })
                .map_err(|_| "无法清空画板".into()),
            "set_draw_layer" => {
                let layer = req.get("layer").and_then(J::as_str).unwrap_or("formal");
                if !matches!(layer, "formal" | "construction") {
                    return err_vec("图层无效");
                }
                s.draw_layer = layer.into();
                if layer == "construction" {
                    s.construction_vis = "visible".into();
                } else if layer == "formal"
                    && s.construction_vis == "visible"
                {
                    s.construction_vis = "ghost".into();
                }
                mutated = true;
                Ok(BTreeMap::from([
                    ("drawLayer".into(), J::String(s.draw_layer.clone())),
                    (
                        "constructionVis".into(),
                        J::String(s.construction_vis.clone()),
                    ),
                ]))
            }
            "set_construction_vis" => {
                let vis = req.get("vis").and_then(J::as_str).unwrap_or("visible");
                if !matches!(vis, "visible" | "ghost" | "hidden") {
                    return err_vec("可见性无效");
                }
                s.construction_vis = vis.into();
                mutated = true;
                Ok(BTreeMap::from([(
                    "constructionVis".into(),
                    J::String(s.construction_vis.clone()),
                )]))
            }
            "set_object_layer" => {
                let key = req.get("key").and_then(J::as_str).unwrap_or("");
                let layer = req.get("layer").and_then(J::as_str).unwrap_or("formal");
                if parse_target_key(key).is_none() || !matches!(layer, "formal" | "construction") {
                    return err_vec("对象或图层无效");
                }
                if layer == "construction" {
                    s.layers.insert(key.into(), "construction".into());
                } else {
                    s.layers.remove(key);
                    if s.director_mode=="author" && item_born_beat(s,key)<0 {
                        if let Some(beat)=Arc::make_mut(&mut s.director_beats).get_mut(s.director_beat){beat.focus.push(key.into());}
                    }
                }
                mutated = true;
                Ok(BTreeMap::from([
                    ("key".into(), J::String(key.into())),
                    ("layer".into(), J::String(layer.into())),
                ]))
            }
            "director_auto_split" => {
                let cache = derived(s);
                let doc = s.board.document();
                let assigned = auto_split_beats(&cache.parents, &cache.is_constr);
                let mut max_beat = -1i32;
                for &b in &assigned {
                    max_beat = max_beat.max(b);
                }
                let mut beats = Vec::new();
                if max_beat >= 0 {
                    for b in 0..=max_beat {
                        let mut focus = Vec::new();
                        let mut names = Vec::new();
                        for (i, &bi) in assigned.iter().enumerate() {
                            if bi == b {
                                focus.push(format!("n{i}"));
                                names.push(cache.names[i].clone());
                            }
                        }
                        if b == 0 {
                            for ci in 0..doc.curves.len() {
                                if !is_construction_key(&s.layers, "f", ci) {
                                    focus.push(format!("f{ci}"));
                                    names.push(curve_display_name(doc, s.board.world(), ci));
                                }
                            }
                        }
                        let preview = if names.len() > 4 {
                            format!("{} 等 {} 项", names[..4].join("、"), names.len())
                        } else {
                            names.join("、")
                        };
                        beats.push(DirectorBeat {
                            id: format!("beat-{}", b + 1),
                            title: format!("第 {} 步", b + 1),
                            callout: if preview.is_empty() {
                                "观察当前构造步骤".into()
                            } else {
                                format!("展示：{preview}")
                            },
                            focus,
                            ..Default::default()
                        });
                    }
                } else if !doc.curves.is_empty() {
                    let focus: Vec<String> = (0..doc.curves.len())
                        .filter(|&ci| !is_construction_key(&s.layers, "f", ci))
                        .map(|ci| format!("f{ci}"))
                        .collect();
                    if !focus.is_empty() {
                        beats.push(DirectorBeat {
                            id: "beat-1".into(),
                            title: "第 1 步".into(),
                            callout: "展示全部函数图像".into(),
                            focus,
                            ..Default::default()
                        });
                    }
                }
                for b in &mut beats { b.geometry = s.geometry.clone(); b.sketch_visibility = Some(s.construction_vis.clone()); }
                drop(cache);
                s.director_beats = Arc::new(beats);
                s.director_beat = 0;
                s.director_enabled = !s.director_beats.is_empty();
                s.director_mode = if s.director_enabled { "present".into() } else { "off".into() };
                mutated = true;
                let mut beat_out = BTreeMap::from([
                    ("enabled".into(), J::Bool(s.director_enabled)),
                    ("beatCount".into(), J::Number(s.director_beats.len() as f64)),
                ]);
                if s.director_enabled {
                    apply_beat_snapshot(s, s.director_beat);
                    beat_out.insert("applied".into(), J::Bool(true));
                }
                Ok(beat_out)
            }
            "director_set" => {
                if let Some(en) = req.get("enabled").and_then(J::as_bool) {
                    s.director_enabled = en && !s.director_beats.is_empty();
                    s.director_mode = if s.director_enabled {
                        if s.director_mode == "off" { "present".into() } else { s.director_mode.clone() }
                    } else {
                        "off".into()
                    };
                }
                if let Some(ad) = req.get("autoDimming").and_then(J::as_bool) {
                    s.director_auto_dimming = ad;
                }
                if let Some(bi) = req.get("beat").and_then(J::as_i64) {
                    if !s.director_beats.is_empty() {
                        s.director_beat = (bi.max(0) as usize).min(s.director_beats.len() - 1);
                        if s.director_enabled {
                            apply_beat_snapshot(s, s.director_beat);
                        }
                    } else {
                        s.director_beat = 0;
                    }
                }
                mutated = true;
                Ok(BTreeMap::from([
                    ("enabled".into(), J::Bool(s.director_enabled)),
                    ("mode".into(), J::String(s.director_mode.clone())),
                    ("beat".into(), J::Number(s.director_beat as f64)),
                ]))
            }
            "director_set_mode" => {
                let requested = req.get("mode").and_then(J::as_str).unwrap_or("off");
                let mode = match requested {
                    "author" | "present" => requested,
                    _ => "off",
                };
                if mode != "off" && s.director_beats.is_empty() {
                    let focus = if mode != "off" {
                        let mut f = Vec::new();
                        let d = s.board.document();
                        for i in 0..d.nodes.len() { f.push(format!("n{i}")); }
                        for i in 0..d.curves.len() { f.push(format!("f{i}")); }
                        f
                    } else {
                        Vec::new()
                    };
                    let glider_ts = capture_glider_ts(s);
                    Arc::make_mut(&mut s.director_beats).push(DirectorBeat {
                        id: "beat-1".into(),
                        title: "第 1 步".into(),
                        callout: "新绘制图元自动归入本镜".into(),
                        focus,
                        params: s.board.document().params.clone(),
                        glider_ts,
                        ..Default::default()
                    });
                    s.director_beat = 0;
                }
                let entering = s.director_beats.len() == 1 && s.director_beats[0].func_viewport.is_none();
                s.director_mode = mode.into();
                if entering { save_author_snapshot(s); }
                if mode == "author" && !entering && !s.director_beats.is_empty() {
                    apply_beat_snapshot(s, s.director_beat);
                }
                if mode == "present" && entering && s.director_beats[0].geometry.is_none() {
                    Arc::make_mut(&mut s.director_beats)[0].geometry = s.geometry.clone();
                }
                s.director_enabled = mode != "off" && !s.director_beats.is_empty();
                if mode == "present" && !s.director_beats.is_empty() {
                    apply_beat_snapshot(s, s.director_beat);
                }
                mutated = true;
                Ok(BTreeMap::from([
                    ("mode".into(), J::String(s.director_mode.clone())),
                    ("enabled".into(), J::Bool(s.director_enabled)),
                    ("beat".into(), J::Number(s.director_beat as f64)),
                ]))
            }
            "director_capture_next" => {
                if s.director_beats.is_empty() {
                    let focus = (0..prev_nodes_len).map(|i|format!("n{i}"))
                        .chain((0..prev_curves_len).map(|i|format!("f{i}")))
                        .filter(|k| !s.layers.contains_key(k)).collect();
                    Arc::make_mut(&mut s.director_beats).push(DirectorBeat{id:"beat-1".into(),title:"镜 1".into(),focus,..Default::default()});
                    s.director_beat=0;
                }
                s.director_mode="author".into();
                s.director_enabled=true;
                let next_idx = s.director_beats.len() + 1;
                save_author_snapshot(s);
                advance_geometry(s);
                let mut ids = s.director_beats.get(s.director_beat)
                    .and_then(|b| b.pinned_formula_ids.clone()).unwrap_or_else(||s.pinned_formulas.iter().map(|p|p.id.clone()).collect());
                ids.retain(|id|s.pinned_formulas.iter().any(|p|&p.id==id && !p.temporary));
                let pinned_formula_ids=Some(ids);
                let glider_ts = capture_glider_ts(s);
                Arc::make_mut(&mut s.director_beats).push(DirectorBeat {
                    id: format!("beat-{next_idx}"),
                    title: format!("第 {next_idx} 步"),
                    callout: "新绘制图元自动归入本镜".into(),
                    focus: Vec::new(),
                    muted: Vec::new(),
                    dismiss: Vec::new(),
                    params: s.board.document().params.clone(),
                    glider_ts,
                    formula_params: BTreeMap::new(),
                    pinned_formula_ids,
                    geometry: None,
                    sketch_visibility: None,
                    func_viewport: None,
                    auto_dismiss_next: Vec::new(),
                });
                s.director_beat = s.director_beats.len() - 1;
                s.director_enabled = true;
                s.director_mode = "author".into();
                save_author_snapshot(s);
                mutated = true;
                Ok(BTreeMap::from([
                    ("beat".into(), J::Number(s.director_beat as f64)),
                    ("beatCount".into(), J::Number(s.director_beats.len() as f64)),
                ]))
            }
            "director_set_only_this_beat" => {
                s.only_this_beat = req.get("enabled").and_then(J::as_bool).unwrap_or(false);
                Ok(BTreeMap::from([("onlyThisBeat".into(), J::Bool(s.only_this_beat))]))
            }
            "director_shift_item_beat" => {
                let key = req.get("key").and_then(J::as_str).unwrap_or("");
                let target = req.get("targetBeat").and_then(J::as_i64).unwrap_or(0).max(0) as usize;
                if parse_target_key(key).is_some() && !s.director_beats.is_empty() {
                    let tb = target.min(s.director_beats.len() - 1);
                    for beat in Arc::make_mut(&mut s.director_beats) {
                        beat.focus.retain(|k| k != key);
                        beat.auto_dismiss_next.retain(|k| k != key);
                    }
                    if !s.director_beats[tb].focus.iter().any(|k| k == key) {
                        Arc::make_mut(&mut s.director_beats)[tb].focus.push(key.to_owned());
                    }
                    mutated = true;
                }
                Ok(BTreeMap::new())
            }
            "director_toggle_only_current" => {
                let key = req.get("key").and_then(J::as_str).unwrap_or("");
                if parse_target_key(key).is_some() && !s.director_beats.is_empty() {
                    let bi = s.director_beat.min(s.director_beats.len() - 1);
                    let beat = &mut Arc::make_mut(&mut s.director_beats)[bi];
                    if beat.auto_dismiss_next.iter().any(|k| k == key) {
                        beat.auto_dismiss_next.retain(|k| k != key);
                    } else {
                        if !beat.focus.iter().any(|k| k == key) {
                            beat.focus.push(key.to_owned());
                        }
                        beat.auto_dismiss_next.push(key.to_owned());
                    }
                    mutated = true;
                }
                Ok(BTreeMap::new())
            }
            "director_step" => {
                let delta = req.get("delta").and_then(J::as_i64).unwrap_or(1);
                if !s.director_beats.is_empty() {
                    let next = (s.director_beat as i64 + delta)
                        .clamp(0, s.director_beats.len() as i64 - 1);
                    s.director_beat = next as usize;
                    s.director_enabled = true;
                    apply_beat_snapshot(s, s.director_beat);
                }
                mutated = true;
                Ok(BTreeMap::from([(
                    "beat".into(),
                    J::Number(s.director_beat as f64),
                )]))
            }
            "director_dismiss_item" => {
                let key = req.get("key").and_then(J::as_str).unwrap_or("");
                if parse_target_key(key).is_some() && !s.director_beats.is_empty() {
                    let bi = s.director_beat.min(s.director_beats.len() - 1);
                    let beat = &mut Arc::make_mut(&mut s.director_beats)[bi];
                    if !beat.dismiss.iter().any(|k| k == key) {
                        beat.dismiss.push(key.to_owned());
                    }
                    mutated = true;
                }
                Ok(BTreeMap::new())
            }
            "director_restore_beat" => {
                if !s.director_beats.is_empty() {
                    apply_beat_snapshot(s, s.director_beat);
                    mutated = true;
                }
                Ok(BTreeMap::from([("restored".into(), J::Bool(true))]))
            }
            "director_mark_dirty" => {
                if s.director_enabled && !s.director_beats.is_empty() {
                    s.director_dirty = true;
                }
                Ok(BTreeMap::from([("dirty".into(), J::Bool(s.director_dirty))]))
            }
            "formula_batch" => {
                let rows = req.get("cards").and_then(J::as_array).unwrap_or(&[]);
                let Some(cards) = rows.iter().map(|r|decode_pinned_formula(r.as_object()?)).collect::<Option<Vec<_>>>() else {
                    return err_vec("算式数据无效");
                };
                let mut unique=std::collections::BTreeSet::new();
                if cards.len()>100 || cards.iter().any(|c|c.expr.chars().count()>256 || !unique.insert(&c.id)) {
                    return err_vec("算式数量、长度或标识无效");
                }
                let old = &s.pinned_formulas;
                for (i,beat) in Arc::make_mut(&mut s.director_beats).iter_mut().enumerate() {
                    let ids=beat.pinned_formula_ids.get_or_insert_with(||old.iter().map(|c|c.id.clone()).collect());
                    ids.retain(|id| unique.contains(id));
                    beat.formula_params.retain(|id,_|unique.contains(id));
                    for card in &cards {
                        let prior=old.iter().find(|p|p.id==card.id);
                        if prior.is_none_or(|p|p.temporary!=card.temporary) {
                            ids.retain(|id|*id!=card.id);
                            if i==s.director_beat || (!card.temporary && i>s.director_beat) {ids.push(card.id.clone());}
                        }
                    }
                }
                s.pinned_formulas=cards;
                save_author_snapshot(s);
                mutated=true;
                Ok(BTreeMap::new())
            }
            "pin_formula" => {
                let expr = req.get("expr").and_then(J::as_str).unwrap_or("").trim().to_owned();
                if expr.is_empty() {
                    return err_vec("算式不能为空");
                }
                let id = req
                    .get("id")
                    .and_then(J::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        let mut n = s.pinned_formulas.len() + 1;
                        while s.pinned_formulas.iter().any(|p| p.id == format!("pf_{n}")) { n += 1; }
                        format!("pf_{n}")
                    });
                if s.director_mode == "author" {
                    let old: Vec<_> = s.pinned_formulas.iter().map(|p| p.id.clone()).collect();
                    for (i, beat) in Arc::make_mut(&mut s.director_beats).iter_mut().enumerate() {
                        let ids = beat.pinned_formula_ids.get_or_insert_with(|| old.clone());
                        if (i == s.director_beat || (i > s.director_beat && !s.only_this_beat)) && !ids.contains(&id) { ids.push(id.clone()); }
                    }
                }
                let x = req.get("x").and_then(J::as_f64).unwrap_or(24.0);
                let y = req.get("y").and_then(J::as_f64).unwrap_or(96.0);
                let scale = req.get("scale").and_then(J::as_str).unwrap_or("M").to_owned();
                let show_exact = req.get("showExact").and_then(J::as_bool).unwrap_or(true);
                let mut param_vals = BTreeMap::new();
                if let Some(pv) = req.get("paramVals").and_then(J::as_object) {
                    for (k, v) in pv {
                        if let Some(num) = v.as_f64() {
                            param_vals.insert(k.clone(), num);
                        }
                    }
                }
                s.pinned_formulas.retain(|p| p.id != id);
                s.pinned_formulas.push(PinnedFormula {
                    sketch: s.draw_layer=="construction", temporary:s.only_this_beat,
                    id: id.clone(),
                    expr,
                    x,
                    y,
                    scale,
                    show_exact,
                    param_vals,
                });
                mutated = true;
                Ok(BTreeMap::from([("id".into(), J::String(id))]))
            }
            "update_pinned_formula" => {
                let id = req.get("id").and_then(J::as_str).unwrap_or("");
                if let Some(pf) = s.pinned_formulas.iter_mut().find(|p| p.id == id) {
                    if let Some(e) = req.get("expr").and_then(J::as_str) { pf.expr = e.to_owned(); }
                    if let Some(x) = req.get("x").and_then(J::as_f64) { pf.x = x; }
                    if let Some(y) = req.get("y").and_then(J::as_f64) { pf.y = y; }
                    if let Some(sc) = req.get("scale").and_then(J::as_str) { pf.scale = sc.to_owned(); }
                    if let Some(ex) = req.get("showExact").and_then(J::as_bool) { pf.show_exact = ex; }
                    if let Some(pv) = req.get("paramVals").and_then(J::as_object) {
                        for (k, v) in pv {
                            if let Some(num) = v.as_f64() {
                                pf.param_vals.insert(k.clone(), num);
                            }
                        }
                        if s.director_enabled {
                            s.director_dirty = true;
                        }
                    }
                    mutated = true;
                }
                Ok(BTreeMap::new())
            }
            "remove_pinned_formula" => {
                let id = req.get("id").and_then(J::as_str).unwrap_or("");
                s.pinned_formulas.retain(|p| p.id != id);
                for beat in Arc::make_mut(&mut s.director_beats) {
                    if let Some(ids) = &mut beat.pinned_formula_ids { ids.retain(|k| k != id); }
                    beat.formula_params.remove(id);
                }
                mutated = true;
                Ok(BTreeMap::new())
            }
            "load_ssot_demo" => match load_ssot_demo_scene(s) {
                Ok(()) => {
                    mutated = true;
                    Ok(BTreeMap::from([
                        ("loaded".into(), J::Bool(true)),
                        ("beatCount".into(), J::Number(s.director_beats.len() as f64)),
                    ]))
                }
                Err(e) => Err(e),
            },
            "director_add_beat" => {
                let title = req
                    .get("title")
                    .and_then(J::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                let callout = req
                    .get("callout")
                    .and_then(J::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                let focus: Vec<String> = req
                    .get("focus")
                    .and_then(J::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(J::as_str)
                            .filter(|k| parse_target_key(k).is_some())
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                let next_idx = s.director_beats.len() + 1;
                advance_geometry(s);
                let glider_ts = capture_glider_ts(s);
                Arc::make_mut(&mut s.director_beats).push(DirectorBeat {
                    id: format!("beat-{next_idx}"),
                    title: if title.is_empty() {
                        format!("第 {next_idx} 步")
                    } else {
                        title
                    },
                    callout,
                    geometry: s.geometry.clone(),
                    sketch_visibility: Some(s.construction_vis.clone()),
                    focus,
                    params: s.board.document().params.clone(),
                    glider_ts,
                    ..Default::default()
                });
                s.director_beat = s.director_beats.len() - 1;
                s.director_enabled = true;
                mutated = true;
                Ok(BTreeMap::from([(
                    "beatCount".into(),
                    J::Number(s.director_beats.len() as f64),
                )]))
            }
            "director_clear" => {
                s.ink.clear();
                s.director_beats = Arc::default();
                s.director_beat = 0;
                s.director_enabled = false;
                s.director_mode = "off".into();
                s.only_this_beat = false;
                mutated = true;
                Ok(BTreeMap::new())
            }
            "set_m11_options" => {
                if let Some(v) = req.get("exactLabels").and_then(J::as_bool) {
                    s.exact_labels = v;
                }
                if let Some(v) = req.get("dualView").and_then(J::as_bool) {
                    s.dual_view = v;
                }
                if let Some(v) = req.get("dualViewCurve").and_then(J::as_i64) {
                    let count = s.board.document().curves.len();
                    s.dual_view_curve = if count == 0 {
                        0
                    } else {
                        (v.max(0) as usize).min(count - 1)
                    };
                }
                if let Some(ord) = req.get("derivOrder").and_then(J::as_i64) {
                    s.deriv_order = if ord >= 2 { 2 } else { 1 };
                }
                if let Some(v) = req.get("continuityTracking").and_then(J::as_bool) {
                    s.continuity_tracking = v;
                    s.board.set_continuity_tracking(v);
                }
                mutated = true;
                Ok(BTreeMap::from([
                    ("exactLabels".into(), J::Bool(s.exact_labels)),
                    ("dualView".into(), J::Bool(s.dual_view)),
                    ("dualViewCurve".into(), J::Number(s.dual_view_curve as f64)),
                    ("derivOrder".into(), J::Number(s.deriv_order as f64)),
                    (
                        "continuityTracking".into(),
                        J::Bool(s.continuity_tracking),
                    ),
                ]))
            }
            "geometry_frame" => crate::free_geometry::frame(&req),
            "geometry_state" => {
                let d = s.board.document();
                let drivers = d.nodes.iter().enumerate().filter_map(|(i,n)| {
                    if n.kind != "glider" || n.nums.len() < 3 { return None; }
                    Some(J::Object(BTreeMap::from([
                        ("id".into(), J::String(d.ids.get(i)?.clone())),
                        ("name".into(), J::String(derived(s).names[i].clone())),
                        ("t".into(), J::Number(n.nums[2])),
                    ])))
                }).collect();
                Ok(BTreeMap::from([
                    ("document".into(), linked_geometry(s).unwrap_or(J::Null)),
                    ("drivers".into(), J::Array(drivers)),
                    ("params".into(), encode_f64_map(&d.params)),
                    ("mode".into(), J::String(s.director_mode.clone())),
                    ("dirty".into(), J::Bool(s.director_dirty)),
                    ("beat".into(), J::Number(s.director_beat as f64)),
                    ("count".into(), J::Number(s.director_beats.len() as f64)),
                    ("layer".into(), J::String(s.draw_layer.clone())),
                    ("vis".into(), J::String(s.construction_vis.clone())),
                    ("only".into(), J::Bool(s.only_this_beat)),
                ]))
            }
            "geometry_commit" => {
                let Some(g @ J::Object(_)) = req.get("document") else {return err_vec("缺少动态几何文档")};
                if g.to_json_string().len() > 131072 {return err_vec("动态几何文档过大")}
                let old = s.geometry.replace(g.clone());
                let previous = s.director_beats.get(s.director_beat).cloned();
                let dirty = s.director_dirty;
                if s.director_mode == "present" { s.director_dirty = true; }
                save_geometry_snapshot(s);
                if encode(s).is_none() || write_geometry_links(s,g).is_err() {
                    s.geometry = old;
                    s.director_dirty = dirty;
                    if let Some(b) = previous {Arc::make_mut(&mut s.director_beats)[s.director_beat] = b;}
                    return err_vec("无法保存，请检查工程大小或联动参数");
                }
                save_author_snapshot(s);
                mutated = true;
                Ok(BTreeMap::new())
            }
            "command_catalog" => {
                Ok(BTreeMap::from([(
                    "catalog".into(),
                    J::String(command_catalog_json().into()),
                )]))
            }
            "render_3d" => {
                let cfg = req.get("cfg").and_then(J::as_str).unwrap_or("{}");
                let json = s.board.world().render_3d(cfg);
                Ok(BTreeMap::from([("result".into(), J::String(json))]))
            }
            "export_3d_tikz" => {
                let cfg = req.get("cfg").and_then(J::as_str).unwrap_or("{}");
                let tikz = s.board.world().export_3d_tikz(cfg);
                Ok(BTreeMap::from([("tikz".into(), J::String(tikz))]))
            }
            "parse_dyn_expr" => {
                let expr = req.get("expr").and_then(J::as_str).unwrap_or("");
                let names = req.get("tokenNamesCsv").and_then(J::as_str).unwrap_or("");
                let dims = req.get("tokenDimsCsv").and_then(J::as_str).unwrap_or("");
                let json = s.board.world().parse_dyn_expr(expr, names, dims);
                Ok(BTreeMap::from([("result".into(), J::String(json))]))
            }
            "eval_dyn_expr" => {
                let expr = req.get("expr").and_then(J::as_str).unwrap_or("");
                let names = req.get("tokenNamesCsv").and_then(J::as_str).unwrap_or("");
                let tvals: Vec<f64> = req
                    .get("tokenVals")
                    .and_then(J::as_array)
                    .map(|a| a.iter().filter_map(J::as_f64).collect())
                    .unwrap_or_default();
                let pnames = req.get("paramNamesCsv").and_then(J::as_str).unwrap_or("");
                let pvals: Vec<f64> = req
                    .get("paramVals")
                    .and_then(J::as_array)
                    .map(|a| a.iter().filter_map(J::as_f64).collect())
                    .unwrap_or_default();
                let keys=names.split(',').map(str::to_owned).collect::<Vec<_>>();
                let params=pnames.split(',').map(str::to_owned).collect::<Vec<_>>();
                let v=smapimath_core::dynexpr::parse_ast(expr,&keys).map(|(ast,_,_)|
                    crate::classroom::value(&ast,&keys,&tvals,&params,&pvals)).unwrap_or(f64::NAN);
                Ok(BTreeMap::from([
                    ("value".into(),if v.is_finite(){J::Number(v)}else{J::Null}),
                    ("exact".into(),J::String(if v.is_finite(){s.board.world().format_exact(v)}else{String::new()})),
                ]))
            }
            "sweep_dyn_exprs" => {
                let driver = req.get("driverIdx").and_then(J::as_i64).unwrap_or(0).max(0) as usize;
                let steps = req.get("steps").and_then(J::as_i64).unwrap_or(96).max(16) as usize;
                let exprs = req.get("exprsSep").and_then(J::as_str).unwrap_or("");
                let names = req.get("tokenNamesCsv").and_then(J::as_str).unwrap_or("");
                let nids: Vec<i32> = req
                    .get("tokenNodeIds")
                    .and_then(J::as_array)
                    .map(|a| a.iter().filter_map(J::as_i64).map(|x| x as i32).collect())
                    .unwrap_or_default();
                let pnames = req.get("paramNamesCsv").and_then(J::as_str).unwrap_or("");
                let pvals: Vec<f64> = req
                    .get("paramVals")
                    .and_then(J::as_array)
                    .map(|a| a.iter().filter_map(J::as_f64).collect())
                    .unwrap_or_default();
                let x_expr = req.get("xExpr").and_then(J::as_str).unwrap_or("");
                let json = crate::classroom::sweep(exprs,names,|all|s.board.world().sweep_dyn_exprs(
                    driver, steps, all, names, &nids, pnames, &pvals, x_expr,
                ));
                Ok(BTreeMap::from([("result".into(), J::String(json))]))
            }
            "fit_all" => {
                let aspect = req.get("aspect").and_then(J::as_f64).unwrap_or(1.5);
                let b = s.board.fit_bounds(view, aspect);
                s.view = b;
                s.fixed_view = true;
                Ok(BTreeMap::from([(
                    "box".into(),
                    J::Array(b.into_iter().map(J::Number).collect()),
                )]))
            }
            "value_table" => {
                let ci = req.get("curve").and_then(J::as_i64).unwrap_or(-1) as usize;
                let start = req.get("start").and_then(J::as_f64).unwrap_or(-2.);
                let end = req.get("end").and_then(J::as_f64).unwrap_or(2.);
                let step = req.get("step").and_then(J::as_f64).unwrap_or(1.);
                let color = req
                    .get("color")
                    .and_then(J::as_str)
                    .map(hex_to_rgb)
                    .unwrap_or_else(|| curve_color(s.board.document(), ci));
                let raw = s.board.world().value_table(ci, start, end, step);
                let mut rows = Vec::new();
                let mut pts = Vec::new();
                for pair in raw.as_chunks::<2>().0 {
                    rows.push(J::Array(vec![
                        if pair[0].is_finite() {
                            J::Number(pair[0])
                        } else {
                            J::Null
                        },
                        if pair[1].is_finite() {
                            J::Number(pair[1])
                        } else {
                            J::Null
                        },
                    ]));
                    if pair[0].is_finite() && pair[1].is_finite() {
                        pts.push([pair[0], pair[1]]);
                    }
                }
                s.table_overlay = Some((pts, color));
                Ok(BTreeMap::from([("rows".into(), J::Array(rows))]))
            }
            "clear_table_overlay" => {
                s.table_overlay = None;
                Ok(BTreeMap::new())
            }
            "export_tikz" => {
                let doc = s.board.document();
                let cache = derived(s);
                let kinds: Vec<String> = doc.nodes.iter().enumerate().map(|(i,n)| {
                    if doc.is_hidden_node(i) || n.kind=="compass" { "omit".into() } else { n.kind.clone() }
                }).collect();
                let tikz = s.board.world().export_tikz(
                    &view,
                    &cache.names,
                    &kinds,
                    !doc.hide_axes,
                    doc.grid != Some(false),
                );
                let zoom=req.get("zoom").and_then(J::as_f64).unwrap_or(62.).clamp(1.,1e6);
                let mut marks=String::new();
                for i in 0..doc.nodes.len() {
                    if doc.is_hidden_node(i) || s.board.value(i)[0]!=0. {continue}
                    for mark in s.board.construction_marks(i,zoom) {
                        let [a,b,c,d]=mark.ends;
                        let style=if mark.auxiliary {"gray!45,thin"} else {"semithick"};
                        marks.push_str(&format!("  \\draw[{style}] ({a:.7},{b:.7}) -- ({c:.7},{d:.7});\n"));
                    }
                }
                let tikz=tikz.replace("\\end{tikzpicture}",&(marks+"\\end{tikzpicture}"));
                Ok(BTreeMap::from([("tikz".into(), J::String(tikz))]))
            }
            _ => Err(format!("未知操作: {action}")),
        };
        match res {
            Ok(mut map) => {
                if mutated {
                    if action=="drive" {
                        if s.history.pending.is_none() { s.history.pending=checkpoint; }
                        if req.get("end").and_then(J::as_bool)==Some(true) {
                            if let Some(old)=s.history.pending.take(){ s.history.push(old); }
                        }
                    } else if let Some(old) = checkpoint { s.history.push(old); }
                    if !action.starts_with("director_") && !matches!(action, "delete" | "clear" | "load_ssot_demo") {
                        record_new_objects(s, prev_nodes_len, prev_curves_len);
                        if matches!(action,"set_construction_vis"|"set_draw_layer") { save_geometry_snapshot(s); }
                        if matches!(action, "set_m11_options" | "update_pinned_formula" | "pin_formula" | "command") {
                            save_author_snapshot(s);
                        }
                    }
                    s.trail.clear();
                    s.rev += 1;
                }
                map.insert("revision".into(), J::Number(s.rev as f64));
                ok_vec(map)
            }
            Err(msg) => err_vec(&msg),
        }
    }))
}

fn describe_node(s: &Session, i: usize, nd: &Node, names: &[String]) -> (String, String, bool, bool) {
    let doc = s.board.document();
    let w = s.board.world();
    let row = s.board.value(i);
    let k = nd.kind.as_str();
    let name = &names[i];
    let label = node_type_label(k);
    let metric = w.metric(i);
    let mut eq = String::new();
    if row[0] != 0. && !is_point_kind(k) {
        return (
            format!("{name} · {label} · {}", error_label(row[0])),
            eq,
            false,
            false,
        );
    }
    let display = if is_point_kind(k) {
        if row[0] != 0. {
            format!("{name} · {label} · {}", error_label(row[0]))
        } else {
            format!(
                "{name} = ({}, {})  {label}",
                fmt_num(row[1]),
                fmt_num(row[2])
            )
        }
    } else {
        match k {
            "noteText" => format!(
                "文字 · {}",
                nd.exprs.first().map(String::as_str).unwrap_or("")
            ),
            "pen" => format!("画笔 · {} 点", nd.stroke.len()),
            "exprScalar" => format!("{name} = {}", fmt_num(metric)),
            "conicEccentricity" => format!("{name} · e = {}", fmt_num(metric)),
            "locus" => {
                let a = nd.nums.first().copied().unwrap_or(0.) as usize;
                let b = nd.nums.get(1).copied().unwrap_or(0.) as usize;
                format!(
                    "{name} · 轨迹({}, {})",
                    names[a],
                    names[b]
                )
            }
            "area" => format!(
                "∫ {} → {} ≈ {}",
                fmt_num(nd.nums[1]),
                fmt_num(nd.nums[2]),
                fmt_num(metric)
            ),
            "dynArea" => format!(
                "∫ {} → {} ≈ {}",
                fmt_num(row[1]),
                fmt_num(row[2]),
                fmt_num(metric)
            ),
            "areaBetween" => format!(
                "∫(f−g) {} → {} ≈ {}",
                fmt_num(row[1]),
                fmt_num(row[2]),
                fmt_num(metric)
            ),
            "deriv" => {
                let f = nd.nums[0] as usize;
                let sym = w.symbolic_derivative(f, 1);
                if sym.is_empty() {
                    format!("{name} = f{}′(x)", f + 1)
                } else {
                    format!("f{}′(x) = {sym}", f + 1)
                }
            }
            "tangent" => format!(
                "切点 x = {}  斜率 ≈ {}",
                fmt_num(nd.nums[1]),
                fmt_num(metric)
            ),
            "dynTangent" => format!("切点 x = {}  斜率 ≈ {}", fmt_num(row[1]), fmt_num(metric)),
            "angle" => format!("{label} {}°", fmt_num(metric)),
            "distance" => format!("{name} · 距离 {}", fmt_num(metric)),
            "measureArea" => format!("{name} · S = {}", fmt_num(metric)),
            "slopeMark" => format!("{name} · k = {}", fmt_num(metric)),
            "segment" => format!("{name} · 长度 {}", fmt_num(metric)),
            "arrow" => format!(
                "向量 ({}, {})",
                fmt_num(row[3] - row[1]),
                fmt_num(row[4] - row[2])
            ),
            _ if is_poly_kind(k) => format!("{name} · 多边形 S = {}", fmt_num(metric)),
            _ if is_fit_kind(k) => format!("{name} · 拟合直线 k = {}", fmt_num(metric)),
            _ if is_chain_kind(k) => format!("{name} · 折线 {} 点", nd.nums.len()),
            _ if is_circle_kind(k) => format!("{name} · {label} r = {}", fmt_num(row[3])),
            _ => format!("{name} · {label}"),
        }
    };
    let form = doc.eq_forms.get(&format!("n{i}")).copied().unwrap_or(0) as usize;
    let can_toggle_eq =
        !is_conic_kind(k) && (is_circle_kind(k) || (is_line_kind(k) && !is_finite_line_kind(k)));
    if is_circle_kind(k) || is_conic_kind(k) || is_line_kind(k) {
        eq = w.format_equation(i, form);
    }
    let editable = matches!(
        k,
        "point" | "area" | "tangent" | "dynTangent" | "dynArea" | "areaBetween"
    );
    (display, eq, editable, can_toggle_eq)
}

fn is_construction_key(layers: &BTreeMap<String, String>, prefix: &str, idx: usize) -> bool {
    layers
        .get(&format!("{prefix}{idx}"))
        .is_some_and(|v| v == "construction")
}

fn build_node_graph(s: &Session) -> (Vec<Vec<usize>>, Vec<bool>, Vec<bool>) {
    let doc = s.board.document();
    let n = doc.nodes.len();
    let mut parents = Vec::with_capacity(n);
    let mut is_constr = Vec::with_capacity(n);
    let mut is_pt = Vec::with_capacity(n);
    for (i, nd) in doc.nodes.iter().enumerate() {
        let pcount = parent_count(&nd.kind);
        let mut ps: Vec<usize> = nd
            .nums
            .iter()
            .take(pcount)
            .filter_map(|&v| {
                if v.is_finite() && v >= 0. && v.fract() == 0. && (v as usize) < n {
                    Some(v as usize)
                } else {
                    None
                }
            })
            .collect();
        if smapimath_core::board::is_dynamic_expr_kind(&nd.kind) {
            ps = s.board.world().node_expr_node_deps(i).into_iter().map(|j| j as usize).collect();
        }
        for &slot in smapimath_core::board::function_slots(&nd.kind) {
            if let Some(&ci)=nd.nums.get(slot) {
                ps.extend(s.board.world().curve_node_deps(ci as usize).into_iter().map(|j|j as usize));
            }
        }
        ps.sort_unstable();
        ps.dedup();
        parents.push(ps);
        is_constr.push(is_construction_key(&s.layers, "n", i));
        is_pt.push(is_point_kind(&nd.kind));
    }
    (parents, is_constr, is_pt)
}

fn remap_session_metadata(s: &mut Session, old_n_ids: &[String], old_f_ids: &[String]) {
    let doc = s.board.document();
    let mut key_map: BTreeMap<String, String> = BTreeMap::new();
    let new_n_pos: BTreeMap<&str, usize> = doc
        .ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    for (old_i, id) in old_n_ids.iter().enumerate() {
        if let Some(&new_i) = new_n_pos.get(id.as_str()) {
            key_map.insert(format!("n{old_i}"), format!("n{new_i}"));
        }
    }
    let new_f_pos: BTreeMap<&str, usize> = doc
        .functions
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    for (old_i, id) in old_f_ids.iter().enumerate() {
        if let Some(&new_i) = new_f_pos.get(id.as_str()) {
            key_map.insert(format!("f{old_i}"), format!("f{new_i}"));
        }
    }
    let old_layers = std::mem::take(&mut s.layers);
    for (k, v) in old_layers {
        if let Some(nk) = key_map.get(&k) {
            s.layers.insert(nk.clone(), v);
        }
    }
    for beat in Arc::make_mut(&mut s.director_beats) {
        beat.focus = beat
            .focus
            .iter()
            .filter_map(|k| key_map.get(k).cloned())
            .collect();
        beat.muted = beat
            .muted
            .iter()
            .filter_map(|k| key_map.get(k).cloned())
            .collect();
        beat.auto_dismiss_next = beat.auto_dismiss_next.iter()
            .filter_map(|k| key_map.get(k).cloned()).collect();
        beat.glider_ts = beat.glider_ts.iter()
            .filter_map(|(k, v)| key_map.get(k).map(|nk| (nk.clone(), *v))).collect();
        beat.dismiss = beat
            .dismiss
            .iter()
            .filter_map(|k| key_map.get(k).cloned())
            .collect();
    }
}

fn str_list(xs: &[String]) -> J {
    J::Array(xs.iter().cloned().map(J::String).collect())
}

fn encode_f64_map(m: &BTreeMap<String, f64>) -> J {
    J::Object(m.iter().map(|(k, v)| (k.clone(), J::Number(*v))).collect())
}

fn decode_f64_map(v: Option<&J>) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    if let Some(obj) = v.and_then(J::as_object) {
        for (k, val) in obj {
            if let Some(num) = val.as_f64() {
                if num.is_finite() {
                    out.insert(k.clone(), num);
                }
            }
        }
    }
    out
}

fn encode_func_viewport(fv: &FuncViewportSpec) -> J {
    J::Object(BTreeMap::from([
        ("open".into(), J::Bool(fv.open)),
        ("expr".into(), J::String(fv.expr.clone())),
        ("title".into(), J::String(fv.title.clone())),
        (
            "compares".into(),
            J::Array(fv.compares.iter().cloned().map(J::String).collect()),
        ),
        ("derivOrder".into(), J::Number(fv.deriv_order as f64)),
        ("traceMode".into(), J::Bool(fv.trace_mode)),
    ]))
}

fn decode_func_viewport(v: Option<&J>) -> Option<FuncViewportSpec> {
    let obj = v.and_then(J::as_object)?;
    Some(FuncViewportSpec {
        open: obj.get("open").and_then(J::as_bool).unwrap_or(false),
        expr: obj.get("expr").and_then(J::as_str).unwrap_or("").to_owned(),
        title: obj.get("title").and_then(J::as_str).unwrap_or("").to_owned(),
        compares: obj
            .get("compares")
            .and_then(J::as_array)
            .map(|a| a.iter().filter_map(J::as_str).map(str::to_owned).collect())
            .unwrap_or_default(),
        deriv_order: if obj.get("derivOrder").and_then(J::as_i64) == Some(2) { 2 } else { 1 },
        trace_mode: obj.get("traceMode").and_then(J::as_bool).unwrap_or(false),
    })
}

fn encode_pinned_formula(pf: &PinnedFormula) -> J {
    let mut m = BTreeMap::from([
        ("id".into(), J::String(pf.id.clone())),
        ("sketch".into(),J::Bool(pf.sketch)),("temporary".into(),J::Bool(pf.temporary)),
        ("expr".into(), J::String(pf.expr.clone())),
        ("x".into(), J::Number(pf.x)),
        ("y".into(), J::Number(pf.y)),
        ("scale".into(), J::String(pf.scale.clone())),
        ("showExact".into(), J::Bool(pf.show_exact)),
    ]);
    if !pf.param_vals.is_empty() {
        m.insert("paramVals".into(), encode_f64_map(&pf.param_vals));
    }
    J::Object(m)
}

fn decode_pinned_formula(obj: &BTreeMap<String, J>) -> Option<PinnedFormula> {
    let id = obj.get("id").and_then(J::as_str)?.to_owned();
    let expr = obj.get("expr").and_then(J::as_str).unwrap_or("").to_owned();
    if expr.is_empty() {
        return None;
    }
    Some(PinnedFormula {
        sketch:obj.get("sketch").and_then(J::as_bool).unwrap_or(false),
        temporary:obj.get("temporary").and_then(J::as_bool).unwrap_or(false),
        id,
        expr,
        x: obj.get("x").and_then(J::as_f64).unwrap_or(24.0),
        y: obj.get("y").and_then(J::as_f64).unwrap_or(96.0),
        scale: obj.get("scale").and_then(J::as_str).unwrap_or("M").to_owned(),
        show_exact: obj.get("showExact").and_then(J::as_bool).unwrap_or(true),
        param_vals: decode_f64_map(obj.get("paramVals")),
    })
}

fn encode_director_beat(b: &DirectorBeat) -> J {
    let mut m = BTreeMap::from([
        ("id".into(), J::String(b.id.clone())),
        ("title".into(), J::String(b.title.clone())),
        ("callout".into(), J::String(b.callout.clone())),
        ("focus".into(), str_list(&b.focus)),
        ("muted".into(), str_list(&b.muted)),
        ("dismiss".into(), str_list(&b.dismiss)),
    ]);
    if let Some(g) = &b.geometry { m.insert("freeGeometry".into(),g.clone()); }
    if let Some(v) = &b.sketch_visibility { m.insert("constructionVis".into(),J::String(v.clone())); }
    if !b.params.is_empty() {
        m.insert("params".into(), encode_f64_map(&b.params));
    }
    if !b.glider_ts.is_empty() {
        m.insert("gliderTs".into(), encode_f64_map(&b.glider_ts));
    }
    if !b.formula_params.is_empty() {
        m.insert(
            "formulaParams".into(),
            J::Object(
                b.formula_params
                    .iter()
                    .map(|(fid, pm)| (fid.clone(), encode_f64_map(pm)))
                    .collect(),
            ),
        );
    }
    if let Some(ids) = &b.pinned_formula_ids {
        m.insert("pinnedFormulaIds".into(), str_list(ids));
    }
    if let Some(fv) = &b.func_viewport {
        m.insert("funcViewport".into(), encode_func_viewport(fv));
    }
    if !b.auto_dismiss_next.is_empty() {
        m.insert("autoDismissNext".into(), str_list(&b.auto_dismiss_next));
    }
    J::Object(m)
}

fn decode_director_beat(
    bo: &BTreeMap<String, J>,
    read_keys: &dyn Fn(&str) -> Vec<String>,
) -> DirectorBeat {
    let mut formula_params = BTreeMap::new();
    if let Some(fp) = bo.get("formulaParams").and_then(J::as_object) {
        for (fid, val) in fp {
            formula_params.insert(fid.clone(), decode_f64_map(Some(val)));
        }
    }
    let pinned_formula_ids = bo.get("pinnedFormulaIds").and_then(J::as_array).map(|a| {
        a.iter()
            .filter_map(J::as_str)
            .map(str::to_owned)
            .collect()
    });
    let auto_dismiss_next = bo
        .get("autoDismissNext")
        .and_then(J::as_array)
        .map(|a| {
            a.iter()
                .filter_map(J::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    DirectorBeat {
        geometry: bo.get("freeGeometry").filter(|g| g.as_object().is_some()).cloned(),
        sketch_visibility: bo.get("constructionVis").and_then(J::as_str)
            .filter(|v| matches!(*v,"visible"|"ghost"|"hidden")).map(str::to_owned),
        id: bo.get("id").and_then(J::as_str).unwrap_or("").to_owned(),
        title: bo.get("title").and_then(J::as_str).unwrap_or("").to_owned(),
        callout: bo.get("callout").and_then(J::as_str).unwrap_or("").to_owned(),
        focus: read_keys("focus"),
        muted: read_keys("muted"),
        dismiss: read_keys("dismiss"),
        params: decode_f64_map(bo.get("params")),
        glider_ts: decode_f64_map(bo.get("gliderTs")),
        formula_params,
        pinned_formula_ids,
        func_viewport: decode_func_viewport(bo.get("funcViewport")),
        auto_dismiss_next,
    }
}

fn capture_glider_ts(s: &Session) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for (i, nd) in s.board.document().nodes.iter().enumerate() {
        if nd.kind == "glider" && nd.nums.len() >= 3 && nd.nums[2].is_finite() {
            out.insert(format!("n{i}"), nd.nums[2]);
        } else if nd.kind == "curvePoint" && nd.nums.len() >= 2 && nd.nums[1].is_finite() {
            out.insert(format!("n{i}"), nd.nums[1]);
        }
    }
    out
}

fn record_new_objects(s: &mut Session, nodes: usize, curves: usize) {
    let doc = s.board.document();
    let keys = (nodes..doc.nodes.len()).map(|i| format!("n{i}"))
        .chain((curves..doc.curves.len()).map(|i| format!("f{i}")));
    for key in keys {
        if s.draw_layer == "construction" {
            s.layers.insert(key.clone(), "construction".into());
            continue;
        }
        if s.director_mode == "author" {
            if let Some(beat) = Arc::make_mut(&mut s.director_beats).get_mut(s.director_beat) {
                if !beat.focus.contains(&key) {
                    beat.focus.push(key.clone());
                }
                if s.only_this_beat && !beat.auto_dismiss_next.contains(&key) {
                    beat.auto_dismiss_next.push(key);
                }
            }
        }
    }
    if nodes < doc.nodes.len() || curves < doc.curves.len() {
        save_author_snapshot(s);
    }
}

// A link uses the persistent construction UUID, never an array index.
fn linked_geometry(s: &Session) -> Option<J> {
    let mut g = s.geometry.clone()?;
    let d = s.board.document();
    if let J::Object(ref mut fields) = g {
        if let Some(i) = fields.get("link").and_then(J::as_str)
            .filter(|v| !v.is_empty()).and_then(|id| d.ids.iter().position(|k| k == id)) {
            if let Some(n) = d.nodes.get(i).filter(|n| n.kind == "glider") {
                if let Some(t) = n.nums.get(2) { fields.insert("t".into(),J::Number(*t)); }
            }
        }
        if fields.get("syncParams").and_then(J::as_bool) == Some(true) {
            if let Some(J::Object(params)) = fields.get_mut("params") {
                for (k,v) in params { if let Some(x) = d.params.get(k) { *v=J::Number(*x); } }
            }
        }
    }
    Some(g)
}

fn write_geometry_links(s:&mut Session,g:&J) -> Result<(),()> {
    let mut d = s.board.document().clone();
    if let Some(id) = g.get("link").and_then(J::as_str).filter(|k| !k.is_empty()) {
        if let Some(i) = d.ids.iter().position(|k| k == id) {
            if let Some(n) = d.nodes.get_mut(i).filter(|n| n.kind=="glider") {
                if let Some(t) = n.nums.get_mut(2) {
                    *t = g.get("t").and_then(J::as_f64).ok_or(())?.clamp(0.,1.);
                }
            }
        }
    }
    if g.get("syncParams").and_then(J::as_bool) == Some(true) {
        for (k,v) in decode_f64_map(g.get("params")) {
            if matches!(k.as_str(),"a"|"b"|"c"|"k"|"m"|"n") && v.abs() <= 1e6 { d.params.insert(k,v); }
        }
    }
    if &d != s.board.document() {
        s.board.replace(d).map_err(|_| ())?;
        s.board.set_continuity_tracking(s.continuity_tracking);
    }
    Ok(())
}

// The outgoing beat keeps its complete snapshot. Only inherited cards are
// copied to the next beat, even when capture originates in the main board.
fn advance_geometry(s: &mut Session) {
    let Some(J::Object(ref mut g)) = s.geometry else {return};
    let mut removed = Vec::new();
    if let Some(J::Array(cards)) = g.get_mut("cards") {
        cards.retain(|card| {
            if card.get("temporary").and_then(J::as_bool) == Some(true) {
                if let Some(expr) = card.get("expr") {removed.push(expr.clone());}
                false
            } else {true}
        });
        removed.retain(|expr| !cards.iter().any(|c| c.get("expr") == Some(expr)));
    }
    for key in ["main", "compare"] {
        if g.get(key).is_some_and(|v| removed.contains(v)) {
            g.insert(key.into(),J::String(String::new()));
        }
    }
    if g.get("main").and_then(J::as_str)==Some("") {
        g.insert("compare".into(),J::String(String::new()));
    }
}

fn save_geometry_snapshot(s:&mut Session) {
    if s.director_mode != "author" { return; }
    if let Some(b) = Arc::make_mut(&mut s.director_beats).get_mut(s.director_beat) {
        b.geometry = s.geometry.clone();
        b.sketch_visibility = Some(s.construction_vis.clone());
    }
}

fn save_author_snapshot(s: &mut Session) {
    save_geometry_snapshot(s);
    if s.director_mode != "author" { return; }
    let gliders = capture_glider_ts(s);
    let Some(beat) = Arc::make_mut(&mut s.director_beats).get_mut(s.director_beat) else { return };
    let doc = s.board.document();
    beat.params = doc.params.clone();
    beat.glider_ts = gliders;
    let fv = beat.func_viewport.get_or_insert_with(Default::default);
    fv.open = s.dual_view && !doc.curves.is_empty();
    fv.expr = doc.curves.get(s.dual_view_curve).cloned().unwrap_or_default();
    fv.deriv_order = s.deriv_order;
    for pf in &s.pinned_formulas {
        if !pf.param_vals.is_empty() && beat.pinned_formula_ids.as_ref().is_none_or(|ids| ids.contains(&pf.id)) {
            beat.formula_params.insert(pf.id.clone(), pf.param_vals.clone());
        }
    }
    s.director_dirty = false;
}

fn apply_beat_snapshot(s: &mut Session, beat_idx: usize) {
    let Some(beat) = s.director_beats.get(beat_idx).cloned() else {
        return;
    };
    s.geometry = beat.geometry.clone();
    if let Some(v) = &beat.sketch_visibility { s.construction_vis = v.clone(); }
    let mut doc = s.board.document().clone();
    let mut doc_changed = false;
    for (k, v) in &beat.params {
        if v.is_finite() {
            doc.params.insert(k.clone(), *v);
            doc_changed = true;
        }
    }
    for (k, t) in &beat.glider_ts {
        if !t.is_finite() {
            continue;
        }
        if let Some(Target::Node(i)) = parse_target_key(k) {
            if let Some(nd) = doc.nodes.get_mut(i) {
                if nd.kind == "glider" && nd.nums.len() >= 3 {
                    nd.nums[2] = *t;
                    doc_changed = true;
                } else if nd.kind == "curvePoint" && nd.nums.len() >= 2 {
                    nd.nums[1] = *t;
                    doc_changed = true;
                }
            }
        }
    }
    if doc_changed {
        let _ = s.board.replace(doc);
    }
    for (fid, pm) in &beat.formula_params {
        if let Some(pf) = s.pinned_formulas.iter_mut().find(|p| &p.id == fid) {
            for (pk, pv) in pm {
                pf.param_vals.insert(pk.clone(), *pv);
            }
        }
    }
    if let Some(fv) = &beat.func_viewport {
        s.deriv_order = fv.deriv_order.clamp(1, 2);
        if let Some(i) = s.board.document().curves.iter().position(|expr| expr == &fv.expr) {
            s.dual_view_curve = i;
        }
        s.dual_view = fv.open && !s.board.document().curves.is_empty();
    }
    s.director_dirty = false;
}

/// Canonical m14 SSOT demo:
/// Beat 1: clean triangle ABC + parabola reference (construction anchors E/F NOT born yet, formulas hidden, dual view CLOSED).
/// Beat 2: formal segment EF appears -> promoted construction anchors E & F inherit Beat 2 birth automatically + pinned formula appears.
/// Beat 3: auto-opens linked dual viewport, shows both formulas (`k=0.5`), restores glider `t=0.62`, anchors auto-dim.
fn load_ssot_demo_scene(s: &mut Session) -> Result<(), String> {
    let raw = r##"{
      "format":"sfgraph","smParallel":1,"version":1,"mode":"geometry","axes":true,
      "params":{"a":1,"b":1,"c":0,"d":1,"k":0.5,"m":1,"n":1,"r":1},
      "curves":["y=x^2/4"],
      "box":[-5.5,5.2,5.5,-3.2],
      "nodes":[
        ["point",-3,0],
        ["point",3,0],
        ["point",0,4],
        ["segment",0,1],
        ["segment",1,2],
        ["segment",2,0],
        ["midpoint",0,2],
        ["glider",4,-1,0.36],
        ["segment",6,7]
      ],
      "names":{"n":["A","B","C","c","a","b","M","P","MP"],"f":["f"]},
      "layers":{"n6":"construction","n7":"construction"},
      "styles":{"n8":["#1d4ed8",4,false,false]},
      "exactLabels":true,
      "pinnedFormulas":[
        {"id":"pf_ssot_sum","expr":"MP","x":24,"y":96,"scale":"L","showExact":true},
        {"id":"pf_ssot_k","expr":"k*MP","x":24,"y":152,"scale":"M","showExact":true,"paramVals":{"k":0.5}}
      ],
      "director":{
        "autoDimming":true,
        "beats":[
          {
            "id":"ssot-1","title":"第 1 步 · 纯净底图",
            "callout":"底图三角形 ABC：晋升锚点 M、P 尚未出生，双视口关闭",
            "focus":["n0","n1","n2","n3","n4","n5"],
            "gliderTs":{"n7":0.36},
            "pinnedFormulaIds":[],
            "funcViewport":{"open":false,"expr":"","title":"","compares":[],"traceMode":false}
          },
          {
            "id":"ssot-2","title":"第 2 步 · 锚点继承出生",
            "callout":"绘制正式线段 MP：草图锚点 M、P 自动继承本镜同步出生",
            "focus":["n8"],
            "gliderTs":{"n7":0.48},
            "pinnedFormulaIds":["pf_ssot_sum"],
            "funcViewport":{"open":false,"expr":"","title":"","compares":[],"traceMode":false}
          },
          {
            "id":"ssot-3","title":"第 3 步 · 双视口联动",
            "callout":"自动展开双视口、还原 t=0.62 与 k=0.5，历史锚点自动退灰",
            "focus":["f0"],
            "gliderTs":{"n7":0.62},
            "params":{"k":0.5},
            "formulaParams":{"pf_ssot_k":{"k":0.5}},
            "pinnedFormulaIds":["pf_ssot_sum","pf_ssot_k"],
            "funcViewport":{"open":true,"expr":"f","title":"导数与自由表达式联动","compares":[],"traceMode":false}
          }
        ]
      }
    }"##;
    let (doc, view) = decode(raw).ok_or_else(|| "SSOT 演示场景解析失败".to_owned())?;
    s.board.replace(doc).map_err(|e| format!("SSOT 场景加载失败: {e:?}"))?;
    s.view = view;
    s.fixed_view = true;
    s.selected = None;
    s.draft = None;
    s.layers.clear();
    s.director_beats = Arc::default();
    s.pinned_formulas.clear();
    apply_session_meta(s, raw);
    s.director_beat = 0;
    s.director_enabled = !s.director_beats.is_empty();
    s.director_mode = if s.director_enabled { "present".into() } else { "off".into() };
    s.exact_labels = true;
    apply_beat_snapshot(s, 0);
    Ok(())
}

fn item_born_beat(s: &Session, key: &str) -> i32 {
    for (bi, beat) in s.director_beats.iter().enumerate() {
        if beat.focus.iter().any(|k| k == key) {
            return bi as i32;
        }
    }
    -1
}

fn node_born_beats(s: &Session) -> Vec<i32> {
    let n = s.board.document().nodes.len();
    let mut born = vec![-1i32; n];
    for (bi, beat) in s.director_beats.iter().enumerate() {
        for key in &beat.focus {
            if let Some(Target::Node(idx)) = parse_target_key(key) {
                if idx < n && born[idx] < 0 {
                    born[idx] = bi as i32;
                }
            }
        }
    }
    born
}

fn derived(s: &Session) -> std::cell::Ref<'_, DerivedSceneCache> {
    let key = (s.rev, s.director_enabled, s.director_auto_dimming, s.director_beat);
    let cache = &s.derived.cache;
    if cache.borrow().as_ref().is_none_or(|c| c.key != key) {
        #[cfg(test)]
        s.derived.builds.set(s.derived.builds.get() + 1);
        let (parents, is_constr, points) = build_node_graph(s);
        let formal_refs = compute_formal_ref_counts(&parents, &is_constr);
        let sketch: Vec<_> = (0..parents.len()).map(|i|
            is_constr[i] && (!points[i] || formal_refs[i] == 0)).collect();
        let effective = smapimath_core::scene::resolve_anchor_effective_beats(
            &parents, &is_constr, &points, &node_born_beats(s));
        let states = build_director_states(s, &is_constr, &points, &formal_refs, &effective, &sketch);
        cache.replace(Some(DerivedSceneCache {
            key, parents, is_constr, points, formal_refs, sketch, states, effective,
            names: node_display_names(s.board.document()),
            only_current: s.director_beats.get(s.director_beat).into_iter()
                .flat_map(|beat| beat.auto_dismiss_next.iter().cloned()).collect(),
        }));
    }
    std::cell::Ref::map(cache.borrow(), |c| c.as_ref().unwrap())
}

fn sketch_nodes(s: &Session) -> std::cell::Ref<'_, Vec<bool>> {
    std::cell::Ref::map(derived(s), |c| &c.sketch)
}

fn director_states_map(s: &Session) -> std::cell::Ref<'_, BTreeMap<String, u8>> {
    std::cell::Ref::map(derived(s), |c| &c.states)
}

fn interactive(s:&Session, prefix:&str, i:usize, snap:bool) -> bool {
    let cache = derived(s);
    if cache.states.get(&format!("{prefix}{i}"))==Some(&0) {return false;}
    let sketch = if prefix=="n" {cache.sketch.get(i).copied().unwrap_or(false)}
        else { is_construction_key(&s.layers,prefix,i) };
    !sketch || s.construction_vis=="visible" || (snap && s.construction_vis=="ghost")
}

fn build_director_states(s: &Session, is_constr: &[bool], is_pt: &[bool],
    formal_refs: &[u32], effective: &[i32], sketch: &[bool]) -> BTreeMap<String, u8> {
    let mut out = BTreeMap::new();
    if !s.director_enabled || s.director_beats.is_empty() {
        return out;
    }
    let doc = s.board.document();
    let curve_count = doc.curves.len();
    // m14 SSOT expects item indices ordered as [curves (0..curve_count), nodes (curve_count..)].
    let mut keys = Vec::with_capacity(curve_count + doc.nodes.len());
    let mut key_to_idx = BTreeMap::new();
    for i in 0..curve_count {
        let k = format!("f{i}");
        key_to_idx.insert(k.clone(), keys.len());
        keys.push(k);
    }
    for i in 0..doc.nodes.len() {
        let k = format!("n{i}");
        key_to_idx.insert(k.clone(), keys.len());
        keys.push(k);
    }
    let map_list = |xs: &[String]| -> Vec<usize> {
        xs.iter()
            .filter_map(|k| key_to_idx.get(k).copied())
            .collect()
    };
    let focus: Vec<Vec<usize>> = s.director_beats.iter().map(|b| map_list(&b.focus)).collect();
    let muted: Vec<Vec<usize>> = s.director_beats.iter().map(|b| map_list(&b.muted)).collect();
    let dismiss: Vec<Vec<usize>> = s.director_beats.iter().enumerate()
        .map(|(i, beat)| {
            let mut ids = map_list(&beat.dismiss);
            if i > 0 {
                ids.extend(map_list(&s.director_beats[i - 1].auto_dismiss_next));
            }
            ids
        })
        .collect();
    let resolved = resolve_director_with_anchors(
        keys.len(),
        curve_count,
        is_constr,
        is_pt,
        formal_refs,
        effective,
        &focus,
        &muted,
        &dismiss,
        s.director_auto_dimming,
        s.director_beat,
    );
    for (k, st) in keys.into_iter().zip(resolved) {
        let unpromoted = match parse_target_key(&k) {
            Some(Target::Node(i)) => sketch[i],
            _ => s.layers.contains_key(&k),
        };
        out.insert(k, if unpromoted {1} else {st});
    }
    out
}

fn blend_with_white(color: [f32; 3], amount: f32) -> [f32; 3] {
    let a = amount.clamp(0.0, 1.0);
    [
        color[0] * a + (1.0 - a),
        color[1] * a + (1.0 - a),
        color[2] * a + (1.0 - a),
    ]
}

fn apply_session_meta(s: &mut Session, text: &str) {
    s.geometry = None;
    s.layers.clear();
    s.construction_vis = "visible".into();
    s.director_beats = Arc::default();
    s.director_beat = 0;
    s.director_enabled = false;
    s.director_mode = "off".into();
    s.only_this_beat = false;
    s.director_dirty = false;
    s.pinned_formulas.clear();
    s.director_auto_dimming = true;
    s.exact_labels = false;
    let Ok(j) = parse(text) else { return };
    s.ink = j.get("beatInk").and_then(J::as_object).into_iter().flatten()
        .filter_map(|(k,v)| Some((k.clone(), v.as_str()?.into()))).collect();
    s.geometry = j.get("freeGeometry").filter(|g| g.as_object().is_some()).cloned();
    if let Some(obj) = j.get("layers").and_then(J::as_object) {
        for (k, v) in obj {
            if parse_target_key(k).is_some() && v.as_str() == Some("construction") {
                s.layers.insert(k.clone(), "construction".into());
            }
        }
    }
    if let Some(vis) = j.get("constructionVis").and_then(J::as_str) {
        if matches!(vis, "visible" | "ghost" | "hidden") {
            s.construction_vis = vis.into();
        }
    }
    if let Some(d) = j.get("director").and_then(J::as_object) {
        if let Some(ad) = d.get("autoDimming").and_then(J::as_bool) {
            s.director_auto_dimming = ad;
        }
        if let Some(arr) = d.get("beats").and_then(J::as_array) {
            for item in arr {
                let Some(bo) = item.as_object() else { continue };
                let read_keys = |name: &str| -> Vec<String> {
                    bo.get(name)
                        .and_then(J::as_array)
                        .map(|xs| {
                            xs.iter()
                                .filter_map(J::as_str)
                                .filter(|k| parse_target_key(k).is_some())
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default()
                };
                Arc::make_mut(&mut s.director_beats).push(decode_director_beat(bo, &read_keys));
            }
        }
    }
    if let Some(arr) = j.get("pinnedFormulas").and_then(J::as_array) {
        s.pinned_formulas.clear();
        for item in arr {
            if let Some(o) = item.as_object() {
                if let Some(pf) = decode_pinned_formula(o) {
                    s.pinned_formulas.push(pf);
                }
            }
        }
    }
    if let Some(ex) = j.get("exactLabels").and_then(J::as_bool) {
        s.exact_labels = ex;
    }
}

#[no_mangle]
pub extern "C" fn sf_math_state(
    h: u64,
    _left: f64,
    _top: f64,
    _right: f64,
    _bottom: f64,
) -> SFBytesResult {
    crate::boundary(Default::default(), || state_impl(h, _left, _top, _right, _bottom))
}

fn state_impl(
    h: u64,
    _left: f64,
    _top: f64,
    _right: f64,
    _bottom: f64,
) -> SFBytesResult {
    owned_bytes(access(h, |s| {
        let doc = s.board.document();
        let w = s.board.world();
        let cache = derived(s);
        let DerivedSceneCache { effective, formal_refs,
            states: dir_states, .. } = &*cache;
        let curves: Vec<J> = doc
            .curves
            .iter()
            .enumerate()
            .map(|(i, raw)| {
                let key = format!("f{i}");
                let st = doc.styles.get(&key);
                let ck = w.metadata(i).first().copied().unwrap_or(0.) as i32;
                let color = rgb_to_hex(curve_color(doc, i));
                let lm = doc.label_modes.get(&key).copied().unwrap_or(0);
                let layer = if is_construction_key(&s.layers, "f", i) {
                    "construction"
                } else {
                    "formal"
                };
                let dstate = dir_states.get(&key).copied().unwrap_or(1);
                let sym_deriv = w.symbolic_derivative(i, 1);
                let sym_deriv2 = w.symbolic_derivative(i, 2);
                let disc: Vec<J> = w
                    .discontinuities(i, s.view[0], s.view[2])
                    .into_iter()
                    .take(16)
                    .map(J::Number)
                    .collect();
                J::Object(BTreeMap::from([
                    ("id".into(), J::String(key.clone())),
                    ("index".into(), J::Number(i as f64)),
                    ("name".into(), J::String(curve_display_name(doc, w, i))),
                    ("raw".into(), J::String(raw.clone())),
                    ("kind".into(), J::Number(ck as f64)),
                    ("color".into(), J::String(color)),
                    ("width".into(), J::Number(st.map_or(2, |x| x.width) as f64)),
                    ("hidden".into(), J::Bool(st.is_some_and(|x| x.hidden))),
                    (
                        "dash".into(),
                        J::Number(
                            st.map_or(if ck == 4 && w.curve_strict(i) { 1 } else { 0 }, |x| x.dash)
                                as f64,
                        ),
                    ),
                    (
                        "fillOpacity".into(),
                        st.and_then(|x| x.fill_opacity)
                            .map(J::Number)
                            .unwrap_or(J::Null),
                    ),
                    ("labelMode".into(), J::Number(lm as f64)),
                    ("strict".into(), J::Bool(ck == 4 && w.curve_strict(i))),
                    ("layer".into(), J::String(layer.into())),
                    ("directorState".into(), J::Number(dstate as f64)),
                    ("bornBeat".into(), J::Number(item_born_beat(s, &key) as f64)),
                    ("onlyCurrentBeat".into(), J::Bool(cache.only_current.contains(&key))),
                    ("symbolicDerivative".into(), J::String(sym_deriv)),
                    ("symbolicDerivative2".into(), J::String(sym_deriv2)),
                    ("discontinuities".into(), J::Array(disc)),
                ]))
            })
            .collect();
        let nodes: Vec<J> = doc
            .nodes
            .iter()
            .enumerate()
            .map(|(i, nd)| {
                let key = format!("n{i}");
                let st = doc.styles.get(&key);
                let (display, eq, editable, can_toggle_eq) = describe_node(s, i, nd, &cache.names);
                let color = rgb_to_hex(node_color(doc, i, nd));
                let row = s.board.value(i);
                let default_lm = if is_point_kind(&nd.kind) {
                    if st.is_some_and(|x| x.hide_label) {
                        0
                    } else {
                        1
                    }
                } else if nd.kind == "angle" {
                    2
                } else {
                    0
                };
                let lm = doc.label_modes.get(&key).copied().unwrap_or(default_lm);
                let is_circle_driver = s.board.circle_driver(i);
                let nums = J::Array(nd.nums.iter().copied().map(J::Number).collect());
                let exprs = J::Array(nd.exprs.iter().cloned().map(J::String).collect());
                let default_dash = if matches!(
                    nd.kind.as_str(),
                    "deriv" | "conicAsymptote" | "conicDirectrix"
                ) {
                    1
                } else {
                    0
                };
                let layer = if is_construction_key(&s.layers, "n", i) {
                    "construction"
                } else {
                    "formal"
                };
                let dstate = dir_states.get(&key).copied().unwrap_or(1);
                let frefs = formal_refs.get(i).copied().unwrap_or(0);
                let exact_x = if row[0] == 0. && row[1].is_finite() {
                    w.format_exact(row[1])
                } else {
                    String::new()
                };
                let exact_y = if row[0] == 0. && row[2].is_finite() {
                    w.format_exact(row[2])
                } else {
                    String::new()
                };
                let exact_pt = if is_point_kind(&nd.kind) && row[0] == 0. {
                    w.format_exact_point(row[1], row[2])
                } else {
                    String::new()
                };
                let exact_metric = if w.metric(i).is_finite() {
                    w.format_exact(w.metric(i))
                } else {
                    String::new()
                };
                J::Object(BTreeMap::from([
                    ("id".into(), J::String(key.clone())),
                    ("index".into(), J::Number(i as f64)),
                    ("type".into(), J::String(nd.kind.clone())),
                    ("name".into(), J::String(cache.names[i].clone())),
                    ("display".into(), J::String(display)),
                    ("equation".into(), J::String(eq)),
                    ("color".into(), J::String(color)),
                    ("width".into(), J::Number(st.map_or(2, |x| x.width) as f64)),
                    ("hidden".into(), J::Bool(st.is_some_and(|x| x.hidden))),
                    (
                        "dash".into(),
                        J::Number(st.map_or(default_dash, |x| x.dash) as f64),
                    ),
                    (
                        "fillOpacity".into(),
                        st.and_then(|x| x.fill_opacity)
                            .map(J::Number)
                            .unwrap_or(J::Null),
                    ),
                    ("labelMode".into(), J::Number(lm as f64)),
                    ("editable".into(), J::Bool(editable)),
                    ("canToggleEq".into(), J::Bool(can_toggle_eq)),
                    (
                        "eqForm".into(),
                        J::Number(doc.eq_forms.get(&format!("n{i}")).copied().unwrap_or(0) as f64),
                    ),
                    ("autoMark".into(),J::Bool(*doc.mark_overrides.get(&key).unwrap_or(&doc.auto_mark))),
                    ("compassMode".into(),J::Number(*doc.compass_overrides.get(&key).unwrap_or(&doc.compass_mode) as f64)),
                    ("foldAngle".into(), s.board.fold_angle(i).map_or(J::Null,J::Number)),
                    ("isLine".into(), J::Bool(is_line_kind(&nd.kind))),
                    ("isPoint".into(), J::Bool(is_point_kind(&nd.kind))),
                    ("isConic".into(), J::Bool(is_conic_kind(&nd.kind))),
                    ("isCircle".into(), J::Bool(is_circle_kind(&nd.kind))),
                    ("isPoly".into(), J::Bool(is_poly_kind(&nd.kind))),
                    (
                        "isFillable".into(),
                        J::Bool(
                            is_poly_kind(&nd.kind)
                                || is_circle_kind(&nd.kind)
                                || matches!(
                                    nd.kind.as_str(),
                                    "angle"
                                        | "sector"
                                        | "circumcirclesector"
                                        | "area"
                                        | "dynArea"
                                        | "areaBetween"
                                ),
                        ),
                    ),
                    ("isDriver".into(), J::Bool(is_circle_driver)),
                    ("layer".into(), J::String(layer.into())),
                    ("formalRefCount".into(), J::Number(frefs as f64)),
                    ("directorState".into(), J::Number(dstate as f64)),
                    ("bornBeat".into(), J::Number(effective[i] as f64)),
                    ("onlyCurrentBeat".into(), J::Bool(cache.only_current.contains(&key))),
                    ("exactX".into(), J::String(exact_x)),
                    ("exactY".into(), J::String(exact_y)),
                    ("exactPoint".into(), J::String(exact_pt)),
                    ("exactMetric".into(), J::String(exact_metric)),
                    ("nums".into(), nums),
                    ("exprs".into(), exprs),
                    (
                        "x".into(),
                        if row[0] == 0. && row[1].is_finite() {
                            J::Number(row[1])
                        } else {
                            J::Null
                        },
                    ),
                    (
                        "y".into(),
                        if row[0] == 0. && row[2].is_finite() {
                            J::Number(row[2])
                        } else {
                            J::Null
                        },
                    ),
                    (
                        "metric".into(),
                        if w.metric(i).is_finite() {
                            J::Number(w.metric(i))
                        } else {
                            J::Null
                        },
                    ),
                ]))
            })
            .collect();
        let sliders: Vec<J> = s
            .board
            .sliders()
            .iter()
            .map(|name| {
                let mut row = vec![J::String(name.clone()), J::Number(w.get_param(name))];
                row.extend(doc.range(name).into_iter().map(J::Number));
                J::Array(row)
            })
            .collect();
        json_vec(J::Object(BTreeMap::from([
            ("revision".into(), J::Number(s.rev as f64)),
            ("canUndo".into(), J::Bool(!s.history.undo.is_empty())),
            ("canRedo".into(), J::Bool(!s.history.redo.is_empty())),
            ("mode".into(), J::String(doc.mode.clone())),
            ("grid".into(), J::Bool(doc.grid != Some(false))),
            ("snapGrid".into(), J::Bool(doc.snap_grid == Some(true))),
            ("axes".into(), J::Bool(!doc.hide_axes)),
            (
                "angleUnit".into(),
                J::String(
                    if doc.angle_deg == Some(true) {
                        "deg"
                    } else {
                        "rad"
                    }
                    .into(),
                ),
            ),
            (
                "selected".into(),
                s.selected.clone().map(J::String).unwrap_or(J::Null),
            ),
            (
                "box".into(),
                J::Array(s.view.into_iter().map(J::Number).collect()),
            ),
            ("curves".into(), J::Array(curves)),
            ("nodes".into(), J::Array(nodes)),
            ("sliders".into(), J::Array(sliders)),
            ("drawLayer".into(), J::String(s.draw_layer.clone())),
            (
                "constructionVis".into(),
                J::String(s.construction_vis.clone()),
            ),
            ("autoMark".into(), J::Bool(doc.auto_mark)),
            ("compassMode".into(), J::Number(doc.compass_mode as f64)),
            ("exactLabels".into(), J::Bool(s.exact_labels)),
            ("dualView".into(), J::Bool(s.dual_view)),
            ("dualViewCurve".into(), J::Number(s.dual_view_curve as f64)),
            ("derivOrder".into(), J::Number(s.deriv_order as f64)),
            ("continuityTracking".into(), J::Bool(s.continuity_tracking)),
            (
                "pinnedFormulas".into(),
                J::Array(s.pinned_formulas.iter().map(encode_pinned_formula).collect()),
            ),
            (
                "director".into(),
                J::Object(BTreeMap::from([
                    ("enabled".into(), J::Bool(s.director_enabled)),
                    ("mode".into(), J::String(s.director_mode.clone())),
                    ("onlyThisBeat".into(), J::Bool(s.only_this_beat)),
                    ("autoDimming".into(), J::Bool(s.director_auto_dimming)),
                    ("dirty".into(), J::Bool(s.director_dirty)),
                    ("beat".into(), J::Number(s.director_beat as f64)),
                    (
                        "beats".into(),
                        J::Array(
                            s.director_beats
                                .iter()
                                .map(encode_director_beat)
                                .collect(),
                        ),
                    ),
                ])),
            ),
        ])))
    }))
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Stroke {
    endpoints: [f32; 4],
    style: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<Stroke>() == 32);

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct FillVertex {
    pos: [f32; 2],
    pad: [f32; 2],
    color: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<FillVertex>() == 32);

#[no_mangle]
pub unsafe extern "C" fn sf_math_view(h: u64, p: *mut f64) -> i32 {
    crate::boundary(-1, || {
        if p.is_null() || !p.is_aligned() {
            return -1;
        }
        access(h, |s| {
            std::ptr::copy_nonoverlapping(s.view.as_ptr(), p, 4);
            1
        })
    })
}

fn dash_pattern(dash: u8) -> &'static [f64] {
    match dash {
        1 => &[8., 5.],
        2 => &[2., 4.],
        3 => &[10., 4., 2., 4.],
        _ => &[],
    }
}

fn emit_dashed_polyline(
    samples: &[f64],
    closed: bool,
    dash: u8,
    z: f64,
    bounds: [f64; 4],
    mut draw: impl FnMut(f64, f64, f64, f64),
) {
    let [l, t, r, bot] = bounds;
    let pattern = dash_pattern(dash);
    let mut remaining = 65536usize;
    let mut emit_seg = |x: f64, y: f64, u: f64, v: f64, phase: &mut f64| {
        if remaining == 0 {
            return;
        }
        let (dx, dy) = (u - x, v - y);
        let length = dx.hypot(dy) * z;
        if !length.is_finite() || length == 0. {
            *phase = 0.;
            return;
        }
        let mut lo = 0.0_f64;
        let mut hi = 1.0_f64;
        for (d, a_min, a_max, start) in [(dx, l - 1., r + 1., x), (dy, bot - 1., t + 1., y)] {
            if d == 0. {
                if start < a_min || start > a_max {
                    *phase = 0.;
                    return;
                }
            } else {
                let a = (a_min - start) / d;
                let b = (a_max - start) / d;
                lo = lo.max(a.min(b));
                hi = hi.min(a.max(b));
            }
        }
        if hi <= lo {
            *phase = 0.;
            return;
        }
        if pattern.is_empty() {
            draw(x + lo * dx, y + lo * dy, x + hi * dx, y + hi * dy);
            remaining -= 1;
            return;
        }
        let period: f64 = pattern.iter().sum();
        let start = lo * length;
        let span = (hi - lo) * length;
        let mut pos = (*phase + start).rem_euclid(period);
        let mut d = 0.0_f64;
        while d < span && remaining > 0 {
            let mut acc = 0.0;
            let mut idx = 0usize;
            for (k, &seg_len) in pattern.iter().enumerate() {
                if pos < acc + seg_len {
                    idx = k;
                    break;
                }
                acc += seg_len;
            }
            let step = (acc + pattern[idx] - pos).min(span - d);
            if idx % 2 == 0 && step > 0. {
                let a = lo + d / length;
                let b = lo + (d + step) / length;
                draw(x + a * dx, y + a * dy, x + b * dx, y + b * dy);
                remaining -= 1;
            }
            d += step;
            pos = (pos + step).rem_euclid(period);
        }
        *phase = (*phase + length).rem_euclid(period);
    };

    let mut phase = 0.0;
    let mut first: Option<[f64; 2]> = None;
    let mut prev: Option<[f64; 2]> = None;
    for pair in samples.as_chunks::<2>().0 {
        let (x, y) = (pair[0], pair[1]);
        if !x.is_finite() || !y.is_finite() {
            if closed {
                if let (Some(a), Some(b)) = (prev, first) {
                    emit_seg(a[0], a[1], b[0], b[1], &mut phase);
                }
            }
            first = None;
            prev = None;
            phase = 0.;
            continue;
        }
        if first.is_none() {
            first = Some([x, y]);
        }
        if let Some(p) = prev {
            emit_seg(p[0], p[1], x, y, &mut phase);
        }
        prev = Some([x, y]);
    }
    if closed {
        if let (Some(a), Some(b)) = (prev, first) {
            emit_seg(a[0], a[1], b[0], b[1], &mut phase);
        }
    }
}

fn draw_draft(
    draft: &DraftPreview,
    z: f64,
    bounds: [f64; 4],
    mut emit: impl FnMut(f64, f64, f64, f64, f32, [f32; 3]),
) {
    let blue = [0.035, 0.427, 0.820];
    let mut emit_circle = |cx: f64, cy: f64, r: f64, dash: u8| {
        if !r.is_finite() || r <= 1e-6 {
            return;
        }
        let steps = ((r * z).sqrt() * 6.).ceil().clamp(24., 256.) as usize;
        let mut pts = Vec::with_capacity((steps + 1) * 2);
        for j in 0..=steps {
            let (s, c) = (std::f64::consts::TAU * j as f64 / steps as f64).sin_cos();
            pts.push(cx + r * c);
            pts.push(cy + r * s);
        }
        emit_dashed_polyline(&pts, false, dash, z, bounds, |x, y, u, v| {
            emit(x, y, u, v, 0.9, blue)
        });
    };
    if draft.tool == "pen" && draft.stroke.len() >= 2 {
        let flat: Vec<f64> = draft.stroke.iter().flat_map(|p| [p[0], p[1]]).collect();
        emit_dashed_polyline(&flat, false, 0, z, bounds, |x, y, u, v| {
            emit(x, y, u, v, 1.0, [0.157, 0.310, 0.502])
        });
        return;
    }
    for &[x, y] in &draft.anchors {
        emit_circle(x, y, 9. / z, 0);
    }
    let mut pts = draft.anchors.clone();
    if let Some(c) = draft.cursor {
        pts.push(c);
    }
    if pts.len() < 2 {
        return;
    }
    let (a, b) = (pts[0], pts[1]);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let d = dx.hypot(dy);
    match draft.tool.as_str() {
        "circle" | "compass" if pts.len() == 2 && draft.tool == "circle" => {
            emit_circle(a[0], a[1], d, 1);
            emit_dashed_polyline(
                &[a[0], a[1], b[0], b[1]],
                false,
                1,
                z,
                bounds,
                |x, y, u, v| emit(x, y, u, v, 0.9, blue),
            );
        }
        "compass" if pts.len() >= 3 => emit_circle(pts[2][0], pts[2][1], d, 1),
        "semicircle" => {
            let (mx, my) = ((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5);
            let start = dy.atan2(dx) + std::f64::consts::PI;
            let mut poly = Vec::with_capacity(66);
            for j in 0..=32 {
                let ang = start + std::f64::consts::PI * j as f64 / 32.;
                poly.extend([mx + 0.5 * d * ang.cos(), my + 0.5 * d * ang.sin()]);
            }
            emit_dashed_polyline(&poly, false, 1, z, bounds, |x, y, u, v| {
                emit(x, y, u, v, 0.9, blue)
            });
        }
        "ellipse" if pts.len() >= 3 && d > 1e-4 => {
            let c = d * 0.5;
            let p = pts[2];
            let semi_a =
                ((p[0] - a[0]).hypot(p[1] - a[1]) + (p[0] - b[0]).hypot(p[1] - b[1])) * 0.5;
            if semi_a > c + 1e-4 {
                let semi_b = (semi_a * semi_a - c * c).sqrt();
                let (ux, uy) = (dx / d, dy / d);
                let (nx, ny) = (-uy, ux);
                let (mx, my) = ((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5);
                let mut poly = Vec::with_capacity(130);
                for j in 0..=64 {
                    let (s, cs) = (std::f64::consts::TAU * j as f64 / 64.).sin_cos();
                    poly.extend([
                        mx + semi_a * cs * ux + semi_b * s * nx,
                        my + semi_a * cs * uy + semi_b * s * ny,
                    ]);
                }
                emit_dashed_polyline(&poly, false, 1, z, bounds, |x, y, u, v| {
                    emit(x, y, u, v, 0.9, blue)
                });
            }
        }
        _ => {
            let flat: Vec<f64> = pts.iter().flat_map(|p| [p[0], p[1]]).collect();
            let closed = matches!(draft.tool.as_str(), "polygon" | "many") && pts.len() >= 3;
            // Match the final stroke for direct drawing. Keep construction guides dashed.
            let guide = !matches!(
                draft.tool.as_str(),
                "segment" | "line" | "ray" | "arrow" | "polygon" | "many" | "chain"
            );
            emit_dashed_polyline(&flat, closed, u8::from(guide), z, bounds, |x, y, u, v| {
                emit(x, y, u, v, 0.9, blue)
            });
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sf_math_frame(
    h: u64,
    w: f64,
    height: f64,
    cx: f64,
    cy: f64,
    z: f64,
    hx: f64,
    hy: f64,
    r: f64,
    p: *mut Stroke,
    cap: u32,
) -> i32 {
    crate::boundary(-1, || frame_impl(h, w, height, cx, cy, z, hx, hy, r, p, cap))
}

unsafe fn frame_impl(
    h: u64,
    w: f64,
    height: f64,
    cx: f64,
    cy: f64,
    z: f64,
    hx: f64,
    hy: f64,
    r: f64,
    p: *mut Stroke,
    cap: u32,
) -> i32 {
    if !(1.0..=16384.).contains(&w)
        || !(1.0..=16384.).contains(&height)
        || !(1.0..=1e6).contains(&z)
        || ![cx, cy, hx, hy, r]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= 1e7)
        || cap > 2_000_000
        || p.is_null()
        || !p.is_aligned()
    {
        return -1;
    }
    access(h, |s| {
        s.board.set_grid_scale(sf_math_grid_step(z), 10. / z);
        let b = &s.board;
        let doc = b.document();
        let (l, t, right, bot) = (
            cx - w / (2. * z),
            cy + height / (2. * z),
            cx + w / (2. * z),
            cy - height / (2. * z),
        );
        let bounds = [l, t, right, bot];
        let mut count = 0usize;
        // SAFETY: the ABI requires cap writable aligned slots. The checks above
        // bound the byte length. Only read entries after emit has initialized them.
        let slots = std::slice::from_raw_parts_mut(p.cast::<std::mem::MaybeUninit<Stroke>>(), cap as usize);
        let revealing = s.director_mode=="present" && s.reveal<1.;
        let focused = std::cell::Cell::new(false);
        let mut focus_indices=Vec::new();
        let mut emit = |x: f64, y: f64, u: f64, v: f64, radius: f32, color: [f32; 3]| {
            let (sx, sy, su, sv) = (
                (x - cx) * z + w * 0.5,
                (cy - y) * z + height * 0.5,
                (u - cx) * z + w * 0.5,
                (cy - v) * z + height * 0.5,
            );
            if ![sx, sy, su, sv].iter().all(|a| a.is_finite()) {
                return;
            }
            let (mut a, mut bb) = (0.0_f64, 1.0_f64);
            for (d, start, end) in [
                (su - sx, -10. - sx, w + 10. - sx),
                (sv - sy, -10. - sy, height + 10. - sy),
            ] {
                if d == 0. {
                    if start > 0. || end < 0. {
                        return;
                    }
                } else {
                    let (i, j) = (start / d, end / d);
                    a = a.max(i.min(j));
                    bb = bb.min(i.max(j));
                }
            }
            if a > bb {
                return;
            }
            let end = [
                sx + a * (su - sx),
                sy + a * (sv - sy),
                sx + bb * (su - sx),
                sy + bb * (sv - sy),
            ];
            if end.iter().any(|v| !v.is_finite() || v.abs() > 2e4) {
                return;
            }
            if count < cap as usize {
                if revealing && focused.get() { focus_indices.push(count); }
                slots[count].write(Stroke {
                    endpoints: end.map(|x| x as f32),
                    style: [color[0], color[1], color[2], radius],
                });
            }
            count = count.saturating_add(1);
        };
        let step = sf_math_grid_step(z);
        let grid = [0.91, 0.935, 0.968];
        let axis = [0.55, 0.61, 0.69];
        if doc.grid != Some(false) {
            for i in (l / step).ceil() as i64..=(right / step).floor() as i64 {
                let x = i as f64 * step;
                emit(x, t, x, bot, 0.4, grid);
            }
            for i in (bot / step).ceil() as i64..=(t / step).floor() as i64 {
                let y = i as f64 * step;
                emit(l, y, right, y, 0.4, grid);
            }
        }
        if !doc.hide_axes {
            emit(0., t, 0., bot, 0.65, axis);
            emit(l, 0., right, 0., 0.65, axis);
            // Crisp axis arrowheads matching svg.js
            let arr = 8. / z;
            let wing = 4. / z;
            emit(right - arr, wing, right, 0., 0.65, axis);
            emit(right - arr, -wing, right, 0., 0.65, axis);
            emit(-wing, t - arr, 0., t, 0.65, axis);
            emit(wing, t - arr, 0., t, 0.65, axis);
        }
        let preview = (r > 0.).then(|| b.snap(hx, hy, r));
        let orange = [0.96, 0.45, 0.07];
        let halo = [0.58, 0.77, 0.99];
        let sel_key = s.selected.as_deref();
        let dir_states = director_states_map(s);
        let sketch = sketch_nodes(s);
        let constr_vis = if s.peeking && s.construction_vis=="hidden" { "ghost" } else { s.construction_vis.as_str() };

        // Curves (all 5 kinds: explicit, parametric, polar, implicit, inequality boundaries)
        for i in 0..doc.curves.len() {
            if doc.is_hidden_curve(i) {
                continue;
            }
            let key = format!("f{i}");
            let is_constr = is_construction_key(&s.layers, "f", i);
            if is_constr && constr_vis == "hidden" {
                continue;
            }
            let dstate = dir_states.get(&key).copied().unwrap_or(1);
            focused.set(dstate==1 && !is_constr);
            if s.director_enabled && dstate == 0 {
                continue;
            }
            let st = doc.styles.get(&key);
            let ck = b.world().metadata(i).first().copied().unwrap_or(0.) as i32;
            let mut radius = st.map_or(1.25, |x| x.width as f32 * 0.5);
            let mut dash = st.map_or(
                if ck == 4 && b.world().curve_strict(i) {
                    1
                } else {
                    0
                },
                |x| x.dash,
            );
            let mut color = if preview.is_some_and(|(n, _)| match n[0] as i32 {
                10 => n[1] == i as f64,
                12 => n[1] == i as f64 || n[2] == i as f64,
                13 => n[2] == i as f64,
                _ => false,
            }) {
                orange
            } else {
                curve_color(doc, i)
            };
            if is_constr {
                if constr_vis == "ghost" {
                    color = blend_with_white([0.392,0.455,0.545], 0.20);
                    radius = (radius * 0.85).max(0.75);
                } else {
                    color = [0.392,0.455,0.545];
                }
                if dash == 0 {
                    dash = 1;
                }
            } else if s.director_enabled && dstate == 2 {
                color = [0.580,0.639,0.722];
            }
            let samples = b.world().plot(i, &bounds, z * 2., false);
            if sel_key == Some(key.as_str()) {
                emit_dashed_polyline(&samples, false, dash, z, bounds, |x, y, u, v| {
                    emit(x, y, u, v, radius + 3.0, halo);
                });
            }
            emit_dashed_polyline(&samples, false, dash, z, bounds, |x, y, u, v| {
                emit(x, y, u, v, radius, color);
            });
        }

        focused.set(false);
        // Orbit trail
        for (p, q) in s.trail.iter().zip(s.trail.iter().skip(1)) {
            emit(p[0], p[1], q[0], q[1], 1.65, [0.97, 0.42, 0.12]);
        }

        // Non-point nodes first, then points on top
        for points in [false, true] {
            for (i, nd) in doc.nodes.iter().enumerate() {
                if doc.is_hidden_node(i) {
                    continue;
                }
                let k = nd.kind.as_str();
                if matches!(
                    k,
                    "exprScalar"
                        | "conicEccentricity"
                        | "noteText"
                        | "area"
                        | "dynArea"
                        | "areaBetween"
                        | "distance" | "lineAngle"
                        | "measureArea"
                        | "slopeMark"
                ) {
                    continue;
                }
                let is_pt = is_point_kind(k);
                if points != is_pt {
                    continue;
                }
                let [status, x, y, u, v] = b.value(i);
                if status != 0. {
                    continue;
                }
                let key = format!("n{i}");
                let is_constr = sketch[i];
                if is_constr && constr_vis == "hidden" {
                    continue;
                }
                let dstate = dir_states.get(&key).copied().unwrap_or(1);
            focused.set(dstate==1 && !is_constr);
                if s.director_enabled && dstate == 0 {
                    continue;
                }
                let st = doc.styles.get(&key);
                let is_selected = sel_key == Some(key.as_str());
                let width_rad = st.map_or(if k == "locus" { 1.1 } else { 1.0 }, |x| {
                    x.width as f32 * 0.5
                });
                let default_dash = if is_constr
                    || matches!(k, "deriv" | "conicAsymptote" | "conicDirectrix")
                {
                    1
                } else {
                    0
                };
                let dash = st.map_or(default_dash, |x| x.dash);
                let mut color = if preview.is_some_and(|(m, _)| match m[0] as i32 {
                    9 | 13 => m[1] == i as f64,
                    8 => m[1] == i as f64 || m[2] == i as f64,
                    _ => false,
                }) {
                    orange
                } else {
                    s.highlight.get(&key).copied().unwrap_or_else(||node_color(doc, i, nd))
                };
                if is_constr {
                    color = if constr_vis == "ghost" {
                        blend_with_white([0.392,0.455,0.545], 0.20)
                    } else {
                        [0.392,0.455,0.545]
                    };
                } else if s.director_enabled && dstate == 2 {
                    color = [0.580,0.639,0.722];
                }
                for mark in b.construction_marks(i,z) {
                    let [a,b,c,d]=mark.ends;
                    if mark.auxiliary {emit(a,b,c,d,0.55,[0.726,0.755,0.795])}
                    else {emit(a,b,c,d,0.85,color)}
                }
                if is_pt {
                    let is_draggable = matches!(k, "point" | "glider" | "curvePoint");
                    let pr = st.map_or(
                        if is_draggable { 4.8 } else { 3.2 },
                        |x| x.width as f32 + (if is_draggable { 2.5 } else { 1.2 }),
                    );
                    let active = is_draggable && (is_selected || b.dragged_node() == Some(i));
                    let pr = if active { pr * 1.16 } else { pr };
                    if is_draggable && !is_constr && !(s.director_enabled && dstate == 2) {
                        // Negative radius marks a translucent point halo in the stroke buffer.
                        emit(x, y, x, y, -(pr + if active { 5.0 } else { 3.8 }), color);
                    }
                    emit(x, y, x, y, pr, color);
                    if is_constr {
                        emit(x, y, x, y, (pr - 2.0).max(1.4), [1.; 3]);
                    }
                    continue;
                }
                match k {
                    "deriv" => {
                        let samples = b.world().plot(nd.nums[0] as usize, &bounds, z * 2., true);
                        if is_selected {
                            emit_dashed_polyline(&samples, false, dash, z, bounds, |a, b, c, d| {
                                emit(a, b, c, d, width_rad + 3., halo)
                            });
                        }
                        emit_dashed_polyline(&samples, false, dash, z, bounds, |a, b, c, d| {
                            emit(a, b, c, d, width_rad, color)
                        });
                    }
                    "locus" => {
                        let samples = b.locus_samples(i);
                        if is_selected {
                            emit_dashed_polyline(samples, false, dash, z, bounds, |a, b, c, d| {
                                emit(a, b, c, d, width_rad + 3., halo)
                            });
                        }
                        emit_dashed_polyline(samples, false, dash, z, bounds, |a, b, c, d| {
                            emit(a, b, c, d, 1.4, color)
                        });
                    }
                    "pen" => {
                        let flat: Vec<f64> = nd.stroke.iter().flat_map(|q| [q[0], q[1]]).collect();
                        if is_selected {
                            emit_dashed_polyline(&flat, false, dash, z, bounds, |a, b, c, d| {
                                emit(a, b, c, d, width_rad + 3., halo)
                            });
                        }
                        emit_dashed_polyline(&flat, false, dash, z, bounds, |a, b, c, d| {
                            emit(a, b, c, d, width_rad, color)
                        });
                    }
                    "segment" => {
                        if is_selected {
                            emit_dashed_polyline(
                                &[x, y, u, v],
                                false,
                                dash,
                                z,
                                bounds,
                                |a, b, c, d| emit(a, b, c, d, width_rad + 3., halo),
                            );
                        }
                        emit_dashed_polyline(
                            &[x, y, u, v],
                            false,
                            dash,
                            z,
                            bounds,
                            |a, b, c, d| emit(a, b, c, d, width_rad, color),
                        );
                    }
                    "arrow" => {
                        if is_selected {
                            emit(x, y, u, v, width_rad + 3., halo);
                        }
                        emit_dashed_polyline(
                            &[x, y, u, v],
                            false,
                            dash,
                            z,
                            bounds,
                            |a, b, c, d| emit(a, b, c, d, width_rad, color),
                        );
                        let (dx, dy) = (u - x, v - y);
                        let len = dx.hypot(dy);
                        if len > 1e-9 {
                            let scale = 10. / (len * z);
                            for j in [-0.42_f64, 0.42_f64] {
                                emit(
                                    u,
                                    v,
                                    u + (-dx + j * dy) * scale,
                                    v + (-dy - j * dx) * scale,
                                    width_rad,
                                    color,
                                );
                            }
                        }
                    }
                    _ if is_line_kind(k) => {
                        let (dx, dy) = (u - x, v - y);
                        let denom = dx * dx + dy * dy;
                        if denom < 1e-20 {
                            continue;
                        }
                        let a = ((cx - x) * dx + (cy - y) * dy) / denom;
                        let span = w.hypot(height) / (z * denom.sqrt());
                        let lo = if k == "ray" {
                            (a - span).max(0.)
                        } else {
                            a - span
                        };
                        if lo > a + span {
                            continue;
                        }
                        let pts = [
                            x + lo * dx,
                            y + lo * dy,
                            x + (a + span) * dx,
                            y + (a + span) * dy,
                        ];
                        if is_selected {
                            emit_dashed_polyline(&pts, false, dash, z, bounds, |a, b, c, d| {
                                emit(a, b, c, d, width_rad + 3., halo)
                            });
                        }
                        emit_dashed_polyline(&pts, false, dash, z, bounds, |a, b, c, d| {
                            emit(a, b, c, d, width_rad, color)
                        });
                    }
                    "compass" => continue,
                    _ if is_circle_kind(k) => {
                        let steps = ((u * z).sqrt() * 7.).ceil().clamp(32., 4096.) as usize;
                        let mut poly = Vec::with_capacity((steps + 1) * 2);
                        for j in 0..=steps {
                            let (sn, cs) =
                                (std::f64::consts::TAU * j as f64 / steps as f64).sin_cos();
                            poly.extend([x + u * cs, y + u * sn]);
                        }
                        if is_selected {
                            emit_dashed_polyline(&poly, false, dash, z, bounds, |a, b, c, d| {
                                emit(a, b, c, d, width_rad + 3., halo)
                            });
                        }
                        emit_dashed_polyline(&poly, false, dash, z, bounds, |a, b, c, d| {
                            emit(a, b, c, d, width_rad, color)
                        });
                    }
                    _ if is_poly_kind(k)
                        || is_chain_kind(k)
                        || is_arc_kind(k)
                        || is_conic_kind(k)
                        || k == "angle" =>
                    {
                        let raw_path = if is_conic_kind(k) {
                            b.world().path_in_box(i, &bounds, z * 2.)
                        } else {
                            b.world().path(i)
                        };
                        let is_sector = matches!(k, "sector" | "circumcirclesector" | "angle")
                            && !(k == "angle" && (b.world().metric(i) - 90.).abs() < 1e-3);
                        let mut poly =
                            Vec::with_capacity(raw_path.len() + if is_sector { 2 } else { 0 });
                        if is_sector {
                            poly.extend([x, y]);
                        }
                        poly.extend(raw_path);
                        let closed = is_poly_kind(k) || is_sector;
                        if is_selected {
                            emit_dashed_polyline(&poly, closed, dash, z, bounds, |a, b, c, d| {
                                emit(a, b, c, d, width_rad + 3., halo)
                            });
                        }
                        emit_dashed_polyline(&poly, closed, dash, z, bounds, |a, b, c, d| {
                            emit(a, b, c, d, width_rad, color)
                        });
                    }
                    _ => {}
                }
            }
        }

        focused.set(false);
        // Value-table overlay markers
        if let Some((pts, color)) = &s.table_overlay {
            for &[x, y] in pts {
                emit(x, y, x, y, 5.0, *color);
                emit(x, y, x, y, 3.0, [1.; 3]);
            }
        }

        // Live draft preview
        if let Some(draft) = &s.draft {
            draw_draft(draft, z, bounds, &mut emit);
        }

        // Snap hover ring
        if let Some((_, [x, y])) = preview {
            emit(x, y, x, y, 7., orange);
        }
        let result = frame_count(count, slots.len());
        if result < 0 { return result; }
        if !focus_indices.is_empty() {
            // Every index in this prefix was written once by emit.
            let strokes = &mut slots[..count];
            let length=|line:&Stroke| {
                let [x,y,u,v]=line.endpoints;
                (u-x).hypot(v-y).max(1.) as f64
            };
            let mut remaining=s.reveal*focus_indices.iter().map(|&i|length(strokes[i].assume_init_ref())).sum::<f64>();
            for i in focus_indices {
                let line = strokes[i].assume_init_mut();
                let n=length(line);
                let f=(remaining/n).clamp(0.,1.) as f32;
                if f==0. {line.style[3]=0.;}
                let [x,y,u,v]=line.endpoints;
                line.endpoints=[x,y,x+(u-x)*f,y+(v-y)*f];
                remaining-=n;
            }
        }
        drop((dir_states, sketch));
        if !s.fixed_view {
            s.view = [l, t, right, bot];
        }
        result
    })
}

#[no_mangle]
pub unsafe extern "C" fn sf_math_deriv_frame(
    h: u64,
    curve_index: u32,
    w: f64,
    height: f64,
    cx: f64,
    cy: f64,
    z: f64,
    cursor_x: f64,
    p: *mut Stroke,
    cap: u32,
) -> i32 {
    crate::boundary(-1, || deriv_frame_impl(h, curve_index, w, height, cx, cy, z, cursor_x, p, cap))
}

unsafe fn deriv_frame_impl(
    h: u64,
    curve_index: u32,
    w: f64,
    height: f64,
    cx: f64,
    cy: f64,
    z: f64,
    cursor_x: f64,
    p: *mut Stroke,
    cap: u32,
) -> i32 {
    if !(1.0..=16384.).contains(&w)
        || !(1.0..=16384.).contains(&height)
        || !(1.0..=1e6).contains(&z)
        || ![cx, cy].iter().all(|v| v.is_finite() && v.abs() <= 1e7)
        || cap > 2_000_000
        || p.is_null()
        || !p.is_aligned()
    {
        return -1;
    }
    access(h, |s| {
        let doc = s.board.document();
        let ci = curve_index as usize;
        if ci >= doc.curves.len() {
            return 0;
        }
        let (l, t, right, bot) = (
            cx - w / (2. * z),
            cy + height / (2. * z),
            cx + w / (2. * z),
            cy - height / (2. * z),
        );
        let bounds = [l, t, right, bot];
        let mut count = 0usize;
        let mut emit = |x: f64, y: f64, u: f64, v: f64, radius: f32, color: [f32; 3]| {
            let (sx, sy, su, sv) = (
                (x - cx) * z + w * 0.5,
                (cy - y) * z + height * 0.5,
                (u - cx) * z + w * 0.5,
                (cy - v) * z + height * 0.5,
            );
            if ![sx, sy, su, sv].iter().all(|a| a.is_finite()) {
                return;
            }
            let (mut a, mut bb) = (0.0_f64, 1.0_f64);
            for (d, start, end) in [
                (su - sx, -10. - sx, w + 10. - sx),
                (sv - sy, -10. - sy, height + 10. - sy),
            ] {
                if d == 0. {
                    if start > 0. || end < 0. {
                        return;
                    }
                } else {
                    let (i, j) = (start / d, end / d);
                    a = a.max(i.min(j));
                    bb = bb.min(i.max(j));
                }
            }
            if a > bb {
                return;
            }
            let end = [
                sx + a * (su - sx),
                sy + a * (sv - sy),
                sx + bb * (su - sx),
                sy + bb * (sv - sy),
            ];
            if end.iter().any(|v| !v.is_finite() || v.abs() > 2e4) {
                return;
            }
            if count < cap as usize {
                p.add(count).write(Stroke {
                    endpoints: end.map(|x| x as f32),
                    style: [color[0], color[1], color[2], radius],
                });
            }
            count = count.saturating_add(1);
        };
        let step = sf_math_grid_step(z);
        let grid = [0.92, 0.94, 0.97];
        let axis = [0.55, 0.61, 0.69];
        for i in (l / step).ceil() as i64..=(right / step).floor() as i64 {
            let x = i as f64 * step;
            emit(x, t, x, bot, 0.35, grid);
        }
        for i in (bot / step).ceil() as i64..=(t / step).floor() as i64 {
            let y = i as f64 * step;
            emit(l, y, right, y, 0.35, grid);
        }
        emit(0., t, 0., bot, 0.6, axis);
        emit(l, 0., right, 0., 0.6, axis);
        // Exact discontinuity asymptotes
        for dx in s.board.world().discontinuities(ci, l, right) {
            emit_dashed_polyline(&[dx, bot, dx, t], false, 1, z, bounds, |a, b, c, d| {
                emit(a, b, c, d, 0.75, [0.94, 0.27, 0.27]);
            });
        }
        let order = s.deriv_order;
        let eval_order = |x: f64| -> f64 {
            if order >= 2 {
                let h = (1e-3 / z.max(1.0) * 60.0).clamp(1e-4, 5e-3);
                let d1 = s.board.world().derivative(ci, x + h);
                let d0 = s.board.world().derivative(ci, x - h);
                if d1.is_finite() && d0.is_finite() {
                    (d1 - d0) / (2.0 * h)
                } else {
                    f64::NAN
                }
            } else {
                s.board.world().derivative(ci, x)
            }
        };
        if order >= 2 {
            let color = [0.06, 0.65, 0.47]; // emerald f''(x)
            let steps = ((w as usize).clamp(120, 640)).max(200);
            let mut prev: Option<(f64, f64)> = None;
            let y_span = (t - bot).max(1.0);
            for k in 0..=steps {
                let x = l + (right - l) * (k as f64 / steps as f64);
                let y = eval_order(x);
                if y.is_finite() && y.abs() < 1e6 {
                    if let Some((px, py)) = prev {
                        if (y - py).abs() < y_span * 1.5 {
                            emit(px, py, x, y, 1.35, color);
                        }
                    }
                    prev = Some((x, y));
                } else {
                    prev = None;
                }
            }
        } else {
            let color = [0.49, 0.23, 0.93]; // violet f'(x)
            let samples = s.board.world().plot(ci, &bounds, z * 2., true);
            emit_dashed_polyline(&samples, false, 0, z, bounds, |a, b, c, d| {
                emit(a, b, c, d, 1.35, color);
            });
        }
        if cursor_x.is_finite() && cursor_x >= l && cursor_x <= right {
            emit_dashed_polyline(
                &[cursor_x, bot, cursor_x, t],
                false,
                1,
                z,
                bounds,
                |a, b, c, d| emit(a, b, c, d, 0.75, [0.96, 0.45, 0.07]),
            );
            let dy = eval_order(cursor_x);
            if dy.is_finite() && dy >= bot && dy <= t {
                emit(cursor_x, dy, cursor_x, dy, 4.8, [0.96, 0.45, 0.07]);
                emit(cursor_x, dy, cursor_x, dy, 2.5, [1.; 3]);
            }
        }
        frame_count(count, cap as usize)
    })
}

struct FillTarget {
    out: *mut FillVertex,
    cap: usize,
    count: usize,
    cx: f64,
    cy: f64,
    w: f64,
    h: f64,
    z: f64,
}

impl FillTarget {
    fn push_tri(&mut self, a: [f64; 2], b: [f64; 2], c: [f64; 2], color: [f32; 4]) {
        let to_scr = |p: [f64; 2]| {
            [
                (p[0] - self.cx) * self.z + self.w * 0.5,
                (self.cy - p[1]) * self.z + self.h * 0.5,
            ]
        };
        let (sa, sb, sc) = (to_scr(a), to_scr(b), to_scr(c));
        if [sa, sb, sc]
            .iter()
            .flatten()
            .any(|v| !v.is_finite() || v.abs() > 1e5)
        {
            return;
        }
        if self.count + 3 <= self.cap {
            unsafe {
                self.out.add(self.count).write(FillVertex {
                    pos: [sa[0] as f32, sa[1] as f32],
                    pad: [0.; 2],
                    color,
                });
                self.out.add(self.count + 1).write(FillVertex {
                    pos: [sb[0] as f32, sb[1] as f32],
                    pad: [0.; 2],
                    color,
                });
                self.out.add(self.count + 2).write(FillVertex {
                    pos: [sc[0] as f32, sc[1] as f32],
                    pad: [0.; 2],
                    color,
                });
            }
        }
        self.count = self.count.saturating_add(3);
    }
}

fn signed_area(pts: &[[f64; 2]]) -> f64 {
    let mut s = 0.;
    let n = pts.len();
    for i in 0..n {
        let j = (i + 1) % n;
        s += pts[i][0] * pts[j][1] - pts[j][0] * pts[i][1];
    }
    s * 0.5
}

fn point_in_tri(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    let cross = |o: [f64; 2], u: [f64; 2], v: [f64; 2]| {
        (u[0] - o[0]) * (v[1] - o[1]) - (u[1] - o[1]) * (v[0] - o[0])
    };
    cross(a, b, p) >= -1e-12 && cross(b, c, p) >= -1e-12 && cross(c, a, p) >= -1e-12
}

fn triangulate_poly(raw: &[[f64; 2]], mut emit_tri: impl FnMut([f64; 2], [f64; 2], [f64; 2])) {
    let n = raw.len();
    if n < 3 {
        return;
    }
    // Convex cell polygons from marching squares (<= 6 vertices)
    if n <= 6 {
        for i in 1..(n - 1) {
            emit_tri(raw[0], raw[i], raw[i + 1]);
        }
        return;
    }
    // ExplicitY inequality ribbons end with (last_x, cap), (first_x, cap)
    let cap_y = raw[n - 1][1];
    if n >= 6
        && (raw[n - 1][1] - raw[n - 2][1]).abs() < 1e-12
        && (raw[n - 1][0] - raw[0][0]).abs() < 1e-9
        && (raw[n - 2][0] - raw[n - 3][0]).abs() < 1e-9
    {
        for i in 0..(n - 3) {
            let a = raw[i];
            let b = raw[i + 1];
            let ac = [a[0], cap_y];
            let bc = [b[0], cap_y];
            emit_tri(a, b, bc);
            emit_tri(a, bc, ac);
        }
        return;
    }
    // General simple polygon: ear clipping with bounded safety loop
    let mut pts: Vec<[f64; 2]> = raw.to_vec();
    if signed_area(&pts) < 0. {
        pts.reverse();
    }
    let mut guard = pts.len() * pts.len() + 16;
    while pts.len() > 3 && guard > 0 {
        guard -= 1;
        let m = pts.len();
        let mut clipped = false;
        for i in 0..m {
            let prev = pts[(i + m - 1) % m];
            let cur = pts[i];
            let next = pts[(i + 1) % m];
            let cross =
                (cur[0] - prev[0]) * (next[1] - prev[1]) - (cur[1] - prev[1]) * (next[0] - prev[0]);
            if cross <= 1e-12 {
                continue;
            }
            let ear = (0..m).all(|j| {
                j == i
                    || j == (i + m - 1) % m
                    || j == (i + 1) % m
                    || !point_in_tri(pts[j], prev, cur, next)
            });
            if ear {
                emit_tri(prev, cur, next);
                pts.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if pts.len() == 3 {
        emit_tri(pts[0], pts[1], pts[2]);
    } else {
        for i in 1..(pts.len().saturating_sub(1)) {
            emit_tri(pts[0], pts[i], pts[i + 1]);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sf_math_fills(
    h: u64,
    w: f64,
    height: f64,
    cx: f64,
    cy: f64,
    z: f64,
    vertices: *mut FillVertex,
    cap: u32,
) -> i32 {
    crate::boundary(-1, || fills_impl(h, w, height, cx, cy, z, vertices, cap))
}

unsafe fn fills_impl(
    h: u64,
    w: f64,
    height: f64,
    cx: f64,
    cy: f64,
    z: f64,
    vertices: *mut FillVertex,
    cap: u32,
) -> i32 {
    if !(1.0..=16384.).contains(&w)
        || !(1.0..=16384.).contains(&height)
        || !(1.0..=1e6).contains(&z)
        || ![cx, cy].iter().all(|v| v.is_finite() && v.abs() <= 1e7)
        || cap > 4_000_000
        || (cap > 0 && (vertices.is_null() || !vertices.is_aligned()))
    {
        return -1;
    }
    access(h, |s| {
        let b = &s.board;
        let doc = b.document();
        let (l, t, right, bot) = (
            cx - w / (2. * z),
            cy + height / (2. * z),
            cx + w / (2. * z),
            cy - height / (2. * z),
        );
        let bounds = [l, t, right, bot];
        let mut target = FillTarget {
            out: vertices,
            cap: cap as usize,
            count: 0,
            cx,
            cy,
            w,
            h: height,
            z,
        };

        let states = director_states_map(s);
        // 1. Inequality fills
        for i in 0..doc.curves.len() {
            if doc.is_hidden_curve(i) || states.get(&format!("f{i}"))==Some(&0)
                || is_construction_key(&s.layers,"f",i) && s.construction_vis!="visible"
                || b.world().metadata(i).first().copied().unwrap_or(0.) as i32 != 4
            {
                continue;
            }
            let key = format!("f{i}");
            let op = doc
                .styles
                .get(&key)
                .and_then(|st| st.fill_opacity)
                .unwrap_or(0.22) as f32;
            if op <= 0. {
                continue;
            }
            let rgb = curve_color(doc, i);
            let rgba = [rgb[0], rgb[1], rgb[2], op];
            let raw = b.world().fill_region(i, &bounds, z * 2.);
            let mut poly = Vec::new();
            let mut flush = |poly: &mut Vec<[f64; 2]>| {
                triangulate_poly(poly, |a, bb, c| {
                    target.push_tri(a, bb, c, rgba);
                });
                poly.clear();
            };
            for pair in raw.as_chunks::<2>().0 {
                if pair[0].is_finite() && pair[1].is_finite() {
                    poly.push([pair[0], pair[1]]);
                } else if !poly.is_empty() {
                    flush(&mut poly);
                }
            }
            if !poly.is_empty() {
                flush(&mut poly);
            }
        }

        let sketch = sketch_nodes(s);
        // 2. Node fills (areas, polygons, sectors, angles, filled circles)
        for (i, nd) in doc.nodes.iter().enumerate() {
            if doc.is_hidden_node(i) || sketch[i] || states.get(&format!("n{i}"))==Some(&0) {
                continue;
            }
            let [status, x, y, u, _] = b.value(i);
            if status != 0. {
                continue;
            }
            let key = format!("n{i}");
            let st = doc.styles.get(&key);
            let k = nd.kind.as_str();
            let rgb = if st.is_some() {
                node_color(doc, i, nd)
            } else if matches!(k, "area" | "dynArea" | "areaBetween") {
                [0.188, 0.686, 0.612]
            } else {
                [0.271, 0.553, 0.929]
            };
            match k {
                "area" | "dynArea" => {
                    let op = st.and_then(|x| x.fill_opacity).unwrap_or(0.24) as f32;
                    let (a_x, b_x) = if k == "area" {
                        (nd.nums[1].min(nd.nums[2]), nd.nums[1].max(nd.nums[2]))
                    } else {
                        (x.min(y), x.max(y))
                    };
                    let lo = a_x.max(l);
                    let hi = b_x.min(right);
                    if hi <= lo || op <= 0. {
                        continue;
                    }
                    let f_idx = nd.nums[0] as usize;
                    let steps = (((hi - lo) * z / 3.).ceil() as usize).clamp(16, 320);
                    let rgba = [rgb[0], rgb[1], rgb[2], op];
                    let mut px = lo;
                    let mut py = b.world().eval(f_idx, px).clamp(bot - 2., t + 2.);
                    for j in 1..=steps {
                        let nx = lo + (hi - lo) * j as f64 / steps as f64;
                        let ny = b.world().eval(f_idx, nx);
                        if py.is_finite() && ny.is_finite() {
                            let nyc = ny.clamp(bot - 2., t + 2.);
                            target.push_tri([px, 0.], [nx, 0.], [nx, nyc], rgba);
                            target.push_tri([px, 0.], [nx, nyc], [px, py], rgba);
                            py = nyc;
                        } else {
                            py = ny;
                        }
                        px = nx;
                    }
                }
                "areaBetween" => {
                    let op = st.and_then(|x| x.fill_opacity).unwrap_or(0.24) as f32;
                    let lo = x.min(y).max(l);
                    let hi = x.max(y).min(right);
                    if hi <= lo || op <= 0. {
                        continue;
                    }
                    let f_idx = nd.nums[0] as usize;
                    let g_idx = nd.nums[1] as usize;
                    let steps = (((hi - lo) * z / 3.).ceil() as usize).clamp(16, 240);
                    let rgba = [rgb[0], rgb[1], rgb[2], op];
                    let mut px = lo;
                    let mut p1 = b.world().eval(f_idx, px);
                    let mut p2 = b.world().eval(g_idx, px);
                    for j in 1..=steps {
                        let nx = lo + (hi - lo) * j as f64 / steps as f64;
                        let n1 = b.world().eval(f_idx, nx);
                        let n2 = b.world().eval(g_idx, nx);
                        if [p1, p2, n1, n2].iter().all(|v| v.is_finite()) {
                            target.push_tri([px, p1], [nx, n1], [nx, n2], rgba);
                            target.push_tri([px, p1], [nx, n2], [px, p2], rgba);
                        }
                        px = nx;
                        p1 = n1;
                        p2 = n2;
                    }
                }
                _ if is_poly_kind(k) => {
                    let back=b.fold_angle(i).is_some_and(|a|a>90.);
                    let rgb=if back {[0.42,0.54,0.68]} else {rgb};
                    let op = st.and_then(|x| x.fill_opacity).unwrap_or(0.18) as f32;
                    if op <= 0. {
                        continue;
                    }
                    let pts: Vec<[f64; 2]> = b.world().path(i).as_chunks::<2>().0.to_vec();
                    let rgba = [rgb[0], rgb[1], rgb[2], op];
                    triangulate_poly(&pts, |a, bb, c| {
                        target.push_tri(a, bb, c, rgba);
                    });
                }
                "sector" | "circumcirclesector" | "angle" => {
                    if k == "angle" && (b.world().metric(i) - 90.).abs() < 1e-3 {
                        continue;
                    }
                    let op = st.and_then(|x| x.fill_opacity).unwrap_or(0.18) as f32;
                    if op <= 0. {
                        continue;
                    }
                    let pts: Vec<[f64; 2]> = b.world().path(i).as_chunks::<2>().0.to_vec();
                    let rgba = [rgb[0], rgb[1], rgb[2], op];
                    for pair in pts.windows(2) {
                        target.push_tri([x, y], pair[0], pair[1], rgba);
                    }
                }
                _ if is_circle_kind(k) => {
                    let Some(op) = st.and_then(|x| x.fill_opacity).map(|v| v as f32) else {
                        continue;
                    };
                    if op <= 0. || u <= 1e-6 {
                        continue;
                    }
                    let steps = ((u * z).sqrt() * 5.).ceil().clamp(24., 180.) as usize;
                    let rgba = [rgb[0], rgb[1], rgb[2], op];
                    let mut prev = [x + u, y];
                    for j in 1..=steps {
                        let (sn, cs) = (std::f64::consts::TAU * j as f64 / steps as f64).sin_cos();
                        let next = [x + u * cs, y + u * sn];
                        target.push_tri([x, y], prev, next, rgba);
                        prev = next;
                    }
                }
                _ => {}
            }
        }
        frame_count(target.count, target.cap)
    })
}

#[no_mangle]
pub extern "C" fn sf_math_labels(
    h: u64,
    w: f64,
    height: f64,
    cx: f64,
    cy: f64,
    z: f64,
) -> SFBytesResult {
    crate::boundary(Default::default(), || {
        let mut items=vec![];
        visit_labels(h,w,height,cx,cy,z,|key,text,x,y,color,size|{
            items.push(J::Object(BTreeMap::from([
                ("key".into(),J::String(key)),("text".into(),J::String(text)),("x".into(),J::Number(x)),
                ("y".into(),J::Number(y)),("color".into(),J::String(color)),("size".into(),J::Number(size)),
            ])));
        });
        owned_bytes(json_vec(J::Array(items)))
    })
}

#[no_mangle]
pub extern "C" fn sf_math_visit_labels(h:u64,w:f64,height:f64,cx:f64,cy:f64,z:f64,ctx:*mut std::ffi::c_void,
    visit:extern "C" fn(*mut std::ffi::c_void,*const u8,usize,f64,f64,f64,u32)) {
    crate::boundary(Default::default(), || {
        visit_labels(h,w,height,cx,cy,z,|_,text,x,y,color,size| {
            let rgb=u32::from_str_radix(color.trim_start_matches('#'),16).unwrap_or(0x142136);
            visit(ctx,text.as_ptr(),text.len(),x,y,size,rgb);
        });
    })
}

fn visit_labels(h:u64,w:f64,height:f64,cx:f64,cy:f64,z:f64,mut sink:impl FnMut(String,String,f64,f64,String,f64)) {
    access(h,|s| {
        if !(1.0..=16384.).contains(&w)
            || !(1.0..=16384.).contains(&height)
            || !(1.0..=1e6).contains(&z)
        {
            return;
        }
        let b = &s.board;
        let doc = b.document();
        let world = b.world();
        let (l, t, right, bot) = (
            cx - w / (2. * z),
            cy + height / (2. * z),
            cx + w / (2. * z),
            cy - height / (2. * z),
        );
        let bounds = [l, t, right, bot];
        let to_scr = |wx: f64, wy: f64| ((wx - cx) * z + w * 0.5, (cy - wy) * z + height * 0.5);

        let mut push_label =
            |key: String, text: String, sx: f64, sy: f64, color: String, size: f64| {
                if text.is_empty()
                    || !sx.is_finite()
                    || !sy.is_finite()
                    || sx < -40.
                    || sx > w + 40.
                    || sy < -24.
                    || sy > height + 24.
                {
                    return;
                }
                sink(key,text,sx,sy,color,size);
            };

        let cache = derived(s);
        let sketch = &cache.sketch;
        let node_dir_states = &cache.states;
        // Precompute neighbor unit vectors in screen space for external angle bisector label placement.
        let mut pt_neighbors: BTreeMap<usize, Vec<(f64, f64)>> = BTreeMap::new();
        let mut record_edge = |a: usize, b_idx: usize| {
            let va = b.value(a);
            let vb = b.value(b_idx);
            if va[0] != 0. || vb[0] != 0. {
                return;
            }
            let (ax, ay) = to_scr(va[1], va[2]);
            let (bx, by) = to_scr(vb[1], vb[2]);
            let dx = bx - ax;
            let dy = by - ay;
            let len = (dx * dx + dy * dy).sqrt();
            if len > 2. {
                pt_neighbors.entry(a).or_default().push((dx / len, dy / len));
                pt_neighbors.entry(b_idx).or_default().push((-dx / len, -dy / len));
            }
        };
        for (ei, end) in doc.nodes.iter().enumerate() {
            if doc.is_hidden_node(ei) || (sketch[ei] && s.construction_vis != "visible") {
                continue;
            }
            let dstate = node_dir_states.get(&format!("n{ei}")).copied().unwrap_or(1);
            if s.director_enabled && dstate == 0 {
                continue;
            }
            let ek = end.kind.as_str();
            if matches!(ek, "segment" | "line" | "ray" | "vector") && end.nums.len() >= 2 {
                let (p0, p1) = (end.nums[0] as i64, end.nums[1] as i64);
                if p0 >= 0 && p1 >= 0 && (p0 as usize) < doc.nodes.len() && (p1 as usize) < doc.nodes.len() {
                    record_edge(p0 as usize, p1 as usize);
                }
            } else if is_poly_kind(ek) && end.nums.len() >= 2 {
                let ids: Vec<usize> = end.nums.iter().filter_map(|&n| {
                    let v = n as i64;
                    if v >= 0 && (v as usize) < doc.nodes.len() { Some(v as usize) } else { None }
                }).collect();
                for k_idx in 0..ids.len() {
                    record_edge(ids[k_idx], ids[(k_idx + 1) % ids.len()]);
                }
            }
        }
        for (i, nd) in doc.nodes.iter().enumerate() {
            if doc.is_hidden_node(i)
                || matches!(nd.kind.as_str(), "exprScalar" | "conicEccentricity")
            {
                continue;
            }
            if sketch[i] && s.construction_vis != "visible" {
                continue;
            }
            let dstate = node_dir_states.get(&format!("n{i}")).copied().unwrap_or(1);
            if s.director_enabled && dstate == 0 {
                continue;
            }
            let [status, x, y, u, v] = b.value(i);
            if status != 0. {
                continue;
            }
            let key = format!("n{i}");
            let st = doc.styles.get(&key);
            let k = nd.kind.as_str();
            if k=="foldPoint" {
                let [_,a,b,..]=b.value(nd.nums[0] as usize);
                if (x-a).hypot(y-b)*z<12. {continue}
            }
            let metric = world.metric(i);
            let (ox, oy) = doc
                .label_offsets
                .get(&key)
                .map_or((0., 0.), |o| (o[0], o[1]));
            let (px, py) = to_scr(x, y);
            if matches!(k, "noteText" | "distance" | "lineAngle" | "measureArea" | "slopeMark") {
                let text = match k {
                    "noteText" => nd.exprs.first().cloned().unwrap_or_default(),
                    "lineAngle"=>format!("{}°",fmt_num(metric)),
                    "distance" => fmt_num(metric),
                    "slopeMark" => format!("k = {}", fmt_num(metric)),
                    _ => format!("S = {}", fmt_num(metric)),
                };
                let color = rgb_to_hex(node_color(doc, i, nd));
                let size = if k == "noteText" { 17. } else { 14. };
                push_label(key, text, px + 4. + ox, py - 14. + oy, color, size);
                continue;
            }
            let default_lm = if is_point_kind(k) {
                if st.is_some_and(|x| x.hide_label) {
                    0
                } else {
                    1
                }
            } else if k == "angle" {
                2
            } else {
                0
            };
            let lm = doc.label_modes.get(&key).copied().unwrap_or(default_lm);
            if lm == 0 {
                continue;
            }
            let name = cache.names[i].clone();
            let val = if lm == 1 {
                String::new()
            } else if is_point_kind(k) {
                if s.exact_labels {
                    let ep = world.format_exact_point(x, y);
                    if !ep.is_empty() {
                        ep
                    } else {
                        format!("({}, {})", fmt_num(x), fmt_num(y))
                    }
                } else {
                    format!("({}, {})", fmt_num(x), fmt_num(y))
                }
            } else if k == "angle" {
                format!("{}°", fmt_num(metric))
            } else if k == "segment" {
                fmt_num(metric)
            } else if is_circle_kind(k) {
                format!("r = {}", fmt_num(u))
            } else if is_poly_kind(k) {
                format!("S = {}", fmt_num(metric))
            } else if is_line_kind(k) && metric.is_finite() {
                format!("k = {}", fmt_num(metric))
            } else {
                String::new()
            };
            let text = match lm {
                1 => name,
                2 => {
                    if val.is_empty() {
                        name
                    } else {
                        val
                    }
                }
                _ => {
                    if val.is_empty() {
                        name
                    } else {
                        format!("{name} = {val}")
                    }
                }
            };
            let (mut lx, mut ly) = (px + 8., py - 18.);
            if is_point_kind(k) {
                if let Some(dirs) = pt_neighbors.get(&i).filter(|v| !v.is_empty()) {
                    let (mut sx_v, mut sy_v) = (0., 0.);
                    for &(dx, dy) in dirs {
                        sx_v += dx;
                        sy_v += dy;
                    }
                    let mag = (sx_v * sx_v + sy_v * sy_v).sqrt();
                    let (ox_dir, oy_dir) = if mag > 1e-3 {
                        (-sx_v / mag, -sy_v / mag)
                    } else {
                        // Collinear fallback: perpendicular normal
                        let (dx, dy) = dirs[0];
                        (-dy, dx)
                    };
                    lx = px + ox_dir * 15. - 4.;
                    ly = py + oy_dir * 15. - 6.;
                }
            }
            if is_finite_line_kind(k) {
                let (qx, qy) = to_scr(u, v);
                lx = (px + qx) * 0.5 + 6.;
                ly = (py + qy) * 0.5 - 12.;
            } else if is_circle_kind(k) {
                let r_px = u * z;
                lx = px + r_px * 0.72 + 6.;
                ly = py - r_px * 0.72 - 12.;
            } else if is_poly_kind(k) {
                let path = world.path(i);
                let mut sx = 0.;
                let mut sy = 0.;
                let mut cnt = 0usize;
                for q in path.as_chunks::<2>().0 {
                    if q[0].is_finite() && q[1].is_finite() {
                        sx += q[0];
                        sy += q[1];
                        cnt += 1;
                    }
                }
                if cnt > 0 {
                    let c = to_scr(sx / cnt as f64, sy / cnt as f64);
                    lx = c.0 - 16.;
                    ly = c.1 - 8.;
                }
            }
            push_label(
                key,
                text,
                lx + ox,
                ly + oy,
                "#142136".into(),
                if is_point_kind(k) { 14. } else { 13. },
            );
        }

        for (i, raw) in doc.curves.iter().enumerate() {
            if doc.is_hidden_curve(i) {
                continue;
            }
            let key = format!("f{i}");
            let lm = doc.label_modes.get(&key).copied().unwrap_or(0);
            if lm == 0 {
                continue;
            }
            let samples = world.plot(i, &bounds, z, false);
            let cname = curve_display_name(doc, world, i);
            let (ox, oy) = doc
                .label_offsets
                .get(&key)
                .map_or((0., 0.), |o| (o[0], o[1]));
            for q in samples.as_chunks::<2>().0 {
                if !q[0].is_finite() || !q[1].is_finite() {
                    continue;
                }
                let (sx, sy) = to_scr(q[0], q[1]);
                if sx > 18. && sx < w - 80. && sy > 20. && sy < height - 24. {
                    let text = match lm {
                        1 => cname,
                        2 => raw.clone(),
                        _ => format!("{cname}: {raw}"),
                    };
                    push_label(
                        key,
                        text,
                        sx + 6. + ox,
                        sy - 16. + oy,
                        rgb_to_hex(curve_color(doc, i)),
                        13.,
                    );
                    break;
                }
            }
        }
    })
}

#[no_mangle]
pub extern "C" fn sf_math_grid_step(z: f64) -> f64 {
    crate::boundary(Default::default(), || {
        if !(1.0..=1e6).contains(&z) {
            return 0.;
        }
        let base = 10f64.powf((40. / z).log10().floor());
        [1., 2., 5., 10.]
            .into_iter()
            .map(|x| x * base)
            .find(|x| x * z >= 40.)
            .unwrap_or(10. * base)
    })
}

#[cfg(test)]
mod tests {
    use crate::sf_bytes_free;
    use super::*;

    #[test]
    fn cross_thread_session_lifetime() {
        let h = std::thread::spawn(|| sf_math_create()).join().unwrap();
        assert_eq!(sf_math_revision(h), 1);
        let weak = Arc::downgrade(&LIVE.lock().unwrap()[&h]);
        std::thread::spawn(move || sf_math_destroy(h)).join().unwrap();
        assert_eq!(sf_math_revision(h), 0);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn shared_history_storage() {
        let h = sf_math_create();
        access(h, |s| {
            s.ink.insert("*".into(), "a".repeat(LIMIT - 1024).into());
            for i in 0..64 {
                s.history.push(s.checkpoint());
                s.exact_labels = i % 2 == 0;
            }
            assert_eq!(s.history.undo.len(), 64);
            assert_eq!(Arc::strong_count(&s.ink["*"]), 65);
            assert_eq!(Arc::strong_count(&s.board.snapshot()), 66);
            assert_eq!(Arc::strong_count(&s.director_beats), 65);
            for _ in 0..64 { assert!(s.restore_history(false)); }
            for _ in 0..64 { assert!(s.restore_history(true)); }
            for _ in 0..10 {
                s.ink.insert("*".into(), "b".repeat(LIMIT - 1024).into());
                s.history.push(s.checkpoint());
            }
            assert_eq!(s.history.undo.len(), 8);
            s.board.curve(None, "x").unwrap();
            assert!(!s.board.can_undo());
        });
        sf_math_destroy(h);
    }

    #[test]
    fn large_director_scene_reuses_graph() {
        extern "C" fn label(_: *mut std::ffi::c_void, _: *const u8, _: usize,
            _: f64, _: f64, _: f64, _: u32) {}
        let h = sf_math_create();
        access(h, |s| {
            let mut doc = Document::default();
            for i in 0..4096 {
                doc.nodes.push(Node::basic(1, (i%64) as f64, (i/64) as f64, 0.));
                doc.ids.push(format!("p{i}"));
            }
            s.board.replace(doc).unwrap();
            s.director_enabled = true;
            s.director_beats = Arc::new(vec![DirectorBeat {
                focus: (0..4096).map(|i| format!("n{i}")).collect(), ..Default::default()
            }]);
        });
        let mut strokes = vec![Stroke::default(); 200_000];
        let mut fills = vec![FillVertex::default(); 1024];
        for _ in 0..60 {
            unsafe {
                assert!(sf_math_frame(h, 800.,600.,32.,32.,8.,0.,0.,0.,
                    strokes.as_mut_ptr(), strokes.len() as u32) > 0);
                assert!(sf_math_fills(h, 800.,600.,32.,32.,8.,
                    fills.as_mut_ptr(), fills.len() as u32) >= 0);
            }
            sf_math_visit_labels(h,800.,600.,32.,32.,8.,std::ptr::null_mut(),label);
        }
        access(h, |s| {
            assert_eq!(s.derived.builds.get(), 1);
            s.director_beat += 1;
            drop(derived(s));
            s.director_auto_dimming = false;
            drop(derived(s));
            s.director_enabled = false;
            drop(derived(s));
            s.rev += 1;
            drop(derived(s));
            assert_eq!(s.derived.builds.get(), 5);
        });
        sf_math_destroy(h);
    }

    #[test]
    fn exported_calls_contain_reentrant_borrow_panics() {
        let h = sf_math_create();
        access(h, |_| {
            assert!(sf_math_eval(h, 0, 1.).is_nan());
            let bytes = sf_math_save(h);
            assert!(bytes.ptr.is_null() && bytes.len == 0);
            assert_eq!(unsafe { sf_math_view(h, [0.;4].as_mut_ptr()) }, -1);
        });
        let saved = sf_math_save(h);
        assert!(saved.len > 0);
        unsafe { sf_bytes_free(saved); }
        sf_math_destroy(h);
    }

    #[test]
    fn frame_bounds_and_saturated_size() {
        assert_eq!(frame_count(usize::MAX, 8), -i32::MAX);
        assert_eq!(frame_count(8, 8), 8);
        let h = sf_math_create();
        let frame = |p, cap| unsafe {
            sf_math_frame(h, 800., 600., 0., 0., 50., 0., 0., 0., p, cap)
        };
        let mut slots = [Stroke::default(); 2];
        slots[1].style[0] = 42.;
        assert_eq!(frame(std::ptr::null_mut(), 1), -1);
        assert_eq!(frame(slots.as_mut_ptr(), 2_000_001), -1);
        assert!(frame(slots.as_mut_ptr(), 1) < -1);
        assert_eq!(slots[1].style[0], 42.);
        sf_math_destroy(h);
    }

    fn exec_json(h: u64, payload: &str) -> J {
        unsafe {
            let res = sf_math_exec(
                h,
                sf_math_revision(h),
                payload.as_ptr(),
                payload.len() as u32,
            );
            let bytes = std::slice::from_raw_parts(res.ptr, res.len);
            let out = parse(std::str::from_utf8(bytes).unwrap()).unwrap();
            super::super::sf_bytes_free(res);
            out
        }
    }

    #[test]
    fn pencil_shift_exact_and_reversible_group_drag() {
        let h = sf_math_create();
        let graph = br#"{"format":"sfgraph","version":1,"mode":"geometry","axes":false,"box":[-6,4,6,-4],"curves":[],"params":{},"nodes":[["point",0,0],["point",3,0],["point",0,3],["polygon",0,1,2],["segment",0,1],["circleRadius",0,2],["glider",5,-1,0]]}"#;
        assert_eq!(unsafe {sf_math_apply(h,sf_math_revision(h),11,-1,0.,0.,0.,0.,0.1,graph.as_ptr(),graph.len() as u32)},1);
        let op = |code,slot,x,y| unsafe {
            sf_math_apply(h,sf_math_revision(h),code,slot,x,y,0.,0.,0.1,std::ptr::null(),0)
        };
        let point = |i,x,y| {
            access(h, |s| {
                let row = s.board.value(i);
                assert_eq!([row[1], row[2]], [x,y]);
            });
        };
        for finish in [19,18] {
            assert_eq!(op(16,-1,0.,0.),1);
            assert_eq!(op(43,3,0.,0.),1);
            assert_eq!(op(42,-1,-1.,-1.),1);
            point(1,5.,-1.);
            assert_eq!(op(17,-1,1.,2.),1);
            point(1,3.,0.);
            point(0,1.,2.);
            assert_eq!(op(42,-1,-1.,-1.),1);
            assert_eq!(op(finish,-1,0.,0.),1);
            if finish == 18 {
                point(2,-1.,5.);
                assert_eq!(op(8,-1,0.,0.),1);
            }
            point(0,0.,0.);
            point(2,0.,3.);
        }
        exec_json(h,r#"{"action":"tool","tool":"segment","radius":0.2,"picks":[{"kind":"node","index":0},{"kind":"exact","x":2,"y":0.05}]}"#);
        point(7,2.,0.05);
        assert_eq!(op(16,-1,2.,0.),1);
        assert_eq!(op(44,-1,1.9,0.55),1);
        access(h, |s| {
            let v = s.board.value(6);
            assert!((v[2].atan2(v[1]).to_degrees() - 15.).abs() < 1e-8);
        });
        assert_eq!(op(19,-1,0.,0.),1);
        point(6,2.,0.);
        sf_math_destroy(h);
    }

    #[test]
    fn pencil_targets_and_non_mutating_previews() {
        let h = sf_math_create();
        let graph = br#"{"format":"sfgraph","version":1,"mode":"geometry","axes":false,"box":[-6,4,6,-4],"curves":[],"params":{},"nodes":[["point",0,0],["point",4,0],["point",1,2],["segment",0,1],["line",0,2],["circleRadius",0,1],["line",1,2],["line",0,1]]}"#;
        assert_eq!(unsafe {sf_math_apply(h,sf_math_revision(h),11,-1,0.,0.,0.,0.,0.1,graph.as_ptr(),graph.len() as u32)},1);
        let rev=sf_math_revision(h);
        let check=|x:f64,y:f64,src:usize,kind:&str| {
            let res=exec_json(h,&format!(r#"{{"action":"hover","x":{x},"y":{y},"source":{src},"radius":0.05}}"#));
            let p=res.get("target").unwrap();
            assert_eq!(p.get("kind").and_then(J::as_str),Some(kind),"{res:?}");
        };
        check(2.,0.,2,"midpoint");
        check(1.,0.,2,"footPoint");
        check(0.25,0.968246,1,"contactPoint");
        check(0.447214,0.894427,1,"intersection");
        let dense=exec_json(h,r#"{"action":"hover","x":0,"y":0,"radius":0.05}"#);
        assert_eq!(dense.get("crowded"), Some(&J::Bool(true)));
        for (tool,ids) in [("normalBisector",vec![0,1]),("circumcircle",vec![0,1,2]),("reflect",vec![2,3])] {
            let picks=ids.iter().map(|i|format!(r#"{{"kind":"node","index":{i}}}"#)).collect::<Vec<_>>().join(",");
            let res=exec_json(h,&format!(r#"{{"action":"preview_tool","tool":"{tool}","picks":[{picks}]}}"#));
            assert!(!res.get("paths").and_then(J::as_array).unwrap().is_empty(),"{tool}");
        }
        assert_eq!(sf_math_revision(h),rev);
        assert_eq!(access(h,|s|s.board.document().nodes.len()),8);
        for pick in [r#"{"kind":"midpoint","a":0,"b":1}"#,r#"{"kind":"footPoint","a":2,"b":3}"#,r#"{"kind":"contactPoint","a":1,"b":5,"sign":1}"#,r#"{"kind":"intersection","a":4,"b":5,"branch":0}"#] {
            let res=exec_json(h,&format!(r#"{{"action":"tool","tool":"point","picks":[{pick}]}}"#));
            assert_eq!(res.get("ok"),Some(&J::Bool(true)),"{res:?}");
        }
        access(h, |s| {
            for i in 8..12 { assert_eq!(s.board.value(i)[0],0.); }
            assert!((s.board.value(10)[2]-0.96824583655).abs()<1e-7);
        });
        check(2.,0.,2,"node");
        let segment=exec_json(h,r#"{"action":"tool","tool":"segment","picks":[{"kind":"world","x":3,"y":2},{"kind":"footPoint","b":3}],"radius":0.01}"#);
        assert_eq!(segment.get("ok"),Some(&J::Bool(true)));
        access(h,|s|{
            let foot=s.board.value(13);
            assert_eq!(&foot[..3],&[0.,3.,0.]);
            assert_eq!(s.board.document().nodes[13].nums,vec![12.,3.]);
        });
        assert_eq!(unsafe {sf_math_apply(h,sf_math_revision(h),8,-1,0.,0.,0.,0.,0.1,std::ptr::null(),0)},1);
        assert_eq!(access(h,|s|s.board.document().nodes.len()),12);
        sf_math_destroy(h);
    }

    #[test]
    fn teaching_roundtrip_and_fold_history() {
        let h=sf_math_create();
        let raw=br#"{"format":"sfgraph","version":1,"mode":"geometry","axes":false,"box":[-6,4,6,-4],"curves":[],"params":{},"nodes":[["point",0,0],["point",4,0],["point",1,2],["poly3",0,1,2],["segment",0,1],["normalBisector",0,1]]}"#;
        let apply=|op,id,x,bytes:&[u8]|unsafe{
            sf_math_apply(h,sf_math_revision(h),op,id,x,0.,0.,0.,0.1,bytes.as_ptr(),bytes.len() as u32)
        };
        assert_eq!(apply(11,-1,0.,raw),1);
        let polygon = exec_json(h, r#"{"action":"hit","filter":"g","x":1,"y":0.5,"radius":0.1}"#);
        assert_eq!(polygon.get("pick").and_then(|p| p.get("index")), Some(&J::Number(3.)));
        assert!(!smapimath_core::board::accepts('g', "circle"));
        let crease = exec_json(h, r#"{"action":"hit","filter":"l","x":2,"y":0,"radius":0.1}"#);
        assert_eq!(crease.get("pick").and_then(|p| p.get("index")), Some(&J::Number(4.)));
        for action in [
            r#"{"action":"teaching","index":5,"autoMark":false,"compassMode":2}"#,
            r#"{"action":"tool","tool":"fold","picks":[{"kind":"node","index":3},{"kind":"node","index":4}]}"#,
        ] {
            assert_eq!(exec_json(h,action).get("ok"),Some(&J::Bool(true)));
        }
        assert_eq!(apply(36,9,90.,&[]),1);
        assert_eq!(apply(37,9,180.,&[]),1);
        assert_eq!(apply(8,-1,0.,&[]),1);
        assert_eq!(access(h,|s|s.board.fold_angle(9)),Some(0.));
        assert_eq!(apply(9,-1,0.,&[]),1);
        let bytes=access(h,|s|encode(s)).unwrap();
        assert_eq!(apply(11,-1,0.,&bytes),1);
        access(h,|s|{
            assert_eq!(s.board.fold_angle(9),Some(180.));
            assert!(s.board.construction_marks(5,60.).is_empty());
        });
        sf_math_destroy(h);
    }

    #[test]
    fn segment_preview_and_restored_solid_are_continuous() {
        let draft = DraftPreview {
            tool: "segment".into(),
            anchors: vec![[-2., 1.]],
            cursor: Some([2., 1.]),
            stroke: vec![],
        };
        let mut spans = vec![];
        draw_draft(&draft, 60., [-5., 4., 5., -4.], |x, y, u, v, _, _| {
            if y == 1. && v == 1. {
                spans.push((x, u));
            }
        });
        assert_eq!(spans, [(-2., 2.)]);
        let h = sf_math_create();
        let ok = |cmd| assert_eq!(exec_json(h, cmd).get("ok"), Some(&J::Bool(true)));
        ok(
            r#"{"action":"tool","tool":"segment","picks":[{"kind":"world","x":-2,"y":1},{"kind":"world","x":2,"y":1}],"radius":0.1}"#,
        );
        let strokes = || {
            let mut buf = vec![Stroke::default(); 4096];
            let n = unsafe {
                sf_math_frame(
                    h,
                    600.,
                    480.,
                    0.,
                    0.,
                    60.,
                    0.,
                    0.,
                    0.,
                    buf.as_mut_ptr(),
                    4096,
                )
            };
            assert!(n > 0);
            buf[..n as usize]
                .iter()
                .filter(|s| s.style[..3] == [1., 0., 0.])
                .map(|s| s.endpoints)
                .collect::<Vec<_>>()
        };
        ok(r##"{"action":"style","key":"n2","color":"#ff0000","dash":1}"##);
        assert!(strokes().len() > 10);
        ok(r#"{"action":"style","key":"n2","dash":0}"#);
        assert_eq!(strokes(), [[180., 180., 420., 180.]]);
        access(h, |s| {
            let raw = encode(s).unwrap();
            let (doc, _) = decode(std::str::from_utf8(&raw).unwrap()).unwrap();
            assert_eq!(doc.styles["n2"].dash, 0);
        });
        sf_math_destroy(h);
    }

    #[test]
    fn chrome_reexport_preserves_names_and_geometry() {
        for (text, k) in [
            (
                include_str!("../../../../docs/native-math/web-lesson.sfgraph"),
                1.0_f64,
            ),
            (
                include_str!("../../../../docs/native-math/web-edited.sfgraph"),
                2.0_f64,
            ),
        ] {
            let (d, view) = decode(text).unwrap();
            let mut board = Board::default();
            board.replace(d).unwrap();
            for (i, x, y) in [
                (0, -1. / k.sqrt(), 1.),
                (1, 1. / k.sqrt(), 1.),
                (2, 1.5, 2.25 * k),
                (9, 3., -1.),
            ] {
                let v = board.value(i);
                assert!((v[1] - x).hypot(v[2] - y) < 1e-9);
            }
            let mut s = Session {
                board,
                view,
                rev: 1,
                fixed_view: false,
                orbit: false,
                trail: Default::default(),
                selected: None,
                draft: None,
                table_overlay: None,
                layers: Default::default(),
                draw_layer: "formal".into(),
                construction_vis: "visible".into(),
                director_enabled: false,
                director_mode: "off".into(),
                only_this_beat: false,
                director_auto_dimming: true,
                director_beat: 0,
                geometry: None,
                director_beats: Default::default(),
                derived: Default::default(),
                exact_labels: false,
                dual_view: false,
                dual_view_curve: 0,
                deriv_order: 1,
                continuity_tracking: true,
                pinned_formulas: Vec::new(),
                director_dirty: false,
                measurements: Default::default(), history: Default::default(), reveal:1., peeking:false, ink: Default::default(), highlight: Default::default(),
            };
            assert_eq!(
                parse(std::str::from_utf8(&encode(&s).unwrap()).unwrap()),
                parse(text)
            );
            s.board.construct(14, [-4., -2., 1., -3.], 0.1).unwrap();
            s.board.history(false).unwrap();
            assert_eq!(
                parse(std::str::from_utf8(&encode(&s).unwrap()).unwrap()),
                parse(text)
            );
        }
    }

    #[test]
    fn simulator_lesson_roundtrip() {
        let (d, view) =
            decode(include_str!("../../../../docs/native-math/lesson.sfgraph")).unwrap();
        let mut board = Board::default();
        board.replace(d.clone()).unwrap();
        for (i, x, y) in [(0, -1., 1.), (1, 1., 1.), (2, 1.5, 2.25), (9, 3., -1.)] {
            let v = board.value(i);
            assert!((v[1] - x).hypot(v[2] - y) < 1e-9);
        }
        board.curve(Some(0), "y=2x^2").unwrap();
        assert!((board.value(2)[2] - 4.5).abs() < 1e-9);
        board.history(false).unwrap();
        let bytes = encode(&Session {
            board,
            view,
            rev: 1,
            fixed_view: false,
            orbit: false,
            trail: Default::default(),
            selected: None,
            draft: None,
            table_overlay: None,
            layers: Default::default(),
            draw_layer: "formal".into(),
            construction_vis: "visible".into(),
            director_enabled: false,
            director_mode: "off".into(),
            only_this_beat: false,
            director_auto_dimming: true,
            director_beat: 0,
            geometry: None,
            director_beats: Default::default(),
                derived: Default::default(),
            exact_labels: false,
            dual_view: false,
            dual_view_curve: 0,
            deriv_order: 1,
            continuity_tracking: true,
            pinned_formulas: Vec::new(),
            director_dirty: false,
                measurements: Default::default(), history: Default::default(), reveal:1., peeking:false, ink: Default::default(), highlight: Default::default(),
        })
        .unwrap();
        assert_eq!(
            decode(std::str::from_utf8(&bytes).unwrap()),
            Some((d, view))
        );
    }

    #[test]
    fn analysis_contract() {
        unsafe {
            let h = sf_math_create();
            let run = |op, slot, x, y, t: &[u8]| {
                sf_math_apply(
                    h,
                    sf_math_revision(h),
                    op,
                    slot,
                    x,
                    y,
                    0.,
                    0.,
                    0.1,
                    t.as_ptr(),
                    t.len() as u32,
                )
            };
            assert_eq!(run(10, -1, 0., 0., b"x^2-4x+3"), 1);
            for (op, a, b) in [(20, -2., 5.), (21, -2., 5.), (22, 1., 0.), (23, 0., 2.)] {
                assert_eq!(run(op, 0, a, b, b""), 1);
            }
            let saved = sf_math_save(h);
            assert_eq!(
                run(
                    11,
                    0,
                    0.,
                    0.,
                    std::slice::from_raw_parts(saved.ptr, saved.len)
                ),
                1
            );
            super::super::sf_bytes_free(saved);
            let text = sf_math_analysis(h, 0);
            let label =
                std::str::from_utf8(std::slice::from_raw_parts(text.ptr, text.len)).unwrap();
            assert!(
                label.contains("0.66666667")
                    && label.contains("-2.000000x +2.000000")
                    && label.matches("零点").count() == 2,
                "{label}"
            );
            super::super::sf_bytes_free(text);
            sf_math_destroy(h);
        }
    }

    #[test]
    fn windows_orbit() {
        let text = include_str!("../../../../docs/native-math/paused.sfgraph");
        let h = sf_math_create();
        access(h, |s| {
            let (d, view) = decode(text).unwrap();
            s.board.replace(d).unwrap();
            s.view = view;
            s.fixed_view = true;
            assert_eq!(s.board.locus_samples(5).len(), 322);
            assert_eq!(
                parse(std::str::from_utf8(&encode(s).unwrap()).unwrap()),
                parse(text)
            );
            s.board.begin_orbit(3).unwrap();
            s.orbit = true;
        });
        for i in 0..1200 {
            let t = sf_math_tick(h, 1, i as f64 / 60.);
            assert!((t - 0.12463333333333332 - i as f64 / 360.).abs() < 1e-12);
        }
        access(h, |s| assert_eq!(s.trail.len(), 512));
        let render = || unsafe {
            let mut buf = vec![Stroke::default(); 4096];
            let n = sf_math_frame(
                h,
                800.,
                600.,
                0.,
                0.,
                60.,
                0.,
                0.,
                0.,
                buf.as_mut_ptr(),
                4096,
            );
            assert!(n > 0);
            buf.truncate(n as usize);
            assert_eq!(
                buf.iter()
                    .filter(|r| r.style[..3] == [0.49, 0.23, 0.84])
                    .count(),
                160
            );
            buf.len()
        };
        let with_trail = render();
        let command = |op| unsafe {
            sf_math_apply(
                h,
                sf_math_revision(h),
                op,
                3,
                0.,
                0.,
                0.,
                0.,
                0.1,
                std::ptr::null(),
                0,
            )
        };
        assert_eq!(command(33), 1);
        let saved = access(h, |s| encode(s).unwrap());
        assert_eq!(command(34), 1);
        assert_eq!(access(h, |s| encode(s).unwrap()), saved);
        assert_eq!(with_trail - render(), 511);
        sf_math_destroy(h);
    }

    #[test]
    fn historical_fixtures() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../docs/native-math/fixtures");
        let mut paths = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            // External macOS volumes may store AppleDouble metadata beside each fixture.
            .filter(|p| !p.file_name().is_some_and(|name| name.to_string_lossy().starts_with("._")))
            .filter(|p| p.extension().is_some_and(|ext| ext == "sfgraph"))
            .collect::<Vec<_>>();
        paths.sort();
        assert_eq!(paths.len(), 12);
        for p in paths {
            let raw = std::fs::read_to_string(&p).unwrap();
            let h = sf_math_create();
            let load = |data: &[u8]| unsafe {
                sf_math_apply(
                    h,
                    sf_math_revision(h),
                    11,
                    -1,
                    0.,
                    0.,
                    0.,
                    0.,
                    0.1,
                    data.as_ptr(),
                    data.len() as u32,
                )
            };
            let name = p.file_stem().unwrap().to_str().unwrap();
            let ok = load(raw.as_bytes()) == 1;
            assert!(ok, "fixture {name} must load");
            let mut buf = vec![Stroke::default(); 32768];
            let count = unsafe {
                sf_math_frame(
                    h,
                    800.,
                    600.,
                    0.,
                    0.,
                    60.,
                    0.,
                    0.,
                    0.,
                    buf.as_mut_ptr(),
                    32768,
                )
            };
            assert!(count > 0, "{name} frame");
            assert!(buf[..count as usize]
                .iter()
                .flat_map(|s| s.endpoints)
                .all(f32::is_finite));
            let mut fills = vec![FillVertex::default(); 32768];
            let fc =
                unsafe { sf_math_fills(h, 800., 600., 0., 0., 60., fills.as_mut_ptr(), 32768) };
            assert!(fc >= 0 && fc % 3 == 0, "{name} fills={fc}");
            let labels = sf_math_labels(h, 800., 600., 0., 0., 60.);
            unsafe {
                super::super::sf_bytes_free(labels);
            }
            if name == "m4-analysis" {
                let mut dashed = 0;
                for stroke in buf
                    .iter()
                    .take(count as usize)
                    .filter(|s| s.style[0..3] == [0.55, 0.18, 0.78])
                {
                    let [x, y, u, v] = stroke.endpoints;
                    assert!((x + y - 700.).abs() < 0.001 && (u + v - 700.).abs() < 0.001);
                    assert!((x - u).hypot(y - v) <= 8.001);
                    dashed += 1;
                }
                assert!(dashed > 30);
            }
            let round = access(h, |s| encode(s).unwrap());
            let output = parse(std::str::from_utf8(&round).unwrap()).unwrap();
            let original = parse(&raw).unwrap();
            for (k, v) in original.as_object().unwrap() {
                assert_eq!(output.get(k), Some(v), "{name}: {k}");
            }
            assert_eq!(load(&round), 1);
            assert_eq!(access(h, |s| encode(s).unwrap()), round);
            sf_math_destroy(h);
        }
    }

    #[test]
    fn windows_import_is_atomic() {
        let source = include_str!("../../../../docs/native-math/windows-step.sfgraph");
        let h = sf_math_create();
        let run = |op, x, input: &[u8]| unsafe {
            sf_math_apply(
                h,
                sf_math_revision(h),
                op,
                0,
                x,
                0.,
                0.,
                0.,
                0.1,
                input.as_ptr(),
                input.len() as u32,
            )
        };
        assert_eq!(run(11, 0., source.as_bytes()), 1);
        assert_eq!(sf_math_eval(h, 0, 2.), 9.);
        let saved = || access(h, |s| encode(s).unwrap());
        let original = saved();
        assert_eq!(
            parse(std::str::from_utf8(&original).unwrap()),
            parse(source)
        );
        assert_eq!(run(24, 0., &[]), 1);
        assert_eq!(run(25, 2.5, &[]), 1);
        assert_eq!(run(26, 0., &[]), 1);
        let edited = saved();
        let topology = |node: &str| {
            source
                .replace("\"nodes\":[]", &format!("\"nodes\":[{node}]"))
                .replace("\"n\":[]", "\"n\":[\"A\"]")
                .into_bytes()
        };
        let invalid = [
            source
                .replace("\"version\":1", "\"version\":3")
                .into_bytes(),
            topology(r#"["unknown",0,0]"#),
            source.as_bytes()[..source.len() - 1].to_vec(),
            vec![0xff],
            vec![b' '; LIMIT + 1],
            topology(r#"["midpoint",0,0]"#),
            topology(r#"["segment",0,14]"#),
            b"PK\x03\x04legacy".to_vec(),
            source
                .replace("\"axes\":true", "\"axes\":true,\"axes\":false")
                .into_bytes(),
            source
                .replace(
                    "\"nodes\":[]",
                    &format!("\"nodes\":{}{}", "[".repeat(256), "]".repeat(256)),
                )
                .into_bytes(),
        ];
        for input in invalid {
            let rev = sf_math_revision(h);
            assert!(run(11, 0., &input) < 0);
            assert_eq!(sf_math_revision(h), rev);
            assert_eq!(sf_math_eval(h, 0, 2.), 10.);
            assert_eq!(saved(), edited);
            assert_eq!(run(8, 0., &[]), 1);
            assert_eq!(saved(), original);
            assert!(run(11, 0., &input) < 0);
            assert_eq!(run(9, 0., &[]), 1);
            assert_eq!(saved(), edited);
        }
        sf_math_destroy(h);
    }

    #[test]
    fn windows_slider() {
        unsafe {
            let h = sf_math_create();
            let run = |op, x, text: &str| {
                sf_math_apply(
                    h,
                    sf_math_revision(h),
                    op,
                    0,
                    x,
                    0.,
                    0.,
                    0.,
                    0.1,
                    text.as_ptr(),
                    text.len() as u32,
                )
            };
            let input = include_str!("../../../../docs/native-math/slider.sfgraph");
            assert_eq!(run(11, 0., input), 1);
            assert_eq!(sf_math_eval(h, 0, 2.), 7.);
            let saved = sf_math_save(h);
            assert_eq!(
                parse(
                    std::str::from_utf8(std::slice::from_raw_parts(saved.ptr, saved.len)).unwrap()
                ),
                parse(input)
            );
            super::super::sf_bytes_free(saved);
            let mut out = vec![Stroke::default(); 4096];
            let n = sf_math_frame(
                h,
                800.,
                600.,
                0.,
                0.,
                60.,
                0.,
                0.,
                0.,
                out.as_mut_ptr(),
                4096,
            );
            assert!(n > 0);
            assert!(out[..n as usize]
                .iter()
                .any(|s| s.style == [220. / 255., 38. / 255., 38. / 255., 1.]));
            assert_eq!(run(24, 0., ""), 1);
            assert_eq!(sf_math_tick(h, sf_math_revision(h), 0.125), 2.);
            assert_eq!(run(27, 0., ""), 1);
            assert_eq!(sf_math_eval(h, 0, 2.), 7.);
            for op in [24, 25, 26] {
                assert_eq!(run(op, 2., ""), 1);
            }
            assert_eq!(sf_math_eval(h, 0, 2.), 8.);
            for bad in [
                input.replace("0.25", "0"),
                input.replace("#dc2626", "#gggggg"),
                input.replace("1.75", "6"),
            ] {
                assert_eq!(run(11, 0., &bad), -4);
                assert_eq!(sf_math_eval(h, 0, 2.), 8.);
            }
            assert_eq!(run(8, 0., ""), 1);
            assert_eq!(sf_math_eval(h, 0, 2.), 7.);
            sf_math_destroy(h);
        }
    }

    #[test]
    fn draggable_point_keeps_swatch_color_in_core_and_halo() {
        let h = sf_math_create();
        let point = exec_json(h, r#"{"action":"tool","tool":"point","picks":[{"kind":"world","x":1,"y":2}],"radius":0.1}"#);
        assert_eq!(point.get("ok"), Some(&J::Bool(true)));
        let result = exec_json(h, r##"{"action":"style","key":"n0","color":"#dc2626","width":4}"##);
        assert_eq!(result.get("ok"), Some(&J::Bool(true)));
        let mut buf = vec![Stroke::default(); 4096];
        let count = unsafe {
            sf_math_frame(h, 800., 600., 0., 0., 60., 0., 0., 0., buf.as_mut_ptr(), 4096)
        };
        assert!(count > 0);
        let point = buf[..count as usize].iter().filter(|line| line.endpoints == [460., 180., 460., 180.]);
        let mut radii = Vec::new();
        for line in point {
            assert_eq!(line.style[..3], hex_to_rgb("#dc2626"));
            radii.push(line.style[3]);
        }
        assert_eq!(radii.len(), 2);
        assert!(radii[0] < 0. && radii[1] > 0.);
        sf_math_destroy(h);
    }

    #[test]
    fn exec_state_fills_labels_and_commands() {
        let h = sf_math_create();
        assert_eq!(
            exec_json(h, r#"{"action":"command","text":"y > x^2"}"#).get("ok"),
            Some(&J::Bool(true))
        );
        assert_eq!(
            exec_json(h, r#"{"action":"command","text":"Polar(2cos(3t),0,2π)"}"#).get("ok"),
            Some(&J::Bool(true))
        );
        assert_eq!(
            exec_json(h, r#"{"action":"command","text":"x^2+y^2=9"}"#).get("ok"),
            Some(&J::Bool(true))
        );
        assert_eq!(
            exec_json(h, r#"{"action":"tool","tool":"regular","picks":[{"kind":"world","x":0,"y":0},{"kind":"world","x":2,"y":0}],"value":5,"radius":0.2}"#).get("ok"),
            Some(&J::Bool(true))
        );
        assert_eq!(
            exec_json(
                h,
                r##"{"action":"style","key":"f0","color":"#7c3aed","dash":2,"fillOpacity":0.3}"##
            )
            .get("ok"),
            Some(&J::Bool(true))
        );
        let st_bytes = sf_math_state(h, -6., 4., 6., -4.);
        let st = unsafe {
            let s = parse(
                std::str::from_utf8(std::slice::from_raw_parts(st_bytes.ptr, st_bytes.len))
                    .unwrap(),
            )
            .unwrap();
            super::super::sf_bytes_free(st_bytes);
            s
        };
        assert_eq!(st.get("curves").and_then(J::as_array).unwrap().len(), 3);
        assert_eq!(st.get("nodes").and_then(J::as_array).unwrap().len(), 6);
        let mut fills = vec![FillVertex::default(); 16384];
        let fc = unsafe { sf_math_fills(h, 800., 600., 0., 0., 60., fills.as_mut_ptr(), 16384) };
        assert!(fc > 0 && fc % 3 == 0);
        let vt = exec_json(
            h,
            r#"{"action":"value_table","curve":0,"start":-2,"end":2,"step":1}"#,
        );
        assert_eq!(vt.get("ok"), Some(&J::Bool(true)));
        let tikz = exec_json(h, r#"{"action":"export_tikz","view":[-6,4,6,-4]}"#);
        assert!(tikz
            .get("tikz")
            .and_then(J::as_str)
            .unwrap()
            .contains("tikzpicture"));
        assert_eq!(
            exec_json(h, r#"{"action":"delete","key":"n5"}"#).get("ok"),
            Some(&J::Bool(true))
        );
        assert_eq!(
            exec_json(h, r#"{"action":"rename","key":"n0","name":"P0"}"#).get("ok"),
            Some(&J::Bool(true))
        );
        sf_math_destroy(h);
    }

    #[test]
    fn live_author_curve_visibility_and_viewport() {
        let h = sf_math_create();
        let run = |p: &str| {
            let r = exec_json(h, p);
            assert_eq!(r.get("ok"), Some(&J::Bool(true)), "{p} -> {}", r.to_json_string());
        };
        run(r#"{"action":"director_set_mode","mode":"author"}"#);
        run(r#"{"action":"director_capture_next"}"#);
        run(r#"{"action":"director_capture_next"}"#);
        run(r#"{"action":"director_step","delta":-1}"#);
        run(r#"{"action":"director_set_only_this_beat","enabled":true}"#);
        let expr = b"x^2";
        let result = unsafe {
            sf_math_apply(h, sf_math_revision(h), 10, -1, 0., 0., 0., 0., 0.1, expr.as_ptr(), expr.len() as u32)
        };
        assert_eq!(result, 1);
        run(r#"{"action":"set_m11_options","dualView":true,"derivOrder":2}"#);
        run(r#"{"action":"pin_formula","expr":"2+3"}"#);
        run(r#"{"action":"director_set_mode","mode":"present"}"#);
        access(h, |s| {
            assert_eq!(director_states_map(s)["f0"], 1);
            assert_eq!(s.director_beats[0].pinned_formula_ids, Some(vec![]));
            assert_eq!(s.director_beats[1].pinned_formula_ids, Some(vec!["pf_1".into()]));
        });
        run(r#"{"action":"director_step","delta":1}"#);
        access(h, |s| {
            assert_eq!(director_states_map(s)["f0"], 0);
            assert!(!s.dual_view);
        });
        run(r#"{"action":"director_step","delta":-1}"#);
        access(h, |s| assert!(s.dual_view && s.deriv_order == 2));
        run(r#"{"action":"director_toggle_only_current","key":"f0"}"#);
        run(r#"{"action":"director_step","delta":1}"#);
        access(h, |s| assert_ne!(director_states_map(s)["f0"], 0));
        sf_math_destroy(h);
    }

    #[test]
    fn m10_layers_delete_guard_and_director() {
        let h = sf_math_create();
        let ok = |p: &str| {
            let r = exec_json(h, p);
            assert_eq!(r.get("ok"), Some(&J::Bool(true)), "{p} -> {}", r.to_json_string());
            r
        };
        // Draw two sketch points and a sketch line
        ok(r#"{"action":"set_draw_layer","layer":"construction"}"#);
        ok(r#"{"action":"tool","tool":"point","picks":[{"kind":"world","x":0,"y":0}],"radius":0.1}"#);
        ok(r#"{"action":"tool","tool":"point","picks":[{"kind":"world","x":2,"y":0}],"radius":0.1}"#);
        ok(r#"{"action":"tool","tool":"midpoint","picks":[{"kind":"node","index":0},{"kind":"node","index":1}],"radius":0.1}"#);
        // Switch back to formal layer -> construction becomes ghost
        let sw = ok(r#"{"action":"set_draw_layer","layer":"formal"}"#);
        assert_eq!(sw.get("constructionVis"), Some(&J::String("ghost".into())));
        // Promote midpoint n2 and build a formal segment depending on n0 -> n2
        ok(r#"{"action":"set_object_layer","key":"n2","layer":"formal"}"#);
        // Attempt deleting sketch point n0 -> guarded because formal n2 depends on it!
        let guard = exec_json(h, r#"{"action":"delete","key":"n0"}"#);
        assert_eq!(guard.get("ok"), Some(&J::Bool(false)));
        assert_eq!(guard.get("guarded"), Some(&J::Bool(true)));
        let affected = guard.get("affected").and_then(J::as_array).unwrap();
        assert!(affected.iter().any(|v| v.as_str() == Some("n2")));
        // Auto-split director beats
        let split = ok(r#"{"action":"director_auto_split"}"#);
        assert_eq!(split.get("enabled"), Some(&J::Bool(true)));
        assert!(split.get("beatCount").and_then(J::as_f64).unwrap_or(0.) >= 1.);
        // Persist and reload layers + director metadata
        let saved = sf_math_save(h);
        assert!(saved.len > 0);
        let bytes = unsafe { std::slice::from_raw_parts(saved.ptr, saved.len).to_vec() };
        unsafe { sf_bytes_free(saved) };
        let saved_str = std::str::from_utf8(&bytes).unwrap();
        assert!(saved_str.contains("\"layers\""));
        assert!(saved_str.contains("\"director\""));
        let h2 = sf_math_create();
        let rc = unsafe { sf_math_apply(h2, 1, 11, -1, 0., 0., 0., 0., 0.1, bytes.as_ptr(), bytes.len() as u32) };
        assert_eq!(rc, 1);
        let st = access(h2, |s| (s.layers.len(), s.director_beats.len()));
        assert_eq!(st.0, 2);
        assert!(st.1 >= 1);
        sf_math_destroy(h2);
        // Force delete cascades cleanly
        ok(r#"{"action":"delete","key":"n0","force":true}"#);
        sf_math_destroy(h);
    }

    #[test]
    fn m11_symbolic_exact_discontinuities_and_deriv_frame() {
        let h = sf_math_create();
        let r = exec_json(h, r#"{"action":"command","text":"y=1/(x-1)"}"#);
        assert_eq!(r.get("ok"), Some(&J::Bool(true)));
        // Enable exact labels + dual view
        let opts = exec_json(
            h,
            r#"{"action":"set_m11_options","exactLabels":true,"dualView":true,"dualViewCurve":0}"#,
        );
        assert_eq!(opts.get("ok"), Some(&J::Bool(true)));
        // Analysis should include discontinuity at x = 1
        let an = sf_math_analysis(h, 0);
        let text = unsafe {
            std::str::from_utf8(std::slice::from_raw_parts(an.ptr, an.len))
                .unwrap()
                .to_owned()
        };
        unsafe { sf_bytes_free(an) };
        assert!(text.contains("间断点") && text.contains("1"), "{text}");
        // State exposes symbolic derivative & discontinuity array
        let st_raw = sf_math_state(h, -6., 4., 6., -4.);
        let st_str = unsafe {
            std::str::from_utf8(std::slice::from_raw_parts(st_raw.ptr, st_raw.len))
                .unwrap()
                .to_owned()
        };
        unsafe { sf_bytes_free(st_raw) };
        let st = parse(&st_str).unwrap();
        assert_eq!(st.get("dualView"), Some(&J::Bool(true)));
        let c0 = &st.get("curves").and_then(J::as_array).unwrap()[0];
        let disc = c0.get("discontinuities").and_then(J::as_array).unwrap();
        assert!(!disc.is_empty());
        // Synchronized derivative dual-view frame emits strokes including cursor crosshair & discontinuity
        let mut buf = vec![Stroke::default(); 8192];
        let n = unsafe { sf_math_deriv_frame(h, 0, 480., 180., 0., 0., 40., 2.0, buf.as_mut_ptr(), buf.len() as u32) };
        assert!(n > 10, "expected derivative frame strokes, got {n}");
        sf_math_destroy(h);
    }

    #[test]
    fn alltools_roundtrip() {
        let text = include_str!("../../../../docs/native-math/alltools.sfgraph");
        let (d, view) = decode(text).unwrap();
        let mut board = Board::default();
        board.replace(d).unwrap();
        assert_eq!(board.document().curves.len(), 4);
        assert_eq!(board.document().nodes.len(), 11);

        let h = sf_math_create();
        let loaded = unsafe {
            sf_math_apply(
                h,
                sf_math_revision(h),
                11,
                -1,
                0.,
                0.,
                0.,
                0.,
                0.1,
                text.as_ptr(),
                text.len() as u32,
            )
        };
        assert_eq!(loaded, 1);
        let round_before = access(h, |s| {
            assert_eq!(s.view, view);
            encode(s).unwrap()
        });
        assert_eq!(
            parse(std::str::from_utf8(&round_before).unwrap()),
            parse(text)
        );

        let mut strokes = vec![Stroke::default(); 32768];
        let sc = unsafe {
            sf_math_frame(
                h,
                800.,
                600.,
                0.,
                0.,
                60.,
                0.,
                0.,
                0.,
                strokes.as_mut_ptr(),
                32768,
            )
        };
        assert!(sc > 0);
        assert!(strokes[..sc as usize]
            .iter()
            .flat_map(|s| s.endpoints)
            .all(f32::is_finite));
        let mut fills = vec![FillVertex::default(); 32768];
        let fc = unsafe { sf_math_fills(h, 800., 600., 0., 0., 60., fills.as_mut_ptr(), 32768) };
        assert!(fc > 0 && fc % 3 == 0);
        let labels = sf_math_labels(h, 800., 600., 0., 0., 60.);
        let label_json = unsafe {
            let s = parse(
                std::str::from_utf8(std::slice::from_raw_parts(labels.ptr, labels.len)).unwrap(),
            )
            .unwrap();
            super::super::sf_bytes_free(labels);
            s
        };
        assert!(label_json
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.get("text").and_then(J::as_str) == Some("示例")));

        let round_after = access(h, |s| encode(s).unwrap());
        assert_eq!(
            parse(std::str::from_utf8(&round_after).unwrap()),
            parse(text)
        );
        sf_math_destroy(h);
    }

    #[test]
    fn session_contract() {
        unsafe {
            let h = sf_math_create();
            let other = sf_math_create();
            let run = |rev, op, bytes: &[u8]| {
                sf_math_apply(
                    h,
                    rev,
                    op,
                    -1,
                    1.,
                    1.,
                    0.,
                    0.,
                    0.1,
                    bytes.as_ptr(),
                    bytes.len() as u32,
                )
            };
            assert_eq!(run(1, 10, b"x^2"), 1);
            assert_eq!(run(1, 10, b"1"), -2);
            assert_eq!(run(2, 10, b"1"), 1);
            assert_eq!(run(3, 1, b""), 1);
            let data = sf_math_save(h);
            let bytes = std::slice::from_raw_parts(data.ptr, data.len);
            assert_eq!(run(4, 11, bytes), 1);
            let saved = sf_math_save(h);
            assert_eq!(std::slice::from_raw_parts(saved.ptr, saved.len), bytes);
            super::super::sf_bytes_free(data);
            super::super::sf_bytes_free(saved);
            assert_eq!(run(5, 11, b"{}"), -4);
            assert_eq!(sf_math_revision(h), 5);
            let mut out = vec![Stroke::default(); 4096];
            let frame = |cap, p| sf_math_frame(h, 800., 600., 0., 0., 60., 0., 0., 0., p, cap);
            let required = -frame(1, out.as_mut_ptr());
            assert!(required > 1);
            assert_eq!(required, frame(4096, out.as_mut_ptr()));
            assert!(out.iter().flat_map(|s| s.endpoints).all(f32::is_finite));
            assert_eq!(frame(1, std::ptr::null_mut()), -1);
            sf_math_destroy(h);
            sf_math_destroy(h);
            assert_eq!(sf_math_revision(h), 0);
            assert_eq!(sf_math_revision(other), 1);
            sf_math_destroy(other);
        }
    }

    #[test]
    fn geometry_temporary_cards_do_not_cross_beats() {
        let h = sf_math_create();
        exec_json(h,r#"{"action":"director_set_mode","mode":"author"}"#);
        exec_json(h,r#"{"action":"geometry_commit","document":{"main":"PA","compare":"PB","cards":[{"expr":"PA","temporary":true},{"expr":"PB"}]}}"#);
        exec_json(h,r#"{"action":"director_capture_next"}"#);
        access(h, |s| {
            let g=s.geometry.as_ref().unwrap();
            assert_eq!(g.get("cards").unwrap().as_array().unwrap().len(),1);
            assert_eq!(g.get("main").and_then(J::as_str),Some(""));
            assert_eq!(g.get("compare").and_then(J::as_str),Some(""));
            apply_beat_snapshot(s,0);
            assert_eq!(s.geometry.as_ref().unwrap().get("main").and_then(J::as_str),Some("PA"));
        });
        sf_math_destroy(h);
    }

    #[test]
    fn geometry_follows_beats_sketch_and_linked_glider_after_reopen() {
        let h = sf_math_create();
        let run = |p: &str| {
            let out = exec_json(h,p);
            assert_eq!(out.get("ok"),Some(&J::Bool(true)), "{out:?}");
            out
        };
        run(r#"{"action":"load_ssot_demo"}"#);
        run(r#"{"action":"director_set_mode","mode":"author"}"#);
        run(r#"{"action":"director_set","beat":1}"#);
        let state = run(r#"{"action":"geometry_state"}"#);
        let id = state.get("drivers").unwrap().as_array().unwrap()[0].get("id").unwrap().to_json_string();
        let commit = |t:f64| {
            run(&format!(r#"{{"action":"geometry_commit","document":{{"link":{id},"t":{t},"syncParams":true,"params":{{"k":{t}}},"main":"PA","compare":"PB","cards":[{{"expr":"PA","sketch":true}}]}}}}"#));
        };
        commit(0.53);
        run(r#"{"action":"set_construction_vis","vis":"ghost"}"#);
        run(r#"{"action":"director_capture_next"}"#);
        commit(0.75);
        run(r#"{"action":"set_construction_vis","vis":"hidden"}"#);
        let bytes = access(h,|s|encode(s).unwrap());
        run(r#"{"action":"clear"}"#);
        assert_eq!(unsafe { sf_math_apply(h,sf_math_revision(h),11,-1,0.,0.,0.,0.,0.1,bytes.as_ptr(),bytes.len() as u32) },1);
        for (beat,t,vis) in [(1,0.53,"ghost"),(3,0.75,"hidden")] {
            run(&format!(r#"{{"action":"director_set","enabled":true,"beat":{beat}}}"#));
            let state = run(r#"{"action":"geometry_state"}"#);
            assert_eq!(state.get("vis").and_then(J::as_str),Some(vis));
            let g = state.get("document").unwrap();
            assert_eq!(g.get("t").and_then(J::as_f64),Some(t));
            assert_eq!(g.get("compare").and_then(J::as_str),Some("PB"));
            access(h,|s| {
                assert_eq!(s.board.document().nodes[7].nums[2],t);
                assert_eq!(s.board.document().params["k"],t);
            });
        }
        commit(0.25);
        run(r#"{"action":"director_restore_beat"}"#);
        access(h,|s|assert_eq!(s.board.document().nodes[7].nums[2],0.75));
        sf_math_destroy(h);
    }

    #[test]
    fn classroom_history_and_ink_roundtrip() {
        let h=sf_math_create();
        let apply=|op| unsafe {sf_math_apply(h,sf_math_revision(h),op,-1,0.,0.,0.,0.,0.1,std::ptr::null(),0)};
        let run=|q|assert_eq!(exec_json(h,q).get("ok"),Some(&J::Bool(true)));
        run(r#"{"action":"director_capture_next"}"#);
        access(h,|s|assert_eq!(s.director_beats.len(),2));
        assert_eq!(apply(8),1);
        access(h,|s|assert!(s.director_beats.is_empty()));
        assert_eq!(apply(9),1);
        run(r#"{"action":"ink_commit","key":"beat-2","data":"AQI="}"#);
        run(r#"{"action":"formula_batch","cards":[{"id":"a","expr":"2","temporary":true},{"id":"b","expr":"3"}]}"#);
        run(r#"{"action":"formula_batch","cards":[{"id":"b","expr":"(3)/(2)"}]}"#);
        assert_eq!(apply(8),1);
        run(r#"{"action":"director_capture_next"}"#);
        access(h,|s| {
            assert_eq!(s.pinned_formulas.len(),2);
            assert_eq!(s.director_beats[2].pinned_formula_ids,Some(vec!["b".into()]));
            let bytes=encode(s).unwrap();
            apply_session_meta(s,std::str::from_utf8(&bytes).unwrap());
            assert_eq!(s.ink["beat-2"].as_ref(),"AQI=");
        });
        sf_math_destroy(h);
    }

    #[test]
    fn classroom_scan_guard_and_atomic_drive() {
        let h=sf_math_create();
        access(h,|s|load_ssot_demo_scene(s).unwrap());
        let row=exec_json(h,r#"{"action":"eval_dyn_expr","expr":"2/(3*0.000001)"}"#);
        assert_eq!(row.get("value"),Some(&J::Null));
        let scan=exec_json(h,r#"{"action":"sweep_dyn_exprs","driverIdx":7,"steps":63,"exprsSep":"MP/0.000001\nMP","tokenNamesCsv":"MP","tokenNodeIds":[8]}"#);
        let result=parse(scan.get("result").unwrap().as_str().unwrap()).unwrap();
        let series=result.get("series").unwrap().as_array().unwrap();
        assert_eq!(series.len(),2);
        let ys=series[0].get("ys").unwrap().as_array().unwrap();
        assert_eq!(ys.len(),64);
        assert!(ys.iter().all(|v|*v==J::Null));
        access(h,|s|{
            assert!(!sketch_nodes(s)[6]);
            assert!(!interactive(s,"n",6,false));
            s.director_beat=1;
            s.construction_vis="hidden".into();
            assert!(interactive(s,"n",6,false));
        });
        for req in [r#"{"action":"drive","index":7,"t":0.2}"#,r#"{"action":"drive","index":7,"t":0.9,"end":true}"#] {
            assert_eq!(exec_json(h,req).get("ok"),Some(&J::Bool(true)));
        }
        access(h,|s|{
            assert!(s.restore_history(false));
            assert_eq!(s.board.document().nodes[7].nums[2],0.36);
        });
        sf_math_destroy(h);
    }

    #[test]
    fn ssot_demo_loads_and_links_all_three_beats() {
        let h = sf_math_create();
        let res = access(h, |s| {
            load_ssot_demo_scene(s).unwrap();
            let d0 = director_states_map(s).clone();
            assert_eq!(s.director_beats.len(), 3);
            assert_eq!(s.pinned_formulas.len(), 2);
            assert_eq!(s.dual_view, false);
            assert_eq!(d0.get("n6").copied().unwrap_or(9), 0, "M hidden in beat 1");
            assert_eq!(d0.get("n7").copied().unwrap_or(9), 0, "P hidden in beat 1");
            s.director_beat = 1;
            apply_beat_snapshot(s, 1);
            let d1 = director_states_map(s).clone();
            assert_eq!(s.dual_view, false);
            assert_eq!(d1.get("n6").copied().unwrap_or(9), 1, "M inherits beat 2");
            assert_eq!(d1.get("n7").copied().unwrap_or(9), 1, "P inherits beat 2");
            assert!((s.board.document().nodes[7].nums[2] - 0.48).abs() < 1e-9);
            s.director_beat = 2;
            apply_beat_snapshot(s, 2);
            let d2 = director_states_map(s).clone();
            assert_eq!(s.dual_view, true, "Beat 3 auto-opens dual viewport");
            assert_eq!(d2.get("n6").copied().unwrap_or(9), 2, "M auto-dims in beat 3");
            assert!((s.board.document().nodes[7].nums[2] - 0.62).abs() < 1e-9);
            // Roundtrip encode -> decode preserves pinnedFormulas & director beats
            let encoded = String::from_utf8(encode(s).unwrap()).unwrap();
            assert!(decode(&encoded).is_some(), "SSOT snapshot roundtrip decode failed");
            Vec::<u8>::new()
        });
        assert!(res.is_empty());
        sf_math_destroy(h);
    }
}
