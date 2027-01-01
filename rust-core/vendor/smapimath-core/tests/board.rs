use smapimath_core::board::*;

fn check(b: &Board, i: usize, x: f64, y: f64) {
    let v = b.value(i);
    assert!((v[1] - x).hypot(v[2] - y) < 1e-7, "node {i}: {v:?} != ({x},{y})");
}

#[test]
fn a01_segment() {
    let mut b = Board::default();
    b.construct(2, [0., 0., 4., 0.], 0.1).unwrap();
    b.construct(1, [1., 0.02, 0., 0.], 0.1).unwrap();
    assert_eq!(b.document().nodes[3].kind, "glider");
    assert_eq!(b.document().nodes[3].nums, vec![2., -1., 0.25]);
    b.move_point(1, 8., 4., 0.1, false).unwrap();
    let mut c = Board::default();
    c.replace(b.document().clone()).unwrap();
    check(&c, 3, 2., 1.);
}

#[test]
fn a02_circle() {
    let mut b = Board::default();
    b.replace(Document {
        nodes: vec![Node::basic(1, 0., 0., 0.), Node::basic(11, 0., 2., 0.)],
        ids: vec!["a".into(), "c".into()],
        ..Default::default()
    })
    .unwrap();
    b.construct(1, [0., 2., 0., 0.], 0.1).unwrap();
    b.move_point(0, 3., 1., 0.1, false).unwrap();
    check(&b, 2, 3., 3.);
    b.move_point(2, 0., 0., 0.1, true).unwrap();
    b.move_point(0, 0., 0., 0.1, false).unwrap();
    check(&b, 2, 3., 3.);
    b.history(false).unwrap();
    b.history(false).unwrap();
    assert_eq!(b.document().nodes[2].kind, "glider");
}

#[test]
fn a03_branches() {
    let mut b = Board::default();
    b.curve(None, "y=x²").unwrap();
    b.curve(None, "y=1").unwrap();
    for x in [-1., 1.] {
        b.construct(1, [x, 1., 0., 0.], 0.15).unwrap();
    }
    for s in ["y=0", "y=-1", "y=1"] {
        b.curve(Some(1), s).unwrap();
        for i in 0..2 {
            match s {
                "y=0" => check(&b, i, 0., 0.),
                "y=-1" => assert_ne!(b.value(i)[0], 0.),
                _ => check(&b, i, i as f64 * 2. - 1., 1.),
            }
        }
    }
}

#[test]
fn a04_tangent() {
    let mut b = Board::default();
    b.curve(None, "x^2").unwrap();
    b.curve(None, "2x-1").unwrap();
    b.construct(1, [1.01, 1., 0., 0.], 0.2).unwrap();
    assert_eq!(b.document().nodes[0].kind, "cross");
    check(&b, 0, 1., 1.);
}

#[test]
fn a16_reuse() {
    let mut b = Board::default();
    b.curve(None, "x^2").unwrap();
    b.construct(1, [0., 0., 0., 0.], 0.1).unwrap();
    for scale in [15., 60., 480.] {
        assert_eq!(b.snap(7. / scale, 0., 9. / scale).0[0], 0.);
        assert_ne!(b.snap(11. / scale, 0., 9. / scale).0[0], 0.);
    }
}

#[test]
fn transaction() {
    let mut b = Board::default();
    b.curve(None, "x^2").unwrap();
    let prev = b.document().clone();
    assert!(b.curve(Some(0), "x+(").is_err());
    assert_eq!(&prev, b.document());
    b.history(false).unwrap();
    b.history(true).unwrap();
    assert_eq!(&prev, b.document());
}

