//! A surface seam is local to one closed branch. Its pull direction does not
//! flatten the visible cut: it only defines the projection for a height field.
use super::*;
use glam::Vec2;

#[path = "smart_draw.rs"]
mod smart_draw;

/// Preserve world coordinates and all source surfaces. `resolve` verifies that
/// extra shells actually touch the cut body before assigning them to a side.
fn surface_input(parts: &[PartMesh]) -> std::borrow::Cow<'_, [PartMesh]> {
    if parts.len() < 2 {
        return std::borrow::Cow::Borrowed(parts);
    }
    let mut mesh = Mesh::default();
    for part in parts {
        let offset = mesh.v.len() as u32;
        mesh.v.extend_from_slice(&part.mesh.v);
        mesh.t
            .extend(part.mesh.t.iter().map(|t| t.map(|i| i + offset)));
    }
    std::borrow::Cow::Owned(vec![PartMesh {
        name: parts[0].name.clone(),
        mesh,
    }])
}

/// Complete one or more hand-drawn strokes into a closed surface seam. Each
/// stroke is measured along its own length; gaps between strokes are never
/// drawn, reversed or rotated strokes align, and the seam stays editable.
pub fn surface_seam_from_strokes(
    parts: &[PartMesh],
    strokes: &[Vec<Vec3>],
    view_dir: Vec3,
) -> Result<SurfaceSeam, String> {
    smart_draw::surface_seam_from_strokes(&surface_input(parts), strokes, view_dir)
}

pub fn surface_seam_from_stroke(
    parts: &[PartMesh],
    points: &[Vec3],
    view_dir: Vec3,
) -> Result<SurfaceSeam, String> {
    surface_seam_from_strokes(parts, &[points.to_vec()], view_dir)
}

#[derive(Clone, Debug)]
pub struct SurfaceSeam {
    pub spec: CutSpec,
    /// Cyclic, ordered world-space surface knots. Do not repeat the first knot.
    pub points: Vec<Vec3>,
}

fn seam(label: &str, points: Vec<Vec3>, normal: Vec3) -> SurfaceSeam {
    let p = SplitParams::default();
    let origin = points.iter().sum::<Vec3>() / points.len() as f32;
    SurfaceSeam {
        spec: CutSpec {
            id: 0,
            label: label.to_owned(),
            origin,
            normal,
            radius_mm: None,
            joint: JointKind::SquarePegAuto,
            radial_clear: p.radial_clear,
            axial_clear: p.axial_clear,
            chamfer: p.chamfer,
            min_wall: p.min_wall,
        },
        points,
    }
}

fn check_points(points: &[Vec3]) -> Result<(), String> {
    if !(4..=128).contains(&points.len()) || !points.iter().all(|p| p.is_finite()) {
        return Err("A closed seam needs 4–128 finite points".into());
    }
    Ok(())
}

/// Use PCA only to initialize the joint direction. All original heights survive.
pub fn surface_seam_from_points(
    parts: &[PartMesh],
    points: &[Vec3],
) -> Result<SurfaceSeam, String> {
    let grouped = surface_input(parts);
    let [source] = grouped.as_ref() else {
        return Err("Select one connected body".into());
    };
    check_points(points)?;
    let (c, ev, axes) = stroke_pca(points);
    let (lo, hi) = source.mesh.bbox().ok_or("Empty body")?;
    if ev[1] < 1e-4 {
        return Err("Trace around the joint, not along a line".into());
    }
    let mut n = axes[0];
    if n.dot(c - (lo + hi) * 0.5) < 0. {
        n = -n;
    }
    let s = seam("Manual seam", points.to_vec(), n);
    if parts.len() > 1 {
        resolve(&source.mesh, &s)?;
    } else {
        Field::fit(&s)?;
    }
    Ok(s)
}

