use glam::Vec3;
use invora_print_studio::{
    load_colored_parts, split_multi_ex, surface_seam_from_points, surface_seam_from_stroke, Mesh,
    MultiCutItem, PartMesh,
};

const BED: [f32; 3] = [260., 260., 255.];

fn add_box(m: &mut Mesh, center: Vec3, half: Vec3) {
    let offset = m.v.len() as u32;
    for i in 0..8 {
        m.v.push(
            center + half * Vec3::from_array([1, 2, 4].map(|b| if i & b == 0 { -1. } else { 1. })),
        );
    }
    for tri in [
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
    ] {
        m.t.push(tri.map(|i| i + offset));
    }
}

#[test]
fn one_seam_keeps_attached_details_but_refuses_loose_or_straddling_shells() {
    let mut mesh = Mesh::default();
    add_box(&mut mesh, Vec3::ZERO, Vec3::new(12., 12., 22.));
    add_box(&mut mesh, Vec3::new(0., 0., 23.), Vec3::splat(3.));
    add_box(&mut mesh, Vec3::new(12., 0., -15.), Vec3::splat(2.));
    // A tiny ornament touches the cap, not the main body directly.
    add_box(&mut mesh, Vec3::new(0., 0., 26.), Vec3::splat(1.));
    let mut source = [PartMesh {
        name: "Trophy".into(),
        mesh,
    }];
    let knots =
        [(-12., -12.), (12., -12.), (12., 12.), (-12., 12.)].map(|(x, y)| Vec3::new(x, y, 0.));
    let cut = [MultiCutItem::Seam(
        surface_seam_from_points(&source, &knots).unwrap(),
    )];
    let result = split_multi_ex(&source, &cut, false, BED).unwrap();
    assert_eq!((result.parts.len(), result.joint_pairs.len()), (2, 1));
    assert!(result.all_watertight);
    for p in &result.parts {
        let v = &p.part.mesh.v;
        assert_eq!(v.iter().any(|p| p.z > 24.), v.iter().any(|p| p.z == 22.));
        assert_eq!(v.iter().any(|p| p.x > 13.), v.iter().any(|p| p.z == -22.));
    }
    for p in &mut source[0].mesh.v[16..24] {
        p.x += 5.;
    }
    assert!(split_multi_ex(&source, &cut, false, BED).is_err());
    for p in &mut source[0].mesh.v[16..24] {
        p.x -= 5.;
        p.z += 15.;
    }
    assert!(split_multi_ex(&source, &cut, false, BED).is_err());
}

#[test]
#[ignore = "set INVORA_TROPHY to a Star Trophy v4 or v5 model"]
fn star_trophy_front_stroke_keeps_cap_and_plate_on_two_pieces() {
    let path = std::path::PathBuf::from(std::env::var_os("INVORA_TROPHY").unwrap());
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
    assert_eq!(
        (
            result.parts.len(),
            result.reports.len(),
            result.joint_pairs.len()
        ),
        (2, 1, 1)
    );
    assert!(result.all_watertight && result.reports[0].min_wall_ok);
    let mut pieces = result
        .parts
        .iter()
        .map(|p| p.part.mesh.bbox().unwrap())
        .collect::<Vec<_>>();
    pieces.sort_by(|a, b| a.0.z.total_cmp(&b.0.z));
    assert_eq!(pieces[0].0.z, lo.z);
    assert_eq!(pieces[1].1.z, hi.z);
    assert!(pieces[0].1.z < center.z + 15. && pieces[1].0.z > center.z - 15.);
    let skin: std::collections::HashSet<_> = result
        .parts
        .iter()
        .flat_map(|p| &p.part.mesh.v)
        .map(|p| p.to_array().map(f32::to_bits))
        .collect();
    assert!(input
        .iter()
        .flat_map(|p| &p.mesh.v)
        .all(|p| skin.contains(&p.to_array().map(f32::to_bits))));
    eprintln!(
        "{} closed pieces, {} joint, wall {} mm, retained all original vertices",
        result.parts.len(),
        result.joint_pairs.len(),
        result.reports[0].min_measured_wall_mm
    );
}
