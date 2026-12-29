use glam::{Quat, Vec3};
use invora_print_studio::{print_layout::plan, *};

const BED: [f32; 3] = [260., 260., 255.];

fn block(x: f32, y: f32, z: f32) -> Mesh {
    let mut mesh = Mesh::default();
    for h in [-z, z] {
        for (a, b) in [(-x, -y), (x, -y), (x, y), (-x, y)] {
            mesh.v.push(Vec3::new(a, b, h) * 0.5);
        }
    }
    mesh.t.extend([[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7]]);
    for a in 0..4 {
        let b = (a + 1) % 4;
        mesh.t.extend([[a, b, b + 4], [a, b + 4, a + 4]]);
    }
    mesh
}
fn assembly(meshes: Vec<Mesh>) -> MultiSplitResult {
    MultiSplitResult {
        parts: meshes
            .into_iter()
            .enumerate()
            .map(|(i, mesh)| MultiSplitPart {
                part: PartMesh {
                    name: format!("piece-{i}"),
                    mesh,
                },
                explode_dir: Vec3::ZERO,
            })
            .collect(),
        joint_pairs: vec![],
        assembly_order: vec![],
        reports: vec![],
        all_watertight: true,
        warnings: vec![],
    }
}

fn posed(
    p: &print_layout::Placement,
    source: &MultiSplitResult,
    margin: f32,
    bed: [f32; 3],
) -> Mesh {
    let original = &source.parts[p.part_index].part.mesh;
    let mut mesh = original.clone();
    p.apply(&mut mesh);
    let (lo, hi) = mesh.bbox().unwrap();
    assert!(
        lo.x.min(lo.y) >= margin - 0.001 && lo.z.abs() < 0.001,
        "{lo:?}"
    );
    assert!(
        hi.x <= bed[0] - margin + 0.001
            && hi.y <= bed[1] - margin + 0.001
            && hi.z <= bed[2] + 0.001,
        "{hi:?}"
    );
    assert_eq!(original.t, mesh.t);
    assert!(Quat::from_array(p.quat).is_normalized());
    assert!((mesh.volume_mm3() / original.volume_mm3() - 1.).abs() < 0.0001);
    assert!(p.contact_mm2 > 0. && p.overhang_mm2 >= 0. && (0.0..=100.).contains(&p.score));
    assert!(matches!(
        p.reason.as_str(),
        "stable" | "flat" | "joint" | "support" | "neck"
    ));
    mesh
}

#[test]
fn places_tilted_prism_on_broad_face_without_touching_the_assembly() {
    let mut mesh = block(20., 32., 75.);
    for v in &mut mesh.v {
        *v = Quat::from_rotation_x(0.37) * *v + Vec3::new(125., 97., 200.);
    }
    let original = mesh.v.clone();
    let r = assembly(vec![mesh]);
    let plates = plan(&r, BED, &[], &[]).unwrap();
    let p = &plates[0][0];
    let placed = posed(p, &r, 8., BED);
    assert!((p.contact_mm2 - 32. * 75.).abs() < 0.05 && p.overhang_mm2 < 0.01);
    assert!((placed.bbox().unwrap().1.z - 20.).abs() < 0.001);
    assert_eq!(original, r.parts[0].part.mesh.v);
}

#[test]
fn reserves_brim_and_separates_groups_deterministically() {
    let r = assembly(vec![block(40., 40., 40.); 5]);
    let bed = [112., 65., 50.];
    let groups = [1, 2, 1, 2, 1];
    let margins = [8., 8., 8., 8., 8.];
    let plates = plan(&r, bed, &margins, &groups).unwrap();
    assert_eq!(plates.len(), 3);
    let mut ids = vec![];
    for plate in &plates {
        let mut bounds: Vec<(Vec3, Vec3)> = vec![];
        for p in plate {
            ids.push(p.part_index);
            assert_eq!(groups[plate[0].part_index], groups[p.part_index]);
            let (a, b) = posed(p, &r, 8., bed).bbox().unwrap();
            for &(c, d) in &bounds {
                let delta: Vec3 = (a - d).max(c - b);
                assert!(delta.x.max(delta.y) >= 15.999);
            }
            bounds.push((a, b));
        }
    }
    ids.sort();
    assert_eq!(ids, (0..5).collect::<Vec<_>>());
    assert_eq!(
        serde_json::to_string(&plates).unwrap(),
        serde_json::to_string(&plan(&r, bed, &margins, &groups).unwrap()).unwrap()
    );
    assert_eq!(plan(&r, bed, &[10.; 5], &groups).unwrap().len(), 5);
    assert_eq!(plan(&r, [95., 65., 50.], &[1.; 5], &[]).unwrap().len(), 3);
    assert_eq!(plan(&r, [89., 65., 50.], &[1.; 5], &[]).unwrap().len(), 5);
}

