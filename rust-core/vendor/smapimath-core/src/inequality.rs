use super::{
    expr::{Expr, GeoEnv, Tree},
    P,
};
use std::sync::Arc;

const NAN: f64 = f64::NAN;

#[derive(Clone, Debug)]
pub(super) enum AtomKind {
    ExplicitY { rhs: Arc<Tree>, above: bool },
    ExplicitX { rhs: Arc<Tree>, right: bool },
    Implicit2D { diff: Arc<Tree>, sign: f64 },
}

#[derive(Clone, Debug)]
pub(super) struct IneqAtom {
    pub kind: AtomKind,
    pub strict: bool,
}

impl IneqAtom {
    fn holds(&self, x: f64, y: f64, p: &[f64], geo: Option<&GeoEnv>, deg: bool) -> bool {
        let val = match &self.kind {
            AtomKind::ExplicitY { rhs, above } => {
                let fy = rhs.calc(x, y, p, geo, deg);
                if !fy.is_finite() {
                    return false;
                }
                if *above { y - fy } else { fy - y }
            }
            AtomKind::ExplicitX { rhs, right } => {
                let fx = rhs.calc(x, y, p, geo, deg);
                if !fx.is_finite() {
                    return false;
                }
                if *right { x - fx } else { fx - x }
            }
            AtomKind::Implicit2D { diff, sign } => {
                let d = diff.calc(x, y, p, geo, deg);
                if !d.is_finite() {
                    return false;
                }
                d * sign
            }
        };
        if self.strict {
            val > 0.
        } else {
            val >= -1e-12
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum IneqExpr {
    Atom(IneqAtom),
    And(Box<IneqExpr>, Box<IneqExpr>),
    Or(Box<IneqExpr>, Box<IneqExpr>),
}

fn split_top_str<'a>(s: &'a str, sep: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    let mut skip_until = 0usize;
    for (i, ch) in s.char_indices() {
        if i < skip_until {
            continue;
        }
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            _ if depth == 0 && s[i..].starts_with(sep) => {
                out.push(s[start..i].trim());
                skip_until = i + sep.len();
                start = skip_until;
            }
            _ => {}
        }
    }
    out.push(s[start..].trim());
    out
}

fn find_top_comparisons(s: &str) -> Vec<(usize, &'static str)> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut skip_until = 0usize;
    for (i, ch) in s.char_indices() {
        if i < skip_until {
            continue;
        }
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            _ if depth == 0 => {
                if s[i..].starts_with("<=") {
                    out.push((i, "<="));
                    skip_until = i + 2;
                } else if s[i..].starts_with(">=") {
                    out.push((i, ">="));
                    skip_until = i + 2;
                } else if ch == '<' {
                    out.push((i, "<"));
                } else if ch == '>' {
                    out.push((i, ">"));
                }
            }
            _ => {}
        }
    }
    out
}