// A quadratic trend keeps large-scale bends smooth. Interpolating its residual
// separately lets a dragged knot change the boundary locally without flattening
// all other knots. Coordinates are normalized for tiny and large models alike.
struct Field {
    origin: Vec3,
    n: Vec3,
    u: Vec3,
    v: Vec3,
    scale: f32,
    limit: f32,
    coeff: [f32; 6],
    offsets: Vec<(Vec2, f32)>,
}
fn terms(p: Vec2) -> [f32; 6] {
    [1., p.x, p.y, p.x * p.y, p.x * p.x, p.y * p.y]
}
impl Field {
    fn xy(&self, d: Vec3) -> Vec2 {
        Vec2::new(d.dot(self.u), d.dot(self.v)) / self.scale
    }
    fn base(&self, p: Vec2) -> f32 {
        self.coeff
            .into_iter()
            .zip(terms(p))
            .map(|(a, b)| a * b)
            .sum()
    }
    fn fit(s: &SurfaceSeam) -> Result<Self, String> {
        check_points(&s.points)?;
        let n = s
            .spec
            .normal
            .try_normalize()
            .ok_or("Invalid insertion axis")?;
        let origin = s.points.iter().sum::<Vec3>() / s.points.len() as f32;
        let scale = s
            .points
            .iter()
            .map(|p| p.distance(origin))
            .fold(0., f32::max);
        if !scale.is_finite() || scale < 1. || !s.spec.origin.is_finite() {
            return Err("Invalid seam bounds".into());
        }
        let [u, v, _] = plane_basis(n);
        let mut f = Self {
            origin,
            n,
            u,
            v,
            scale,
            limit: 0.,
            coeff: [0.; 6],
            offsets: vec![],
        };
        let mut m = [[0f64; 7]; 6];
        for &p in &s.points {
            let d = p - origin;
            let q = f.xy(d);
            let z = d.dot(n);
            f.limit = f.limit.max(z.abs());
            if f.offsets.iter().any(|&(r, _)| q.distance(r) * scale < 0.04) {
                return Err("Duplicate or folded seam point".into());
            }
            f.offsets.push((q, z));
            let a = terms(q).map(f64::from);
            for i in 0..6 {
                for j in 0..6 {
                    m[i][j] += a[i] * a[j]
                }
                m[i][6] += a[i] * z as f64;
            }
        }
        let poly: Vec<_> = f.offsets.iter().map(|p| p.0.as_dvec2()).collect();
        let cross = |x: DVec2, y: DVec2, a: DVec2, b: DVec2| {
            (y - x).perp_dot(a - x) * (y - x).perp_dot(b - x) <= 0.
        };
        for (i, (a, b)) in edges(&poly).enumerate() {
            for (j, (c, d)) in edges(&poly).enumerate().skip(i + 2) {
                if i == 0 && j + 1 == poly.len() {
                    continue;
                }
                if a.min(b).cmple(c.max(d)).all()
                    && c.min(d).cmple(a.max(b)).all()
                    && cross(a, b, c, d)
                    && cross(c, d, a, b)
                {
                    return Err("Seam crosses itself; edit knots or change pull direction".into());
                }
            }
        }
        if loop_area(&poly) * f64::from(scale).powi(2) < 1. {
            return Err("Seam is degenerate".into());
        }
        // Ridge regularisation also covers four-point loops and circular sections.
        for (i, row) in m.iter_mut().enumerate() {
            row[i] += 1e-5;
        }
        for i in 0..6 {
            let divisor = m[i][i];
            for x in &mut m[i][i..] {
                *x /= divisor;
            }
            for j in 0..6 {
                if j == i {
                    continue;
                }
                let factor = m[j][i];
                for k in i..7 {
                    m[j][k] -= factor * m[i][k];
                }
            }
        }
        f.coeff = m.map(|row| row[6] as f32);
        for i in 0..f.offsets.len() {
            f.offsets[i].1 -= f.base(f.offsets[i].0)
        }
        f.limit += scale * 0.25;
        Ok(f)
    }
    fn signed(&self, p: Vec3) -> f32 {
        let d = p - self.origin;
        let z = d.dot(self.n);
        let q = self.xy(d);
        if q.length_squared() > 6.25 {
            return z;
        }
        let mut num = 0.;
        let mut den = 0.;
        for &(r, h) in &self.offsets {
            let w = 1. / q.distance_squared(r).max(1e-12);
            num += h * w;
            den += w;
        }
        let fade = (2.5 - q.length()).clamp(0., 1.);
        z - fade * (self.base(q) + num / den).clamp(-self.limit, self.limit)
    }
}

type Edge = (u32, u32);
fn edge(a: u32, b: u32) -> Edge {
    (a.min(b), a.max(b))
}
fn crossing(m: &Mesh, d: &[f32], (i, j): Edge) -> Vec3 {
    let (a, b) = (d[i as usize], d[j as usize]);
    m.v[i as usize].lerp(m.v[j as usize], a / (a - b))
}

/// Trace by source edge identity, not by quantized point position. A second
/// branch crossing the same implicit sheet has its own independent cycle.
fn rings(m: &Mesh, d: &[f32]) -> Result<Vec<Vec<Edge>>, String> {
    let mut next = HashMap::new();
    let mut starts = vec![];
    for &[a, b, c] in &m.t {
        let (i, j, k) = (d[a as usize] > 0., d[b as usize] > 0., d[c as usize] > 0.);
        if i == j && j == k {
            continue;
        }
        let (x, y, z, positive) = if i == j {
            (c, a, b, k)
        } else if i == k {
            (b, c, a, j)
        } else {
            (a, b, c, i)
        };
        let (s, e) = if positive {
            (edge(x, y), edge(x, z))
        } else {
            (edge(x, z), edge(x, y))
        };
        if next.insert(s, e).is_some() {
            return Err("Branched seam on non-manifold surface".into());
        }
        starts.push(s);
    }
    let mut out = vec![];
    for start in starts {
        if !next.contains_key(&start) {
            continue;
        }
        let mut current = start;
        let mut ring = vec![];
        loop {
            ring.push(current);
            current = next
                .remove(&current)
                .ok_or("Open seam; repair the source mesh")?;
            if current == start {
                break;
            }
        }
        out.push(ring);
    }
    Ok(out)
}
fn distances(m: &Mesh, f: impl Fn(Vec3) -> f32) -> Vec<f32> {
    m.v.iter()
        .map(|&p| {
            let v = f(p);
            if v.abs() < 0.00015 {
                0.00015
            } else {
                v
            }
        })
        .collect()
}

