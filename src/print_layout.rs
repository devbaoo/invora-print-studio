//! Rigid, quality-first FDM placement. All coordinates and reservations are in mm.
use crate::{Mesh, MultiSplitResult};
use glam::{Quat, Vec2, Vec3};
use serde::Serialize;

const EPS: f32 = 0.0005;
const GAP: f32 = 8.;
const LAYER: f32 = 0.20;

/// Transform original assembly coordinates: rotate by [x,y,z,w], then translate.
#[derive(Clone, Debug, Serialize)]
pub struct Placement {
    pub part_index: usize,
    pub quat: [f32; 4],
    pub translation: [f32; 3],
    pub contact_mm2: f32,
    pub overhang_mm2: f32,
    pub score: f32,
    pub reason: String,
    pub caution: bool,
}

impl Placement {
    pub fn apply(&self, mesh: &mut Mesh) {
        let q = Quat::from_array(self.quat);
        let d = Vec3::from(self.translation);
        for p in &mut mesh.v {
            *p = q * *p + d;
        }
    }
}

/// Empty margin/group lists select 8 mm per part and a single group. A part
/// either fits by itself in its chosen pose or the whole operation fails.
pub fn plan(
    result: &MultiSplitResult,
    bed: [f32; 3],
    margins: &[f32],
    groups: &[usize],
) -> Result<Vec<Vec<Placement>>, String> {
    let n = result.parts.len();
    if n == 0
        || bed
            .iter()
            .chain(margins)
            .any(|&x| !x.is_finite() || x <= 0.)
        || (!groups.is_empty() && groups.len() != n)
        || (!margins.is_empty() && margins.len() != n)
    {
        return Err("PLATE_FIT: Invalid parts, bed, margins or preset groups".into());
    }
    if result.joint_pairs.len() != result.reports.len()
        || result.reports.iter().any(|r| r.joints.is_empty())
        || result
            .joint_pairs
            .iter()
            .any(|j| j.peg_part >= n || j.socket_part >= n || j.peg_part == j.socket_part)
    {
        return Err("PLATE_FIT: Invalid joint ownership".into());
    }
    let bed = Vec3::from(bed);
    let mut pending = Vec::new();
    for (i, part) in result.parts.iter().enumerate() {
        let margin = margins.get(i).copied().unwrap_or(GAP);
        let group = groups.get(i).copied().unwrap_or(0);
        let room = bed - Vec3::new(2. * margin, 2. * margin, 0.);
        let mesh = &part.part.mesh;
        // Surface seams name the detached neck owner Head. A file name or
        // assembly index alone does not identify a supported neck.
        let neck_depth = result
            .joint_pairs
            .iter()
            .zip(&result.reports)
            .find_map(|(j, r)| {
                (j.peg_part == i && part.part.name == "Head").then_some(r.interlock_depth_mm)
            });
        let fail = || {
            if neck_depth.is_some() {
                return "PLATE_FIT: unsafe_head".into();
            }
            format!(
                "PLATE_FIT: {}: no stable pose fits; split smaller or adjust orientation",
                part.part.name
            )
        };
        let model = Model::new(result, i, mesh).ok_or_else(fail)?;
        let pose = model.choose(i, room, neck_depth).ok_or_else(fail)?;
        let size = pose.hi - pose.lo;
        pending.push((group, margin, size.x * size.y, pose));
    }
    // First-fit decreasing on conservative XY projections. Reservations can
    // be asymmetric; even two very small margins cannot reduce the 8 mm gap.
    pending.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut plates: Vec<Plate> = vec![];
    for (group, margin, _, mut pose) in pending {
        let size = (pose.hi - pose.lo).truncate();
        let (index, origin, turn) = plates
            .iter()
            .enumerate()
            .filter(|(_, p)| p.group == group)
            .find_map(|(i, p)| {
                p.fit(size, margin, bed.truncate())
                    .map(|xy| (i, xy, false))
                    .or_else(|| {
                        p.fit(Vec2::new(size.y, size.x), margin, bed.truncate())
                            .map(|xy| (i, xy, true))
                    })
            })
            .unwrap_or_else(|| {
                plates.push(Plate {
                    group,
                    items: vec![],
                });
                (plates.len() - 1, Vec2::splat(margin), false)
            });
        let p = &mut pose.placement;
        if turn {
            let yaw = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
            let q = (yaw * Quat::from_array(p.quat)).normalize();
            p.quat = q.to_array();
            (pose.lo, pose.hi) = bounds(&result.parts[p.part_index].part.mesh.v, q, Vec3::ZERO);
        }
        p.translation = (origin.extend(0.) - pose.lo).to_array();
        let rect = Rect {
            lo: origin,
            hi: origin + (pose.hi - pose.lo).truncate(),
            margin,
        };
        plates[index].items.push((rect, pose.placement));
    }
    plates
        .into_iter()
        .map(|plate| plate.finish(result, bed))
        .collect()
}

