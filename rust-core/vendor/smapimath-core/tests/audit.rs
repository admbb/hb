use smapimath_core::{
    board::{Board, Document, Node},
    dynexpr, World,
};

#[test]
fn curve_geometry_order() {
    for (names, ok) in [(["P", "A"], false), (["A", "P"], true), (["P", "B"], false)] {
        let a = Node::new("point", vec![3., 4.]);
        let p = Node::new("curvePoint", vec![1., 2.]);
        let mut d = Document {
            nodes: if names[0] == "P" {
                vec![p, a]
            } else {
                vec![a, p]
            },
            ..Document::default()
        };
        d.ids = vec!["p1".into(), "p2".into()];
        d.functions = vec!["c1".into(), "c2".into()];
        d.names = Some((
            names.iter().map(|s| s.to_string()).collect(),
            vec!["f".into(), "g".into()],
        ));
        d.curves = vec![
            if names[1] == "B" {
                "f(x)=x+y(P)"
            } else {
                "f(x)=x+y(A)"
            }
            .into(),
            "g(x)=f(x)+1".into(),
        ];
        let mut b = Board::default();
        assert_eq!(b.replace(d).is_ok(), ok);
        if ok {
            assert_eq!(b.value(1)[2], 7.);
            b.update_point_coords(0, 3., 8.).unwrap();
            assert_eq!(b.value(1)[2], 11.);
            b.history(false).unwrap();
            assert_eq!(b.value(1)[2], 7.);
            b.history(true).unwrap();
            let mut fresh = Board::default();
            fresh.replace(b.document().clone()).unwrap();
            assert_eq!(fresh.value(1)[2], 11.);
            assert_eq!(b.value(1)[2], 11.);
        }
    }
}
#[test]
fn recompile_chain() {
    let mut w = World::default();
    w.compile(0, "f(x)=x^2");
    w.compile(1, "g(x)=f(x)+1");
    w.compile(2, "h(x)=g(x)*2");
    for (s, v) in [("f(x)=x^3", 18.), ("f(x)=", f64::NAN), ("f(x)=x", 6.)] {
        w.compile(0, s);
        assert!(w.eval(2, 2.) == v || v.is_nan() && w.eval(2, 2.).is_nan());
    }
}
#[test]
fn disable_chain() {
    let mut w = World::default();
    let mut data = [1., 1., 0., 1., 0., 0., 0., 1., 2., 0., 0., 2., 0., 1., 0.];
    w.batch(&data);
    data[3] = 0.;
    assert_eq!(w.batch(&data).len(), 12);
    assert!(w.metric(2).is_nan());
    assert!(w.batch(&data).is_empty());
    data[3] = 1.;
    w.batch(&data);
    assert_eq!(w.metric(2), 2.);
}
#[test]
fn dynamic_division() {
    assert_eq!(dynexpr::eval_dyn_expr("1/0.000001", "", &[], "", &[]), 1e6);
}
#[test]
fn sweep_evidence() {
    let mut w = World::default();
    w.compile(0, "x");
    w.batch(&[1., 1., 0., 10., 0., 0., 0.]);
    for s in ["0.000005*P", "P/P", "P-P"] {
        let out = w.sweep_dyn_exprs(0, 16, s, "P", &[0], "", &[], "");
        assert!(
            out.contains("\"invariant\":false")
                && out.contains("\"validRatio\"")
                && out.contains("\"spread\""),
            "{out}"
        );
    }
}

#[test]
fn resolved_scale_and_boundary() {
    let mut w = World::default();
    w.compile(0, "x*(x-1e-12)");
    assert_eq!(w.roots(0, -1., 1., false), vec![0., 1e-12]);
    w.compile(0, "x+1e-12");
    assert!(w.roots(0, 0., 1., false).is_empty());
    w.compile(0, "1e-200*x^2+1e-200");
    assert!(w.roots(0, -1., 1., false).is_empty());
}

#[test]
fn coefficient_roundtrip() {
    let mut w = World::default();
    w.compile(0, "1.00000000000001*x");
    assert_eq!(
        w.symbolic_derivative(0, 1).parse::<f64>().unwrap(),
        1.00000000000001
    );
    w.compile(0, "f(x)=cbrt(x)");
    w.compile(1, "g(x)=f'(x)");
    assert!(w.eval(1, 0.).is_nan());
}

#[test]
fn attach_reorders_curve_parents() {
    let d = Document {
        nodes: vec![
            Node::new("point", vec![0., 0.]),
            Node::new("point", vec![3., 4.]),
        ],
        names: Some((vec!["P".into(), "A".into()], vec!["f".into()])),
        ids: vec!["p".into(), "a".into()],
        curves: vec!["f(x)=x+y(A)".into()],
        functions: vec!["c1".into()],
        ..Document::default()
    };
    let mut b = Board::default();
    b.replace(d).unwrap();
    b.attach_point(0, 2., 6., 0.1).unwrap();
    assert_eq!(b.document().ids, ["a", "p"]);
    assert!((b.value(1)[2] - 6.).abs() < 1e-6);
}

#[test]
fn batch_refuses_forward_geometry() {
    let mut w = World::default();
    w.set_node_meta("P,A", "curvePoint,point");
    w.compile(0, "f(x)=x+y(A)");
    let data = [1., 1., 0., 10., 0., 2., 0., 1., 3., 4., 0.];
    assert!(w.batch(&data).is_empty());
}

#[test]
fn shifted_quadratic_vertex() {
    let mut w = World::default();
    for v in ["0.3", "0.7", "0.123", "0.01"] {
        w.compile(0, &format!("(x-{v})^2"));
        assert_eq!(w.roots(0, -1., 1., false), vec![v.parse::<f64>().unwrap()]);
        w.compile(0, &format!("(x-{v})^2+1e-20"));
        assert!(w.roots(0, -1., 1., false).is_empty());
    }
}

#[test]
fn resolved_collinear_gap() {
    let mut w = World::default();
    for (x, status) in [(1. + 1e-12, 1.), (1. - 1e-12, 2.)] {
        w.batch(&[
            1., 1., 0., 1., 0., 0., 0., 1., 1., 0., 0., 1., x, 0., 0., 1., 2., 0., 0., 2., 0., 1.,
            0., 2., 2., 3., 0.,
        ]);
        assert_eq!(w.crossing(4, 5, false)[0], status);
    }
}
