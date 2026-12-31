use super::symbolic;
use std::f64::consts::{PI, TAU};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq)]
struct V3(f64, f64, f64);

impl V3 {
    fn add(self, b: V3) -> V3 {
        V3(self.0 + b.0, self.1 + b.1, self.2 + b.2)
    }
    fn sub(self, b: V3) -> V3 {
        V3(self.0 - b.0, self.1 - b.1, self.2 - b.2)
    }
    fn scale(self, k: f64) -> V3 {
        V3(self.0 * k, self.1 * k, self.2 * k)
    }
    fn dot(self, b: V3) -> f64 {
        self.0 * b.0 + self.1 * b.1 + self.2 * b.2
    }
    fn cross(self, b: V3) -> V3 {
        V3(
            self.1 * b.2 - self.2 * b.1,
            self.2 * b.0 - self.0 * b.2,
            self.0 * b.1 - self.1 * b.0,
        )
    }
    fn len(self) -> f64 {
        (self.0 * self.0 + self.1 * self.1 + self.2 * self.2).sqrt()
    }
    fn unit(self) -> V3 {
        let l = self.len();
        if l < 1e-12 {
            V3(0., 0., 1.)
        } else {
            self.scale(1. / l)
        }
    }
}

fn rodrigues(p: V3, origin: V3, axis: V3, theta: f64) -> V3 {
    let k = axis.unit();
    let v = p.sub(origin);
    let (sn, cs) = theta.sin_cos();
    let term1 = v.scale(cs);
    let term2 = k.cross(v).scale(sn);
    let term3 = k.scale(k.dot(v) * (1. - cs));
    origin.add(term1).add(term2).add(term3)
}

#[derive(Clone, Copy, Debug)]
struct Camera3D {
    yaw: f64,
    pitch: f64,
    zoom: f64,
    ortho: bool,
}

impl Camera3D {
    // Textbook right-handed Z-up projection:
    // yaw = 0, pitch = 0 -> looking from -Y toward +Y (sx = x, sy = z, depth = -y).
    // pitch > 0 -> looking down from above.
    fn transform(&self, p: V3) -> (f64, f64, f64) {
        let (syaw, cyaw) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let x1 = p.0 * cyaw - p.1 * syaw;
        let y1 = p.0 * syaw + p.1 * cyaw;
        let z1 = p.2;
        let sx = x1;
        let sy = z1 * cp + y1 * sp;
        let depth = -y1 * cp + z1 * sp;
        if self.ortho {
            (sx * self.zoom, sy * self.zoom, depth)
        } else {
            let dist = 9.0;
            let f = (dist / (dist - depth).max(1.2)).clamp(0.3, 4.0);
            (sx * f * self.zoom, sy * f * self.zoom, depth)
        }
    }
    fn view_dir(&self) -> V3 {
        // World vector pointing toward the viewer (positive depth direction).
        let (syaw, cyaw) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        // depth = -y1*cp + z1*sp where y1 = x*syaw + y*cyaw
        V3(-syaw * cp, -cyaw * cp, sp).unit()
    }
    fn light_dir(&self) -> V3 {
        // Soft classroom upper-front-left light in camera space mapped slightly off viewer.
        let (syaw, cyaw) = (self.yaw + 0.45).sin_cos();
        let (sp, cp) = (self.pitch + 0.55).sin_cos();
        V3(-syaw * cp, -cyaw * cp, sp).unit()
    }
}

#[derive(Clone, Debug)]
struct SolidConfig {
    kind: String,
    yaw: f64,
    pitch: f64,
    zoom: f64,
    unfold: f64,
    net: usize,
    section: bool,
    sec_n: V3,
    sec_offset: f64,
    sphere: bool,
    diagonals: bool,
    ortho: bool,
    show_net_cuts: bool,
    dim_a: Option<f64>,
    dim_b: Option<f64>,
    dim_c: Option<f64>,
}

impl Default for SolidConfig {
    fn default() -> Self {
        Self {
            kind: "cube".into(),
            yaw: -0.58,
            pitch: 0.42,
            zoom: 1.0,
            unfold: 0.0,
            net: 0,
            section: false,
            sec_n: V3(1., 1., 1.).unit(),
            sec_offset: 0.0,
            sphere: false,
            diagonals: false,
            ortho: true,
            show_net_cuts: true,
            dim_a: None,
            dim_b: None,
            dim_c: None,
        }
    }
}

fn json_get_raw<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)?;
    let rest = &json[pos + needle.len()..];
    let colon = rest.find(':')?;
    let mut val = rest[colon + 1..].trim_start();
    if val.starts_with('"') {
        val = &val[1..];
        let end = val.find('"')?;
        Some(&val[..end])
    } else {
        let end = val
            .find(|c: char| matches!(c, ',' | '}' | ']' | ' ' | '\n' | '\r' | '\t'))
            .unwrap_or(val.len());
        Some(&val[..end])
    }
}

fn parse_config(json: &str) -> SolidConfig {
    let mut cfg = SolidConfig::default();
    if let Some(s) = json_get_raw(json, "kind") {
        if !s.is_empty() {
            cfg.kind = s.to_owned();
        }
    }
    let get_f = |k: &str| json_get_raw(json, k).and_then(|s| s.parse::<f64>().ok()).filter(|v| v.is_finite());
    let get_b = |k: &str| json_get_raw(json, k).map(|s| s == "true");
    if let Some(v) = get_f("yaw") {
        cfg.yaw = v;
    }
    if let Some(v) = get_f("pitch") {
        cfg.pitch = v.clamp(-PI * 0.495, PI * 0.495);
    }
    if let Some(v) = get_f("zoom") {
        cfg.zoom = v.clamp(0.25, 5.0);
    }
    if let Some(v) = get_f("unfold") {
        cfg.unfold = v.clamp(0.0, 1.0);
    }
    if let Some(v) = get_f("net") {
        cfg.net = v.max(0.0).round() as usize;
    }
    if let Some(b) = get_b("section") {
        cfg.section = b;
    }
    if let Some(b) = get_b("sphere") {
        cfg.sphere = b;
    }
    if let Some(b) = get_b("diagonals") {
        cfg.diagonals = b;
    }
    if let Some(b) = get_b("ortho") {
        cfg.ortho = b;
    }
    if let Some(b) = get_b("showNetCuts") {
        cfg.show_net_cuts = b;
    }
    let nx = get_f("secNx").unwrap_or(1.);
    let ny = get_f("secNy").unwrap_or(1.);
    let nz = get_f("secNz").unwrap_or(1.);
    let n = V3(nx, ny, nz);
    if n.len() > 1e-6 {
        cfg.sec_n = n.unit();
    }
    if let Some(v) = get_f("secOffset") {
        cfg.sec_offset = v;
    }
    if let Some(v) = get_f("dimA") {
        cfg.dim_a = Some(v.clamp(0.4, 12.0));
    }
    if let Some(v) = get_f("dimB") {
        cfg.dim_b = Some(v.clamp(0.4, 12.0));
    }
    if let Some(v) = get_f("dimC") {
        cfg.dim_c = Some(v.clamp(0.4, 12.0));
    }
    cfg
}

struct MeshFace {
    verts: Vec<usize>,
}

struct SolidMesh {
    verts: Vec<V3>,
    labels: Vec<String>,
    faces: Vec<MeshFace>,
    aux_edges: Vec<(V3, V3)>,
    sphere_center: V3,
    sphere_r: f64,
    volume: f64,
    surface_area: f64,
    net_names: Vec<&'static str>,
    trees: Vec<Vec<(usize, usize)>>,
}

fn face_normal(pts: &[V3]) -> V3 {
    if pts.len() < 3 {
        return V3(0., 0., 1.);
    }
    pts[1].sub(pts[0]).cross(pts[2].sub(pts[0])).unit()
}

fn face_centroid(pts: &[V3]) -> V3 {
    let sum = pts.iter().fold(V3(0., 0., 0.), |acc, p| acc.add(*p));
    sum.scale(1. / pts.len().max(1) as f64)
}

fn face_area_3d(pts: &[V3]) -> f64 {
    if pts.len() < 3 {
        return 0.;
    }
    let mut s = V3(0., 0., 0.);
    for i in 1..pts.len() - 1 {
        s = s.add(pts[i].sub(pts[0]).cross(pts[i + 1].sub(pts[0])));
    }
    0.5 * s.len()
}

