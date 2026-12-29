use glam::Vec3;
use invora_print_studio::{
    arrange_surface_parts, load_parts, split_multi_ex, suggest_surface_seams,
    surface_seam_from_points, surface_seam_from_stroke, surface_seam_from_strokes, write_3mf,
    CutSpec, JointKind, Mesh, MultiCutItem, PartMesh, SurfaceSeam,
};
use std::path::PathBuf;

const BED: [f32; 3] = [260.0, 260.0, 255.0];

// Source-world witness patches: these are not candidate locations for the cutter.
#[test]
#[ignore = "local 3MF: cargo test --test surface_seams -- --ignored --nocapture"]
fn full_limbs_neck_root_and_five_sockets() {
    let path = PathBuf::from(
        std::env::var_os("INVORA_VEGETA_3MF")
            .unwrap_or_else(|| r"C:\Users\Admin\Downloads\Vegeta+Ultra+Ego+Angry.3mf".into()),
    );
    let parts = load_parts(&path).expect("provide the source model via INVORA_VEGETA_3MF");
    assert_eq!(parts[0].mesh.t.len(), 962120);
    let proposals = suggest_surface_seams(&parts);
    for s in &proposals {
        eprintln!(
            "{} {:?} {:?} {:?}",
            s.spec.label,
            s.spec.origin,
            s.spec.normal,
            s.points.iter().fold(
                (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
                |(l, h), &q| (l.min(q), h.max(q))
            )
        );
    }
    let seams: Vec<_> = proposals.into_iter().map(MultiCutItem::Seam).collect();
    assert_eq!(seams.len(), 5);
    let result = split_multi_ex(&parts, &seams, false, BED).unwrap();
    assert_eq!(result.parts.len(), 6);
    assert_eq!(result.reports.len(), 5);
    assert!(result.all_watertight);
    let meshes: Vec<_> = result.parts.iter().map(|p| &p.part.mesh).collect();
    // Check every original skin vertex, not any synthesized cap or peg.
    let key = |v: Vec3| v.to_array().map(f32::to_bits);
    let mut owner = std::collections::HashMap::new();
    for (index, m) in meshes.iter().enumerate() {
        for &p in &m.v {
            owner.insert(key(p), index);
        }
    }
    let mut count = [0usize; 10];
    for &p in &parts[0].mesh.v {
        let part = owner[&key(p)];
        let inside = |a: f32, b: f32| p.z > a && p.z < b;
        if inside(183., 185.) && p.x > 131. && p.x < 134. && p.y > 122. && p.y < 133. {
            count[0] += 1;
            assert_eq!(part, 1, "throat {p:?}");
        }
        if inside(190., 193.) && p.x < 116. && p.y > 123. && p.y < 132. {
            count[1] += 1;
            assert_eq!(part, 1, "nape {p:?}");
        }
        if inside(172., 180.) && p.y < 100. {
            count[2] += 1;
            assert_ne!(part, 1, "shoulder {p:?}");
        }
        if inside(172., 177.) && p.y > 110. && p.y < 117. && p.x > 140. {
            count[3] += 1;
            assert_ne!(part, 1, "chest {p:?}");
        }
        let i = usize::from(p.y > 128.);
        if (p.y < 91. || p.y > 165.) && inside(145., 156.) {
            count[4 + i] += 1;
            assert_eq!(part, 2 + i, "upper arm {p:?}");
        }
        if (p.y < 91. || p.y > 165.) && inside(161., 170.) {
            count[6 + i] += 1;
            assert_eq!(part, 2 + i, "deltoid {p:?}");
        }
        if (p.y - 128.).abs() > 13. && (p.y - 128.).abs() < 29. && inside(85., 95.) {
            count[8 + i] += 1;
            assert_eq!(part, 4 + i, "thigh {p:?}");
        }
    }
    assert!(count.iter().all(|n| *n > 0));
    eprintln!("Skin witnesses: {count:?}");
    assert!(meshes[1].v.iter().any(|v| v.z > 245.));
    for (i, d) in [-1.0, 1.0].into_iter().enumerate() {
        let side = |v: &Vec3| d * (v.y - 128.);
        assert!(
            meshes[2 + i]
                .v
                .iter()
                .any(|v| side(v) > 40. && (101.0..112.0).contains(&v.z)),
            "missing hand"
        );
        assert!(
            meshes[4 + i].v.iter().any(|v| side(v) > 14. && v.z < 5.),
            "missing foot"
        );
    }
    eprintln!("Insertion order: {:?}", result.assembly_order);
    let mut order = result.assembly_order.clone();
    order.sort_unstable();
    assert_eq!(order, [1, 2, 3, 4, 5]);
    for r in &result.reports {
        eprintln!("{r:?}");
        assert_eq!(r.joints.len(), 1);
        assert!(r.volume_error_pct <= 0.5 && r.min_measured_wall_mm >= 1.6 && r.cap_gap_mm < 0.001);
    }
    let mut arranged = result.clone();
    arrange_surface_parts(&mut arranged, BED).unwrap();
    for p in &arranged.parts {
        let (lo, hi) = p.part.mesh.bbox().unwrap();
        assert!(
            lo.z.abs() < 0.0001 && lo.min_element() >= -0.0001 && hi.cmple(Vec3::from(BED)).all()
        );
    }
    if let Some(file) = std::env::var_os("INVORA_SURFACE_OUT") {
        let named: Vec<_> = result
            .parts
            .iter()
            .map(|p| (p.part.name.as_str(), &p.part.mesh))
            .collect();
        write_3mf(&PathBuf::from(&file), &named).unwrap();
        let parts = load_parts(&PathBuf::from(file)).unwrap();
        assert_eq!(parts.len(), 6);
        assert!(parts.iter().all(|p| p.mesh.is_watertight()));
    }
}

fn prism() -> Vec<PartMesh> {
    let mut m = Mesh::default();
    for z in [-16., 16.] {
        for (x, y) in [(-12., -12.), (12., -12.), (12., 12.), (-12., 12.)] {
            m.v.push(Vec3::new(x, y, z));
        }
    }
    m.t.extend([[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7]]);
    for a in 0..4 {
        let b = (a + 1) % 4;
        m.t.extend([[a, b, b + 4], [a, b + 4, a + 4]]);
    }
    vec![PartMesh {
        name: "post".into(),
        mesh: m,
    }]
}

#[test]
fn full_resolution_cut_tracks_a_moved_handle_and_refuses_crossings() {
    let source = prism();
    assert!(suggest_surface_seams(&source).is_empty());
    let mut points = [
        Vec3::new(-12., -12., 2.),
        Vec3::new(12., -12., -2.),
        Vec3::new(12., 12., 2.),
        Vec3::new(-12., 12., -2.),
    ];
    let seam = surface_seam_from_points(&source, &points).unwrap();
    for z in [2., 3.5] {
        let mut edited = seam.clone();
        edited.points[0].z = z;
        let output = split_multi_ex(&source, &[MultiCutItem::Seam(edited)], false, BED).unwrap();
        assert_eq!(output.parts.len(), 2);
        for p in &output.parts {
            let m = &p.part.mesh;
            assert!(m.is_watertight());
            assert!(
                m.v.iter()
                    .any(|v| v.distance(Vec3::new(-12., -12., z)) < 0.02),
                "missing displaced handle"
            );
            for q in &points[1..] {
                assert!(m.v.iter().any(|v| v.distance(*q) < 0.02));
            }
        }
    }
    points.swap(1, 2);
    assert!(surface_seam_from_points(&source, &points).is_err());
    assert!(surface_seam_from_points(&source, &points[..3]).is_err());
    let mut bad = seam.clone();
    bad.points[1].x = f32::NAN;
    assert!(split_multi_ex(&source, &[MultiCutItem::Seam(bad)], false, BED).is_err());
    let mut bad = seam;
    bad.spec.min_wall = 20.;
    assert!(split_multi_ex(&source, &[MultiCutItem::Seam(bad)], false, BED).is_err());
}

#[test]
fn nested_loops_allow_whole_transfers_but_reject_socket_damage() {
    let mut source = prism();
    for v in &mut source[0].mesh.v {
        v.z *= 4.;
    }
    let knots = |z| {
        [
            Vec3::new(-12., -12., z),
            Vec3::new(12., -12., z),
            Vec3::new(12., 12., z),
            Vec3::new(-12., 12., z),
        ]
    };
    let cut = |z, id| {
        let mut s = surface_seam_from_points(&source, &knots(z)).unwrap();
        s.spec.id = id;
        MultiCutItem::Seam(s)
    };
    let first = cut(35., 71);
    assert!(matches!(&first, MultiCutItem::Seam(s) if s.spec.joint == JointKind::SquarePegAuto));
    let cuts = [first.clone(), cut(10., 14)];
    let result = split_multi_ex(&source, &cuts, false, BED).unwrap();
    assert_eq!(result.assembly_order, [2, 1]);
    assert_eq!(
        (
            result.joint_pairs[0].socket_part,
            result.joint_pairs[0].peg_part
        ),
        (2, 1)
    );
    assert_eq!(result.parts[1].explode_dir, Vec3::Z * 2.);
    let reversed =
        split_multi_ex(&source, &[cuts[1].clone(), cuts[0].clone()], false, BED).unwrap();
    assert_eq!(reversed.assembly_order, [1, 2]);
    assert_eq!(
        (
            reversed.joint_pairs[1].socket_part,
            reversed.joint_pairs[1].peg_part
        ),
        (1, 2)
    );
    let mut flip = cut(35., 33);
    if let MultiCutItem::Seam(s) = &mut flip {
        s.spec.normal = -s.spec.normal;
    }
    let flipped = split_multi_ex(&source, &[cuts[1].clone(), flip], false, BED).unwrap();
    assert_eq!(
        (
            flipped.joint_pairs[0].socket_part,
            flipped.joint_pairs[0].peg_part
        ),
        (0, 2)
    );
    assert_eq!(
        (
            flipped.joint_pairs[1].socket_part,
            flipped.joint_pairs[1].peg_part
        ),
        (1, 2)
    );
    assert_eq!(flipped.assembly_order, [2, 1]);
    assert_eq!(flipped.parts[1].explode_dir, Vec3::Z * 2.);
    for z in [33., 35.6, 35.] {
        let error = split_multi_ex(&source, &[first.clone(), cut(z, 14)], false, BED).unwrap_err();
        assert!(
            error.starts_with("seam:14,71:damage:"),
            "missing conflicting IDs for z={z}: {error}"
        );
    }
    let mut several = source.clone();
    several.push(source[0].clone());
    assert!(surface_seam_from_points(&several, &knots(4.)).is_err());
}

fn local_plane(mut spec: CutSpec, origin: Vec3, radius: f32) -> MultiCutItem {
    spec.id = 6;
    spec.label = "Waist".into();
    spec.origin = origin;
    spec.normal = Vec3::Z;
    spec.radius_mm = Some(radius);
    spec.joint = JointKind::SquarePegAuto;
    MultiCutItem::Plane {
        spec,
        allow_unjointed: false,
    }
}

#[test]
fn mixed_plane_uses_the_clicked_rim_and_preserves_joint_ownership_in_either_order() {
    let mut source = prism();
    for v in &mut source[0].mesh.v {
        v.z *= 4.;
    }
    let knots = source[0].mesh.v[..4]
        .iter()
        .map(|p| p.with_z(35.))
        .collect::<Vec<_>>();
    let mut upper = surface_seam_from_points(&source, &knots).unwrap();
    upper.spec.id = 71;
    let plane = |x, z, radius| local_plane(upper.spec.clone(), Vec3::new(x, 5., z), radius);
    let seam = MultiCutItem::Seam(upper.clone());
    // The hit is in the middle of a long edge. The selection disk contains
    // neither the whole section nor even a single corner of the post.
    let mut items = [seam.clone(), plane(12., 10., 4.)];
    for (slot, order) in [(1, [2, 1]), (0, [1, 2])] {
        let out = split_multi_ex(&source, &items, false, BED).unwrap();
        assert_eq!(out.parts.len(), 3);
        assert!(out.all_watertight);
        assert_eq!(out.assembly_order, order);
        assert_eq!(out.joint_pairs[1 - slot].socket_part, slot + 1);
        let report = &out.reports[slot];
        assert_eq!(report.joints[0].kind, JointKind::SquarePegAuto);
        assert_eq!(report.plane_normal, Vec3::Z);
        assert!((report.plane_origin.z - 10.).abs() < 0.001);
        items.reverse();
    }
    let fail = |item| split_multi_ex(&source, &[seam.clone(), item], false, BED).unwrap_err();
    assert!(fail(plane(14., 10., 20.)).starts_with("seam:6:loop:Local plane"));
    for z in [33., 35.6] {
        let error = fail(plane(12., z, 4.));
        assert!(error.starts_with("seam:6,71:damage:"), "{z}: {error}");
    }
    for r in [0., -1., f32::NAN, f32::INFINITY] {
        assert!(fail(plane(12., 10., r)).contains("Local plane"));
    }
    let MultiCutItem::Plane { mut spec, .. } = plane(12., 10., 4.) else {
        unreachable!()
    };
    fail(MultiCutItem::Plane {
        spec: spec.clone(),
        allow_unjointed: true,
    });
    fail(MultiCutItem::Plane {
        spec: CutSpec {
            radius_mm: None,
            ..spec.clone()
        },
        allow_unjointed: false,
    });
    spec.joint = JointKind::Dovetail;
    fail(MultiCutItem::Plane {
        spec,
        allow_unjointed: false,
    });

    let doubled = [source[0].clone(), source[0].clone()];
    let error = split_multi_ex(&doubled, &[plane(12., 10., 4.), seam], false, BED).unwrap_err();
    assert!(
        error.starts_with("seam:6:loop:Local plane") && error.contains("ambiguous"),
        "{error}"
    );
}

#[test]
#[ignore = "local 3MF: set INVORA_VEGETA_3MF"]
fn mixed_flat_waist_and_three_suggested_seams_leave_both_arms_whole() {
    let path = std::env::var_os("INVORA_VEGETA_3MF").expect("set INVORA_VEGETA_3MF");
    let source = load_parts(std::path::Path::new(&path)).unwrap();
    let seams = suggest_surface_seams(&source);
    let origin = Vec3::new(140., 127.8, 125.);
    for (radius, first) in [(28., false), (20., true)] {
        let mut items: Vec<_> = seams[..3].iter().cloned().map(MultiCutItem::Seam).collect();
        let slot = if first { 0 } else { 3 };
        items.insert(slot, local_plane(seams[0].spec.clone(), origin, radius));
        let out = split_multi_ex(&source, &items, false, BED).unwrap();
        assert_eq!(out.parts.len(), 5);
        assert!(out.all_watertight && out.parts.iter().all(|p| p.part.mesh.is_watertight()));
        assert_eq!(out.joint_pairs.len(), 4);
        assert!(out
            .reports
            .iter()
            .all(|r| r.joints.len() == 1 && r.min_wall_ok));
        assert!((out.reports[slot].plane_origin.z - origin.z).abs() < 0.001);
        assert_eq!(out.reports[slot].plane_normal, Vec3::Z);
        let torso = slot + 1;
        assert_eq!(out.assembly_order[0], torso);
        for (i, pair) in out.joint_pairs.iter().enumerate() {
            assert_eq!(pair.socket_part, if i == slot { 0 } else { torso });
        }
        for name in ["Right arm", "Left arm"] {
            let arm = out.parts.iter().find(|p| p.part.name == name).unwrap();
            let (lo, hi) = arm.part.mesh.bbox().unwrap();
            assert!(
                lo.z < 112. && hi.z > 161.,
                "missing hand or shoulder: {name}"
            );
        }
    }
}

#[test]
fn corner_arc_is_not_a_whole_perimeter() {
    let source = prism();
    let knots = [
        Vec3::new(-12., -5., 0.),
        Vec3::new(-12., -12., 0.),
        Vec3::new(-8., -12., 0.),
        Vec3::new(-5., -12., 0.),
    ];
    let cut = surface_seam_from_points(&source, &knots).unwrap();
    assert!(
        split_multi_ex(&source, &[MultiCutItem::Seam(cut)], false, BED)
            .unwrap_err()
            .contains("loop")
    );
}

#[test]
fn manual_raised_arm_uses_the_local_axis_not_world_height() {
    let mut source = prism();
    let q = glam::Quat::from_rotation_x(-1.1);
    for v in &mut source[0].mesh.v {
        *v = q * *v;
    }
    let knots = [
        Vec3::new(-12., -12., 3.),
        Vec3::new(12., -12., 1.),
        Vec3::new(12., 12., 3.),
        Vec3::new(-12., 12., 1.),
    ]
    .map(|p| q * p);
    let s = surface_seam_from_points(&source, &knots).unwrap();
    assert!(s.spec.normal.dot(q * Vec3::Z) > 0.99);
    let r = split_multi_ex(&source, &[MultiCutItem::Seam(s)], true, BED).unwrap();
    assert!(r.all_watertight);
    assert_eq!(r.assembly_order, vec![1]);
    assert_eq!(r.parts.len(), 2);
    let mut too_small = r.clone();
    assert!(arrange_surface_parts(&mut too_small, [12., 12., 12.]).is_err());
    assert_eq!(too_small.parts[0].part.mesh.v, r.parts[0].part.mesh.v);
}

// Geometry sampled along the original belt, not inferred by the engine.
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
#[ignore = "local 3MF: set INVORA_VEGETA_3MF"]
fn waist_keeps_all_six_joints_in_either_cut_order() {
    let path = std::env::var_os("INVORA_VEGETA_3MF").expect("set INVORA_VEGETA_3MF");
    let source = load_parts(std::path::Path::new(&path)).unwrap();
    let mut waist = surface_seam_from_points(&source, &belt_samples()).unwrap();
    waist.spec.id = 55;
    let mut seams = suggest_surface_seams(&source);
    assert_eq!(seams.len(), 5);
    seams.push(waist);
    for name in ["waist-last", "waist-first"] {
        let items: Vec<_> = seams.iter().cloned().map(MultiCutItem::Seam).collect();
        let mut result =
            split_multi_ex(&source, &items, false, BED).expect("waist and intact prior joints");
        assert_eq!(result.parts.len(), 7);
        assert_eq!(result.reports.len(), 6);
        assert!(result.all_watertight);
        assert!(result.reports.iter().all(|r| r.joints.len() == 1
            && r.min_measured_wall_mm >= 1.6
            && r.cap_gap_mm < 0.001
            && r.volume_error_pct < 0.5));
        let mut order = result.assembly_order.clone();
        order.sort_unstable();
        assert_eq!(order, [1, 2, 3, 4, 5, 6]);
        let pairs = result
            .joint_pairs
            .iter()
            .map(|p| (p.socket_part, p.peg_part))
            .collect::<Vec<_>>();
        let expected = if name == "waist-last" {
            [(6, 1), (6, 2), (6, 3), (0, 4), (0, 5), (0, 6)]
        } else {
            [(0, 1), (1, 2), (1, 3), (1, 4), (0, 5), (0, 6)]
        };
        assert_eq!(pairs, expected);
        for ((socket, peg), report) in pairs.iter().copied().zip(&result.reports) {
            let delta = result.parts[peg].explode_dir - result.parts[socket].explode_dir;
            assert!(delta.distance(report.plane_normal) < 1e-5);
        }
        let out = std::env::var_os("INVORA_WAIST_OUT").map(PathBuf::from);
        let joints:Vec<_>=pairs.iter().zip(&result.reports).map(|(&(socket,peg),r)|serde_json::json!({"socket":socket,"peg":peg,"center":r.plane_origin.to_array(),"normal":r.plane_normal.to_array(),"min_wall":r.min_measured_wall_mm,"depth":r.joints[0].depth_mm,"radius":r.joints[0].radius_mm,"axial":r.measured_axial_clear_mm,"radial":r.measured_radial_clear_mm})).collect();
        let metadata = serde_json::json!({"assembly_order":result.assembly_order,"joints":joints});
        eprintln!("{name}: {metadata}");
        if let Some(dir) = &out {
            std::fs::write(dir.join(format!("{name}.json")), metadata.to_string()).unwrap();
        }
        for variant in ["assembled", "plate"] {
            if variant == "plate" {
                arrange_surface_parts(&mut result, BED).unwrap();
            }
            if let Some(dir) = &out {
                let parts: Vec<_> = result
                    .parts
                    .iter()
                    .map(|p| (p.part.name.as_str(), &p.part.mesh))
                    .collect();
                write_3mf(&dir.join(format!("{name}-{variant}.3mf")), &parts).unwrap();
            }
        }
        seams.rotate_right(1);
    }
}

#[test]
fn smart_draw_dense_uneven_front_line_preserves_tilt_and_splits_once() {
    let source = prism();
    let mut points = vec![];
    for i in 0..=360 {
        let x = 22. * (i as f32 / 360.).powi(3) - 11.;
        let p = Vec3::new(x, -12., 1. + 0.2 * x + 0.15 * (x * 3.).sin());
        points.extend([p, p]);
        if i == 310 {
            points.extend([p - 1.2 * Vec3::X, p]);
        }
    }
    let s = surface_seam_from_stroke(&source, &points, Vec3::Y).unwrap();
    assert!((4..=128).contains(&s.points.len()));
    assert!(s.points.iter().all(|p| (p.z - 1. - 0.2 * p.x).abs() < 0.3));
    assert!(s.points.iter().any(|p| p.y > 11.9));
    let out = split_multi_ex(&source, &[MultiCutItem::Seam(s)], false, BED).unwrap();
    assert_eq!((out.parts.len(), out.joint_pairs.len()), (2, 1));
    assert!(out.all_watertight);
}

#[test]
fn smart_draw_wobble_on_a_flat_face_is_not_a_face_cut() {
    let source = prism();
    let points: Vec<_> = (-20..=20)
        .map(|i| {
            let x = i as f32 / 2.;
            Vec3::new(x, -12., 1.25 * (x * 1.6).cos())
        })
        .collect();
    let s = surface_seam_from_stroke(&source, &points, Vec3::Y).unwrap();
    assert!(s.spec.normal.dot(Vec3::Z) > 0.99);
    assert!(s.points.iter().all(|p| p.z.abs() < 0.5));
}

#[test]
fn smart_draw_noisy_half_section_reversed_and_near_closed() {
    let source = prism();
    let mut points = vec![
        Vec3::new(-12., 0., 2.1),
        Vec3::new(-12., -12., 1.8),
        Vec3::new(0., -12., 2.2),
        Vec3::new(12., -12., 1.9),
        Vec3::new(12., 0., 2.1),
    ];
    let a = surface_seam_from_stroke(&source, &points, Vec3::Y).unwrap();
    points.reverse();
    let b = surface_seam_from_stroke(&source, &points, Vec3::Y).unwrap();
    assert!(a.spec.normal.dot(b.spec.normal) > 0.999);
    assert!(a.spec.origin.distance(b.spec.origin) < 0.1);
    points.extend([
        Vec3::new(-12., 12., 2.),
        Vec3::new(12., 12., 2.),
        Vec3::new(12., 0.2, 2.),
    ]);
    let c = surface_seam_from_stroke(&source, &points, Vec3::Y).unwrap();
    for s in [a, b, c] {
        assert!(s.points.iter().all(|v| (v.z - 2.).abs() < 0.5));
        assert!(s.points.iter().any(|v| v.y > 11.9));
    }
}

#[test]
fn smart_draw_prefers_a_nearby_groove_but_not_a_distant_one() {
    let mut source = prism();
    let m = &mut source[0].mesh;
    let base = m.v[..4].to_vec();
    m.v.clear();
    m.t = vec![[0, 2, 1], [0, 3, 2], [16, 17, 18], [16, 18, 19]];
    for (i, (z, r)) in [(-16., 12.), (-2., 12.), (0., 10.), (2., 12.), (16., 12.)]
        .into_iter()
        .enumerate()
    {
        for p in &base {
            m.v.push(Vec3::new(p.x.signum() * r, p.y.signum() * r, z));
        }
        if i > 0 {
            for j in 0..4 {
                let a = 4 * (i as u32 - 1) + j;
                let b = 4 * (i as u32 - 1) + (j + 1) % 4;
                m.t.extend([[a, b, b + 4], [a, b + 4, a + 4]]);
            }
        }
    }
    for (z, r, expected) in [(0.5, 10.5, 0.), (5., 12., 5.)] {
        let points = [-10., -5., 0., 5., 10.].map(|x| Vec3::new(x, -r, z));
        let s = surface_seam_from_stroke(&source, &points, Vec3::Y).unwrap();
        assert_eq!(s.spec.joint, JointKind::SquarePegAuto);
        assert!(
            (s.spec.origin.z - expected).abs() < 0.2,
            "{:?}",
            s.spec.origin
        );
    }
}

#[test]
fn smart_draw_refuses_tiny_disconnected_and_competing_traces() {
    let mut source = prism();
    let line = [-10., -5., 0., 5., 10.].map(|x| Vec3::new(x, -12., 0.));
    let tiny = line.map(|p| Vec3::new(p.x * 0.02, p.y, p.z));
    assert!(surface_seam_from_stroke(&source, &tiny, Vec3::Y).is_err());
    let mut jump = line;
    jump[3].y = 12.;
    assert!(surface_seam_from_stroke(&source, &jump, Vec3::Y).is_err());
    // Two equally close, overlapping rims in one mesh must not be guessed.
    let m = &mut source[0].mesh;
    m.v.extend_from_within(..);
    for (i, p) in m.v.iter_mut().enumerate() {
        p.y += if i < 8 { -0.25 } else { 0.25 };
    }
    m.t.extend_from_within(..);
    for tri in &mut m.t[12..] {
        *tri = tri.map(|i| i + 8);
    }
    let err = surface_seam_from_stroke(&source, &line, Vec3::Y).unwrap_err();
    assert!(err.contains("ambiguous"), "{err}");
}

#[test]
#[ignore = "local 3MF: set INVORA_VEGETA_3MF"]
fn smart_draw_front_belt_alone_and_with_five_auto_seams() {
    let path = std::env::var_os("INVORA_VEGETA_3MF").expect("set INVORA_VEGETA_3MF");
    let source = load_parts(std::path::Path::new(&path)).unwrap();
    let front: Vec<_> = belt_samples()[4..=12]
        .iter()
        .enumerate()
        .map(|(i, &p)| p + Vec3::Z * (0.45 * (i as f32 * 2.6).sin()))
        .collect();
    let mut waist = surface_seam_from_stroke(&source, &front, -Vec3::X).unwrap();
    waist.spec.id = 55;
    eprintln!(
        "Smart belt: {:?}, {:?}",
        waist.spec.origin, waist.spec.normal
    );
    assert_waist_joins_five_auto_seams(&source, waist);
}

// The finished belt must sit on the waist, split alone, and leave all six joints intact.
fn assert_waist_joins_five_auto_seams(source: &[PartMesh], waist: SurfaceSeam) {
    assert!(waist
        .points
        .iter()
        .all(|v| (v.y - 128.).abs() < 25. && (v.z - 133.5).abs() < 2.));
    let single = split_multi_ex(source, &[MultiCutItem::Seam(waist.clone())], false, BED).unwrap();
    assert_eq!((single.parts.len(), single.joint_pairs.len()), (2, 1));
    assert!(single.all_watertight);
    let mut seams: Vec<_> = suggest_surface_seams(source)
        .into_iter()
        .map(MultiCutItem::Seam)
        .collect();
    assert_eq!(seams.len(), 5);
    seams.push(MultiCutItem::Seam(waist));
    let out = split_multi_ex(source, &seams, false, BED).unwrap();
    assert_eq!(
        (out.parts.len(), out.joint_pairs.len(), out.reports.len()),
        (7, 6, 6)
    );
    assert!(out.all_watertight && out.parts.iter().all(|p| p.part.mesh.is_watertight()));
    assert!(out.reports.iter().all(|r| r.joints.len() == 1
        && r.min_measured_wall_mm >= 1.6
        && r.cap_gap_mm < 0.001
        && r.volume_error_pct < 0.5));
    assert_eq!(
        out.joint_pairs
            .iter()
            .map(|p| (p.socket_part, p.peg_part))
            .collect::<Vec<_>>(),
        [(6, 1), (6, 2), (6, 3), (0, 4), (0, 5), (0, 6)]
    );
    for (i, sign) in [-1., 1.].into_iter().enumerate() {
        let arm = &out.parts[2 + i].part.mesh.v;
        for z in [101.0..112., 145.0..156.] {
            assert!(arm
                .iter()
                .any(|v| sign * (v.y - 128.) > 40. && z.contains(&v.z)));
        }
    }
}

// A hand-drawn line of `n` points that wobbles in height the way a real pen does.
fn pen(a: Vec3, b: Vec3, n: usize, wobble: f32) -> Vec<Vec3> {
    (0..n)
        .map(|i| {
            let t = i as f32 / (n - 1) as f32;
            a.lerp(b, t) + Vec3::Z * wobble * (13. * t + a.x).sin()
        })
        .collect()
}

// One flat, closed ring of the 24 mm post at height `z`, all the way round it.
fn closes_around_the_post(s: &SurfaceSeam, z: f32) {
    assert!((4..=128).contains(&s.points.len()));
    assert!(s.spec.normal.dot(Vec3::Z) > 0.99, "{:?}", s.spec.normal);
    assert!(s.points.iter().all(|p| (p.z - z).abs() < 0.6), "{:?}", s.points);
    assert!(s.points.iter().any(|p| p.y < -11.9));
    assert!(s.points.iter().any(|p| p.y > 11.9));
    assert!(s.points.iter().any(|p| p.x < -11.9));
    assert!(s.points.iter().any(|p| p.x > 11.9));
}

#[test]
fn smart_draw_two_separate_strokes_front_and_back_align_into_one_closed_seam() {
    let source = prism();
    // The front stroke runs left to right. After turning the post, the back stroke
    // is drawn the other way round, slightly higher, with 26 mm of skin untouched
    // on either side between the two.
    let front = pen(Vec3::new(-10., -12., 2.), Vec3::new(10., -12., 1.8), 16, 0.25);
    let back = pen(Vec3::new(-10., 12., 2.2), Vec3::new(10., 12., 2.), 16, 0.3);
    let seam =
        surface_seam_from_strokes(&source, &[front.clone(), back.clone()], Vec3::Y).unwrap();
    closes_around_the_post(&seam, 2.);
    // Stroke order, drawing direction and the camera at confirm time do not change the cut.
    let mut reversed = back.clone();
    reversed.reverse();
    for strokes in [vec![back.clone(), front.clone()], vec![front.clone(), reversed]] {
        let other = surface_seam_from_strokes(&source, &strokes, -Vec3::Y).unwrap();
        assert!(other.spec.normal.dot(seam.spec.normal) > 0.999);
        assert!(other.spec.origin.distance(seam.spec.origin) < 0.1);
    }
    let out = split_multi_ex(&source, &[MultiCutItem::Seam(seam)], false, BED).unwrap();
    assert_eq!((out.parts.len(), out.joint_pairs.len()), (2, 1));
    assert!(out.all_watertight);
    // One polyline would have to draw a chord through the post to bridge the gap.
    assert!(surface_seam_from_stroke(&source, &[front, back].concat(), Vec3::Y).is_err());
}

#[test]
fn smart_draw_tiny_specks_far_apart_do_not_add_up_to_a_ring() {
    let source = prism();
    let speck = |x: f32| pen(Vec3::new(x, -12., 0.), Vec3::new(x + 2., -12., 0.), 3, 0.);
    // Two 2 mm touches 18 mm apart: 4 % of the rim was drawn. The gap is not coverage.
    let err = surface_seam_from_strokes(&source, &[speck(-11.), speck(9.)], Vec3::Y).unwrap_err();
    assert!(err.contains("loop"), "{err}");
    // Isolated clicks have no length of their own.
    let clicks = [-8., 0., 8.].map(|x| vec![Vec3::new(x, -12., 0.)]);
    assert!(surface_seam_from_strokes(&source, &clicks, Vec3::Y).is_err());
    // The same two places really painted are enough: only what was drawn counts.
    let long = |a: f32, b: f32| pen(Vec3::new(a, -12., 0.), Vec3::new(b, -12., 0.), 12, 0.1);
    let s = surface_seam_from_strokes(&source, &[long(-11., -1.), long(1., 11.)], Vec3::Y).unwrap();
    assert!(s.points.iter().all(|p| p.z.abs() < 0.5));
}

#[test]
fn smart_draw_wobbly_strokes_with_a_stray_tail_still_align_cleanly() {
    let source = prism();
    let front = pen(Vec3::new(-10., -12., 2.), Vec3::new(10., -12., 2.), 20, 0.45);
    let mut back = pen(Vec3::new(10., 12., 2.), Vec3::new(-10., 12., 2.), 20, 0.4);
    // The hand slips off the corner and climbs the side of the post.
    back.extend([
        Vec3::new(-12., 11., 2.8),
        Vec3::new(-12., 9., 4.),
        Vec3::new(-12., 7., 6.5),
        Vec3::new(-12., 5., 9.5),
    ]);
    let s = surface_seam_from_strokes(&source, &[front.clone(), back.clone()], Vec3::Y).unwrap();
    closes_around_the_post(&s, 2.);
    // A stray click high on the side, far from the strokes, is ignored too.
    let stray = vec![Vec3::new(12., 0., 12.)];
    let s = surface_seam_from_strokes(&source, &[front.clone(), back, stray], Vec3::Y).unwrap();
    closes_around_the_post(&s, 2.);
    // A lone stroke is the one-element case of the same completion.
    let one = surface_seam_from_stroke(&source, &front, Vec3::Y).unwrap();
    assert_eq!(one.points, surface_seam_from_strokes(&source, &[front], Vec3::Y).unwrap().points);
}

#[test]
fn smart_draw_a_drag_plus_a_click_on_the_far_side_completes_the_ring() {
    let source = prism();
    let drag = pen(Vec3::new(-10., -12., 2.), Vec3::new(10., -12., 2.), 20, 0.2);
    let click = vec![Vec3::new(0., 12., 2.3)];
    let s = surface_seam_from_strokes(&source, &[drag.clone(), click.clone()], Vec3::Y).unwrap();
    closes_around_the_post(&s, 2.);
    // The click may come first, and the camera at confirm time does not matter.
    let first = surface_seam_from_strokes(&source, &[click, drag], -Vec3::Y).unwrap();
    assert!(first.spec.normal.dot(s.spec.normal) > 0.999);
    assert!(first.spec.origin.distance(s.spec.origin) < 0.1);
}

const BOX: [[u32; 3]; 12] = [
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

// An 80 mm square post, optionally with a loose-standing accessory stuck to its back.
fn wide_post(detail_half_height: Option<f32>) -> Vec<PartMesh> {
    let mut source = prism();
    let m = &mut source[0].mesh;
    for v in &mut m.v {
        v.x *= 40. / 12.;
        v.y *= 40. / 12.;
    }
    if let Some(h) = detail_half_height {
        let first = m.v.len() as u32;
        for i in 0..8 {
            let pick = |bit: u32, lo: f32, hi: f32| if i & bit == 0 { lo } else { hi };
            m.v.push(Vec3::new(pick(1, -6., 6.), pick(2, 39., 43.), pick(4, -h, h)));
        }
        m.t.extend(BOX.map(|t| t.map(|i| i + first)));
    }
    source
}

// The 24 mm post with its skin cut into 0.1 mm bands: no two slices 0.25 mm apart share an
// edge. With a detail 0.3 mm tall stuck on the back at height `detail_z`.
fn banded_post(detail_z: Option<f32>) -> Vec<PartMesh> {
    let mut m = Mesh::default();
    let rows = 161;
    for k in 0..rows {
        for (x, y) in [(-12., -12.), (12., -12.), (12., 12.), (-12., 12.)] {
            m.v.push(Vec3::new(x, y, -8. + 0.1 * k as f32));
        }
    }
    let top = 4 * (rows - 1);
    m.t.extend([[0, 2, 1], [0, 3, 2], [top, top + 1, top + 2], [top, top + 2, top + 3]]);
    for k in 0..rows - 1 {
        for a in 0..4 {
            let (b, lo, hi) = ((a + 1) % 4, 4 * k, 4 * k + 4);
            m.t.extend([[lo + a, lo + b, hi + b], [lo + a, hi + b, hi + a]]);
        }
    }
    if let Some(z) = detail_z {
        let first = m.v.len() as u32;
        for i in 0..8 {
            let pick = |bit: u32, lo: f32, hi: f32| if i & bit == 0 { lo } else { hi };
            m.v.push(Vec3::new(pick(1, -3., 3.), pick(2, 11.5, 14.), pick(4, z - 0.15, z + 0.15)));
        }
        m.t.extend(BOX.map(|t| t.map(|i| i + first)));
    }
    vec![PartMesh { name: "banded".into(), mesh: m }]
}

#[test]
fn smart_draw_retries_the_neighbouring_slice_on_a_finely_banded_skin() {
    let stroke = pen(Vec3::new(-10., -12., 2.), Vec3::new(10., -12., 2.), 20, 0.);
    let clear =
        surface_seam_from_strokes(&banded_post(None), std::slice::from_ref(&stroke), Vec3::Y)
            .unwrap();
    assert!(clear.points.iter().all(|p| (p.z - 2.).abs() < 0.05));
    // The detail straddles exactly the slice the stroke asked for. The slice a quarter
    // millimetre away shares no mesh edge with it but is the same rim, so it is used.
    let blocked = banded_post(Some(2.));
    let s = surface_seam_from_strokes(&blocked, &[stroke], Vec3::Y).unwrap();
    assert!(s.points.iter().all(|p| ((p.z - 2.).abs() - 0.25).abs() < 0.05), "{:?}", s.points[0]);
    let out = split_multi_ex(&blocked, &[MultiCutItem::Seam(s)], false, BED).unwrap();
    assert_eq!((out.parts.len(), out.joint_pairs.len()), (2, 1));
    assert!(out.all_watertight);
}

#[test]
fn smart_draw_steps_off_a_blocked_slice_instead_of_failing() {
    let stroke = pen(Vec3::new(-30., -40., 0.), Vec3::new(30., -40., 0.), 30, 0.2);
    let free =
        surface_seam_from_strokes(&wide_post(None), std::slice::from_ref(&stroke), Vec3::Y)
            .unwrap();
    assert!(free.points.iter().all(|p| p.z.abs() < 0.5));
    // A 3.2 mm tall detail straddles every nearby slice, so the cut moves just clear of it.
    let blocked = wide_post(Some(1.6));
    let s = surface_seam_from_strokes(&blocked, &[stroke], Vec3::Y).unwrap();
    assert!(s.points.iter().all(|p| (p.z.abs() - 2.).abs() < 0.3), "{:?}", s.points);
    assert!(s.spec.normal.dot(Vec3::Z) > 0.999);
    let out = split_multi_ex(&blocked, &[MultiCutItem::Seam(s)], false, BED).unwrap();
    assert_eq!((out.parts.len(), out.joint_pairs.len()), (2, 1));
    assert!(out.all_watertight);
}

#[test]
fn smart_draw_gently_tilts_the_cut_when_only_the_far_side_is_blocked() {
    let stroke = pen(Vec3::new(-30., -40., 0.), Vec3::new(30., -40., 0.), 30, 0.2);
    // The detail is 8 mm tall: no slice within 3.5 mm of the stroke can pass it.
    let source = wide_post(Some(4.));
    let s = surface_seam_from_strokes(&source, &[stroke], Vec3::Y).unwrap();
    let tilt = s.spec.normal.dot(Vec3::Z).acos().to_degrees();
    assert!((5.5..12.5).contains(&tilt), "{tilt}");
    // It still runs exactly where it was drawn; only the unseen back rises over the detail.
    assert!(s.points.iter().filter(|p| p.y < -39.).all(|p| p.z.abs() < 0.6));
    assert!(s.points.iter().filter(|p| p.y > 39.).all(|p| p.z.abs() > 4.5));
    let out = split_multi_ex(&source, &[MultiCutItem::Seam(s)], false, BED).unwrap();
    assert_eq!((out.parts.len(), out.joint_pairs.len()), (2, 1));
    assert!(out.all_watertight);
}

#[test]
#[ignore = "local 3MF: set INVORA_VEGETA_3MF"]
fn smart_draw_two_separate_waist_strokes_with_five_auto_seams() {
    let path = std::env::var_os("INVORA_VEGETA_3MF").expect("set INVORA_VEGETA_3MF");
    let source = load_parts(std::path::Path::new(&path)).unwrap();
    let belt = belt_samples();
    // Hand noise: the pen drifts in height and a little along the skin.
    let noisy = |i: usize, p: Vec3| {
        p + Vec3::Z * 0.45 * (i as f32 * 2.6).sin() + Vec3::Y * 0.25 * (i as f32 * 1.9).cos()
    };
    // A front stroke, then (after turning the figure) a back stroke drawn the other
    // way round. About 29 mm of untouched waist lies between them on both sides.
    let front: Vec<_> = belt[6..=9].iter().enumerate().map(|(i, &p)| noisy(i, p)).collect();
    let back: Vec<_> = [2, 1, 0, 15, 14, 13]
        .iter()
        .enumerate()
        .map(|(i, &k)| noisy(i + 3, belt[k]))
        .collect();
    let mut waist = surface_seam_from_strokes(&source, &[front, back], -Vec3::X).unwrap();
    waist.spec.id = 55;
    eprintln!("Two-stroke belt: {:?}, {:?}", waist.spec.origin, waist.spec.normal);
    // It closes all the way round the waist, not only between the two strokes.
    assert!(waist.points.iter().any(|v| v.x > 152.) && waist.points.iter().any(|v| v.x < 128.));
    assert!(waist.points.iter().any(|v| v.y < 110.) && waist.points.iter().any(|v| v.y > 145.));
    assert_waist_joins_five_auto_seams(&source, waist);
}