// Map handles to cumulative arc distance. Only one complete, monotonic trip
// around the rim is a loop; clicking a short open arc must not detach a limb.
fn follows_ring(points: &[Vec3], ring: &[Vec3]) -> bool {
    let mut distances = vec![];
    let mut total = 0.;
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        distances.push(total);
        total += a.distance(b);
    }
    if total < 1. {
        return false;
    }
    let mut at = vec![];
    for &p in points {
        let mut best = (f32::MAX, 0.);
        for (i, &a) in ring.iter().enumerate() {
            let d = ring[(i + 1) % ring.len()] - a;
            let t = ((p - a).dot(d) / d.length_squared().max(1e-14)).clamp(0., 1.);
            let error = (a + d * t).distance_squared(p);
            if error < best.0 {
                best = (error, distances[i] + d.length() * t);
            }
        }
        if best.0 > 0.35 * 0.35 {
            return false;
        }
        at.push(best.1 / total);
    }
    let mut winding = 0.;
    for (&a, &b) in at.iter().zip(at.iter().cycle().skip(1)) {
        let d = (b - a + 0.5).rem_euclid(1.) - 0.5;
        if d.abs() > 0.45 || d.abs() < 1e-6 || winding * d < 0. {
            return false;
        }
        winding += d;
    }
    (winding.abs() - 1.).abs() < 1e-4
}

fn resolve(m: &Mesh, s: &SurfaceSeam) -> Result<(Mesh, Mesh, Vec<u32>), String> {
    let f = Field::fit(s)?;
    let d = distances(m, |p| f.signed(p));
    let mut matches = vec![];
    for ring in rings(m, &d)? {
        let q: Vec<_> = ring.iter().map(|&e| crossing(m, &d, e)).collect();
        // No section may steal a handle. Require every click on the same rim.
        if follows_ring(&s.points, &q) {
            matches.push(ring);
        }
    }
    let [ring] = matches.as_slice() else {
        return Err(
            "Knots must follow a single separating loop. Adjust the path or pull direction".into(),
        );
    };
    open_ring(m, &d, ring)
}

fn open_ring(m: &Mesh, d: &[f32], ring: &[Edge]) -> Result<(Mesh, Mesh, Vec<u32>), String> {
    // Vertex components across uncut edges identify the two sides even when a
    // bent limb crosses the sheet again far from the selected joint.
    let nv = m.v.len() as u32;
    let ids: HashMap<_, _> = ring
        .iter()
        .enumerate()
        .map(|(k, &e)| (e, nv + k as u32))
        .collect();
    let mut up: Vec<_> = (0..nv).collect();
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while i != parent[i as usize] {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    }
    let opposite = |a: u32, b: u32| (d[a as usize] > 0.) != (d[b as usize] > 0.);
    for &t in &m.t {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if opposite(a, b) && ids.contains_key(&edge(a, b)) {
                continue;
            }
            let r = root(&mut up, a);
            up[r as usize] = root(&mut up, b);
        }
    }
    let (a, b) = ring[0];
    let (a, b) = if d[a as usize] < 0. { (a, b) } else { (b, a) };
    let (a, b) = (root(&mut up, a), root(&mut up, b));
    if a == b {
        return Err("This seam does not separate the body".into());
    }
    for k in 0..nv {
        up[k as usize] = root(&mut up, k);
    }
    let mut left = Mesh {
        v: m.v.clone(),
        t: vec![],
    };
    left.v.extend(ring.iter().map(|&e| crossing(m, d, e)));
    let mut right = Mesh {
        v: left.v.clone(),
        t: vec![],
    };
    let mut details: HashMap<u32, Vec<[u32; 3]>> = HashMap::new();
    for &t in &m.t {
        let side = t.map(|k| up[k as usize]);
        if side[0] == side[1] && side[1] == side[2] {
            if side[0] == a {
                left.t.push(t)
            } else if side[0] == b {
                right.t.push(t)
            } else {
                details.entry(side[0]).or_default().push(t);
            }
            continue;
        }
        let k = if side[0] == side[1] {
            2
        } else if side[0] == side[2] {
            1
        } else {
            0
        };
        let (i, j, l) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        let x = *ids.get(&edge(i, j)).ok_or("Open seam")?;
        let y = *ids.get(&edge(i, l)).ok_or("Open seam")?;
        let (one, two) = if side[k] == a {
            (&mut left, &mut right)
        } else {
            (&mut right, &mut left)
        };
        one.t.push([i, x, y]);
        two.t.extend([[x, j, l], [x, l, y]]);
    }
    if !details.is_empty() {
        crate::seam_sweep::attach_details(&mut left, &mut right, details.into_values(), d)?;
    }
    let rim = (nv..left.v.len() as u32).collect();
    Ok((left, right, rim))
}