fn strip_outer_parens(s: &str) -> &str {
    let mut t = s.trim();
    loop {
        if !(t.starts_with('(') && t.ends_with(')')) {
            return t;
        }
        let mut depth = 0i32;
        let mut wraps_all = true;
        for (i, c) in t.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 && i != t.len() - 1 {
                        wraps_all = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if wraps_all && depth == 0 {
            t = t[1..t.len() - 1].trim();
        } else {
            return t;
        }
    }
}

fn compile_atom(
    lhs_raw: &str,
    op: &str,
    rhs_raw: &str,
    scope: &[Option<Expr>],
    param_names: &mut Vec<String>,
    node_names: &[String],
    scalar_nodes: &[bool],
    param_indices: &mut Vec<usize>,
    curve_deps: &mut Vec<usize>,
    node_deps: &mut Vec<usize>,
    args_mask: &mut u16,
    deps_mask: &mut u16,
) -> Result<IneqAtom, &'static str> {
    let lhs = lhs_raw.trim();
    let rhs = rhs_raw.trim();
    if lhs.is_empty() || rhs.is_empty() {
        return Err("SYNTAX");
    }
    let strict = op == "<" || op == ">";
    let sign = if op == ">" || op == ">=" { 1. } else { -1. };
    let merge = |e: &Expr,
                 pi: &mut Vec<usize>,
                 cd: &mut Vec<usize>,
                 nd: &mut Vec<usize>,
                 am: &mut u16,
                 dm: &mut u16| {
        *am |= e.args;
        *dm |= e.deps;
        for &v in &e.param_indices {
            if !pi.contains(&v) {
                pi.push(v);
            }
        }
        for &v in &e.curve_deps {
            if !cd.contains(&v) {
                cd.push(v);
            }
        }
        for &v in &e.node_deps {
            if !nd.contains(&v) {
                nd.push(v);
            }
        }
    };
    let lhs_low = lhs.to_ascii_lowercase();
    if lhs_low == "y" {
        if let Ok(re) = Expr::compile_full(rhs, scope, param_names, node_names, scalar_nodes) {
            if !re.has_xy_y() {
                merge(&re, param_indices, curve_deps, node_deps, args_mask, deps_mask);
                return Ok(IneqAtom {
                    kind: AtomKind::ExplicitY {
                        rhs: re.first_rc(),
                        above: sign > 0.,
                    },
                    strict,
                });
            }
        }
    }
    if lhs_low == "x" {
        if let Ok(re) = Expr::compile_full(rhs, scope, param_names, node_names, scalar_nodes) {
            if !re.has_xy() {
                merge(&re, param_indices, curve_deps, node_deps, args_mask, deps_mask);
                return Ok(IneqAtom {
                    kind: AtomKind::ExplicitX {
                        rhs: re.first_rc(),
                        right: sign > 0.,
                    },
                    strict,
                });
            }
        }
    }
    // Check rhs == "x" (e.g. `0 <= x` in `0 <= x <= 2`)
    let rhs_low = rhs.to_ascii_lowercase();
    if rhs_low == "x" {
        if let Ok(le) = Expr::compile_full(lhs, scope, param_names, node_names, scalar_nodes) {
            if !le.has_xy() {
                merge(&le, param_indices, curve_deps, node_deps, args_mask, deps_mask);
                return Ok(IneqAtom {
                    kind: AtomKind::ExplicitX {
                        rhs: le.first_rc(),
                        right: sign < 0.,
                    },
                    strict,
                });
            }
        }
    }
    // Check rhs == "y" (e.g. `0 <= y` in `0 <= y <= 2`)
    if rhs_low == "y" {
        if let Ok(le) = Expr::compile_full(lhs, scope, param_names, node_names, scalar_nodes) {
            if !le.has_xy_y() {
                merge(&le, param_indices, curve_deps, node_deps, args_mask, deps_mask);
                return Ok(IneqAtom {
                    kind: AtomKind::ExplicitY {
                        rhs: le.first_rc(),
                        above: sign < 0.,
                    },
                    strict,
                });
            }
        }
    }
    let eq = format!("({lhs})-({rhs})=0");
    let diff = Expr::compile_full(&eq, scope, param_names, node_names, scalar_nodes)?;
    merge(&diff, param_indices, curve_deps, node_deps, args_mask, deps_mask);
    Ok(IneqAtom {
        kind: AtomKind::Implicit2D {
            diff: diff.first_rc(),
            sign,
        },
        strict,
    })
}

pub(super) struct ParsedIneq {
    pub ineq: IneqExpr,
    pub param_indices: Vec<usize>,
    pub curve_deps: Vec<usize>,
    pub node_deps: Vec<usize>,
    pub args: u16,
    pub deps: u16,
}