#[test]
fn a17_single_drag_history() {
    let mut b = Board::default();
    b.construct(2, [0., 0., 4., 0.], 0.1).unwrap();
    b.construct(1, [1., 0., 0., 0.], 0.1).unwrap();
    let before = b.document().clone();
    b.begin_drag(4., 0., 0.1).unwrap();
    for i in 1..=100 {
        let t = i as f64 / 100.;
        b.preview_drag(4. + 4. * t, 4. * t, 0.1).unwrap();
        check(&b, 3, 1. + t, t);
    }
    assert_eq!(&before, b.document());
    b.end_drag(true).unwrap();
    b.history(false).unwrap();
    assert_eq!(&before, b.document());
    b.history(true).unwrap();
    check(&b, 3, 2., 1.);
    b.begin_drag(8., 4., 0.1).unwrap();
    b.preview_drag(0., 0., 0.1).unwrap();
    assert_ne!(b.value(3)[0], 0.);
    b.end_drag(false).unwrap();
    check(&b, 3, 2., 1.);
}

#[test]
fn ray_and_perpendicular_bisector() {
    let mut b = Board::default();
    b.construct(14, [0., 0., 4., 0.], 0.1).unwrap();
    assert_eq!(b.snap(-1., 0., 0.1).0[0], 1.);
    assert_eq!(b.snap(5., 0., 0.1).0[0], 9.);
    b.construct(15, [0., 0., 4., 0.], 0.1).unwrap();
    assert_eq!(b.snap(2., 2., 0.1).0[0], 9.);
    b.construct(1, [2., 0., 0., 0.], 0.1).unwrap();
    check(&b, 4, 2., 0.);
    b.move_point(1, 8., 4., 0.1, false).unwrap();
    check(&b, 4, 4., 2.);
}

#[test]
fn dynamic_analysis() {
    let mut b = Board::default();
    b.curve(None, "x^2-4x+3").unwrap();
    for op in [16, 17] {
        b.analyze(0, op, -2., 6.).unwrap();
    }
    b.analyze(0, 18, 1., 0.).unwrap();
    b.analyze(0, 19, 0., 2.).unwrap();
    check(&b, 0, 1., 0.);
    check(&b, 1, 3., 0.);
    check(&b, 2, 2., -1.);
    assert!((b.world().metric(3) + 2.).abs() < 1e-8);
    assert!((b.world().metric(4) - 2. / 3.).abs() < 1e-8);
    b.curve(Some(0), "x^2+1").unwrap();
    assert_ne!(b.value(0)[0], 0.);
    assert!((b.world().metric(4) - 14. / 3.).abs() < 1e-8);
    b.history(false).unwrap();
    check(&b, 2, 2., -1.);
    b.curve(Some(0), "1/x").unwrap();
    assert!(b.analyze(0, 19, -1., 1.).is_err());
}

#[test]
fn slider_updates_dependencies_once() {
    let mut b = Board::default();
    let mut d = Document::default();
    d.params.insert("a".into(), 1.75);
    d.ranges.insert("a".into(), [-3., 5., 0.25]);
    b.replace(d).unwrap();
    b.curve(None, "y=a*x^2").unwrap();
    assert_eq!(b.sliders(), ["a"]);
    b.construct(1, [2., 7., 0., 0.], 0.1).unwrap();
    b.begin_slider(0).unwrap();
    for _ in 0..100 {
        b.slide(1.98).unwrap();
    }
    check(&b, 0, 2., 8.);
    assert_eq!(b.document().params["a"], 1.75);
    b.end_slider(true).unwrap();
    b.history(false).unwrap();
    check(&b, 0, 2., 7.);
    b.history(true).unwrap();
    b.begin_slider(0).unwrap();
    assert_eq!(b.slide(-5.).unwrap(), -3.);
    b.end_slider(false).unwrap();
    check(&b, 0, 2., 8.);
    b.begin_drag(2., 8., 0.1).unwrap();
    b.preview_drag(1., 2., 0.2).unwrap();
    b.end_drag(true).unwrap();
    check(&b, 0, 1., 2.);
}

#[test]
fn slider_playback() {
    let mut b = Board::default();
    b.curve(None, "a*x^2").unwrap();
    b.configure_slider(0, [-3., 5., 0.25], 1.75).unwrap();
    b.set_curve_style(0, "#dc2626", 2).unwrap();
    b.begin_slider(0).unwrap();
    assert_eq!(b.animate_slider(0.1875).unwrap(), 2.);
    assert_eq!(b.animate_slider(2.4375).unwrap(), 5.);
    assert_eq!(b.animate_slider(3.1875).unwrap(), 4.);
    b.end_slider(true).unwrap();
    b.history(false).unwrap();
    assert_eq!(b.world().eval(0, 2.), 7.);
    assert!(b.configure_slider(0, [1., 0., 0.25], 1.).is_err());
    assert!(b.set_curve_style(0, "#xxxxxx", 3).is_err());
}

