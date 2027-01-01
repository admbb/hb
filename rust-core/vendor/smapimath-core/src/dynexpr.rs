use super::{geometry::Path, symbolic, Shape, World};
use std::f64::consts::{E, PI};
use std::fmt::Write as _;

const ADJUSTABLE_PARAMS: &[&str] = &["k", "a", "b", "c", "m", "n"];
const BUILTIN_FNS: &[&str] = &["sqrt", "abs", "sin", "cos", "tan"];

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    ConstPi,
    ConstE,
    Ident(String),
    SqrtPrefix,
    Op(char),
    Sup2,
    Sup3,
    LParen,
    RParen,
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '∠' || c == '△'
}

fn is_ident_cont(c: char) -> bool {
    c.is_alphanumeric()
        || c == '_'
        || c == '\''
        || c == '′'
        || ('₀'..='₉').contains(&c)
}

fn tokenize(raw: &str, known_tokens: &[String]) -> Result<Vec<Tok>, String> {
    let normalized = raw
        .replace('−', "-")
        .replace('×', "*")
        .replace('·', "*")
        .replace('÷', "/")
        .replace('½', "0.5")
        .replace('（', "(")
        .replace('）', ")");
    let chars: Vec<char> = normalized.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || (ch == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit()) {
            let start = i;
            let mut dot = false;
            while i < chars.len() && (chars[i].is_ascii_digit() || (!dot && chars[i] == '.')) {
                if chars[i] == '.' {
                    dot = true;
                }
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            let v = s.parse::<f64>().map_err(|_| format!("无法解析数字：{s}"))?;
            out.push(Tok::Num(v));
            continue;
        }
        match ch {
            'π' => {
                out.push(Tok::ConstPi);
                i += 1;
            }
            '√' => {
                out.push(Tok::SqrtPrefix);
                i += 1;
            }
            '²' => {
                out.push(Tok::Sup2);
                i += 1;
            }
            '³' => {
                out.push(Tok::Sup3);
                i += 1;
            }
            '(' => {
                out.push(Tok::LParen);
                i += 1;
            }
            ')' => {
                out.push(Tok::RParen);
                i += 1;
            }
            '+' | '-' | '*' | '/' | '^' => {
                out.push(Tok::Op(ch));
                i += 1;
            }
            '|' => {
                // Convert matching |...| to abs(...) on first pass handled simply below
                return Err("请使用 abs(...) 表示绝对值".into());
            }
            _ if is_ident_start(ch) => {
                let start = i;
                i += 1;
                while i < chars.len() && is_ident_cont(chars[i]) {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                if word == "pi" || word == "PI" {
                    out.push(Tok::ConstPi);
                } else if word == "e" && !known_tokens.iter().any(|t| t == "e") {
                    out.push(Tok::ConstE);
                } else {
                    out.push(Tok::Ident(word));
                }
            }
            _ => return Err(format!("不支持的字符：{ch}")),
        }
    }

    // Insert implicit multiplication tokens
    let mut with_mul = Vec::with_capacity(out.len() * 2);
    for (idx, tok) in out.into_iter().enumerate() {
        if idx > 0 {
            let prev = with_mul.last().unwrap();
            let prev_val = matches!(
                prev,
                Tok::Num(_) | Tok::ConstPi | Tok::ConstE | Tok::RParen | Tok::Sup2 | Tok::Sup3
            );
            let prev_non_fn_ident = match prev {
                Tok::Ident(s) => !BUILTIN_FNS.contains(&s.as_str()),
                _ => false,
            };
            let next_starts_atom = matches!(
                tok,
                Tok::Ident(_) | Tok::ConstPi | Tok::ConstE | Tok::SqrtPrefix | Tok::LParen
            );
            let next_mul_after_ident = matches!(
                tok,
                Tok::LParen | Tok::SqrtPrefix | Tok::ConstPi | Tok::ConstE
            );
            if (prev_val && next_starts_atom) || (prev_non_fn_ident && next_mul_after_ident) {
                with_mul.push(Tok::Op('*'));
            }
        }
        with_mul.push(tok);
    }
    Ok(with_mul)
}

#[derive(Clone, Debug)]
pub enum Node {
    Num(f64),
    Var(String),
    Param(String),
    Neg(Box<Node>),
    Bin(char, Box<Node>, Box<Node>),
    Call(String, Box<Node>),
}

struct Parser<'a> {
    toks: &'a [Tok],
    pos: usize,
    known_tokens: &'a [String],
    found_params: Vec<String>,
    found_vars: Vec<String>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Tok> {
        self.toks.get(self.pos)
    }
    fn eat(&mut self) -> Option<&'a Tok> {
        let t = self.toks.get(self.pos);
        if t.is_some() {
            self.pos += 1;
        }
        t
    }
    fn parse_add(&mut self) -> Result<Node, String> {
        let mut left = self.parse_mul()?;
        while let Some(Tok::Op(op @ ('+' | '-'))) = self.peek() {
            let op = *op;
            self.eat();
            let right = self.parse_mul()?;
            left = Node::Bin(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }
    fn parse_mul(&mut self) -> Result<Node, String> {
        let mut left = self.parse_unary()?;
        while let Some(Tok::Op(op @ ('*' | '/'))) = self.peek() {
            let op = *op;
            self.eat();
            let right = self.parse_unary()?;
            left = Node::Bin(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }
    fn parse_unary(&mut self) -> Result<Node, String> {
        match self.peek() {
            Some(Tok::Op('-')) => {
                self.eat();
                Ok(Node::Neg(Box::new(self.parse_unary()?)))
            }
            Some(Tok::Op('+')) => {
                self.eat();
                self.parse_unary()
            }
            _ => self.parse_pow(),
        }
    }
    fn parse_pow(&mut self) -> Result<Node, String> {
        let mut base = self.parse_postfix()?;
        if let Some(Tok::Op('^')) = self.peek() {
            self.eat();
            let exp = self.parse_unary()?;
            base = Node::Bin('^', Box::new(base), Box::new(exp));
        }
        Ok(base)
    }
    fn parse_postfix(&mut self) -> Result<Node, String> {
        let mut node = self.parse_atom()?;
        loop {
            match self.peek() {
                Some(Tok::Sup2) => {
                    self.eat();
                    node = Node::Bin('^', Box::new(node), Box::new(Node::Num(2.0)));
                }
                Some(Tok::Sup3) => {
                    self.eat();
                    node = Node::Bin('^', Box::new(node), Box::new(Node::Num(3.0)));
                }
                _ => break,
            }
        }
        Ok(node)
    }
    fn parse_atom(&mut self) -> Result<Node, String> {
        match self.eat() {
            Some(Tok::Num(v)) => Ok(Node::Num(*v)),
            Some(Tok::ConstPi) => Ok(Node::Num(PI)),
            Some(Tok::ConstE) => Ok(Node::Num(E)),
            Some(Tok::SqrtPrefix) => {
                let inner = self.parse_atom()?;
                Ok(Node::Call("sqrt".into(), Box::new(inner)))
            }
            Some(Tok::LParen) => {
                let inner = self.parse_add()?;
                match self.eat() {
                    Some(Tok::RParen) => Ok(inner),
                    _ => Err("缺少右括号 )".into()),
                }
            }
            Some(Tok::Ident(name)) => {
                if BUILTIN_FNS.contains(&name.as_str()) {
                    let arg = match self.peek() {
                        Some(Tok::LParen) => {
                            self.eat();
                            let inner = self.parse_add()?;
                            match self.eat() {
                                Some(Tok::RParen) => inner,
                                _ => return Err(format!("{name}(...) 缺少右括号 )")),
                            }
                        }
                        _ => self.parse_atom()?,
                    };
                    return Ok(Node::Call(name.clone(), Box::new(arg)));
                }
                if self.known_tokens.iter().any(|t| t == name) {
                    if !self.found_vars.contains(name) {
                        self.found_vars.push(name.clone());
                    }
                    Ok(Node::Var(name.clone()))
                } else if ADJUSTABLE_PARAMS.contains(&name.as_str()) {
                    if !self.found_params.contains(name) {
                        self.found_params.push(name.clone());
                    }
                    Ok(Node::Param(name.clone()))
                } else {
                    Err(format!("未识别对象或参数：{name}"))
                }
            }
            _ => Err("表达式不完整".into()),
        }
    }
}

pub fn parse_ast(
    expr: &str,
    known_tokens: &[String],
) -> Result<(Node, Vec<String>, Vec<String>), String> {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return Err("表达式不能为空".into());
    }
    let toks = tokenize(trimmed, known_tokens)?;
    if toks.is_empty() {
        return Err("表达式不能为空".into());
    }
    let mut p = Parser {
        toks: &toks,
        pos: 0,
        known_tokens,
        found_params: Vec::new(),
        found_vars: Vec::new(),
    };
    let node = p.parse_add()?;
    if p.pos != toks.len() {
        return Err("表达式末尾有多余符号".into());
    }
    Ok((node, p.found_vars, p.found_params))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DimVal {
    len: i8,
    ang: i8,
    poly: bool, // pure constants / adjustable params adapt in +/-
}

fn parse_dim_str(s: &str) -> DimVal {
    match s.trim() {
        "length" => DimVal { len: 1, ang: 0, poly: false },
        "area" => DimVal { len: 2, ang: 0, poly: false },
        "angle" => DimVal { len: 0, ang: 1, poly: false },
        "scalar" => DimVal { len: 0, ang: 0, poly: false },
        _ => DimVal { len: 0, ang: 0, poly: true },
    }
}

fn dim_to_str(d: DimVal) -> &'static str {
    match (d.len, d.ang) {
        (1, 0) => "length",
        (2, 0) => "area",
        (0, 1) => "angle",
        (0, 0) => "scalar",
        _ => "compound",
    }
}

fn infer_dim(
    node: &Node,
    tokens: &[String],
    dims: &[DimVal],
) -> Result<DimVal, String> {
    match node {
        Node::Num(_) | Node::Param(_) => Ok(DimVal { len: 0, ang: 0, poly: true }),
        Node::Var(name) => {
            if let Some(idx) = tokens.iter().position(|t| t == name) {
                Ok(dims.get(idx).copied().unwrap_or(DimVal { len: 0, ang: 0, poly: false }))
            } else {
                Ok(DimVal { len: 0, ang: 0, poly: false })
            }
        }
        Node::Neg(inner) => infer_dim(inner, tokens, dims),
        Node::Call(name, arg) => {
            let d = infer_dim(arg, tokens, dims)?;
            match name.as_str() {
                "abs" => Ok(d),
                "sqrt" => {
                    if d.poly {
                        Ok(DimVal { len: 0, ang: 0, poly: true })
                    } else if d.len % 2 == 0 && d.ang == 0 {
                        Ok(DimVal { len: d.len / 2, ang: 0, poly: false })
                    } else {
                        Ok(DimVal { len: 0, ang: 0, poly: false })
                    }
                }
                "sin" | "cos" | "tan" => Ok(DimVal { len: 0, ang: 0, poly: false }),
                _ => Ok(d),
            }
        }
        Node::Bin(op, l, r) => {
            let dl = infer_dim(l, tokens, dims)?;
            let dr = infer_dim(r, tokens, dims)?;
            match op {
                '+' | '-' => {
                    if dl.poly && dr.poly {
                        Ok(DimVal { len: 0, ang: 0, poly: true })
                    } else if dl.poly {
                        Ok(dr)
                    } else if dr.poly {
                        Ok(dl)
                    } else if dl.len == dr.len && dl.ang == dr.ang {
                        Ok(DimVal { len: dl.len, ang: dl.ang, poly: false })
                    } else {
                        Err("量纲不一致：不能直接相加减".into())
                    }
                }
                '*' => Ok(DimVal {
                    len: dl.len.saturating_add(dr.len),
                    ang: dl.ang.saturating_add(dr.ang),
                    poly: dl.poly && dr.poly,
                }),
                '/' => Ok(DimVal {
                    len: dl.len.saturating_sub(dr.len),
                    ang: dl.ang.saturating_sub(dr.ang),
                    poly: dl.poly && dr.poly,
                }),
                '^' => {
                    if let Node::Num(p) = r.as_ref() {
                        if p.fract().abs() < 1e-9 && p.abs() <= 4.0 {
                            let pi = p.round() as i8;
                            return Ok(DimVal {
                                len: dl.len.saturating_mul(pi),
                                ang: dl.ang.saturating_mul(pi),
                                poly: dl.poly,
                            });
                        }
                    }
                    Ok(DimVal { len: 0, ang: 0, poly: false })
                }
                _ => Ok(DimVal { len: 0, ang: 0, poly: false }),
            }
        }
    }
}

fn collect_vars(node: &Node, out: &mut Vec<String>) {
    match node {
        Node::Var(s) => {
            if !out.contains(s) {
                out.push(s.clone());
            }
        }
        Node::Neg(a) | Node::Call(_, a) => collect_vars(a, out),
        Node::Bin(_, a, b) => {
            collect_vars(a, out);
            collect_vars(b, out);
        }
        _ => {}
    }
}

pub fn eval_ast(
    node: &Node,
    tokens: &[String],
    token_vals: &[f64],
    params: &[String],
    param_vals: &[f64],
) -> f64 {
    match node {
        Node::Num(v) => *v,
        Node::Var(name) => tokens
            .iter()
            .position(|t| t == name)
            .and_then(|i| token_vals.get(i).copied())
            .unwrap_or(f64::NAN),
        Node::Param(name) => params
            .iter()
            .position(|p| p == name)
            .and_then(|i| param_vals.get(i).copied())
            .unwrap_or(1.0),
        Node::Neg(a) => -eval_ast(a, tokens, token_vals, params, param_vals),
        Node::Bin(op, l, r) => {
            let lv = eval_ast(l, tokens, token_vals, params, param_vals);
            let rv = eval_ast(r, tokens, token_vals, params, param_vals);
            if !lv.is_finite() || !rv.is_finite() {
                return f64::NAN;
            }
            match op {
                '+' => lv + rv,
                '-' => lv - rv,
                '*' => lv * rv,
                '/' => {
                    let quotient = lv / rv;
                    if quotient.is_finite() { quotient } else { f64::NAN }
                }
                '^' => {
                    let v = lv.powf(rv);
                    if v.is_finite() { v } else { f64::NAN }
                }
                _ => f64::NAN,
            }
        }
        Node::Call(name, arg) => {
            let x = eval_ast(arg, tokens, token_vals, params, param_vals);
            if !x.is_finite() {
                return f64::NAN;
            }
            match name.as_str() {
                "sqrt" => x.sqrt(),
                "abs" => x.abs(),
                "sin" => x.sin(),
                "cos" => x.cos(),
                "tan" => {
                    if x.abs() % std::f64::consts::PI == std::f64::consts::FRAC_PI_2 {
                        f64::NAN
                    } else {
                        x.tan()
                    }
                }
                _ => f64::NAN,
            }
        }
    }
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn str_list_json(items: &[String]) -> String {
    let mut out = String::from("[");
    for (i, s) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "\"{}\"", json_escape(s));
    }
    out.push(']');
    out
}

pub fn parse_dyn_expr_json(expr: &str, token_names_csv: &str, token_dims_csv: &str) -> String {
    let tokens: Vec<String> = if token_names_csv.is_empty() {
        vec![]
    } else {
        token_names_csv.split(',').map(str::to_owned).collect()
    };
    let dims: Vec<DimVal> = if token_dims_csv.is_empty() {
        vec![]
    } else {
        token_dims_csv.split(',').map(parse_dim_str).collect()
    };
    match parse_ast(expr, &tokens) {
        Err(msg) => format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(&msg)),
        Ok((ast, vars, params)) => match infer_dim(&ast, &tokens, &dims) {
            Err(msg) => format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(&msg)),
            Ok(d) => {
                let (is_ratio, num_tokens, den_tokens) = match &ast {
                    Node::Bin('/', num, den) => {
                        let mut nt = Vec::new();
                        let mut dt = Vec::new();
                        collect_vars(num, &mut nt);
                        collect_vars(den, &mut dt);
                        (true, nt, dt)
                    }
                    _ => (false, vec![], vec![]),
                };
                format!(
                    "{{\"ok\":true,\"dim\":\"{}\",\"vars\":{},\"params\":{},\"isRatio\":{},\"numTokens\":{},\"denTokens\":{}}}",
                    dim_to_str(d),
                    str_list_json(&vars),
                    str_list_json(&params),
                    is_ratio,
                    str_list_json(&num_tokens),
                    str_list_json(&den_tokens),
                )
            }
        },
    }
}