pub(super) fn try_parse_inequality(
    normalized: &str,
    scope: &[Option<Expr>],
    param_names: &mut Vec<String>,
    node_names: &[String],
    scalar_nodes: &[bool],
) -> Result<Option<ParsedIneq>, &'static str> {
    let s = normalized.replace('∧', "&&").replace('∨', "||");
    let has_logic = split_top_str(&s, "||").len() > 1 || split_top_str(&s, "&&").len() > 1;
    let has_cmp = !find_top_comparisons(&s).is_empty();
    if !has_logic && !has_cmp {
        return Ok(None);
    }
    let mut param_indices = Vec::new();
    let mut curve_deps = Vec::new();
    let mut node_deps = Vec::new();
    let mut args = 0u16;
    let mut deps = 0u16;

    let mut or_nodes = Vec::new();
    for or_part in split_top_str(&s, "||") {
        let or_part = strip_outer_parens(or_part);
        let mut and_nodes = Vec::new();
        for and_part in split_top_str(or_part, "&&") {
            let and_part = strip_outer_parens(and_part);
            let mut cmps = find_top_comparisons(and_part);
            // In a logical clause, equality is the conjunction of both weak
            // comparisons. Standalone equations still go to the equation parser.
            if has_logic && cmps.is_empty() {
                let mut depth = 0i32;
                for (pos, ch) in and_part.char_indices() {
                    match ch {
                        '(' => depth += 1,
                        ')' => depth -= 1,
                        '=' if depth == 0 && !and_part[..pos].ends_with('!') => {
                            cmps.push((pos, if and_part[pos..].starts_with("==") { "==" } else { "=" }));
                            break;
                        }
                        _ => {}
                    }
                }
            }
            if cmps.is_empty() {
                return Err("INEQ");
            }
            let mut operands = Vec::with_capacity(cmps.len() + 1);
            let mut prev = 0usize;
            for &(pos, op) in &cmps {
                operands.push(&and_part[prev..pos]);
                prev = pos + op.len();
            }
            operands.push(&and_part[prev..]);
            for (k, &(_, op)) in cmps.iter().enumerate() {
                let comparisons: &[&str] = if matches!(op, "=" | "==") { &["<=", ">="] } else { std::slice::from_ref(&op) };
                for &op in comparisons {
                    let atom = compile_atom(
                        operands[k],
                        op,
                        operands[k + 1],
                        scope,
                        param_names,
                        node_names,
                        scalar_nodes,
                        &mut param_indices,
                        &mut curve_deps,
                        &mut node_deps,
                        &mut args,
                        &mut deps,
                    )?;
                    and_nodes.push(IneqExpr::Atom(atom));
                }
            }
        }
        let mut and_it = and_nodes.into_iter();
        let mut acc = and_it.next().ok_or("INEQ")?;
        for next in and_it {
            acc = IneqExpr::And(Box::new(acc), Box::new(next));
        }
        or_nodes.push(acc);
    }
    let mut or_it = or_nodes.into_iter();
    let mut root = or_it.next().ok_or("INEQ")?;
    for next in or_it {
        root = IneqExpr::Or(Box::new(root), Box::new(next));
    }
    param_indices.sort_unstable();
    curve_deps.sort_unstable();
    node_deps.sort_unstable();
    Ok(Some(ParsedIneq {
        ineq: root,
        param_indices,
        curve_deps,
        node_deps,
        args,
        deps,
    }))
}