#[test]
fn a18_orbit() {
    let mut b = Board::default();
    b.replace(Document {
        nodes: vec![
            Node::basic(1, 0., 0., 0.),
            Node::basic(1, 2., 0., 0.),
            Node::basic(4, 0., 1., 0.),
            Node::basic(9, 2., -1., 0.),
            Node::basic(5, 1., 3., 0.),
        ],
        ids: (0..5).map(|i| format!("n{i}")).collect(),
        ..Default::default()
    })
    .unwrap();
    b.add_locus(4, 3).unwrap();
    assert!(b.add_locus(4, 3).is_err());
    for r in [1., 2.] {
        b.move_point(1, 2. * r, 0., 0.1, false).unwrap();
        assert_eq!(b.locus_samples(5).len(), 322);
        assert!(b
            .locus_samples(5)
            .chunks_exact(2)
            .all(|p| ((p[0] - r).hypot(p[1]) - r).abs() < 1e-12));
    }
    for commit in [false, true] {
        b.begin_orbit(3).unwrap();
        assert_eq!(b.orbit(7.5).unwrap(), (3, 1.25));
        check(&b, 4, 2., 2.);
        b.end_drag(commit).unwrap();
        if commit {
            b.history(false).unwrap()
        }
        check(&b, 4, 4., 0.);
    }
}

#[test]
fn derivative_overlay_and_id_collision() {
    let mut b = Board::default();
    b.curve(None, "y=x^2").unwrap();
    b.analyze(0, 21, 0., 0.).unwrap();
    assert_eq!(b.document().nodes, vec![Node::basic(21, 0., 0., 0.)]);
    assert_eq!(b.point_at(0., 0., 0.1), None);
    assert!(b.analyze(0, 21, 0., 0.).is_err());
    let mut bad = b.document().clone();
    bad.ids[0] = bad.functions[0].clone();
    assert!(b.replace(bad).is_err());
    for k in [1., 2.] {
        b.curve(Some(0), &format!("y={k}*x^2")).unwrap();
        let line = b.world().plot(0, &[-4., 4., 4., -4.], 60., true);
        assert!(line.len() > 4);
        for q in line.chunks_exact(2) {
            assert!((q[1] - 2. * k * q[0]).abs() < 1e-6)
        }
    }
}

#[test]
fn dock_tools_and_display() {
    let mut b = Board::default();
    b.set_grid_scale(1., 0.15);
    b.toggle_display(1).unwrap();
    b.construct(3, [0.08, 0.11, 3., 0.], 0.2).unwrap();
    check(&b, 0, 0., 0.);
    b.construct(6, [1., 0., 0., 2.], 0.2).unwrap();
    b.construct(7, [1., 0., 2., 1.], 0.2).unwrap();
    b.construct(8, [2., 2., 0., 0.], 0.2).unwrap();
    check(&b, 7, 2., 2.);
    b.move_point(3, 1., 3., 0.2, false).unwrap();
    check(&b, 7, 2., 3.);
    b.toggle_display(2).unwrap();
    assert!(b.document().hide_axes);
    b.history(false).unwrap();
    assert!(!b.document().hide_axes);
}