fn proposal(
    m: &Mesh,
    label: &str,
    center: Vec3,
    n: Vec3,
    radius: f32,
    shape: impl Fn(Vec3) -> f32,
) -> Option<SurfaceSeam> {
    let distances = distances(m, shape);
    let ring = rings(m, &distances)
        .ok()?
        .into_iter()
        .filter_map(|r| {
            let q: Vec<_> = r.into_iter().map(|e| crossing(m, &distances, e)).collect();
            let mut lo = q[0];
            let mut hi = q[0];
            for &p in &q {
                lo = lo.min(p);
                hi = hi.max(p);
            }
            let span = (hi - lo).length();
            let score = center.distance((lo + hi) * 0.5);
            (span > radius * 1.3 && span < radius * 4.6 && score < radius).then_some((score, q))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))?
        .1;
    // Keep a sparse, ordered set of real surface points, not a projection or
    // straight chords through detail. Uniform arc distance avoids density bias.
    let mut lengths = Vec::with_capacity(ring.len());
    let mut length = 0.;
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        lengths.push(length);
        length += a.distance(b);
    }
    let mut points = vec![];
    for k in 0..24 {
        let target = length * k as f32 / 24.;
        let i = lengths.partition_point(|&d| d < target).min(ring.len() - 1);
        if points.last() != Some(&ring[i]) {
            points.push(ring[i]);
        }
    }
    let cut = seam(label, points, n);
    Field::fit(&cut).ok()?;
    Some(cut)
}

/// Upright figures only. Detect the crotch and armpits as merges in the section
/// tree. Unlike a widest/narrowest caliper, this cannot reward a glove or boot.
pub fn suggest_surface_seams(parts: &[PartMesh]) -> Vec<SurfaceSeam> {
    let [source] = parts else { return vec![] };
    let m = &source.mesh;
    let Some((lo, hi)) = m.bbox() else {
        return vec![];
    };
    if !character_sized(hi - lo) {
        return vec![];
    }
    let zs = z_profile(m);
    fn pair(s: &ZSlice) -> Option<[&Vec<DVec2>; 2]> {
        let other = s.others.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
        (s.major_islands >= 2 && other.0 > 0.50 * s.area).then_some([&s.lp, &other.1])
    }
    // Follow two persistent, similarly sized sections into a common pelvis.
    let Some(hip) = (2..zs.len() - 1).rev().find(|&i| {
        (0.22..0.53).contains(&zs[i].f)
            && (i - 2..=i).all(|j| pair(&zs[j]).is_some())
            && pair(&zs[i + 1]).is_none()
    }) else {
        return vec![];
    };
    let mut thighs = pair(&zs[hip]).unwrap();
    let mid = |l: &Vec<DVec2>| {
        let (a, b) = loop_bbox(l);
        ((a + b) * 0.5).as_vec2().extend(0.)
    };
    let between = mid(thighs[0]) - mid(thighs[1]);
    let axis = if between.x.abs() > between.y.abs() {
        0
    } else {
        1
    };
    let across = Vec3::AXES[axis];
    thighs.sort_by(|a, b| mid(a)[axis].total_cmp(&mid(b)[axis]));
    let neck_index = (hip + 2..zs.len() - 1)
        .filter(|&i| {
            let s = &zs[i];
            (0.55..0.86).contains(&s.f)
                && s.area > 0.
                && s.major_islands == 1
                && s.area < zs[i - 1].area
                && s.area < zs[i + 1].area
                && zs[i + 1..].iter().any(|t| t.area > s.area * 1.25)
        })
        .min_by(|&i, &j| zs[i].area.total_cmp(&zs[j].area));
    let Some(neck) = neck_index else {
        return vec![];
    };
    let valley = &zs[neck];
    let neck_c = valley.bbox_mid().as_vec2().extend(valley.z);
    let (l, h) = loop_bbox(&valley.lp);
    let nr = ((h - l)[axis] as f32) * 0.5;
    if nr < 3. || nr > (hi.z - lo.z) * 0.11 {
        return vec![];
    }
    // Toes generally project forward of the ankles. Infer handedness from the
    // two lower leg profiles, not the camera, the file axes or a fixed pose.
    let mut front = across.cross(Vec3::Z);
    let foot = |s: &ZSlice| pair(s).map(|q| (mid(q[0]) + mid(q[1])) * 0.5);
    // The first profile slice is already above the sole on many figures.
    let sole = z_section_at(m, lo.z + 0.01 * (hi.z - lo.z), lo.z, hi.z - lo.z);
    if foot(&sole)
        .zip(foot(&zs[hip / 2]))
        .is_some_and(|(toe, ankle)| (toe - ankle).dot(front) < 0.)
    {
        front = -front;
    }
    let left = Vec3::Z.cross(front);
    let mut out = vec![];
    // Saddle: dip into the throat in front, rise over the clavicles and
    // follow the nape behind. The circumference is sampled on the actual skin.
    let base = neck_c - Vec3::Z * (0.91 * nr);
    let normal = (Vec3::Z + front * 0.32).normalize();
    if let Some(cut) = proposal(
        m,
        "Neck",
        base - front * (0.25 * nr) + Vec3::Z * (0.3 * nr),
        normal,
        nr,
        |p| {
            let q = p - base;
            q.dot(normal) - 0.26 * q.dot(across).powi(2) / nr
        },
    ) {
        out.push(cut)
    }
    let (pelvis_low, pelvis_high) = (loop_bbox(thighs[0]).1[axis], loop_bbox(thighs[1]).0[axis]);
    let sagittal = ((pelvis_low + pelvis_high) * 0.5) as f32;
    for side in [-1., 1.] {
        let lateral = left * side;
        let sign = lateral[axis];
        let branch = |j: usize| {
            let s = &zs[j];
            s.others
                .iter()
                .filter(|(a, p)| *a < s.area * 0.46 && (mid(p)[axis] - sagittal) * sign > nr * 1.5)
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map(|t| &t.1)
        };
        let Some(i) = (hip + 2..neck)
            .rev()
            .find(|&i| zs[i].f > 0.46 && (i - 2..=i).all(|j| branch(j).is_some()))
        else {
            continue;
        };
        let arm = branch(i).unwrap();
        let (low, high) = loop_bbox(arm);
        let r = 0.5 * (high - low)[axis] as f32;
        let body = loop_bbox(&zs[i].lp);
        let root = if sign > 0. {
            (low[axis] + body.1[axis]) * 0.5
        } else {
            (high[axis] + body.0[axis]) * 0.5
        };
        let mut c = mid(arm);
        c[axis] = root as f32;
        c.z = zs[i].z + 1.45 * r;
        let label = if side < 0. {
            "Right shoulder"
        } else {
            "Left shoulder"
        };
        // Tight lateral cut rising from the axilla; bow out around both
        // pectoral and back muscles rather than cutting into the torso.
        if let Some(cut) = proposal(m, label, c, lateral, r * 1.5, |p| {
            let q = p - c;
            q.dot(lateral) - 0.08 * q.dot(front).powi(2) / r
        }) {
            out.push(cut)
        }
    }
    for side in [-1., 1.] {
        let lateral = left * side;
        let thigh = thighs[usize::from(lateral[axis] > 0.)];
        let r = (loop_area(thigh) / std::f64::consts::PI).sqrt() as f32;
        let mut c = mid(thigh);
        c[axis] = sagittal;
        c.z = zs[hip].z - r * 0.05;
        let n = (lateral * 0.40 - Vec3::Z).normalize();
        let label = if side < 0. { "Right hip" } else { "Left hip" };
        // The inside edge terminates below the merge; the outside follows
        // the trousers up the hip. Keep a bridge between the two rims.
        if let Some(cut) = proposal(
            m,
            label,
            c + lateral * r + Vec3::Z * (0.35 * r),
            n,
            r,
            |p| {
                let q = p - c;
                q.dot(n) - 0.10 * q.dot(front).powi(2) / r
            },
        ) {
            out.push(cut)
        }
    }
    for (i, s) in out.iter_mut().enumerate() {
        s.spec.id = i;
    }
    out
}