fn orient_faces_outward(verts: &[V3], faces: &mut [MeshFace]) {
    let center = face_centroid(verts);
    for f in faces.iter_mut() {
        let pts: Vec<V3> = f.verts.iter().map(|&i| verts[i]).collect();
        let n = face_normal(&pts);
        let fc = face_centroid(&pts);
        if n.dot(fc.sub(center)) < 0. {
            f.verts.reverse();
        }
    }
}

fn build_box_mesh(hx: f64, hy: f64, hz: f64) -> SolidMesh {
    let verts = vec![
        V3(-hx, -hy, -hz), // 0: A
        V3(hx, -hy, -hz),  // 1: B
        V3(hx, hy, -hz),   // 2: C
        V3(-hx, hy, -hz),  // 3: D
        V3(-hx, -hy, hz),  // 4: A1
        V3(hx, -hy, hz),   // 5: B1
        V3(hx, hy, hz),    // 6: C1
        V3(-hx, hy, hz),   // 7: D1
    ];
    let labels = ["A", "B", "C", "D", "A₁", "B₁", "C₁", "D₁"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let mut faces = vec![
        MeshFace { verts: vec![0, 3, 2, 1] }, // 0: bottom
        MeshFace { verts: vec![0, 1, 5, 4] }, // 1: front
        MeshFace { verts: vec![1, 2, 6, 5] }, // 2: right
        MeshFace { verts: vec![2, 3, 7, 6] }, // 3: back
        MeshFace { verts: vec![3, 0, 4, 7] }, // 4: left
        MeshFace { verts: vec![4, 5, 6, 7] }, // 5: top
    ];
    orient_faces_outward(&verts, &mut faces);
    let (a, b, c) = (2. * hx, 2. * hy, 2. * hz);
    let aux_edges = vec![
        (verts[0], verts[6]), // body diagonal AC1
        (verts[0], verts[2]), // base diagonal AC
        (verts[4], verts[2]), // diagonal A1C
    ];
    SolidMesh {
        verts,
        labels,
        faces,
        aux_edges,
        sphere_center: V3(0., 0., 0.),
        sphere_r: (hx * hx + hy * hy + hz * hz).sqrt(),
        volume: a * b * c,
        surface_area: 2. * (a * b + b * c + c * a),
        net_names: vec![
            "1-4-1 十字型",
            "1-4-1 偏T型",
            "2-3-1 阶梯型",
            "2-2-2 台阶型",
            "3-3 两排型",
        ],
        trees: vec![
            vec![(0, 1), (0, 2), (0, 3), (0, 4), (3, 5)],
            vec![(0, 1), (0, 2), (0, 3), (0, 4), (2, 5)],
            vec![(0, 1), (0, 3), (0, 4), (1, 2), (2, 5)],
            vec![(0, 1), (1, 2), (2, 5), (0, 4), (4, 3)],
            vec![(0, 1), (1, 2), (0, 4), (4, 3), (3, 5)],
        ],
    }
}

fn build_tetra_mesh(a: f64) -> SolidMesh {
    let r_base = a / 3.0_f64.sqrt();
    let h = a * (2.0_f64 / 3.0).sqrt();
    let z0 = -h * 0.25;
    let verts = vec![
        V3(0., -r_base, z0),
        V3(a * 0.5, r_base * 0.5, z0),
        V3(-a * 0.5, r_base * 0.5, z0),
        V3(0., 0., z0 + h),
    ];
    let labels = ["A", "B", "C", "P"].iter().map(|s| (*s).to_owned()).collect();
    let mut faces = vec![
        MeshFace { verts: vec![0, 2, 1] }, // 0: base
        MeshFace { verts: vec![0, 1, 3] }, // 1: front-right
        MeshFace { verts: vec![1, 2, 3] }, // 2: back
        MeshFace { verts: vec![2, 0, 3] }, // 3: front-left
    ];
    orient_faces_outward(&verts, &mut faces);
    let aux_edges = vec![
        (verts[3], V3(0., 0., z0)), // altitude PO
        (verts[0], V3(0., r_base * 0.5, z0)), // base median
    ];
    let sphere_r = a * 6.0_f64.sqrt() / 4.0;
    SolidMesh {
        verts,
        labels,
        faces,
        aux_edges,
        sphere_center: V3(0., 0., 0.),
        sphere_r,
        volume: a * a * a * 2.0_f64.sqrt() / 12.0,
        surface_area: a * a * 3.0_f64.sqrt(),
        net_names: vec!["星形展开", "带状展开"],
        trees: vec![
            vec![(0, 1), (0, 2), (0, 3)],
            vec![(0, 1), (1, 2), (2, 3)],
        ],
    }
}

fn build_pyramid_mesh(side: f64, h: f64) -> SolidMesh {
    let hs = side * 0.5;
    let z0 = -h * 0.4;
    let verts = vec![
        V3(-hs, -hs, z0),
        V3(hs, -hs, z0),
        V3(hs, hs, z0),
        V3(-hs, hs, z0),
        V3(0., 0., z0 + h),
    ];
    let labels = ["A", "B", "C", "D", "P"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let mut faces = vec![
        MeshFace { verts: vec![0, 3, 2, 1] }, // 0: base
        MeshFace { verts: vec![0, 1, 4] },
        MeshFace { verts: vec![1, 2, 4] },
        MeshFace { verts: vec![2, 3, 4] },
        MeshFace { verts: vec![3, 0, 4] },
    ];
    orient_faces_outward(&verts, &mut faces);
    let slant = (hs * hs + h * h).sqrt();
    // Exact circumsphere along z-axis: (z0 - zc)^2 + 2*hs^2 = (z0+h - zc)^2
    let zc = z0 + (h * h - 2. * hs * hs) / (2. * h);
    let sphere_r = (z0 + h - zc).abs();
    let aux_edges = vec![
        (verts[4], V3(0., 0., z0)), // altitude PO
        (verts[4], V3(0., -hs, z0)), // slant height
        (verts[0], verts[2]), // base diagonal
    ];
    SolidMesh {
        verts,
        labels,
        faces,
        aux_edges,
        sphere_center: V3(0., 0., zc),
        sphere_r,
        volume: side * side * h / 3.0,
        surface_area: side * side + 2. * side * slant,
        net_names: vec!["四瓣星形"],
        trees: vec![vec![(0, 1), (0, 2), (0, 3), (0, 4)]],
    }
}

fn build_prism3_mesh(a: f64, h: f64) -> SolidMesh {
    let r = a / 3.0_f64.sqrt();
    let hz = h * 0.5;
    let verts = vec![
        V3(0., -r, -hz),
        V3(a * 0.5, r * 0.5, -hz),
        V3(-a * 0.5, r * 0.5, -hz),
        V3(0., -r, hz),
        V3(a * 0.5, r * 0.5, hz),
        V3(-a * 0.5, r * 0.5, hz),
    ];
    let labels = ["A", "B", "C", "A₁", "B₁", "C₁"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let mut faces = vec![
        MeshFace { verts: vec![0, 2, 1] },    // 0: bottom
        MeshFace { verts: vec![0, 1, 4, 3] }, // 1: side AB
        MeshFace { verts: vec![1, 2, 5, 4] }, // 2: side BC
        MeshFace { verts: vec![2, 0, 3, 5] }, // 3: side CA
        MeshFace { verts: vec![3, 4, 5] },    // 4: top
    ];
    orient_faces_outward(&verts, &mut faces);
    let base_area = a * a * 3.0_f64.sqrt() / 4.0;
    let aux_edges = vec![
        (verts[0], verts[4]), // side diagonal AB1
        (verts[0], verts[5]), // internal diagonal AC1
    ];
    SolidMesh {
        verts,
        labels,
        faces,
        aux_edges,
        sphere_center: V3(0., 0., 0.),
        sphere_r: (r * r + hz * hz).sqrt(),
        volume: base_area * h,
        surface_area: 2. * base_area + 3. * a * h,
        net_names: vec!["星形侧展", "链式侧展"],
        trees: vec![
            vec![(0, 1), (0, 2), (0, 3), (1, 4)],
            vec![(0, 1), (1, 2), (2, 3), (1, 4)],
        ],
    }
}

fn build_octahedron_mesh(edge: f64) -> SolidMesh {
    let s = edge / 2.0_f64.sqrt();
    let verts = vec![
        V3(s, 0., 0.),
        V3(-s, 0., 0.),
        V3(0., s, 0.),
        V3(0., -s, 0.),
        V3(0., 0., s),
        V3(0., 0., -s),
    ];
    let labels = ["A", "B", "C", "D", "N", "S"]
        .iter()
        .map(|x| (*x).to_owned())
        .collect();
    let mut faces = vec![
        MeshFace { verts: vec![0, 2, 4] },
        MeshFace { verts: vec![2, 1, 4] },
        MeshFace { verts: vec![1, 3, 4] },
        MeshFace { verts: vec![3, 0, 4] },
        MeshFace { verts: vec![2, 0, 5] },
        MeshFace { verts: vec![1, 2, 5] },
        MeshFace { verts: vec![3, 1, 5] },
        MeshFace { verts: vec![0, 3, 5] },
    ];
    orient_faces_outward(&verts, &mut faces);
    let aux_edges = vec![
        (verts[4], verts[5]), // NS axis
        (verts[0], verts[1]), // AB
        (verts[2], verts[3]), // CD
    ];
    SolidMesh {
        verts,
        labels,
        faces,
        aux_edges,
        sphere_center: V3(0., 0., 0.),
        sphere_r: s,
        volume: edge * edge * edge * 2.0_f64.sqrt() / 3.0,
        surface_area: 2. * edge * edge * 3.0_f64.sqrt(),
        net_names: vec!["默认展开"],
        trees: vec![vec![
            (0, 1),
            (0, 3),
            (0, 4),
            (1, 2),
            (4, 5),
            (2, 6),
            (3, 7),
        ]],
    }
}

fn find_shared_edge(mesh: &SolidMesh, f1: usize, f2: usize) -> Option<(usize, usize)> {
    let v1 = &mesh.faces[f1].verts;
    let v2 = &mesh.faces[f2].verts;
    let mut shared = Vec::new();
    for &i in v1 {
        if v2.contains(&i) {
            shared.push(i);
        }
    }
    if shared.len() >= 2 {
        Some((shared[0], shared[1]))
    } else {
        None
    }
}

struct Face3D {
    pts: Vec<V3>,
    normal: V3,
    kind: &'static str, // "face" | "section"
}

struct RawEdge {
    a: V3,
    b: V3,
    owners: [Option<usize>; 2],
    kind: &'static str, // "edge" | "crease" | "cut" | "aux" | "section"
}

fn unfold_polyhedron(
    mesh: &SolidMesh,
    net_idx: usize,
    unfold_t: f64,
    show_net_cuts: bool,
) -> (Vec<Face3D>, Vec<RawEdge>, Vec<(V3, String, Vec<usize>)>) {
    let tree = &mesh.trees[net_idx % mesh.trees.len()];
    let nf = mesh.faces.len();
    let mut children: Vec<Vec<usize>> = vec![vec![]; nf];
    let mut tree_edges: Vec<(usize, usize)> = Vec::new();
    for &(p, c) in tree {
        if p < nf && c < nf {
            children[p].push(c);
            tree_edges.push((p.min(c), p.max(c)));
        }
    }

    // Build FK rotation chain for each face starting from root face 0
    let mut face_pts: Vec<Vec<V3>> = vec![vec![]; nf];
    let mut ops_by_face: Vec<Vec<(V3, V3, f64)>> = vec![vec![]; nf];
    let mut visited = vec![false; nf];
    let mut stack = vec![(0usize, Vec::<(V3, V3, f64)>::new())];
    while let Some((fi, chain)) = stack.pop() {
        if visited[fi] {
            continue;
        }
        visited[fi] = true;
        let pts: Vec<V3> = mesh.faces[fi]
            .verts
            .iter()
            .map(|&vi| {
                let mut p = mesh.verts[vi];
                for &(o, axis, ang) in chain.iter().rev() {
                    p = rodrigues(p, o, axis, ang);
                }
                p
            })
            .collect();
        face_pts[fi] = pts;
        ops_by_face[fi] = chain.clone();

        let p_base: Vec<V3> = mesh.faces[fi].verts.iter().map(|&i| mesh.verts[i]).collect();
        let np = face_normal(&p_base);
        let cp = face_centroid(&p_base);
        for &ch in &children[fi] {
            if let Some((u, v)) = find_shared_edge(mesh, fi, ch) {
                let pu = mesh.verts[u];
                let pv = mesh.verts[v];
                let axis = pv.sub(pu).unit();
                let mid = pu.add(pv).scale(0.5);
                let c_base: Vec<V3> = mesh.faces[ch].verts.iter().map(|&i| mesh.verts[i]).collect();
                let nc = face_normal(&c_base);
                let cc = face_centroid(&c_base);
                let dihedral = PI - np.dot(nc).clamp(-1., 1.).acos();
                // Choose sign so rotating child outward increases distance from parent centroid
                let d_pos = rodrigues(cc, mid, axis, dihedral).sub(cp).len();
                let d_neg = rodrigues(cc, mid, axis, -dihedral).sub(cp).len();
                let sign = if d_pos >= d_neg { 1.0 } else { -1.0 };
                let mut next_chain = chain.clone();
                next_chain.push((mid, axis, sign * dihedral * unfold_t));
                stack.push((ch, next_chain));
            }
        }
    }

    let faces: Vec<Face3D> = face_pts
        .iter()
        .map(|pts| Face3D {
            pts: pts.clone(),
            normal: face_normal(pts),
            kind: "face",
        })
        .collect();

    let mut raw_edges: Vec<RawEdge> = Vec::new();
    let is_tree_pair = |a: usize, b: usize| {
        let key = (a.min(b), a.max(b));
        tree_edges.contains(&key)
    };

    if unfold_t <= 1e-4 {
        // Folded: emit unique edges with accurate adjacent face owners
        let mut seen: Vec<(usize, usize, usize)> = Vec::new(); // (u, v, first_face)
        let mut used = vec![false; 0];
        let _ = &mut used;
        let mut edge_list: Vec<(usize, usize, Option<usize>, Option<usize>)> = Vec::new();
        for (fi, f) in mesh.faces.iter().enumerate() {
            let m = f.verts.len();
            for k in 0..m {
                let u = f.verts[k];
                let v = f.verts[(k + 1) % m];
                let key = (u.min(v), u.max(v));
                if let Some(entry) = edge_list.iter_mut().find(|e| (e.0, e.1) == key) {
                    entry.3 = Some(fi);
                } else {
                    edge_list.push((key.0, key.1, Some(fi), None));
                }
            }
        }
        seen.clear();
        for (u, v, f0, f1) in edge_list {
            let kind = if show_net_cuts {
                if let (Some(a), Some(b)) = (f0, f1) {
                    if is_tree_pair(a, b) {
                        "crease"
                    } else {
                        "cut"
                    }
                } else {
                    "edge"
                }
            } else {
                "edge"
            };
            raw_edges.push(RawEdge {
                a: mesh.verts[u],
                b: mesh.verts[v],
                owners: [f0, f1],
                kind,
            });
        }
    } else {
        // Unfolding / Unfolded: emit transformed face edges, marking shared hinges as creases
        let mut hinge_seen: Vec<(usize, usize)> = Vec::new();
        for (fi, f) in mesh.faces.iter().enumerate() {
            let pts = &face_pts[fi];
            let m = pts.len();
            for k in 0..m {
                let u = f.verts[k];
                let v = f.verts[(k + 1) % m];
                let p0 = pts[k];
                let p1 = pts[(k + 1) % m];
                // Check if this edge is a hinge to any neighbor in the tree
                let is_hinge = tree.iter().any(|&(pa, ch)| {
                    if pa == fi || ch == fi {
                        let other = if pa == fi { ch } else { pa };
                        find_shared_edge(mesh, fi, other)
                            .is_some_and(|(su, sv)| (su == u && sv == v) || (su == v && sv == u))
                    } else {
                        false
                    }
                });
                if is_hinge {
                    let key = (u.min(v), u.max(v));
                    if hinge_seen.contains(&key) {
                        continue;
                    }
                    hinge_seen.push(key);
                    raw_edges.push(RawEdge {
                        a: p0,
                        b: p1,
                        owners: [Some(fi), None],
                        kind: "crease",
                    });
                } else {
                    raw_edges.push(RawEdge {
                        a: p0,
                        b: p1,
                        owners: [Some(fi), None],
                        kind: if unfold_t > 0.02 || show_net_cuts {
                            "cut"
                        } else {
                            "edge"
                        },
                    });
                }
            }
        }
    }

    // Vertex labels (shown cleanly in folded state)
    let mut vert_owners: Vec<Vec<usize>> = vec![vec![]; mesh.verts.len()];
    for (fi, f) in mesh.faces.iter().enumerate() {
        for &vi in &f.verts {
            vert_owners[vi].push(fi);
        }
    }
    let vertices: Vec<(V3, String, Vec<usize>)> = mesh
        .verts
        .iter()
        .enumerate()
        .map(|(i, &p)| (p, mesh.labels[i].clone(), vert_owners[i].clone()))
        .collect();

    (faces, raw_edges, vertices)
}

fn slice_faces_by_plane(faces: &[Face3D], normal: V3, offset: f64) -> Vec<V3> {
    let n = normal.unit();
    let mut hits: Vec<V3> = Vec::new();
    for f in faces {
        let m = f.pts.len();
        for k in 0..m {
            let a = f.pts[k];
            let b = f.pts[(k + 1) % m];
            let da = n.dot(a) - offset;
            let db = n.dot(b) - offset;
            if da.abs() < 1e-6 {
                if hits.iter().all(|h| h.sub(a).len() > 1e-4) {
                    hits.push(a);
                }
            } else if da * db < 0. {
                let t = da / (da - db);
                let p = a.add(b.sub(a).scale(t));
                if hits.iter().all(|h| h.sub(p).len() > 1e-4) {
                    hits.push(p);
                }
            }
        }
    }
    if hits.len() < 3 {
        return vec![];
    }
    let c = face_centroid(&hits);
    let helper = if n.0.abs() < 0.8 {
        V3(1., 0., 0.)
    } else {
        V3(0., 1., 0.)
    };
    let e1 = n.cross(helper).unit();
    let e2 = n.cross(e1).unit();
    hits.sort_by(|a, b| {
        let pa = a.sub(c);
        let pb = b.sub(c);
        pa.dot(e2)
            .atan2(pa.dot(e1))
            .total_cmp(&pb.dot(e2).atan2(pb.dot(e1)))
    });
    hits
}

fn poly_area_2d(poly: &[(f64, f64)]) -> f64 {
    let mut s = 0.;
    let m = poly.len();
    for i in 0..m {
        let a = poly[i];
        let b = poly[(i + 1) % m];
        s += a.0 * b.1 - b.0 * a.1;
    }
    0.5 * s
}

fn point_in_poly_2d(p: (f64, f64), poly: &[(f64, f64)]) -> bool {
    let mut inside = false;
    let m = poly.len();
    let mut j = m - 1;
    for i in 0..m {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        let intersect = ((yi > p.1) != (yj > p.1))
            && (p.0 < (xj - xi) * (p.1 - yi) / (yj - yi + 1e-30) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn seg_intersect_t(
    a: (f64, f64),
    b: (f64, f64),
    c: (f64, f64),
    d: (f64, f64),
) -> Option<f64> {
    let r = (b.0 - a.0, b.1 - a.1);
    let s = (d.0 - c.0, d.1 - c.1);
    let denom = r.0 * s.1 - r.1 * s.0;
    if denom.abs() < 1e-10 {
        return None;
    }
    let ca = (c.0 - a.0, c.1 - a.1);
    let t = (ca.0 * s.1 - ca.1 * s.0) / denom;
    let u = (ca.0 * r.1 - ca.1 * r.0) / denom;
    if t > 1e-5 && t < 1.0 - 1e-5 && u >= -1e-5 && u <= 1.0 + 1e-5 {
        Some(t)
    } else {
        None
    }
}

struct ProjFace {
    poly2d: Vec<(f64, f64)>,
    depth_plane: Option<(f64, f64, f64)>, // z = a*x + b*y + c
    avg_depth: f64,
    lum: f64,
    kind: &'static str,
}

fn fit_depth_plane(pts3: &[(f64, f64, f64)]) -> Option<(f64, f64, f64)> {
    if pts3.len() < 3 {
        return None;
    }
    let (x0, y0, z0) = pts3[0];
    let mut best_area = 0.;
    let mut best = None;
    for i in 1..pts3.len() - 1 {
        let (x1, y1, z1) = pts3[i];
        let (x2, y2, z2) = pts3[i + 1];
        let det = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
        if det.abs() > best_area {
            best_area = det.abs();
            let dz1 = z1 - z0;
            let dz2 = z2 - z0;
            let a = (dz1 * (y2 - y0) - dz2 * (y1 - y0)) / det;
            let b = ((x1 - x0) * dz2 - (x2 - x0) * dz1) / det;
            let c = z0 - a * x0 - b * y0;
            best = Some((a, b, c));
        }
    }
    if best_area < 1e-6 { None } else { best }
}

fn depth_at(pf: &ProjFace, p: (f64, f64)) -> f64 {
    if let Some((a, b, c)) = pf.depth_plane {
        a * p.0 + b * p.1 + c
    } else {
        pf.avg_depth
    }
}

struct OutSegment {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    hidden: bool,
    kind: &'static str,
}

struct OutVertex {
    x: f64,
    y: f64,
    label: String,
    hidden: bool,
}

struct OutSphere {
    cx: f64,
    cy: f64,
    r: f64,
    eq_solid: Vec<(f64, f64)>,
    eq_dashed: Vec<(f64, f64)>,
}

struct Scene3DOut {
    faces: Vec<ProjFace>,
    segments: Vec<OutSegment>,
    vertices: Vec<OutVertex>,
    sphere: Option<OutSphere>,
    volume: f64,
    surface_area: f64,
    sphere_r: f64,
    section_area: Option<f64>,
    section_radius: Option<f64>,
    section_sides: usize,
    net_names: Vec<&'static str>,
}

fn compute_hlr_scene(cfg: &SolidConfig) -> Scene3DOut {
    let cam = Camera3D {
        yaw: cfg.yaw,
        pitch: cfg.pitch,
        zoom: cfg.zoom,
        ortho: cfg.ortho,
    };
    let light = cam.light_dir();

    // Handle standalone sphere, solid of revolution, cylinder & cone analytically
    if cfg.kind == "sphere" {
        return compute_sphere_solid(cfg, &cam);
    }
    if cfg.kind == "revolution" {
        return compute_revolution_solid(cfg, &cam, light);
    }
    if cfg.kind == "cylinder" || cfg.kind == "cone" {
        return compute_curved_solid(cfg, &cam, light);
    }

    let mesh = match cfg.kind.as_str() {
        "cuboid" => {
            let a = cfg.dim_a.unwrap_or(2.4);
            let b = cfg.dim_b.unwrap_or(1.8);
            let c = cfg.dim_c.unwrap_or(1.6);
            build_box_mesh(a * 0.5, b * 0.5, c * 0.5)
        }
        "tetrahedron" => build_tetra_mesh(cfg.dim_a.unwrap_or(2.4)),
        "pyramid" => build_pyramid_mesh(cfg.dim_a.unwrap_or(2.2), cfg.dim_b.unwrap_or(2.0)),
        "prism3" => build_prism3_mesh(cfg.dim_a.unwrap_or(2.0), cfg.dim_b.unwrap_or(2.1)),
        "octahedron" => build_octahedron_mesh(cfg.dim_a.unwrap_or(2.05)),
        _ => {
            let hs = cfg.dim_a.unwrap_or(2.0) * 0.5;
            build_box_mesh(hs, hs, hs)
        }
    };

    let (mut faces3d, mut raw_edges, raw_verts) =
        unfold_polyhedron(&mesh, cfg.net, cfg.unfold, cfg.show_net_cuts);

    // Add auxiliary diagonals (cube body/base diagonal, pyramid altitude, etc.) in folded state
    if cfg.diagonals && cfg.unfold <= 0.01 {
        for &(a, b) in &mesh.aux_edges {
            raw_edges.push(RawEdge {
                a,
                b,
                owners: [None, None],
                kind: "aux",
            });
        }
    }

    // Cross-section plane (only meaningful when folded)
    let mut section_area = None;
    let mut section_sides = 0usize;
    if cfg.section && cfg.unfold <= 0.01 {
        let poly = slice_faces_by_plane(&faces3d, cfg.sec_n, cfg.sec_offset);
        if poly.len() >= 3 {
            section_sides = poly.len();
            section_area = Some(face_area_3d(&poly));
            let sfi = faces3d.len();
            for k in 0..poly.len() {
                raw_edges.push(RawEdge {
                    a: poly[k],
                    b: poly[(k + 1) % poly.len()],
                    owners: [Some(sfi), None],
                    kind: "section",
                });
            }
            let n = face_normal(&poly);
            faces3d.push(Face3D {
                pts: poly,
                normal: n,
                kind: "section",
            });
        }
    }

    // Project faces
    let proj_faces: Vec<ProjFace> = faces3d
        .iter()
        .map(|f| {
            let p3: Vec<(f64, f64, f64)> = f.pts.iter().map(|&p| cam.transform(p)).collect();
            let avg_depth = p3.iter().map(|v| v.2).sum::<f64>() / p3.len().max(1) as f64;
            let poly2d: Vec<(f64, f64)> = p3.iter().map(|&(x, y, _)| (x, y)).collect();
            let depth_plane = fit_depth_plane(&p3);
            let lum = 0.36 + 0.64 * f.normal.dot(light).abs();
            ProjFace {
                poly2d,
                depth_plane,
                avg_depth,
                lum,
                kind: f.kind,
            }
        })
        .collect();

    // Exact HLR edge splitting & midpoint depth classification
    let occluders: Vec<usize> = proj_faces
        .iter()
        .enumerate()
        .filter(|(_, pf)| pf.kind == "face" && poly_area_2d(&pf.poly2d).abs() > 1e-6)
        .map(|(i, _)| i)
        .collect();

    let mut segments: Vec<OutSegment> = Vec::new();
    for edge in &raw_edges {
        let (x1, y1, z1) = cam.transform(edge.a);
        let (x2, y2, z2) = cam.transform(edge.b);
        if (x2 - x1).hypot(y2 - y1) < 1e-7 {
            continue;
        }
        let mut ts = vec![0.0_f64, 1.0];
        if cfg.unfold <= 0.02 && edge.kind != "section" {
            for &fi in &occluders {
                if edge.owners[0] == Some(fi) || edge.owners[1] == Some(fi) {
                    continue;
                }
                let poly = &proj_faces[fi].poly2d;
                let m = poly.len();
                for k in 0..m {
                    if let Some(t) = seg_intersect_t((x1, y1), (x2, y2), poly[k], poly[(k + 1) % m]) {
                        ts.push(t);
                    }
                }
            }
        }
        ts.sort_by(f64::total_cmp);
        ts.dedup_by(|a, b| (*a - *b).abs() < 1e-5);

        let mut merged: Vec<(f64, f64, bool)> = Vec::new();
        for w in ts.windows(2) {
            let (t0, t1) = (w[0], w[1]);
            if t1 - t0 < 1e-5 {
                continue;
            }
            let tm = 0.5 * (t0 + t1);
            let mx = x1 + (x2 - x1) * tm;
            let my = y1 + (y2 - y1) * tm;
            let mz = z1 + (z2 - z1) * tm;
            let mut hidden = false;
            if cfg.unfold <= 0.02 && edge.kind != "section" {
                for &fi in &occluders {
                    if edge.owners[0] == Some(fi) || edge.owners[1] == Some(fi) {
                        continue;
                    }
                    let pf = &proj_faces[fi];
                    if point_in_poly_2d((mx, my), &pf.poly2d) && depth_at(pf, (mx, my)) > mz + 1e-3 {
                        hidden = true;
                        break;
                    }
                }
            }
            if let Some(last) = merged.last_mut() {
                if last.2 == hidden {
                    last.1 = t1;
                    continue;
                }
            }
            merged.push((t0, t1, hidden));
        }
        for (t0, t1, hidden) in merged {
            segments.push(OutSegment {
                x1: x1 + (x2 - x1) * t0,
                y1: y1 + (y2 - y1) * t0,
                x2: x1 + (x2 - x1) * t1,
                y2: y1 + (y2 - y1) * t1,
                hidden,
                kind: edge.kind,
            });
        }
    }

    // Vertex visibility (only shown when folded)
    let vertices = if cfg.unfold <= 0.05 {
        raw_verts
            .into_iter()
            .map(|(p, label, owners)| {
                let (x, y, z) = cam.transform(p);
                let mut hidden = false;
                for &fi in &occluders {
                    if owners.contains(&fi) {
                        continue;
                    }
                    let pf = &proj_faces[fi];
                    if point_in_poly_2d((x, y), &pf.poly2d) && depth_at(pf, (x, y)) > z + 1e-3 {
                        hidden = true;
                        break;
                    }
                }
                OutVertex { x, y, label, hidden }
            })
            .collect()
    } else {
        vec![]
    };

    // Depth sort faces back-to-front (painter's order)
    let mut faces = proj_faces;
    faces.sort_by(|a, b| a.avg_depth.total_cmp(&b.avg_depth));

    let sphere = if cfg.sphere && cfg.unfold <= 0.05 {
        Some(project_sphere(mesh.sphere_center, mesh.sphere_r, &cam))
    } else {
        None
    };

    Scene3DOut {
        faces,
        segments,
        vertices,
        sphere,
        volume: mesh.volume,
        surface_area: mesh.surface_area,
        sphere_r: mesh.sphere_r,
        section_area,
        section_radius: None,
        section_sides,
        net_names: mesh.net_names,
    }
}

fn compute_sphere_solid(cfg: &SolidConfig, cam: &Camera3D) -> Scene3DOut {
    let r = cfg.dim_a.unwrap_or(1.6).max(0.4);
    let vdir = cam.view_dir();
    let sphere = Some(project_sphere(V3(0., 0., 0.), r, cam));

    let mut faces = Vec::new();
    let mut segments = Vec::new();
    let mut vertices = vec![{
        let (x, y, _) = cam.transform(V3(0., 0., 0.));
        OutVertex { x, y, label: "O".into(), hidden: true }
    }];

    // Vertical meridian arc (front solid / back dashed) for richer 3D form
    let n_mer = 64usize;
    let mut mer_pts = Vec::with_capacity(n_mer + 1);
    for k in 0..=n_mer {
        let a = TAU * k as f64 / n_mer as f64;
        let p = V3(r * a.cos(), 0., r * a.sin());
        let vis = p.dot(vdir) >= -1e-4;
        mer_pts.push((cam.transform(p), vis));
    }
    for w in mer_pts.windows(2) {
        segments.push(OutSegment {
            x1: w[0].0 .0,
            y1: w[0].0 .1,
            x2: w[1].0 .0,
            y2: w[1].0 .1,
            hidden: !(w[0].1 || w[1].1),
            kind: "edge",
        });
    }

    let mut section_area = None;
    let mut section_radius = None;
    if cfg.section {
        let n = cfg.sec_n.unit();
        let d = cfg.sec_offset.clamp(-r * 0.96, r * 0.96);
        let r_sec = (r * r - d * d).max(0.).sqrt();
        if r_sec > 1e-4 {
            section_radius = Some(r_sec);
            section_area = Some(PI * r_sec * r_sec);
            let center = n.scale(d);
            let helper = if n.0.abs() < 0.8 {
                V3(1., 0., 0.)
            } else {
                V3(0., 1., 0.)
            };
            let e1 = n.cross(helper).unit();
            let e2 = n.cross(e1).unit();

            let ns = 64usize;
            let mut poly2d = Vec::with_capacity(ns);
            let mut ring = Vec::with_capacity(ns + 1);
            for k in 0..=ns {
                let a = TAU * k as f64 / ns as f64;
                let p = center.add(e1.scale(r_sec * a.cos())).add(e2.scale(r_sec * a.sin()));
                let pr = cam.transform(p);
                if k < ns {
                    poly2d.push((pr.0, pr.1));
                }
                ring.push((pr, p.dot(vdir) >= -1e-4));
            }
            faces.push(ProjFace {
                poly2d,
                depth_plane: None,
                avg_depth: cam.transform(center).2,
                lum: 0.75,
                kind: "section",
            });
            for w in ring.windows(2) {
                segments.push(OutSegment {
                    x1: w[0].0 .0,
                    y1: w[0].0 .1,
                    x2: w[1].0 .0,
                    y2: w[1].0 .1,
                    hidden: !(w[0].1 || w[1].1),
                    kind: "section",
                });
            }

            if cfg.diagonals {
                let p_rim = center.add(e1.scale(r_sec));
                let (ox, oy, _) = cam.transform(V3(0., 0., 0.));
                let (cx, cy, _) = cam.transform(center);
                let (px, py, _) = cam.transform(p_rim);
                for (x1, y1, x2, y2) in [
                    (ox, oy, cx, cy),
                    (cx, cy, px, py),
                    (ox, oy, px, py),
                ] {
                    segments.push(OutSegment {
                        x1,
                        y1,
                        x2,
                        y2,
                        hidden: true,
                        kind: "aux",
                    });
                }
                vertices.push(OutVertex { x: cx, y: cy, label: "O′".into(), hidden: false });
                vertices.push(OutVertex { x: px, y: py, label: "P".into(), hidden: false });
            }
        }
    }

    Scene3DOut {
        faces,
        segments,
        vertices,
        sphere,
        volume: (4. / 3.) * PI * r * r * r,
        surface_area: 4. * PI * r * r,
        sphere_r: r,
        section_area,
        section_radius,
        section_sides: 0,
        net_names: vec!["球面截面"],
    }
}

fn compute_revolution_solid(cfg: &SolidConfig, cam: &Camera3D, light: V3) -> Scene3DOut {
    let h = cfg.dim_a.unwrap_or(2.2).max(0.5);
    let r1 = cfg.dim_b.unwrap_or(1.2).max(0.2);
    let r2 = cfg.dim_c.unwrap_or(0.55).max(0.15);
    let preset = cfg.net % 4;
    let sweep = if cfg.unfold <= 0.005 {
        0.0
    } else {
        (cfg.unfold * TAU).clamp(0.05, TAU)
    };
    let is_full = sweep >= TAU - 1e-3;

    let profile_r = |u: f64| -> f64 {
        match preset {
            0 => (r1 + (r2 - r1) * u).max(0.0), // frustum (圆台)
            1 => r1 * (1. - (2. * u - 1.).abs()).max(0.0), // double cone (双锥体)
            2 => r1 * u.max(0.).sqrt(), // paraboloid (旋转抛物面)
            _ => ((0.55 * r1 + 0.45 * r2) + 0.32 * r1 * (1.75 * PI * u - 0.5).sin()).max(0.12),
        }
    };
    let z_at = |u: f64| -h * 0.5 + h * u;

    // Volume & surface area via Simpson/trapezoidal numerical integration (scaled by sweep/TAU)
    let n_int = 128usize;
    let dz = h / n_int as f64;
    let mut vol_full = 0.;
    let mut lat_area_full = 0.;
    for k in 0..n_int {
        let u0 = k as f64 / n_int as f64;
        let u1 = (k + 1) as f64 / n_int as f64;
        let ra = profile_r(u0);
        let rb = profile_r(u1);
        vol_full += PI * dz * (ra * ra + ra * rb + rb * rb) / 3.;
        let ds = dz.hypot(rb - ra);
        lat_area_full += PI * (ra + rb) * ds;
    }
    let frac = if sweep <= 0.005 { 1.0 } else { sweep / TAU };
    let r_bot = profile_r(0.);
    let r_top = profile_r(1.);
    let cap_area = PI * (r_bot * r_bot + r_top * r_top);
    let volume = vol_full * frac;
    let surface_area = (lat_area_full + cap_area) * frac;
    let max_r = (0..=32).map(|k| profile_r(k as f64 / 32.)).fold(0.0f64, f64::max);
    let sphere_r = max_r.hypot(h * 0.5);

    let mut faces = Vec::new();
    let mut segments = Vec::new();

    let n_z = 22usize;
    let n_phi = ((sweep / TAU) * 36.0).ceil().max(1.0) as usize;
    let vdir = cam.view_dir();

    // Axis of revolution (Z-axis)
    if cfg.diagonals || sweep < TAU - 0.02 {
        let p0 = cam.transform(V3(0., 0., -h * 0.6));
        let p1 = cam.transform(V3(0., 0., h * 0.6));
        segments.push(OutSegment {
            x1: p0.0,
            y1: p0.1,
            x2: p1.0,
            y2: p1.1,
            hidden: is_full,
            kind: "aux",
        });
    }

    // Generatrix curve at phi = 0 (always highlighted if partial sweep)
    for k in 0..n_z {
        let u0 = k as f64 / n_z as f64;
        let u1 = (k + 1) as f64 / n_z as f64;
        let a = cam.transform(V3(profile_r(u0), 0., z_at(u0)));
        let b = cam.transform(V3(profile_r(u1), 0., z_at(u1)));
        segments.push(OutSegment {
            x1: a.0,
            y1: a.1,
            x2: b.0,
            y2: b.1,
            hidden: false,
            kind: if sweep < TAU - 0.02 { "crease" } else { "edge" },
        });
    }

    if sweep > 0.005 {
        // Swept quad patches with Lambert shading
        for iz in 0..n_z {
            let u0 = iz as f64 / n_z as f64;
            let u1 = (iz + 1) as f64 / n_z as f64;
            let (za, zb) = (z_at(u0), z_at(u1));
            let (ra, rb) = (profile_r(u0), profile_r(u1));
            for ip in 0..n_phi {
                let p0 = sweep * ip as f64 / n_phi as f64;
                let p1 = sweep * (ip + 1) as f64 / n_phi as f64;
                let v00 = V3(ra * p0.cos(), ra * p0.sin(), za);
                let v10 = V3(ra * p1.cos(), ra * p1.sin(), za);
                let v11 = V3(rb * p1.cos(), rb * p1.sin(), zb);
                let v01 = V3(rb * p0.cos(), rb * p0.sin(), zb);
                let t00 = cam.transform(v00);
                let t10 = cam.transform(v10);
                let t11 = cam.transform(v11);
                let t01 = cam.transform(v01);
                let avg_d = 0.25 * (t00.2 + t10.2 + t11.2 + t01.2);
                let n = v10.sub(v00).cross(v01.sub(v00)).unit();
                let lum = 0.35 + 0.65 * n.dot(light).abs();
                faces.push(ProjFace {
                    poly2d: vec![(t00.0, t00.1), (t10.0, t10.1), (t11.0, t11.1), (t01.0, t01.1)],
                    depth_plane: None,
                    avg_depth: avg_d,
                    lum,
                    kind: "face",
                });
            }
        }
        // Bottom & top rim rings (solid front / dashed back)
        for u in [0.0_f64, 1.0_f64] {
            let rr = profile_r(u);
            if rr < 0.02 {
                continue;
            }
            let z = z_at(u);
            let nr = n_phi.max(12);
            for k in 0..nr {
                let a0 = sweep * k as f64 / nr as f64;
                let a1 = sweep * (k + 1) as f64 / nr as f64;
                let p0 = V3(rr * a0.cos(), rr * a0.sin(), z);
                let p1 = V3(rr * a1.cos(), rr * a1.sin(), z);
                let t0 = cam.transform(p0);
                let t1 = cam.transform(p1);
                let rad_n = V3((a0 + a1).scale_cos_mid(), (a0 + a1).scale_sin_mid(), 0.);
                let vis = (u > 0.5 && vdir.2 > 0.05)
                    || (u < 0.5 && vdir.2 < -0.05)
                    || rad_n.dot(vdir) >= -1e-3;
                segments.push(OutSegment {
                    x1: t0.0,
                    y1: t0.1,
                    x2: t1.0,
                    y2: t1.1,
                    hidden: !vis,
                    kind: "edge",
                });
            }
        }
        // Sweeping front edge highlight for partial revolution
        if !is_full {
            for k in 0..n_z {
                let u0 = k as f64 / n_z as f64;
                let u1 = (k + 1) as f64 / n_z as f64;
                let a = cam.transform(V3(
                    profile_r(u0) * sweep.cos(),
                    profile_r(u0) * sweep.sin(),
                    z_at(u0),
                ));
                let b = cam.transform(V3(
                    profile_r(u1) * sweep.cos(),
                    profile_r(u1) * sweep.sin(),
                    z_at(u1),
                ));
                segments.push(OutSegment {
                    x1: a.0,
                    y1: a.1,
                    x2: b.0,
                    y2: b.1,
                    hidden: false,
                    kind: "cut",
                });
            }
        }
    }

    faces.sort_by(|a, b| a.avg_depth.total_cmp(&b.avg_depth));

    // Optional horizontal cross-section disk
    let mut section_area = None;
    let mut section_radius = None;
    if cfg.section {
        let z_sec = cfg.sec_offset.clamp(-h * 0.48, h * 0.48);
        let u_sec = ((z_sec + h * 0.5) / h).clamp(0., 1.);
        let r_sec = profile_r(u_sec);
        if r_sec > 0.02 {
            section_radius = Some(r_sec);
            section_area = Some(PI * r_sec * r_sec * frac);
            let ns = 48usize;
            let mut poly2d = Vec::with_capacity(ns + 1);
            let mut ring = Vec::with_capacity(ns + 1);
            if !is_full {
                let c0 = cam.transform(V3(0., 0., z_sec));
                poly2d.push((c0.0, c0.1));
            }
            for k in 0..=ns {
                let a = sweep * k as f64 / ns as f64;
                let p = V3(r_sec * a.cos(), r_sec * a.sin(), z_sec);
                let pr = cam.transform(p);
                if k < ns || !is_full {
                    poly2d.push((pr.0, pr.1));
                }
                ring.push((pr, V3(a.cos(), a.sin(), 0.).dot(vdir) >= -1e-3));
            }
            faces.push(ProjFace {
                poly2d,
                depth_plane: None,
                avg_depth: 100.,
                lum: 0.8,
                kind: "section",
            });
            for w in ring.windows(2) {
                segments.push(OutSegment {
                    x1: w[0].0 .0,
                    y1: w[0].0 .1,
                    x2: w[1].0 .0,
                    y2: w[1].0 .1,
                    hidden: !(w[0].1 || w[1].1),
                    kind: "section",
                });
            }
        }
    }

    let vertices = vec![
        {
            let p = cam.transform(V3(0., 0., -h * 0.5));
            OutVertex { x: p.0, y: p.1, label: "O".into(), hidden: is_full }
        },
        {
            let p = cam.transform(V3(0., 0., h * 0.5));
            OutVertex { x: p.0, y: p.1, label: "O₁".into(), hidden: false }
        },
    ];

    Scene3DOut {
        faces,
        segments,
        vertices,
        sphere: if cfg.sphere {
            Some(project_sphere(V3(0., 0., 0.), sphere_r, cam))
        } else {
            None
        },
        volume,
        surface_area,
        sphere_r,
        section_area,
        section_radius,
        section_sides: 0,
        net_names: vec!["圆台", "双锥体", "旋转抛物面", "曲线花瓶"],
    }
}

trait HalfTrig {
    fn scale_cos_mid(self) -> f64;
    fn scale_sin_mid(self) -> f64;
}
impl HalfTrig for f64 {
    fn scale_cos_mid(self) -> f64 {
        (0.5 * self).cos()
    }
    fn scale_sin_mid(self) -> f64 {
        (0.5 * self).sin()
    }
}

fn project_sphere(center: V3, r: f64, cam: &Camera3D) -> OutSphere {
    let (cx, cy, cz) = cam.transform(center);
    let r_proj = r * cam.zoom;
    let n = 72usize;
    let mut eq_solid = Vec::new();
    let mut eq_dashed = Vec::new();
    for k in 0..=n {
        let ang = TAU * k as f64 / n as f64;
        let p = V3(center.0 + r * ang.cos(), center.1 + r * ang.sin(), center.2);
        let (px, py, pz) = cam.transform(p);
        if pz >= cz - 1e-4 {
            eq_solid.push((px, py));
        } else {
            eq_dashed.push((px, py));
        }
    }
    OutSphere {
        cx,
        cy,
        r: r_proj,
        eq_solid,
        eq_dashed,
    }
}

fn compute_curved_solid(cfg: &SolidConfig, cam: &Camera3D, light: V3) -> Scene3DOut {
    let is_cyl = cfg.kind == "cylinder";
    let r = cfg.dim_a.unwrap_or(if is_cyl { 1.0 } else { 1.1 }).max(0.3);
    let h = cfg.dim_b.unwrap_or(if is_cyl { 2.2 } else { 2.3 }).max(0.4);
    let z_bot = -h * 0.5;
    let z_top = h * 0.5;
    let n_seg = 64usize;
    let vdir = cam.view_dir();

    let mut segments = Vec::new();
    let mut faces = Vec::new();

    // Base & (optional) top circular rims split into front solid / back dashed
    let add_rim = |z: f64, is_top: bool, segs: &mut Vec<OutSegment>| {
        let mut pts = Vec::with_capacity(n_seg + 1);
        for k in 0..=n_seg {
            let a = TAU * k as f64 / n_seg as f64;
            let p = V3(r * a.cos(), r * a.sin(), z);
            let n = V3(a.cos(), a.sin(), 0.);
            let vis = if is_top && vdir.2 > 0.01 {
                true
            } else if !is_top && vdir.2 < -0.01 {
                true
            } else {
                n.dot(vdir) >= -1e-4
            };
            pts.push((cam.transform(p), vis));
        }
        for w in pts.windows(2) {
            segs.push(OutSegment {
                x1: w[0].0 .0,
                y1: w[0].0 .1,
                x2: w[1].0 .0,
                y2: w[1].0 .1,
                hidden: !(w[0].1 || w[1].1),
                kind: "edge",
            });
        }
    };
    add_rim(z_bot, false, &mut segments);
    if is_cyl {
        add_rim(z_top, true, &mut segments);
    }

    // Silhouette generators perpendicular to XY projection of view vector
    let hxy = V3(vdir.0, vdir.1, 0.);
    let perp = if hxy.len() > 1e-4 {
        V3(-hxy.1, hxy.0, 0.).unit()
    } else {
        V3(1., 0., 0.)
    };
    let b1 = V3(perp.0 * r, perp.1 * r, z_bot);
    let b2 = V3(-perp.0 * r, -perp.1 * r, z_bot);
    if is_cyl {
        let t1 = V3(perp.0 * r, perp.1 * r, z_top);
        let t2 = V3(-perp.0 * r, -perp.1 * r, z_top);
        for (a, b) in [(b1, t1), (b2, t2)] {
            let p0 = cam.transform(a);
            let p1 = cam.transform(b);
            segments.push(OutSegment {
                x1: p0.0,
                y1: p0.1,
                x2: p1.0,
                y2: p1.1,
                hidden: false,
                kind: "edge",
            });
        }
        let body2d = vec![
            (cam.transform(b1).0, cam.transform(b1).1),
            (cam.transform(b2).0, cam.transform(b2).1),
            (cam.transform(t2).0, cam.transform(t2).1),
            (cam.transform(t1).0, cam.transform(t1).1),
        ];
        faces.push(ProjFace {
            poly2d: body2d,
            depth_plane: None,
            avg_depth: 0.,
            lum: 0.45 + 0.4 * hxy.unit().dot(light).abs(),
            kind: "face",
        });
    } else {
        let apex = V3(0., 0., z_top);
        for b in [b1, b2] {
            let p0 = cam.transform(b);
            let p1 = cam.transform(apex);
            segments.push(OutSegment {
                x1: p0.0,
                y1: p0.1,
                x2: p1.0,
                y2: p1.1,
                hidden: false,
                kind: "edge",
            });
        }
        let body2d = vec![
            (cam.transform(b1).0, cam.transform(b1).1),
            (cam.transform(b2).0, cam.transform(b2).1),
            (cam.transform(apex).0, cam.transform(apex).1),
        ];
        faces.push(ProjFace {
            poly2d: body2d,
            depth_plane: None,
            avg_depth: 0.,
            lum: 0.45 + 0.4 * hxy.unit().dot(light).abs(),
            kind: "face",
        });
    }

    if cfg.diagonals {
        let p0 = cam.transform(V3(0., 0., z_bot));
        let p1 = cam.transform(V3(0., 0., z_top));
        segments.push(OutSegment {
            x1: p0.0,
            y1: p0.1,
            x2: p1.0,
            y2: p1.1,
            hidden: true,
            kind: "aux",
        });
    }

    let vertices = if is_cyl {
        let (x0, y0, _) = cam.transform(V3(0., 0., z_bot));
        let (x1, y1, _) = cam.transform(V3(0., 0., z_top));
        vec![
            OutVertex { x: x0, y: y0, label: "O".into(), hidden: true },
            OutVertex { x: x1, y: y1, label: "O₁".into(), hidden: false },
        ]
    } else {
        let (x0, y0, _) = cam.transform(V3(0., 0., z_bot));
        let (x1, y1, _) = cam.transform(V3(0., 0., z_top));
        vec![
            OutVertex { x: x0, y: y0, label: "O".into(), hidden: true },
            OutVertex { x: x1, y: y1, label: "P".into(), hidden: false },
        ]
    };

    let (vol, sa, sr, sc) = if is_cyl {
        (
            PI * r * r * h,
            2. * PI * r * (r + h),
            (r * r + (h * 0.5) * (h * 0.5)).sqrt(),
            V3(0., 0., 0.),
        )
    } else {
        let slant = (r * r + h * h).sqrt();
        let zc = z_bot + (h * h - r * r) / (2. * h);
        (
            PI * r * r * h / 3.,
            PI * r * (r + slant),
            (z_top - zc).abs(),
            V3(0., 0., zc),
        )
    };

    let sphere = if cfg.sphere {
        Some(project_sphere(sc, sr, cam))
    } else {
        None
    };

    Scene3DOut {
        faces,
        segments,
        vertices,
        sphere,
        volume: vol,
        surface_area: sa,
        sphere_r: sr,
        section_area: None,
        section_radius: None,
        section_sides: 0,
        net_names: vec!["曲面示意"],
    }
}

fn fmt_metric(v: f64) -> (String, String) {
    let ex = symbolic::format_exact(v);
    let num = format!("{v:.3}").trim_end_matches('0').trim_end_matches('.').to_owned();
    if !ex.is_empty() {
        (ex, num)
    } else {
        (num.clone(), num)
    }
}

pub fn render_3d_json(cfg_json: &str) -> String {
    let cfg = parse_config(cfg_json);
    let sc = compute_hlr_scene(&cfg);
    let mut out = String::with_capacity(4096);
    out.push_str("{\"faces\":[");
    for (i, f) in sc.faces.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "{{\"kind\":\"{}\",\"lum\":{:.3},\"pts\":[", f.kind, f.lum);
        for (k, &(x, y)) in f.poly2d.iter().enumerate() {
            if k > 0 {
                out.push(',');
            }
            let _ = write!(out, "[{x:.4},{y:.4}]");
        }
        out.push_str("]}");
    }
    out.push_str("],\"segments\":[");
    for (i, s) in sc.segments.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"x1\":{:.4},\"y1\":{:.4},\"x2\":{:.4},\"y2\":{:.4},\"hidden\":{},\"kind\":\"{}\"}}",
            s.x1, s.y1, s.x2, s.y2, s.hidden, s.kind
        );
    }
    out.push_str("],\"vertices\":[");
    for (i, v) in sc.vertices.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"x\":{:.4},\"y\":{:.4},\"label\":\"{}\",\"hidden\":{}}}",
            v.x, v.y, v.label, v.hidden
        );
    }
    out.push_str("],\"sphere\":");
    if let Some(sp) = sc.sphere {
        let _ = write!(out, "{{\"cx\":{:.4},\"cy\":{:.4},\"r\":{:.4},\"eqSolid\":[", sp.cx, sp.cy, sp.r);
        for (k, &(x, y)) in sp.eq_solid.iter().enumerate() {
            if k > 0 {
                out.push(',');
            }
            let _ = write!(out, "[{x:.4},{y:.4}]");
        }
        out.push_str("],\"eqDashed\":[");
        for (k, &(x, y)) in sp.eq_dashed.iter().enumerate() {
            if k > 0 {
                out.push(',');
            }
            let _ = write!(out, "[{x:.4},{y:.4}]");
        }
        out.push_str("]}");
    } else {
        out.push_str("null");
    }
    let (v_ex, _) = fmt_metric(sc.volume);
    let (s_ex, _) = fmt_metric(sc.surface_area);
    let (r_ex, _) = fmt_metric(sc.sphere_r);
    let sec_ex = sc.section_area.map(|a| fmt_metric(a).0).unwrap_or_default();
    let sec_r_ex = sc.section_radius.map(|a| fmt_metric(a).0).unwrap_or_default();
    let _ = write!(
        out,
        ",\"metrics\":{{\"volume\":\"{}\",\"surfaceArea\":\"{}\",\"sphereR\":\"{}\",\"sectionArea\":\"{}\",\"sectionRadius\":\"{}\",\"sectionSides\":{}}},\"netNames\":[",
        v_ex, s_ex, r_ex, sec_ex, sec_r_ex, sc.section_sides
    );
    for (i, nm) in sc.net_names.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "\"{nm}\"");
    }
    out.push_str("]}");
    out
}