impl IneqExpr {
    pub fn holds(&self, x: f64, y: f64, p: &[f64], geo: Option<&GeoEnv>, deg: bool) -> bool {
        match self {
            IneqExpr::Atom(a) => a.holds(x, y, p, geo, deg),
            IneqExpr::And(l, r) => l.holds(x, y, p, geo, deg) && r.holds(x, y, p, geo, deg),
            IneqExpr::Or(l, r) => l.holds(x, y, p, geo, deg) || r.holds(x, y, p, geo, deg),
        }
    }
    pub fn all_strict(&self) -> bool {
        match self {
            IneqExpr::Atom(a) => a.strict,
            IneqExpr::And(l, r) | IneqExpr::Or(l, r) => l.all_strict() && r.all_strict(),
        }
    }
    fn collect_atoms<'a>(&'a self, out: &mut Vec<&'a IneqAtom>) {
        match self {
            IneqExpr::Atom(a) => out.push(a),
            IneqExpr::And(l, r) | IneqExpr::Or(l, r) => {
                l.collect_atoms(out);
                r.collect_atoms(out);
            }
        }
    }
    pub fn sample_boundaries(
        &self,
        p: &[f64],
        geo: Option<&GeoEnv>,
        deg: bool,
        b: &[f64],
        scale: f64,
    ) -> Vec<f64> {
        let (l, t, r, bot) = (b[0], b[1], b[2], b[3]);
        let mut atoms = Vec::new();
        self.collect_atoms(&mut atoms);
        let is_compound = atoms.len() > 1;
        let eps = 2.0 / scale.max(1.);
        let mut out: Vec<f64> = Vec::new();
        for atom in atoms {
            if !out.is_empty() && out.last().is_some_and(|v| v.is_finite()) {
                out.extend([NAN, NAN]);
            }
            match &atom.kind {
                AtomKind::ExplicitY { rhs, .. } => {
                    let pts = Expr::adaptive(|x| rhs.calc(x, 0., p, geo, deg), l, r, scale, scale);
                    for pair in pts.chunks_exact(2) {
                        let (x, y) = (pair[0], pair[1]);
                        if !x.is_finite() || !y.is_finite() {
                            if out.last().is_some_and(|v| v.is_finite()) {
                                out.extend([NAN, NAN]);
                            }
                            continue;
                        }
                        if !is_compound
                            || self.holds(x, y, p, geo, deg)
                            || self.holds(x, y + eps, p, geo, deg)
                            || self.holds(x, y - eps, p, geo, deg)
                        {
                            out.extend([x, y]);
                        } else if out.last().is_some_and(|v| v.is_finite()) {
                            out.extend([NAN, NAN]);
                        }
                    }
                }
                AtomKind::ExplicitX { rhs, .. } => {
                    let xv = rhs.calc(0., 0., p, geo, deg);
                    if xv.is_finite() && xv >= l - 1e-6 && xv <= r + 1e-6 {
                        let steps = 128usize;
                        for j in 0..=steps {
                            let y = bot + (t - bot) * j as f64 / steps as f64;
                            if !is_compound
                                || self.holds(xv, y, p, geo, deg)
                                || self.holds(xv + eps, y, p, geo, deg)
                                || self.holds(xv - eps, y, p, geo, deg)
                            {
                                out.extend([xv, y]);
                            } else if out.last().is_some_and(|v| v.is_finite()) {
                                out.extend([NAN, NAN]);
                            }
                        }
                    }
                }
                AtomKind::Implicit2D { diff, .. } => {
                    let w = (((r - l) * scale / 6.) as usize).clamp(32, 180);
                    let h = (((t - bot) * scale / 6.) as usize).clamp(32, 140);
                    let mut row = vec![0.; w + 1];
                    let dx = (r - l) / w as f64;
                    let dy = (t - bot) / h as f64;
                    for j in 0..=h {
                        let y = bot + j as f64 * dy;
                        let mut prev = NAN;
                        for i in 0..=w {
                            let x = l + i as f64 * dx;
                            let cur = diff.calc(x, y, p, geo, deg);
                            if j > 0 && i > 0 {
                                let z = [prev, row[i], cur, row[i - 1]];
                                let pts = [P(x - dx, y - dy), P(x, y - dy), P(x, y), P(x - dx, y)];
                                let mut hits = vec![];
                                for a in 0..4 {
                                    let b2 = (a + 1) % 4;
                                    if (z[a] < 0.) != (z[b2] < 0.) && (z[a] + z[b2]).is_finite() {
                                        let mut u = pts[a];
                                        let mut v = pts[b2];
                                        for _ in 0..9 {
                                            let m = (u + v) * 0.5;
                                            if (diff.calc(m.0, m.1, p, geo, deg) < 0.) == (z[a] < 0.) {
                                                u = m;
                                            } else {
                                                v = m;
                                            }
                                        }
                                        hits.push((u + v) * 0.5);
                                    }
                                }
                                for pair in hits.chunks_exact(2) {
                                    let mid = (pair[0] + pair[1]) * 0.5;
                                    if !is_compound
                                        || self.holds(mid.0, mid.1, p, geo, deg)
                                        || self.holds(mid.0 + eps, mid.1, p, geo, deg)
                                        || self.holds(mid.0 - eps, mid.1, p, geo, deg)
                                        || self.holds(mid.0, mid.1 + eps, p, geo, deg)
                                        || self.holds(mid.0, mid.1 - eps, p, geo, deg)
                                    {
                                        out.extend([
                                            pair[0].0, pair[0].1, pair[1].0, pair[1].1, NAN, NAN,
                                        ]);
                                        if out.len() >= 49152 {
                                            return out;
                                        }
                                    }
                                }
                            }
                            prev = row[i];
                            row[i] = cur;
                        }
                    }
                }
            }
        }
        out
    }

    pub fn sample_fill(
        &self,
        p: &[f64],
        geo: Option<&GeoEnv>,
        deg: bool,
        b: &[f64],
        scale: f64,
    ) -> Vec<f64> {
        let (l, t, r, bot) = (b[0], b[1], b[2], b[3]);
        // Fast exact polygons for simple single explicit inequalities
        if let IneqExpr::Atom(atom) = self {
            match &atom.kind {
                AtomKind::ExplicitY { rhs, above } => {
                    let cap = if *above { t } else { bot };
                    let pts = Expr::adaptive(|x| rhs.calc(x, 0., p, geo, deg), l, r, scale, scale);
                    let mut out: Vec<f64> = Vec::new();
                    let mut seg: Vec<(f64, f64)> = Vec::new();
                    let flush = |seg: &mut Vec<(f64, f64)>, out: &mut Vec<f64>| {
                        if seg.len() >= 2 {
                            let first_x = seg[0].0;
                            let last_x = seg[seg.len() - 1].0;
                            if !out.is_empty() {
                                out.extend([NAN, NAN]);
                            }
                            for &(x, y) in seg.iter() {
                                out.extend([x, y.clamp(bot - 10., t + 10.)]);
                            }
                            out.extend([last_x, cap, first_x, cap]);
                        }
                        seg.clear();
                    };
                    for pair in pts.chunks_exact(2) {
                        if pair[0].is_finite() && pair[1].is_finite() {
                            seg.push((pair[0], pair[1]));
                        } else {
                            flush(&mut seg, &mut out);
                        }
                    }
                    flush(&mut seg, &mut out);
                    return out;
                }
                AtomKind::ExplicitX { rhs, right } => {
                    let xv = rhs.calc(0., 0., p, geo, deg);
                    if !xv.is_finite() {
                        return vec![];
                    }
                    let (x0, x1) = if *right { (xv.max(l), r) } else { (l, xv.min(r)) };
                    if x0 >= x1 {
                        return vec![];
                    }
                    return vec![x0, bot, x1, bot, x1, t, x0, t];
                }
                AtomKind::Implicit2D { .. } => {}
            }
        }
        // Smooth marching-squares cell-polygon clipping for general 2D / compound inequalities
        let w = (((r - l) * scale / 10.) as usize).clamp(36, 96);
        let h = (((t - bot) * scale / 10.) as usize).clamp(28, 72);
        let dx = (r - l) / w as f64;
        let dy = (t - bot) / h as f64;
        let mut grid = vec![false; (w + 1) * (h + 1)];
        for j in 0..=h {
            let y = bot + j as f64 * dy;
            for i in 0..=w {
                let x = l + i as f64 * dx;
                grid[j * (w + 1) + i] = self.holds(x, y, p, geo, deg);
            }
        }
        let mut out: Vec<f64> = Vec::new();
        let emit_poly = |pts: &[P], out: &mut Vec<f64>| {
            if pts.len() < 3 {
                return;
            }
            if !out.is_empty() {
                out.extend([NAN, NAN]);
            }
            for q in pts {
                out.extend([q.0, q.1]);
            }
        };
        let bisect_edge = |a: P, b: P, a_in: bool| -> P {
            let (mut u, mut v) = (a, b);
            for _ in 0..7 {
                let m = (u + v) * 0.5;
                if self.holds(m.0, m.1, p, geo, deg) == a_in {
                    u = m;
                } else {
                    v = m;
                }
            }
            (u + v) * 0.5
        };
        for j in 0..h {
            let y0 = bot + j as f64 * dy;
            let y1 = y0 + dy;
            let mut strip_start: Option<usize> = None;
            for i in 0..=w {
                let full_in = i < w
                    && grid[j * (w + 1) + i]
                    && grid[j * (w + 1) + i + 1]
                    && grid[(j + 1) * (w + 1) + i + 1]
                    && grid[(j + 1) * (w + 1) + i];
                if full_in {
                    strip_start.get_or_insert(i);
                    continue;
                }
                if let Some(si) = strip_start.take() {
                    let x0 = l + si as f64 * dx;
                    let x1 = l + i as f64 * dx;
                    emit_poly(&[P(x0, y0), P(x1, y0), P(x1, y1), P(x0, y1)], &mut out);
                }
                if i >= w {
                    break;
                }
                let x0 = l + i as f64 * dx;
                let x1 = x0 + dx;
                let corners = [P(x0, y0), P(x1, y0), P(x1, y1), P(x0, y1)];
                let inside = [
                    grid[j * (w + 1) + i],
                    grid[j * (w + 1) + i + 1],
                    grid[(j + 1) * (w + 1) + i + 1],
                    grid[(j + 1) * (w + 1) + i],
                ];
                let count = inside.iter().filter(|&&b| b).count();
                if count == 0 {
                    continue;
                }
                let mut poly = Vec::with_capacity(6);
                for k in 0..4 {
                    let nk = (k + 1) % 4;
                    if inside[k] {
                        poly.push(corners[k]);
                    }
                    if inside[k] != inside[nk] {
                        poly.push(bisect_edge(corners[k], corners[nk], inside[k]));
                    }
                }
                emit_poly(&poly, &mut out);
                if out.len() >= 120000 {
                    return out;
                }
            }
        }
        out
    }
}