pub fn eval_dyn_expr(
    expr: &str,
    token_names_csv: &str,
    token_vals: &[f64],
    param_names_csv: &str,
    param_vals: &[f64],
) -> f64 {
    let tokens: Vec<String> = if token_names_csv.is_empty() {
        vec![]
    } else {
        token_names_csv.split(',').map(str::to_owned).collect()
    };
    let params: Vec<String> = if param_names_csv.is_empty() {
        vec![]
    } else {
        param_names_csv.split(',').map(str::to_owned).collect()
    };
    let Ok((ast, _, _)) = parse_ast(expr, &tokens) else {
        return f64::NAN;
    };
    eval_ast(&ast, &tokens, token_vals, &params, param_vals)
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.;
    }
    let idx = q.clamp(0., 1.) * (sorted.len() - 1) as f64;
    let lo = idx.floor() as usize;
    let hi = idx.ceil() as usize;
    let frac = idx - lo as f64;
    sorted[lo] + (sorted[hi] - sorted[lo]) * frac
}

pub fn robust_y_bounds(ys: &[f64]) -> (f64, f64, bool) {
    let mut vals: Vec<f64> = ys.iter().copied().filter(|v| v.is_finite()).collect();
    if vals.is_empty() {
        return (-1., 1., false);
    }
    vals.sort_by(f64::total_cmp);
    let raw_min = vals[0];
    let raw_max = vals[vals.len() - 1];
    let p5 = quantile(&vals, 0.05);
    let q1 = quantile(&vals, 0.25);
    let q3 = quantile(&vals, 0.75);
    let p95 = quantile(&vals, 0.95);
    let iqr = (q3 - q1).max(0.);
    // Combine 5%-95% quantile with 1.5*IQR fence to suppress asymptote spikes
    let lo_fence = if iqr > 1e-9 {
        (q1 - 1.5 * iqr).max(p5 - iqr).max(raw_min)
    } else {
        p5.max(raw_min)
    };
    let hi_fence = if iqr > 1e-9 {
        (q3 + 1.5 * iqr).min(p95 + iqr).min(raw_max)
    } else {
        p95.min(raw_max)
    };
    let (mut lo, mut hi) = if hi_fence > lo_fence + 1e-9 {
        (lo_fence, hi_fence)
    } else {
        (raw_min, raw_max)
    };
    let clipped = (raw_max > hi + 1e-6 * (1. + hi.abs())) || (raw_min < lo - 1e-6 * (1. + lo.abs()));
    let span = hi - lo;
    let pad = if span < 1e-6 { 0.5 } else { span * 0.12 };
    lo -= pad;
    hi += pad;
    (lo, hi, clipped)
}

