use super::*;
use invora_print_studio::{compute_cost_breakdown, CostSource, JointSite, LayerHeightChoice, PrintIntent, SupportModeOverride};

fn seam() -> CutSpecDto {
    serde_json::from_value(serde_json::json!({
        "id":1, "label":"Manual seam", "enabled":true, "origin":[0,0,0], "normal":[0,0,1],
        "joint":"keyed", "radial_clear":0.2, "axial_clear":0.25, "min_wall":1.6, "chamfer":0.6,
        "closed_contour":true, "stroke_kind":"seam",
        "stroke":[[-12,-12,2],[12,-12,-2],[12,12,2],[-12,12,-2]]
    }))
    .unwrap()
}

#[test]
fn seam_dto_carries_edited_knots_without_reclassifying_as_patch() {
    let mut edited = seam();
    edited.stroke.as_mut().unwrap()[0][2] = 3.5;
    edited.radial_clear = 0.3;
    let (surface, items) = cut_items(vec![edited]).unwrap();
    assert!(surface);
    let [MultiCutItem::Seam(cut)] = &items[..] else {
        panic!("must not flatten a seam")
    };
    assert_eq!(cut.points[0], Vec3::new(-12., -12., 3.5));
    assert_eq!(cut.spec.radial_clear, 0.3);
    assert_eq!(cut.spec.joint, JointKind::KeyedPeg);
    let dto = CutSpecDto::from(cut);
    assert_eq!(dto.stroke_kind.as_deref(), Some("seam"));
    assert_eq!(dto.stroke.unwrap()[0][2], 3.5);
    assert!(dto.closed_contour && !dto.allow_unjointed);
}

fn waist_pick() -> CutSpecDto {
    CutSpecDto {
        id: 6, label: "Waist".into(), origin: [140.,127.8,125.], radius_mm: Some(28.),
        joint: "square_auto".into(), stroke: None, stroke_kind: None, closed_contour: false,
        ..seam()
    }
}

#[test]
fn local_pick_with_seams_stays_a_jointed_plane_only() {
    let (surface, items) = cut_items(vec![seam(), waist_pick()]).unwrap();
    assert!(surface);
    assert!(matches!(&items[..], [MultiCutItem::Seam(_), MultiCutItem::Plane { spec, allow_unjointed: false }]
        if spec.id == 6 && spec.origin == Vec3::new(140.,127.8,125.) && spec.radius_mm == Some(28.)));
    for bad in [
        CutSpecDto { radius_mm: None, ..waist_pick() },
        CutSpecDto { radius_mm: Some(-1.), ..waist_pick() },
        CutSpecDto { radius_mm: Some(f32::INFINITY), ..waist_pick() },
        CutSpecDto { origin: [f32::NAN;3], ..waist_pick() },
        CutSpecDto { normal: [0.;3], ..waist_pick() },
        CutSpecDto { stroke_kind: Some("ring".into()), ..waist_pick() },
        CutSpecDto { stroke: seam().stroke, ..waist_pick() },
        CutSpecDto { allow_unjointed:true, ..waist_pick() },
        CutSpecDto { joint:"dovetail".into(), ..waist_pick() },
    ] { assert!(cut_items(vec![seam(),bad]).is_err()); }
    assert!(!cut_items(vec![waist_pick()]).unwrap().0);
}

#[test]
fn invalid_seams_and_mixed_modes_are_not_silently_downgraded() {
    let patch = CutSpecDto {
        stroke_kind: Some("patch".into()),
        ..seam()
    };
    let ring = CutSpecDto {
        stroke_kind: Some("ring".into()),
        closed_contour: false,
        ..seam()
    };
    assert!(cut_items(vec![seam(), patch.clone()]).is_err());
    for bad in [
        CutSpecDto {
            stroke: None,
            ..seam()
        },
        CutSpecDto {
            closed_contour: false,
            ..seam()
        },
        CutSpecDto {
            joint: "dovetail".into(),
            ..seam()
        },
        CutSpecDto {
            allow_unjointed: true,
            ..seam()
        },
        CutSpecDto {
            axial_clear: -0.5,
            ..seam()
        },
        CutSpecDto {
            normal: [0.; 3],
            ..seam()
        },
        CutSpecDto {
            stroke: Some(vec![[1.; 3]; 3]),
            ..seam()
        },
        CutSpecDto {
            stroke_kind: Some("unknown".into()),
            ..seam()
        },
    ] {
        assert!(cut_items(vec![bad]).is_err());
    }
    let (surface, items) = cut_items(vec![
        patch,
        ring,
        CutSpecDto {
            enabled: false,
            ..seam()
        },
    ])
    .unwrap();
    assert!(!surface);
    assert!(matches!(
        &items[..],
        [MultiCutItem::Contour(_), MultiCutItem::Plane { .. }]
    ));
}

fn cube() -> [PartMesh; 1] {
    let solid = Mesh {
        v: (0..8)
            .map(|i| Vec3::new((i & 1) as f32, ((i >> 1) & 1) as f32, (i >> 2) as f32) * 60.)
            .collect(),
        t: vec![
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
        ],
    };
    [PartMesh {
        name: "test".into(),
        mesh: solid,
    }]
}

#[test]
fn open_square_result_is_rejected_before_publication() {
    let mut open = cube();
    open[0].mesh.t.drain(2..4);
    let params = SplitParams {
        mode: SplitMode::ManualPlane { origin: Vec3::splat(30.), normal: Vec3::Z },
        joint: JointKind::SquarePegAuto, arrange_plate: false, ..Default::default()
    };
    assert!(split_parts(&open, &params).is_err());
    let plane = CutSpecDto {
        joint: "square_auto".into(), origin: [30.; 3], stroke_kind: None, stroke: None,
        closed_contour: false, allow_unjointed: true, ..seam()
    };
    let (_, items) = cut_items(vec![plane]).unwrap();
    assert!(split_multi_ex(&open, &items, false, BED).is_err());
    let mut bad = surface_result(1);
    bad.reports[0].joints[0].kind = JointKind::SquarePeg;
    bad.parts[1].part.mesh.t.pop();
    assert!(prepare_multi(bad, false, false, 7).is_err());
}

#[test]
fn square_plane_preview_preserves_fit_when_export_requests_smoothing() {
    for (mode, gap) in [("square_auto", 0.1425), ("square", 0.2)] {
        let plane = CutSpecDto {
            joint: mode.into(), origin: [30.; 3], stroke_kind: None, stroke: None,
            closed_contour: false, ..seam()
        };
        let (surface, items) = cut_items(vec![plane]).unwrap();
        let result = split_multi_ex(&cube(), &items, false, BED).unwrap();
        let (preview, output) = prepare_multi(result, surface, false, 12).unwrap();
        assert!(!surface && preview.all_watertight && output.joints.square);
        assert_eq!(preview.reports[0].joints.len(), 2);
        for j in &preview.reports[0].joints {
            assert_eq!(j.kind, mode);
            assert!((2. * j.radius_mm - 10.5).abs() < 0.001);
            assert!((j.clearance_per_side_mm.unwrap() - gap).abs() < 0.001);
        }
        assert!(matches!(output.export_parts(true), std::borrow::Cow::Borrowed(_)));
        assert!(output.plates.is_empty());
        let mut st = source_state();
        st.geometry.start_split(1, 12).unwrap();
        st.geometry.publish(1, 12, output).unwrap();
        let target = AnalysisTarget { result_id: 12, analysis_id: 1, plate_index: 0 };
        let output = st.geometry.begin_analysis(target).unwrap();
        let req = PresetRequest { intent: PrintIntent::Fast, ..Default::default() };
        let data = layout::analyze_plate(&output, &req, true, 0).unwrap();
        assert!(!data.smooth);
        let dto = finish_analysis(&mut st, target, &req, &PowerSettings::default(), data).unwrap();
        assert!(dto.bundle.effective.wall_loops >= 4, "Fast weakened a square peg root");
        let edit = PresetRequest { wall_loops_override: Some(2), ..req };
        assert_eq!(st.preset_for(&edit, Some(target)).unwrap().effective.wall_loops, 2);
    }
}