#[test]
fn reuses_existing_plate_by_turning_in_xy_and_centers_the_group() {
    let r = assembly(vec![block(80., 30., 10.), block(30., 80., 10.)]);
    let bed = [112., 100., 18.];
    let plates = plan(&r, bed, &[], &[]).unwrap();
    assert_eq!(plates.len(), 1);
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for p in &plates[0] {
        let (a, b) = posed(p, &r, 8., bed).bbox().unwrap();
        assert!((b.x - a.x - 80.).abs() < 0.001);
        assert!((b.y - a.y - 30.).abs() < 0.001);
        assert!((p.contact_mm2 - 2400.).abs() < 0.05);
        lo = lo.min(a);
        hi = hi.max(b);
    }
    assert!((lo.x + hi.x - bed[0]).abs() < 0.001);
    assert!((lo.y + hi.y - bed[1]).abs() < 0.001);
}

#[test]
fn refuses_invalid_settings_and_names_an_unprintable_piece() {
    let r = assembly(vec![block(10., 10., 10.), block(90., 90., 90.)]);
    for margins in [vec![8.], vec![8., f32::NAN], vec![8., 0.], vec![8., -1.]] {
        assert!(plan(&r, BED, &margins, &[]).is_err());
    }
    assert!(plan(&r, BED, &[], &[1]).is_err());
    assert!(plan(&r, [f32::INFINITY, 110., 255.], &[], &[]).is_err());
    let err = plan(&r, [260., 260., 89.], &[], &[]).unwrap_err();
    assert!(
        err.starts_with("PLATE_FIT:") && err.contains("piece-1"),
        "{err}"
    );
    assert!(plan(&assembly(vec![Mesh::default()]), BED, &[], &[]).is_err());
}

#[test]
fn refuses_balancing_a_tall_sliver_and_flags_a_rounded_base() {
    // Vertical stands with less than 1% height clearance to their tipping
    // edge are unsafe, and this narrow bed rules out laying the rod down.
    let needle = assembly(vec![block(1., 1., 100.)]);
    assert!(plan(&needle, [30., 30., 120.], &[], &[]).is_err());
    // An octahedron with broad flat facets can be reoriented. A more
    // spherical tessellation needs extra adhesion even when centered.
    let mut ball = Mesh {
        v: vec![
            Vec3::Z,
            Vec3::NEG_Z,
            Vec3::X,
            Vec3::Y,
            Vec3::NEG_X,
            Vec3::NEG_Y,
        ],
        t: vec![],
    };
    for i in 0..4 {
        let a = i + 2;
        let b = (i + 1) % 4 + 2;
        ball.t.extend([[0, a, b], [1, b, a]]);
    }
    for _ in 0..4 {
        for [a, b, c] in std::mem::take(&mut ball.t) {
            let [x, y, z] = [(a, b), (b, c), (c, a)].map(|(i, j)| {
                ball.v
                    .push((ball.v[i as usize] + ball.v[j as usize]).normalize());
                ball.v.len() as u32 - 1
            });
            ball.t.extend([[a, x, z], [x, b, y], [z, y, c], [x, y, z]]);
        }
    }
    for v in &mut ball.v {
        *v *= 30.;
    }
    let p = &plan(&assembly(vec![ball]), BED, &[], &[]).unwrap()[0][0];
    assert!(p.caution && p.contact_mm2 < 50.);
}

