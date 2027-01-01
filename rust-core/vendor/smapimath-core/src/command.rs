use super::{
    expr::{resolve_node_name, Expr, XyPoly},
    naming::{is_reserved_ident, is_valid_label},
    World,
};

fn jstr(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn err_json(msg: &str) -> String {
    format!("{{\"ok\":false,\"error\":{}}}", jstr(msg))
}

fn is_point_kind(k: &str) -> bool {
    matches!(
        k,
        "point"
            | "exprPoint"
            | "glider"
            | "curvePoint"
            | "midpoint"
            | "intersection"
            | "translated"
            | "inverse"
            | "centerPoint"
            | "contactPoint"
            | "cross"
            | "meet"
            | "root"
            | "extreme"
            | "shift"
            | "rotate"
            | "scale"
            | "reflect"
            | "conicFocus"
            | "conicVertex"
            | "axisCross"
            | "curveAxis"
    )
}

fn is_line_kind(k: &str) -> bool {
    k.starts_with("fit")
        || matches!(
            k,
            "line"
                | "exprLine"
                | "segment"
                | "ray"
                | "arrow"
                | "parallel"
                | "perpendicular"
                | "normalBisector"
                | "bisector"
                | "contactLine"
                | "polarLine"
                | "tangent"
                | "dynTangent"
                | "conicAsymptote"
                | "conicDirectrix"
        )
}

fn is_circle_kind(k: &str) -> bool {
    matches!(
        k,
        "circle" | "exprCircle" | "circleRadius" | "circumcircle" | "incircle" | "compass"
    )
}

fn is_conic_kind(k: &str) -> bool {
    matches!(k, "ellipse" | "hyperbola" | "parabola" | "conic")
}

fn is_arc_kind(k: &str) -> bool {
    matches!(
        k,
        "semicircle" | "arc" | "sector" | "circumcirclearc" | "circumcirclesector"
    )
}

fn is_shape_kind(k: &str) -> bool {
    is_line_kind(k) || is_circle_kind(k) || is_conic_kind(k) || is_arc_kind(k)
}

fn is_poly_kind(k: &str) -> bool {
    k == "polygon" || k.starts_with("poly")
}

fn is_measure_kind(k: &str) -> bool {
    is_circle_kind(k) || is_poly_kind(k)
}

fn find_top_level(s: &str, target: char) -> Option<usize> {
    let mut depth = 0i32;
    let bytes = s.as_bytes();
    for (i, c) in s.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ch if ch == target && depth == 0 => {
                if target == '=' {
                    let prev = if i > 0 { bytes[i - 1] } else { 0 };
                    let next = bytes.get(i + 1).copied().unwrap_or(0);
                    if matches!(prev, b'<' | b'>' | b'!' | b'=') || next == b'=' {
                        continue;
                    }
                }
                return Some(i);
            }
            _ => {}
        }
    }
    None
}

fn split_top_commas(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (i, c) in s.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(s[start..].trim());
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

fn parse_call(s: &str) -> Option<(&str, Vec<&str>)> {
    let open = s.find('(')?;
    if !s.ends_with(')') {
        return None;
    }
    let name = s[..open].trim();
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || ('\u{4e00}'..='\u{9fff}').contains(&c))
    {
        return None;
    }
    let mut depth = 0i32;
    for (i, c) in s[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 && open + i != s.len() - 1 {
                    return None;
                }
            }
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    let inner = s[open + 1..s.len() - 1].trim();
    let args = if inner.is_empty() {
        vec![]
    } else {
        split_top_commas(inner)
    };
    Some((name, args))
}

fn resolve_curve(raw: &str, curve_names: &[String], world: &World) -> Option<usize> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(i) = curve_names.iter().position(|n| n == t) {
        return Some(i);
    }
    let lower = t.to_ascii_lowercase();
    if let Some(i) = curve_names
        .iter()
        .position(|n| n.to_ascii_lowercase() == lower)
    {
        return Some(i);
    }
    (0..curve_names.len()).find(|&i| world.curve_name(i).eq_ignore_ascii_case(t))
}

fn compile_expr(world: &World, text: &str) -> Result<Expr, &'static str> {
    let mut pnames = world.param_names.clone();
    Expr::compile_full(
        text,
        &world.formulas,
        &mut pnames,
        &world.node_names,
        &world.scalar_nodes,
    )
}

fn node_point_pair(
    name: &str,
    world: &World,
    node_kinds: &[String],
) -> Option<(String, String)> {
    let idx = resolve_node_name(name, &world.node_names)?;
    let kind = node_kinds.get(idx)?.as_str();
    if is_point_kind(kind) {
        let nm = &world.node_names[idx];
        Some((format!("x({nm})"), format!("y({nm})")))
    } else {
        None
    }
}