fn measure_node(world: &World, ni: usize) -> f64 {
    if ni >= world.values.len() {
        return f64::NAN;
    }
    // Coincident endpoints have distance zero even when their supporting
    // line is undefined. Measure the points directly in that case.
    if let Some(&[2., a, b, _]) = world.inputs.get(ni) {
        if let (Shape::Pt(p), Shape::Pt(q)) = (world.value(a as usize), world.value(b as usize)) {
            return (p - q).len();
        }
    }
    match world.value(ni) {
        Shape::Circle(_, r) => r,
        Shape::Pt(p) => {
            let m = world.metric(ni);
            if m.is_finite() { m } else { p.0 }
        }
        Shape::Line(..) => world.metric(ni),
        Shape::Bad(_) => f64::NAN,
    }
}

// Certify |AP| + |PB| = |AB| only when the driver is constrained to AB.
// Numerical agreement alone cannot establish an identity.
fn segment_sum(world: &World, driver: usize, ast: &Node, tokens: &[String], ids: &[i32]) -> Option<f64> {
    let Node::Bin('+', lhs, rhs) = ast else { return None };
    let [9., host, -1., _] = world.inputs[driver] else { return None };
    let [2., a, b, _] = *world.inputs.get(host as usize)? else { return None };
    let endpoint = |term: &Node| {
        let Node::Var(name) = term else { return None };
        let slot = tokens.iter().position(|t| t == name)?;
        let [2., p, q, _] = *world.inputs.get(*ids.get(slot)? as usize)? else { return None };
        if p == driver as f64 { Some(q) } else if q == driver as f64 { Some(p) } else { None }
    };
    let pair = (endpoint(lhs)?, endpoint(rhs)?);
    (pair == (a, b) || pair == (b, a)).then(|| world.metric(host as usize))
}