fn two_ended_post() -> (MultiSplitResult, usize) {
    let source = assembly(vec![block(24., 24., 100.)]);
    let input = vec![source.parts[0].part.clone()];
    let mut cuts = vec![];
    for (i, z) in [-24., 24.].into_iter().enumerate() {
        let points =
            [(-12., -12.), (12., -12.), (12., 12.), (-12., 12.)].map(|(x, y)| Vec3::new(x, y, z));
        let mut s = surface_seam_from_points(&input, &points).unwrap();
        s.spec.id = i;
        cuts.push(MultiCutItem::Seam(s));
    }
    let mut r = split_multi_ex(&input, &cuts, false, BED).unwrap();
    // Force two opposite peg ends on the centre part, regardless of which
    // way the seam classifier assigned the original halves.
    let mid = r
        .parts
        .iter()
        .position(|p| {
            let (a, b) = p.part.mesh.bbox().unwrap();
            a.z < 0. && b.z > 0.
        })
        .unwrap();
    let outer: Vec<_> = (0..3).filter(|&i| i != mid).collect();
    let mut body = block(24., 24., 48.);
    for (i, s) in [-1., 1.].into_iter().enumerate() {
        r.joint_pairs[i] = JointPair {
            peg_part: mid,
            socket_part: outer[i],
        };
        let report = &mut r.reports[i];
        report.plane_normal = -s * Vec3::Z;
        let j = &mut report.joints[0];
        j.center_3d = Vec3::Z * s * 24.;
        j.radius_mm = 5.;
        j.depth_mm = 6.;
        let peg = block(6., 6., 6.);
        let base = body.v.len() as u32;
        body.v.extend(peg.v.iter().map(|v| *v + Vec3::Z * s * 27.));
        body.t.extend(peg.t.iter().map(|t| t.map(|n| base + n)));
        r.parts[outer[i]].part.mesh = block(20., 20., 20.);
    }
    r.parts[mid].part.mesh = body;
    (r, mid)
}

#[test]
fn favors_an_upward_socket_over_a_broader_bed_contact() {
    let (mut r, _) = two_ended_post();
    r.reports.truncate(1);
    r.joint_pairs.truncate(1);
    r.reports[0].plane_normal = Vec3::NEG_Z;
    r.reports[0].joints[0].center_3d = Vec3::NEG_Z * 5.;
    let socket = r.joint_pairs[0].socket_part;
    for part in &mut r.parts {
        part.part.mesh = block(10., 10., 10.);
    }
    // Two stable bases: the broad mating face and a narrower, raised pad.
    let mut body = block(24., 24., 10.);
    body.t.drain(2..4);
    for z in [5., 10.] {
        for (x, y) in [(-8., -8.), (8., -8.), (8., 8.), (-8., 8.)] {
            body.v.push(Vec3::new(x, y, z));
        }
    }
    for base in [4, 8] {
        for i in 0..4 {
            let (a, b) = (base + i, base + (i + 1) % 4);
            body.t.extend([[a, b, b + 4], [a, b + 4, a + 4]]);
        }
    }
    body.t.extend([[12, 13, 14], [12, 14, 15]]);
    assert!(body.is_watertight());
    r.parts[socket].part.mesh = body;
    let bed = [100., 100., 16.];
    let plates = plan(&r, bed, &[], &[]).unwrap();
    let p = plates
        .iter()
        .flatten()
        .find(|p| p.part_index == socket)
        .unwrap();
    posed(p, &r, 8., bed);
    assert!((Quat::from_array(p.quat) * Vec3::NEG_Z).z > 0.99);
    assert!((p.contact_mm2 - 256.).abs() < 0.01);
}

#[test]
fn floating_shoulders_in_the_first_layer_do_not_rescue_peg_only_contact() {
    let (mut r, mid) = two_ended_post();
    let bed = [40., 40., 100.]; // Both 24 mm shoulders fit exactly. No tilt allowed.
    let mesh = &mut r.parts[mid].part.mesh;
    for v in &mut mesh.v {
        if v.z.abs() > 24. {
            v.z = v.z.signum() * 24.19;
        }
    }
    assert!(
        plan(&r, bed, &[], &[]).is_err(),
        "floating shoulder counted as a bed contact"
    );
}

#[test]
fn coarse_facets_with_only_peg_vertices_on_bed_are_not_support() {
    let (mut r, mid) = two_ended_post();
    let mut body = block(24., 24., 48.);
    body.t.drain(..4);
    for (base, sign) in [(0, -1.), (4, 1.)] {
        let tip = body.v.len() as u32;
        body.v.push(Vec3::Z * sign * 24.19);
        for i in 0..4 {
            let mut tri = [base + i, base + (i + 1) % 4, tip];
            if sign < 0. {
                tri.swap(0, 1);
            }
            body.t.push(tri);
        }
    }
    assert!(body.is_watertight());
    r.parts[mid].part.mesh = body;
    assert!(
        plan(&r, [40., 40., 100.], &[], &[]).is_err(),
        "coarse triangle centroid is not a contact witness"
    );
}