#[derive(Clone, Copy)]
struct Rect {
    lo: Vec2,
    hi: Vec2,
    margin: f32,
}
struct Plate {
    group: usize,
    items: Vec<(Rect, Placement)>,
}
impl Plate {
    // Centre the reserved envelope as a unit and recheck the *actual* final
    // transform against all vertices, not the sampled poses or ideal boxes.
    fn finish(mut self, result: &MultiSplitResult, bed: Vec3) -> Result<Vec<Placement>, String> {
        let mut lo = bed.truncate();
        let mut hi = Vec2::ZERO;
        for (rect, _) in &self.items {
            lo = lo.min(rect.lo - Vec2::splat(rect.margin));
            hi = hi.max(rect.hi + Vec2::splat(rect.margin));
        }
        let offset = ((bed.truncate() - lo - hi) * 0.5).extend(0.);
        for (mut rect, mut p) in std::mem::take(&mut self.items) {
            let part = &result.parts[p.part_index].part;
            let d = Vec3::from(p.translation) + offset;
            p.translation = d.to_array();
            let (a, b) = bounds(&part.mesh.v, Quat::from_array(p.quat), d);
            rect.lo = a.truncate();
            rect.hi = b.truncate();
            if !a.is_finite()
                || !b.is_finite()
                || a.z.abs() > EPS
                || b.z > bed.z + EPS
                || !self.accepts(rect, bed.truncate())
            {
                return Err(format!(
                    "PLATE_FIT: {}: placement outside reserved space",
                    part.name
                ));
            }
            self.items.push((rect, p));
        }
        Ok(self.items.into_iter().map(|(_, p)| p).collect())
    }

    fn accepts(&self, r: Rect, bed: Vec2) -> bool {
        r.lo.min_element() + EPS >= r.margin
            && (bed - r.hi).min_element() + EPS >= r.margin
            && self.items.iter().all(|(b, _)| {
                (r.lo - b.hi).max(b.lo - r.hi).max_element() + EPS >= GAP.max(r.margin + b.margin)
            })
    }
    fn fit(&self, size: Vec2, margin: f32, bed: Vec2) -> Option<Vec2> {
        let mut x = vec![margin];
        let mut y = vec![margin];
        for (b, _) in &self.items {
            let start = b.hi + Vec2::splat(GAP.max(b.margin + margin));
            x.push(start.x);
            y.push(start.y);
        }
        x.sort_by(f32::total_cmp);
        y.sort_by(f32::total_cmp);
        for &v in &y {
            for &u in &x {
                let lo = Vec2::new(u, v);
                if self.accepts(
                    Rect {
                        lo,
                        hi: lo + size,
                        margin,
                    },
                    bed,
                ) {
                    return Some(lo);
                }
            }
        }
        None
    }
}

struct Pose {
    placement: Placement,
    lo: Vec3,
    hi: Vec3,
}
struct Joint {
    axis: Vec3,
    peg: bool,
    center: Vec3,
    radius: f32,
    depth: f32,
}
impl Joint {
    fn on_peg(&self, v: Vec3) -> bool {
        let d = v - self.center;
        let h = d.dot(self.axis);
        self.peg
            && h >= -EPS
            && h <= self.depth + LAYER
            && (d - h * self.axis).length_squared() <= (self.radius + LAYER).powi(2)
    }
}
struct Model<'a> {
    mesh: &'a Mesh,
    com: Vec3,
    joints: Vec<Joint>,
    directions: Vec<Vec3>,
    area: f32,
}

