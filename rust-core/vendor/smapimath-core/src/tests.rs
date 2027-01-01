use super::*;
fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-8 * (1. + b.abs()), "{a} != {b}")
}
#[test]
fn grammar() {
    for (s, y) in [
        ("-2^2", -4.),
        ("2^3^2", 512.),
        ("2x", 6.),
        ("sin(π/2)", 1.),
        ("f(x)=cos(0)+sqrt(4)+abs(-2)+ln(e)", 6.),
        ("y=a x²+b x+c", 10.),
        ("x^-2", 1. / 9.),
    ] {
        near(Expr::parse(s).unwrap().eval(3., [2., -3., 1.]), y)
    }
    for s in ["1+", "2**3", "alert(1)", "2..1", "sin(", "1e900"] {
        assert!(Expr::parse(s).is_err())
    }
    assert!(Expr::parse(&"-".repeat(90)).is_err());
    assert!(Expr::parse("1/0").unwrap().eval(1., [0.; 3]).is_nan())
}
#[test]
fn domains() {
    for s in ["1/(x-1)", "tan(x)", "sqrt(x)"] {
        let v = Expr::parse(s).unwrap().sample([0.; 3], -6., 6., 90., 90.);
        assert!(v.len() < 16385 && v.len() > 100);
        assert!(v[v.len() - 2] > 5.9, "{s} truncated");
        for w in v.windows(4).step_by(2) {
            if s == "sqrt(x)" {
                assert!(w[0] >= 0.)
            } else if s == "tan(x)" {
                assert!(!(w[0].cos() * w[2].cos() < 0.))
            } else {
                assert!(!((w[0] - 1.) * (w[2] - 1.) < 0.))
            }
        }
    }
}
#[test]
fn replay() {
    let mut world = World::default();
    let mut v = vec![
        1., 1., 0., 1., 0., 0., 0., 1., 5., 0., 0., 4., 0., 1., 0., 1., 6., 0., 0., 1., 11., 0.,
        0., 4., 3., 4., 0., 8., 2., 5., 0., 8., 2., 5., 1., 9., 2., -1., 0.25,
    ];
    world.batch(&v);
    println!("A12 {:?}", world.values);
    for (i, y) in [(6, -4.), (7, 4.), (8, 5.)] {
        let row = world.values[i].row();
        near(row[1], if i == 8 { 0. } else { 3. });
        near(row[2], y);
        near(row[1].hypot(row[2]), 5.)
    }
    for d in [10., 12., 6.] {
        v[16] = d;
        v[20] = d + 5.;
        world.batch(&v);
        assert_eq!(world.changed, [3, 4, 5, 6, 7]);
        assert_eq!(world.values[6].row()[0] == 0., d <= 10.);
        assert_eq!(world.values[7].row()[0] == 0., d < 10.);
    }
    assert!(world.batch(&[0., 1., 1., 5., 0., 0., 0.]).is_empty());
    near(world.values[6].row()[1], 3.)
}
#[test]
fn degeneracy() {
    let a = P(0., 0.);
    let b = P(1., 0.);
    let l = line(a, b, false);
    assert_eq!(intersect(l, l, false).row()[0], 2.);
    assert_eq!(
        intersect(l, line(P(0., 1.), P(1., 1.), false), false).row()[0],
        1.
    );
    assert_eq!(circle(a, 0.).row()[0], 3.);
    assert_eq!(line(a, a, true).row()[0], 3.);
    let r = intersect(l, line(P(2., -1.), P(2., 1.), false), false).row();
    near(r[1], 2.);
    near(r[2], 0.);
}
#[test]
fn changed_params() {
    let mut w = World::default();
    w.compile(0, "a*x²+b*x+c");
    let mut data = [2., -3., 1., 10., 0., 2., 0., 1., 0., 0., 0.];
    w.batch(&data);
    near(w.values[0].row()[2], 3.);
    data[0] = 3.;
    w.batch(&data);
    near(w.values[0].row()[2], 7.);
    assert_eq!(w.changed, [0])
}
#[test]
fn advanced_grammar() {
    let mut w = World::default();
    for (i, s) in [
        "f(x)=If(x<0,-x,a*x²)",
        "g(x)=Function(f(x)-2,-4,2)",
        "h(x)=g(f(x))",
        "d+k+m+n+r",
        "If(-1<=x<=1,cos(x),0)",
        "max(2,3)+log(2,8)+nroot(-8,3)",
        "f'(x)",
        "sin(90°)+|x|",
    ]
    .iter()
    .enumerate()
    {
        assert!(w.compile(i, s) >= 0, "{s}")
    }
    w.extras(&[1., 2., 3., 4., 5.]);
    w.batch(&[2., 0., 0.]);
    near(w.eval(0, -3.), 3.);
    near(w.eval(1, 2.), 6.);
    assert!(w.eval(1, 2.1).is_nan());
    near(w.eval(2, 1.), 6.);
    near(w.eval(3, 0.), 15.);
    near(w.eval(4, 0.), 1.);
    near(w.eval(4, -2.), 0.);
    near(w.eval(5, 0.), 4.);
    near(w.eval(6, 2.), 8.);
    near(w.eval(7, -2.), 3.);
    for bad in [
        "Curve(t,t,t,0,0)",
        "Polar(x,0,a)",
        "f(x)=f(x)",
        "if(1)",
        "f.window(0)",
        "NaN",
        "x+",
        "alert(1)",
    ] {
        assert!(Expr::parse(bad).is_err(), "{bad}")
    }
}
#[test]
fn parametric_polar_implicit() {
    let mut w = World::default();
    for (i, s) in [
        "Curve(2cos(t),sin(t),t,0,2π)",
        "Polar(2cos(3t),0,2π)",
        "x²+y²=9",
    ]
    .iter()
    .enumerate()
    {
        assert!(w.compile(i, s) >= 0, "{s}")
    }
    let v = w.curve_at(0, TAU / 4.);
    near(v[0], 0.);
    near(v[1], 1.);
    let q = w.curve_at(1, TAU / 6.);
    near(q[0], -1.);
    near(q[1], -3f64.sqrt());
    let c = w.plot(2, &[-6., 4., 6., -4.], 90., false);
    assert!(c.len() > 600);
    for p in c.chunks_exact(2).filter(|v| v[0].is_finite()) {
        assert!((p[0].hypot(p[1]) - 3.).abs() < 0.0001)
    }
}
#[test]
fn analysis_limits() {
    let mut w = World::default();
    for (i, s) in ["x²-4", "1/(x-1)", "abs(x)", "x³", "sin(x)", "x"]
        .iter()
        .enumerate()
    {
        w.compile(i, s);
    }
    let r = w.roots(0, -5., 5., false);
    assert_eq!(r.len(), 2);
    near(r[0], -2.);
    near(r[1], 2.);
    near(w.roots(0, -5., 5., true)[0], 0.);
    assert!(w.roots(1, -3., 3., false).is_empty());
    assert!(w.roots(3, -2., 2., true).is_empty());
    assert!(w.derivative(2, 0.).is_nan());
    near(w.derivative(3, 2.), 12.);
    near(w.integrate(0, 0., 3.), -3.);
    near(w.integrate(4, 0., TAU / 2.), 2.);
    assert!(w.integrate(1, 0., 2.).is_nan());
    let z = w.solve("cross", 0, 5, 2.5, -1.);
    near(z[0], (1. + 17f64.sqrt()) / 2.);
    near(z[0], z[1])
}
#[test]
fn circle_construction_and_transforms() {
    let mut w = World::default();
    let mut data = vec![
        1., 1., 0., 1., 0., 0., 0., 1., 4., 0., 0., 1., 0., 3., 0., 4., 0., 2., 0., 3., 0., 1., 0.,
    ];
    for (j, (k, refs, n)) in [
        ("circumcircle", vec![0., 1., 2.], 3),
        ("incircle", vec![0., 1., 2.], 3),
        ("inverse", vec![1., 3.], 2),
        ("rotate", vec![1., 0., 90.], 2),
        ("reflect", vec![2., 4.], 2),
        ("scale", vec![2., 0., 2.], 2),
        ("contactPoint", vec![1., 3., 1.], 2),
        ("poly", vec![0., 1., 2.], 3),
        ("angle", vec![1., 0., 2.], 3),
        ("arc", vec![0., 1., 2.], 3),
    ]
    .iter()
    .enumerate()
    {
        assert!(w.define(j + 5, k, refs, *n));
        data.extend([12., 0., 0., 0.])
    }
    w.batch(&data);
    for (i, x, y) in [
        (5, 2., 1.5),
        (6, 1., 1.),
        (7, 2.25, 0.),
        (8, 0., 4.),
        (9, 0., -3.),
        (10, 0., 6.),
    ] {
        let r = w.value(i).row();
        near(r[1], x);
        near(r[2], y)
    }
    near(w.value(5).row()[3], 2.5);
    near(w.value(6).row()[3], 1.);
    let Pt(q) = w.value(11) else { panic!() };
    near(q.len(), 3.);
    near(q.dot(P(4., 0.) - q), 0.);
    near(w.metric(12), 6.);
    near(w.metric(13), 90.);
    near(w.location(12, 1., 0.5)[1], 1.5);
    near(w.location(14, -1., 0.)[0], 4.);
    near(w.location(14, -1., 1.)[1], 4.);
    near(w.projection(14, -1., 0., 5.)[0], 1.);
}
#[test]
fn conic_invariants() {
    let mut w = World::default();
    let mut data = vec![
        1., 1., 0., 1., -2., 0., 0., 1., 2., 0., 0., 1., 1., 2., 0., 3., 0., 1., 0.,
    ];
    for (i, (k, v)) in [
        ("ellipse", vec![0., 1., 2.]),
        ("hyperbola", vec![0., 1., 2.]),
        ("parabola", vec![2., 3.]),
    ]
    .iter()
    .enumerate()
    {
        w.define(i + 4, k, v, v.len());
        data.extend([12., 0., 0., 0.])
    }
    w.batch(&data);
    for i in 4..=6 {
        for t in [0., 0.25, 0.5, 1., 2., 3., 4., 5.] {
            let v = w.location(i, -1., t);
            let p = P(v[0], v[1]);
            let d = (p - P(-2., 0.)).len();
            let e = (p - P(2., 0.)).len();
            if i == 4 {
                near(d + e, 13f64.sqrt() + 5f64.sqrt())
            }
            if i == 5 {
                near((d - e).abs(), 13f64.sqrt() - 5f64.sqrt());
                if t == 0.25 {
                    println!("hyperbola t=0.25 {p:?}")
                }
            }
            if i == 6 {
                near((p - P(1., 2.)).len(), p.1.abs())
            }
        }
    }
}
#[test]
fn dirty_analysis_and_trace() {
    let mut w = World::default();
    w.compile(0, "a*x");
    w.compile(1, "b*x");
    w.define(1, "tangent", &[0., 2.], 0);
    w.define(2, "tangent", &[1., 2.], 0);
    let mut data = [1., 1., 0., 1., 0., 0., 0., 12., 0., 0., 0., 12., 0., 0., 0.];
    w.batch(&data);
    assert!(w.trace(0, 90.).is_empty());
    data[0] = 2.;
    data[4] = 1.;
    w.batch(&data);
    assert_eq!(w.changed, [0, 1]);
    near(w.metric(1), 2.);
    assert_eq!(w.trace(0, 90.), vec![0., 0., 1., 0.]);
    assert!(w.trace(0, 90.).is_empty());
    near(w.phase(0., 1., 0., 1., false), 0.25);
}
#[test]
fn m6_capacity_and_dynamic_params() {
    let mut w = World::default();
    assert!(w.set_param("h", 2.0) >= 0);
    assert!(w.set_param("alpha", 3.0) >= 0);
    assert!(w.set_param("omega", 1.5) >= 0);
    assert!(w.set_param("k_1", 4.0) >= 0);
    for i in 1..=16 {
        assert!(w.set_param(&format!("p{i}"), i as f64) >= 0);
    }
    for i in 0..29 {
        let s = if i == 0 {
            "f(x)=h*x+alpha+k_1+p15".to_owned()
        } else if i == 1 {
            "g(x)=f(x)+omega+p1".to_owned()
        } else {
            format!("y=x+{i}+p{}", (i % 16) + 1)
        };
        assert!(w.compile(i, &s) >= 0, "curve {i}: {s}");
    }
    assert!(w.compile(29, "y=sin(α*x)") >= 0);
    assert_eq!(w.curve_name(0), "f");
    assert_eq!(w.curve_name(1), "g");
    assert_eq!(w.curve_deps(1), vec![0]);
    let p0 = w.curve_params_csv(0);
    for req in ["h", "alpha", "k_1", "p15"] {
        assert!(p0.split(',').any(|p| p == req), "missing {req} in {p0}");
    }
    // f(2) = 2*2 + 3 + 4 + 15 = 26, g(2) = 26 + 1.5 + 1 = 28.5
    near(w.eval(0, 2.), 26.);
    near(w.eval(1, 2.), 28.5);
    near(w.eval(29, TAU / 12.), 1.);

    // 500-node topological batch + incremental dirty propagation for p15
    let mut data = vec![1., 1., 0.];
    for _ in 0..250 {
        data.extend([1., 1., 2., 0.]);
    }
    for i in 0..248 {
        data.extend([5., i as f64, (i + 1) as f64, 0.]);
    }
    // Node 498: curvePoint on curve 0 at x=2
    data.extend([10., 0., 2., 0.]);
    // Node 499: curvePoint on curve 2 at x=2 (depends on p3, NOT p15)
    data.extend([10., 2., 2., 0.]);
    let out = w.batch(&data);
    assert!(!out.is_empty());
    near(w.value(498).row()[2], 26.);

    // Changing p15 should dirty node 498, NOT node 499 or geometry nodes
    w.set_param("p15", 20.0);
    w.batch(&data);
    assert_eq!(w.changed, vec![498]);
    near(w.value(498).row()[2], 31.);

    // Failed compile must not pollute param_names
    let before = w.param_names_csv();
    assert!(w.compile(30, "zzz_bad + (") < 0);
    assert_eq!(w.param_names_csv(), before);
}
#[test]
fn m6_stable_naming_and_rewrite() {
    use std::collections::HashSet;
    assert!(naming::is_valid_label("P"));
    assert!(naming::is_valid_label("E"));
    assert!(naming::is_valid_label("A1"));
    assert!(naming::is_valid_label("k_1"));
    assert!(naming::is_valid_label("α"));
    assert!(!naming::is_valid_label(""));
    assert!(!naming::is_valid_label("1A"));
    assert!(!naming::is_valid_label("sin"));
    assert!(!naming::is_valid_label("pi"));
    assert!(!naming::is_valid_label("x"));
    assert!(!naming::is_valid_label("e"));
    assert!(!naming::is_valid_label("a b"));

    let mut used = HashSet::new();
    let a = naming::next_label(naming::ObjectRole::Point, &used);
    used.insert(a.clone());
    let b = naming::next_label(naming::ObjectRole::Point, &used);
    used.insert(b.clone());
    assert_eq!((a.as_str(), b.as_str()), ("A", "B"));
    used.remove("A");
    let c = naming::next_label(naming::ObjectRole::Point, &used);
    assert_eq!(c, "A");
    let poly = naming::next_label(naming::ObjectRole::Polygon, &used);
    assert_eq!(poly, "poly1");
    let ang = naming::next_label(naming::ObjectRole::Angle, &used);
    assert_eq!(ang, "α");

    assert_eq!(
        naming::rewrite_expr_identifier("g(x)=f(x)+f'(x)+tan(x)+abs(a)+max(a,1)", "f", "q"),
        "g(x)=q(x)+q'(x)+tan(x)+abs(a)+max(a,1)"
    );
    assert_eq!(
        naming::rewrite_expr_identifier("tan(a)+abs(a)+max(a,2)+a*x", "a", "m"),
        "tan(m)+abs(m)+max(m,2)+m*x"
    );
}
#[test]
fn m6_dag_reorder_and_cascade_delete() {
    // Valid reorder: node 0 depends on node 1, node 2 independent
    let map = scene::topological_reorder(&[vec![1], vec![], vec![]]).unwrap();
    assert_eq!(map, vec![1, 0, 2]);
    // Cycle rejected
    assert_eq!(
        scene::topological_reorder(&[vec![1], vec![0]]),
        Err("CYCLE")
    );
    // Multi-level cascade delete
    let parents = vec![vec![], vec![], vec![0, 1], vec![2], vec![]];
    let curve_refs = vec![vec![], vec![], vec![], vec![], vec![0]];
    let curve_deps = vec![vec![], vec![0]];
    assert_eq!(
        scene::cascade_delete(&parents, &curve_refs, &curve_deps, Some(0), None).unwrap(),
        vec![1, 4]
    );
    assert_eq!(
        scene::cascade_delete(&parents, &curve_refs, &curve_deps, None, Some(0)),
        Err("CURVE_IN_USE")
    );
    assert_eq!(
        scene::cascade_delete(&parents, &curve_refs, &[vec![], vec![]], None, Some(0)).unwrap(),
        vec![0, 1, 2, 3]
    );
}
#[test]
fn m7_geo_accessors_and_dynamic_nodes() {
    let mut w = World::default();
    w.set_node_meta(
        "A,B,l,c,T,d,P,l2,c2,tg,ar,ab",
        "point,point,line,circle,poly,exprScalar,exprPoint,exprLine,exprCircle,dynTangent,dynArea,areaBetween",
    );
    assert!(w.set_param("h", 2.0) >= 0);
    assert!(w.compile(0, "f(x)=x^2/2") >= 0);
    assert!(w.compile(1, "g(x)=2") >= 0);
    assert!(w.compile(2, "Slope(l)*x+y(A)") >= 0);

    // 0: A(0,0), 1: B(4,2), 2: l(A,B), 3: c(A,B), 4: T(A,B,pt?) -> use midpoint/point
    assert!(w.define_expr(5, "exprScalar", "Distance(A,B)", &[], 0));
    assert!(w.define_expr(6, "exprPoint", "a\n(a^2)/2", &[], 0));
    assert!(w.define_expr(7, "exprLine", "0\n1\nh", &[], 0));
    assert!(w.define_expr(8, "exprCircle", "x(A)\ny(A)\nd", &[], 0));
    assert!(w.define_expr(9, "dynTangent", "x(P)", &[0.], 0));
    assert!(w.define_expr(10, "dynArea", "0\nx(P)", &[0.], 0));
    assert!(w.define_expr(11, "areaBetween", "0\nx(P)", &[1., 0.], 0));
    // Placeholder node 4 as polygon(A,B,?) -> use segment(0,1)
    let data = vec![
        1., 1., 0., // a=1, b=1, c=0
        1., 0., 0., 0., // 0: A
        1., 4., 2., 0., // 1: B
        3., 0., 1., 0., // 2: line AB (slope 0.5)
        4., 0., 1., 0., // 3: circle center A through B (r=sqrt(20))
        2., 0., 1., 0., // 4: segment AB
        12., 0., 0., 0., // 5: d = Distance(A,B)
        12., 0., 0., 0., // 6: P = (a, a^2/2)
        12., 0., 0., 0., // 7: l2: y = h
        12., 0., 0., 0., // 8: c2: center A, radius d
        12., 0., 0., 0., // 9: tg: Tangent(P, f)
        12., 0., 0., 0., // 10: ar: Integral(f, 0, x(P))
        12., 0., 0., 0., // 11: ab: IntegralBetween(g, f, 0, x(P))
    ];
    w.batch(&data);
    near(w.metric(5), 20f64.sqrt());
    near(w.value(6).row()[1], 1.);
    near(w.value(6).row()[2], 0.5);
    near(w.value(7).row()[2], 2.); // y = h = 2
    near(w.value(8).row()[3], 20f64.sqrt());
    near(w.metric(9), 1.); // f'(1) = 1
    near(w.metric(10), 1. / 6.); // integral_0^1 x^2/2 dx = 1/6
    near(w.metric(11), 2. - 1. / 6.); // integral_0^1 (2 - x^2/2) dx
    near(w.eval(2, 2.), 1.); // Slope(l)*2 + y(A) = 0.5*2 + 0 = 1

    // Change a -> 2: P, tg, ar, ab update incrementally!
    let mut data2 = data.clone();
    data2[0] = 2.;
    w.batch(&data2);
    assert!(w.changed.contains(&6));
    assert!(w.changed.contains(&9));
    assert!(w.changed.contains(&10));
    assert!(w.changed.contains(&11));
    assert!(!w.changed.contains(&0));
    assert!(!w.changed.contains(&5));
    near(w.value(6).row()[1], 2.);
    near(w.value(6).row()[2], 2.);
    near(w.metric(9), 2.);
    near(w.metric(10), 4. / 3.);
    near(w.metric(11), 4. - 4. / 3.);

    // Change h -> 3.5: l2 updates!
    w.set_param("h", 3.5);
    w.batch(&data2);
    assert_eq!(w.changed, vec![7]);
    near(w.value(7).row()[2], 3.5);
}
#[test]
fn m7_command_parser() {
    let mut w = World::default();
    w.set_node_meta("A,B,l,c,P", "point,point,line,circle,exprPoint");
    assert!(w.compile(0, "f(x)=x^2/2") >= 0);
    let kinds: Vec<String> = ["point", "point", "line", "circle", "exprPoint"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let curves = vec!["f".to_owned()];
    let p = |s: &str| command::parse_command(s, &w, &kinds, &curves);

    assert!(p("O = (0, 0)").contains("\"point\",0,0"));
    assert!(p("Q = (a, f(a))").contains("\"exprPoint\",\"a\",\"f(a)\""));
    assert!(p("M = (A + B) / 2").contains("\"exprPoint\""));
    assert!(p("h = 2").contains("\"action\":\"param\",\"name\":\"h\",\"value\":2"));
    assert!(p("d = Distance(A, B)").contains("\"exprScalar\",\"Distance(A,B)\""));
    assert!(p("l1: y = h").contains("\"exprLine\""));
    assert!(p("l2: 2x - 3y = 6").contains("\"exprLine\""));
    assert!(p("x = 3").contains("\"exprLine\""));
    assert!(p("c1: (x - 1)^2 + (y + 2)^2 = 9").contains("\"exprCircle\""));
    assert!(p("x^2 + y^2 = 9").contains("\"action\":\"curve\""));
    assert!(p("y = x^2 - 1").contains("\"action\":\"curve\""));
    assert!(p("Circle(A, Distance(A, B))").contains("\"exprCircle\""));
    assert!(p("Tangent(P, f)").contains("\"dynTangent\",0,\"x(P)\""));
    assert!(p("Integral(f, x(A), x(B))").contains("\"dynArea\",0,\"x(A)\",\"x(B)\""));
    assert!(p("Intersect(f, l)").contains("\"action\":\"intersectCurves\""));
    assert!(p("线段(A, B)").contains("\"segment\",0,1"));
    assert!(p("中点(A, B)").contains("\"midpoint\",0,1"));
    assert!(p("切线(P, f)").contains("\"dynTangent\",0,\"x(P)\""));
    assert!(p("sin(").contains("\"ok\":false"));
}
#[test]
fn m8_symbolic_diff_and_simplify() {
    let mut w = World::default();
    for (i, s) in [
        "f(x)=x^3-3x^2+sin(2x)",
        "exp(x)*ln(x)",
        "abs(x)",
        "x^3",
        "If(x<0,-x,x^2)",
    ]
    .iter()
    .enumerate()
    {
        assert!(w.compile(i, s) >= 0, "{s}");
    }
    let d1 = w.symbolic_derivative(0, 1);
    assert_eq!(d1, "3x² - 6x + 2cos(2x)", "got: {d1}");
    for x in [-1.5_f64, 0., 0.7, 2.3] {
        let exact = 3. * x * x - 6. * x + 2. * (2. * x).cos();
        near(w.derivative(0, x), exact);
    }
    // exp(x)*ln(x) numeric derivative matches exact (ln(x) + 1/x)*exp(x)
    for x in [0.5, 1.0, 2.0] {
        near(w.derivative(1, x), (x.ln() + 1. / x) * x.exp());
    }
    // abs(x) derivative at 0 is NaN, at ±2 is ±1
    assert!(w.derivative(2, 0.).is_nan());
    near(w.derivative(2, 2.), 1.);
    near(w.derivative(2, -2.), -1.);
    // 2nd derivative of x^3 is 6x
    assert_eq!(w.symbolic_derivative(3, 2), "6x");
    // Piecewise returns empty symbolic formula while numeric derivative still works
    assert_eq!(w.symbolic_derivative(4, 1), "");
    near(w.derivative(4, -2.), -1.);
    near(w.derivative(4, 2.), 4.);
}
#[test]
fn m8_canonical_equations() {
    let mut w = World::default();
    w.set_node_meta("A,B,c,l,lv,lh", "point,point,circleRadius,line,line,line");
    assert!(w.define_expr(3, "exprLine", "2\n-1\n3", &[], 0));
    assert!(w.define_expr(4, "exprLine", "1\n0\n3", &[], 0));
    assert!(w.define_expr(5, "exprLine", "0\n1\n2", &[], 0));
    let data = vec![
        1., 1., 0.,
        1., 1., -2., 0., // 0: A(1, -2)
        1., 4., 2., 0.,  // 1: B(4, 2)
        11., 0., 3., 0., // 2: circleRadius (x-1)^2 + (y+2)^2 = 9
        12., 0., 0., 0., // 3: 2x - y = 3
        12., 0., 0., 0., // 4: x = 3
        12., 0., 0., 0., // 5: y = 2
    ];
    w.batch(&data);
    assert_eq!(w.format_equation(2, 0), "(x - 1)² + (y + 2)² = 9");
    assert_eq!(w.format_equation(2, 1), "x² + y² - 2x + 4y - 4 = 0");
    assert_eq!(w.format_equation(3, 0), "2x - y = 3");
    assert_eq!(w.format_equation(3, 1), "y = 2x - 3");
    assert_eq!(w.format_equation(4, 0), "x = 3");
    assert_eq!(w.format_equation(5, 0), "y = 2");

    // Ellipse conic quadratic equation
    let mut w2 = World::default();
    assert!(w2.define(3, "ellipse", &[0., 1., 2.], 3));
    w2.batch(&[
        1., 1., 0.,
        1., -3., 0., 0.,
        1., 3., 0., 0.,
        1., 0., 4., 0.,
        12., 0., 0., 0.,
    ]);
    let eq = w2.format_equation(3, 0);
    assert!(eq.contains("x²") && eq.contains("y²") && eq.ends_with("= 0"), "{eq}");
}
#[test]
fn m8_inequalities_and_angle_unit() {
    let mut w = World::default();
    for (i, s) in [
        "y > x^2",
        "x^2 + y^2 <= 9",
        "y > x^2 && y < 4",
        "0 <= x <= 2",
        "sin(x)",
        "sin(30°)",
        "asin(0.5)",
    ]
    .iter()
    .enumerate()
    {
        assert!(w.compile(i, s) >= 0, "{s}");
    }
    assert_eq!(w.metadata(0)[0], 4.);
    assert_eq!(w.curve_strict(0), true);
    assert_eq!(w.curve_strict(1), false);
    assert_eq!(w.curve_strict(2), true);
    assert_eq!(w.curve_strict(3), false);

    let b = [-6., 4., 6., -4.];
    for i in 0..4 {
        let fill = w.fill_region(i, &b, 90.);
        assert!(fill.len() >= 6, "ineq {i} fill empty");
        let bd = w.plot(i, &b, 90., false);
        assert!(bd.len() >= 4, "ineq {i} boundary empty");
        // Verify every finite fill vertex is reasonably inside (within grid cell tolerance)
        let ineq = w.expr(i).unwrap().ineq.as_ref().unwrap();
        for pt in fill.chunks_exact(2).filter(|p| {
            p[0].is_finite()
                && p[1].is_finite()
                && p[1] >= b[3] + 1e-3
                && p[1] <= b[1] - 1e-3
        }) {
            let (x, y) = (pt[0], pt[1]);
            let near_ok = ineq.holds(x, y, &w.param_values, None, false)
                || ineq.holds(x + 0.15, y, &w.param_values, None, false)
                || ineq.holds(x - 0.15, y, &w.param_values, None, false)
                || ineq.holds(x, y + 0.15, &w.param_values, None, false)
                || ineq.holds(x, y - 0.15, &w.param_values, None, false);
            assert!(near_ok, "ineq {i} fill point ({x},{y}) outside region");
        }
    }

    // Angle unit toggle: rad vs deg
    assert_eq!(w.angle_unit(), false);
    near(w.eval(5, 0.), 0.5); // sin(30°) == 0.5 in rad mode
    assert!((w.eval(4, 30.) - 0.5).abs() > 0.1);
    w.set_angle_unit(true);
    assert_eq!(w.angle_unit(), true);
    near(w.eval(4, 30.), 0.5); // sin(30) == 0.5 in deg mode
    near(w.eval(5, 0.), 0.5);  // sin(30°) == 0.5 in deg mode
    near(w.eval(6, 0.), 30.);  // asin(0.5) == 30 in deg mode
    // Derivative of sin(x) at x=0 in deg mode is PI/180
    near(w.derivative(4, 0.), std::f64::consts::PI / 180.);

    // Value table
    w.compile(7, "x^2-1");
    let tbl = w.value_table(7, -2., 2., 1.);
    assert_eq!(tbl, vec![-2., 3., -1., 0., 0., -1., 1., 0., 2., 3.]);
}
#[test]
fn m9_conic_intersections_tangents_and_props() {
    let mut w = World::default();
    // Ellipse: foci (-3,0), (3,0), point (0,4) -> semi-major a=5, semi-minor b=4, c=3, e=0.6
    // Circle: center (0,0), radius sqrt(20) -> intersects x^2/25+y^2/16=1 at 4 symmetric points
    // Line: y = 0 -> intersects ellipse at (±5, 0)
    // External point P(0, 8) -> tangents to ellipse
    // Hyperbola: foci (-5,0), (5,0), point (3,0) -> a=3, b=4, c=5, e=5/3
    // Parabola: focus (0,1), directrix y=-1 -> vertex (0,0), focus (0,1), e=1
    assert!(w.define(3, "ellipse", &[0., 1., 2.], 3));
    assert!(w.define(5, "conicFocus", &[3., 0.], 1));
    assert!(w.define(6, "conicFocus", &[3., 1.], 1));
    assert!(w.define(7, "conicEccentricity", &[3.], 1));
    assert!(w.define(8, "conicVertex", &[3., 0.], 1));
    assert!(w.define(9, "centerPoint", &[3.], 1));
    assert!(w.define(10, "contactPoint", &[4., 3., -1.], 2));
    assert!(w.define(11, "contactPoint", &[4., 3., 1.], 2));
    assert!(w.define(12, "contactLine", &[10., 3.], 2));
    assert!(w.define(13, "polarLine", &[4., 3.], 2));
    // Circle at origin with radius sqrt(20) -> hits ellipse at 4 points
    assert!(w.define(14, "circleRadius", &[9., 20f64.sqrt()], 1));
    // Hyperbola: foci (-5,0), (5,0), point (3,0)
    assert!(w.define(18, "hyperbola", &[15., 16., 17.], 3));
    assert!(w.define(19, "conicEccentricity", &[18.], 1));
    assert!(w.define(20, "conicAsymptote", &[18., 0.], 1));
    assert!(w.define(21, "conicAsymptote", &[18., 1.], 1));
    // Parabola: focus (0,1), directrix y=-1
    assert!(w.define(25, "parabola", &[22., 24.], 2));
    assert!(w.define(26, "conicVertex", &[25., 0.], 1));
    assert!(w.define(27, "conicEccentricity", &[25.], 1));
    assert!(w.define(28, "conicDirectrix", &[25., 0.], 1));

    let data = vec![
        1., 1., 0.,
        1., -3., 0., 0.,   // 0: F1
        1., 3., 0., 0.,    // 1: F2
        1., 0., 4., 0.,    // 2: P on ellipse
        12., 0., 0., 0.,   // 3: ellipse
        1., 0., 8., 0.,    // 4: external point for tangents
        12., 0., 0., 0.,   // 5: focus 0
        12., 0., 0., 0.,   // 6: focus 1
        12., 0., 0., 0.,   // 7: eccentricity
        12., 0., 0., 0.,   // 8: vertex 0
        12., 0., 0., 0.,   // 9: center
        12., 0., 0., 0.,   // 10: tangent pt 0
        12., 0., 0., 0.,   // 11: tangent pt 1
        12., 0., 0., 0.,   // 12: tangent line 0
        12., 0., 0., 0.,   // 13: polar line
        11., 9., 20f64.sqrt(), 0., // 14: circle r=sqrt(20)
        1., -5., 0., 0.,   // 15: H F1
        1., 5., 0., 0.,    // 16: H F2
        1., 3., 0., 0.,    // 17: H pt
        12., 0., 0., 0.,   // 18: hyperbola
        12., 0., 0., 0.,   // 19: H eccentricity
        12., 0., 0., 0.,   // 20: H asymptote 0
        12., 0., 0., 0.,   // 21: H asymptote 1
        1., 0., 1., 0.,    // 22: parabola focus
        1., 2., -1., 0.,   // 23: helper on directrix
        3., 23., 22., 0.,  // wait, directrix should be y=-1!
        12., 0., 0., 0.,   // 25: parabola
        12., 0., 0., 0.,   // 26: P vertex
        12., 0., 0., 0.,   // 27: P ecc
        12., 0., 0., 0.,   // 28: P directrix
    ];
    let mut d2 = data;
    // Fix node 22, 23, 24 so node 24 is line y=-1: (-2,-1) to (2,-1)
    d2[3 + 22 * 4 + 1] = 0.;
    d2[3 + 22 * 4 + 2] = 1.;
    // Use node 23 as (-2,-1) and node 24 as line through node 23 and a second point... replace node 24:
    // Actually define node 24 as exprLine "0\n1\n-1"
    assert!(w.define_expr(24, "exprLine", "0\n1\n-1", &[], 0));
    d2[3 + 24 * 4] = 12.;
    d2[3 + 24 * 4 + 1] = 0.;
    d2[3 + 24 * 4 + 2] = 0.;
    w.batch(&d2);

    // Ellipse center, foci, eccentricity
    let ctr = w.value(9).row();
    near(ctr[1], 0.);
    near(ctr[2], 0.);
    near(w.metric(7), 0.6);
    let f0 = w.value(5).row();
    let f1 = w.value(6).row();
    near(f0[1].abs(), 3.);
    near(f1[1].abs(), 3.);
    assert!((f0[1] - f1[1]).abs() > 5.9);

    // Tangent points from (0,8) to x^2/25 + y^2/16 = 1:
    // polar line is y = 2 -> x^2/25 + 4/16 = 1 -> x = ±5*sqrt(3)/2
    let tp0 = w.value(10).row();
    let tp1 = w.value(11).row();
    let expected_x = 5. * 3f64.sqrt() / 2.;
    near(tp0[1], -expected_x);
    near(tp0[2], 2.);
    near(tp1[1], expected_x);
    near(tp1[2], 2.);
    // Verify polar line is y = 2
    let pol = w.equation(13);
    assert!((pol[0] / pol[2]).abs() - 2. < 1e-6);

    // Conic×circle: 4 intersection points for x^2/25 + y^2/16 = 1 and x^2 + y^2 = 20
    // y^2 = 16/9 * (25 - 20) = 80/9 -> |y| = 4*sqrt(5)/3, x^2 = 20 - 80/9 = 100/9 -> |x| = 10/3
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for b in 0..4 {
        let r = w.crossing_index(3, 14, b);
        assert_eq!(r[0], 0., "branch {b} missing: {r:?}");
        xs.push(r[1]);
        ys.push(r[2]);
        near(r[1].abs(), 10. / 3.);
        near(r[2].abs(), 4. * 5f64.sqrt() / 3.);
    }
    assert_eq!(w.crossing_index(3, 14, 4)[0], 1.);

    // Hyperbola eccentricity = 5/3 and asymptotes y = ±(4/3)x
    near(w.metric(19), 5. / 3.);
    let m0 = w.metric(20).abs();
    let m1 = w.metric(21).abs();
    near(m0, 4. / 3.);
    near(m1, 4. / 3.);

    // Parabola vertex (0,0), ecc = 1
    let pv = w.value(26).row();
    near(pv[1], 0.);
    near(pv[2], 0.);
    near(w.metric(27), 1.);

    // Line × ellipse: y = 0 hits ellipse at (±5, 0)
    assert!(w.define_expr(29, "exprLine", "0\n1\n0", &[], 0));
    d2.extend([12., 0., 0., 0.]);
    w.batch(&d2);
    let l0 = w.crossing_index(3, 29, 0);
    let l1 = w.crossing_index(3, 29, 1);
    near(l0[1].abs(), 5.);
    near(l0[2], 0.);
    near(l1[1].abs(), 5.);
    near(l1[2], 0.);
    assert!((l0[1] - l1[1]).abs() > 9.9);
}
#[test]
fn m9_locus_right_angle_and_tikz() {
    let mut w = World::default();
    // 0: A(0,0), 1: B(2,0), 2: C(0,2), 3: angle(B,A,C) == 90°
    // 4: circle(A,B) r=2, 5: glider P on circle 4, 6: midpoint M of B and P
    // 7: locus(M, P) -> circle centered at (1,0) with radius 1!
    assert!(w.define(3, "angle", &[1., 0., 2.], 3));
    assert!(w.define(7, "locus", &[6., 5.], 2));
    let mut data = vec![
        1., 1., 0.,
        1., 0., 0., 0., // 0: A
        1., 2., 0., 0., // 1: B
        1., 0., 2., 0., // 2: C
        12., 0., 0., 0., // 3: angle(B,A,C)
        4., 0., 1., 0., // 4: circle(A,B)
        9., 4., -1., 0., // 5: glider P on circle
        5., 1., 5., 0., // 6: midpoint M(B,P)
        12., 0., 0., 0., // 7: locus(M,P)
    ];
    w.batch(&data);
    near(w.metric(3), 90.);
    let mark = w.path(3);
    assert_eq!(mark.len(), 6, "90° mark should be 3-vertex L-square: {mark:?}");

    let loc = w.path(7);
    assert!(loc.len() >= 100, "locus too sparse: {}", loc.len());
    for pair in loc.chunks_exact(2) {
        if pair[0].is_finite() && pair[1].is_finite() {
            let r = (pair[0] - 1.).hypot(pair[1]);
            near(r, 1.);
        }
    }

    // Move B to (4,0): locus should automatically update to circle centered at (2,0) with radius 2!
    data[3 + 1 * 4 + 1] = 4.;
    w.batch(&data);
    let loc2 = w.path(7);
    for pair in loc2.chunks_exact(2) {
        if pair[0].is_finite() && pair[1].is_finite() {
            let r = (pair[0] - 2.).hypot(pair[1]);
            near(r, 2.);
        }
    }

    // TikZ export sanity
    let names: Vec<String> = ["A", "B", "C", "α", "c", "P", "M", "loc"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let kinds: Vec<String> = [
        "point", "point", "point", "angle", "circle", "glider", "midpoint", "locus",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let tex = w.export_tikz(&[-6., 4., 6., -4.], &names, &kinds, true, true);
    assert!(tex.contains("\\begin{tikzpicture}"));
    assert!(tex.contains("\\end{document}"));
    assert!(tex.contains("circle"));
    assert!(tex.contains("magenta"));
}
#[test]
fn axis_intersections() {
    let mut w = World::default();
    w.set_node_meta(
        "A,B,l,s1,s2,c,F1,F2,P,E",
        "point,point,line,segment,segment,circleRadius,point,point,point,ellipse",
    );
    assert!(w.compile(0, "f(x)=x^2-1") >= 0);
    assert!(w.compile(1, "x^2+y^2=9") >= 0);
    assert!(w.compile(2, "Curve(2*cos(t), 2*sin(t), t, 0, 2*pi)") >= 0);
    assert!(w.compile(3, "Polar(2, 0, 2*pi)") >= 0);

    // 0: A(-2, 2), 1: B(2, -2) -> line y=-x hits both axes at (0,0)
    // 2: l(A, B), 3: s1(-1,1)->(1,-1) hits xAxis at (0,0), 4: s2(1,2)->(3,4) misses xAxis
    // 5: c center (0, 1), r=sqrt(2) -> hits xAxis at (±1, 0), hits yAxis at (0, 1±sqrt(2))
    // 6-8: F1(-3,0), F2(3,0), P(0,4), 9: ellipse x^2/25 + y^2/16 = 1 -> xAxis (±5,0), yAxis (0,±4)
    assert!(w.define(10, "axisCross", &[2., 0., 0.], 1)); // line × xAxis
    assert!(w.define(11, "axisCross", &[2., 1., 0.], 1)); // line × yAxis
    assert!(w.define(12, "axisCross", &[3., 0., 0.], 1)); // crossing segment × xAxis
    assert!(w.define(13, "axisCross", &[4., 0., 0.], 1)); // non-crossing segment × xAxis
    assert!(w.define(14, "axisCross", &[5., 0., 0.], 1)); // circle × xAxis [0]
    assert!(w.define(15, "axisCross", &[5., 0., 1.], 1)); // circle × xAxis [1]
    assert!(w.define(16, "axisCross", &[5., 1., 0.], 1)); // circle × yAxis [0]
    assert!(w.define(17, "axisCross", &[5., 1., 1.], 1)); // circle × yAxis [1]
    assert!(w.define(18, "axisCross", &[9., 0., 0.], 1)); // ellipse × xAxis [0]
    assert!(w.define(19, "axisCross", &[9., 0., 1.], 1)); // ellipse × xAxis [1]
    assert!(w.define(20, "axisCross", &[9., 1., 0.], 1)); // ellipse × yAxis [0]
    assert!(w.define(21, "axisCross", &[9., 1., 1.], 1)); // ellipse × yAxis [1]
    assert!(w.define(22, "curveAxis", &[0., 1., 0.], 0)); // f(x)=x^2-1 × yAxis -> (0,-1)
    assert!(w.define(23, "curveAxis", &[0., 0., 1.], 0)); // f(x)=x^2-1 × xAxis -> (1,0)
    assert!(w.define(24, "curveAxis", &[1., 0., -2.8], 0)); // implicit circle × xAxis -> (-3,0)
    assert!(w.define(25, "curveAxis", &[1., 1., 2.8], 0)); // implicit circle × yAxis -> (0,3)
    assert!(w.define(26, "curveAxis", &[2., 0., 0.1], 0)); // parametric circle × xAxis -> (2,0)
    assert!(w.define(27, "curveAxis", &[3., 1., 1.5], 0)); // polar circle × yAxis -> (0,2)
    assert!(w.define(9, "ellipse", &[6., 7., 8.], 3));

    let data = vec![
        1., 1., 0.,
        1., -2., 2., 0.,           // 0: A
        1., 2., -2., 0.,           // 1: B
        3., 0., 1., 0.,            // 2: l
        2., 0., 1., 0.,            // 3: s1
        1., 1., 2., 0.,            // 4 (temp replaced below)
        11., 0., 2f64.sqrt(), 0.,  // 5 (temp replaced below)
        1., -3., 0., 0.,           // 6: F1
        1., 3., 0., 0.,            // 7: F2
        1., 0., 4., 0.,            // 8: P
        12., 0., 0., 0.,           // 9: ellipse
        12., 0., 0., 0.,           // 10
        12., 0., 0., 0.,           // 11
        12., 0., 0., 0.,           // 12
        12., 0., 0., 0.,           // 13
        12., 0., 0., 0.,           // 14
        12., 0., 0., 0.,           // 15
        12., 0., 0., 0.,           // 16
        12., 0., 0., 0.,           // 17
        12., 0., 0., 0.,           // 18
        12., 0., 0., 0.,           // 19
        12., 0., 0., 0.,           // 20
        12., 0., 0., 0.,           // 21
        12., 0., 0., 0.,           // 22
        12., 0., 0., 0.,           // 23
        12., 0., 0., 0.,           // 24
        12., 0., 0., 0.,           // 25
        12., 0., 0., 0.,           // 26
        12., 0., 0., 0.,           // 27
    ];
    let mut d = data;
    assert!(w.define_expr(4, "exprLine", "0\n1\n5", &[], 0)); // y = 5
    // Use node 4 as a horizontal segment above xAxis via exprLine (Wait: line y=5 hits yAxis at (0,5), never hits xAxis!)
    d[3 + 4 * 4] = 12.;
    d[3 + 4 * 4 + 1] = 0.;
    d[3 + 4 * 4 + 2] = 0.;
    // Use node 5 as exprCircle centered at (0, 1) with radius sqrt(2)
    assert!(w.define_expr(5, "exprCircle", "0\n1\nsqrt(2)", &[], 0));
    d[3 + 5 * 4] = 12.;
    d[3 + 5 * 4 + 1] = 0.;
    d[3 + 5 * 4 + 2] = 0.;
    w.batch(&d);

    near(w.value(10).row()[1], 0.);
    near(w.value(10).row()[2], 0.);
    near(w.value(11).row()[1], 0.);
    near(w.value(11).row()[2], 0.);
    near(w.value(12).row()[1], 0.);
    near(w.value(12).row()[2], 0.);
    assert_eq!(w.value(13).row()[0], 1.); // y=5 does not intersect xAxis

    near(w.value(14).row()[1], -1.);
    near(w.value(14).row()[2], 0.);
    near(w.value(15).row()[1], 1.);
    near(w.value(15).row()[2], 0.);
    near(w.value(16).row()[1], 0.);
    near(w.value(16).row()[2], 1. - 2f64.sqrt());
    near(w.value(17).row()[1], 0.);
    near(w.value(17).row()[2], 1. + 2f64.sqrt());

    near(w.value(18).row()[1], -5.);
    near(w.value(19).row()[1], 5.);
    near(w.value(20).row()[2], -4.);
    near(w.value(21).row()[2], 4.);

    near(w.value(22).row()[1], 0.);
    near(w.value(22).row()[2], -1.);
    near(w.value(23).row()[1], 1.);
    near(w.value(23).row()[2], 0.);
    near(w.value(24).row()[1], -3.);
    near(w.value(24).row()[2], 0.);
    near(w.value(25).row()[1], 0.);
    near(w.value(25).row()[2], 3.);
    near(w.value(26).row()[1], 2.);
    near(w.value(26).row()[2], 0.);
    near(w.value(27).row()[1], 0.);
    near(w.value(27).row()[2], 2.);

    // Check axis_crossings seed counts
    assert_eq!(w.axis_crossings(0, 0, -5., 5.).len(), 2);
    assert_eq!(w.axis_crossings(0, 1, -5., 5.), vec![0.]);
    assert_eq!(w.axis_crossings(1, 0, -5., 5.).len(), 2);
    assert_eq!(w.axis_crossings(1, 1, -5., 5.).len(), 2);
    assert!(w.axis_crossings(2, 0, -5., 5.).len() >= 2);
    assert!(w.axis_crossings(3, 1, -5., 5.).len() >= 2);

    // Check command parser for axis intersections
    let kinds: Vec<String> = [
        "point",
        "point",
        "line",
        "segment",
        "exprLine",
        "exprCircle",
        "point",
        "point",
        "point",
        "ellipse",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let curves = vec!["f".to_owned(), "eq".to_owned(), "p1".to_owned(), "p2".to_owned()];
    let p = |s: &str| command::parse_command(s, &w, &kinds, &curves);
    assert!(p("Intersect(f, xAxis)").contains("\"action\":\"intersectAxisCurve\",\"curve\":0,\"axis\":0"));
    assert!(p("Intersect(f, yAxis)").contains("\"action\":\"intersectAxisCurve\",\"curve\":0,\"axis\":1"));
    assert!(p("交点(c, x轴)").contains("\"axisCross\",5,0,0"));
    assert!(p("交点(c, x轴)").contains("\"axisCross\",5,0,1"));
    assert!(p("Intersect(l, yAxis)").contains("\"axisCross\",2,1,0"));
    assert!(p("Intersect(xAxis, yAxis)").contains("\"point\",0,0"));
    assert!(p("Intersect(xAxis, xAxis)").contains("\"ok\":false"));
}

#[test]
fn m10_construction_layer_ref_counts_and_delete_guard() {
    // 0: circle c1 (construction), 1: circle c2 (construction)
    // 2: intersection P(0, 1) (construction point -> promoted anchor!)
    // 3: segment S(2) (formal)
    // 4: intersection Q(0, 1) (construction point, unused)
    let parents = vec![vec![], vec![], vec![0, 1], vec![2, 2], vec![0, 1]];
    let is_constr = vec![true, true, true, false, true];
    let is_point = vec![false, false, true, false, true];

    let refs = scene::compute_formal_ref_counts(&parents, &is_constr);
    // Parent 2 is deduplicated within formal node 3, so count is 1.
    assert_eq!(refs, vec![0, 0, 1, 0, 0]);

    // Deleting construction circle 0 affects promoted anchor 2 and formal segment 3 (not unused 4).
    assert_eq!(
        scene::delete_guard_affected(&parents, &is_constr, &is_point, 0),
        vec![2, 3]
    );
    // Deleting formal node 3 never triggers guard.
    assert!(scene::delete_guard_affected(&parents, &is_constr, &is_point, 3).is_empty());
    // Deleting unused construction point 4 triggers no guard.
    assert!(scene::delete_guard_affected(&parents, &is_constr, &is_point, 4).is_empty());
}

#[test]
fn m10_director_state_diff_and_auto_split() {
    let focus = vec![vec![0, 1], vec![2], vec![3]];
    let muted = vec![vec![], vec![], vec![]];
    let dismiss = vec![vec![], vec![], vec![0]];

    // At beat 0: 0,1 focused, 2,3 hidden
    assert_eq!(
        scene::resolve_director_states(4, &focus, &muted, &dismiss, true, 0),
        vec![1, 1, 0, 0]
    );
    // At beat 1 (auto_dimming): 0,1 muted (2), 2 focused (1), 3 hidden (0)
    assert_eq!(
        scene::resolve_director_states(4, &focus, &muted, &dismiss, true, 1),
        vec![2, 2, 1, 0]
    );
    // At beat 2 (dismiss 0): 0 hidden (0), 1,2 muted (2), 3 focused (1)
    assert_eq!(
        scene::resolve_director_states(4, &focus, &muted, &dismiss, true, 2),
        vec![0, 2, 2, 1]
    );

    // Auto-split DAG: 0=A (formal), 1=B (formal), 2=c1 (constr), 3=c2 (constr), 4=C (formal), 5=poly (formal)
    let parents = vec![vec![], vec![], vec![0, 1], vec![0, 1], vec![2, 3], vec![0, 1, 4]];
    let is_constr = vec![false, false, true, true, false, false];
    let beats = scene::auto_split_beats(&parents, &is_constr);
    assert_eq!(beats[2], -1);
    assert_eq!(beats[3], -1);
    assert_eq!(beats[0], 0);
    assert_eq!(beats[1], 0);
    assert!(beats[4] > beats[0]);
    assert!(beats[5] > beats[4]);
}

#[test]
fn m11_conic_continuity_and_viewport_clipping() {
    // 1. Rotating line across vertical (80° -> 100°) through an ellipse: zero swap!
    let mut w = World::default();
    assert!(w.define(3, "ellipse", &[0., 1., 2.], 3));
    let mut prev: Option<((f64, f64), (f64, f64))> = None;
    for deg in [80i32, 85, 89, 90, 91, 95, 100] {
        let rad = (deg as f64).to_radians();
        let data = vec![
            1., 1., 0.,
            1., -3., 0., 0.,        // 0: F1
            1., 3., 0., 0.,         // 1: F2
            1., 0., 4., 0.,         // 2: P -> ellipse a=5, b=4
            12., 0., 0., 0.,        // 3: ellipse
            1., 0., 0., 0.,         // 4: O(0,0)
            1., rad.cos(), rad.sin(), 0., // 5: Q
            3., 4., 5., 0.,         // 6: rotating line OQ
            8., 3., 6., 0.,         // 7: intersection branch 0
            8., 3., 6., 1.,         // 8: intersection branch 1
        ];
        w.batch(&data);
        let r0 = w.value(7).row();
        let r1 = w.value(8).row();
        assert_eq!(r0[0], 0., "deg={deg}");
        assert_eq!(r1[0], 0., "deg={deg}");
        let p0 = (r0[1], r0[2]);
        let p1 = (r1[1], r1[2]);
        if let Some((pp0, pp1)) = prev {
            let d0 = (p0.0 - pp0.0).hypot(p0.1 - pp0.1);
            let d1 = (p1.0 - pp1.0).hypot(p1.1 - pp1.1);
            assert!(d0 < 0.8 && d1 < 0.8, "swap detected at deg={deg}: d0={d0}, d1={d1}");
        }
        prev = Some((p0, p1));
    }

    // 2. Contact points dragging exterior point smoothly across y-axis around a circle
    let mut w2 = World::default();
    assert!(w2.define(4, "contactPoint", &[3., 2., -1.], 2));
    assert!(w2.define(5, "contactPoint", &[3., 2., 1.], 2));
    let mut prev_t: Option<((f64, f64), (f64, f64))> = None;
    for deg in [75i32, 82, 89, 90, 91, 98, 105] {
        let rad = (deg as f64).to_radians();
        let data = vec![
            1., 1., 0.,
            1., 0., 0., 0.,                      // 0: center
            1., 2., 0., 0.,                      // 1: r=2
            4., 0., 1., 0.,                      // 2: circle
            1., 4. * rad.cos(), 4. * rad.sin(), 0., // 3: exterior pt
            12., 0., 0., 0.,                     // 4: contactPoint -1
            12., 0., 0., 0.,                     // 5: contactPoint +1
        ];
        w2.batch(&data);
        let r0 = w2.value(4).row();
        let r1 = w2.value(5).row();
        assert_eq!(r0[0], 0.);
        assert_eq!(r1[0], 0.);
        let p0 = (r0[1], r0[2]);
        let p1 = (r1[1], r1[2]);
        if let Some((pp0, pp1)) = prev_t {
            let d0 = (p0.0 - pp0.0).hypot(p0.1 - pp0.1);
            let d1 = (p1.0 - pp1.0).hypot(p1.1 - pp1.1);
            assert!(d0 < 0.8 && d1 < 0.8, "contact swap at deg={deg}: d0={d0}, d1={d1}");
        }
        prev_t = Some((p0, p1));
    }

    // 3. Hyperbola viewport-exact clipping
    let mut w3 = World::default();
    assert!(w3.define(3, "hyperbola", &[0., 1., 2.], 3));
    w3.batch(&[
        1., 1., 0.,
        1., -3., 0., 0.,
        1., 3., 0., 0.,
        1., 2., 0., 0.,
        12., 0., 0., 0.,
    ]);
    let pts = w3.path_in_box(3, &[-5., 5., 5., -5.], 50.);
    assert!(!pts.is_empty());
    let mut nan_breaks = 0usize;
    let mut prev_pt: Option<(f64, f64)> = None;
    for pair in pts.chunks_exact(2) {
        let (x, y) = (pair[0], pair[1]);
        if !x.is_finite() || !y.is_finite() {
            nan_breaks += 1;
            prev_pt = None;
            continue;
        }
        assert!(x >= -5.5 && x <= 5.5 && y >= -5.5 && y <= 5.5, "out of box: ({x}, {y})");
        if let Some((px, py)) = prev_pt {
            assert!((x - px).hypot(y - py) < 2.0, "stray cross-branch chord: ({px},{py}) -> ({x},{y})");
        }
        prev_pt = Some((x, y));
    }
    assert!(nan_breaks >= 1, "expected NaN break between hyperbola branches");
}

#[test]
fn m11_exact_symbolic_and_discontinuities() {
    let mut w = World::default();
    assert_eq!(w.format_exact(9. * std::f64::consts::PI - 4.), "9π - 4");
    assert_eq!(w.format_exact(4. * 5f64.sqrt() / 3.), "4√5/3");
    assert_eq!(w.format_exact(3f64.sqrt() / 2.), "√3/2");
    assert_eq!(w.format_exact(10. / 3.), "10/3");
    assert_eq!(w.format_exact((1. + 5f64.sqrt()) / 2.), "(1 + √5)/2");
    assert_eq!(w.format_exact(std::f64::consts::PI / 3.), "π/3");
    assert_eq!(w.format_exact(2. * 2f64.ln()), "2ln(2)");
    assert_eq!(w.format_exact(1.23456789123), "");
    assert_eq!(w.format_exact_point(10. / 3., 4. * 5f64.sqrt() / 3.), "(10/3, 4√5/3)");

    assert!(w.compile(0, "1/(x-1)") >= 0);
    assert!(w.compile(1, "If(x<0,-1,2)") >= 0);
    let d0 = w.discontinuities(0, -4., 4.);
    assert!(d0.len() >= 4, "expected asymptote for 1/(x-1), got {d0:?}");
    assert!((d0[0] - 1.0).abs() < 1e-3, "got {}", d0[0]);
    assert_eq!(d0[3], 0.0);
    let plotted = w.plot(0, &[-4., 4., 4., -4.], 50., false);
    assert!(plotted.iter().any(|v| v.is_nan()), "expected NaN break at asymptote");

    let d1 = w.discontinuities(1, -4., 4.);
    assert!(d1.len() >= 4, "expected jump for If(x<0,-1,2), got {d1:?}");
    assert!((d1[0] - 0.0).abs() < 1e-3, "got {}", d1[0]);
    assert_eq!(d1[3], 1.0);
    assert!((d1[1] + 1.0).abs() < 1e-2 && (d1[2] - 2.0).abs() < 1e-2);
}

#[test]
fn m12_solid3d_hlr_unfold_section_and_tikz() {
    let w = World::default();
    // 1. Folded cube HLR: must have both visible and hidden segments & exact √3 circumsphere radius
    let cube_json = w.render_3d(
        r#"{"kind":"cube","yaw":-0.58,"pitch":0.42,"zoom":1,"unfold":0,"showNetCuts":false}"#,
    );
    assert!(cube_json.contains("\"hidden\":false"), "{cube_json}");
    assert!(cube_json.contains("\"hidden\":true"), "{cube_json}");
    assert!(cube_json.contains("\"sphereR\":\"√3\""), "{cube_json}");
    assert!(cube_json.contains("\"volume\":\"8\""), "{cube_json}");
    let hidden_count = cube_json.matches("\"hidden\":true").count();
    assert!(hidden_count >= 3, "expected occluded inner cube edges, got {hidden_count}");

    // 2. Unfolded cube across all 5 spanning-tree nets: flat coplanar faces with crease & cut edges
    for net in 0..5 {
        let j = w.render_3d(&format!(
            r#"{{"kind":"cube","yaw":0,"pitch":1.55,"zoom":1,"unfold":1,"net":{net}}}"#
        ));
        assert_eq!(j.matches("\"kind\":\"face\"").count(), 6, "net={net}");
        assert!(j.contains("\"kind\":\"crease\""), "net={net} missing creases");
        assert!(j.contains("\"kind\":\"cut\""), "net={net} missing cuts");
    }

    // 3. Regular hexagon cross-section along (1,1,1) at offset 0 -> area = 3√3
    let sec = w.render_3d(
        r#"{"kind":"cube","yaw":-0.58,"pitch":0.42,"zoom":1,"unfold":0,"section":true,"secNx":1,"secNy":1,"secNz":1,"secOffset":0}"#,
    );
    assert!(sec.contains("\"sectionSides\":6"), "{sec}");
    assert!(sec.contains("\"sectionArea\":\"3√3\""), "{sec}");

    // 4. Cylinder & cone curved solid HLR silhouettes
    for k in ["cylinder", "cone"] {
        let j = w.render_3d(&format!(r#"{{"kind":"{k}","yaw":-0.5,"pitch":0.4}}"#));
        assert!(j.contains("\"hidden\":false"), "{k}");
        assert!(j.contains("\"hidden\":true"), "{k}");
    }

    // 5. TikZ export parity
    let tex = w.export_3d_tikz(r#"{"kind":"cube","yaw":-0.58,"pitch":0.42,"section":true}"#);
    assert!(tex.contains("\\begin{tikzpicture}"), "{tex}");
    assert!(tex.contains("dashed"), "{tex}");
    assert!(tex.contains("thick"), "{tex}");
}

#[test]
fn m12_sphere_section_revolution_and_custom_dims() {
    let w = World::default();

    // 1. Custom cube edge a = 3 -> V = 27, S = 54, R = 3√3/2
    let c3 = w.render_3d(r#"{"kind":"cube","dimA":3}"#);
    assert!(c3.contains("\"volume\":\"27\""), "{c3}");
    assert!(c3.contains("\"surfaceArea\":\"54\""), "{c3}");
    assert!(c3.contains("\"sphereR\":\"3√3/2\""), "{c3}");

    // 2. Custom cuboid 4 x 3 x 12 -> V = 144, R = 13/2
    let cub = w.render_3d(r#"{"kind":"cuboid","dimA":4,"dimB":3,"dimC":12}"#);
    assert!(cub.contains("\"volume\":\"144\""), "{cub}");
    assert!(cub.contains("\"sphereR\":\"13/2\""), "{cub}");

    // 3. Sphere R = 2, horizontal cross-section at d = 1 -> r = √3, S = 3π
    let sph = w.render_3d(
        r#"{"kind":"sphere","dimA":2,"section":true,"secNx":0,"secNy":0,"secNz":1,"secOffset":1,"diagonals":true}"#,
    );
    assert!(sph.contains("\"sectionRadius\":\"√3\""), "{sph}");
    assert!(sph.contains("\"sectionArea\":\"3π\""), "{sph}");
    assert!(sph.contains("\"volume\":\"32π/3\""), "{sph}");
    assert!(sph.contains("\"surfaceArea\":\"16π\""), "{sph}");
    assert!(sph.contains("\"hidden\":true") && sph.contains("\"hidden\":false"), "{sph}");

    // 4. Revolution frustum (h=3, r1=2, r2=1) -> exact V = 7π (full) and 7π/2 (half sweep)
    let rev_full = w.render_3d(
        r#"{"kind":"revolution","net":0,"dimA":3,"dimB":2,"dimC":1,"unfold":1}"#,
    );
    assert!(rev_full.contains("\"volume\":\"7π\""), "{rev_full}");
    let rev_half = w.render_3d(
        r#"{"kind":"revolution","net":0,"dimA":3,"dimB":2,"dimC":1,"unfold":0.5}"#,
    );
    assert!(rev_half.contains("\"volume\":\"7π/2\""), "{rev_half}");
}

#[test]
fn m13_dynexpr_ast_dims_sweep_and_robust_bounds() {
    let mut w = World::default();
    // 1. Implicit multiplication & polymorphic constants
    let v1 = w.eval_dyn_expr("2PA + 3√3", "PA", &[1.5], "", &[]);
    near(v1, 3.0 + 3.0 * 3f64.sqrt());
    let v2 = w.eval_dyn_expr("2(PA + PB)", "PA,PB", &[2.0, 3.0], "", &[]);
    near(v2, 10.0);

    // 2. Dimensional analysis
    let d_len = w.parse_dyn_expr("PA + 2", "PA,PB,S1,∠APB", "length,length,area,angle");
    assert!(d_len.contains("\"ok\":true") && d_len.contains("\"dim\":\"length\""), "{d_len}");
    let d_ang = w.parse_dyn_expr("180 - ∠APB", "PA,PB,S1,∠APB", "length,length,area,angle");
    assert!(d_ang.contains("\"ok\":true") && d_ang.contains("\"dim\":\"angle\""), "{d_ang}");
    let d_mix = w.parse_dyn_expr("S1 / PA", "PA,PB,S1,∠APB", "length,length,area,angle");
    assert!(d_mix.contains("\"ok\":true") && d_mix.contains("\"dim\":\"length\""), "{d_mix}");
    let d_err = w.parse_dyn_expr("S1 + PA", "PA,PB,S1,∠APB", "length,length,area,angle");
    assert!(d_err.contains("\"ok\":false"), "{d_err}");

    // 3. Adjustable param extraction & ratio metadata
    let d_k = w.parse_dyn_expr("PA + k*PB", "PA,PB", "length,length");
    assert!(d_k.contains("\"params\":[\"k\"]"), "{d_k}");
    near(w.eval_dyn_expr("PA + k*PB", "PA,PB", &[2.0, 3.0], "k", &[0.5]), 3.5);
    let d_ratio = w.parse_dyn_expr("PA / PB", "PA,PB", "length,length");
    assert!(d_ratio.contains("\"isRatio\":true"), "{d_ratio}");

    // 4. Singularity guard |denominator| < 1e-5 => NaN
    assert!(w.eval_dyn_expr("PA / (PB - 2)", "PA,PB", &[4.0, 2.0], "", &[]).is_nan());
    near(w.eval_dyn_expr("PA / (PB - 2)", "PA,PB", &[4.0, 4.0], "", &[]), 2.0);

    // 5. Robust quantile + IQR spike clipping
    let mut ys: Vec<f64> = (0..100).map(|i| 1.0 + (i as f64) * 0.01).collect();
    ys.push(500.0);
    ys.push(-400.0);
    let (_ymin, ymax, clipped) = dynexpr::robust_y_bounds(&ys);
    assert!(clipped);
    assert!(ymax < 5.0, "ymax should clip spikes, got {ymax}");

    // 6. Single-pass shadow DAG sweep on segment BC with moving point P (PB + PC = 4 constant!)
    w.batch(&[
        1., 1., 0.,
        1., 0., 0., 0.,     // 0: B(0,0)
        1., 4., 0., 0.,     // 1: C(4,0)
        2., 0., 1., 0.,     // 2: seg BC
        9., 2., -1., 0.3,   // 3: glider P on BC
        2., 0., 3., 0.,     // 4: seg BP
        2., 3., 1., 0.,     // 5: seg PC
    ]);
    let sweep = w.sweep_dyn_exprs(3, 120, "BP + PC\nBP / PC", "BP,PC", &[4, 5], "", &[], "");
    assert!(sweep.contains("\"ok\":true"), "{sweep}");
    assert!(sweep.contains("\"invariant\":true"), "{sweep}");
    assert!(sweep.contains("\"exactVal\":\"4\""), "{sweep}");
    // Original World driver t must remain untouched at 0.3!
    near(w.value(3).row()[1], 1.2);
}

#[test]
fn m14_ssot_anchor_birth_beat_and_cross_beat_guard() {
    // Nodes: 0=A(formal), 1=B(formal), 2=c1(constr), 3=M(constr pt), 4=segAM(formal), 5=segMB(formal)
    let parents = vec![
        vec![],
        vec![],
        vec![0, 1],
        vec![2],
        vec![0, 3],
        vec![3, 1],
    ];
    let is_constr = vec![false, false, true, true, false, false];
    let is_point = vec![true, true, false, true, false, false];
    // Beat 0: A, B; Beat 1: segAM (references M!); Beat 2: segMB (also references M)
    // Notice promoted anchor M (idx 3) is NOT explicitly listed in any beat_focus!
    let focus = vec![vec![0, 1], vec![4], vec![5]];
    let muted = vec![vec![], vec![], vec![]];
    let dismiss = vec![vec![], vec![], vec![]];

    let s0 = scene::resolve_unified_director_states(
        6, 0, &parents, &is_constr, &is_point, &focus, &muted, &dismiss, true, 0,
    );
    let s1 = scene::resolve_unified_director_states(
        6, 0, &parents, &is_constr, &is_point, &focus, &muted, &dismiss, true, 1,
    );
    let s2 = scene::resolve_unified_director_states(
        6, 0, &parents, &is_constr, &is_point, &focus, &muted, &dismiss, true, 2,
    );
    assert_eq!(s0[3], 0, "M must stay hidden before its earliest formal referrer");
    assert_eq!(s1[3], 1, "M must focus in beat 1 when segAM introduces it");
    assert_eq!(s2[3], 2, "M must auto-dim in beat 2 when auto_dimming=true");

    // Cross-beat birth shift: if segMB moves to beat 0, M inherits beat 0 automatically!
    let focus_shifted = vec![vec![0, 1, 5], vec![4], vec![]];
    let eff = scene::resolve_anchor_effective_beats(&parents, &is_constr, &is_point, &[0, 0, -1, -1, 1, 0]);
    assert_eq!(eff[3], 0);
    let s0_shifted = scene::resolve_unified_director_states(
        6, 0, &parents, &is_constr, &is_point, &focus_shifted, &muted, &dismiss, true, 0,
    );
    assert_eq!(s0_shifted[3], 1);

    // Cross-beat delete guard: deleting formal node A (0) while viewing beat 0 must protect future beat-1/2 dependents (4, 5)
    let born = vec![0, 0, -1, -1, 1, 2];
    let guarded = scene::cross_beat_delete_guard(&parents, &is_constr, &is_point, &born, 0, 0);
    assert_eq!(guarded, vec![4, 5]);
    // Deleting formal node A when at beat 2 has no future-beat dependents
    let guarded_end = scene::cross_beat_delete_guard(&parents, &is_constr, &is_point, &born, 2, 0);
    assert!(guarded_end.is_empty());
    // Deleting construction circle c1 (2) still protects formal dependents (3, 4, 5)
    let guarded_c = scene::cross_beat_delete_guard(&parents, &is_constr, &is_point, &born, 2, 2);
    assert_eq!(guarded_c, vec![3, 4, 5]);
}

#[test]
fn audit_01_utf8_parse_recovery() {
    let mut w = World::default();
    assert!(w.compile(0, "x^2") >= 0);
    near(w.eval(0, 3.), 9.);

    // None of these inputs may panic, and valid ones must compile correctly.
    assert_eq!(w.compile(0, "x＋1"), -1);
    assert!(w.compile(0, "x°") >= 0);
    near(w.eval(0, 180.), std::f64::consts::PI);
    assert_eq!(w.compile(0, "数学"), -1);
    assert!(w.compile(0, "α+1") >= 0);
    assert_eq!(w.compile(0, "x²+（1）"), -1);
    assert!(w.compile(0, "x≤2") >= 0);
    assert!(w.compile(0, "2π") >= 0);
    near(w.eval(0, 0.), TAU);

    // Follow-up valid formula on the exact same World instance must recover cleanly.
    assert!(w.compile(0, "x^2") >= 0);
    near(w.eval(0, -4.), 16.);

    // command::parse_command must also never panic on multibyte inputs.
    for input in ["x＋1", "x°", "数学", "A=(1＋2, 3)", "l: y≤2", "α+β", "（1,2）"] {
        let out = command::parse_command(input, &w, &[], &[]);
        assert!(out.contains("\"ok\":"), "unexpected command output for {input}: {out}");
    }
}

#[test]
fn audit_13_logical_or_and_abs() {
    let mut w = World::default();
    assert!(w.compile(0, "x<0 || x>1") >= 0);
    assert_eq!(w.metadata(0)[0], 4.);
    assert!(w.compile(1, "x<0 ∨ x>1") >= 0);
    assert_eq!(w.metadata(1)[0], 4.);
    let iq0 = w.expr(0).unwrap().ineq.as_ref().unwrap();
    let iq1 = w.expr(1).unwrap().ineq.as_ref().unwrap();
    for (x, want) in [(-1., true), (0., false), (0.5, false), (1., false), (2., true)] {
        assert_eq!(iq0.holds(x, 0., &w.param_values, None, false), want, "|| at x={x}");
        assert_eq!(iq1.holds(x, 0., &w.param_values, None, false), want, "∨ at x={x}");
    }

    assert!(w.compile(2, "(x<0) || (x>1)") >= 0);
    let iq2 = w.expr(2).unwrap().ineq.as_ref().unwrap();
    assert!(iq2.holds(-1., 0., &w.param_values, None, false));
    assert!(!iq2.holds(0.5, 0., &w.param_values, None, false));
    assert!(iq2.holds(2., 0., &w.param_values, None, false));

    assert!(w.compile(3, "|x|<1 || |x|>2") >= 0);
    let iq3 = w.expr(3).unwrap().ineq.as_ref().unwrap();
    assert!(iq3.holds(0.5, 0., &w.param_values, None, false));
    assert!(!iq3.holds(1.5, 0., &w.param_values, None, false));
    assert!(iq3.holds(-3., 0., &w.param_values, None, false));

    assert!(w.compile(4, "|x|") >= 0);
    near(w.eval(4, -3.), 3.);
    assert!(w.compile(5, "|x|+|x-2|") >= 0);
    near(w.eval(5, 1.), 2.);
    assert!(w.compile(6, "||x|-1|") >= 0);
    near(w.eval(6, -3.), 2.);
    assert!(w.compile(7, "|x||x-1|") >= 0);
    near(w.eval(7, -2.), 6.);
    assert!(w.compile(8, "2|x|") >= 0);
    near(w.eval(8, -5.), 10.);
    assert!(w.compile(9, "|x-|-2||") >= 0);
    near(w.eval(9, -1.), 3.);
    assert!(w.compile(10, "0 <= y <= 2") >= 0);
    let iq10 = w.expr(10).unwrap().ineq.as_ref().unwrap();
    assert!(iq10.holds(0., 1., &w.param_values, None, false));
    assert!(!iq10.holds(0., 3., &w.param_values, None, false));

    // Unclosed absolute value bar must fail cleanly.
    assert_eq!(w.compile(11, "|x"), -1);
}

#[test]
fn audit_02_nested_power_derivatives() {
    let mut w = World::default();
    assert!(w.compile(0, "(x^2)^1.5") >= 0);
    near(w.derivative(0, -2.), -12.);
    near(w.derivative(0, 0.), 0.);
    near(w.derivative(0, 2.), 12.);
    let sym0 = w.symbolic_derivative(0, 1);
    assert!(sym0.contains("^0.5") && sym0.contains("(x²)"), "got {sym0}");

    assert!(w.compile(1, "(x^2)^0.5") >= 0);
    near(w.derivative(1, -2.), -1.);
    near(w.derivative(1, 2.), 1.);
    assert!(w.derivative(1, 0.).is_nan());

    assert!(w.compile(2, "((x+1)^2)^0.5") >= 0);
    near(w.derivative(2, -3.), -1.);
    near(w.derivative(2, 1.), 1.);

    assert!(w.compile(3, "(x^2)^3") >= 0);
    near(w.derivative(3, -2.), -192.);
    near(w.derivative(3, 2.), 192.);

    assert!(w.compile(4, "sqrt(x)*sqrt(x)") >= 0);
    assert!(w.derivative(4, -1.).is_nan());
    near(w.derivative(4, 2.), 1.);
}

#[test]
fn audit_03_derivative_domain_guard() {
    let mut w = World::default();
    assert!(w.compile(0, "ln(x)") >= 0);
    assert!(w.derivative(0, -1.).is_nan());
    assert!(w.derivative(0, -2.).is_nan());
    assert!(w.derivative(0, 0.).is_nan());
    near(w.derivative(0, 2.), 0.5);
    near(w.derivative(0, 1e-10), 1e10);
    let plot_d = w.plot(0, &[-4., 4., 4., -4.], 50., true);
    for pair in plot_d.chunks_exact(2) {
        if pair[0].is_finite() && pair[0] <= 0. {
            assert!(!pair[1].is_finite(), "ln'(x) must be undefined at x={}", pair[0]);
        }
    }

    assert!(w.compile(1, "log(2,x)") >= 0);
    assert!(w.derivative(1, -1.).is_nan());
    near(w.derivative(1, 2.), 1. / (2. * 2f64.ln()));

    assert!(w.compile(2, "x/x") >= 0);
    assert!(w.derivative(2, 0.).is_nan());
    near(w.derivative(2, 1.), 0.);

    assert!(w.compile(3, "0*ln(x)") >= 0);
    assert!(w.derivative(3, -1.).is_nan());
    near(w.derivative(3, 2.), 0.);

    assert!(w.compile(4, "x^1.5") >= 0);
    assert!(w.derivative(4, 0.).is_nan());
    near(w.derivative(4, 4.), 3.);

    assert!(w.compile(5, "sqrt(x)") >= 0);
    assert!(w.derivative(5, 0.).is_nan());
    near(w.derivative(5, 4.), 0.25);
}

#[test]
fn audit_04_special_point_derivatives() {
    let mut w = World::default();
    assert!(w.compile(0, "cbrt(x)") >= 0);
    near(w.derivative(0, -8.), 1. / 12.);
    near(w.derivative(0, 8.), 1. / 12.);
    assert!(w.derivative(0, 0.).is_nan());
    let sym_cbrt = w.symbolic_derivative(0, 1);
    assert!(sym_cbrt.contains("cbrt(x)"), "got {sym_cbrt}");

    assert!(w.compile(1, "abs(x^2)") >= 0);
    near(w.derivative(1, 0.), 0.);
    near(w.derivative(1, -2.), -4.);
    near(w.derivative(1, 2.), 4.);

    assert!(w.compile(2, "abs(x^3)") >= 0);
    near(w.derivative(2, 0.), 0.);
    near(w.derivative(2, -2.), -12.);

    assert!(w.compile(3, "abs(sin(x)^2)") >= 0);
    near(w.derivative(3, 0.), 0.);

    assert!(w.compile(4, "abs(x)") >= 0);
    assert!(w.derivative(4, 0.).is_nan());

    assert!(w.compile(5, "abs(x^2-1)") >= 0);
    assert!(w.derivative(5, 1.).is_nan());
    assert!(w.derivative(5, -1.).is_nan());

    assert!(w.compile(6, "nroot(x,3)") >= 0);
    near(w.derivative(6, -8.), 1. / 12.);
    near(w.derivative(6, 8.), 1. / 12.);
}

#[test]
fn audit_08_small_coefficients_and_display() {
    let mut w = World::default();
    assert!(w.compile(0, "1e-13*x^2") >= 0);
    near(w.eval(0, 1e7), 10.);
    near(w.derivative(0, 1e7), 2e-6);
    let sym0 = w.symbolic_derivative(0, 1);
    assert_ne!(sym0, "0", "symbolic derivative of 1e-13*x^2 must not be zero");
    assert!(sym0.contains("2e-13"), "got {sym0}");

    assert!(w.compile(1, "0.000001*x") >= 0);
    let sym1 = w.symbolic_derivative(1, 1);
    assert_ne!(sym1, "0", "symbolic derivative of 0.000001*x must not be zero");
    let parsed: f64 = sym1.parse().unwrap_or_else(|_| panic!("cannot parse {sym1}"));
    near(parsed, 1e-6);

    assert!(w.compile(2, "1e-14*x + 1e-14*x") >= 0);
    let sym2 = w.symbolic_derivative(2, 1);
    let parsed2: f64 = sym2.parse().unwrap_or_else(|_| panic!("cannot parse {sym2}"));
    near(parsed2, 2e-14);
}

#[test]
fn audit_05_quadrature_aliasing_and_convergence() {
    let mut w = World::default();
    assert!(w.compile(0, "cos(256*pi*x)") >= 0);
    assert!(w.integrate(0, 0., 1.).abs() < 1e-9, "got {}", w.integrate(0, 0., 1.));

    assert!(w.compile(1, "sin(128*pi*x)^2") >= 0);
    near(w.integrate(1, 0., 1.), 0.5);

    assert!(w.compile(2, "cos(256*pi*x + 0.37)") >= 0);
    assert!(w.integrate(2, 0., 1.).abs() < 1e-9, "got {}", w.integrate(2, 0., 1.));
    let want_shift = ((256. * std::f64::consts::PI * 0.73 + 0.37).sin()
        - (256. * std::f64::consts::PI * 0.1 + 0.37).sin())
        / (256. * std::f64::consts::PI);
    near(w.integrate(2, 0.1, 0.73), want_shift);

    assert!(w.compile(3, "cos(512*pi*x)") >= 0);
    assert!(w.integrate(3, 0., 1.).abs() < 1e-9, "got {}", w.integrate(3, 0., 1.));

    assert!(w.compile(4, "sin(64*pi*x + 1.1)^2") >= 0);
    near(w.integrate(4, 0., 1.), 0.5);
    let anti = |x: f64| 0.5 * x - (128. * std::f64::consts::PI * x + 2.2).sin() / (256. * std::f64::consts::PI);
    near(w.integrate(4, 0.1, 0.73), anti(0.73) - anti(0.1));

    assert!(w.compile(5, "cbrt(x)") >= 0);
    assert!((w.integrate(5, 0., 1.) - 0.75).abs() < 1e-7, "got {}", w.integrate(5, 0., 1.));

    assert!(w.compile(6, "x^2") >= 0);
    near(w.integrate(6, 0., 1.), 1. / 3.);
    near(w.integrate(6, 1., 0.), -1. / 3.);

    // Poles and divergent integrals must return NaN.
    for (idx, s, a, b) in [
        (7, "1/(x-0.5)", 0., 1.),
        (8, "1/(x-0.3)^2", 0., 1.),
        (9, "1/x", -1., 1.),
    ] {
        assert!(w.compile(idx, s) >= 0);
        assert!(w.integrate(idx, a, b).is_nan(), "{s} on [{a},{b}] should be NaN");
    }

    // Extreme frequency beyond subdivision budget must report non-convergence (NaN).
    assert!(w.compile(10, "cos(100000*pi*x)") >= 0);
    assert!(w.integrate(10, 0., 1.).is_nan(), "expected NaN for unconverged extreme frequency");

    // areaBetween node also uses GK7-15 quadrature.
    assert!(w.compile(11, "0") >= 0);
    assert!(w.compile(12, "x") >= 0);
    assert!(w.define_expr(13, "areaBetween", "0\n1", &[0., 11.], 0));
    assert!(w.define_expr(14, "areaBetween", "0\n1", &[12., 6.], 0));
    let mut data = vec![1., 1., 0.];
    for _ in 0..13 {
        data.extend([1., 0., 0., 0.]);
    }
    data.extend([12., 0., 0., 0., 12., 0., 0., 0.]);
    w.batch(&data);
    assert!(w.metric(13).abs() < 1e-9, "got {}", w.metric(13));
    near(w.metric(14), 1. / 6.);
}

#[test]
fn audit_06_roots_false_positive_and_close_roots() {
    let mut w = World::default();
    for (i, s) in [
        "x^2+1e-13",
        "x^2+0.0000000000001",
        "(x-0.123)^4+1e-13",
        "sin(x)^2+1e-13",
        "cos(x)+1+1e-13",
        "abs(x)+1e-13",
    ]
    .iter()
    .enumerate()
    {
        assert!(w.compile(i, s) >= 0, "{s}");
        assert!(
            w.roots(i, -1., 1., false).is_empty(),
            "{s} must have no real roots, got {:?}",
            w.roots(i, -1., 1., false)
        );
    }

    for (i, s, want) in [
        (6, "x^2", 0.0_f64),
        (7, "(x-0.123)^4", 0.123),
        (8, "sin(x)^2", 0.0),
        (9, "1e-13*x^2", 0.0),
    ] {
        assert!(w.compile(i, s) >= 0, "{s}");
        let r = w.roots(i, -1., 1., false);
        assert_eq!(r.len(), 1, "{s}: got {r:?}");
        assert!((r[0] - want).abs() <= 1e-9, "{s}: got {}, want {want}", r[0]);
    }

    assert!(w.compile(10, "(x-0.0002)*(x-0.0004)") >= 0);
    let r10 = w.roots(10, -1., 1., false);
    assert_eq!(r10.len(), 2, "got {r10:?}");
    near(r10[0], 0.0002);
    near(r10[1], 0.0004);

    assert!(w.compile(11, "(sin(x)-0.0002)*(sin(x)-0.0004)") >= 0);
    let r11 = w.roots(11, -1., 1., false);
    assert_eq!(r11.len(), 2, "got {r11:?}");
    assert!((r11[0] - 0.0002_f64.asin()).abs() <= 1e-9, "got {r11:?}");
    assert!((r11[1] - 0.0004_f64.asin()).abs() <= 1e-9, "got {r11:?}");

    assert!(w.compile(12, "1/(x-0.5)") >= 0);
    assert!(w.roots(12, -1., 1., false).is_empty());

    assert!(w.compile(13, "If(x<0,-1,1)") >= 0);
    assert!(w.roots(13, -1., 1., false).is_empty());

    assert!(w.compile(17, "0*sin(x)") >= 0);
    assert!(w.roots(17, -1., 1., false).is_empty());

    // Tangency intersections must continue to work.
    assert!(w.compile(14, "x^2") >= 0);
    assert!(w.compile(15, "2*x-1") >= 0);
    assert!(w.compile(16, "0") >= 0);
    let t1 = w.solve("cross", 14, 15, 1.01, -1.);
    near(t1[0], 1.);
    near(t1[1], 1.);
    let t2 = w.solve("cross", 14, 16, 0.02, -1.);
    near(t2[0], 0.);
    near(t2[1], 0.);
}

#[test]
fn audit_07_cusp_and_kink_extrema() {
    let mut w = World::default();
    assert!(w.compile(0, "abs(x)") >= 0);
    let e0 = w.roots(0, -1., 1., true);
    assert_eq!(e0.len(), 1, "got {e0:?}");
    near(e0[0], 0.);
    assert!(w.derivative(0, 0.).is_nan(), "cusp slope must remain NaN");

    assert!(w.compile(1, "abs(x-0.3)") >= 0);
    let e1 = w.roots(1, -1., 1., true);
    assert_eq!(e1.len(), 1, "got {e1:?}");
    near(e1[0], 0.3);

    assert!(w.compile(2, "abs(x^2-0.25)") >= 0);
    let e2 = w.roots(2, -1., 1., true);
    assert_eq!(e2.len(), 3, "got {e2:?}");
    near(e2[0], -0.5);
    near(e2[1], 0.);
    near(e2[2], 0.5);

    assert!(w.compile(3, "-abs(x)") >= 0);
    let e3 = w.roots(3, -1., 1., true);
    assert_eq!(e3.len(), 1, "got {e3:?}");
    near(e3[0], 0.);

    assert!(w.compile(4, "cbrt(x^2)") >= 0);
    let e4 = w.roots(4, -1., 1., true);
    assert_eq!(e4.len(), 1, "got {e4:?}");
    near(e4[0], 0.);

    assert!(w.compile(5, "If(x<0,-x,2*x)") >= 0);
    let e5 = w.roots(5, -1., 1., true);
    assert_eq!(e5.len(), 1, "got {e5:?}");
    near(e5[0], 0.);

    // Discontinuities, removable spikes, poles, endpoints, and inflections are not extrema.
    for (i, s) in [
        (6, "If(x<0,-1,2)"),
        (7, "If(x==0,-5,x^2)"),
        (8, "1/x^2"),
        (9, "sqrt(x)"),
        (10, "x^3"),
    ] {
        assert!(w.compile(i, s) >= 0, "{s}");
        let ex = w.roots(i, -1., 1., true);
        assert!(ex.is_empty(), "{s} should have no extrema, got {ex:?}");
    }

    // solve("extreme", ...) handles cusps too.
    let s0 = w.solve("extreme", 0, 0, 0.01, -1.);
    near(s0[0], 0.);
    near(s0[1], 0.);
}

#[test]
fn audit_09_collinear_segment_and_ray_intersections() {
    let seg_cross = |a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64), br: bool| {
        let mut w = World::default();
        w.batch(&[
            1., 1., 0.,
            1., a.0, a.1, 0.,
            1., b.0, b.1, 0.,
            1., c.0, c.1, 0.,
            1., d.0, d.1, 0.,
            2., 0., 1., 0.,
            2., 2., 3., 0.,
        ]);
        w.crossing(4, 5, br)
    };
    // Endpoint-touching x-axis segments (both orders and reversed endpoints).
    for (a, b, c, d) in [
        ((0., 0.), (1., 0.), (1., 0.), (3., 0.)),
        ((1., 0.), (3., 0.), (0., 0.), (1., 0.)),
        ((1., 0.), (0., 0.), (3., 0.), (1., 0.)),
    ] {
        let r = seg_cross(a, b, c, d, false);
        assert_eq!(r[0], 0., "{a:?}-{b:?} vs {c:?}-{d:?}: {r:?}");
        near(r[1], 1.);
        near(r[2], 0.);
        assert_eq!(seg_cross(a, b, c, d, true)[0], 1.);
    }
    // Disjoint collinear segments.
    for (a, b, c, d) in [
        ((0., 0.), (1., 0.), (2., 0.), (3., 0.)),
        ((2., 0.), (3., 0.), (0., 0.), (1., 0.)),
        ((1., 0.), (0., 0.), (3., 0.), (2., 0.)),
    ] {
        assert_eq!(seg_cross(a, b, c, d, false)[0], 1.);
    }
    // Positive-length overlap.
    assert_eq!(seg_cross((0., 0.), (1., 0.), (0.5, 0.), (3., 0.), false)[0], 2.);

    // Slanted collinear segments and large scale.
    let r = seg_cross((1., 2.), (3., 6.), (3., 6.), (5., 10.), false);
    assert_eq!(r[0], 0., "{r:?}");
    near(r[1], 3.);
    near(r[2], 6.);
    assert_eq!(seg_cross((1., 2.), (3., 6.), (4., 8.), (6., 12.), false)[0], 1.);
    assert_eq!(seg_cross((1., 2.), (3., 6.), (2., 4.), (5., 10.), false)[0], 2.);
    let big = seg_cross((1e5, 2e5), (1e5 + 1., 2e5 + 2.), (1e5 + 1., 2e5 + 2.), (1e5 + 3., 2e5 + 6.), false);
    assert_eq!(big[0], 0., "{big:?}");
    near(big[1], 1e5 + 1.);
    near(big[2], 2e5 + 2.);

    // Rays & lines collinear cases.
    let mut w = World::default();
    w.define(4, "ray", &[0., 1.], 2);
    w.define(5, "ray", &[0., 2.], 2);
    w.define(6, "ray", &[1., 3.], 2);
    let data = [
        1., 1., 0.,
        1., 0., 0., 0., // 0: (0,0)
        1., 1., 0., 0., // 1: (1,0)
        1., -1., 0., 0., // 2: (-1,0)
        1., 2., 0., 0., // 3: (2,0)
        12., 0., 0., 0., // 4: ray 0->1 (+x)
        12., 0., 0., 0., // 5: ray 0->-1 (-x)
        12., 0., 0., 0., // 6: ray 1->2 (+x)
        2., 0., 1., 0., // 7: seg [0,1]
        2., 1., 3., 0., // 8: seg [1,2]
        3., 0., 1., 0., // 9: infinite line x-axis
        8., 7., 8., 0., // 10: seg [0,1] x seg [1,2] -> (1,0)
    ];
    w.batch(&data);
    // Opposite rays sharing origin -> (0,0).
    let rr = w.crossing(4, 5, false);
    assert_eq!(rr[0], 0., "{rr:?}");
    near(rr[1], 0.);
    near(rr[2], 0.);
    // Disjoint opposite rays: [1,+inf) and (-inf,0].
    assert_eq!(w.crossing(6, 5, false)[0], 1.);
    // Same-direction overlapping rays: [0,+inf) and [1,+inf).
    assert_eq!(w.crossing(4, 6, false)[0], 2.);
    // Ray [1,+inf) and seg [0,1] touch at (1,0).
    let rs = w.crossing(6, 7, false);
    assert_eq!(rs[0], 0., "{rs:?}");
    near(rs[1], 1.);
    // Ray (-inf,0] and seg [1,2] are disjoint.
    assert_eq!(w.crossing(5, 8, false)[0], 1.);
    // Ray [0,+inf) and seg [1,2] overlap.
    assert_eq!(w.crossing(4, 8, false)[0], 2.);
    // Segment/ray with same infinite line overlap.
    assert_eq!(w.crossing(7, 9, false)[0], 2.);
    assert_eq!(w.crossing(4, 9, false)[0], 2.);

    // Continuity tracking must preserve MULTIPLE (status 2) across repeated batch() updates.
    let mut wc = World::default();
    let mut dc = [
        1., 1., 0.,
        1., 0., 0., 0.,
        1., 2., 0., 0.,
        1., 1., 0., 0.,
        1., 3., 0., 0.,
        2., 0., 1., 0.,
        2., 2., 3., 0.,
        8., 4., 5., 0.,
    ];
    wc.batch(&dc);
    assert_eq!(wc.value(6).row()[0], 2.);
    dc[3 + 3 * 4 + 1] = 4.; // extend second segment so it still overlaps
    wc.batch(&dc);
    assert_eq!(wc.value(6).row()[0], 2.);
}

#[test]
fn real_domain_and_logical_comparisons() {
    let eval = |s| Expr::parse(s).unwrap().eval(-1., [0.; 3]);
    for s in ["cot(π)", "sec(π/2)", "csc(π)", "nroot(9,0)", "nroot(-8,2)", "(-8)^0.5"] {
        assert!(eval(s).is_nan(), "{s}");
    }
    for (s, expected) in [
        ("(-8)^(1/3)", -2.), ("pow(-8,2/3)", 4.), ("nroot(-8,-3)", -0.5),
        ("round(-0.5)", -1.), ("If(sqrt(x)!=1,4,7)", 7.),
    ] {
        near(eval(s), expected);
    }
    let expr = Expr::parse("|x| = 1 || |x| = 2").unwrap();
    let holds = |x| expr.ineq.as_ref().unwrap().holds(x, 0., &[], None, false);
    assert!(holds(-1.) && holds(2.) && !holds(1.5));
}

#[test]
fn symbolic_limits_and_new_rules() {
    for (s, x, expected) in [
        ("log(x,2)", 2., -1./(2.*2f64.ln())),
        ("nroot(x,4)", 16., 1./32.),
        ("nroot(x,2+1)", -8., 1./12.),
        ("nroot(x,2.5)", 1., 0.4),
    ] {
        let expr = Expr::parse(s).unwrap();
        let d = expr.symbolic_d1.as_ref().unwrap();
        near(d.calc(x, 0., &[], None, false), expected);
    }
    let mut w = World::default();
    assert!(w.compile(0, "f(x)=x^4") >= 0);
    assert!(w.compile(1, "f''(x)") >= 0);
    near(w.eval(1, 3.), 108.);
    let poly = Expr::parse("x^24-1").unwrap();
    assert_eq!(poly.tree().extract_poly(&[], None, false).unwrap().len(), 25);
    let mut tree = expr::Tree::VarX;
    for _ in 0..12 {
        tree = expr::Tree::Op(b'*', Box::new(tree.clone()), Box::new(tree));
    }
    assert!(symbolic::differentiate(&tree, false).is_none());
}

#[test]
fn tangent_crossing_off_grid() {
    let mut w = World::default();
    assert!(w.compile(0, "(x-0.2345)^2") >= 0);
    assert!(w.compile(1, "0") >= 0);
    let roots = w.crossings("cross", 0, 1, -2., 3.);
    assert_eq!(roots.len(), 1);
    near(roots[0], 0.2345);
}

#[test]
fn coincident_vertices_recover_and_tangent_circles_have_one_hit() {
    let mut w = World::default();
    assert!(w.define(3, "bisector", &[0., 1., 2.], 3));
    let mut inputs = [
        1., 1., 0.,
        1., 0., 0., 0.,
        1., 0., 0., 0.,
        1., 0., 1., 0.,
        12., 0., 0., 0.,
    ];
    w.batch(&inputs);
    assert!(matches!(w.value(3), Bad(_)));
    inputs[4] = 1.;
    w.batch(&inputs);
    assert!(matches!(w.value(3), Line(_, d, _) if d.valid()));
    let (a, b) = (Circle(P(0., 0.), 2.), Circle(P(3., 0.), 1.));
    assert!(matches!(intersect(a, b, false), Pt(P(2., 0.))));
    assert!(matches!(intersect(a, b, true), Bad(_)));
}

#[test]
fn nested_reference_budget_stops_repeated_substitution() {
    use expr::Tree;
    use std::sync::Arc;
    let mut product = Tree::VarX;
    for _ in 0..6 {
        product = Tree::Op(b'*', Box::new(product.clone()), Box::new(product));
    }
    let composed = Tree::Ref(Arc::new(product.clone()), Box::new(product), 0);
    assert!(symbolic::differentiate(&composed, false).is_none());
}