#[test]
fn a_two_ended_post_cannot_stand_only_on_pegs() {
    let (mut r, mid) = two_ended_post();
    assert!(plan(&r, [44., 44., 100.], &[], &[]).is_err());
    let plates = plan(&r, BED, &[], &[]).unwrap();
    let p = plates
        .iter()
        .flatten()
        .find(|p| p.part_index == mid)
        .unwrap();
    assert!((Quat::from_array(p.quat) * Vec3::Z).z.abs() < 0.001);
    assert!(p.contact_mm2 > 1000.);
    // Missing joint geometry cannot be treated as an unjointed surface:
    // otherwise the same undersized bed would silently accept a peg tip.
    r.reports[0].joints.clear();
    assert!(plan(&r, [44., 44., 100.], &[], &[]).is_err());
    r.joint_pairs.clear();
    assert!(plan(&r, BED, &[], &[]).is_err());
}

fn neck_split() -> MultiSplitResult {
    let input = [PartMesh {
        name: "figure".into(),
        mesh: block(24., 24., 100.),
    }];
    let points =
        [(-12., -12.), (12., -12.), (12., 12.), (-12., 12.)].map(|(x, y)| Vec3::new(x, y, 10.));
    let mut seam = surface_seam_from_points(&input, &points).unwrap();
    seam.spec.label = "Neck".into();
    split_multi_ex(&input, &[MultiCutItem::Seam(seam)], false, BED).unwrap()
}

fn check_upright_head(source: &MultiSplitResult, plates: &[Vec<print_layout::Placement>]) {
    let p = plates
        .iter()
        .flatten()
        .find(|p| source.parts[p.part_index].part.name == "Head")
        .unwrap();
    let q = Quat::from_array(p.quat);
    let (_, report) = source
        .joint_pairs
        .iter()
        .zip(&source.reports)
        .find(|(pair, _)| pair.peg_part == p.part_index)
        .unwrap();
    let mesh = posed(p, source, 10., BED);
    assert!((q * Vec3::Z).z >= 0.94, "head tipped sideways: {p:?}");
    assert!((q * report.plane_normal).z > 0.999);
    assert!(p.caution && p.reason == "neck");
    let seat = q * report.joints[0].center_3d + Vec3::from(p.translation);
    assert!((seat.z - report.interlock_depth_mm).abs() < 0.001);
    // Only a flat peg tip touches the bed; support under the neck is not adhesion.
    let reach = report.joints[0].radius_mm * std::f32::consts::SQRT_2;
    assert!(mesh
        .v
        .iter()
        .filter(|v| v.z <= 0.2)
        .all(|v| { v.truncate().distance(seat.truncate()) <= reach + 0.001 }));
    let mut tip_area = 0.;
    for t in &mesh.t {
        let tri = t.map(|i| mesh.v[i as usize]);
        if tri.iter().all(|v| v.z.abs() < 0.001) {
            let [a, b, c] = tri;
            tip_area += (b - a).cross(c - a).length() * 0.5;
        }
    }
    assert!(tip_area > 1. && (p.contact_mm2 - tip_area).abs() < 0.01);
}

#[test]
fn head_uses_neck_support_but_identical_generic_peg_does_not() {
    let mut r = neck_split();
    // A different cut order can change the head's index.
    r.parts.swap(0, 1);
    let pair = &mut r.joint_pairs[0];
    std::mem::swap(&mut pair.peg_part, &mut pair.socket_part);
    let plates = plan(&r, BED, &[10.; 2], &[]).unwrap();
    check_upright_head(&r, &plates);
    let head = r.joint_pairs[0].peg_part;
    r.parts[head].part.name = "Arm".into();
    let plates = plan(&r, BED, &[10.; 2], &[]).unwrap();
    let p = plates
        .iter()
        .flatten()
        .find(|p| p.part_index == head)
        .unwrap();
    assert_ne!(p.reason, "neck");
    assert!((Quat::from_array(p.quat) * Vec3::Z).z < 0.94);
}

#[test]
fn head_requires_mass_to_be_above_the_supported_collar() {
    let mut r = neck_split();
    let head = r.joint_pairs[0].peg_part;
    // Shear only the crown. The peg and supportable neck stay unchanged.
    for v in &mut r.parts[head].part.mesh.v {
        v.x += (v.z - 10.).max(0.);
    }
    assert_eq!(
        plan(&r, BED, &[], &[]).unwrap_err(),
        "PLATE_FIT: unsafe_head"
    );
}

