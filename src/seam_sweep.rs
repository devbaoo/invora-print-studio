//! Continuous straight-line insertion checks for already closed seam pieces.
use crate::mesh::Mesh;
use glam::{DMat3, DVec3, Vec3};

// Allow flush mating surfaces and f32 round-off, not a manufacturing clearance.
const CONTACT_MM: f64 = 0.0002;
type Triangle = [DVec3; 3];

/// `joints` are in report order: (socket owner, peg owner, socket-to-peg axis).
/// Root the tree at part 0. Each step moves one child from outside straight
/// onto its seated parent. A moving socket uses the opposite of the peg axis.
pub(crate) fn check_assembly(
    parts: &[&Mesh],
    joints: &[(usize, usize, Vec3)],
) -> Result<Vec<usize>, String> {
    let count = parts.len();
    if count != joints.len() + 1 || parts.iter().any(|m| m.t.is_empty()) {
        return Err("Missing insertion geometry or joint".into());
    }
    let mut links = vec![Vec::new(); count];
    for (k, &(socket, peg, normal)) in joints.iter().enumerate() {
        if socket >= count || peg >= count || socket == peg {
            return Err(format!("joint:{k}:{peg}:Invalid joint owners"));
        }
        let n = normal
            .as_dvec3()
            .try_normalize()
            .ok_or_else(|| format!("joint:{k}:{socket}:Invalid insertion axis"))?;
        links[socket].push((peg, k, n));
        links[peg].push((socket, k, -n));
    }

    let mut parent = vec![None; count];
    let mut stack = vec![0];
    while let Some(p) = stack.pop() {
        for &(i, k, n) in &links[p] {
            if i != 0 && parent[i].is_none() {
                parent[i] = Some((p, k, n));
                stack.push(i);
            }
        }
    }
    // A connected graph with count - 1 edges is a tree; cycles or duplicate
    // edges necessarily leave at least one part unreachable.
    if parent[1..].iter().any(Option::is_none) {
        return Err("Joint owners do not form one connected tree".into());
    }

    let mut before = vec![Vec::new(); count];
    for i in 1..count {
        let (p, k, n) = parent[i].unwrap();
        let (u, v) = n.any_orthonormal_pair();
        let frame = DMat3::from_cols(u, v, n).transpose();
        let mut faces: Vec<_> = projected(parts[i], frame).collect();
        let tree = Bounds::build(&mut faces);
        for (j, fixed) in parts.iter().enumerate() {
            if i == j
                || !projected(fixed, frame).any(|face| tree.blocks(&faces, face, bounds(face)))
            {
                continue;
            }
            if j == 0 || j == p {
                return Err(format!(
                    "joint:{k}:{j}:Part {i} cannot slide past part {j}; adjust the seam or axis"
                ));
            }
            // Moving i past seated j fails, so i must be installed before j.
            before[j].push(i);
        }
    }
    let mut order = Vec::with_capacity(count - 1);
    let mut seated = vec![false; count];
    seated[0] = true;
    while order.len() < count - 1 {
        let waiting = |i: usize| {
            let p = parent[i].unwrap().0;
            if !seated[p] {
                Some(p)
            } else {
                before[i].iter().copied().find(|&j| !seated[j])
            }
        };
        let Some(i) = (1..count).find(|&i| !seated[i] && waiting(i).is_none()) else {
            // Follow unmet prerequisites into the cycle. A tree has no
            // parent-only cycle, so it must include an actual blocking sweep.
            let mut j = seated.iter().position(|&done| !done).unwrap();
            for _ in 0..count {
                j = waiting(j).unwrap();
            }
            while !seated[parent[j].unwrap().0] {
                j = parent[j].unwrap().0;
            }
            let k = parent[waiting(j).unwrap()].unwrap().1;
            return Err(format!(
                "joint:{k}:{j}:No collision-free insertion order; adjust the seam axes"
            ));
        };
        order.push(i);
        seated[i] = true;
    }
    Ok(order)
}

fn projected(mesh: &Mesh, frame: DMat3) -> impl Iterator<Item = Triangle> + '_ {
    let points: Vec<_> = mesh.v.iter().map(|p| frame * p.as_dvec3()).collect();
    mesh.t.iter().map(move |t| t.map(|i| points[i as usize]))
}

fn bounds([a, b, c]: Triangle) -> (DVec3, DVec3) {
    (a.min(b).min(c), a.max(b).max(c))
}

// Split the moving mesh in the plane transverse to insertion. The swept
// volume of each node extends from its lowest vertex to +infinity in Z.
struct Bounds {
    lo: DVec3,
    hi: DVec3,
    children: Option<Box<[Bounds; 2]>>,
}

