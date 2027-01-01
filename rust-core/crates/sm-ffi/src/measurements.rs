//! Bind formula text once. A worker samples a private world, never the live session.
use super::*;
use smapimath_core::{
    dynexpr::{parse_ast, Node as Ast},
    World,
};
use std::sync::mpsc::{sync_channel, Receiver};

#[derive(Clone, Default)]
struct Formulas {
    names: Vec<String>,
    nodes: Vec<usize>,
    params: Vec<String>,
    values: Vec<f64>,
    ast: Vec<Option<Ast>>,
}
impl Formulas {
    fn evaluate(&self, index: usize, metrics: &[f64]) -> f64 {
        self.ast
            .get(index)
            .and_then(Option::as_ref)
            .map_or(f64::NAN, |ast| {
                crate::classroom::value(ast, &self.names, metrics, &self.params, &self.values)
            })
    }
    fn read(&self, w: &World, metrics: &mut Vec<f64>) {
        metrics.clear();
        metrics.extend(self.nodes.iter().map(|&i| w.metric(i)));
    }
}

#[derive(Default)]
pub(super) struct Measurements {
    formulas: Formulas,
    driver: Option<usize>,
    pending: Option<Receiver<Vec<[f64; 3]>>>,
    targets: Vec<[f64; 3]>,
    pub badge: i32,
    metrics: Vec<f64>,
}
impl Measurements {
    pub fn bind(&mut self, req: &J, board: &Board) {
        *self = Self::default();
        let csv = |key| {
            req.get(key)
                .and_then(J::as_str)
                .unwrap_or("")
                .split(',')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>()
        };
        let names = csv("tokenNamesCsv");
        let nodes: Vec<_> = req
            .get("tokenNodeIds")
            .and_then(J::as_array)
            .unwrap_or(&[])
            .iter()
            .filter_map(J::as_i64)
            .map(|i| i as usize)
            .collect();
        if names.len() != nodes.len() || nodes.iter().any(|&i| i >= board.document().nodes.len()) {
            return;
        }
        let ast = req
            .get("expressions")
            .and_then(J::as_array)
            .unwrap_or(&[])
            .iter()
            .take(128)
            .map(|j| {
                j.as_str()
                    .filter(|s| s.len() <= 1024)
                    .and_then(|s| parse_ast(s, &names).ok().map(|a| a.0))
            })
            .collect();
        self.formulas = Formulas {
            names,
            nodes,
            ast,
            params: csv("paramNamesCsv"),
            values: req
                .get("paramVals")
                .and_then(J::as_array)
                .unwrap_or(&[])
                .iter()
                .filter_map(J::as_f64)
                .collect(),
        };
        let Some(driver) = req.get("driverIdx").and_then(J::as_i64).map(|i| i as usize) else {
            return;
        };
        let Some(n) = board
            .document()
            .nodes
            .get(driver)
            .filter(|n| n.kind == "glider")
        else {
            return;
        };
        let host = &board.document().nodes[n.nums[0] as usize];
        if n.nums[1] < 0.
            && !is_circle_kind(&host.kind)
            && !matches!(host.kind.as_str(), "segment" | "arrow" | "arc")
        {
            return;
        }
        self.driver = Some(driver);
        if self.formulas.ast.is_empty() {
            return;
        }
        let document = board.document().clone();
        let formulas = self.formulas.clone();
        let (tx, rx) = sync_channel(1);
        self.pending = Some(rx);
        let _ = std::thread::Builder::new()
            .name("geometry-extrema".into())
            .spawn(move || {
                let Ok(mut world) = document.build() else {
                    return;
                };
                let mut targets = vec![];
                let mut metrics = vec![];
                for (index, ast) in formulas.ast.iter().enumerate() {
                    if ast.is_none() {
                        continue;
                    }
                    let results = smapimath_core::extrema(0., 1., |t| {
                        if !world.sample_glider(driver, t) {
                            return f64::NAN;
                        }
                        formulas.read(&world, &mut metrics);
                        formulas.evaluate(index, &metrics)
                    });
                    for [t, v, sign] in results {
                        targets.push([t, v, sign * (index + 1) as f64])
                    }
                }
                let _ = tx.send(targets);
            });
    }
    pub fn snap(&mut self, i: usize, t: f64) -> f64 {
        self.badge = 0;
        if self.driver != Some(i) {
            return t;
        }
        if let Some(result) = self.pending.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.targets = result;
            self.pending = None;
        }
        if let Some(target) = self
            .targets
            .iter()
            .filter(|e| (e[0] - t).abs() < 0.015)
            .min_by(|a, b| (a[0] - t).abs().total_cmp(&(b[0] - t).abs()))
        {
            self.badge = target[2] as i32;
            target[0]
        } else {
            t
        }
    }
}

/// Layout: current parameter, signed 1-based snapped formula, metrics, formula values.
#[no_mangle]
pub unsafe extern "C" fn sf_math_measurements(h: u64, out: *mut f64, len: usize) -> i32 {
    crate::boundary(Default::default(), || {
        if out.is_null() || !out.is_aligned() {
            return 0;
        }
        access(h, |s| {
            let m = &mut s.measurements;
            let w = s.board.world();
            if len != 2 + m.formulas.nodes.len() + m.formulas.ast.len() {
                return 0;
            }
            let values = std::slice::from_raw_parts_mut(out, len);
            values[0] = m.driver.and_then(|i| w.glider_t(i)).unwrap_or(f64::NAN);
            values[1] = m.badge as f64;
            m.formulas.read(w, &mut m.metrics);
            let (metrics, formulas) = values[2..].split_at_mut(m.metrics.len());
            metrics.copy_from_slice(&m.metrics);
            for (index, value) in formulas.iter_mut().enumerate() {
                *value = m.formulas.evaluate(index, metrics)
            }
            1
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metric_minimum_snaps_and_releases() {
        let nodes = vec![
            Node::basic(1, 0., 0., 0.),
            Node::basic(1, 4., 0., 0.),
            Node::new("segment", vec![0., 1.]),
            Node::new("glider", vec![2., -1., 0.2]),
            Node::basic(1, 1.5, 2., 0.),
            Node::new("distance", vec![3., 4.]),
        ];
        let mut board = Board::default();
        board
            .replace(Document {
                ids: (0..nodes.len()).map(|i| format!("n{i}")).collect(),
                nodes,
                ..Default::default()
            })
            .unwrap();
        let mut m = Measurements::default();
        let req =
            parse(r#"{"driverIdx":3,"tokenNamesCsv":"d","tokenNodeIds":[5],"expressions":["d"]}"#)
                .unwrap();
        m.bind(&req, &board);
        m.targets = m
            .pending
            .take()
            .unwrap()
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert!((m.snap(3, 0.38) - 0.375).abs() < 1e-5);
        assert_eq!(m.badge, -1);
        assert_eq!(m.snap(3, 0.4), 0.4);
        assert_eq!(m.badge, 0);
        assert_eq!(board.world().glider_t(3), Some(0.2));
    }
}