#[test]
fn a11_a12_a13_curves_and_cycle_rejection() {
    let mut b = Board::default();
    let v = [-6., 4., 6., -4.];
    // A11: implicit circle, parametric ellipse, polar rose
    b.curve(None, "x^2+y^2=9").unwrap();
    b.curve(None, "Curve(2cos(t),sin(t),t,0,2π)").unwrap();
    b.curve(None, "Polar(2cos(3t),0,2π)").unwrap();
    assert_eq!(b.world().metadata(0)[0], 3.);
    assert_eq!(b.world().metadata(1)[0], 1.);
    assert_eq!(b.world().metadata(2)[0], 2.);
    assert!(!b.world().plot(0, &v, 60., false).is_empty());
    assert!(!b.world().plot(1, &v, 60., false).is_empty());
    assert!(!b.world().plot(2, &v, 60., false).is_empty());
    // A13: inequalities
    b.curve(None, "x^2+y^2<=4").unwrap();
    b.curve(None, "x+y>0").unwrap();
    assert_eq!(b.world().metadata(3)[0], 4.);
    assert!(!b.world().curve_strict(3));
    assert!(b.world().curve_strict(4));
    assert!(!b.world().fill_region(3, &v, 60.).is_empty());
    assert!(!b.world().fill_region(4, &v, 60.).is_empty());
    // A12: dependent functions + cycle rejection
    let mut c = Board::default();
    c.curve(None, "f(x)=x^2").unwrap();
    c.curve(None, "g(x)=f(x)+1").unwrap();
    assert_eq!(c.world().eval(1, 2.), 5.);
    let prev = c.document().clone();
    assert!(c.curve(Some(0), "f(x)=g(x)").is_err());
    assert_eq!(c.document(), &prev);
}

