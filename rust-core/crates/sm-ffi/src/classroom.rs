// Classroom-specific numeric policy. Keep the upstream symbolic evaluator unchanged.
use crate::json::{parse, JsonValue as J};
use smapimath_core::dynexpr::{self, Node};

fn denominators<'a>(ast: &'a Node, out: &mut Vec<&'a Node>) {
    match ast {
        Node::Bin(op, a, b) => {
            if *op == '/' {
                out.push(b);
            }
            denominators(a, out);
            denominators(b, out);
        }
        Node::Call(_, a) | Node::Neg(a) => denominators(a, out),
        _ => {}
    }
}

pub fn value(ast: &Node, tokens: &[String], values: &[f64], params: &[String], pv: &[f64]) -> f64 {
    let mut guards = vec![];
    denominators(ast, &mut guards);
    for d in guards {
        if dynexpr::eval_ast(d, tokens, values, params, pv).abs() < 1e-5 {
            return f64::NAN;
        }
    }
    dynexpr::eval_ast(ast, tokens, values, params, pv)
}

fn source(node: &Node) -> String {
    match node {
        Node::Num(v) => v.to_string(),
        Node::Var(v) | Node::Param(v) => v.clone(),
        Node::Neg(x) => format!("(-{})", source(x)),
        Node::Call(name, x) => format!("{name}({})", source(x)),
        Node::Bin(op, x, y) => format!("({}{}{})", source(x), op, source(y)),
    }
}

// Evaluate denominator probes together with the requested series in one shadow-world pass.
pub fn sweep(exprs: &str, names: &str, run: impl FnOnce(&str) -> String) -> String {
    let tokens = names.split(',').map(str::to_owned).collect::<Vec<_>>();
    let mut all = exprs.to_owned();
    let mut probes = vec![];
    for (i, expr) in exprs.lines().filter(|x| !x.trim().is_empty()).enumerate() {
        if let Ok((ast, _, _)) = dynexpr::parse_ast(expr, &tokens) {
            let mut nodes = vec![];
            denominators(&ast, &mut nodes);
            for n in nodes {
                probes.push(i);
                all.push('\n');
                all.push_str(&source(n));
            }
        }
    }
    let raw = run(&all);
    let Ok(J::Object(mut map)) = parse(&raw) else {
        return raw;
    };
    let Some(J::Array(series)) = map.get_mut("series") else {
        return raw;
    };
    if probes.len() > series.len() {
        return raw;
    }
    let extras = series.split_off(series.len() - probes.len());
    for (i, extra) in probes.into_iter().zip(extras) {
        let Some(J::Object(row)) = series.get_mut(i) else {
            continue;
        };
        let Some(J::Array(ys)) = row.get_mut("ys") else {
            continue;
        };
        for (v, d) in ys
            .iter_mut()
            .zip(extra.get("ys").and_then(J::as_array).unwrap_or(&[]))
        {
            if d.as_f64().is_none_or(|d| d.abs() < 1e-5) {
                *v = J::Null;
            }
        }
    }
    for row in series {
        let J::Object(row) = row else { continue };
        let Some(J::Array(ys)) = row.get("ys") else {
            continue;
        };
        let mut values = ys.iter().filter_map(J::as_f64).collect::<Vec<_>>();
        if values.is_empty() {
            continue;
        }
        if values.len() != ys.len() {
            row.insert("invariant".into(), J::Bool(false));
            row.insert("sampleStable".into(), J::Bool(false));
            row.insert("exactVal".into(), J::String(String::new()));
        }
        let (lo, hi, clipped) = bounds(&mut values);
        row.insert("yMin".into(), J::Number(lo));
        row.insert("yMax".into(), J::Number(hi));
        row.insert("clipped".into(), J::Bool(clipped));
    }
    J::Object(map).to_json_string()
}

pub fn bounds(v: &mut [f64]) -> (f64, f64, bool) {
    if v.is_empty() {
        return (-1., 1., false);
    }
    v.sort_unstable_by(f64::total_cmp);
    let n = v.len() - 1;
    let (lo, hi) = (v[n / 20], v[n - n / 20]);
    let pad = if hi - lo < 1e-8 {
        0.5
    } else {
        (hi - lo) * 0.08
    };
    (lo - pad, hi + pad, v[0] < lo - pad || v[n] > hi + pad)
}
