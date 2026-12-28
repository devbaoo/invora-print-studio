use invora_print_studio::{
    analyze_3mf, generate_process_preset, Archetype, CrealityEnv, Material, PresetRequest,
    SupportModeOverride,
};
use std::path::Path;

fn tall() -> invora_print_studio::AnalysisReport {
    let mut a = analyze_3mf(
        Path::new("tests/fixtures/figurine_hair.3mf"),
        "PLA",
        0.4,
        Some(Archetype::FigurineTrophy),
    )
    .unwrap();
    a.mesh_bloat = true;
    a.triangle_count = 962_120;
    a.bbox_mm.z = 249.;
    a.overhangs.needs_support = true;
    a.overhangs.needs_everywhere_support = true;
    a.overhangs.overhangs_over_model_mm2 = 579.01;
    a.recommendations.support_mode = "tree-slim".into();
    a.recommendations.support_on_build_plate_only = false;
    a
}

#[test]
fn process_changes_and_filament_checks_are_distinct_and_truthful() {
    let bundle = generate_process_preset(
        &PresetRequest::default(),
        Some(&tall()),
        &CrealityEnv::default(),
    )
    .unwrap();
    assert!(bundle.validation.valid);
    let json = serde_json::to_value(&bundle).unwrap();
    assert!(
        !json.to_string().contains("80% / -1"),
        "companion advice must not guess the current fan"
    );
    let notes = json["notices"]
        .as_array()
        .expect("structured preset explanations");
    for code in ["density", "overhang", "tree", "travel", "cooling"] {
        let selected: Vec<_> = notes.iter().filter(|n| n["code"] == code).collect();
        assert_eq!(selected.len(), 1, "{code}: {notes:?}");
        let note = selected[0];
        assert_ne!(note["vi"], note["en"]);
        assert_eq!(
            note["kind"],
            if code == "cooling" { "action" } else { "auto" }
        );
    }
    assert_eq!(
        bundle
            .warnings
            .iter()
            .filter(|w| w.contains("962120"))
            .count(),
        1
    );
    assert_eq!(bundle.preset["support_on_build_plate_only"], "0");
    assert_eq!(bundle.preset["resolution"], "0.012");
    assert!(!bundle
        .preset
        .contains_key("support_material_interface_fan_speed"));
}

#[test]
fn overrides_do_not_claim_disabled_support_or_cooling() {
    let req = PresetRequest {
        material: Material::Petg,
        support_mode: SupportModeOverride::Off,
        ..Default::default()
    };
    let b = generate_process_preset(&req, Some(&tall()), &CrealityEnv::default()).unwrap();
    let json = serde_json::to_value(b).unwrap();
    let notes = json["notices"]
        .as_array()
        .expect("structured preset explanations");
    assert!(!notes
        .iter()
        .any(|n| n["code"] == "cooling" || n["code"] == "tree"));
    assert!(notes
        .iter()
        .any(|n| n["code"] == "overhang" && n["kind"] == "action"));
}

#[test]
fn a_displayed_setting_never_contradicts_the_exported_override() {
    let mut req = PresetRequest::default();
    req.custom_overrides
        .insert("enable_arc_fitting".into(), "0".into());
    req.custom_overrides
        .insert("travel_speed".into(), "150".into());
    let b = generate_process_preset(&req, Some(&tall()), &CrealityEnv::default()).unwrap();
    assert!(b
        .notices
        .iter()
        .any(|n| n.code == "density" && n.kind == "action"));
    let travel = b.notices.iter().find(|n| n.code == "travel").unwrap();
    assert!(travel.en.contains("150") && travel.vi.contains("150"));
}

#[test]
fn in_memory_layout_sees_a_floating_copy_even_when_total_contact_is_large() {
    use invora_print_studio::{analyzer::analyze_parts, load_parts};
    let mut parts = load_parts(Path::new("tests/fixtures/bracket_flat.3mf")).unwrap();
    let mut raised = parts[0].clone();
    for v in &mut raised.mesh.v {
        v.x += 100.;
        v.z += 50.;
    }
    parts.push(raised);
    let a = analyze_parts(&parts, "PLA", 0.4, None).unwrap();
    assert_eq!(a.body_count, parts.len());
    assert_eq!(a.bed_contact_by_body_mm2.last(), Some(&0.0));
    assert!(a.bed_contact_mm2 > 60.0);
    let b = generate_process_preset(&PresetRequest::default(), Some(&a), &CrealityEnv::default())
        .unwrap();
    assert!(b
        .notices
        .iter()
        .any(|n| n.code == "contact" && n.kind == "action"));
    assert!(analyze_parts(&[], "PLA", 0.4, None).is_err());
    parts[0].mesh.v[0].z = f32::NAN;
    assert!(analyze_parts(&parts, "PLA", 0.4, None).is_err());
}

#[test]
fn layout_reanalysis_matches_the_same_3mf_after_reopen() {
    use invora_print_studio::{analyzer::analyze_parts, load_parts};
    let path = std::env::var_os("INVORA_LAYOUT_3MF")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "tests/fixtures/bracket_flat.3mf".into());
    let direct = analyze_parts(&load_parts(&path).unwrap(), "PLA", 0.4, None).unwrap();
    let disk = analyze_3mf(&path, "PLA", 0.4, None).unwrap();
    assert_eq!(direct.triangle_count, disk.triangle_count);
    assert_eq!(direct.body_count, disk.body_count);
    assert!((direct.bbox_mm.z - disk.bbox_mm.z).abs() < 0.002);
    assert!((direct.volume_cm3 - disk.volume_cm3).abs() < 0.002);
    assert!((direct.bed_contact_mm2 - disk.bed_contact_mm2).abs() < 0.1);
    assert!(
        (direct.overhangs.overhangs_over_model_mm2 - disk.overhangs.overhangs_over_model_mm2).abs()
            < 0.1
    );
    assert_eq!(
        direct.recommendations.support_mode,
        disk.recommendations.support_mode
    );
    assert_eq!(
        direct.recommendations.brim_mode,
        disk.recommendations.brim_mode
    );
}

#[test]
fn creality_arc_fitting_cannot_inherit_incompatible_speed_smoothing() {
    let mut req = PresetRequest::default();
    let env = CrealityEnv::default();
    let b = generate_process_preset(&req, None, &env).unwrap();
    assert_eq!(b.preset["enable_arc_fitting"], "1");
    assert_eq!(
        b.preset
            .get("smooth_speed_discontinuity_area")
            .and_then(|v| v.as_str()),
        Some("0")
    );
    assert!(b.validation.valid);
    req.custom_overrides
        .insert("smooth_speed_discontinuity_area".into(), "1".into());
    assert!(
        !generate_process_preset(&req, None, &env)
            .unwrap()
            .validation
            .valid
    );
    req.custom_overrides
        .insert("enable_arc_fitting".into(), "0".into());
    let b = generate_process_preset(&req, None, &env).unwrap();
    assert!(b.validation.valid);
    assert_eq!(b.preset["smooth_speed_discontinuity_area"], "1");
}
