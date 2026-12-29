use invora_print_studio::*;
use serde_json::{json, Map, Value};
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn s<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
    // vector keys are 1-element string arrays
    m.get(k).and_then(|v| v.as_str().or_else(|| v.get(0)?.as_str())).unwrap_or_else(|| panic!("missing/non-string key {k}"))
}

/// analyze -> process preset -> validate, plus companion filament -> validate.
fn run(name: &str, mat: Material, hint: Option<Archetype>, bloat: bool) -> (AnalysisReport, GeneratedPresetBundle) {
    let mut rep = analyze_3mf(&fixture(name), "PLA", 0.4, hint).expect("analyze");
    rep.mesh_bloat = bloat; // fixtures are tiny; real bloat needs >=500k tris
    let env = CrealityEnv::default();
    let req = PresetRequest { material: mat, ..Default::default() };
    let b = generate_process_preset(&req, Some(&rep), &env).expect("generate");
    let v = validate_preset(&b.preset);
    assert!(v.valid, "{name}: {:?}", v.errors);
    assert!(b.validation.valid);
    let fil = generate_companion_filament_preset(mat, "SPARKX i7", "0.4", &env);
    let fv = validate_filament_preset(&fil.preset);
    assert!(fv.valid, "{name} filament: {:?}", fv.errors);
    (rep, b)
}

#[test]
fn figurine_hair_golden() {
    let (rep, b) = run("figurine_hair.3mf", Material::Pla, None, true);
    let p = &b.preset;
    assert_eq!(rep.classification.archetype, Archetype::FigurineTrophy);
    assert_eq!(b.effective.layer_height_mm, "0.08");
    assert_eq!(s(p, "resolution"), "0.012");
    assert_eq!(s(p, "seam_slope_inner_walls"), "1");
    assert_eq!(s(p, "scarf_joint_speed"), "50%");
    assert_eq!(s(p, "bridge_flow"), "0.95");
    assert_eq!(s(p, "thick_bridges"), "0");
    assert_eq!(s(p, "enable_support"), "1");
}

#[test]
fn figure_finish_auto_and_overrides() {
    let (rep, b) = run("figurine_hair.3mf", Material::Pla, None, false);
    assert_eq!(b.effective.layer_height_mm, "0.08");
    assert_eq!(b.cost_estimate.unwrap().layer_height_mm, 0.08);
    assert!(b.effective.preset_name.starts_with("0.08mm "));
    for (key, expected) in [
        ("inherits", "0.08mm Standard @SPARKX i7 0.4 nozzle"),
        ("top_shell_layers", "12"),
        ("top_shell_thickness", "0.96"),
        ("top_surface_pattern", "monotonicline"),
        ("top_surface_speed", "28"),
        ("top_solid_infill_flow_ratio", "1.00"),
        ("sparse_infill_pattern", "gyroid"),
        ("sparse_infill_density", "15%"),
        ("support_interface_top_layers", "4"),
        ("support_interface_spacing", "0.20"),
        ("support_interface_speed", "25"),
        ("ironing_type", "no ironing"),
    ] {
        assert_eq!(s(&b.preset, key), expected, "{key}");
    }
    for key in ["support_top_z_distance", "support_bottom_z_distance"] {
        assert!(s(&b.preset, key).parse::<f64>().unwrap() > 0.0);
    }

    let generate = |req: &PresetRequest| {
        generate_process_preset(req, Some(&rep), &CrealityEnv::default()).unwrap()
    };
    let mut req = PresetRequest {
        support_mode: SupportModeOverride::Off,
        infill_pattern_override: Some("crosshatch".into()),
        infill_density_override: Some(22),
        ..Default::default()
    };
    req.custom_overrides.insert("top_surface_speed".into(), "31".into());
    let custom = generate(&req);
    assert_eq!(s(&custom.preset, "enable_support"), "0");
    assert!(!custom.preset.contains_key("support_interface_spacing"));
    assert_eq!(s(&custom.preset, "sparse_infill_pattern"), "crosshatch");
    assert_eq!(s(&custom.preset, "sparse_infill_density"), "22%");
    assert_eq!(s(&custom.preset, "top_surface_speed"), "31");
    req.layer_height = LayerHeightChoice::Lh016;
    let manual = generate(&req);
    assert_eq!(manual.effective.layer_height_mm, "0.16");
    assert_eq!(manual.cost_estimate.unwrap().layer_height_mm, 0.16);
    assert!(manual.effective.inherits.starts_with("0.16mm Standard"));

    for req in [
        PresetRequest { material: Material::Petg, ..Default::default() },
        PresetRequest { nozzle: "0.6".into(), ..Default::default() },
        PresetRequest { archetype_override: Some(Archetype::StructuralBracket), ..Default::default() },
    ] {
        let other = generate(&req);
        assert_eq!(other.effective.layer_height_mm, "0.12");
        assert_eq!(s(&other.preset, "top_solid_infill_flow_ratio"), "0.98");
        assert_eq!(s(&other.preset, "support_interface_top_layers"), "3");
    }
    let dual = generate(&PresetRequest {
        support_interface_material: SupportInterfaceMaterial::PetgForPla,
        support_interface_filament_slot: Some(2),
        ..Default::default()
    });
    assert_eq!(s(&dual.preset, "support_top_z_distance"), "0");
    assert_eq!(s(&dual.preset, "support_interface_spacing"), "0");
}

