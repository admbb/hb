use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectRole {
    Point,
    Line,
    Vector,
    Circle,
    Conic,
    Polygon,
    Angle,
    Curve,
    Measure,
    Text,
    Pen,
    Other,
}

pub fn role_for_node(kind: &str) -> ObjectRole {
    match kind {
        "point" | "exprPoint" | "glider" | "curvePoint" | "midpoint" | "intersection"
        | "translated" | "inverse" | "centerPoint" | "contactPoint" | "cross" | "meet"
        | "root" | "extreme" | "shift" | "rotate" | "scale" | "reflect" | "conicFocus"
        | "conicVertex" | "axisCross" | "curveAxis" => ObjectRole::Point,
        "arrow" => ObjectRole::Vector,
        "segment" | "line" | "exprLine" | "ray" | "parallel" | "perpendicular"
        | "normalBisector" | "bisector" | "contactLine" | "polarLine" | "tangent"
        | "dynTangent" | "conicAsymptote" | "conicDirectrix" => ObjectRole::Line,
        k if k.starts_with("fit") => ObjectRole::Line,
        "circle" | "exprCircle" | "circleRadius" | "circumcircle" | "incircle" | "compass"
        | "semicircle" | "arc" | "sector" | "circumcirclearc" | "circumcirclesector" => {
            ObjectRole::Circle
        }
        "ellipse" | "hyperbola" | "parabola" | "conic" => ObjectRole::Conic,
        "polygon" => ObjectRole::Polygon,
        k if k.starts_with("poly") || k.starts_with("chain") => ObjectRole::Polygon,
        "angle" => ObjectRole::Angle,
        "distance" | "measureArea" | "slopeMark" | "area" | "dynArea" | "areaBetween"
        | "exprScalar" | "conicEccentricity" => ObjectRole::Measure,
        "noteText" => ObjectRole::Text,
        "pen" => ObjectRole::Pen,
        "deriv" | "locus" => ObjectRole::Curve,
        _ => ObjectRole::Other,
    }
}

pub fn parse_role(s: &str) -> ObjectRole {
    match s {
        "point" => ObjectRole::Point,
        "line" => ObjectRole::Line,
        "vector" => ObjectRole::Vector,
        "circle" => ObjectRole::Circle,
        "conic" => ObjectRole::Conic,
        "polygon" => ObjectRole::Polygon,
        "angle" => ObjectRole::Angle,
        "curve" => ObjectRole::Curve,
        "measure" => ObjectRole::Measure,
        "text" => ObjectRole::Text,
        "pen" => ObjectRole::Pen,
        other => role_for_node(other),
    }
}

pub fn is_greek_char(c: char) -> bool {
    matches!(c, 'α'..='ω' | 'Α'..='Ω')
}

pub fn normalize_greek(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for c in src.chars() {
        match c {
            'π' => out.push_str("pi"),
            'α' => out.push_str("alpha"),
            'β' => out.push_str("beta"),
            'γ' => out.push_str("gamma"),
            'δ' => out.push_str("delta"),
            'θ' => out.push_str("theta"),
            'λ' => out.push_str("lambda"),
            'μ' => out.push_str("mu"),
            'φ' => out.push_str("phi"),
            'ω' => out.push_str("omega"),
            _ => out.push(c),
        }
    }
    out
}

pub fn is_reserved_ident(lower: &str) -> bool {
    matches!(
        lower,
        "pi" | "nan"
            | "inf"
            | "infinity"
            | "sin"
            | "cos"
            | "tan"
            | "asin"
            | "acos"
            | "atan"
            | "arcsin"
            | "arccos"
            | "arctan"
            | "sinh"
            | "cosh"
            | "tanh"
            | "cot"
            | "sec"
            | "csc"
            | "sqrt"
            | "cbrt"
            | "exp"
            | "abs"
            | "ln"
            | "lg"
            | "log"
            | "floor"
            | "ceil"
            | "round"
            | "sign"
            | "sgn"
            | "min"
            | "max"
            | "mod"
            | "pow"
            | "nroot"
            | "if"
            | "function"
            | "curve"
            | "polar"
    )
}

pub fn is_valid_label(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() || t != s || t.chars().count() > 24 {
        return false;
    }
    let mut chars = t.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || is_greek_char(first)) {
        return false;
    }
    if !chars.all(|c| {
        c.is_ascii_alphanumeric()
            || is_greek_char(c)
            || ('₀'..='₉').contains(&c)
            || c == '_'
            || c == '\''
    }) {
        return false;
    }
    // Lowercase x/y/t/e are reserved variables/constants, while uppercase E/X/Y/T are valid point names.
    !matches!(t, "x" | "y" | "t" | "e") && !is_reserved_ident(&t.to_ascii_lowercase())
}

pub fn next_label(role: ObjectRole, used: &HashSet<String>) -> String {
    let pick = |candidates: &[&str], prefix: &str, start: usize| -> String {
        for &c in candidates {
            if !used.contains(c) {
                return c.to_owned();
            }
        }
        let mut n = start;
        loop {
            let cand = format!("{prefix}{n}");
            if !used.contains(&cand) {
                return cand;
            }
            n += 1;
        }
    };
    match role {
        ObjectRole::Point => {
            for round in 0usize.. {
                for b in b'A'..=b'Z' {
                    let c = b as char;
                    let cand = if round == 0 {
                        c.to_string()
                    } else {
                        format!("{c}{round}")
                    };
                    if !used.contains(&cand) {
                        return cand;
                    }
                }
            }
            unreachable!()
        }
        ObjectRole::Line => pick(
            &[
                "f", "g", "h", "i", "j", "k", "l", "m", "n", "p", "q", "r", "s", "t",
            ],
            "l_",
            1,
        ),
        ObjectRole::Vector => pick(&["u", "v", "w"], "v_", 1),
        ObjectRole::Circle => pick(&["c", "d"], "c_", 1),
        ObjectRole::Conic => pick(&[], "eq", 1),
        ObjectRole::Polygon => pick(&[], "poly", 1),
        ObjectRole::Angle => pick(&["α", "β", "γ", "δ", "ε"], "α_", 1),
        ObjectRole::Curve => pick(&["f", "g", "h", "p", "q", "u", "v"], "f_", 1),
        ObjectRole::Measure => pick(&[], "m", 1),
        ObjectRole::Text => pick(&[], "text", 1),
        ObjectRole::Pen => pick(&[], "pen", 1),
        ObjectRole::Other => pick(&[], "obj", 1),
    }
}

pub fn rewrite_expr_identifier(src: &str, old_name: &str, new_name: &str) -> String {
    if old_name.is_empty() || new_name.is_empty() {
        return src.to_owned();
    }
    let old_lower = old_name.to_ascii_lowercase();
    let is_ident_start = |c: char| c.is_ascii_alphabetic() || is_greek_char(c);
    let is_ident_cont = |c: char| {
        c.is_ascii_alphanumeric() || is_greek_char(c) || ('₀'..='₉').contains(&c) || c == '_'
    };
    let mut out = String::with_capacity(src.len());
    let mut chars = src.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        if is_ident_start(c) {
            let mut ident = String::new();
            ident.push(c);
            while let Some(&(_, nc)) = chars.peek() {
                if is_ident_cont(nc) {
                    ident.push(nc);
                    chars.next();
                } else {
                    break;
                }
            }
            if ident.to_ascii_lowercase() == old_lower {
                out.push_str(new_name);
            } else {
                out.push_str(&ident);
            }
        } else {
            out.push(c);
        }
    }
    out
}
