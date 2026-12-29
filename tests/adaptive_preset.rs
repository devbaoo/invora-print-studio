//! Presets must follow how detailed a model really is, not one fixed profile per archetype.
use glam::Vec3;
use invora_print_studio::*;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn box_part(name: &str, x: f32, y: f32, z: f32) -> PartMesh {
    let v = vec![
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(x, 0.0, 0.0),
        Vec3::new(x, y, 0.0),
        Vec3::new(0.0, y, 0.0),
        Vec3::new(0.0, 0.0, z),
        Vec3::new(x, 0.0, z),
        Vec3::new(x, y, z),
        Vec3::new(0.0, y, z),
    ];
    let t = vec![
        [0, 2, 1],
        [0, 3, 2], // bottom
        [4, 5, 6],
        [4, 6, 7], // top
        [0, 1, 5],
        [0, 5, 4], // front
        [1, 2, 6],
        [1, 6, 5], // right
        [2, 3, 7],
        [2, 7, 6], // back
        [3, 0, 4],
        [3, 4, 7], // left
    ];
    PartMesh {
        name: name.into(),
        mesh: Mesh { v, t },
    }
}

fn block_report() -> AnalysisReport {
    analyze_parts(&[box_part("block", 60.0, 60.0, 40.0)], "PLA", 0.4, None).expect("analyze block")
}

fn preset(req: &PresetRequest, rep: &AnalysisReport) -> GeneratedPresetBundle {
    generate_process_preset(req, Some(rep), &CrealityEnv::default()).expect("generate")
}

fn lh(b: &GeneratedPresetBundle) -> f64 {
    b.effective.layer_height_mm.parse().unwrap()
}

#[test]
fn smooth_cubes_are_not_fine_detail_without_a_hint() {
    for side in [20., 40., 50., 60., 80., 120.] {
        let part = box_part("block", side, side, side);
        let rep = analyze_parts(&[part], "PLA", 0.4, None).unwrap();
        let b = preset(&PresetRequest::default(), &rep);
        assert!(
            rep.thin_features.estimated_min_feature_mm >= side as f64 * 0.9,
            "{side}: {:?}",
            rep.thin_features
        );
        assert_eq!(
            rep.classification.archetype,
            Archetype::FunctionalCase,
            "{side} mm"
        );
        assert!(lh(&b) >= 0.20, "{side} mm: {}", lh(&b));
    }
}

#[test]
fn tall_plain_prism_is_not_a_figurine_by_height_alone() {
    let parts = [box_part("block", 30., 30., 90.)];
    let rep = analyze_parts(&parts, "PLA", 0.4, None).unwrap();
    assert_eq!(rep.classification.archetype, Archetype::FunctionalCase);
    assert!(lh(&preset(&PresetRequest::default(), &rep)) >= 0.20);
    let hinted = analyze_parts(&parts, "PLA", 0.4, Some(Archetype::FigurineTrophy)).unwrap();
    assert_eq!(lh(&preset(&PresetRequest::default(), &hinted)), 0.08);
}

#[test]
fn large_flat_faces_do_not_turn_into_thin_raster_lines() {
    let mut part = box_part("block", 120., 120., 84.);
    for angle in [0., 0.32, 0.78] {
        for v in &mut part.mesh.v {
            *v = glam::Quat::from_rotation_z(angle) * *v;
        }
        let rep = analyze_parts(std::slice::from_ref(&part), "PLA", 0.4, None).unwrap();
        assert!(
            rep.thin_features.estimated_min_feature_mm > 10.,
            "{angle}: {:?}",
            rep.thin_features
        );
        assert!(detail_score(&rep) < 0.25);
        assert!(lh(&preset(&PresetRequest::default(), &rep)) >= 0.20);
    }
}

#[test]
fn subdivided_faces_and_rotation_do_not_add_detail() {
    let mut part = box_part("part", 20., 20., 20.);
    for _ in 0..6 {
        for [a, b, c] in std::mem::take(&mut part.mesh.t) {
            let [x, y, z] = [a, b, c].map(|i| part.mesh.v[i as usize]);
            let i = part.mesh.v.len() as u32;
            part.mesh
                .v
                .extend([(x + y) * 0.5, (y + z) * 0.5, (z + x) * 0.5]);
            part.mesh.t.extend([
                [a, i, i + 2],
                [i, b, i + 1],
                [i + 2, i + 1, c],
                [i, i + 1, i + 2],
            ]);
        }
    }
    for v in &mut part.mesh.v {
        *v = glam::Quat::from_rotation_z(0.3) * *v;
    }
    let rep = analyze_parts(&[part], "PLA", 0.4, None).unwrap();
    assert!(detail_score(&rep) < 0.25);
    assert!(lh(&preset(&PresetRequest::default(), &rep)) >= 0.20);
}