pub fn sweep_dyn_exprs_json(
    world: &World,
    driver_idx: usize,
    steps: usize,
    exprs_sep: &str,
    token_names_csv: &str,
    token_node_ids: &[i32],
    param_names_csv: &str,
    param_vals: &[f64],
    x_expr: &str,
) -> String {
    if driver_idx >= world.inputs.len() {
        return "{\"ok\":false,\"error\":\"驱动点无效\"}".into();
    }
    let p_row = world.inputs[driver_idx];
    let op = p_row[0] as usize;
    if op != 9 && op != 10 {
        return "{\"ok\":false,\"error\":\"当前对象不是路径动点\"}".into();
    }
    let steps = steps.clamp(16, 320);
    let (lo, hi, current_t) = if op == 9 {
        let host = p_row[1] as usize;
        let edge = p_row[2];
        let cur = p_row[3];
        if edge >= 0. {
            (0., 1., cur)
        } else {
            let lim = world.limit(host);
            let is_circle = matches!(world.value(host), Shape::Circle(..))
                || matches!(world.paths.get(host), Some(Path::Focus(..) | Path::Five(..)));
            if is_circle {
                (0., lim, cur)
            } else if matches!(world.paths.get(host), Some(Path::Arc(..)))
                || matches!(world.value(host), Shape::Line(_, _, true))
                || matches!(world.kind(host), "segment" | "arrow")
            {
                (
                    0.,
                    if matches!(world.value(host), Shape::Line(_, _, true))
                        || matches!(world.kind(host), "segment" | "arrow")
                    {
                        1.
                    } else {
                        lim
                    },
                    cur,
                )
            } else if world.kind(host) == "ray" {
                (0., 8., cur)
            } else {
                (-6., 6., cur)
            }
        }
    } else {
        let host = p_row[1] as usize;
        let cur = p_row[2];
        let Some(e) = world.expr(host) else {
            return "{\"ok\":false,\"error\":\"宿主曲线无效\"}".into();
        };
        if e.kind == 1 || e.kind == 2 {
            (e.lo, e.hi, cur)
        } else {
            (-6., 6., cur)
        }
    };

    let tokens: Vec<String> = if token_names_csv.is_empty() {
        vec![]
    } else {
        token_names_csv.split(',').map(str::to_owned).collect()
    };
    let params: Vec<String> = if param_names_csv.is_empty() {
        vec![]
    } else {
        param_names_csv.split(',').map(str::to_owned).collect()
    };
    let expr_strs: Vec<&str> = exprs_sep
        .split('\n')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if expr_strs.is_empty() {
        return "{\"ok\":false,\"error\":\"无表达式\"}".into();
    }
    let mut asts = Vec::with_capacity(expr_strs.len());
    for es in &expr_strs {
        let Ok((ast, _, _)) = parse_ast(es, &tokens) else {
            return format!("{{\"ok\":false,\"error\":\"表达式有误：{}\"}}", json_escape(es));
        };
        asts.push(ast);
    }
    let x_ast = if !x_expr.trim().is_empty() {
        parse_ast(x_expr.trim(), &tokens).ok().map(|v| v.0)
    } else {
        None
    };

    // Single-pass shadow DAG clone (original World untouched!)
    let mut scratch = world.clone();
    let n_nodes = scratch.inputs.len();
    let mut data = Vec::with_capacity(3 + n_nodes * 4);
    data.push(scratch.param_values[0]);
    data.push(scratch.param_values[1]);
    data.push(scratch.param_values[2]);
    for row in &scratch.inputs {
        data.extend_from_slice(row);
    }
    let t_slot = 3 + driver_idx * 4 + if op == 9 { 3 } else { 2 };

    let mut ts = Vec::with_capacity(steps + 1);
    let mut xs = Vec::with_capacity(steps + 1);
    let mut series_ys: Vec<Vec<f64>> = vec![Vec::with_capacity(steps + 1); asts.len()];
    let mut tok_vals = vec![f64::NAN; tokens.len()];

    for k in 0..=steps {
        let t = lo + (hi - lo) * (k as f64 / steps as f64);
        data[t_slot] = t;
        scratch.batch_motion(&data, Some(usize::MAX));
        for (ti, &ni) in token_node_ids.iter().enumerate() {
            if ti < tok_vals.len() {
                tok_vals[ti] = if ni >= 0 {
                    measure_node(&scratch, ni as usize)
                } else {
                    f64::NAN
                };
            }
        }
        let x_val = x_ast
            .as_ref()
            .map_or(t, |xa| eval_ast(xa, &tokens, &tok_vals, &params, param_vals));
        ts.push(t);
        xs.push(x_val);
        for (si, ast) in asts.iter().enumerate() {
            series_ys[si].push(eval_ast(ast, &tokens, &tok_vals, &params, param_vals));
        }
    }

    // Check whether X axis is strictly monotonic
    let mut inc = true;
    let mut dec = true;
    for w in xs.windows(2) {
        if w[0].is_finite() && w[1].is_finite() {
            if w[1] < w[0] - 1e-9 {
                inc = false;
            }
            if w[1] > w[0] + 1e-9 {
                dec = false;
            }
        }
    }
    let monotonic = x_ast.is_none() || inc || dec;

    let mut out = String::with_capacity(8192);
    let _ = write!(
        out,
        "{{\"ok\":true,\"lo\":{lo:.6},\"hi\":{hi:.6},\"currentT\":{current_t:.6},\"monotonic\":{monotonic},\"ts\":["
    );
    for (i, v) in ts.iter().enumerate() {
        if i > 0 { out.push(','); }
        let _ = write!(out, "{v}");
    }
    out.push_str("],\"xs\":[");
    for (i, v) in xs.iter().enumerate() {
        if i > 0 { out.push(','); }
        if v.is_finite() {
            let _ = write!(out, "{v}");
        } else {
            out.push_str("null");
        }
    }
    out.push_str("],\"series\":[");
    for (si, ys) in series_ys.iter().enumerate() {
        if si > 0 { out.push(','); }
        let (y_min, y_max, clipped) = robust_y_bounds(ys);
        let finite: Vec<f64> = ys.iter().copied().filter(|v| v.is_finite()).collect();
        let min = finite.iter().copied().fold(f64::INFINITY, f64::min);
        let max = finite.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let spread = max - min;
        let tolerance = 32. * f64::EPSILON * max.abs().max(min.abs());
        let stable = finite.len() == ys.len() && spread <= tolerance;
        let ratio = finite.len() as f64 / ys.len() as f64;
        let certified = segment_sum(world, driver_idx, &asts[si], &tokens, token_node_ids)
            .filter(|v| stable && v.is_finite() && (v - min).abs() <= tolerance);
        let invariant = certified.is_some();
        let exact_val = certified.map(symbolic::format_exact).unwrap_or_default();
        let number = |v: f64| if v.is_finite() { v.to_string() } else { "null".into() };
        let spread = number(spread);
        let tolerance = number(tolerance);
        // Local extrema extraction on fine sweeps
        let mut extrema: Vec<(f64, f64, f64)> = Vec::new();
        if steps >= 120 {
            for k in 1..ys.len().saturating_sub(1) {
                let (a, b, c) = (ys[k - 1], ys[k], ys[k + 1]);
                if !(a.is_finite() && b.is_finite() && c.is_finite() && xs[k].is_finite()) {
                    continue;
                }
                if (b <= a && b <= c && (b < a || b < c)) || (b >= a && b >= c && (b > a || b > c)) {
                    if (b - a).abs() > 1e-7 || (b - c).abs() > 1e-7 {
                        extrema.push((ts[k], xs[k], b));
                        if extrema.len() >= 12 {
                            break;
                        }
                    }
                }
            }
        }
        out.push_str("{\"ys\":[");
        for (i, v) in ys.iter().enumerate() {
            if i > 0 { out.push(','); }
            if v.is_finite() {
                let _ = write!(out, "{v}");
            } else {
                out.push_str("null");
            }
        }
        let _ = write!(
            out,
            "],\"spread\":{spread},\"validRatio\":{ratio},\"tolerance\":{tolerance},\"sampleStable\":{stable},\"yMin\":{y_min},\"yMax\":{y_max},\"clipped\":{clipped},\"invariant\":{invariant},\"exactVal\":\"{}\",\"extrema\":[",
            json_escape(&exact_val)
        );
        for (ei, &(et, ex, ey)) in extrema.iter().enumerate() {
            if ei > 0 { out.push(','); }
            let _ = write!(out, "[{et:.5},{ex:.5},{ey:.5}]");
        }
        out.push_str("]}");
    }
    out.push_str("]}");
    out
}