#[test]
fn smart_ring_returns_closed_surface_knots_and_never_silently_downgrades() {
    let body = cube();
    let stroke = [2., 14., 26., 38., 50., 58.].map(|x| Vec3::new(x, 0., 30.));
    for intent in ["complete", "auto"] {
        // No separate gestures reported: the whole draft is one stroke, as before.
        let dto = drawn_cut(&body, &stroke, &[-Vec3::Y; 6], Vec3::Y, None, intent, &[]).unwrap();
        assert_eq!(dto.joint, "square_auto");
        assert!(dto.closed_contour && dto.stroke_kind.as_deref() == Some("seam"));
        assert!(dto.stroke.as_ref().unwrap().iter().any(|p| p[1] > 30.));
        let (surface, cuts) = cut_items(vec![dto]).unwrap();
        let result = split_multi_ex(&body, &cuts, false, BED).unwrap();
        let (preview, output) = prepare_multi(result, surface, true, 2).unwrap();
        assert_eq!(
            (
                preview.part_count,
                preview.reports.len(),
                output.parts.len()
            ),
            (2, 1, 2)
        );
    }
    let legacy = drawn_cut(
        &body,
        &stroke,
        &[-Vec3::Y; 6],
        Vec3::Y,
        Some(false),
        "legacy",
        &[],
    )
    .unwrap();
    assert_eq!(legacy.joint, "square_auto");
    assert_eq!(legacy.stroke_kind.as_deref(), Some("ring"));
    let input = [PartMesh {
        name: "small".into(),
        mesh: tetra(0.),
    }];
    let line = vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z];
    let e = drawn_cut(&input, &line, &[], Vec3::Y, Some(false), "complete", &[]).unwrap_err();
    assert!(e.starts_with("seam::loop:"));
    assert!(drawn_cut(&input, &line, &[], Vec3::Y, Some(false), "exact", &[]).is_err());
    assert!(drawn_cut(&input, &line, &[], Vec3::Y, None, "bad", &[]).is_err());
}

// What the viewport sends: the flattened points plus every gesture on its own.
fn drawn(
    body: &[PartMesh],
    strokes: &[Vec<Vec3>],
    view: Vec3,
    intent: &str,
) -> Result<CutSpecDto, String> {
    let pts: Vec<_> = strokes.concat();
    drawn_cut(
        body,
        &pts,
        &vec![-Vec3::Y; pts.len()],
        view,
        None,
        intent,
        strokes,
    )
}

fn assert_splits_into_two(body: &[PartMesh], dto: CutSpecDto) {
    assert!(dto.closed_contour && dto.stroke_kind.as_deref() == Some("seam"));
    let (surface, cuts) = cut_items(vec![dto]).unwrap();
    let result = split_multi_ex(body, &cuts, false, BED).unwrap();
    let (preview, output) = prepare_multi(result, surface, true, 2).unwrap();
    assert_eq!(
        (
            preview.part_count,
            preview.reports.len(),
            output.parts.len()
        ),
        (2, 1, 2)
    );
}

#[test]
fn separate_strokes_align_into_one_seam_instead_of_being_bridged() {
    let body = cube();
    // Front stroke, then (after turning the model) a reversed back stroke, 40 mm of skin apart.
    let front: Vec<_> = [6., 14., 22., 30., 38., 46.]
        .map(|x| Vec3::new(x, 0., 30. + 0.3 * (x * 0.7).sin()))
        .to_vec();
    let back: Vec<_> = [46., 38., 30., 22., 14., 6.]
        .map(|x| Vec3::new(x, 60., 30.2 + 0.3 * (x * 0.9).cos()))
        .to_vec();
    // Read as one path these two strokes look like a closed contour. They are two gestures.
    for intent in ["complete", "auto"] {
        let dto = drawn(&body, &[front.clone(), back.clone()], Vec3::Y, intent).unwrap();
        let knots = dto.stroke.clone().unwrap();
        assert!(knots.iter().any(|p| p[1] < 1.) && knots.iter().any(|p| p[1] > 59.));
        assert!(knots.iter().all(|p| (p[2] - 30.).abs() < 1.));
        assert_splits_into_two(&body, dto);
    }
    // Auto also completes strokes that read as one open line on a single face.
    let left: Vec<_> = [4., 8., 12., 16., 20., 24.]
        .map(|x| Vec3::new(x, 0., 30.))
        .to_vec();
    let right: Vec<_> = [56., 52., 48., 44., 40., 36.]
        .map(|x| Vec3::new(x, 0., 30.))
        .to_vec();
    for intent in ["complete", "auto"] {
        let dto = drawn(&body, &[left.clone(), right.clone()], Vec3::Y, intent).unwrap();
        assert!(dto.stroke.as_ref().unwrap().iter().any(|p| p[1] > 59.));
        assert_splits_into_two(&body, dto);
    }
    // Two face-on strokes whose first and last points happen to sit < 15 mm apart
    // must still complete as a surface seam in `auto`, not a bridged legacy patch.
    let face_a = [6., 18., 30., 42.].map(|x| Vec3::new(x, 0., 29.6)).to_vec();
    let face_b = [44., 32., 20., 8.].map(|x| Vec3::new(x, 0., 30.4)).to_vec();
    let multi_face = drawn(&body, &[face_a, face_b], Vec3::Y, "auto").unwrap();
    assert_splits_into_two(&body, multi_face);
}

#[test]
fn two_tiny_specks_with_a_huge_gap_are_refused_not_bridged() {
    let body = cube();
    let speck = |x: f32| {
        (0..3)
            .map(|i| Vec3::new(x + i as f32, 0., 30.))
            .collect::<Vec<_>>()
    };
    for intent in ["complete", "auto"] {
        let e = drawn(&body, &[speck(4.), speck(54.)], Vec3::Y, intent).unwrap_err();
        assert!(e.starts_with("seam::loop:"), "{intent}: {e}");
    }
    // The same two places bridged into one stroke would have been drawn all along the face.
    let one: Vec<_> = speck(4.).into_iter().chain(speck(54.)).collect();
    assert!(drawn(&body, &[one], Vec3::Y, "complete").is_ok());
}

fn tetra(dx: f32) -> Mesh {
    Mesh {
        v: vec![
            Vec3::new(dx, 0., 0.),
            Vec3::new(dx + 1., 0., 0.),
            Vec3::new(dx, 1., 0.),
            Vec3::new(dx, 0., 1.),
        ],
        t: vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]],
    }
}