#[test]
fn a14_a17_and_all_tool_families() {
    let mut b = Board::default();
    let v = [-6., 4., 6., -4.];
    // A14: bisector of +x, O, +y -> direction (1, 1); rotate (2, 1) around O by 90° -> (-1, 2)
    b.construct_tool(
        "bisector",
        &[Pick::World(2., 0.), Pick::World(0., 0.), Pick::World(0., 2.)],
        0.,
        "",
        &[],
        0.1,
        v,
    )
    .unwrap();
    let eq = b.world().equation(3);
    assert!((eq[1] + eq[2]).abs() < 1e-9);
    b.construct_tool(
        "rotateTool",
        &[Pick::World(2., 1.), Pick::Node(1)],
        90.,
        "",
        &[],
        0.1,
        v,
    )
    .unwrap();
    check(&b, 5, -1., 2.);
    // A17: regular pentagon is a single atomic undo step
    let before = b.document().nodes.len();
    b.construct_tool(
        "regular",
        &[Pick::World(0., 0.), Pick::World(2., 0.)],
        5.,
        "",
        &[],
        0.1,
        v,
    )
    .unwrap();
    assert_eq!(b.document().nodes.last().unwrap().kind, "poly5");
    b.history(false).unwrap();
    assert_eq!(b.document().nodes.len(), before);
    // Conics, arcs, compass, incircle, circumcircle, measure, transform, text, pen
    let mut c = Board::default();
    c.construct_tool(
        "polygon",
        &[Pick::World(-3., -1.), Pick::World(3., -1.), Pick::World(0., 3.)],
        0.,
        "",
        &[],
        0.1,
        v,
    )
    .unwrap();
    c.construct_tool("incircle", &[Pick::Node(0), Pick::Node(1), Pick::Node(2)], 0., "", &[], 0.1, v)
        .unwrap();
    c.construct_tool("circumcircle", &[Pick::Node(0), Pick::Node(1), Pick::Node(2)], 0., "", &[], 0.1, v)
        .unwrap();
    c.construct_tool("centerPoint", &[Pick::Node(4)], 0., "", &[], 0.1, v).unwrap();
    c.construct_tool("measureArea", &[Pick::Node(3)], 0., "", &[], 0.1, v).unwrap();
    assert!((c.world().metric(7) - 12.).abs() < 1e-6);
    c.construct_tool("angle", &[Pick::Node(1), Pick::Node(0), Pick::Node(2)], 0., "", &[], 0.1, v)
        .unwrap();
    c.construct_tool("distance", &[Pick::Node(0), Pick::Node(1)], 0., "", &[], 0.1, v).unwrap();
    assert!((c.world().metric(9) - 6.).abs() < 1e-6);
    c.construct_tool("ellipse", &[Pick::World(-2., 0.), Pick::World(2., 0.), Pick::World(0., 1.5)], 0., "", &[], 0.1, v)
        .unwrap();
    c.construct_tool("noteText", &[Pick::World(1., 2.)], 0., "标注", &[], 0.1, v).unwrap();
    c.construct_tool("pen", &[], 0., "", &[[0., 0.], [1., 1.], [2., 0.5]], 0.1, v).unwrap();
    c.construct_tool("arrow", &[Pick::Node(0), Pick::Node(2)], 0., "", &[], 0.1, v).unwrap();
    let arrow_idx = c.document().nodes.len() - 1;
    c.construct_tool("vectorFrom", &[Pick::Node(arrow_idx), Pick::Node(1)], 0., "", &[], 0.1, v).unwrap();
    c.construct_tool("circleRadius", &[Pick::Node(0)], 1.5, "", &[], 0.1, v).unwrap();
    let circle_idx = c.document().nodes.len() - 1;
    c.construct_tool("fixedSegment", &[Pick::Node(1)], 2., "", &[], 0.1, v).unwrap();
    c.construct_tool("fixedAngle", &[Pick::Node(1), Pick::Node(0)], 45., "", &[], 0.1, v).unwrap();
    c.construct_tool("mirrorPoint", &[Pick::Node(2), Pick::Node(0)], 0., "", &[], 0.1, v).unwrap();
    c.construct_tool("scaleTool", &[Pick::Node(2), Pick::Node(0)], 2., "", &[], 0.1, v).unwrap();
    c.construct_tool("contact", &[Pick::World(0., 5.), Pick::Node(circle_idx)], 0., "", &[], 0.1, v).unwrap();
    let ext_pt = c.document().nodes.iter().position(|n| n.kind == "point" && n.nums == vec![0., 5.]).unwrap();
    c.construct_tool("polarLine", &[Pick::Node(ext_pt), Pick::Node(circle_idx)], 0., "", &[], 0.1, v).unwrap();
    c.construct_tool("inverse", &[Pick::Node(ext_pt), Pick::Node(circle_idx)], 0., "", &[], 0.1, v).unwrap();
    c.construct_tool("chain", &[Pick::Node(0), Pick::Node(1), Pick::Node(2)], 0., "", &[], 0.1, v).unwrap();
    c.construct_tool("fit", &[Pick::Node(0), Pick::Node(1), Pick::Node(2)], 0., "", &[], 0.1, v).unwrap();
    assert_eq!(c.document().nodes.last().unwrap().kind, "fit3");
    // Delete node 0 cascades to dependent objects cleanly
    let count_before = c.document().nodes.len();
    c.delete_object(Target::Node(0)).unwrap();
    assert!(c.document().nodes.len() < count_before);
    c.history(false).unwrap();
    assert_eq!(c.document().nodes.len(), count_before);
    // Style, label mode, rename, angle unit toggle
    c.update_style("n3", Some("#7c3aed"), Some(4), Some(false), None, Some(2), Some(0.25))
        .unwrap();
    c.set_label_mode("n0", 3).unwrap();
    c.rename_object(Target::Node(0), "P1").unwrap();
    c.toggle_angle_unit().unwrap();
    assert_eq!(c.document().angle_deg, Some(true));
}

#[test]
fn attach_point_reorders_and_preserves_geometry() {
    let mut b = Board::default();
    let v = [-6., 4., 6., -4.];
    b.construct_tool("point", &[Pick::World(1., 0.1)], 0., "", &[], 0.2, v).unwrap();
    b.construct_tool("segment", &[Pick::World(0., 0.), Pick::World(4., 0.)], 0., "", &[], 0.2, v)
        .unwrap();
    b.attach_point(0, 1., 0., 0.3).unwrap();
    assert!(b.document().nodes.iter().any(|n| n.kind == "glider"));
    b.history(false).unwrap();
    assert_eq!(b.document().nodes[0].kind, "point");
}

