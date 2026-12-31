use smapimath_core::{
    board::{Board, Document, Node},
    World,
};

fn scene(nodes: Vec<[f64; 4]>) -> Board {
    let mut b = Board::default();
    b.replace(Document {
        ids: (0..nodes.len()).map(|i| i.to_string()).collect(),
        nodes: nodes
            .into_iter()
            .map(|r| Node::basic(r[0] as usize, r[1], r[2], r[3]))
            .collect(),
        ..Default::default()
    })
    .unwrap();
    b
}
fn close(x: f64, y: f64) {
    assert!((x - y).abs() < 1e-6, "{x} != {y}")
}
#[test]
fn a05_line_then_ray() {
    for k in [3., 14.] {
        let b = scene(vec![
            [1., 0., 0., 0.],
            [1., 2., 2., 0.],
            [k, 0., 1., 0.],
            [11., 0., 2f64.sqrt(), 0.],
            [8., 2., 3., 0.],
            [8., 2., 3., 1.],
        ]);
        let mut xy: Vec<_> = (4..6).map(|i| b.value(i)).filter(|q| q[0] == 0.).collect();
        xy.sort_by(|a, b| a[1].total_cmp(&b[1]));
        let expected: &[f64] = if k == 3. { &[-1., 1.] } else { &[1.] };
        assert_eq!(xy.len(), expected.len());
        for (q, x) in xy.iter().zip(expected) {
            close(q[1], *x);
            close(q[2], *x);
        }
    }
}
#[test]
fn a06_segment_and_coincident() {
    let b = scene(vec![
        [1., 0., 0., 0.],
        [1., 1., 0., 0.],
        [2., 0., 1., 0.],
        [1., 2., 0., 0.],
        [1., 2., 1., 0.],
        [3., 3., 4., 0.],
        [8., 2., 5., 0.],
        [3., 0., 1., 0.],
        [3., 1., 3., 0.],
        [8., 7., 8., 0.],
    ]);
    assert_ne!(b.value(6)[0], 0.);
    assert_ne!(b.value(9)[0], 0.);
}
#[test]
fn a08_quadratic() {
    let mut w = World::default();
    assert!(w.compile(0, "x^2-4x+3") >= 0);
    let roots = w.roots(0, -2., 6., false);
    assert_eq!(roots.len(), 2);
    close(roots[0], 1.);
    close(roots[1], 3.);
    let extrema = w.roots(0, -2., 6., true);
    assert_eq!(extrema.len(), 1);
    close(extrema[0], 2.);
    close(w.eval(0, extrema[0]), -1.);
    for x in [-2., 0., 1., 3.] {
        close(w.derivative(0, x), 2. * x - 4.);
    }
    close(w.eval(0, 1.) - w.derivative(0, 1.), 2.);
}
#[test]
fn a09_signed_and_geometric() {
    let mut w = World::default();
    assert!(w.compile(0, "x^2-1") >= 0);
    assert!(w.compile(1, "abs(x^2-1)") >= 0);
    close(w.integrate(0, 0., 2.), 2. / 3.);
    close(w.integrate(0, 2., 0.), -2. / 3.);
    close(w.integrate(1, 0., 2.), 2.);
}
#[test]
fn a10_nonsmooth() {
    let mut w = World::default();
    assert!(w.compile(0, "abs(x)") >= 0);
    assert!(w.compile(1, "1/x") >= 0);
    assert!(!w.derivative(0, 0.).is_finite());
    assert!(!w.integrate(1, -1., 1.).is_finite());
}