fn bounds(points: &[Vec3], q: Quat, d: Vec3) -> (Vec3, Vec3) {
    points.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(lo, hi), &p| {
            let v = q * p + d;
            (lo.min(v), hi.max(v))
        },
    )
}
fn add_direction(dirs: &mut Vec<Vec3>, u: Vec3) {
    if u.is_normalized() && dirs.iter().all(|v| v.dot(u) < 0.999999) {
        dirs.push(u)
    }
}

impl<'a> Model<'a> {
    fn new(result: &MultiSplitResult, i: usize, mesh: &'a Mesh) -> Option<Self> {
        if mesh.v.iter().any(|p| !p.is_finite()) || mesh.t.is_empty() {
            return None;
        }
        let mut directions = vec![
            Vec3::Z,
            Vec3::NEG_Z,
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::NEG_Y,
        ];
        let mut joints = vec![];
        for (pair, report) in result.joint_pairs.iter().zip(&result.reports) {
            let peg = i == pair.peg_part;
            if !peg && i != pair.socket_part {
                continue;
            }
            let normal = report.plane_normal.try_normalize()?;
            let axis = if peg { -normal } else { normal };
            add_direction(&mut directions, axis);
            add_direction(&mut directions, -axis);
            for site in &report.joints {
                if !site.center_3d.is_finite()
                    || !site.radius_mm.is_finite()
                    || site.radius_mm <= 0.
                    || !site.depth_mm.is_finite()
                    || site.depth_mm <= 0.
                {
                    return None;
                }
                joints.push(Joint {
                    axis,
                    peg,
                    center: site.center_3d,
                    radius: site.radius_mm,
                    depth: site.depth_mm,
                });
            }
        }
        // Signed tetrahedral moments avoid bias from non-uniform tessellation.
        let origin = mesh.v.first()?.as_dvec3();
        let mut moment = glam::DVec3::ZERO;
        let mut volume = 0.;
        let mut area = 0.;
        let mut largest = vec![(0., Vec3::ZERO); 20];
        for t in &mesh.t {
            if t.iter().any(|&j| j as usize >= mesh.v.len()) {
                return None;
            }
            let [a, b, c] = t.map(|j| mesh.v[j as usize].as_dvec3() - origin);
            let cross = (b - a).cross(c - a);
            let vol = a.dot(cross);
            volume += vol;
            moment += (a + b + c) * vol;
            let twice = cross.length();
            area += twice * 0.5;
            if twice > largest[0].0 {
                largest[0] = (twice, (-cross / twice).as_vec3());
                largest.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
        }
        let com = (origin + moment / (4. * volume)).as_vec3();
        if !com.is_finite() || !(area as f32).is_finite() {
            return None;
        }
        for (_, dir) in largest.into_iter().rev() {
            add_direction(&mut directions, dir);
        }
        Some(Self {
            mesh,
            com,
            joints,
            directions,
            area: area as f32,
        })
    }

    fn free_directions(&self) -> Vec<Vec3> {
        let mut dirs = self.directions.clone();
        for a in [-1., 1.] {
            for b in [-1., 1.] {
                for c in [-1., 1.] {
                    add_direction(&mut dirs, Vec3::new(a, b, c).normalize());
                }
            }
        }
        // Settle irregular figures on two or more extremities, rather than
        // assuming the normal of a decorative triangle defines a flat base.
        let sample: Vec<_> = self
            .mesh
            .v
            .iter()
            .step_by(self.mesh.v.len().div_ceil(4096))
            .map(|&p| p - self.com)
            .collect();
        let mut seeds = dirs.clone();
        // Include a fixed, well-spaced spherical search, independent of mesh
        // density. Refine only distinct coarse minima with the full vertices.
        for k in 0..32 {
            let z = (k as f32 + 0.5) / 16. - 1.;
            let (sin, cos) = (k as f32 * 2.399_963_1).sin_cos();
            let r = (1. - z * z).sqrt();
            seeds.push(Vec3::new(r * cos, r * sin, z));
        }
        let mut coarse: Vec<Vec3> = vec![];
        for seed in seeds {
            let up = settle(&sample, seed, 0.22, 7);
            if coarse.iter().any(|v| v.dot(up) > 0.9999) {
                continue;
            }
            coarse.push(up);
            let h = height(&self.mesh.v, up) + self.com.dot(up);
            let bottom: Vec<_> = self
                .mesh
                .v
                .iter()
                .map(|&p| p - self.com)
                .filter(|p| p.dot(up) + h < 0.25 * p.length() + LAYER)
                .collect();
            let dir = settle(&bottom, up, 0.07, 12);
            add_direction(&mut dirs, dir);
        }
        dirs
    }

    fn choose(&self, i: usize, room: Vec3, neck_depth: Option<f32>) -> Option<Pose> {
        let dirs = if let Some(depth) = neck_depth {
            // Seat the chamfered tip flat, never turn the face or crown down
            // to save support. The automatic neck leans about 18 degrees.
            let [peg] = self.joints.as_slice() else {
                return None;
            };
            if !peg.peg
                || -peg.axis.z < 20_f32.to_radians().cos()
                || !depth.is_finite()
                || depth <= LAYER
                || depth > peg.depth + EPS
            {
                return None;
            }
            vec![-peg.axis]
        } else {
            self.free_directions()
        };
        let mut candidates = vec![];
        for up in dirs {
            let q = Quat::from_rotation_arc(up, Vec3::Z).normalize();
            let (lo, hi) = bounds(&self.mesh.v, q, Vec3::ZERO);
            if hi.z - lo.z > room.z + EPS {
                continue;
            }
            let Some(p) = self.evaluate(i, q, lo, hi, neck_depth) else {
                continue;
            };

            // Changing yaw cannot change the layer direction. Try orthogonal
            // orientations first and allow diagonal fits on a narrow bed.
            for k in [0, 6, 3, 9, 1, 2, 4, 5, 7, 8, 10, 11] {
                let rot =
                    (Quat::from_rotation_z(k as f32 * std::f32::consts::PI / 12.) * q).normalize();
                let (a, b) = if k == 0 {
                    (lo, hi)
                } else {
                    bounds(&self.mesh.v, rot, Vec3::ZERO)
                };
                if (b - a - room).max_element() <= EPS {
                    candidates.push(Pose {
                        placement: Placement {
                            quat: rot.to_array(),
                            ..p
                        },
                        lo: a,
                        hi: b,
                    });
                    break;
                }
            }
        }
        // Compare support scars against other stable orientations of this
        // particular part. A floor on the span prevents round-off or a tiny
        // ridge from swamping material improvements on nearly symmetric parts.
        let least = candidates
            .iter()
            .map(|p| p.placement.overhang_mm2)
            .reduce(f32::min)?;
        let most = candidates
            .iter()
            .map(|p| p.placement.overhang_mm2)
            .reduce(f32::max)?;
        let span = (most - least).max(0.03 * self.area);
        for pose in &mut candidates {
            let p = &mut pose.placement;
            let support = (1. - (p.overhang_mm2 - least) / span) * (1. - least / self.area);
            let support_weight = if self.joints.is_empty() { 20. } else { 10. };
            p.score = (p.score + support_weight * support).clamp(0., 100.);
        }
        candidates
            .into_iter()
            .rev()
            .max_by(|a, b| a.placement.score.total_cmp(&b.placement.score))
    }

    fn evaluate(
        &self,
        i: usize,
        q: Quat,
        lo: Vec3,
        hi: Vec3,
        neck_depth: Option<f32>,
    ) -> Option<Placement> {
        let up = q.conjugate() * Vec3::Z;
        let collar = if let Some(depth) = neck_depth {
            let peg = &self.joints[0];
            let seat = q * peg.center - lo;
            // The reported radius is half the flat-to-flat width for square pegs.
            let reach = peg.radius * std::f32::consts::SQRT_2;
            if (seat.z - depth).abs() > EPS
                || self.mesh.v.iter().any(|&v| {
                    let p = q * v - lo;
                    p.z <= LAYER && p.truncate().distance(seat.truncate()) > reach + EPS
                })
            {
                return None;
            }
            Some((seat, peg.radius, reach))
        } else {
            None
        };
        let mut support_area = 0.;
        let mut base = vec![];
        let mut contact = 0.;
        let mut touches_bed = false;
        let mut overhang = 0.;
        let mut detail_loss = 0.;
        let mut detail_total = 0.;
        let mut support_height = 0.;
        let mean_area = self.area / self.mesh.t.len() as f32;
        for tri in &self.mesh.t {
            let [a, b, c] = tri.map(|j| self.mesh.v[j as usize]);
            let area_vec = (b - a).cross(c - a) * 0.5;
            let area = area_vec.length();
            if area <= 0. {
                continue;
            }
            let nz = area_vec.dot(up) / area;
            let mut bearing = 0.;
            if nz <= -std::f32::consts::FRAC_1_SQRT_2 {
                let h = ((a + b + c) / 3.).dot(up) - lo.z;
                if let Some((seat, radius, reach)) = collar {
                    let placed = [a, b, c].map(|v| q * v - lo);
                    if placed.iter().all(|p| p.z <= EPS) {
                        // Only the real flat end counts as adhesion, not the
                        // chamfer, the elevated collar or the supports.
                        bearing = -area_vec.dot(up);
                        touches_bed = true;
                        contact += bearing;
                    } else if nz <= -30_f32.to_radians().cos()
                        && placed.iter().all(|p| {
                            (p.z - seat.z).abs() <= radius
                                && p.z > LAYER
                                && p.truncate().distance(seat.truncate()) > reach + 0.5
                        })
                    {
                        // Tree support can brace downward collar facets clear of
                        // the shaft. Test mass against these, not the peg alone.
                        base.push((q * ((a + b + c) / 3.) - lo).truncate());
                        support_area += -area_vec.dot(up);
                    }
                } else if a.dot(up).min(b.dot(up)).min(c.dot(up)) <= lo.z + LAYER
                    && !self.joints.iter().any(|j| j.on_peg((a + b + c) / 3.))
                {
                    let vertices = [a, b, c];
                    let placed = vertices.map(|v| q * v - lo);
                    bearing = clip_layer(placed, &mut base);
                    // First-layer area estimates adhesion, not actual contact. A
                    // curved foot can touch at one point, but that point must
                    // belong to a bearing facet and not be part of a peg.
                    if bearing > 0. && !touches_bed {
                        touches_bed = vertices.into_iter().zip(placed).any(|(v, p)| {
                            p.z.abs() <= EPS && !self.joints.iter().any(|j| j.on_peg(v))
                        });
                    }
                    contact += bearing;
                }
                let unsupported = (area - bearing / (-nz)).max(0.);
                overhang += unsupported;
                support_height += unsupported * h.max(0.);
            }
            // Dense tessellation is a detail proxy. Count shallow stair-stepped
            // surfaces and penalize downward detail, not an exposed flat base.
            let detail = (mean_area / (area + mean_area)).sqrt();
            let stairs = 4. * nz.abs() * (1. - nz.abs());
            detail_loss += area * detail * (0.25 * stairs + (-nz).max(0.) * (1. - bearing / area));
            detail_total += area * detail;
        }
        if !touches_bed || contact < 0.25 || (collar.is_some() && support_area < contact) {
            return None;
        }
        let inset = stability(&mut base, (q * self.com - lo).truncate())?;
        let height = hi.z - lo.z;
        if inset < (height * 0.01).max(0.1) {
            return None;
        }
        let mut joint_score = 0.;
        let mut risk = false;
        for joint in &self.joints {
            let z = joint.axis.dot(up).clamp(-1., 1.);
            // A slightly inclined peg trades root delamination for support;
            // sideways sockets invite sag, down-facing ones can trap support.
            joint_score += if joint.peg {
                1. - 0.28 * z.powi(4) - 0.72 * (0.55 - z).clamp(0., 1.)
            } else {
                0.18 + 0.82 * z.max(0.)
            };
            risk |= z < 0.25;
        }
        let joint = if self.joints.is_empty() {
            1.
        } else {
            joint_score / self.joints.len() as f32
        };
        let outside = (1. - 2. * detail_loss / detail_total).clamp(0., 1.);

        let stability =
            0.5 * (contact.sqrt() / height).min(1.) + 0.5 * (inset * 4. / height).min(1.);
        let cost =
            1. / (1. + height / self.area.sqrt() + 4. * support_height / (self.area * height));
        // On jointed parts, trade ten points of generic support area for a clean
        // mating rim. On plain parts, prefer exposed detail over a constant joint bonus.
        let finish = if self.joints.is_empty() {
            60. * outside
        } else {
            35. * outside + 35. * joint
        };
        let score = finish + 15. * stability + 5. * cost;
        if !score.is_finite() {
            return None;
        }
        let caution = collar.is_some()
            || risk
            || inset < height * 0.05
            || height > contact.sqrt() * 6.
            || overhang > self.area * 0.12;
        let reason = if collar.is_some() {
            "neck"
        } else if contact > self.area * 0.10 {
            "flat"
        } else if !self.joints.is_empty() && joint > 0.68 {
            "joint"
        } else if overhang < 0.05 * self.area {
            "support"
        } else {
            "stable"
        };
        Some(Placement {
            part_index: i,
            quat: q.to_array(),
            translation: [0.; 3],
            contact_mm2: contact,
            overhang_mm2: overhang,
            score: score.clamp(0., 100.),
            reason: reason.into(),
            caution,
        })
    }
}

// Clip downward triangles to the first layer; a low single vertex must not
// qualify its entire triangle as bed contact. Return horizontal projected area.
fn clip_layer(tri: [Vec3; 3], points: &mut Vec<Vec2>) -> f32 {
    let start = points.len();
    let mut a = tri[2];
    for b in tri {
        if (a.z <= LAYER) != (b.z <= LAYER) {
            points.push(a.lerp(b, (LAYER - a.z) / (b.z - a.z)).truncate());
        }
        if b.z <= LAYER {
            points.push(b.truncate());
        }
        a = b;
    }
    let polygon = &points[start..];
    let area: f32 = polygon
        .windows(3)
        .map(|p| (p[1] - polygon[0]).perp_dot(p[2] - polygon[0]).abs() * 0.5)
        .sum();
    if area <= EPS * EPS {
        points.truncate(start);
        return 0.;
    }
    area
}

#[test]
fn a_zero_area_clip_cannot_extend_the_support_polygon() {
    let mut base = vec![Vec2::ZERO];
    let edge = [
        Vec3::new(10., 0., LAYER),
        Vec3::new(11., 0., LAYER),
        Vec3::new(10., 1., 1.),
    ];
    assert_eq!(clip_layer(edge, &mut base), 0.);
    assert_eq!(base, [Vec2::ZERO]);
}

// Signed distance of the projected mass centre to the convex support boundary.
fn stability(points: &mut Vec<Vec2>, center: Vec2) -> Option<f32> {
    points.sort_unstable_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    if points.len() < 3 {
        return None;
    }
    let mut hull: Vec<Vec2> = vec![];
    for _ in 0..2 {
        let start = hull.len();
        for &p in points.iter() {
            while hull.len() >= start + 2 {
                let b = hull[hull.len() - 1];
                let a = hull[hull.len() - 2];
                if (b - a).perp_dot(p - b) > 0. {
                    break;
                }
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
        points.reverse();
    }
    if hull.len() < 3 {
        return None;
    }
    hull.push(hull[0]);
    hull.windows(2)
        .map(|edge| (edge[1] - edge[0]).normalize().perp_dot(center - edge[0]))
        .min_by(f32::total_cmp)
}

// Minimize mass-centre height above a tangent plane. Coarse screening uses
// a bounded vertex sample; the fine pass uses only points in the lower slab.
fn height(pts: &[Vec3], u: Vec3) -> f32 {
    pts.iter().fold(f32::NEG_INFINITY, |h, p| h.max(-p.dot(u)))
}
fn settle(pts: &[Vec3], mut up: Vec3, mut step: f32, n: usize) -> Vec3 {
    let mut h = height(pts, up);
    for _ in 0..n {
        let a = up.any_orthonormal_vector();
        let b = up.cross(a);
        let c = (a + b) * std::f32::consts::FRAC_1_SQRT_2;
        let d = (a - b) * std::f32::consts::FRAC_1_SQRT_2;
        let start = up;
        for axis in [a, -a, b, -b, c, -c, d, -d] {
            let dir = (start + step * axis).normalize();
            let next = height(pts, dir);
            if next < h {
                up = dir;
                h = next;
            }
        }
        step *= 0.55;
    }
    up
}