/// Arrange on a copy of the assembled result. Keep the parent upright and
/// rotate each detached part peg-up. Fail rather than placing outside the bed.
pub fn arrange_surface_parts(result: &mut MultiSplitResult, build: [f32; 3]) -> Result<(), String> {
    if result.parts.len() != result.reports.len() + 1
        || build.iter().any(|x| !x.is_finite() || *x <= 0.)
    {
        return Err("Invalid bed or assembly".into());
    }
    if result.joint_pairs.len() != result.reports.len() {
        return Err("Missing surface joint ownership".into());
    }
    let mut poses = vec![];
    let mut order = vec![];
    for (i, p) in result.parts.iter().enumerate() {
        // Splitting a child can transfer the old peg elsewhere. Look up the
        // actual owner's outward peg axis, not the cut that first created it.
        let rot = result
            .joint_pairs
            .iter()
            .zip(&result.reports)
            .find(|(pair, _)| pair.peg_part == i)
            .map_or(Quat::IDENTITY, |(_, r)| {
                Quat::from_rotation_arc(-r.plane_normal, Vec3::Z)
            });
        let (lo, hi) = p.part.mesh.v.iter().map(|&q| rot * q).fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(l, h), q| (l.min(q), h.max(q)),
        );
        if !lo.is_finite() || !hi.is_finite() || (hi - lo).cmpgt(Vec3::from(build)).any() {
            return Err("Part exceeds build volume".into());
        }
        poses.push((rot, -lo));
        order.push((i, hi - lo));
    }
    order.sort_by(|a, b| b.1.y.total_cmp(&a.1.y));
    let (mut x, mut y, mut row) = (0f32, 0f32, 0f32);
    for (i, size) in order {
        if x + size.x > build[0] {
            x = 0.;
            y += row + PLATE_GAP;
            row = 0.;
        }
        if y + size.y > build[1] {
            return Err(
                "Parts do not fit the plate; export assembled and use multiple plates".into(),
            );
        }
        poses[i].1 += Vec3::new(x, y, 0.);
        x += size.x + PLATE_GAP;
        row = row.max(size.y);
    }
    for (p, (rotation, translation)) in result.parts.iter_mut().zip(poses) {
        for v in &mut p.part.mesh.v {
            *v = rotation * *v + translation;
        }
    }
    Ok(())
}