#[test]
fn bad_units_rejected_before_allocating_the_grid() {
    let part = box_part("unit_error", 100_000., 1., 1.);
    assert!(analyze_parts(&[part], "PLA", 0.4, None).is_err());
}

#[test]
fn a_narrow_raised_stroke_on_a_plain_base_is_not_lost_in_the_footprint() {
    let base = box_part("part", 30., 30., 18.);
    let mut stroke = box_part("part", 0.9, 8., 0.8);
    for v in &mut stroke.mesh.v {
        *v += Vec3::new(10., 10., 18.);
    }
    let rep = analyze_parts(&[base, stroke], "PLA", 0.4, None).unwrap();
    assert_eq!(rep.classification.archetype, Archetype::FineDetail);
    assert!(lh(&preset(&PresetRequest::default(), &rep)) <= 0.12);
}

#[test]
fn small_text_and_fine_geometry_keep_fine_layers() {
    for part in [
        box_part("lettering", 22., 20., 16.),
        box_part("part", 1.2, 22., 18.),
    ] {
        let rep = analyze_parts(&[part], "PLA", 0.4, None).unwrap();
        assert_eq!(rep.classification.archetype, Archetype::FineDetail);
        assert!(lh(&preset(&PresetRequest::default(), &rep)) <= 0.12);
    }
}

#[test]
fn fast_plate_keeps_the_recommended_joint_shell_even_on_large_nozzles() {
    for (nozzle, layer, floor) in [
        ("0.2", "0.10", 5),
        ("0.4", "0.28", 4),
        ("0.6", "0.30", 3),
        ("0.8", "0.40", 3),
    ] {
        let mut rep = block_report();
        rep.thin_features.recommended_wall_loops = floor;
        let req = PresetRequest {
            intent: PrintIntent::Fast,
            nozzle: nozzle.into(),
            ..Default::default()
        };
        let b =
            invora_print_studio::preset::generate_plate_preset(&req, &rep, &CrealityEnv::default())
                .unwrap();
        assert_eq!(b.effective.nozzle, nozzle);
        assert_eq!(b.effective.wall_loops, floor);
        assert_eq!(b.effective.layer_height_mm, layer);
    }
}

#[test]
fn speed_only_changes_affect_time_not_mass() {
    let rep = block_report();
    let mut req = PresetRequest {
        layer_height: LayerHeightChoice::Lh016,
        wall_loops_override: Some(3),
        infill_density_override: Some(15),
        ..Default::default()
    };
    let auto = preset(&req, &rep).cost_estimate.unwrap();
    req.intent = PrintIntent::Fast;
    let fast = preset(&req, &rep).cost_estimate.unwrap();
    assert_eq!(auto.total_g, fast.total_g);
    assert!(fast.total_print_hours < auto.total_print_hours);
    req.custom_overrides
        .insert("outer_wall_speed".into(), "25".into());
    let slower = preset(&req, &rep).cost_estimate.unwrap();
    assert!(slower.total_print_hours > auto.total_print_hours);
    assert_eq!(slower.total_g, auto.total_g);
}

#[test]
fn support_speed_affects_time_only_when_printing_support() {
    let rep = block_report();
    let mut req = PresetRequest {
        support_mode: SupportModeOverride::TreeHybrid,
        ..Default::default()
    };
    let base = preset(&req, &rep).cost_estimate.unwrap();
    req.custom_overrides
        .insert("support_speed".into(), "25".into());
    let slow = preset(&req, &rep).cost_estimate.unwrap();
    assert_eq!(base.support_g, slow.support_g);
    assert!(slow.total_print_hours > base.total_print_hours);
    req.support_mode = SupportModeOverride::Off;
    let off = preset(&req, &rep).cost_estimate.unwrap();
    assert_eq!(off.support_g, 0.);
    assert!(off.total_print_hours < base.total_print_hours);
}