#[test]
fn figure_auto_irons_only_a_broad_unstepped_flat_top() {
    let (mut rep, _) = run("figurine_hair.3mf", Material::Pla, None, false);
    rep.flat_top_zmax_mm2 = 180.0;
    rep.flat_top_ratio = 0.60;
    rep.color_analysis.recommend_face_down = false;
    let req = PresetRequest::default();
    for (curved, stepped, expected) in [
        (false, false, "topmost"),
        (true, false, "no ironing"),
        (false, true, "no ironing"),
    ] {
        rep.is_curved_top = curved;
        rep.is_stepped_top = stepped;
        let b = generate_process_preset(&req, Some(&rep), &CrealityEnv::default()).unwrap();
        assert_eq!(s(&b.preset, "ironing_type"), expected);
    }
}

#[test]
#[ignore = "local INVORA_VEGETA_3MF"]
fn real_figure_auto_finish() {
    let path = PathBuf::from(std::env::var_os("INVORA_VEGETA_3MF").unwrap());
    let rep = analyze_3mf(&path, "PLA", 0.4, None).unwrap();
    let b = generate_process_preset(&PresetRequest::default(), Some(&rep), &CrealityEnv::default()).unwrap();
    eprintln!("{:?}, {} mm, {}", rep.classification, b.effective.layer_height_mm, b.effective.inherits);
    assert_eq!(b.effective.layer_height_mm, "0.08");
    assert!(b.validation.valid, "{:?}", b.validation.errors);
}

#[test]
fn no_resolution_without_mesh_bloat() {
    let (_, b) = run("figurine_hair.3mf", Material::Pla, None, false);
    assert!(!b.preset.contains_key("resolution"));
}

#[test]
fn comb_thin_golden() {
    let (rep, b) = run("comb_thin.3mf", Material::Pla, None, false);
    let p = &b.preset;
    assert_eq!(rep.classification.archetype, Archetype::CombThinTeeth);
    assert_eq!(s(p, "enable_support"), "0");
    assert!(s(p, "wall_loops").parse::<u32>().unwrap() >= 4);
    assert_eq!(s(p, "ironing_type"), "no ironing");
    assert_eq!(s(p, "small_perimeter_threshold"), "10");
}

#[test]
fn bracket_flat_golden() {
    let (rep, b) = run("bracket_flat.3mf", Material::Petg, Some(Archetype::StructuralBracket), false);
    let p = &b.preset;
    assert_eq!(rep.classification.archetype, Archetype::StructuralBracket);
    assert_eq!(b.effective.layer_height_mm, "0.20");
    assert!(s(p, "wall_loops").parse::<u32>().unwrap() >= 4);
    assert_eq!(s(p, "sparse_infill_pattern"), "crosshatch");
}

fn base_preset() -> Map<String, Value> {
    let env = CrealityEnv::default();
    let rep = analyze_3mf(&fixture("bracket_flat.3mf"), "PLA", 0.4, None).unwrap();
    generate_process_preset(&PresetRequest::default(), Some(&rep), &env).unwrap().preset
}

fn invalid_with(k: &str, v: Value) -> ValidationResult {
    let mut p = base_preset();
    p.insert(k.into(), v);
    validate_preset(&p)
}

#[test]
fn validate_preset_negatives() {
    assert!(!invalid_with("not_a_real_key", json!("1")).valid);
    assert!(!invalid_with("sparse_infill_pattern", json!("bogus")).valid);
    assert!(!invalid_with("version", json!("1.2.3")).valid);
    assert!(!invalid_with("resolution", json!("abc")).valid);
    let mut p = base_preset();
    p.insert("enable_support".into(), json!("1"));
    p.insert("support_type".into(), json!("normal(auto)"));
    p.insert("support_style".into(), json!("organic"));
    assert!(!validate_preset(&p).valid);
}

#[test]
fn validate_filament_negatives() {
    let fil = generate_companion_filament_preset(Material::Pla, "SPARKX i7", "0.4", &CrealityEnv::default());
    let mut p = fil.preset.clone();
    p.insert("nozzle_temperature".into(), json!("220"));
    assert!(!validate_filament_preset(&p).valid);
    let mut p = fil.preset;
    p.insert("not_a_real_key".into(), json!(["1"]));
    assert!(!validate_filament_preset(&p).valid);
}

#[test]
fn validate_small_perimeter_speed_and_filament_ranges() {
    assert!(validate_preset(&base_preset()).valid);
    assert!(!invalid_with("small_perimeter_speed", json!("abc")).valid);
    assert!(!invalid_with("small_perimeter_speed", json!("0")).valid);
    let fil = generate_companion_filament_preset(Material::Pla, "SPARKX i7", "0.4", &CrealityEnv::default());
    assert!(validate_filament_preset(&fil.preset).valid);
    for (k, bad) in [("fan_max_speed", "150"), ("overhang_fan_speed", "-1"), ("nozzle_temperature", "400"), ("nozzle_temperature_initial_layer", "100")] {
        let mut p = fil.preset.clone();
        p.insert(k.into(), json!([bad]));
        assert!(!validate_filament_preset(&p).valid, "{k}={bad} should fail");
    }
}
