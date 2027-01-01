use super::{geometry::Path, Shape, World, P};
use std::fmt::Write;

fn tex_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '_' => out.push_str("\\_"),
            '^' => out.push_str("\\^{}"),
            '&' => out.push_str("\\&"),
            '%' => out.push_str("\\%"),
            '#' => out.push_str("\\#"),
            '$' => out.push_str("\\$"),
            '°' => out.push_str("$^\\circ$"),
            'α' => out.push_str("$\\alpha$"),
            'β' => out.push_str("$\\beta$"),
            'γ' => out.push_str("$\\gamma$"),
            'δ' => out.push_str("$\\delta$"),
            'θ' => out.push_str("$\\theta$"),
            'λ' => out.push_str("$\\lambda$"),
            'μ' => out.push_str("$\\mu$"),
            'φ' => out.push_str("$\\varphi$"),
            'ω' => out.push_str("$\\omega$"),
            'π' => out.push_str("$\\pi$"),
            _ => out.push(c),
        }
    }
    out
}

fn fmt(v: f64) -> String {
    if !v.is_finite() {
        "0".into()
    } else {
        let x = if v.abs() < 1e-9 { 0. } else { v };
        format!("{x:.4}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

fn clip_line(p: P, d: P, b: &[f64], ray: bool) -> Option<(P, P)> {
    let (xmin, ymax, xmax, ymin) = (b[0], b[1], b[2], b[3]);
    let mut t0 = if ray { 0. } else { -1e6 };
    let mut t1 = 1e6_f64;
    let clip_axis = |origin: f64, dir: f64, lo: f64, hi: f64, t0: &mut f64, t1: &mut f64| -> bool {
        if dir.abs() < 1e-12 {
            origin >= lo && origin <= hi
        } else {
            let mut a = (lo - origin) / dir;
            let mut b = (hi - origin) / dir;
            if a > b {
                std::mem::swap(&mut a, &mut b);
            }
            *t0 = t0.max(a);
            *t1 = t1.min(b);
            *t0 <= *t1
        }
    };
    if !clip_axis(p.0, d.0, xmin, xmax, &mut t0, &mut t1)
        || !clip_axis(p.1, d.1, ymin, ymax, &mut t0, &mut t1)
    {
        return None;
    }
    Some((p + d * t0, p + d * t1))
}

fn emit_polyline(out: &mut String, pts: &[f64], style: &str, close: bool) {
    let mut seg: Vec<(f64, f64)> = Vec::new();
    let flush = |out: &mut String, seg: &mut Vec<(f64, f64)>| {
        if seg.len() >= 2 {
            let _ = write!(out, "  \\draw[{style}] ");
            for (k, &(x, y)) in seg.iter().enumerate() {
                if k > 0 {
                    out.push_str(" -- ");
                }
                let _ = write!(out, "({},{})", fmt(x), fmt(y));
            }
            if close {
                out.push_str(" -- cycle");
            }
            out.push_str(";\n");
        }
        seg.clear();
    };
    for pair in pts.chunks_exact(2) {
        let (x, y) = (pair[0], pair[1]);
        if x.is_finite() && y.is_finite() && x.abs() < 1e4 && y.abs() < 1e4 {
            seg.push((x, y));
        } else {
            flush(out, &mut seg);
        }
    }
    flush(out, &mut seg);
}

pub fn export_tikz(
    world: &World,
    b: &[f64],
    names: &[String],
    kinds: &[String],
    axes: bool,
    grid: bool,
) -> String {
    let bounds = if b.len() == 4 && b.iter().all(|v| v.is_finite()) && b[2] > b[0] && b[1] > b[3] {
        [b[0], b[1], b[2], b[3]]
    } else {
        [-6., 4., 6., -4.]
    };
    let (xmin, ymax, xmax, ymin) = (bounds[0], bounds[1], bounds[2], bounds[3]);
    let mut out = String::new();
    out.push_str("\\documentclass[tikz,border=4pt]{standalone}\n");
    out.push_str("\\usepackage{tikz}\n");
    out.push_str("\\usepackage{amsmath}\n");
    out.push_str("\\begin{document}\n");
    out.push_str("\\begin{tikzpicture}[>=stealth, line cap=round, line join=round]\n");
    let _ = writeln!(
        out,
        "  \\clip ({},{}) rectangle ({},{});",
        fmt(xmin),
        fmt(ymin),
        fmt(xmax),
        fmt(ymax)
    );
    if grid {
        let _ = writeln!(
            out,
            "  \\draw[help lines, color=black!12, step=1] ({},{}) grid ({},{});",
            fmt(xmin.floor()),
            fmt(ymin.floor()),
            fmt(xmax.ceil()),
            fmt(ymax.ceil())
        );
    }
    if axes {
        if ymin <= 0. && ymax >= 0. {
            let _ = writeln!(
                out,
                "  \\draw[->, black!70] ({},0) -- ({},0) node[below left] {{$x$}};",
                fmt(xmin),
                fmt(xmax)
            );
        }
        if xmin <= 0. && xmax >= 0. {
            let _ = writeln!(
                out,
                "  \\draw[->, black!70] (0,{}) -- (0,{}) node[below left] {{$y$}};",
                fmt(ymin),
                fmt(ymax)
            );
        }
    }

    // Curves (functions, parametric, polar, implicit)
    for i in 0..world.formulas.len() {
        let Some(expr) = world.expr(i) else {
            continue;
        };
        if expr.kind == 4 {
            let fill = world.fill_region(i, &bounds, 80.);
            if fill.len() >= 6 {
                emit_polyline(&mut out, &fill, "fill=blue!12, draw=none", true);
            }
            let style = if expr.ineq.as_ref().is_some_and(|iq| iq.all_strict()) {
                "thick, dashed, blue!70!black"
            } else {
                "thick, blue!70!black"
            };
            let pts = world.plot(i, &bounds, 80., false);
            emit_polyline(&mut out, &pts, style, false);
        } else {
            let pts = world.plot(i, &bounds, 80., false);
            emit_polyline(&mut out, &pts, "thick, blue!70!black", false);
        }
    }

    // Geometry objects
    for i in 0..world.values.len() {
        let kind = kinds.get(i).map(String::as_str).unwrap_or("");
        if kind == "omit" || kind == "exprScalar" || kind == "conicEccentricity" || kind == "noteText" {
            continue;
        }
        let shape = world.value(i);
        let path = world.paths.get(i).unwrap_or(&Path::Empty);
        let label = names.get(i).map(String::as_str).unwrap_or("");

        match kind {
            "locus" => {
                let pts = path.sample();
                emit_polyline(&mut out, &pts, "very thick, magenta!75!black", false);
                continue;
            }
            "angle" => {
                if let Path::Poly(pts, _) = path {
                    let mut flat: Vec<f64> = Vec::with_capacity((pts.len() + 1) * 2);
                    if let Shape::Pt(v) = shape {
                        flat.extend([v.0, v.1]);
                    }
                    flat.extend(pts.iter().flat_map(|p| [p.0, p.1]));
                    emit_polyline(&mut out, &flat, "thick, fill=teal!15, draw=teal!80!black", true);
                } else {
                    let pts = path.sample();
                    emit_polyline(&mut out, &pts, "thick, teal!80!black", false);
                }
                continue;
            }
            "poly" | "polygon" | "chain" => {
                if let Path::Poly(pts, closed) = path {
                    let flat: Vec<f64> = pts.iter().flat_map(|p| [p.0, p.1]).collect();
                    let style = if *closed {
                        "thick, fill=orange!10, draw=orange!75!black"
                    } else {
                        "thick, orange!75!black"
                    };
                    emit_polyline(&mut out, &flat, style, *closed);
                }
                continue;
            }
            _ => {}
        }
        if kind.starts_with("poly") {
            if let Path::Poly(pts, closed) = path {
                let flat: Vec<f64> = pts.iter().flat_map(|p| [p.0, p.1]).collect();
                emit_polyline(
                    &mut out,
                    &flat,
                    "thick, fill=orange!10, draw=orange!75!black",
                    *closed,
                );
                continue;
            }
        }
        if matches!(path, Path::Arc(..) | Path::Focus(..) | Path::Five(..)) {
            let pts = path.sample();
            emit_polyline(&mut out, &pts, "thick, black!85", false);
            continue;
        }
        match shape {
            Shape::Line(p, d, seg) => {
                if kind == "arrow" {
                    let _ = writeln!(
                        out,
                        "  \\draw[->, thick, black!85] ({},{}) -- ({},{});",
                        fmt(p.0),
                        fmt(p.1),
                        fmt(p.0 + d.0),
                        fmt(p.1 + d.1)
                    );
                } else if seg {
                    let _ = writeln!(
                        out,
                        "  \\draw[thick, black!85] ({},{}) -- ({},{});",
                        fmt(p.0),
                        fmt(p.1),
                        fmt(p.0 + d.0),
                        fmt(p.1 + d.1)
                    );
                } else if let Some((a, b)) = clip_line(p, d, &bounds, kind == "ray") {
                    let style = if kind == "conicAsymptote" || kind == "conicDirectrix" {
                        "dashed, black!65"
                    } else {
                        "thick, black!85"
                    };
                    let _ = writeln!(
                        out,
                        "  \\draw[{style}] ({},{}) -- ({},{});",
                        fmt(a.0),
                        fmt(a.1),
                        fmt(b.0),
                        fmt(b.1)
                    );
                }
            }
            Shape::Circle(c, r) => {
                let _ = writeln!(
                    out,
                    "  \\draw[thick, black!85] ({},{}) circle ({});",
                    fmt(c.0),
                    fmt(c.1),
                    fmt(r)
                );
            }
            Shape::Pt(p) if p.valid() => {
                if kind == "distance" || kind == "measureArea" || kind == "slopeMark" {
                    continue;
                }
                let _ = write!(
                    out,
                    "  \\fill[black!85] ({},{}) circle (1.6pt);",
                    fmt(p.0),
                    fmt(p.1)
                );
                if !label.is_empty() {
                    let _ = write!(
                        out,
                        " \\node[above right] at ({},{}) {{${}$}};",
                        fmt(p.0),
                        fmt(p.1),
                        tex_escape(label)
                    );
                }
                out.push('\n');
            }
            _ => {}
        }
    }

    out.push_str("\\end{tikzpicture}\n");
    out.push_str("\\end{document}\n");
    out
}