// Bounds are only a cheap rejection. In source coordinates every knot must
// match the same ordered rim on exactly one of the current solids.
fn resolve_owner(
    parts: &[MultiSplitPart],
    s: &SurfaceSeam,
) -> Result<(usize, Mesh, Mesh, Vec<u32>), String> {
    let mut found = None;
    let mut detail = "Loop spans multiple parts or no longer lies on the source skin".to_string();
    for (index, part) in parts.iter().enumerate() {
        let mesh = &part.part.mesh;
        let Some((lo, hi)) = mesh.bbox() else {
            continue;
        };
        if s.points.iter().any(|p| p.clamp(lo, hi).distance(*p) > 0.35) {
            continue;
        }
        match resolve(mesh, s) {
            Ok((a, b, rim)) => {
                if found.is_some() {
                    return Err("Ambiguous loop on more than one part".into());
                }
                found = Some((index, a, b, rim));
            }
            Err(e) => detail = e,
        }
    }
    found.ok_or(detail)
}

fn plane_projection(spec: &CutSpec) -> impl Fn(Vec3) -> DVec2 + '_ {
    let [u, v, _] = plane_basis(spec.normal);
    move |p| {
        let q = p - spec.origin;
        DVec2::new(q.dot(u) as f64, q.dot(v) as f64)
    }
}

// The radius selects a section, not every branch touched by a disk. A skin
// click must land on the rim; an edited center can also be inside the section.
fn resolve_plane_owner(
    parts: &[MultiSplitPart],
    spec: &CutSpec,
) -> Result<(usize, Mesh, Mesh, Vec<u32>), String> {
    let radius = spec
        .radius_mm
        .filter(|r| r.is_finite() && *r > 0. && spec.origin.is_finite())
        .ok_or("Local plane needs a finite anchor and positive radius")?;
    let project = plane_projection(spec);
    let signed = |p: Vec3| (p - spec.origin).dot(spec.normal);
    let mut selected = None;
    for (index, part) in parts.iter().enumerate() {
        let m = &part.part.mesh;
        let Some((lo, hi)) = m.bbox() else { continue };
        if spec.origin.clamp(lo, hi).distance(spec.origin) > 0.35 {
            continue;
        }
        let d = distances(m, signed);
        let mut hit = None;
        for ring in rings(m, &d)? {
            let outline: Vec<_> = ring.iter().map(|&e| project(crossing(m, &d, e))).collect();
            let gap = sd(DVec2::ZERO, &edges(&outline).collect::<Vec<_>>());
            if gap >= -0.35 && gap.abs() <= radius as f64 {
                if hit.is_some() || selected.is_some() {
                    return Err("Local plane is ambiguous; pick a single rim".into());
                }
                hit = Some(ring);
            }
        }
        if let Some(ring) = hit {
            selected = Some((index, d, ring));
        }
    }
    let (index, d, ring) = selected.ok_or("Local plane has no loop at the selected point")?;
    let m = &parts[index].part.mesh;
    // `distances` nudges exact vertex hits to keep the triangulation valid.
    // Never retry a neighbouring slice or fit a curved field to a flat pick.
    if !ring
        .iter()
        .all(|&e| signed(crossing(m, &d, e)).abs() < 0.001)
    {
        return Err("Local plane rim exceeds the flatness tolerance".into());
    }
    let (a, b, rim) = open_ring(m, &d, &ring)?;
    Ok((index, a, b, rim))
}

fn assembly_error(error: &str, ids: &[usize]) -> String {
    let mut fields = error.splitn(4, ':');
    if fields.next() == Some("joint") {
        let index = fields.next().and_then(|x| x.parse::<usize>().ok());
        // A blocking part can own several pegs or none; only the moving
        // joint's index identifies a particular seam unambiguously.
        let _blocked_part = fields.next();
        if let Some(i) = index.filter(|&i| i < ids.len()) {
            return format!(
                "seam:{}:assembly:{}",
                ids[i],
                fields.next().unwrap_or(error)
            );
        }
    }
    format!(
        "seam:{}:assembly:{error}",
        ids.iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",")
    )
}

// Traverse the verified insertion order. A child can own either end of a
// joint. Its translation must include the whole parent's translation.
fn apply_tree(parts: &mut [MultiSplitPart], joints: &[(usize, usize, Vec3)], order: &[usize]) {
    let mut placed = vec![false; parts.len()];
    placed[0] = true;
    for &child in order {
        for &(a, b, n) in joints {
            if child == b && placed[a] {
                parts[b].explode_dir = parts[a].explode_dir + n;
                break;
            }
            if child == a && placed[b] {
                parts[a].explode_dir = parts[b].explode_dir - n;
                break;
            }
        }
        placed[child] = true;
    }
    let owner = |names: &[&str]| {
        joints
            .iter()
            .find(|&&(_, b, _)| names.contains(&parts[b].part.name.as_str()))
            .map(|j| j.0)
    };
    if let (Some(top), Some(bottom)) = (
        owner(&["Right arm", "Left arm", "Head"]),
        owner(&["Right leg", "Left leg"]),
    ) {
        if top != bottom
            && joints
                .iter()
                .any(|&(a, b, _)| (a == top && b == bottom) || (a == bottom && b == top))
        {
            parts[top].part.name = "Upper torso".into();
            parts[bottom].part.name = "Lower torso".into();
        }
    }
}