#[test]
fn custom_overrides_reach_the_effective_summary_and_estimate() {
    let rep = block_report();
    let mut req = PresetRequest {
        support_mode: SupportModeOverride::TreeHybrid,
        ..Default::default()
    };
    let base = preset(&req, &rep).cost_estimate.unwrap();
    assert!(base.support_g > 0.);
    for (key, value) in [
        ("enable_support", "0"),
        ("wall_loops", "4"),
        ("sparse_infill_density", "33%"),
        ("sparse_infill_pattern", "gyroid"),
        ("layer_height", "0.16"),
    ] {
        req.custom_overrides.insert(key.into(), value.into());
    }
    let b = preset(&req, &rep);
    assert_eq!(b.effective.wall_loops, 4);
    assert_eq!(b.effective.infill_density_pct, 33);
    assert_eq!(b.effective.infill_pattern, "gyroid");
    assert_eq!(b.effective.support_mode, "off");
    assert_eq!(b.effective.layer_height_mm, "0.16");
    let cost = b.cost_estimate.unwrap();
    assert_eq!(cost.support_g, 0.);
    assert_eq!(cost.layer_height_mm, 0.16);
    assert!(cost.part_g > base.part_g);
}

#[test]
fn plain_block_scores_below_a_figurine() {
    let block = detail_score(&block_report());
    let fig = detail_score(&analyze_3mf(&fixture("figurine_hair.3mf"), "PLA", 0.4, None).unwrap());
    let bracket = detail_score(
        &analyze_3mf(
            &fixture("bracket_flat.3mf"),
            "PLA",
            0.4,
            Some(Archetype::StructuralBracket),
        )
        .unwrap(),
    );
    assert!(block < 0.25, "block {block}");
    assert!(bracket < 0.25, "bracket {bracket}");
    assert!(
        fig >= 0.25 && fig > block,
        "figurine {fig} vs block {block}"
    );
}

#[test]
fn intent_orders_layer_height_and_print_time_for_a_plain_block() {
    let rep = block_report();
    let by = |intent| {
        let b = preset(
            &PresetRequest {
                intent,
                ..Default::default()
            },
            &rep,
        );
        (lh(&b), b.cost_estimate.expect("estimate").total_print_hours)
    };
    let (q_lh, q_h) = by(PrintIntent::Quality);
    let (a_lh, a_h) = by(PrintIntent::Auto);
    let (f_lh, f_h) = by(PrintIntent::Fast);
    assert!(q_lh < a_lh && a_lh <= f_lh, "layers {q_lh} {a_lh} {f_lh}");
    assert!(
        a_lh >= 0.20,
        "a plain block should not auto-print at {a_lh}"
    );
    assert!(f_h < a_h && a_h < q_h, "hours {f_h} {a_h} {q_h}");
}

#[test]
fn explicit_layer_height_is_never_adapted() {
    let rep = block_report();
    let req = PresetRequest {
        intent: PrintIntent::Fast,
        layer_height: LayerHeightChoice::Lh012,
        ..Default::default()
    };
    assert_eq!(preset(&req, &rep).effective.layer_height_mm, "0.12");
}

#[test]
fn fast_intent_leans_the_interior_of_plain_parts_but_respects_overrides() {
    let rep = block_report();
    let b = preset(
        &PresetRequest {
            intent: PrintIntent::Fast,
            ..Default::default()
        },
        &rep,
    );
    assert_eq!(b.effective.wall_loops, 2);
    assert!(b.effective.infill_density_pct <= 10);
    let b = preset(
        &PresetRequest {
            intent: PrintIntent::Fast,
            wall_loops_override: Some(4),
            infill_density_override: Some(40),
            ..Default::default()
        },
        &rep,
    );
    assert_eq!(
        (b.effective.wall_loops, b.effective.infill_density_pct),
        (4, 40)
    );
}

#[test]
fn figurine_keeps_fine_layers_on_auto_and_balanced() {
    let rep = analyze_3mf(&fixture("figurine_hair.3mf"), "PLA", 0.4, None).unwrap();
    let auto = preset(&PresetRequest::default(), &rep);
    let balanced = preset(
        &PresetRequest {
            intent: PrintIntent::Balanced,
            ..Default::default()
        },
        &rep,
    );
    let quality = preset(
        &PresetRequest {
            intent: PrintIntent::Quality,
            ..Default::default()
        },
        &rep,
    );
    assert_eq!(auto.effective.layer_height_mm, "0.08");
    assert_eq!(balanced.effective.layer_height_mm, "0.12");
    assert!(lh(&quality) <= lh(&auto));
    assert!(auto.validation.valid && quality.validation.valid);
}