#[test]
fn head_refuses_sideways_fallback_and_point_contact() {
    let mut r = neck_split();
    assert_eq!(
        plan(&r, [260., 260., 30.], &[], &[]).unwrap_err(),
        "PLATE_FIT: unsafe_head"
    );
    let head = r.joint_pairs[0].peg_part;
    let mesh = &mut r.parts[head].part.mesh;
    mesh.v
        .iter_mut()
        .min_by(|a, b| a.z.total_cmp(&b.z))
        .unwrap()
        .z -= 0.1;
    assert_eq!(
        plan(&r, BED, &[], &[]).unwrap_err(),
        "PLATE_FIT: unsafe_head"
    );
}

// Independent, fixed-threshold checks shared by both generations of poses.
// Use the preset analyzer's 0.30 mm centroid band and 45 degree support rule.
fn comparison(mesh: &Mesh) -> (f64, f64, f64) {
    let mut contact = 0.;
    let mut overhang = 0.;
    for tri in &mesh.t {
        let [a, b, c] = tri.map(|i| mesh.v[i as usize]);
        let area = (b - a).cross(c - a) * 0.5;
        if area.z < -std::f32::consts::FRAC_1_SQRT_2 * area.length() {
            if a.z + b.z + c.z <= 0.9 {
                contact += area.length() as f64;
            } else {
                overhang += area.length() as f64;
            }
        }
    }
    (
        contact,
        overhang,
        mesh.bbox().unwrap().1.z as f64 / contact.sqrt().max(1.),
    )
}
fn compare(name: &str, source: &MultiSplitResult) -> Vec<Vec<print_layout::Placement>> {
    let mut old = source.clone();
    arrange_surface_parts(&mut old, BED).unwrap();
    let now = std::time::Instant::now();
    let plates = plan(source, BED, &vec![10.; source.parts.len()], &[]).unwrap();
    eprintln!("{name} {} plates planning {:?}, contact / overhang / height:contact ratio / outward joint Z [peg then socket]",plates.len(),now.elapsed());
    let mut ids = vec![];
    // Exercise standards-based 3MF round trips on both the trophy shells and
    // the more intricate figure. Never write into the input directory.
    if let Some(folder) = std::env::var_os("INVORA_LAYOUT_OUT") {
        for (index, plate) in plates.iter().enumerate() {
            let path =
                std::path::PathBuf::from(&folder).join(format!("{name}-{:02}.3mf", index + 1));
            assert!(!path.exists());
            let meshes = plate
                .iter()
                .map(|pose| posed(pose, source, 10., BED))
                .collect::<Vec<_>>();
            let refs = plate
                .iter()
                .zip(&meshes)
                .map(|(pose, mesh)| (source.parts[pose.part_index].part.name.as_str(), mesh))
                .collect::<Vec<_>>();
            write_3mf(&path, &refs).unwrap();
            let restored = load_parts(&path).unwrap();
            assert_eq!(restored.len(), meshes.len());
            for (part, expected) in restored.iter().zip(&meshes) {
                assert!(part.mesh.is_watertight());
                assert_eq!(part.mesh.t.len(), expected.t.len());
                assert!(part.mesh.bbox().unwrap().0.z.abs() < 0.001);
                assert!(part
                    .mesh
                    .t
                    .iter()
                    .flatten()
                    .zip(expected.t.iter().flatten())
                    .all(|(&actual, &before)| part.mesh.v[actual as usize]
                        .distance(expected.v[before as usize])
                        < 0.001));
            }
            eprintln!(
                "Verified {} reloaded parts: {}",
                restored.len(),
                path.display()
            );
        }
    }
    let mut before_total = [0.; 3];
    let mut after_total = [0.; 3];
    for p in plates.iter().flatten() {
        let i = p.part_index;
        ids.push(i);
        let mesh = posed(p, source, 10., BED);
        let before = comparison(&old.parts[i].part.mesh);
        let after = comparison(&mesh);
        for (total, (a, b, c)) in [(&mut before_total, before), (&mut after_total, after)] {
            total[0] += a;
            total[1] += b;
            total[2] += c;
        }
        let joints = source.joint_pairs.iter().zip(&source.reports);
        let prior = joints
            .clone()
            .find(|(pair, _)| pair.peg_part == i)
            .map_or(Quat::IDENTITY, |(_, r)| {
                Quat::from_rotation_arc(-r.plane_normal, Vec3::Z)
            });
        let axes = |q: Quat| {
            joints
                .clone()
                .filter_map(|(pair, r)| {
                    let z = (q * r.plane_normal).z;
                    if pair.peg_part == i {
                        Some(("peg", -z))
                    } else if pair.socket_part == i {
                        Some(("socket", z))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        };
        eprintln!("{name}:{i} {} {before:.2?} {:?} -> {after:.2?} {:?} score {:.1} contact {:.2} caution {}",source.parts[i].part.name,axes(prior),axes(Quat::from_array(p.quat)),p.score,p.contact_mm2,p.caution);
        assert!(mesh.is_watertight());
    }
    ids.sort();
    assert_eq!(ids, (0..source.parts.len()).collect::<Vec<_>>());
    eprintln!("{name}: total contact, overhang, summed slenderness {before_total:.2?} -> {after_total:.2?}");
    assert!(after_total[0] > before_total[0]);
    // A leg balanced on one toe can minimize overhang but is unsafe. Report
    // area independently rather than requiring every metric to win at once.
    assert!(after_total[1].is_finite() && after_total[1] > 0.);
    assert!(after_total[2] < before_total[2]);
    plates
}
fn belt_samples() -> [Vec3; 16] {
    [
        [124.89049, 127.15267],
        [125.48691, 121.892075],
        [127.26076, 115.75001],
        [131.65036, 110.08458],
        [139.01833, 107.12738],
        [146.64659, 109.038925],
        [152.64105, 113.82232],
        [155.7612, 120.468346],
        [156.24423, 127.33738],
        [155.72385, 134.46439],
        [152.80527, 141.24158],
        [146.8471, 146.67105],
        [138.78702, 147.68959],
        [131.69736, 145.14555],
        [127.03293, 139.57968],
        [125.20569, 133.00522],
    ]
    .map(|[x, y]| Vec3::new(x, y, 133.5))
}
#[test]
#[ignore = "local INVORA_VEGETA_3MF"]
fn compare_six_seams() {
    let path = std::path::PathBuf::from(std::env::var_os("INVORA_VEGETA_3MF").unwrap());
    let source = load_parts(&path).unwrap();
    let mut waist = surface_seam_from_points(&source, &belt_samples()).unwrap();
    waist.spec.id = 55;
    let mut seams = suggest_surface_seams(&source);
    seams.push(waist);
    let cuts = seams
        .into_iter()
        .map(MultiCutItem::Seam)
        .collect::<Vec<_>>();
    let result = split_multi_ex(&source, &cuts, false, BED).unwrap();
    assert_eq!((result.parts.len(), result.joint_pairs.len()), (7, 6));
    let plates = compare("Vegeta", &result);
    check_upright_head(&result, &plates);
}
#[test]
#[ignore = "local INVORA_TROPHY_V4 and INVORA_TROPHY_V5"]
fn compare_trophies() {
    for key in ["INVORA_TROPHY_V4", "INVORA_TROPHY_V5"] {
        let path = std::path::PathBuf::from(std::env::var_os(key).unwrap());
        let model = load_colored_parts(&path).unwrap();
        let input: Vec<_> = model.parts.into_iter().map(|p| p.part).collect();
        let (lo, hi) = input
            .iter()
            .map(|p| p.mesh.bbox().unwrap())
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
            .unwrap();
        let z = lo.z + (hi.z - lo.z) * 0.28;
        let mut rim = vec![];
        for p in &input {
            for t in &p.mesh.t {
                for j in 0..3 {
                    let (a, b) = (p.mesh.v[t[j] as usize], p.mesh.v[t[(j + 1) % 3] as usize]);
                    if a.z < z && b.z >= z {
                        rim.push(a.lerp(b, (z - a.z) / (b.z - a.z)));
                    }
                }
            }
        }
        let center = (rim.iter().copied().reduce(Vec3::min).unwrap()
            + rim.iter().copied().reduce(Vec3::max).unwrap())
            * 0.5;
        rim.retain(|p| p.y < center.y);
        rim.sort_by(|a, b| a.x.total_cmp(&b.x));
        let stroke: Vec<_> = (0..19)
            .map(|i| rim[i * (rim.len() - 1) / 18] + Vec3::Z * (i as f32 * 2.).sin() * 0.18)
            .collect();
        eprintln!("{} source objects, front stroke at z={z}", input.len());
        let s = surface_seam_from_stroke(&input, &stroke, Vec3::Y).unwrap();
        let result = split_multi_ex(&input, &[MultiCutItem::Seam(s)], false, BED).unwrap();
        assert_eq!((result.parts.len(), result.joint_pairs.len()), (2, 1));
        compare(key, &result);
    }
}