impl Bounds {
    fn build(faces: &mut [Triangle]) -> Self {
        let (mut lo, mut hi) = bounds(faces[0]);
        for &face in &faces[1..] {
            let (a, b) = bounds(face);
            lo = lo.min(a);
            hi = hi.max(b);
        }
        let children = (faces.len() > 8).then(|| {
            let mid = faces.len() / 2;
            let axis = usize::from(hi.y - lo.y > hi.x - lo.x);
            let sum = |t: &Triangle| t[0][axis] + t[1][axis] + t[2][axis];
            faces.select_nth_unstable_by(mid, |a, b| sum(a).total_cmp(&sum(b)));
            let (a, b) = faces.split_at_mut(mid);
            Box::new([Self::build(a), Self::build(b)])
        });
        Self { lo, hi, children }
    }

    fn touches(&self, faces: &[Triangle], fixed: Triangle, (lo, hi): (DVec3, DVec3)) -> bool {
        if (lo - self.hi).max(self.lo - hi).max_element() > CONTACT_MM {
            return false;
        }
        if let Some(kids) = &self.children {
            let (a, b) = faces.split_at(faces.len() / 2);
            return kids[0].touches(a, fixed, (lo, hi)) || kids[1].touches(b, fixed, (lo, hi));
        }
        faces
            .iter()
            .any(|&t| crate::seam_seat::triangle_distance2(t, fixed) <= CONTACT_MM * CONTACT_MM)
    }

    fn blocks(&self, faces: &[Triangle], fixed: Triangle, (lo, hi): (DVec3, DVec3)) -> bool {
        if self.lo.x >= hi.x
            || self.lo.y >= hi.y
            || self.hi.x <= lo.x
            || self.hi.y <= lo.y
            || self.lo.z + CONTACT_MM >= hi.z
        {
            return false;
        }
        if let Some(kids) = &self.children {
            let (left, right) = faces.split_at(faces.len() / 2);
            return kids[0].blocks(left, fixed, (lo, hi)) || kids[1].blocks(right, fixed, (lo, hi));
        }
        faces.iter().any(|&moving| intersects(fixed, moving))
    }
}

/// Keep an accessory with its host only when it lies fully on one side and
/// physically contacts that side's original skin, not just its bounding box.
pub(crate) fn attach_details(
    left: &mut Mesh,
    right: &mut Mesh,
    details: impl Iterator<Item = Vec<[u32; 3]>>,
    signed: &[f32],
) -> Result<(), String> {
    let mut sides = [Vec::new(), Vec::new()];
    for shell in details {
        let positive = signed[shell[0][0] as usize] > 0.;
        if shell
            .iter()
            .flatten()
            .any(|&i| (signed[i as usize] > 0.) != positive)
        {
            return Err("A detail crosses the seam".into());
        }
        sides[positive as usize].push(shell);
    }
    for (host, mut shells) in [left, right].into_iter().zip(sides) {
        if shells.is_empty() {
            continue;
        }
        // Keep the output independent of hash-map iteration order.
        shells.sort_unstable_by_key(|t| t[0]);
        let mut start = 0;
        while !shells.is_empty() {
            // On subsequent passes only newly attached faces can add contacts.
            let mut faces: Vec<_> = host.t[start..]
                .iter()
                .map(|t| t.map(|i| host.v[i as usize].as_dvec3()))
                .collect();
            if faces.is_empty() {
                return Err("Select one connected solid".into());
            }
            start = host.t.len();
            let tree = Bounds::build(&mut faces);
            shells.retain_mut(|shell| {
                let attached = shell.iter().any(|t| {
                    let face = t.map(|i| host.v[i as usize].as_dvec3());
                    tree.touches(&faces, face, bounds(face))
                });
                if attached {
                    host.t.append(shell);
                }
                !attached
            });
        }
    }
    Ok(())
}