#[test]
fn adaptive_layer_height_guards() {
    let a = |rec, arch, score, intent, dim, nozzle, mat| {
        adaptive_layer_height(rec, arch, score, intent, dim, nozzle, mat)
    };
    // Plain block steps coarser; large plain block steps twice.
    assert_eq!(
        a(
            0.16,
            Archetype::FunctionalCase,
            0.10,
            PrintIntent::Auto,
            40.0,
            0.4,
            "PLA"
        ),
        0.20
    );
    assert_eq!(
        a(
            0.16,
            Archetype::FunctionalCase,
            0.10,
            PrintIntent::Auto,
            120.0,
            0.4,
            "PLA"
        ),
        0.24
    );
    // Structural parts, TPU and other nozzles keep the recommendation on Auto.
    assert_eq!(
        a(
            0.20,
            Archetype::StructuralBracket,
            0.05,
            PrintIntent::Auto,
            120.0,
            0.4,
            "PLA"
        ),
        0.20
    );
    assert_eq!(
        a(
            0.16,
            Archetype::FunctionalCase,
            0.05,
            PrintIntent::Fast,
            50.0,
            0.4,
            "TPU"
        ),
        0.16
    );
    assert_eq!(
        a(
            0.30,
            Archetype::FunctionalCase,
            0.05,
            PrintIntent::Fast,
            50.0,
            0.6,
            "PLA"
        ),
        0.28
    );
    // Combs never go coarser, even on Fast.
    assert_eq!(
        a(
            0.12,
            Archetype::CombThinTeeth,
            0.40,
            PrintIntent::Fast,
            40.0,
            0.4,
            "PLA"
        ),
        0.12
    );
    // 0.08 only for Quality on a very detailed model; never below 0.12 otherwise.
    assert_eq!(
        a(
            0.12,
            Archetype::FineDetail,
            0.90,
            PrintIntent::Quality,
            40.0,
            0.4,
            "PLA"
        ),
        0.08
    );
    assert_eq!(
        a(
            0.12,
            Archetype::FineDetail,
            0.60,
            PrintIntent::Quality,
            40.0,
            0.4,
            "PLA"
        ),
        0.12
    );
    assert_eq!(
        a(
            0.12,
            Archetype::FineDetail,
            0.90,
            PrintIntent::Auto,
            40.0,
            0.4,
            "PLA"
        ),
        0.12
    );
    // Never leaves the ladder.
    assert_eq!(
        a(
            0.28,
            Archetype::FunctionalCase,
            0.05,
            PrintIntent::Fast,
            200.0,
            0.4,
            "PLA"
        ),
        0.28
    );
    // Off-ladder recommendation (0.10) is snapped, not guessed.
    assert_eq!(
        a(
            0.10,
            Archetype::FunctionalCase,
            0.05,
            PrintIntent::Fast,
            50.0,
            0.4,
            "PLA"
        ),
        0.10
    );
}

#[test]
fn mesh_fallback_matches_the_preset_estimate_instead_of_a_flat_guess() {
    let parts = vec![box_part("block", 60.0, 60.0, 40.0)];
    let req = PresetRequest {
        archetype_override: Some(Archetype::FunctionalCase),
        ..Default::default()
    };
    let est = fallback_cost_estimate(&parts, &req);
    let rep = analyze_parts(
        &parts,
        req.material.process_class(),
        0.4,
        req.archetype_override,
    )
    .unwrap();
    let direct = preset(&req, &rep).cost_estimate.unwrap();
    assert_eq!(est.total_g, direct.total_g);
    assert_eq!(est.total_print_hours, direct.total_print_hours);
    assert!(est.warnings.iter().any(|w| w.contains("analysed")));
}

#[test]
fn fallback_handles_invalid_geometry_without_indexing_rejected_faces() {
    let mut part = box_part("part", 22., 20., 16.);
    part.mesh.t[0][0] = u32::MAX;
    let cost = fallback_cost_estimate(&[part], &PresetRequest::default());
    assert!(cost.total_print_hours.is_finite() && cost.total_g.is_finite());
}

#[test]
fn unanalysable_mesh_still_gets_a_bounded_estimate() {
    let empty = PartMesh {
        name: "empty".into(),
        mesh: Mesh {
            v: vec![],
            t: vec![],
        },
    };
    let est = fallback_cost_estimate(&[empty], &PresetRequest::default());
    assert!(est.total_g >= 0.5 && est.total_print_hours > 0.0);
    assert!(est
        .warnings
        .iter()
        .any(|w| w.contains("could not be analysed")));
}