/// Torso plus `detached` parts, each paired with one reported joint.
fn surface_result(detached: usize) -> MultiSplitResult {
    let part = |name: String, dx| MultiSplitPart {
        part: PartMesh {
            name,
            mesh: tetra(dx),
        },
        explode_dir: Vec3::Z,
    };
    let mut parts = vec![part("torso".into(), 0.)];
    parts.extend((1..=detached).map(|i| part(format!("limb{i}"), 10. * i as f32)));
    let joint = JointSite {
        id: 0,
        center_3d: Vec3::ZERO,
        radius_mm: 4.,
        depth_mm: 6.,
        wall_mm: 2.,
        kind: JointKind::KeyedPeg,
    };
    let report = SplitReport {
        plane_origin: Vec3::ZERO,
        plane_normal: Vec3::Z,
        cap_area_mm2: 1.,
        joints: vec![joint],
        min_wall_ok: true,
        warnings: vec![],
        watertight_a: true,
        watertight_b: true,
        orig_volume_mm3: 1.,
        vol_a_mm3: 1.,
        vol_b_mm3: 1.,
        clearance_void_mm3: 0.,
        volume_error_pct: 0.,
        min_measured_wall_mm: 2.,
        cap_gap_mm: 0.,
        measured_radial_clear_mm: 0.2,
        measured_axial_clear_mm: 0.25,
        interlock_depth_mm: 6.,
    };
    MultiSplitResult {
        assembly_order: (1..=detached).rev().collect(),
        joint_pairs: (1..=detached)
            .map(|i| invora_print_studio::JointPair {
                socket_part: 0,
                peg_part: i,
            })
            .collect(),
        parts,
        reports: vec![report; detached],
        all_watertight: true,
        warnings: vec![],
    }
}

#[test]
fn unchanged_three_object_input_is_not_a_successful_split() {
    let mut unchanged = surface_result(2);
    unchanged.reports.clear();
    unchanged.joint_pairs.clear();
    unchanged.assembly_order.clear();
    unchanged.warnings.push("No room for a joint".into());
    let Err(error) = prepare_multi(unchanged, false, false, 77) else {
        panic!("unchanged input published")
    };
    assert!(error.contains("No room for a joint"), "{error}");
}

#[test]
fn complete_surface_result_is_published_with_its_id_order_and_source_frame() {
    let (dto, out) = prepare_multi(surface_result(2), true, false, 77).unwrap();
    assert_eq!((dto.result_id, dto.part_count), (77, 3));
    assert_eq!(dto.assembly_order, [2, 1]);
    assert!(out.surface && out.parts.len() == 3 && out.colors.is_none());
    assert_eq!(dto.preview_parts[1].bbox_min[0], 10.);
    assert!(dto.reports.iter().all(|r| r.joints.len() == 1));
}

#[test]
fn socket_can_move_to_a_child_and_peg_can_remain_on_root() {
    let mut result = surface_result(2);
    result.joint_pairs[0].socket_part = 2;
    result.joint_pairs[1].socket_part = 2;
    result.joint_pairs[1].peg_part = 0;
    let (dto, out) = prepare_multi(result, true, false, 77).unwrap();
    assert_eq!(dto.reports[0].socket_part, Some(2));
    assert_eq!(dto.reports[1].peg_part, Some(0));
    assert_eq!(dto.reports[1].socket_part, Some(2));
    assert_eq!(out.joints.count, 2);
    assert_eq!(out.joints.wall, Some(2.));
    assert_eq!(out.joints.engagement, Some(6.));
    assert_eq!(out.joints.diameter, Some(8.));
}

#[test]
fn unverified_surface_results_are_never_offered_for_export() {
    let bad: [fn(&mut MultiSplitResult); 12] = [
        |r| r.joint_pairs.clear(),
        |r| r.joint_pairs[0].socket_part = 3,
        |r| r.joint_pairs[0].socket_part = 1,
        |r| r.joint_pairs[0].peg_part = 2,
        |r| r.joint_pairs[1].socket_part = 1,
        |r| r.assembly_order.clear(),
        |r| r.assembly_order = vec![1, 1],
        |r| r.assembly_order = vec![0, 1],
        |r| r.assembly_order = vec![1, 2, 3],
        |r| r.reports[0].joints.clear(),
        |r| r.reports[1].min_wall_ok = false,
        |r| r.all_watertight = false,
    ];
    for (i, break_it) in bad.into_iter().enumerate() {
        let mut r = surface_result(2);
        break_it(&mut r);
        assert!(
            prepare_multi(r, true, false, 5).is_err(),
            "case {i} was accepted"
        );
    }
    let mut missing_report = surface_result(2);
    missing_report.reports.pop();
    assert!(prepare_multi(missing_report, true, false, 5).is_err());
    // Legacy plane/patch results carry no insertion order and keep their old contract.
    let mut legacy = surface_result(2);
    legacy.assembly_order.clear();
    legacy.joint_pairs.clear();
    let (_, out) = prepare_multi(legacy, false, false, 6).unwrap();
    assert!(!out.surface);
}

#[test]
fn export_must_not_overwrite_the_original_file() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    assert!(check_destination(Some(&src), &src).is_err());
    assert!(check_destination(Some(&src), &src.with_extension("3mf")).is_ok());
}

#[test]
#[ignore = "Set INVORA_VEGETA_3MF and INVORA_BRIDGE_OUT to a model and a scratch directory"]
fn surface_desktop_roundtrip() {
    desktop_roundtrip(false);
}

#[test]
#[ignore = "Set INVORA_VEGETA_3MF and INVORA_BRIDGE_OUT"]
fn picked_waist_and_neck_desktop_roundtrip() {
    desktop_roundtrip(true);
}

