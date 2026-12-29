//! Print at 100%; see docs/SPLITTING.md for the socket shape key.
use glam::Vec3;
use invora_print_studio::{
    arrange_for_plate, split, write_3mf, JointKind, Mesh, SplitMode, SplitParams,
};
use std::path::Path;

// Equal inradii make the production splitter choose the same peg for every body.
fn blank(sides: u32) -> Mesh {
    let half_angle = std::f32::consts::PI / sides as f32;
    let radius = 7.5 / half_angle.cos();
    let mut mesh = Mesh::default();
    for z in [0., 9.] {
        for i in 0..sides {
            let (sin, cos) = ((2 * i + 1) as f32 * half_angle).sin_cos();
            // The cut crosses side diagonals at 2/3. Keep these points exactly
            // collinear in f32 so cap triangulation doesn't leave sliver faces.
            const GRID: f32 = 3. / 32768.;
            let snap = |x: f32| (x / GRID).round() * GRID;
            mesh.v
                .push(Vec3::new(snap(radius * cos), snap(radius * sin), z));
        }
    }
    for i in 0..sides {
        let j = (i + 1) % sides;
        mesh.t
            .extend([[i, j, j + sides], [i, j + sides, i + sides]]);
        if i > 0 && j != 0 {
            mesh.t.extend([[0, j, i], [sides, i + sides, j + sides]]);
        }
    }
    mesh
}

fn export(path: &Path) -> Result<(), String> {
    let mut parts = Vec::new();
    for (sides, shape, gap) in [(4, "Square", 0.12), (6, "Hex", 0.15), (48, "Round", 0.20)] {
        let params = SplitParams {
            mode: SplitMode::ManualPlane {
                origin: Vec3::Z * 6.,
                normal: Vec3::Z,
            },
            joint: JointKind::SquarePeg,
            radial_clear: gap,
            ..Default::default()
        };
        let pair = split(&blank(sides), &params)?;
        if parts.is_empty() {
            let (_, peg) = arrange_for_plate(&pair.part_a, &pair.part_b, Vec3::Z);
            parts.push(("Shared Peg".to_owned(), peg));
        }
        parts.push((format!("{shape} socket {gap:.2} mm per side"), pair.part_a));
    }
    for (i, (_, mesh)) in parts.iter_mut().enumerate() {
        let (lo, hi) = mesh.bbox().unwrap();
        let center = ((lo + hi) * 0.5).with_z(lo.z);
        let offset = Vec3::new(100. + i as f32 * 20., 130., 0.) - center;
        for p in &mut mesh.v {
            *p += offset;
        }
    }
    let objects: Vec<_> = parts
        .iter()
        .map(|(name, mesh)| (name.as_str(), mesh))
        .collect();
    write_3mf(path, &objects)
}

fn main() -> Result<(), String> {
    let output = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "Invora-Fit-Test.3mf".into());
    export(Path::new(&output))
}

#[test]
fn printed_dimensions_survive_3mf_round_trip() {
    let path = std::env::temp_dir().join(format!("invora-fit-{}.3mf", std::process::id()));
    export(&path).unwrap();
    let parts = invora_print_studio::load_parts(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(parts.len(), 4);
    let mut right = 0.;
    for (part, sides) in parts.iter().zip([4, 4, 6, 48]) {
        let mesh = &part.mesh;
        let (lo, hi) = mesh.bbox().unwrap();
        assert!(mesh.is_watertight() && mesh.volume_mm3() > 0.);
        for tri in &mesh.t {
            let [a, b, c] = tri.map(|k| mesh.v[k as usize]);
            assert!(
                (b - a).cross(c - a).length() > 0.0001,
                "degenerate face in {}: {a}, {b}, {c}",
                part.name
            );
        }
        assert!(lo.x > right && lo.y > 0. && hi.x < 260. && hi.y < 260.);
        assert!(lo.z.abs() < 0.001 && hi.z < 255.);
        assert_eq!(mesh.v.iter().filter(|p| p.z.abs() < 0.001).count(), sides);
        right = hi.x;
    }

    // Measure the straight rings, not the flared mouth or tapered tip.
    let width = |i: usize, z: f32| {
        let mesh = &parts[i].mesh;
        let (min, max) = mesh.bbox().unwrap();
        let center = (min + max).truncate() * 0.5;
        let ring: Vec<_> = mesh
            .v
            .iter()
            .copied()
            .filter(|p| (p.z - z).abs() < 0.001 && p.truncate().distance(center) > 0.001)
            .collect(); // Exclude the fan center on the peg tip and socket floor.
        assert_eq!(ring.len(), 8);
        let lo = ring.iter().copied().reduce(Vec3::min).unwrap();
        let hi = ring.iter().copied().reduce(Vec3::max).unwrap();
        (hi - lo).truncate()
    };
    assert!(parts[0].name.contains("Peg"));
    let peg = width(0, 6.4); // 3 mm base + 4 mm peg less 0.60 mm chamfer
    assert!(peg.abs_diff_eq(glam::Vec2::splat(5.25), 0.001));
    assert!(width(0, 7.).abs_diff_eq(peg - 1.2, 0.001));
    for (i, gap) in [(1, 0.12), (2, 0.15), (3, 0.20)] {
        assert!(parts[i].name.contains(&format!("{gap:.2}")));
        let top = parts[i].mesh.bbox().unwrap().1.z;
        let bore = peg + 2. * gap;
        assert!(width(i, top - 0.08).abs_diff_eq(bore, 0.001));
        assert!(width(i, top - 4.25).abs_diff_eq(bore, 0.001));
    }
}