/// Separating-axis test against a triangle extruded along +Z. The extrusion
/// contributes three side normals and one extra edge direction (+Z). A face
/// normal or edge cross product with positive Z can only separate if the
/// entire fixed triangle lies below the start of the moving half-prism.
fn intersects(fixed: Triangle, moving: Triangle) -> bool {
    let edges = |[a, b, c]: Triangle| [b - a, c - b, a - c];
    let a = edges(fixed);
    let b = edges(moving);
    let span = |t: Triangle, axis: DVec3| {
        let [x, y, z] = t.map(|p| axis.dot(p));
        (x.min(y).min(z), x.max(y).max(z))
    };
    for edge in a.into_iter().chain(b) {
        let axis = edge.cross(DVec3::Z);
        let (l, h) = span(fixed, axis);
        let (s, t) = span(moving, axis);
        if h <= s || t <= l {
            return false;
        }
    }
    let separated = |axis: DVec3| {
        let up = if axis.z < 0. { -axis } else { axis };
        up.z > 0. && span(fixed, up).1 <= span(moving, up).0 + CONTACT_MM * up.z
    };
    !separated(a[0].cross(a[1]))
        && !separated(b[0].cross(b[1]))
        && !a.iter().any(|u| b.iter().any(|v| separated(u.cross(*v))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brick(center: Vec3, size: [f32; 3]) -> Mesh {
        let v = (0..8)
            .map(|i| {
                let corner =
                    Vec3::from_array([1, 2, 4].map(|bit| if i & bit == 0 { -0.5 } else { 0.5 }));
                center + corner * Vec3::from_array(size)
            })
            .collect();
        let t = vec![
            [0, 2, 3],
            [0, 3, 1],
            [4, 5, 7],
            [4, 7, 6],
            [0, 1, 5],
            [0, 5, 4],
            [2, 6, 7],
            [2, 7, 3],
            [0, 4, 6],
            [0, 6, 2],
            [1, 3, 7],
            [1, 7, 5],
        ];
        Mesh { v, t }
    }

    #[test]
    fn flush_seat_allowed_but_overlap_and_bad_axis_rejected() {
        let base = brick(Vec3::ZERO, [2.; 3]);
        let seat = brick(2. * Vec3::Z, [2.; 3]);
        assert_eq!(
            check_assembly(&[&base, &seat], &[(0, 1, Vec3::Z)]).unwrap(),
            [1]
        );
        let pushed = brick(1.99 * Vec3::Z, [2.; 3]);
        assert!(check_assembly(&[&base, &pushed], &[(0, 1, Vec3::Z)]).is_err());
        assert!(check_assembly(&[&base, &seat], &[(0, 1, Vec3::ZERO)]).is_err());
    }

    #[test]
    fn crossed_bars_block_mid_travel_even_without_vertex_hits() {
        let fixed = brick(Vec3::ZERO, [0.05, 8., 0.05]);
        let bar = brick(-30. * Vec3::Z, [8., 0.05, 0.05]);
        assert!(check_assembly(&[&fixed, &bar], &[(0, 1, Vec3::Z)])
            .unwrap_err()
            .starts_with("joint:0:0:"));
        assert!(check_assembly(&[&fixed, &bar], &[(0, 1, Vec3::new(1., 0., 1.))]).is_ok());
    }

    #[test]
    fn insert_inner_piece_first_or_reject_a_cycle() {
        let base = brick(4. * Vec3::X, [1.; 3]);
        let inner = brick(Vec3::ZERO, [1.; 3]);
        let outer = brick(4. * Vec3::Z, [1.; 3]);
        assert_eq!(
            check_assembly(
                &[&base, &outer, &inner],
                &[(0, 1, Vec3::Z), (0, 2, Vec3::Z)]
            )
            .unwrap(),
            [2, 1]
        );
        let err = check_assembly(
            &[&base, &outer, &inner],
            &[(0, 1, -Vec3::Z), (0, 2, Vec3::Z)],
        )
        .unwrap_err();
        assert!(err.starts_with("joint:0:2:") || err.starts_with("joint:1:1:"));
    }

    #[test]
    fn remapped_socket_moves_outward_from_its_parent_peg() {
        // First cut now belongs to part 2. Part 1 is a socket moving away
        // from its parent peg along +Z, opposite the original cut normal.
        let root = brick(Vec3::ZERO, [2.; 3]);
        let middle = brick(2. * Vec3::X, [2.; 3]);
        let end = brick(2. * Vec3::X + 2. * Vec3::Z, [2.; 3]);
        let parts = [&root, &end, &middle];
        assert_eq!(
            check_assembly(&parts, &[(1, 2, -Vec3::Z), (0, 2, Vec3::X)]).unwrap(),
            [2, 1]
        );
        let err = check_assembly(&parts, &[(1, 2, Vec3::Z), (0, 2, Vec3::X)]).unwrap_err();
        assert!(err.starts_with("joint:0:2:"), "{err}");
    }

    #[test]
    fn parent_dependency_rejects_sweep_through_grandparent() {
        // The last movement misses both part 0 and its direct parent 2,
        // but hits part 1. The conflict must pinpoint the joint and blocker.
        let root = brick(8. * Vec3::Y, [1.; 3]);
        let lower = brick(Vec3::ZERO, [1.; 3]);
        let upper = brick(4. * Vec3::X, [1.; 3]);
        let end = brick(4. * Vec3::Z, [1.; 3]);
        let parts = [&root, &lower, &upper, &end];
        let joints = [(0, 1, -Vec3::Y), (1, 2, Vec3::X), (2, 3, -Vec3::Z)];
        let err = check_assembly(&parts, &joints).unwrap_err();
        assert!(err.starts_with("joint:2:1:"), "{err}");
    }

    #[test]
    fn malformed_owner_graph_never_produces_partial_order() {
        let root = brick(Vec3::ZERO, [1.; 3]);
        let side = brick(2. * Vec3::X, [1.; 3]);
        let front = brick(2. * Vec3::Y, [1.; 3]);
        let parts = [&root, &side, &front];
        for (a, b) in [(1, 1), (2, 3), (0, 1), (1, 0)] {
            assert!(check_assembly(&parts, &[(0, 1, Vec3::X), (a, b, Vec3::Y)]).is_err());
        }
        assert!(check_assembly(&parts, &[(0, 1, Vec3::X)]).is_err());
        assert!(check_assembly(&[], &[]).is_err());
    }
}