fn try_lower_point_expr(
    raw: &str,
    world: &World,
    node_kinds: &[String],
) -> Option<(String, String, bool)> {
    // Returns (x_expr, y_expr, has_node_or_point_op)
    let s = strip_outer_parens(raw);
    if s.is_empty() {
        return None;
    }
    // Tuple (e1, e2)
    if let Some(inner) = raw.trim().strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        if strip_outer_parens(raw) == inner.trim() {
            let parts = split_top_commas(inner);
            if parts.len() == 2 {
                let ex = compile_expr(world, parts[0]).ok()?;
                let ey = compile_expr(world, parts[1]).ok()?;
                if !ex.has_xy() && !ey.has_xy() {
                    return Some((parts[0].to_owned(), parts[1].to_owned(), false));
                }
            }
        }
    }
    // Single point reference
    if let Some((px, py)) = node_point_pair(s, world, node_kinds) {
        return Some((px, py, true));
    }
    // Addition / subtraction at top level (right-to-left for left associativity)
    let mut depth = 0i32;
    let bytes = s.as_bytes();
    for (i, c) in s.char_indices().rev() {
        if i == 0 {
            continue;
        }
        match c {
            ')' | ']' => depth += 1,
            '(' | '[' => depth -= 1,
            '+' | '-' if depth == 0 => {
                let prev = bytes[i - 1];
                if matches!(prev, b'+' | b'-' | b'*' | b'/' | b'^' | b'e' | b'E') {
                    continue;
                }
                let lhs = s[..i].trim();
                let rhs = s[i + 1..].trim();
                let Some((lx, ly, lp)) = try_lower_point_expr(lhs, world, node_kinds) else {
                    continue;
                };
                let Some((rx, ry, rp)) = try_lower_point_expr(rhs, world, node_kinds) else {
                    continue;
                };
                if lp || rp {
                    let op = if c == '+' { '+' } else { '-' };
                    return Some((
                        format!("({lx}){op}({rx})"),
                        format!("({ly}){op}({ry})"),
                        true,
                    ));
                }
            }
            _ => {}
        }
    }
    // Scalar * point or point * scalar or point / scalar
    depth = 0;
    for (i, c) in s.char_indices().rev() {
        if i == 0 {
            continue;
        }
        match c {
            ')' | ']' => depth += 1,
            '(' | '[' => depth -= 1,
            '*' | '/' if depth == 0 => {
                let lhs = s[..i].trim();
                let rhs = s[i + 1..].trim();
                if c == '/' {
                    if let Some((lx, ly, true)) = try_lower_point_expr(lhs, world, node_kinds) {
                        if let Ok(sc) = compile_expr(world, rhs) {
                            if !sc.has_xy() {
                                return Some((
                                    format!("({lx})/({rhs})"),
                                    format!("({ly})/({rhs})"),
                                    true,
                                ));
                            }
                        }
                    }
                } else {
                    if let Some((lx, ly, true)) = try_lower_point_expr(lhs, world, node_kinds) {
                        if let Ok(sc) = compile_expr(world, rhs) {
                            if !sc.has_xy() {
                                return Some((
                                    format!("({lx})*({rhs})"),
                                    format!("({ly})*({rhs})"),
                                    true,
                                ));
                            }
                        }
                    }
                    if let Some((rx, ry, true)) = try_lower_point_expr(rhs, world, node_kinds) {
                        if let Ok(sc) = compile_expr(world, lhs) {
                            if !sc.has_xy() {
                                return Some((
                                    format!("({lhs})*({rx})"),
                                    format!("({lhs})*({ry})"),
                                    true,
                                ));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn nodes_json(nodes: &[String], names: &[Option<&str>]) -> String {
    let ns: Vec<String> = names
        .iter()
        .map(|n| match n {
            Some(s) => jstr(s),
            None => "null".into(),
        })
        .collect();
    format!(
        "{{\"ok\":true,\"action\":\"nodes\",\"nodes\":[{}],\"names\":[{}]}}",
        nodes.join(","),
        ns.join(",")
    )
}

fn single_node(node: String, label: Option<&str>) -> String {
    nodes_json(&[node], &[label])
}

fn try_extract_line_or_circle(
    body: &str,
    world: &World,
    explicit_label: Option<&str>,
    is_colon_eq: bool,
) -> Option<String> {
    let eq = find_top_level(body, '=')?;
    let lhs = body[..eq].trim();
    let rhs = body[eq + 1..].trim();
    if lhs.is_empty() || rhs.is_empty() {
        return None;
    }
    // Leave y=... and f(x)=... as curves unless explicitly labeled with colon (e.g. `l: y = h`).
    let lhs_compact: String = lhs.split_whitespace().collect();
    let lhs_low = lhs_compact.to_ascii_lowercase();
    let is_fn_lhs = lhs_low.ends_with("(x)");
    if is_fn_lhs {
        return None;
    }
    let diff = format!("({lhs})-({rhs})");
    let mut pnames = world.param_names.clone();
    let expr = Expr::compile_full(
        &format!("{diff}=0"),
        &world.formulas,
        &mut pnames,
        &world.node_names,
        &world.scalar_nodes,
    )
    .ok()?;
    let poly: XyPoly = expr.as_xy_poly(&pnames, &world.node_names)?;

    if let Some((a, b, c)) = poly.as_linear() {
        let is_x_eq = lhs_low == "x";
        let allow_line = is_colon_eq
            || is_x_eq
            || (lhs_low != "y" && !XyPoly::is_zero_all(&a));
        if allow_line {
            return Some(single_node(
                format!("[\"exprLine\",{},{},{}]", jstr(&a), jstr(&b), jstr(&c)),
                explicit_label,
            ));
        }
    }
    if let Some((cx, cy, r, shifted)) = poly.as_circle() {
        // Keep bare `x^2+y^2=9` as implicit curve; promote labeled or shifted circles to true exprCircle.
        if is_colon_eq || explicit_label.is_some() || shifted {
            return Some(single_node(
                format!("[\"exprCircle\",{},{},{}]", jstr(&cx), jstr(&cy), jstr(&r)),
                explicit_label,
            ));
        }
    }
    None
}

fn parse_axis(raw: &str) -> Option<usize> {
    let t = raw.trim().to_ascii_lowercase();
    match t.as_str() {
        "xaxis" | "x_axis" | "x-axis" | "x轴" => Some(0),
        "yaxis" | "y_axis" | "y-axis" | "y轴" => Some(1),
        _ => None,
    }
}

fn eval_const_expr(world: &World, text: &str) -> Result<Option<f64>, &'static str> {
    let e = compile_expr(world, text)?;
    if e.has_xy() {
        return Err("HAS_XY");
    }
    if e.is_pure_const() {
        let v = e.value(0., 0., &[]);
        if v.is_finite() {
            return Ok(Some(v));
        }
    }
    Ok(None)
}

pub fn parse_command(
    input: &str,
    world: &World,
    node_kinds: &[String],
    curve_names: &[String],
) -> String {
    let raw = input.trim();
    if raw.is_empty() || raw.chars().count() > 512 {
        return err_json("请输入有效表达式或指令");
    }
    if raw.to_ascii_lowercase().contains("nan") {
        return err_json("表达式包含无效数值");
    }

    let mut explicit_label: Option<&str> = None;
    let mut is_colon_eq = false;
    let mut body = raw;

    if let Some(colon) = find_top_level(raw, ':') {
        let lhs = raw[..colon].trim();
        let rhs = raw[colon + 1..].trim();
        if is_valid_label(lhs) && !rhs.is_empty() {
            explicit_label = Some(lhs);
            is_colon_eq = true;
            body = rhs;
        }
    }
    if explicit_label.is_none() {
        if let Some(eq) = find_top_level(raw, '=') {
            let lhs = raw[..eq].trim();
            let rhs = raw[eq + 1..].trim();
            let lhs_low = lhs.split_whitespace().collect::<String>().to_ascii_lowercase();
            let is_y_or_fn = lhs_low == "y" || lhs_low.ends_with("(x)");
            let has_second_eq = find_top_level(rhs, '=').is_some();
            if !is_y_or_fn && !has_second_eq && is_valid_label(lhs) && !rhs.is_empty() {
                explicit_label = Some(lhs);
                body = rhs;
            }
        }
    }

    let pt = |arg: &str| -> Option<usize> {
        let i = resolve_node_name(arg, &world.node_names)?;
        is_point_kind(node_kinds.get(i)?.as_str()).then_some(i)
    };
    let ln = |arg: &str| -> Option<usize> {
        let i = resolve_node_name(arg, &world.node_names)?;
        is_line_kind(node_kinds.get(i)?.as_str()).then_some(i)
    };
    let ci = |arg: &str| -> Option<usize> {
        let i = resolve_node_name(arg, &world.node_names)?;
        is_circle_kind(node_kinds.get(i)?.as_str()).then_some(i)
    };
    let conic = |arg: &str| -> Option<usize> {
        let i = resolve_node_name(arg, &world.node_names)?;
        (is_circle_kind(node_kinds.get(i)?.as_str()) || is_conic_kind(node_kinds.get(i)?.as_str()))
            .then_some(i)
    };
    let sh = |arg: &str| -> Option<usize> {
        let i = resolve_node_name(arg, &world.node_names)?;
        is_shape_kind(node_kinds.get(i)?.as_str()).then_some(i)
    };
    let vec_obj = |arg: &str| -> Option<usize> {
        let i = resolve_node_name(arg, &world.node_names)?;
        (node_kinds.get(i)?.as_str() == "arrow").then_some(i)
    };
    let meas = |arg: &str| -> Option<usize> {
        let i = resolve_node_name(arg, &world.node_names)?;
        is_measure_kind(node_kinds.get(i)?.as_str()).then_some(i)
    };
    let explicit_curve = |arg: &str| -> Option<usize> {
        let idx = resolve_curve(arg, curve_names, world)?;
        (world.expr(idx)?.kind == 0).then_some(idx)
    };

    // 1. Named GeoGebra command call (e.g., Segment(A,B), Tangent(P,f), 垂线(A,l))
    if let Some((cmd_raw, args)) = parse_call(body) {
        let cmd = cmd_raw.to_ascii_lowercase();
        let is_curve_builtin = matches!(
            cmd.as_str(),
            "if" | "function" | "curve" | "polar"
                | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "arcsin" | "arccos"
                | "arctan" | "sinh" | "cosh" | "tanh" | "cot" | "sec" | "csc" | "sqrt"
                | "cbrt" | "exp" | "abs" | "ln" | "lg" | "log" | "floor" | "ceil" | "round"
                | "sign" | "sgn" | "min" | "max" | "mod" | "pow" | "nroot"
        );
        if cmd == "polar" && args.len() == 2 {
            if let (Some(p), Some(c)) = (pt(args[0]), conic(args[1])) {
                return single_node(format!("[\"polarLine\",{p},{c}]"), explicit_label);
            }
        }
        if !is_curve_builtin {
            match cmd.as_str() {
                "point" | "点" => {
                    if args.len() == 2 {
                        let (Ok(ex), Ok(ey)) =
                            (compile_expr(world, args[0]), compile_expr(world, args[1]))
                        else {
                            return err_json("点坐标表达式无效");
                        };
                        if !ex.has_xy() && !ey.has_xy() {
                            if ex.is_pure_const() && ey.is_pure_const() {
                                let vx = ex.value(0., 0., &[]);
                                let vy = ey.value(0., 0., &[]);
                                if vx.is_finite() && vy.is_finite() {
                                    return single_node(
                                        format!("[\"point\",{vx},{vy}]"),
                                        explicit_label,
                                    );
                                }
                            }
                            return single_node(
                                format!(
                                    "[\"exprPoint\",{},{}]",
                                    jstr(args[0]),
                                    jstr(args[1])
                                ),
                                explicit_label,
                            );
                        }
                        return err_json("点坐标不能直接包含变量 x 或 y");
                    } else if args.len() == 1 {
                        if let Some(s) = sh(args[0]) {
                            let k = node_kinds[s].as_str();
                            let t = if k == "segment" || k == "arrow" { 0.5 } else { 0.0 };
                            return single_node(format!("[\"glider\",{s},-1,{t}]"), explicit_label);
                        }
                        if let Some(f) = resolve_curve(args[0], curve_names, world) {
                            return single_node(format!("[\"curvePoint\",{f},0]"), explicit_label);
                        }
                        return err_json("Point 参数应为坐标 (x,y) 或已有曲线/对象");
                    }
                }
                "segment" | "线段" if args.len() == 2 => {
                    if let (Some(a), Some(b)) = (pt(args[0]), pt(args[1])) {
                        return single_node(format!("[\"segment\",{a},{b}]"), explicit_label);
                    }
                    return err_json("Segment 需要两个点对象");
                }
                "line" | "直线" if args.len() == 2 => {
                    if let (Some(a), Some(b)) = (pt(args[0]), pt(args[1])) {
                        return single_node(format!("[\"line\",{a},{b}]"), explicit_label);
                    }
                    return err_json("Line 需要两个点对象");
                }
                "ray" | "射线" if args.len() == 2 => {
                    if let (Some(a), Some(b)) = (pt(args[0]), pt(args[1])) {
                        return single_node(format!("[\"ray\",{a},{b}]"), explicit_label);
                    }
                    return err_json("Ray 需要端点和方向点");
                }
                "vector" | "向量" if args.len() == 2 => {
                    if let (Some(a), Some(b)) = (pt(args[0]), pt(args[1])) {
                        return single_node(format!("[\"arrow\",{a},{b}]"), explicit_label);
                    }
                    return err_json("Vector 需要起点和终点");
                }
                "circle" | "圆" => {
                    if args.len() == 2 {
                        if let (Some(a), Some(b)) = (pt(args[0]), pt(args[1])) {
                            return single_node(format!("[\"circle\",{a},{b}]"), explicit_label);
                        }
                        if let Some(a) = pt(args[0]) {
                            match eval_const_expr(world, args[1]) {
                                Ok(Some(r)) if r > 0. => {
                                    return single_node(
                                        format!("[\"circleRadius\",{a},{r}]"),
                                        explicit_label,
                                    );
                                }
                                Ok(None) => {
                                    let cname = &world.node_names[a];
                                    return single_node(
                                        format!(
                                            "[\"exprCircle\",{},{},{}]",
                                            jstr(&format!("x({cname})")),
                                            jstr(&format!("y({cname})")),
                                            jstr(args[1])
                                        ),
                                        explicit_label,
                                    );
                                }
                                _ => return err_json("圆半径须为正数或有效表达式"),
                            }
                        }
                        return err_json("Circle 需要 (圆心, 点或半径表达式)");
                    } else if args.len() == 3 {
                        if let (Some(a), Some(b), Some(c)) = (pt(args[0]), pt(args[1]), pt(args[2]))
                        {
                            return single_node(
                                format!("[\"circumcircle\",{a},{b},{c}]"),
                                explicit_label,
                            );
                        }
                        return err_json("三点定圆需要三个点对象");
                    }
                }
                "midpoint" | "中点" => {
                    if args.len() == 2 {
                        if let (Some(a), Some(b)) = (pt(args[0]), pt(args[1])) {
                            return single_node(format!("[\"midpoint\",{a},{b}]"), explicit_label);
                        }
                    } else if args.len() == 1 {
                        if let Some(s) = ln(args[0]) {
                            if node_kinds[s] == "segment" {
                                return single_node(
                                    format!("[\"glider\",{s},-1,0.5]"),
                                    explicit_label,
                                );
                            }
                        }
                    }
                    return err_json("Midpoint 需要两个点或一条线段");
                }
                "perpendicularline" | "perpendicular" | "垂线" if args.len() == 2 => {
                    if let (Some(p), Some(l)) = (pt(args[0]), ln(args[1])) {
                        return single_node(format!("[\"perpendicular\",{l},{p}]"), explicit_label);
                    }
                    if let (Some(l), Some(p)) = (ln(args[0]), pt(args[1])) {
                        return single_node(format!("[\"perpendicular\",{l},{p}]"), explicit_label);
                    }
                    return err_json("PerpendicularLine 需要一点和一条直线/线段");
                }
                "parallelline" | "parallel" | "平行线" if args.len() == 2 => {
                    if let (Some(p), Some(l)) = (pt(args[0]), ln(args[1])) {
                        return single_node(format!("[\"parallel\",{l},{p}]"), explicit_label);
                    }
                    if let (Some(l), Some(p)) = (ln(args[0]), pt(args[1])) {
                        return single_node(format!("[\"parallel\",{l},{p}]"), explicit_label);
                    }
                    return err_json("ParallelLine 需要一点和一条直线/线段");
                }
                "perpendicularbisector" | "中垂线" if args.len() == 2 => {
                    if let (Some(a), Some(b)) = (pt(args[0]), pt(args[1])) {
                        return single_node(
                            format!("[\"normalBisector\",{a},{b}]"),
                            explicit_label,
                        );
                    }
                    return err_json("PerpendicularBisector 需要两个点");
                }
                "anglebisector" | "角平分线" if args.len() == 3 => {
                    if let (Some(a), Some(b), Some(c)) = (pt(args[0]), pt(args[1]), pt(args[2])) {
                        return single_node(format!("[\"bisector\",{a},{b},{c}]"), explicit_label);
                    }
                    return err_json("AngleBisector 需要三个点（第二点为顶点）");
                }
                "intersect" | "交点" if args.len() == 2 => {
                    match (parse_axis(args[0]), parse_axis(args[1])) {
                        (Some(a0), Some(a1)) => {
                            if a0 != a1 {
                                return single_node("[\"point\",0,0]".into(), explicit_label);
                            }
                            return err_json("同一坐标轴没有孤立交点");
                        }
                        (Some(axis), None) | (None, Some(axis)) => {
                            let other_arg = if parse_axis(args[0]).is_some() {
                                args[1]
                            } else {
                                args[0]
                            };
                            if let Some(s) = sh(other_arg) {
                                if is_line_kind(&node_kinds[s]) {
                                    return single_node(
                                        format!("[\"axisCross\",{s},{axis},0]"),
                                        explicit_label,
                                    );
                                }
                                return nodes_json(
                                    &[
                                        format!("[\"axisCross\",{s},{axis},0]"),
                                        format!("[\"axisCross\",{s},{axis},1]"),
                                    ],
                                    &[explicit_label, None],
                                );
                            }
                            if let Some(f) = resolve_curve(other_arg, curve_names, world) {
                                if world.expr(f).is_some_and(|e| e.kind != 4) {
                                    return format!(
                                        "{{\"ok\":true,\"action\":\"intersectAxisCurve\",\"curve\":{f},\"axis\":{axis},\"label\":{}}}",
                                        explicit_label.map_or("null".into(), jstr)
                                    );
                                }
                            }
                            return err_json(
                                "Intersect 与坐标轴求交需要直线、圆、圆锥曲线或函数/曲线",
                            );
                        }
                        (None, None) => {}
                    }
                    if let (Some(a), Some(b)) = (sh(args[0]), sh(args[1])) {
                        let ka = node_kinds[a].as_str();
                        let kb = node_kinds[b].as_str();
                        let is_four = (is_conic_kind(ka) && (is_conic_kind(kb) || is_circle_kind(kb)))
                            || (is_conic_kind(kb) && is_circle_kind(ka));
                        let is_two = is_circle_kind(ka)
                            || is_circle_kind(kb)
                            || is_conic_kind(ka)
                            || is_conic_kind(kb)
                            || is_arc_kind(ka)
                            || is_arc_kind(kb);
                        if is_four {
                            return nodes_json(
                                &[
                                    format!("[\"intersection\",{a},{b},0]"),
                                    format!("[\"intersection\",{a},{b},1]"),
                                    format!("[\"intersection\",{a},{b},2]"),
                                    format!("[\"intersection\",{a},{b},3]"),
                                ],
                                &[explicit_label, None, None, None],
                            );
                        }
                        if is_two {
                            return nodes_json(
                                &[
                                    format!("[\"intersection\",{a},{b},0]"),
                                    format!("[\"intersection\",{a},{b},1]"),
                                ],
                                &[explicit_label, None],
                            );
                        }
                        return single_node(
                            format!("[\"intersection\",{a},{b},0]"),
                            explicit_label,
                        );
                    }
                    if let (Some(f), Some(g)) = (
                        explicit_curve(args[0]),
                        resolve_curve(args[1], curve_names, world),
                    ) {
                        return format!(
                            "{{\"ok\":true,\"action\":\"intersectCurves\",\"kind\":\"cross\",\"curve\":{f},\"other\":{g},\"label\":{}}}",
                            explicit_label.map_or("null".into(), jstr)
                        );
                    }
                    if let (Some(f), Some(s)) = (explicit_curve(args[0]), sh(args[1])) {
                        return format!(
                            "{{\"ok\":true,\"action\":\"intersectCurves\",\"kind\":\"meet\",\"curve\":{f},\"other\":{s},\"label\":{}}}",
                            explicit_label.map_or("null".into(), jstr)
                        );
                    }
                    if let (Some(s), Some(f)) = (sh(args[0]), explicit_curve(args[1])) {
                        return format!(
                            "{{\"ok\":true,\"action\":\"intersectCurves\",\"kind\":\"meet\",\"curve\":{f},\"other\":{s},\"label\":{}}}",
                            explicit_label.map_or("null".into(), jstr)
                        );
                    }
                    return err_json("Intersect 需要两条曲线或直线/圆");
                }
                "polygon" | "多边形" if args.len() >= 3 && args.len() <= 32 => {
                    let mut ids = Vec::with_capacity(args.len());
                    for a in &args {
                        let Some(id) = pt(a) else {
                            return err_json("Polygon 参数须全部为点对象");
                        };
                        ids.push(id.to_string());
                    }
                    let kind = if args.len() == 3 {
                        "polygon".to_owned()
                    } else {
                        format!("poly{}", args.len())
                    };
                    return single_node(
                        format!("[\"{kind}\",{}]", ids.join(",")),
                        explicit_label,
                    );
                }
                "regularpolygon" | "正多边形" if args.len() == 3 => {
                    let (Some(a), Some(b)) = (pt(args[0]), pt(args[1])) else {
                        return err_json("RegularPolygon 前两参数须为点对象");
                    };
                    let Ok(Some(nf)) = eval_const_expr(world, args[2]) else {
                        return err_json("边数须为 3 到 32 的整数");
                    };
                    let n = nf.round() as i32;
                    if (nf - n as f64).abs() > 1e-9 || !(3..=32).contains(&n) {
                        return err_json("边数须为 3 到 32 的整数");
                    }
                    let base = world.node_names.len();
                    let mut nodes = Vec::new();
                    let mut names = Vec::new();
                    let mut pts = vec![a, b];
                    for k in 2..n as usize {
                        let p1 = pts[k - 2];
                        let p2 = pts[k - 1];
                        let angle = 360.0 / n as f64 - 180.0;
                        nodes.push(format!("[\"rotate\",{p1},{p2},{angle}]"));
                        names.push(None);
                        pts.push(base + k - 2);
                    }
                    let idx_list: Vec<String> = pts.iter().map(|i| i.to_string()).collect();
                    nodes.push(format!("[\"poly{n}\",{}]", idx_list.join(",")));
                    names.push(explicit_label);
                    return nodes_json(&nodes, &names);
                }
                "circumcircle" | "外接圆" if args.len() == 3 => {
                    if let (Some(a), Some(b), Some(c)) = (pt(args[0]), pt(args[1]), pt(args[2])) {
                        return single_node(
                            format!("[\"circumcircle\",{a},{b},{c}]"),
                            explicit_label,
                        );
                    }
                    return err_json("Circumcircle 需要三个点");
                }
                "incircle" | "内切圆" if args.len() == 3 => {
                    if let (Some(a), Some(b), Some(c)) = (pt(args[0]), pt(args[1]), pt(args[2])) {
                        return single_node(format!("[\"incircle\",{a},{b},{c}]"), explicit_label);
                    }
                    return err_json("Incircle 需要三个点");
                }
                "center" | "圆心" | "中心" if args.len() == 1 => {
                    if let Some(c) = conic(args[0]) {
                        return single_node(format!("[\"centerPoint\",{c}]"), explicit_label);
                    }
                    return err_json("Center 需要一个圆或圆锥曲线对象");
                }
                "focus" | "foci" | "焦点" if args.len() == 1 => {
                    if let Some(c) = conic(args[0]) {
                        let k = node_kinds[c].as_str();
                        if k == "ellipse" || k == "hyperbola" || k == "conic" {
                            return nodes_json(
                                &[
                                    format!("[\"conicFocus\",{c},0]"),
                                    format!("[\"conicFocus\",{c},1]"),
                                ],
                                &[explicit_label, None],
                            );
                        }
                        return single_node(format!("[\"conicFocus\",{c},0]"), explicit_label);
                    }
                    return err_json("Focus 需要圆或圆锥曲线对象");
                }
                "vertex" | "vertices" | "顶点" if args.len() == 1 => {
                    if let Some(c) = conic(args[0]) {
                        let k = node_kinds[c].as_str();
                        if k == "parabola" {
                            return single_node(format!("[\"conicVertex\",{c},0]"), explicit_label);
                        }
                        if k == "hyperbola" {
                            return nodes_json(
                                &[
                                    format!("[\"conicVertex\",{c},0]"),
                                    format!("[\"conicVertex\",{c},1]"),
                                ],
                                &[explicit_label, None],
                            );
                        }
                        return nodes_json(
                            &[
                                format!("[\"conicVertex\",{c},0]"),
                                format!("[\"conicVertex\",{c},1]"),
                                format!("[\"conicVertex\",{c},2]"),
                                format!("[\"conicVertex\",{c},3]"),
                            ],
                            &[explicit_label, None, None, None],
                        );
                    }
                    return err_json("Vertex 需要圆或圆锥曲线对象");
                }
                "asymptote" | "asymptotes" | "渐近线" if args.len() == 1 => {
                    if let Some(c) = conic(args[0]) {
                        return nodes_json(
                            &[
                                format!("[\"conicAsymptote\",{c},0]"),
                                format!("[\"conicAsymptote\",{c},1]"),
                            ],
                            &[explicit_label, None],
                        );
                    }
                    return err_json("Asymptote 需要双曲线对象");
                }
                "directrix" | "准线" if args.len() == 1 => {
                    if let Some(c) = conic(args[0]) {
                        let k = node_kinds[c].as_str();
                        if k == "parabola" {
                            return single_node(
                                format!("[\"conicDirectrix\",{c},0]"),
                                explicit_label,
                            );
                        }
                        return nodes_json(
                            &[
                                format!("[\"conicDirectrix\",{c},0]"),
                                format!("[\"conicDirectrix\",{c},1]"),
                            ],
                            &[explicit_label, None],
                        );
                    }
                    return err_json("Directrix 需要圆锥曲线对象");
                }
                "eccentricity" | "离心率" if args.len() == 1 => {
                    if let Some(c) = conic(args[0]) {
                        return single_node(
                            format!("[\"conicEccentricity\",{c}]"),
                            explicit_label,
                        );
                    }
                    return err_json("Eccentricity 需要圆或圆锥曲线对象");
                }
                "locus" | "轨迹" if args.len() == 2 => {
                    if let (Some(q), Some(p)) = (pt(args[0]), pt(args[1])) {
                        let pk = node_kinds[p].as_str();
                        if pk != "glider" && pk != "curvePoint" {
                            return err_json("Locus 第二参数须为路径上的动点（glider / curvePoint）");
                        }
                        if p >= q {
                            return err_json("Locus(Q, P) 中 P 必须先于 Q 创建且 Q 依赖于 P");
                        }
                        return single_node(format!("[\"locus\",{q},{p}]"), explicit_label);
                    }
                    return err_json("Locus 需要两个点 (从动点 Q, 主动点 P)");
                }
                "compass" | "圆规" if args.len() == 3 => {
                    if let (Some(a), Some(b), Some(c)) = (pt(args[0]), pt(args[1]), pt(args[2])) {
                        return single_node(format!("[\"compass\",{a},{b},{c}]"), explicit_label);
                    }
                    return err_json("Compass 需要三个点");
                }
                "semicircle" | "半圆" if args.len() == 2 => {
                    if let (Some(a), Some(b)) = (pt(args[0]), pt(args[1])) {
                        return single_node(format!("[\"semicircle\",{a},{b}]"), explicit_label);
                    }
                    return err_json("Semicircle 需要两个点");
                }
                "arc" | "圆弧" if args.len() == 3 => {
                    if let (Some(o), Some(a), Some(b)) = (pt(args[0]), pt(args[1]), pt(args[2])) {
                        return single_node(format!("[\"arc\",{o},{a},{b}]"), explicit_label);
                    }
                    return err_json("Arc 需要圆心、起点、方向点");
                }
                "sector" | "扇形" if args.len() == 3 => {
                    if let (Some(o), Some(a), Some(b)) = (pt(args[0]), pt(args[1]), pt(args[2])) {
                        return single_node(format!("[\"sector\",{o},{a},{b}]"), explicit_label);
                    }
                    return err_json("Sector 需要圆心、起点、方向点");
                }
                "ellipse" | "椭圆" if args.len() == 3 => {
                    if let (Some(a), Some(b), Some(c)) = (pt(args[0]), pt(args[1]), pt(args[2])) {
                        return single_node(format!("[\"ellipse\",{a},{b},{c}]"), explicit_label);
                    }
                    return err_json("Ellipse 需要两焦点和一点");
                }
                "hyperbola" | "双曲线" if args.len() == 3 => {
                    if let (Some(a), Some(b), Some(c)) = (pt(args[0]), pt(args[1]), pt(args[2])) {
                        return single_node(format!("[\"hyperbola\",{a},{b},{c}]"), explicit_label);
                    }
                    return err_json("Hyperbola 需要两焦点和一点");
                }
                "parabola" | "抛物线" if args.len() == 2 => {
                    if let (Some(f), Some(l)) = (pt(args[0]), ln(args[1])) {
                        return single_node(format!("[\"parabola\",{f},{l}]"), explicit_label);
                    }
                    return err_json("Parabola 需要焦点和准线");
                }
                "conic" | "五点曲线" if args.len() == 5 => {
                    let mut ids = Vec::with_capacity(5);
                    for a in &args {
                        let Some(id) = pt(a) else {
                            return err_json("Conic 需要五个点");
                        };
                        ids.push(id.to_string());
                    }
                    return single_node(format!("[\"conic\",{}]", ids.join(",")), explicit_label);
                }
                "tangent" | "切线" if args.len() == 2 => {
                    // Circle or conic tangent
                    if let (Some(p), Some(c)) = (pt(args[0]), conic(args[1])) {
                        let base = world.node_names.len();
                        return nodes_json(
                            &[
                                format!("[\"contactPoint\",{p},{c},-1]"),
                                format!("[\"contactLine\",{base},{c}]"),
                                format!("[\"contactPoint\",{p},{c},1]"),
                                format!("[\"contactLine\",{},{c}]", base + 2),
                            ],
                            &[None, explicit_label, None, None],
                        );
                    }
                    // Curve tangent with point or x-expression (either order)
                    let curve_arg = if let Some(f) = explicit_curve(args[1]) {
                        Some((f, args[0]))
                    } else if let Some(f) = explicit_curve(args[0]) {
                        Some((f, args[1]))
                    } else {
                        None
                    };
                    if let Some((f, at_arg)) = curve_arg {
                        if let Some(p) = pt(at_arg) {
                            let pname = &world.node_names[p];
                            return single_node(
                                format!("[\"dynTangent\",{f},{}]", jstr(&format!("x({pname})"))),
                                explicit_label,
                            );
                        }
                        if let Ok(e) = compile_expr(world, at_arg) {
                            if !e.has_xy() {
                                return single_node(
                                    format!("[\"dynTangent\",{f},{}]", jstr(at_arg)),
                                    explicit_label,
                                );
                            }
                        }
                        return err_json("切点应为点对象或数值表达式");
                    }
                    return err_json("Tangent 需要 (点或横坐标表达式, 显函数或圆)");
                }
                "invert" | "inverse" | "反演" if args.len() == 2 => {
                    if let (Some(p), Some(c)) = (pt(args[0]), ci(args[1])) {
                        return single_node(format!("[\"inverse\",{p},{c}]"), explicit_label);
                    }
                    return err_json("Invert 需要一点和反演圆");
                }
                "reflect" | "对称" if args.len() == 2 => {
                    if let (Some(p), Some(l)) = (pt(args[0]), ln(args[1])) {
                        return single_node(format!("[\"reflect\",{p},{l}]"), explicit_label);
                    }
                    if let (Some(p), Some(c)) = (pt(args[0]), pt(args[1])) {
                        return single_node(format!("[\"rotate\",{p},{c},180]"), explicit_label);
                    }
                    return err_json("Reflect 需要一点和对称轴或对称中心");
                }
                "rotate" | "旋转" if args.len() == 3 => {
                    let (Some(p), Some(c)) = (pt(args[0]), pt(args[2])) else {
                        return err_json("Rotate 格式为 Rotate(点, 角度°, 中心)");
                    };
                    let cleaned = args[1].trim().trim_end_matches('°');
                    let Ok(Some(ang)) = eval_const_expr(world, cleaned) else {
                        return err_json("旋转角度须为常数（度）");
                    };
                    return single_node(format!("[\"rotate\",{p},{c},{ang}]"), explicit_label);
                }
                "translate" | "平移" if args.len() == 2 => {
                    if let (Some(p), Some(v)) = (pt(args[0]), vec_obj(args[1])) {
                        return single_node(format!("[\"translated\",{p},{v}]"), explicit_label);
                    }
                    return err_json("Translate 需要一点和一个向量");
                }
                "dilate" | "scale" | "位似" if args.len() == 3 => {
                    let (Some(p), Some(c)) = (pt(args[0]), pt(args[2])) else {
                        return err_json("Dilate 格式为 Dilate(点, 比例, 中心)");
                    };
                    let Ok(Some(k)) = eval_const_expr(world, args[1]) else {
                        return err_json("位似比例须为常数");
                    };
                    return single_node(format!("[\"scale\",{p},{c},{k}]"), explicit_label);
                }
                "distance" | "距离" if args.len() == 2 => {
                    if let (Some(a), Some(b)) = (pt(args[0]), pt(args[1])) {
                        if explicit_label.is_some() {
                            return single_node(
                                format!(
                                    "[\"exprScalar\",{}]",
                                    jstr(&format!(
                                        "Distance({},{})",
                                        world.node_names[a], world.node_names[b]
                                    ))
                                ),
                                explicit_label,
                            );
                        }
                        return single_node(format!("[\"distance\",{a},{b}]"), explicit_label);
                    }
                    return err_json("Distance 需要两个点对象");
                }
                "angle" | "角度" if args.len() == 3 => {
                    if let (Some(a), Some(b), Some(c)) = (pt(args[0]), pt(args[1]), pt(args[2])) {
                        return single_node(format!("[\"angle\",{a},{b},{c}]"), explicit_label);
                    }
                    return err_json("Angle 需要三个点对象");
                }
                "area" | "面积" if args.len() == 1 => {
                    if let Some(m) = meas(args[0]) {
                        if explicit_label.is_some() {
                            return single_node(
                                format!(
                                    "[\"exprScalar\",{}]",
                                    jstr(&format!("Area({})", world.node_names[m]))
                                ),
                                explicit_label,
                            );
                        }
                        return single_node(format!("[\"measureArea\",{m}]"), explicit_label);
                    }
                    return err_json("Area 需要圆或多边形");
                }
                "slope" | "斜率" if args.len() == 1 => {
                    if let Some(l) = ln(args[0]) {
                        if explicit_label.is_some() {
                            return single_node(
                                format!(
                                    "[\"exprScalar\",{}]",
                                    jstr(&format!("Slope({})", world.node_names[l]))
                                ),
                                explicit_label,
                            );
                        }
                        return single_node(format!("[\"slopeMark\",{l}]"), explicit_label);
                    }
                    return err_json("Slope 需要直线或线段");
                }
                "root" | "roots" | "零点" if args.len() == 1 => {
                    if let Some(f) = explicit_curve(args[0]) {
                        return format!(
                            "{{\"ok\":true,\"action\":\"roots\",\"curve\":{f},\"extreme\":false,\"label\":{}}}",
                            explicit_label.map_or("null".into(), jstr)
                        );
                    }
                    return err_json("Root 需要一个显函数");
                }
                "extremum" | "extrema" | "极值" if args.len() == 1 => {
                    if let Some(f) = explicit_curve(args[0]) {
                        return format!(
                            "{{\"ok\":true,\"action\":\"roots\",\"curve\":{f},\"extreme\":true,\"label\":{}}}",
                            explicit_label.map_or("null".into(), jstr)
                        );
                    }
                    return err_json("Extremum 需要一个显函数");
                }
                "derivative" | "导数" if args.len() == 1 => {
                    if let Some(f) = explicit_curve(args[0]) {
                        return single_node(format!("[\"deriv\",{f}]"), explicit_label);
                    }
                    return err_json("Derivative 需要一个显函数");
                }
                "integral" | "积分" if args.len() == 3 => {
                    let Some(f) = explicit_curve(args[0]) else {
                        return err_json("Integral 第一参数须为显函数");
                    };
                    let (Ok(lo), Ok(hi)) =
                        (compile_expr(world, args[1]), compile_expr(world, args[2]))
                    else {
                        return err_json("积分上下限表达式无效");
                    };
                    if lo.has_xy() || hi.has_xy() {
                        return err_json("积分上下限不能包含 x 或 y");
                    }
                    return single_node(
                        format!("[\"dynArea\",{f},{},{}]", jstr(args[1]), jstr(args[2])),
                        explicit_label,
                    );
                }
                "integralbetween" | "区域积分" if args.len() == 4 => {
                    let (Some(f), Some(g)) = (explicit_curve(args[0]), explicit_curve(args[1]))
                    else {
                        return err_json("IntegralBetween 前两参数须为显函数");
                    };
                    let (Ok(lo), Ok(hi)) =
                        (compile_expr(world, args[2]), compile_expr(world, args[3]))
                    else {
                        return err_json("积分上下限表达式无效");
                    };
                    if lo.has_xy() || hi.has_xy() {
                        return err_json("积分上下限不能包含 x 或 y");
                    }
                    return single_node(
                        format!(
                            "[\"areaBetween\",{f},{g},{},{}]",
                            jstr(args[2]),
                            jstr(args[3])
                        ),
                        explicit_label,
                    );
                }
                _ => {
                    // If an explicit label was given on an unknown command, return error.
                    // Otherwise fall through to curve compile.
                    if explicit_label.is_some() || !is_reserved_ident(&cmd) {
                        // Allow user-defined functions like f(x) or g(2) to fall through only if no node args
                    }
                }
            }
        }
    }

    // 2. Coordinate point `(e1, e2)` or point arithmetic `(A + B)/2`, `A + (1, 0)`
    if let Some((ex_s, ey_s, is_pt_expr)) = try_lower_point_expr(body, world, node_kinds) {
        if let (Ok(ex), Ok(ey)) = (compile_expr(world, &ex_s), compile_expr(world, &ey_s)) {
            if !ex.has_xy() && !ey.has_xy() {
                if !is_pt_expr && ex.is_pure_const() && ey.is_pure_const() {
                    let vx = ex.value(0., 0., &[]);
                    let vy = ey.value(0., 0., &[]);
                    if vx.is_finite() && vy.is_finite() {
                        return single_node(format!("[\"point\",{vx},{vy}]"), explicit_label);
                    }
                }
                return single_node(
                    format!("[\"exprPoint\",{},{}]", jstr(&ex_s), jstr(&ey_s)),
                    explicit_label,
                );
            }
        }
    }

    // 3. True line & circle equations (`l: y = h`, `l: 2x-3y=6`, `x=3`, `c: (x-1)^2+(y+2)^2=9`)
    if let Some(res) = try_extract_line_or_circle(body, world, explicit_label, is_colon_eq) {
        return res;
    }

    // 4. Scalar assignment (`h = 2` -> param slider; `d = a + b` or `d = Distance(A,B)` -> exprScalar)
    if let Some(lbl) = explicit_label {
        if !is_colon_eq {
            if let Ok(e) = compile_expr(world, body) {
                if !e.has_xy() {
                    if e.is_pure_const() {
                        let v = e.value(0., 0., &[]);
                        if v.is_finite() {
                            return format!(
                                "{{\"ok\":true,\"action\":\"param\",\"name\":{},\"value\":{v}}}",
                                jstr(lbl)
                            );
                        }
                    }
                    return single_node(format!("[\"exprScalar\",{}]", jstr(body)), Some(lbl));
                }
            }
        }
    }

    // 5. Fallback: explicit / parametric / polar / implicit curve
    let curve_src = if is_colon_eq { body } else { raw };
    if let Ok(e) = compile_expr(world, curve_src) {
        let name = if !e.name.is_empty() {
            e.name.clone()
        } else {
            explicit_label.unwrap_or("").to_owned()
        };
        return format!(
            "{{\"ok\":true,\"action\":\"curve\",\"expr\":{},\"name\":{}}}",
            jstr(curve_src),
            jstr(&name)
        );
    }

    err_json("请检查表达式或指令格式（示例：A=(1,2)、Line(A,B)、Tangent(P,f)、l: y=h）")
}

pub fn command_catalog_json() -> &'static str {
    r#"[
{"name":"Point","zh":"点","sig":"Point(x, y)","desc":"创建自由点或含参动点"},
{"name":"Segment","zh":"线段","sig":"Segment(A, B)","desc":"连接两点的线段"},
{"name":"Line","zh":"直线","sig":"Line(A, B)","desc":"过两点的直线"},
{"name":"Ray","zh":"射线","sig":"Ray(A, B)","desc":"以 A 为端点的射线"},
{"name":"Vector","zh":"向量","sig":"Vector(A, B)","desc":"从 A 到 B 的向量"},
{"name":"Circle","zh":"圆","sig":"Circle(A, r)","desc":"以 A 为圆心、B 或半径表达式定圆"},
{"name":"Midpoint","zh":"中点","sig":"Midpoint(A, B)","desc":"两点或线段的中点"},
{"name":"PerpendicularLine","zh":"垂线","sig":"PerpendicularLine(A, l)","desc":"过点 A 作直线 l 的垂线"},
{"name":"ParallelLine","zh":"平行线","sig":"ParallelLine(A, l)","desc":"过点 A 作直线 l 的平行线"},
{"name":"PerpendicularBisector","zh":"中垂线","sig":"PerpendicularBisector(A, B)","desc":"两点连线的垂直平分线"},
{"name":"AngleBisector","zh":"角平分线","sig":"AngleBisector(A, B, C)","desc":"∠ABC 的角平分线"},
{"name":"Intersect","zh":"交点","sig":"Intersect(f, l)","desc":"求两曲线、直线/圆/锥线或与坐标轴(xAxis/yAxis)的交点"},
{"name":"Polygon","zh":"多边形","sig":"Polygon(A, B, C)","desc":"由顶点构成的多边形"},
{"name":"RegularPolygon","zh":"正多边形","sig":"RegularPolygon(A, B, n)","desc":"以 AB 为边的正 n 边形"},
{"name":"Circumcircle","zh":"外接圆","sig":"Circumcircle(A, B, C)","desc":"三角形外接圆"},
{"name":"Incircle","zh":"内切圆","sig":"Incircle(A, B, C)","desc":"三角形内切圆"},
{"name":"Center","zh":"圆心","sig":"Center(c)","desc":"提取圆的圆心"},
{"name":"Tangent","zh":"切线","sig":"Tangent(P, f)","desc":"曲线在点 P 或 x0 处的切线，或圆切线"},
{"name":"Integral","zh":"积分","sig":"Integral(f, a, b)","desc":"计算并填充定积分区间"},
{"name":"IntegralBetween","zh":"区域积分","sig":"IntegralBetween(f, g, a, b)","desc":"两曲线之间的定积分与填色"},
{"name":"Derivative","zh":"导数","sig":"Derivative(f)","desc":"绘制数值导函数"},
{"name":"Root","zh":"零点","sig":"Root(f)","desc":"求显函数当前视图内的零点"},
{"name":"Extremum","zh":"极值","sig":"Extremum(f)","desc":"求显函数当前视图内的极值点"},
{"name":"Distance","zh":"距离","sig":"Distance(A, B)","desc":"两点间距离"},
{"name":"Angle","zh":"角度","sig":"Angle(A, B, C)","desc":"∠ABC 的角度值"},
{"name":"Area","zh":"面积","sig":"Area(poly)","desc":"多边形或圆的面积"},
{"name":"Slope","zh":"斜率","sig":"Slope(l)","desc":"直线或线段的斜率"},
{"name":"Reflect","zh":"对称","sig":"Reflect(P, l)","desc":"点关于直线或点的对称点"},
{"name":"Rotate","zh":"旋转","sig":"Rotate(P, 90°, O)","desc":"点绕中心旋转指定角度"},
{"name":"Translate","zh":"平移","sig":"Translate(P, v)","desc":"按向量平移点"},
{"name":"Dilate","zh":"位似","sig":"Dilate(P, k, O)","desc":"以 O 为中心按比例 k 位似"},
{"name":"Ellipse","zh":"椭圆","sig":"Ellipse(F1, F2, P)","desc":"两焦点和一点定椭圆"},
{"name":"Hyperbola","zh":"双曲线","sig":"Hyperbola(F1, F2, P)","desc":"两焦点和一点定双曲线"},
{"name":"Parabola","zh":"抛物线","sig":"Parabola(F, l)","desc":"焦点和准线定抛物线"},
{"name":"Focus","zh":"焦点","sig":"Focus(c)","desc":"提取圆锥曲线的焦点"},
{"name":"Vertex","zh":"顶点","sig":"Vertex(c)","desc":"提取圆锥曲线的顶点"},
{"name":"Asymptote","zh":"渐近线","sig":"Asymptote(c)","desc":"作双曲线的渐近线"},
{"name":"Directrix","zh":"准线","sig":"Directrix(c)","desc":"作圆锥曲线的准线"},
{"name":"Eccentricity","zh":"离心率","sig":"Eccentricity(c)","desc":"计算圆锥曲线离心率"},
{"name":"Locus","zh":"轨迹","sig":"Locus(Q, P)","desc":"生成从动点 Q 随动点 P 运动的持久化轨迹"},
{"name":"If","zh":"分段","sig":"If(x<0, -x, x^2)","desc":"条件分段函数"},
{"name":"Function","zh":"区间","sig":"Function(sin(x), -π, π)","desc":"限定定义域的函数"},
{"name":"Curve","zh":"参数曲线","sig":"Curve(cos(t), sin(t), t, 0, 2π)","desc":"参数方程曲线"},
{"name":"Polar","zh":"极坐标","sig":"Polar(2cos(3t), 0, 2π)","desc":"极坐标方程曲线"}
]"#
}