fn desktop_roundtrip(picked_waist: bool) {
    let input = PathBuf::from(std::env::var_os("INVORA_VEGETA_3MF").unwrap());
    let mut dir = PathBuf::from(std::env::var_os("INVORA_BRIDGE_OUT").unwrap());
    if picked_waist {
        dir.push("waist-pick");
        std::fs::create_dir_all(&dir).unwrap();
    }
    let model = load_colored_parts(&input).unwrap();
    let source: Vec<_> = model.parts.into_iter().map(|p| p.part).collect();
    let cuts = suggest_surface_seams(&source)
        .iter()
        .map(CutSpecDto::from)
        .collect::<Vec<_>>();
    assert!(cuts.iter().all(|c| c.joint == "square_auto"));
    assert_eq!(cuts.len(), 5);
    let mut cuts = cuts;
    if picked_waist {
        cuts.retain(|c| matches!(c.label.as_str(), "Neck" | "Right shoulder" | "Left shoulder"));
        cuts.push(waist_pick());
    }
    let count_expected = if picked_waist { 5 } else { 6 };
    let cuts = serde_json::from_slice(&serde_json::to_vec(&cuts).unwrap()).unwrap();
    let (surface, items) = cut_items(cuts).unwrap();
    let result = split_multi_ex(&source, &items, false, BED).unwrap();
    for r in &result.reports {
        let j = &r.joints[0];
        assert_eq!(j.kind, JointKind::SquarePegAuto);
        assert!((r.measured_radial_clear_mm - (0.09 + 0.01 * j.radius_mm).clamp(0.12, 0.15)).abs() < 0.001);
        assert!((r.measured_axial_clear_mm - 0.25).abs() < 0.001);
    }
    let original = result
        .parts
        .iter()
        .map(|p| (p.part.name.as_str(), &p.part.mesh))
        .collect::<Vec<_>>();
    write_3mf(&dir.join("unarranged.3mf"), &original).unwrap();
    let (preview, export) = prepare_multi(result, surface, true, 42).unwrap();
    assert!(export.surface && preview.all_watertight);
    assert_eq!(preview.part_count, count_expected);
    assert_eq!(preview.reports.len(), count_expected - 1);
    assert_eq!(preview.assembly_order.len(), count_expected - 1);
    let head = preview.preview_parts.iter().find(|p| p.name == "Head").unwrap();
    let pose = preview.plates.iter().flat_map(|p| &p.placements).find(|p| p.part_index == head.part_index).unwrap();
    assert!((glam::Quat::from_array(pose.quat) * Vec3::Z).z > 0.86, "head not upright: {:?}",pose);
    assert_eq!(pose.reason, "neck");
    assert!(pose.caution);
    for (idx, p) in preview.preview_parts.iter().enumerate() {
        assert_eq!(p.positions.len(), p.triangle_count * 9);
        assert_eq!(p.part_index, idx);
    }
    assert!(preview.preview_parts[1].bbox_max[2] > 245.0);
    assert!(preview.reports.iter().all(|r| r.joints.len() == 1));
    let path = dir.join("arranged.3mf");
    let parts = export.export_parts(true);
    assert!(matches!(parts, std::borrow::Cow::Borrowed(_)));
    let paths = plates::save(&export, Some(&input), &path, 0, false, true, &[]).unwrap();
    assert_eq!(paths.len(), preview.plates.len());
    let req = PresetRequest::default();
    let mut st = AppState {
        current_file: Some(input.clone()),
        analysis: Some(analyze_3mf(&input, req.material.process_class(), 0.4, None).unwrap()),
        parts: source,
        ..Default::default()
    };
    st.geometry.start_load(1).unwrap();
    st.geometry.finish_load(1).unwrap();
    st.geometry.start_split(1, 42).unwrap();
    st.geometry.publish(1, 42, export).unwrap();
    let mut count = 0;
    let mut names = std::collections::HashSet::new();
    for (index, path) in paths.iter().enumerate() {
        let target = AnalysisTarget { result_id: 42, analysis_id: index as u64 + 1, plate_index: index };
        let output = st.geometry.begin_analysis(target).unwrap();
        let data = layout::analyze_plate(&output, &req, true, index).unwrap();
        let plate = finish_analysis(&mut st, target, &req, &PowerSettings::default(), data).unwrap();
        assert!(plate.arranged && !plate.smooth && plate.min_wall_mm.unwrap() >= 1.6);
        let checked = st.checked_preset(&req, Some(target)).unwrap();
        assert_eq!(checked.preset, plate.bundle.preset);
        assert_eq!(checked.effective.layer_height_mm, "0.08");
        assert!(names.insert(checked.effective.preset_name.clone()));
        if preview.plates[index].placements.iter().any(|p| p.reason == "neck") {
            assert_eq!(checked.preset["enable_support"], "1");
            assert!(checked.notices.iter().any(|n| n.code == "neck_support"));
        }
        export_preset_json(&checked.preset, &path.with_extension("json"), false).unwrap();
        let restored = invora_print_studio::load_parts(path).unwrap();
        assert_eq!(restored.len(), preview.plates[index].placements.len());
        count += restored.len();
        for p in restored {
            let (lo, hi) = p.mesh.bbox().unwrap();
            assert!(p.mesh.is_watertight());
            assert!(
                lo.min_element() >= -1e-4 && lo.z.abs() < 1e-4 && hi.cmple(Vec3::from(BED)).all()
            );
        }
    }
    assert_eq!(count, count_expected);
    let packet = preview_packet(preview, |r| &mut r.preview_parts).unwrap();
    std::fs::write(dir.join("packet.bin"), packet).unwrap();
}

#[test]
fn stale_reanalysis_never_uses_source_metrics_or_overwrites_a_newer_layout() {
    let mut st = AppState::default();
    let (_, out) = prepare_multi(surface_result(2), true, false, 77).unwrap();
    st.geometry.start_load(1).unwrap();
    st.geometry.finish_load(1).unwrap();
    st.geometry.start_split(1, 77).unwrap();
    st.geometry.publish(1, 77, out).unwrap();
    let req = PresetRequest::default();
    let power = PowerSettings::default();
    let old = AnalysisTarget {
        result_id: 77,
        analysis_id: 1,
        plate_index: 0,
    };
    let now = AnalysisTarget {
        result_id: 77,
        analysis_id: 2,
        plate_index: 0,
    };
    let output = st.geometry.begin_analysis(old).unwrap();
    let data = layout::analyze_plate(&output, &req, true, 0).unwrap();
    assert!(!data.smooth, "must use exactly the export policy for seams");
    st.geometry.begin_analysis(now).unwrap();
    assert!(st
        .geometry
        .finish_analysis(old, &req, &data.analysis)
        .is_err());
    assert!(st.preset_for(&req, Some(now)).is_err());
    st.slicer_metrics = Some(SlicerMetrics {
        filament_g: 99999.,
        filament_mm: None,
        print_hours: 8888.,
        source_label: "original".into(),
    });
    let dto = finish_analysis(&mut st, now, &req, &power, data).unwrap();
    assert_eq!(dto.joint_count, 2);
    assert_eq!(dto.mesh_summary.part_count, 3);
    assert!(dto.cost.filament_g < 99999.0 && dto.cost.print_hours < 8888.0);
    assert!(dto
        .bundle
        .notices
        .iter()
        .any(|n| n.code == "joint_strength" && n.kind == "action"));
    assert!(st.preset_for(&req, Some(old)).is_err());
    assert!(st.preset_for(&req, Some(now)).is_ok());
    let other = PresetRequest {
        nozzle: "0.6".to_owned(),
        ..req.clone()
    };
    assert!(st.preset_for(&other, Some(now)).is_err());
    let doubled = PresetRequest {
        batch_qty: 2,
        ..req.clone()
    };
    assert!(st.preset_for(&doubled, Some(now)).is_ok());
    st.geometry.invalidate(78).unwrap();
    assert!(st.preset_for(&req, Some(now)).is_err());
    assert_eq!(st.slicer_metrics.unwrap().filament_g, 99999.);
}