pub(crate) fn split_seams(
    parts: &[PartMesh],
    items: &[MultiCutItem],
    arrange: bool,
    build: [f32; 3],
) -> Result<MultiSplitResult, String> {
    let grouped = surface_input(parts);
    let [source] = grouped.as_ref() else {
        return Err("Select one connected solid for surface seams".into());
    };
    if !source.mesh.is_watertight() || source.mesh.volume_mm3() <= 0. {
        return Err("Repair or orient the solid before cutting seams".into());
    }
    let mut pieces = vec![MultiSplitPart {
        part: PartMesh {
            name: "Torso".into(),
            mesh: source.mesh.clone(),
        },
        explode_dir: Vec3::ZERO,
    }];
    let mut reports: Vec<SplitReport> = vec![];
    let mut pairs: Vec<JointPair> = vec![];
    let mut guards: Vec<crate::seam_seat::JointGuard> = vec![];
    let mut ids = vec![];
    for (index, item) in items.iter().enumerate() {
        let (mut spec, guide) = match item {
            MultiCutItem::Seam(s) => (s.spec.clone(), Some(s)),
            MultiCutItem::Plane {
                spec,
                allow_unjointed: false,
            } => (spec.clone(), None),
            _ => return Err("Only jointed local planes can be combined with surface seams".into()),
        };
        let context = |code: &str, detail: &str| format!("seam:{}:{code}:{detail}", spec.id);
        spec.normal = spec
            .normal
            .try_normalize()
            .ok_or_else(|| context("loop", "Invalid pull direction"))?;
        // A repeated guide can coincide exactly with a previous rim. Detect it
        // before retriangulation could create a zero-volume sliver.
        if let Some(previous) = items[..index].iter().position(|item| {
            matches!((guide, item), (Some(s), MultiCutItem::Seam(prior)) if prior.points.len() == s.points.len()
                && prior.points.iter().all(|p| s.points.contains(p)))
        }) {
            return Err(format!(
                "seam:{},{}:damage:Duplicate seam",
                spec.id, ids[previous]
            ));
        }
        let (owner, a, b, rim) = match guide {
            Some(s) => resolve_owner(&pieces, s),
            None => resolve_plane_owner(&pieces, &spec),
        }
        .map_err(|e| context("loop", &e))?;
        let (a_start, b_start) = (a.t.len(), b.t.len());
        let new_id = pieces.len();
        // Only the two fragments of the cut owner can inherit its joint sides.
        // The complete, oriented seat faces must stay together on one of them.
        for (idx, (guard, pair)) in guards.iter().zip(&mut pairs).enumerate() {
            for (endpoint, is_peg) in [(&mut pair.socket_part, false), (&mut pair.peg_part, true)] {
                if *endpoint == owner
                    && guard
                        .detaches(&a, &b, is_peg)
                        .map_err(|e| format!("seam:{},{}:damage:{e}", spec.id, ids[idx]))?
                {
                    *endpoint = new_id;
                }
            }
        }
        let project = plane_projection(&spec);
        let flat_outline = (guide.is_none() && !pairs.is_empty()).then(|| {
            rim.iter()
                .map(|&i| project(a.v[i as usize]))
                .collect::<Vec<_>>()
        });
        let r = crate::seam_seat::close_seam(&pieces[owner].part.mesh, a, b, &rim, &spec).map_err(
            |e| {
                // A thin slice can fail to seat a new key before we recheck the
                // old one. Name the previous joint only if the failed seam
                // passes through its seat's required backing, inside this loop.
                if e.contains("wall") {
                    let field = guide.and_then(|s| Field::fit(s).ok());
                    let outline = match &field {
                        Some(f) => f.offsets.iter().map(|&(p, _)| p.as_dvec2()).collect(),
                        None => flat_outline.unwrap_or_default(),
                    };
                    for (i, pair) in pairs.iter().enumerate() {
                        if pair.peg_part != owner && pair.socket_part != owner {
                            continue;
                        }
                        let seat = reports[i].plane_origin;
                        let (gap, xy) = match &field {
                            Some(f) => (f.signed(seat), f.xy(seat - f.origin).as_dvec2()),
                            None => ((seat - spec.origin).dot(spec.normal), project(seat)),
                        };
                        if gap.abs() < spec.min_wall && in_poly(xy, &outline) {
                            return format!("seam:{},{}:damage:{e}", spec.id, ids[i]);
                        }
                    }
                }
                context("joint", &e)
            },
        )?;
        if !r.report.watertight_a
            || !r.report.watertight_b
            || !r.report.min_wall_ok
            || r.report.joints.len() != 1
            || !(0.0..=0.5).contains(&r.report.volume_error_pct)
            || !(0.0..0.001).contains(&r.report.cap_gap_mm)
        {
            return Err(context(
                "joint",
                "Joint or mating surface failed verification",
            ));
        }
        guards.push(crate::seam_seat::JointGuard::capture(
            &r,
            a_start,
            b_start,
            spec.min_wall,
        ));
        pairs.push(JointPair {
            socket_part: owner,
            peg_part: new_id,
        });
        ids.push(spec.id);
        let name = match spec.label.as_str() {
            "Neck" => "Head",
            "Right shoulder" => "Right arm",
            "Left shoulder" => "Left arm",
            "Right hip" => "Right leg",
            "Left hip" => "Left leg",
            s => s,
        };
        pieces[owner].part.mesh = r.part_a;
        reports.push(r.report);
        pieces.push(MultiSplitPart {
            part: PartMesh {
                name: name.into(),
                mesh: r.part_b,
            },
            explode_dir: spec.normal,
        });
        // Verify after *each* change to an endpoint. An unchanged part retains
        // its last verified geometry. This identifies the precise offending
        // cut, including a wall shaved without crossing a protected face.
        for (i, pair) in pairs.iter().enumerate() {
            let (a, b) = (pair.socket_part, pair.peg_part);
            if [a, b].iter().any(|&p| p == owner || p == new_id) {
                guards[i]
                    .recheck(&pieces[a].part.mesh, &pieces[b].part.mesh, &mut reports[i])
                    .map_err(|e| {
                        if i == index {
                            context("joint", &e)
                        } else {
                            format!("seam:{},{}:damage:{e}", spec.id, ids[i])
                        }
                    })?;
            }
        }
    }
    let meshes: Vec<_> = pieces.iter().map(|p| &p.part.mesh).collect();
    let joints: Vec<_> = pairs
        .iter()
        .zip(&reports)
        .map(|(pair, r)| (pair.socket_part, pair.peg_part, r.plane_normal))
        .collect();
    let assembly_order = crate::seam_sweep::check_assembly(&meshes, &joints)
        .map_err(|e| assembly_error(&e, &ids))?;
    apply_tree(&mut pieces, &joints, &assembly_order);
    let mut res = MultiSplitResult {
        parts: pieces,
        joint_pairs: pairs,
        reports,
        all_watertight: true,
        warnings: vec![],
        assembly_order,
    };
    if arrange {
        arrange_surface_parts(&mut res, build)?;
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn obstruction_reports_only_the_actual_insertion_and_not_a_pegs_first_owner() {
        assert_eq!(
            assembly_error("joint:1:2:blocked", &[88, 47]),
            "seam:47:assembly:blocked"
        );
    }

    #[test]
    #[ignore = "needs INVORA_VEGETA_3MF"]
    fn all_five_cyclic_paths_separate_their_branch() {
        let path = std::env::var_os("INVORA_VEGETA_3MF").expect("set INVORA_VEGETA_3MF");
        let parts = crate::load_parts(std::path::Path::new(&path)).unwrap();
        let m = &parts[0].mesh;
        let suggestions = suggest_surface_seams(&parts);
        assert_eq!(suggestions.len(), 5);
        for s in suggestions {
            let (a, b, r) = resolve(m, &s).unwrap();
            let pts: Vec<_> = r.iter().map(|&k| b.v[k as usize]).collect();
            let (_, _, axes) = stroke_pca(&pts);
            let delta = pts
                .iter()
                .map(|&q| axes[0].dot(q - s.spec.origin))
                .collect::<Vec<_>>();
            let relief = delta.iter().copied().fold(f32::MIN, f32::max)
                - delta.iter().copied().fold(f32::MAX, f32::min);
            eprintln!(
                "{}: {} faces, {} rim points, {} mm relief",
                s.spec.label,
                b.t.len(),
                r.len(),
                relief
            );
            let [u, v, _] = plane_basis(s.spec.normal);
            let projected: Vec<_> = pts
                .iter()
                .map(|&p| {
                    DVec2::new(
                        (p - s.spec.origin).dot(u) as f64,
                        (p - s.spec.origin).dot(v) as f64,
                    )
                })
                .collect();
            let mut collisions = 0;
            for (i, (p, q)) in edges(&projected).enumerate() {
                for (j, (x, y)) in edges(&projected).enumerate().skip(i + 2) {
                    if i == 0 && j + 1 == projected.len() {
                        continue;
                    }
                    if (q - p).perp_dot(x - p) * (q - p).perp_dot(y - p) < 0.
                        && (y - x).perp_dot(p - x) * (y - x).perp_dot(q - x) < 0.
                    {
                        collisions += 1;
                    }
                }
            }
            assert_eq!(collisions, 0);
            assert_eq!(
                crate::seam_sweep::check_assembly(&[&a, &b], &[(0, 1, s.spec.normal)]).unwrap(),
                [1]
            );
            assert!(relief > 0.2);
            assert!(b.t.len() < a.t.len());
            assert_eq!(a.t.len() + b.t.len(), m.t.len() + 2 * r.len());
        }
    }
}