pub fn export_3d_tikz(cfg_json: &str) -> String {
    let cfg = parse_config(cfg_json);
    let sc = compute_hlr_scene(&cfg);
    let mut out = String::new();
    out.push_str("\\documentclass[tikz,border=6pt]{standalone}\n");
    out.push_str("\\usepackage{tikz}\n");
    out.push_str("\\begin{document}\n");
    out.push_str("\\begin{tikzpicture}[scale=1.6, line cap=round, line join=round]\n");
    for f in &sc.faces {
        if f.poly2d.len() < 3 {
            continue;
        }
        let fill = if f.kind == "section" {
            "fill=orange!28, fill opacity=0.6"
        } else {
            "fill=blue!12, fill opacity=0.32"
        };
        let _ = write!(out, "  \\fill[{fill}] ");
        for (k, &(x, y)) in f.poly2d.iter().enumerate() {
            if k > 0 {
                out.push_str(" -- ");
            }
            let _ = write!(out, "({x:.3},{y:.3})");
        }
        out.push_str(" -- cycle;\n");
    }
    if let Some(sp) = &sc.sphere {
        let _ = writeln!(
            out,
            "  \\draw[cyan!70!black, thin] ({:.3},{:.3}) circle ({:.3});",
            sp.cx, sp.cy, sp.r
        );
        if sp.eq_dashed.len() >= 2 {
            let _ = write!(out, "  \\draw[cyan!70!black, dashed, thin] ");
            for (k, &(x, y)) in sp.eq_dashed.iter().enumerate() {
                if k > 0 {
                    out.push_str(" -- ");
                }
                let _ = write!(out, "({x:.3},{y:.3})");
            }
            out.push_str(";\n");
        }
        if sp.eq_solid.len() >= 2 {
            let _ = write!(out, "  \\draw[cyan!70!black, thin] ");
            for (k, &(x, y)) in sp.eq_solid.iter().enumerate() {
                if k > 0 {
                    out.push_str(" -- ");
                }
                let _ = write!(out, "({x:.3},{y:.3})");
            }
            out.push_str(";\n");
        }
    }
    for s in &sc.segments {
        let style = match (s.kind, s.hidden) {
            ("crease", _) => "cyan!70!black, thick",
            ("cut", _) => "red!70!black, dashed",
            ("section", _) => "orange!85!black, very thick",
            ("aux", true) => "purple!75!black, dashed",
            ("aux", false) => "purple!75!black, thick",
            (_, true) => "black!65, dashed",
            (_, false) => "black, thick",
        };
        let _ = writeln!(
            out,
            "  \\draw[{style}] ({:.3},{:.3}) -- ({:.3},{:.3});",
            s.x1, s.y1, s.x2, s.y2
        );
    }
    for v in &sc.vertices {
        let _ = writeln!(
            out,
            "  \\node[font=\\small] at ({:.3},{:.3}) {{{}}};",
            v.x + 0.14,
            v.y + 0.14,
            v.label
        );
    }
    out.push_str("\\end{tikzpicture}\n\\end{document}\n");
    out
}