#[test]
#[ignore = "Set INVORA_VEGETA_3MF and INVORA_BRIDGE_OUT to a model and scratch directory"]
fn waist_preset_matches_reopened_plate_and_uses_no_source_slicer_data() {
    let input = PathBuf::from(std::env::var_os("INVORA_VEGETA_3MF").unwrap());
    let dir = PathBuf::from(std::env::var_os("INVORA_BRIDGE_OUT").unwrap());
    let mut st = AppState {
        current_file: Some(input.clone()),
        prices: PriceStore::default(),
        calibration: CalibrationStore::default(),
        business: invora_print_studio::BusinessSettings::zero(),
        ..Default::default()
    };
    st.parts = load_colored_parts(&input)
        .unwrap()
        .parts
        .into_iter()
        .map(|p| p.part)
        .collect();
    let req = PresetRequest::default();
    let power = PowerSettings::default();
    st.analysis = Some(analyze_3mf(&input, req.material.process_class(), 0.4, None).unwrap());
    st.slicer_metrics = parse_3mf_slicer_metadata(&input);
    let original = st.preset_for(&req, None).unwrap();
    assert_eq!(original.effective.layer_height_mm, "0.08");
    let old_cost = st.preset_cost(&req, &power, None, &original, None).unwrap();
    // Ordered CAD knots from the real belt test in tests/surface_seams.rs.
    let belt = [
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
    .map(|[x, y]| Vec3::new(x, y, 133.5));
    let mut cuts = suggest_surface_seams(&st.parts)
        .iter()
        .map(CutSpecDto::from)
        .collect::<Vec<_>>();
    let mut waist = CutSpecDto::from(&surface_seam_from_points(&st.parts, &belt).unwrap());
    waist.id = 55;
    cuts.push(waist);
    let (surface, items) =
        cut_items(serde_json::from_slice(&serde_json::to_vec(&cuts).unwrap()).unwrap()).unwrap();
    let result = split_multi_ex(&st.parts, &items, false, BED).unwrap();
    let (preview, export) = prepare_multi(result, surface, true, 42).unwrap();
    let pairs = preview
        .reports
        .iter()
        .map(|r| (r.socket_part.unwrap(), r.peg_part.unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(pairs, [(6, 1), (6, 2), (6, 3), (0, 4), (0, 5), (0, 6)]);
    st.geometry.start_load(1).unwrap();
    st.geometry.finish_load(1).unwrap();
    st.geometry.start_split(1, 42).unwrap();
    st.geometry.publish(1, 42, export).unwrap();
    let output = st.geometry.for_export(42).unwrap();
    let path = dir.join("waist-bridge.3mf");
    let paths = plates::save(output, Some(&input), &path, 0, false, true, &[]).unwrap();
    assert_eq!(paths.len(), preview.plates.len());
    assert_eq!(output.joints.count, 6);
    let mut seen = vec![];
    let mut profile_names = std::collections::HashSet::new();
    for (index, path) in paths.iter().enumerate() {
        let target = AnalysisTarget {
            result_id: 42,
            analysis_id: index as u64 + 1,
            plate_index: index,
        };
        let output = st.geometry.begin_analysis(target).unwrap();
        let data = layout::analyze_plate(&output, &req, true, index).unwrap();
        let direct = finish_analysis(&mut st, target, &req, &power, data).unwrap();
        let poses = &preview.plates[index].placements;
        assert!(direct.arranged && !direct.smooth);
        assert_eq!(direct.mesh_summary.part_count, poses.len());
        assert!(direct.min_wall_mm.unwrap() >= 1.6);
        assert!(profile_names.insert(direct.bundle.effective.preset_name.clone()));
        let restored = invora_print_studio::load_parts(path).unwrap();
        assert_eq!(restored.len(), poses.len());
        for (p, pose) in restored.iter().zip(poses) {
            seen.push(pose.part_index);
            let src = &preview.preview_parts[pose.part_index];
            assert_eq!(p.mesh.t.len(), src.triangle_count);
            assert!(p.mesh.is_watertight());
            let q = glam::Quat::from_array(pose.quat);
            let shift = Vec3::from(pose.translation);
            for (v, k) in src
                .positions
                .as_chunks::<3>()
                .0
                .iter()
                .zip(p.mesh.t.iter().flatten())
            {
                assert!((q * Vec3::from_slice(v) + shift).distance(p.mesh.v[*k as usize]) < 0.001);
            }
        }
        let mut loaded = analyze_3mf(path, req.material.process_class(), 0.4, None).unwrap();
        // Re-apply plate-only recommendations using only the reopened geometry.
        layout::quality_recommendations(&mut loaded, &restored, 0.4, poses.iter().any(|p| p.reason == "neck"));
        loaded.file.clone_from(&direct.analysis.file);
        // Reopening the bare 3MF loses the source model's figure classification.
        let reopened_req = PresetRequest {
            source_is_figure: Some(true),
            ..req.clone()
        };
        assert_eq!(direct.bundle.effective.layer_height_mm, "0.08");
        let bundle = generate_process_preset(&reopened_req, Some(&loaded), &st.env).unwrap();
        let cost = compute_cost_breakdown(
            bundle.cost_estimate.as_ref().unwrap(),
            req.material,
            None,
            &st.prices,
            &st.calibration,
            None,
            &power,
        );
        let json = serde_json::json!({"request":req,"power":power,"pairs":pairs,"assembly_order":preview.assembly_order,
            "original":{"analysis":st.analysis,"bundle":original,"cost":old_cost},"direct":direct,
            "reloaded":{"analysis":loaded,"bundle":bundle,"cost":cost},"poses":poses});
        std::fs::write(
            path.with_extension("analysis.json"),
            serde_json::to_vec_pretty(&json).unwrap(),
        )
        .unwrap();
        assert_eq!(direct.analysis.triangle_count, loaded.triangle_count);
        assert_eq!(direct.analysis.bed_contact_by_body_mm2.len(), poses.len());
        assert!(direct.bundle.effective.wall_loops >= 4);
        assert_eq!(
            direct.analysis.bed_contact_by_body_mm2,
            loaded.bed_contact_by_body_mm2
        );
        assert_eq!(direct.bundle.preset, bundle.preset);
        assert_eq!(direct.cost.total_vnd, cost.total_vnd);
        assert_ne!(
            original.effective.part_height_mm,
            direct.bundle.effective.part_height_mm
        );
        let checked = st.checked_preset(&req, Some(target)).unwrap();
        export_preset_json(&checked.preset, &path.with_extension("json"), false).unwrap();
        eprintln!(
            "plate {}: {} closed parts, {} triangles, preset {}, {:.1} g, {:.2} h",
            index + 1,
            poses.len(),
            direct.analysis.triangle_count,
            direct.bundle.effective.preset_name,
            direct.cost.filament_g,
            direct.cost.print_hours
        );
    }
    seen.sort_unstable();
    assert_eq!(seen, (0..7).collect::<Vec<_>>());
    let target = AnalysisTarget {
        result_id: 42,
        analysis_id: paths.len() as u64,
        plate_index: paths.len() - 1,
    };
    assert_eq!(st.preset_for(&req, None).unwrap().preset, original.preset);
    st.geometry.invalidate(43).unwrap();
    assert!(st.preset_for(&req, Some(target)).is_err());
    assert!(st.geometry.for_export(42).is_err());
}

fn split_cube_plates() -> (MultiSplitResponseDto, SplitOutput) {
    let body = cube();
    let stroke = [2., 14., 26., 38., 50., 58.].map(|x| Vec3::new(x, 0., 30.));
    let cut = drawn(&body, &[stroke.to_vec()], Vec3::Y, "complete").unwrap();
    let (_, items) = cut_items(vec![cut]).unwrap();
    let result = split_multi_ex(&body, &items, false, BED).unwrap();
    let options = plates::PlateOptions {
        margins: vec![10., 14.],
        groups: vec![0, 1],
    };
    geometry::prepare_with_options(result, true, true, 42, Some(options)).unwrap()
}

#[test]
fn plate_files_match_preview_and_never_clobber_source_or_siblings() {
    let (preview, output) = split_cube_plates();
    assert_eq!(preview.plates.len(), 2);
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("demo.3mf");
    let a = dir.path().join("demo_ban-01.3mf");
    let b = dir.path().join("demo_ban-02.3mf");
    let files = plates::destinations(&output, None, &dest, 1, false).unwrap();
    assert_eq!(files.paths, [a.clone(), b.clone()]);
    std::fs::write(&b, b"original").unwrap();
    assert!(plates::destinations(&output, Some(&b), &dest, 0, false).is_err());
    assert!(plates::save(&output, None, &dest, 0, false, false, &[]).is_err());
    assert!(!a.exists());
    let alias = dir.path().join("source.3mf");
    std::fs::hard_link(&b, &alias).unwrap();
    assert!(plates::destinations(&output, Some(&alias), &dest, 0, false).is_err());
    let no_directory = dir.path().join("missing").join("failed.3mf");
    assert!(plates::save(&output, None, &no_directory, 0, false, false, &[]).is_err());
    assert!(!no_directory.exists());
    assert_eq!(std::fs::read(&b).unwrap(), b"original");
    let paths = plates::save(
        &output,
        None,
        &dest,
        0,
        false,
        true,
        std::slice::from_ref(&b),
    )
    .unwrap();
    assert_eq!(paths, files.paths);
    assert!(!dest.exists());
    for (i, path) in paths.iter().enumerate() {
        let restored = invora_print_studio::load_parts(path).unwrap();
        assert_eq!(restored.len(), 1);
        let mesh = &restored[0].mesh;
        assert!(mesh.is_watertight());
        let pose = &preview.plates[i].placements[0];
        let verts = &preview.preview_parts[pose.part_index].positions;
        let rot = glam::Quat::from_array(pose.quat);
        let offset = Vec3::from(pose.translation);
        for (p, k) in verts.as_chunks::<3>().0.iter().zip(mesh.t.iter().flatten()) {
            assert!((rot * Vec3::from_slice(p) + offset).distance(mesh.v[*k as usize]) < 0.001);
        }
        assert!(mesh.bbox().unwrap().0.z.abs() < 0.001);
    }
    let stl = dir.path().join("one.stl");
    assert_eq!(
        plates::save(&output, None, &stl, 1, false, false, &[]).unwrap(),
        [stl]
    );
    assert_eq!(
        plates::destinations(&output, None, &dest, 1, true)
            .unwrap()
            .paths,
        [b]
    );
    assert!(plates::destinations(&output, None, &dest, 2, false).is_err());
}

#[test]
fn plate_analysis_and_install_reject_stale_wrong_and_oversize_profiles() {
    let (_, out) = split_cube_plates();
    let dir = tempfile::tempdir().unwrap();
    let mut st = AppState {
        current_file: Some(dir.path().join("demo.3mf")),
        env: CrealityEnv {
            installed: true,
            user_dirs: vec![dir.path().to_owned()],
            ..Default::default()
        },
        ..Default::default()
    };
    st.geometry.start_load(1).unwrap();
    st.geometry.finish_load(1).unwrap();
    st.geometry.start_split(1, 42).unwrap();
    st.geometry.publish(1, 42, out).unwrap();
    let req = PresetRequest {
        preset_name: Some("My model".into()),
        ..Default::default()
    };
    let power = PowerSettings::default();
    let mut names = Vec::new();
    for i in 0..2 {
        let target = AnalysisTarget {
            result_id: 42,
            analysis_id: i as u64 + 1,
            plate_index: i,
        };
        let output = st.geometry.begin_analysis(target).unwrap();
        let data = layout::analyze_plate(&output, &req, false, i).unwrap();
        let dto = finish_analysis(&mut st, target, &req, &power, data).unwrap();
        assert_eq!(
            (
                dto.plate_index,
                dto.mesh_summary.part_count,
                dto.joint_count
            ),
            (i, 1, 1)
        );
        assert!(dto
            .bundle
            .effective
            .preset_name
            .contains(&format!("Ban {:02}", i + 1)));
        assert!(st
            .preset_for(
                &req,
                Some(AnalysisTarget {
                    plate_index: 1 - i,
                    ..target
                })
            )
            .is_err());
        assert!(
            st.preset_for(
                &req,
                Some(AnalysisTarget {
                    analysis_id: 1,
                    plate_index: 0,
                    ..target
                })
            )
            .is_err()
                || i == 0
        );
        let bundle = st.checked_preset(&req, Some(target)).unwrap();
        assert!(
            bundle.effective.wall_loops >= 4,
            "default 0.4mm nozzle should reinforce a 1.6mm joint"
        );
        let custom = PresetRequest {
            wall_loops_override: Some(3),
            ..req.clone()
        };
        assert_eq!(
            st.checked_preset(&custom, Some(target))
                .unwrap()
                .effective
                .wall_loops,
            3
        );
        let installed = install_confirmed(&bundle.preset, None, &st.env, &[]).unwrap();
        assert!(installed.written_json_paths[0].is_file());
        names.push(installed.written_json_paths[0].clone());
        assert!(install_confirmed(&bundle.preset, None, &st.env, &[])
            .unwrap_err()
            .starts_with("PRESET_EXISTS:"));
        std::fs::remove_file(&installed.written_json_paths[0]).unwrap();
        assert!(
            install_confirmed(&bundle.preset, None, &st.env, &[])
                .unwrap_err()
                .starts_with("PRESET_EXISTS:"),
            "orphan sidecar cannot be overwritten"
        );
        let wide = PresetRequest {
            brim_override: invora_print_studio::preset::BrimOverride::OuterOnly,
            brim_width_mm: Some(24.),
            ..req.clone()
        };
        assert!(st
            .checked_preset(&wide, Some(target))
            .unwrap_err()
            .starts_with("PLATE_FIT:"));
    }
    assert_ne!(names[0], names[1]);
    assert!(st
        .geometry
        .begin_analysis(AnalysisTarget {
            result_id: 42,
            analysis_id: 3,
            plate_index: 2
        })
        .is_err());
}

#[test]
fn plate_adhesion_is_not_masked_by_a_large_neighbor() {
    let mut body = cube()[0].clone();
    let mut post = body.clone();
    for v in &mut post.mesh.v {
        v.x = 100. + v.x / 12.;
        v.y /= 12.;
    }
    let mut out = split_cube_plates().1;
    out.plates.truncate(1);
    out.plates[0].range = 0..2;
    body.name = "base".into();
    post.name = "post".into();
    out.parts = vec![body, post];
    let req = PresetRequest::default();
    let data = layout::analyze_plate(&out, &req, false, 0).unwrap();
    assert_eq!(data.analysis.recommendations.brim_mode, "strong");
    let mut custom = req.clone();
    custom.brim_override = invora_print_studio::preset::BrimOverride::NoBrim;
    let bundle =
        generate_process_preset(&custom, Some(&data.analysis), &CrealityEnv::default()).unwrap();
    assert_eq!(bundle.effective.brim_type, "no_brim");
}

#[test]
fn installation_confirms_the_exact_companion_and_process_paths_before_writing() {
    use invora_print_studio::installer::install_confirmed;
    let dir = tempfile::tempdir().unwrap();
    let env = CrealityEnv {
        installed: true,
        user_dirs: vec![dir.path().to_owned()],
        ..Default::default()
    };
    let process = serde_json::json!({"name":"B"});
    let companion = serde_json::json!({"name":"PLA"});
    let a = process.as_object().unwrap();
    let b = companion.as_object().unwrap();
    std::fs::create_dir(dir.path().join("filament")).unwrap();
    let existing = dir.path().join("filament/PLA.json");
    let late = existing.with_extension("info");
    std::fs::write(&existing, b"custom").unwrap();
    let err = install_confirmed(a, Some(b), &env, &[]).unwrap_err();
    let approved: Vec<PathBuf> =
        serde_json::from_str(err.strip_prefix("PRESET_EXISTS:").unwrap()).unwrap();
    assert_eq!(approved.as_slice(), std::slice::from_ref(&existing));
    assert!(!dir.path().join("process/B.json").exists());
    std::fs::write(&late, b"other").unwrap();
    assert!(install_confirmed(a, Some(b), &env, &approved).is_err());
    assert!(!dir.path().join("process/B.json").exists());
    assert_eq!(std::fs::read(&existing).unwrap(), b"custom");
    assert_eq!(std::fs::read(&late).unwrap(), b"other");
    assert_eq!(
        install_confirmed(a, Some(b), &env, &[existing, late])
            .unwrap()
            .written_json_paths
            .len(),
        2
    );
}

#[test]
fn split_comb_source_does_not_disable_support_on_a_figure_shaped_plate() {
    use invora_print_studio::Archetype;
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
    let source = analyze_3mf(&dir.join("comb_thin.3mf"), "PLA", 0.4, None).unwrap();
    let plate = analyze_3mf(&dir.join("figurine_hair.3mf"), "PLA", 0.4, None).unwrap();
    assert_eq!(source.classification.archetype, Archetype::CombThinTeeth);
    assert_eq!(plate.classification.archetype, Archetype::FigurineTrophy);
    assert!(plate.overhangs.needs_support);
    let mut st = AppState {
        analysis: Some(source),
        env: CrealityEnv::default(),
        ..Default::default()
    };
    st.geometry.start_load(1).unwrap();
    st.geometry.finish_load(1).unwrap();
    st.geometry.start_split(1, 42).unwrap();
    st.geometry.publish(1, 42, split_cube_plates().1).unwrap();
    let req = PresetRequest::default();
    let target = AnalysisTarget { result_id: 42, analysis_id: 1, plate_index: 0 };
    st.geometry.begin_analysis(target).unwrap();
    st.geometry.finish_analysis(target, &req, &plate).unwrap();
    let b = st.preset_for(&req, Some(target)).unwrap();
    assert_eq!(b.preset["enable_support"], "1");
    assert_eq!(b.effective.archetype, Archetype::FigurineTrophy);
    assert_eq!(b.effective.layer_height_mm, "0.12");
    assert_eq!(b.preset["support_interface_top_layers"], "3");
}

#[test]
fn neck_down_needs_support_only_on_the_plate_holding_the_head() {
    use invora_print_studio::SupportModeOverride;
    let (_, mut out) = split_cube_plates();
    out.plates[0].neck_support = true;
    let mut st = AppState::default();
    st.geometry.start_load(1).unwrap();
    st.geometry.finish_load(1).unwrap();
    st.geometry.start_split(1, 42).unwrap();
    st.geometry.publish(1, 42, out).unwrap();
    for plate_index in 0..2 {
        let req = PresetRequest::default();
        let target = AnalysisTarget { result_id: 42, analysis_id: plate_index as u64 + 1, plate_index };
        let output = st.geometry.begin_analysis(target).unwrap();
        let data = layout::analyze_plate(&output, &req, false, plate_index).unwrap();
        st.geometry.finish_analysis(target, &req, &data.analysis).unwrap();
        let profile = st.checked_preset(&req, Some(target)).unwrap();
        assert_eq!(profile.notices.iter().any(|n| n.code == "neck_support"), plate_index == 0);
        if plate_index == 0 {
            assert_eq!(profile.preset["enable_support"], "1");
            assert_eq!(profile.preset["support_critical_regions_only"], "0");
        }
        let off = PresetRequest { support_mode: SupportModeOverride::Off, ..req };
        assert_eq!(st.checked_preset(&off, Some(target)).is_err(), plate_index == 0);
    }
}

#[test]
fn split_figure_keeps_its_finish_and_uses_actual_plate_metrics() {
    use invora_print_studio::{Archetype, LayerHeightChoice, SupportModeOverride};
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/figurine_hair.3mf");
    let source = analyze_3mf(&path, "PLA", 0.4, None).unwrap();
    assert_eq!(source.classification.archetype, Archetype::FigurineTrophy);
    let mut st = AppState {
        analysis: Some(source),
        env: CrealityEnv::default(),
        ..Default::default()
    };
    st.geometry.start_load(1).unwrap();
    st.geometry.finish_load(1).unwrap();
    st.geometry.start_split(1, 42).unwrap();
    st.geometry.publish(1, 42, split_cube_plates().1).unwrap();
    let mut req = PresetRequest {
        support_mode: SupportModeOverride::TreeOrganic,
        ..Default::default()
    };
    let target = AnalysisTarget { result_id: 42, analysis_id: 1, plate_index: 0 };
    let out = st.geometry.begin_analysis(target).unwrap();
    let data = layout::analyze_plate(&out, &req, false, 0).unwrap();
    assert_ne!(data.analysis.classification.archetype, Archetype::FigurineTrophy);
    let height = data.analysis.bbox_mm.z;
    assert_ne!(height, st.analysis.as_ref().unwrap().bbox_mm.z);
    let dto = finish_analysis(&mut st, target, &req, &PowerSettings::default(), data).unwrap();
    let b = dto.bundle;
    assert_eq!(b.effective.archetype, dto.analysis.classification.archetype);
    assert_eq!(b.effective.layer_height_mm, "0.08");
    assert_eq!(b.effective.part_height_mm, height);
    assert_eq!(b.effective.infill_pattern, "gyroid");
    assert_eq!(b.effective.infill_density_pct, 15);
    assert_eq!(b.preset["top_shell_layers"], "12");
    assert_eq!(b.preset["support_interface_top_layers"], "4");
    assert_eq!(b.preset["support_interface_spacing"], "0.20");
    assert!(b.validation.valid);
    req.layer_height = LayerHeightChoice::Lh016;
    req.support_mode = SupportModeOverride::Off;
    let manual = st.preset_for(&req, Some(target)).unwrap();
    assert_eq!(manual.effective.layer_height_mm, "0.16");
    assert_eq!(manual.preset["enable_support"], "0");
}

#[test]
fn plate_preset_uses_compatible_stock_layers_and_rejects_unreserved_towers() {
    use invora_print_studio::LayerHeightChoice;
    let mut st = AppState {
        env: CrealityEnv::default(),
        ..Default::default()
    };
    st.geometry.start_load(1).unwrap();
    st.geometry.finish_load(1).unwrap();
    st.geometry.start_split(1, 42).unwrap();
    st.geometry.publish(1, 42, split_cube_plates().1).unwrap();
    for (i, (nozzle, layer)) in [("0.2", "0.10"), ("0.6", "0.30"), ("0.8", "0.40")]
        .into_iter()
        .enumerate()
    {
        let target = AnalysisTarget {
            result_id: 42,
            analysis_id: i as u64 + 1,
            plate_index: 0,
        };
        let out = st.geometry.begin_analysis(target).unwrap();
        let mut req = PresetRequest {
            nozzle: nozzle.into(),
            ..Default::default()
        };
        let data = layout::analyze_plate(&out, &req, false, 0).unwrap();
        let dto = finish_analysis(&mut st, target, &req, &PowerSettings::default(), data).unwrap();
        assert_eq!(dto.bundle.effective.layer_height_mm, layer);
        assert!(dto.bundle.validation.valid);
        assert!(plates::check_parent(&dto.bundle, &st.env).is_err());
        let dir = tempfile::tempdir().unwrap();
        let path = dir
            .path()
            .join(format!("{}.json", dto.bundle.effective.inherits));
        let env = CrealityEnv {
            system_process_dir: Some(dir.path().to_owned()),
            ..Default::default()
        };
        std::fs::write(
            &path,
            serde_json::json!({"name":dto.bundle.effective.inherits,"layer_height":layer})
                .to_string(),
        )
        .unwrap();
        plates::check_parent(&dto.bundle, &env).unwrap();
        req.custom_overrides
            .insert("enable_prime_tower".into(), "1".into());
        assert!(st
            .preset_for(&req, Some(target))
            .unwrap_err()
            .contains("Purge tower"));
        if nozzle == "0.2" {
            req.custom_overrides.clear();
            req.layer_height = LayerHeightChoice::Lh024;
            assert!(st
                .preset_for(&req, Some(target))
                .unwrap_err()
                .contains("Invalid layer"));
        }
    }
}

fn priced_state() -> AppState {
    AppState {
        prices: PriceStore::default(),
        calibration: CalibrationStore::default(),
        business: BusinessSettings::zero(),
        env: CrealityEnv::default(),
        ..Default::default()
    }
}

fn embedded_metrics() -> SlicerMetrics {
    SlicerMetrics { filament_g: 10.0, filament_mm: None, print_hours: 1.0, source_label: "slice_info.config".into() }
}

fn source_state() -> AppState {
    let mut st = priced_state();
    st.geometry.start_load(1).unwrap();
    st.geometry.finish_load(1).unwrap();
    st.parts = cube().to_vec();
    st.analysis = Some(analyze_parts(&st.parts, "PLA", 0.4, None).unwrap());
    st.current_file = Some("test.stl".into());
    st
}

#[test]
fn unverified_3mf_metrics_are_not_evidence_of_a_matching_profile() {
    let mut st = source_state();
    st.slicer_metrics = Some(embedded_metrics());
    for req in [
        PresetRequest::default(),
        PresetRequest { layer_height: LayerHeightChoice::Lh020, ..Default::default() },
        PresetRequest { support_mode: SupportModeOverride::TreeSlim, ..Default::default() },
        PresetRequest { intent: PrintIntent::Fast, ..Default::default() },
        PresetRequest { infill_density_override: Some(30), ..Default::default() },
    ] {
        let bundle = st.preset_for(&req, None).unwrap();
        let c = st.preset_cost(&req, &PowerSettings::default(), None, &bundle, None).unwrap();
        assert_eq!(c.source, CostSource::Estimate, "{req:?}");
    }
}

#[test]
fn state_overrides_and_shop_costs_reach_only_the_selected_quote() {
    let mut st = source_state();
    let power = PowerSettings::default();
    let req = PresetRequest::default();
    st.business = BusinessSettings { packaging_vnd: 5_000.0, margin_pct: 50.0, ..BusinessSettings::zero() };
    let overrides = CostOverrides { support_g: Some(40.0), ..Default::default() };
    let c = st.set_cost_inputs(None, &req, &power, overrides, st.business).unwrap();
    assert_eq!(c.source, CostSource::Override);
    assert_eq!(c.support_g, 40.0);
    assert_eq!(c.packaging_vnd, 5_000.0);
    assert!(c.pricing.price_suggested_vnd > c.per_unit_vnd);
    let doubled = PresetRequest { batch_qty: 2, ..req.clone() };
    let bundle = st.preset_for(&doubled, None).unwrap();
    let cost = st.preset_cost(&doubled, &power, None, &bundle, None).unwrap();
    assert_eq!(cost.source, CostSource::Estimate);
    let invalid = BusinessSettings { margin_pct: 90., platform_fee_pct: 10., ..st.business };
    assert!(st.set_cost_inputs(None, &req, &power, CostOverrides::default(), invalid).is_err());
    assert_eq!(st.business.margin_pct, 50.);

    st.geometry.start_split(1, 42).unwrap();
    st.geometry.publish(1, 42, split_cube_plates().1).unwrap();
    for (analysis_id, plate_index) in [(1,0), (2,1), (3,0)] {
        let target = AnalysisTarget { result_id: 42, analysis_id, plate_index };
        let output = st.geometry.begin_analysis(target).unwrap();
        let data = layout::analyze_plate(&output, &req, false, plate_index).unwrap();
        let dto = finish_analysis(&mut st, target, &req, &power, data).unwrap();
        if analysis_id == 3 {
            assert_eq!(dto.cost.source, CostSource::Override);
            assert_eq!(dto.cost.filament_g, 70.0);
        } else {
            assert_eq!(dto.cost.source, CostSource::Estimate);
        }
        let values = CostOverrides { total_g: Some(70. + plate_index as f64), ..Default::default() };
        st.set_cost_inputs(Some(target), &req, &power, values, st.business).unwrap();
    }
    let stale = AnalysisTarget { result_id: 42, analysis_id: 1, plate_index: 0 };
    assert!(st.set_cost_inputs(Some(stale), &req, &power, overrides, st.business).is_err());
    let bundle = st.preset_for(&req, None).unwrap();
    assert_eq!(st.preset_cost(&req, &power, None, &bundle, None).unwrap().support_g, 40.);
    let reset = st.set_cost_inputs(None, &req, &power, CostOverrides::default(), st.business).unwrap();
    assert_eq!(reset.source, CostSource::Estimate);
}

#[test]
fn source_mesh_names_and_local_costs_survive_preset_edits_not_model_changes() {
    let dir = tempfile::tempdir().unwrap();
    let state = Mutex::new(priced_state());
    let req = PresetRequest { intent: PrintIntent::Fast, ..Default::default() };
    for (id, stem) in [(1, "Alpha"), (2, "Beta")] {
        let path = if id == 1 {
            let path = dir.path().join(format!("{stem}.stl"));
            invora_print_studio::write_stl_binary(&path, &cube()[0].mesh).unwrap();
            path
        } else {
            let path = dir.path().join(format!("{stem}.obj"));
            std::fs::write(&path, "v 0 0 0\nv 40 0 0\nv 0 40 0\nv 0 0 40\nf 1 3 2\nf 1 2 4\nf 2 3 4\nf 1 4 3\n").unwrap();
            path
        };
        state.lock().unwrap().geometry.start_load(id).unwrap();
        tauri::async_runtime::block_on(load_geometry(
            path.display().to_string(), PresetRequest::default(), PowerSettings::default(),
            id, CrealityEnv::default(), &state,
        )).unwrap();
        let mut st = state.lock().unwrap();
        let bundle = st.checked_preset(&req, None).unwrap();
        assert!(bundle.effective.preset_name.contains(stem), "{}", bundle.effective.preset_name);
        assert_eq!(st.business.market_price_vnd, None);
        assert!(st.cost_overrides.is_empty());
        st.business.market_price_vnd = Some(50_000.);
        st.cost_overrides.insert(quote_key(None, 1), CostOverrides { hours: Some(4.), ..Default::default() });
    }
}

#[test]
fn changing_a_source_preset_rejects_old_live_metrics() {
    let mut st = source_state();
    let req = PresetRequest { layer_height: LayerHeightChoice::Lh016, ..Default::default() };
    let power = PowerSettings::default();
    let bundle = st.preset_for(&req, None).unwrap();
    let metrics = SlicerMetrics {
        source_label: invora_print_studio::slicer::LIVE_SLICE_LABEL.into(),
        ..embedded_metrics()
    };
    let first = st.begin_slice(&req, &bundle);
    let second = st.begin_slice(&req, &bundle);
    assert!(st.finish_slice(first, metrics.clone()).is_err());
    st.finish_slice(second, metrics.clone()).unwrap();
    let price_edit = PresetRequest { price_per_kg_vnd: Some(135_000.), ..req.clone() };
    let repriced = st.preset_for(&price_edit, None).unwrap();
    let c = st.preset_cost(&price_edit, &power, None, &repriced, None).unwrap();
    assert_eq!((c.source, c.filament_g), (CostSource::Slicer, 10.));
    let old = st.begin_slice(&req, &bundle);
    let state = Mutex::new(st);
    for changed in [
        PresetRequest { layer_height: LayerHeightChoice::Lh020, ..req.clone() },
        PresetRequest { support_mode: SupportModeOverride::TreeSlim, ..req.clone() },
        PresetRequest { material: Material::Petg, ..req.clone() },
        PresetRequest { nozzle: "0.6".into(), ..Default::default() },
    ] {
        let (_, cost, report) = tauri::async_runtime::block_on(generate_profile(
            1, None, changed.clone(), PowerSettings::default(), &state,
        )).unwrap();
        assert_eq!(cost.source, CostSource::Estimate, "{changed:?}");
        let expected = analyze_parts(&cube(), changed.material.process_class(), changed.nozzle.parse().unwrap(), None).unwrap();
        assert_eq!(serde_json::to_value(report.unwrap().recommendations).unwrap(), serde_json::to_value(expected.recommendations).unwrap());
    }
    let mut st = state.lock().unwrap();
    assert!(st.finish_slice(old, metrics.clone()).is_err());
    let stale = st.begin_slice(&req, &bundle);
    st.geometry.start_load(2).unwrap();
    assert!(st.finish_slice(stale, metrics).is_err());
}