#[test]
fn audit_01_board_recovery_preserves_scene_and_undo() {
    let mut b = Board::default();
    b.curve(None, "x^2").unwrap();
    b.construct(1, [2., 4., 0., 0.], 0.1).unwrap();
    let prev = b.document().clone();
    let prev_val = b.value(0);
    assert!(b.can_undo());

    for bad in ["x＋1", "数学", "x²+（1）"] {
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| b.curve(None, bad)));
        assert!(matches!(res, Ok(Err(_))), "expected Err without panic for {bad}");
        assert_eq!(b.document(), &prev);
        assert_eq!(b.value(0).map(f64::to_bits), prev_val.map(f64::to_bits));
        assert!(b.can_undo());
    }

    // Subsequent valid edit must succeed.
    b.curve(Some(0), "x^2+1").unwrap();
    assert!((b.world().eval(0, 2.) - 5.).abs() < 1e-12);
    assert!(b.can_undo());
}

#[test]
fn audit_07_board_cusp_extremum_node() {
    let mut b = Board::default();
    b.curve(None, "abs(x)").unwrap();
    b.analyze(0, 17, -1., 1.).unwrap();
    check(&b, 0, 0., 0.);
}

#[test]
fn board_forwards_continuity_tracking_to_world() {
    let mut board = Board::default();
    board.set_continuity_tracking(false);
    assert!(!board.world().continuity_tracking());
    board.set_continuity_tracking(true);
    assert!(board.world().continuity_tracking());
}

#[test]
fn teaching_pairs_follow_their_parents() {
    let mut b=Board::default();
    let nodes=vec![
        Node::basic(1,0.,0.,0.),Node::basic(1,4.,0.,0.),Node::basic(1,1.,2.,0.),
        Node::new("segment",vec![0.,1.]),Node::new("line",vec![0.,2.]),
        Node::new("poly3",vec![0.,1.,2.]),Node::new("circleRadius",vec![0.,1.]),
        Node::new("circleRadius",vec![1.,1.])
    ];
    b.replace(Document{ids:(0..nodes.len()).map(|i|format!("id{i}")).collect(),nodes,..Default::default()}).unwrap();
    for (tool,a,c) in [("pointDistance",2,3),("diameter",0,1),("centerJoin",2,6),("centerPair",6,7),
        ("lineBisector",3,4),("lineAngle",3,4),("tangents",6,7),("fold",5,3)]{
        let before=b.document().nodes.len();
        b.construct_tool(tool,&[Pick::Node(a),Pick::Node(c)],0.,"",&[],0.1,[-6.,4.,6.,-4.]).unwrap();
        let last=b.document().nodes.len()-1;
        for i in before..=last { assert_eq!(b.value(i)[0],0.,"{tool} {i}"); }
        match tool {
            "pointDistance"=>assert_eq!(b.world().metric(last),2.),
            "diameter"=>assert_eq!(b.value(last)[3],2.),
            "lineAngle"=>assert!((b.world().metric(last)-2f64.atan().to_degrees()).abs()<1e-9),
            "tangents"=>assert_eq!(last+1-before,4),
            "fold"=>{
                check(&b,last-1,1.,2.);
                assert!(b.set_fold(last,90.));
                assert!(b.value(last-1)[2].abs()>0.01);
                assert!(b.set_fold(last,180.));
                check(&b,last-1,1.,-2.);
                b.move_point(2,2.,3.,0.1,false).unwrap();
                check(&b,last-1,2.,-3.);
                assert!(!b.set_fold(last,181.));
            }
            _=>()
        }
    }
}

#[test]
fn marks_scale_and_compass_visibility(){
    let mut b=Board::default();
    b.construct(2,[0.,0.,4.,0.],0.1).unwrap();
    b.construct_tool("normalBisector",&[Pick::Node(0),Pick::Node(1)],0.,"",&[],0.1,[-6.,4.,6.,-4.]).unwrap();
    for z in [20.,100.] {
        let marks=b.construction_marks(3,z);
        assert!(marks.iter().any(|m|m.auxiliary));
        for m in marks.iter().filter(|m|!m.auxiliary) {
            let [x,y,u,v]=m.ends;
            assert!(((u-x).hypot(v-y)*z-11.).abs()<1e-8);
        }
    }
    let mut d=b.document().clone();
    d.auto_mark=false;
    d.compass_mode=2;
    b.replace(d).unwrap();
    assert!(b.construction_marks(3,62.).is_empty());
}
