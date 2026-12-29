use glam::Vec3;
use invora_print_studio::{
    analyze_3mf, analyze_parts, compute_cost_full, fallback_cost_estimate, discover_creality_env, discover_slicer,
    cut_from_stroke_classified_parts, load_colored_parts, split_by_color, split_multi_ex,
    ColorPaletteItem, ColorSplitParams, ColorSplitPart, ContourCut, LoadedModelColors,
    MultiCutItem, SmallPatchPolicy, export_next_to_3mf, export_preset_json, filament_catalog,
    find_solidcraft, generate_companion_filament_preset, generate_process_preset,
    installer::install_confirmed, parse_3mf_slicer_metadata,
    reveal_in_explorer, slice_with_cli, split_parts, suggest_cuts, AnalysisReport,
    BusinessSettings, CostInputs, CostOverrides,
    CalibrationStore, CostBreakdown, CrealityEnv, CutSpec, GeneratedPresetBundle,
    JointKind, Material, Mesh, MultiSplitPart, PartMesh, PowerSettings, PresetRequest, PriceStore, SlicerBinary, SlicerMetrics, SplitMode,
    SplitParams, SplitReport, EVN_TARIFF_EFFECTIVE, MultiSplitResult,
    suggest_surface_seams, surface_seam_from_points, SurfaceSeam,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{ipc::Response, State};

mod geometry;
mod plates;
#[cfg(test)]
use {geometry::prepare_multi, invora_print_studio::write_3mf};
mod updater;
mod layout;
use layout::{analyze_plate, finish_analysis, AnalysisTarget, SplitAnalysisDto};
#[cfg(test)]
mod surface_tests;
use geometry::{check_destination, cut_items, preview_packet, GeometryState, SplitOutput, BED};

#[derive(PartialEq)]
struct SliceKey {
    model_id: u64,
    material: Material,
    nozzle: String,
    printer: String,
    process: serde_json::Map<String, serde_json::Value>,
}

impl SliceKey {
    fn new(model_id: u64, req: &PresetRequest, bundle: &GeneratedPresetBundle) -> Self {
        let mut process = bundle.preset.clone();
        // Renaming a preset or editing prices doesn't change toolpaths.
        process.remove("name");
        process.remove("print_settings_id");
        Self {
            model_id,
            material: req.material,
            nozzle: req.nozzle.clone(),
            printer: req.printer.clone(),
            process,
        }
    }
}

// The map belongs to one loaded model; re-analysis of the same plate keeps its quote.
type QuoteKey = (Option<(u64, usize)>, u32);

fn quote_key(target: Option<AnalysisTarget>, qty: u32) -> QuoteKey {
    (target.map(|t| (t.result_id, t.plate_index)), qty.max(1))
}

fn shop_settings(settings: BusinessSettings) -> BusinessSettings {
    BusinessSettings { market_price_vnd: None, ..settings }
}

struct AppState {
    current_file: Option<PathBuf>,
    is_3mf: bool,
    parts: Vec<PartMesh>,
    geometry: GeometryState,
    colored_model: Option<LoadedModelColors>,
    analysis: Option<AnalysisReport>,
    analysis_request: PresetRequest,
    analysis_revision: u64,
    slicer_metrics: Option<SlicerMetrics>,
    pending_slice: Option<Arc<SliceKey>>,
    live_slice: Option<(Arc<SliceKey>, SlicerMetrics)>,
    env: CrealityEnv,
    slicer_bin: Option<SlicerBinary>,
    prices: PriceStore,
    calibration: CalibrationStore,
    business: BusinessSettings,
    cost_overrides: BTreeMap<QuoteKey, CostOverrides>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            current_file: None,
            is_3mf: false,
            parts: Vec::new(),
            geometry: GeometryState::default(),
            colored_model: None,
            analysis: None,
            analysis_request: PresetRequest::default(),
            analysis_revision: 0,
            slicer_metrics: None,
            pending_slice: None,
            live_slice: None,
            env: discover_creality_env(),
            slicer_bin: discover_slicer(None),
            prices: PriceStore::load(),
            calibration: CalibrationStore::load(),
            business: shop_settings(BusinessSettings::load()),
            cost_overrides: BTreeMap::new(),
        }
    }
}

impl AppState {
    fn same_analysis_basis(&self, req: &PresetRequest) -> bool {
        self.analysis_request.nozzle == req.nozzle
            && self.analysis_request.material == req.material
            && self.analysis_request.archetype_override == req.archetype_override
    }

    fn begin_slice(&mut self, req: &PresetRequest, bundle: &GeneratedPresetBundle) -> Arc<SliceKey> {
        let ticket = Arc::new(SliceKey::new(self.geometry.model_id, req, bundle));
        self.pending_slice = Some(ticket.clone());
        ticket
    }

    fn finish_slice(&mut self, ticket: Arc<SliceKey>, metrics: SlicerMetrics) -> Result<(), String> {
        self.geometry.check_model(ticket.model_id)?;
        // A second run for even the same profile supersedes the first one.
        if !self.pending_slice.as_ref().is_some_and(|t| Arc::ptr_eq(t, &ticket)) {
            return Err(geometry::STALE.into());
        }
        self.pending_slice = None;
        self.live_slice = Some((ticket, metrics));
        Ok(())
    }

    fn cost_from(
        &self,
        bundle: Option<&GeneratedPresetBundle>,
        req: &PresetRequest,
        power: &PowerSettings,
        price: Option<f64>,
        target: Option<AnalysisTarget>,
    ) -> CostBreakdown {
        let fallback;
        let est = match bundle.and_then(|b| b.cost_estimate.as_ref()) {
            Some(est) => est,
            None => {
                fallback = fallback_cost_estimate(&self.parts, req);
                &fallback
            }
        };
        // The CLI slices the source, never the geometry of a split plate.
        let metrics = if target.is_some() {
            None
        } else {
            self.live_slice.as_ref().and_then(|(key, metrics)| {
                let current = SliceKey::new(self.geometry.model_id, req, bundle?);
                (**key == current).then_some(metrics)
            })
        };
        let overrides = self.cost_overrides.get(&quote_key(target, req.batch_qty)).copied().unwrap_or_default();
        compute_cost_full(&CostInputs {
            est,
            material: req.material,
            price_override_vnd: price.or(req.price_per_kg_vnd),
            prices: &self.prices,
            cal: &self.calibration,
            slicer: metrics,
            power,
            overrides: &overrides,
            business: &self.business,
            // The file's plate_1 metadata has no verifiable preset or material fingerprint.
            ignore_embedded_metrics: true,
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogItemDto {
    pub id: String,
    pub material: Material,
    pub name: String,
    pub min_vnd_per_kg: f64,
    pub default_vnd_per_kg: f64,
    pub max_vnd_per_kg: f64,
    pub current_vnd_per_kg: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SampleFileDto {
    pub name: String,
    pub path: String,
    pub ext: String,
    pub size_mb: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnvironmentDto {
    pub creality: CrealityEnv,
    pub slicer_name: Option<String>,
    pub slicer_path: Option<String>,
    pub solidcraft_path: Option<String>,
    pub evn_effective: String,
    pub business: BusinessSettings,
    pub catalog: Vec<CatalogItemDto>,
    pub samples: Vec<SampleFileDto>,
    pub app_version: String,
    pub exe_path: String,
    pub log_path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreviewPartDto {
    pub name: String,
    pub is_part_b: bool,
    pub part_index: usize,
    pub explode_dir: [f32; 3],
    pub triangle_count: usize,
    /// Flat `[x0, y0, z0, x1, y1, z1, ...]` non-indexed triangle vertices (already Y-up or Z-up raw mm).
    pub positions: Vec<f32>,
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
    pub color_hex: Option<String>,
    /// Normalized RGB per vertex, same length as `positions`; only when the part has >1 colors.
    pub vertex_colors: Option<Vec<f32>>,
    /// Crease-angle (45°) smooth vertex normals, same length/layout as `positions`.
    pub normals: Option<Vec<f32>>,
}

/// Area-weighted vertex normals per triangle corner, averaging only incident faces within 45° of the corner's own face.
fn crease_normals(m: &Mesh) -> Vec<f32> {
    use std::collections::HashMap;
    let key = |v: Vec3| [(v.x * 1e4).round() as i32, (v.y * 1e4).round() as i32, (v.z * 1e4).round() as i32];
    let fnorm: Vec<Vec3> = m
        .t
        .iter()
        .map(|t| (m.v[t[1] as usize] - m.v[t[0] as usize]).cross(m.v[t[2] as usize] - m.v[t[0] as usize]))
        .collect();
    let mut at: HashMap<[i32; 3], Vec<u32>> = HashMap::with_capacity(m.v.len());
    for (ti, t) in m.t.iter().enumerate() {
        for &i in t {
            let l = at.entry(key(m.v[i as usize])).or_default();
            if l.last() != Some(&(ti as u32)) {
                l.push(ti as u32);
            }
        }
    }
    let mut out = Vec::with_capacity(m.t.len() * 9);
    for (ti, t) in m.t.iter().enumerate() {
        let own = fnorm[ti].normalize_or_zero();
        for &i in t {
            let mut s = Vec3::ZERO;
            for &tj in &at[&key(m.v[i as usize])] {
                let f = fnorm[tj as usize];
                if f.normalize_or_zero().dot(own) >= 0.707 {
                    s += f;
                }
            }
            let n = s.try_normalize().unwrap_or(own);
            out.extend_from_slice(&[n.x, n.y, n.z]);
        }
    }
    out
}

#[derive(Debug, Clone, Serialize)]
pub struct MeshSummaryDto {
    pub part_count: usize,
    pub total_triangles: usize,
    pub bbox_mm: [f64; 3],
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub volume_cm3: f64,
    pub all_watertight: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SlicerMetricsDto {
    pub filament_g: f64,
    pub print_hours: f64,
    pub source_label: String,
}

impl From<&SlicerMetrics> for SlicerMetricsDto {
    fn from(m: &SlicerMetrics) -> Self {
        Self {
            filament_g: m.filament_g,
            print_hours: m.print_hours,
            source_label: m.source_label.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LoadModelResponse {
    pub file_path: String,
    pub file_name: String,
    pub is_3mf: bool,
    pub mesh_summary: MeshSummaryDto,
    pub analysis: Option<AnalysisReport>,
    pub bundle: Option<GeneratedPresetBundle>,
    pub bundle_error: Option<String>,
    pub slicer_metrics: Option<SlicerMetricsDto>,
    pub cost: CostBreakdown,
    pub preview_parts: Vec<PreviewPartDto>,
    pub color_count: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SplitRequestDto {
    pub mode: String, // "auto" | "manual_z"
    pub z_mm: f32,
    pub joint: String, // "square_auto" | "square" | "tapered" | "keyed" | "dovetail"
    pub radial_clear: f32,
    pub axial_clear: f32,
    pub chamfer: f32,
    pub min_wall: f32,
    pub arrange_plate: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct JointSiteDto {
    pub id: usize,
    pub center: [f32; 3],
    pub radius_mm: f32,
    pub depth_mm: f32,
    pub wall_mm: f32,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clearance_per_side_mm: Option<f32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitReportDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub socket_part: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peg_part: Option<usize>,
    pub plane_origin: [f32; 3],
    pub plane_normal: [f32; 3],
    pub cap_area_mm2: f32,
    pub joints: Vec<JointSiteDto>,
    pub min_wall_ok: bool,
    pub warnings: Vec<String>,
    pub watertight_a: bool,
    pub watertight_b: bool,
    pub orig_volume_mm3: f64,
    pub vol_a_mm3: f64,
    pub vol_b_mm3: f64,
    pub volume_error_pct: f64,
    pub min_measured_wall_mm: f32,
    pub cap_gap_mm: f32,
    pub measured_radial_clear_mm: f32,
    pub measured_axial_clear_mm: f32,
    pub interlock_depth_mm: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitResponseDto {
    pub result_id: u64,
    pub report: SplitReportDto,
    pub part_count: usize,
    pub preview_parts: Vec<PreviewPartDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CutSpecDto {
    pub id: usize,
    pub label: String,
    pub origin: [f32; 3],
    pub normal: [f32; 3],
    pub radius_mm: Option<f32>,
    pub joint: String,
    pub radial_clear: f32,
    pub axial_clear: f32,
    pub chamfer: f32,
    pub min_wall: f32,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<Vec<[f32; 3]>>,
    #[serde(default)]
    pub closed_contour: bool,
    #[serde(default)]
    pub allow_unjointed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_normals: Option<Vec<[f32; 3]>>,
    /// `ring` (plane), `patch` (local contour) or `seam` (strict paired surface seam).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_kind: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MultiSplitResponseDto {
    pub plates: Vec<plates::PlateDto>,
    pub result_id: u64,
    pub assembly_order: Vec<usize>,
    pub part_count: usize,
    pub all_watertight: bool,
    pub warnings: Vec<String>,
    pub reports: Vec<SplitReportDto>,
    pub preview_parts: Vec<PreviewPartDto>,
}

fn joint_from_str(s: &str) -> JointKind {
    match s {
        "square" => JointKind::SquarePeg,
        "square_auto" => JointKind::SquarePegAuto,
        "keyed" => JointKind::KeyedPeg,
        "dovetail" => JointKind::Dovetail,
        _ => JointKind::TaperedPeg,
    }
}

fn joint_to_str(j: JointKind) -> &'static str {
    match j {
        JointKind::SquarePeg => "square",
        JointKind::SquarePegAuto => "square_auto",
        JointKind::KeyedPeg => "keyed",
        JointKind::Dovetail => "dovetail",
        JointKind::TaperedPeg => "tapered",
    }
}

impl From<&CutSpec> for CutSpecDto {
    fn from(c: &CutSpec) -> Self {
        Self {
            id: c.id,
            label: c.label.clone(),
            origin: c.origin.to_array(),
            normal: c.normal.to_array(),
            radius_mm: c.radius_mm,
            joint: joint_to_str(c.joint).to_string(),
            radial_clear: c.radial_clear,
            axial_clear: c.axial_clear,
            chamfer: c.chamfer,
            min_wall: c.min_wall,
            enabled: true,
            stroke: None,
            closed_contour: false,
            allow_unjointed: false,
            stroke_normals: None,
            stroke_kind: None,
        }
    }
}

impl From<CutSpecDto> for CutSpec {
    fn from(c: CutSpecDto) -> Self {
        Self {
            id: c.id,
            label: c.label,
            origin: Vec3::from(c.origin),
            normal: Vec3::from(c.normal),
            radius_mm: c.radius_mm,
            joint: joint_from_str(&c.joint),
            radial_clear: c.radial_clear,
            axial_clear: c.axial_clear,
            chamfer: c.chamfer,
            min_wall: c.min_wall,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ActionOutcomeDto {
    pub ok: bool,
    pub message: String,
    pub paths: Vec<String>,
}

fn build_preview_parts(parts: &[PartMesh]) -> Vec<PreviewPartDto> {
    preview_dtos(parts.iter().map(|p| (p, None)), false)
}

fn build_multi_preview_parts(parts: &[MultiSplitPart], full_resolution: bool) -> Vec<PreviewPartDto> {
    preview_dtos(parts.iter().map(|p| (&p.part, Some(p.explode_dir))), full_resolution)
}

fn preview_dtos<'a>(
    parts: impl Iterator<Item = (&'a PartMesh, Option<Vec3>)>,
    full_resolution: bool,
) -> Vec<PreviewPartDto> {
    const MAX_TRIS_PER_PART: usize = 160_000;
    parts
        .enumerate()
        .map(|(part_index, (p, dir))| {
            let total = p.mesh.t.len();
            let decimated;
            let m = if !full_resolution && total > MAX_TRIS_PER_PART {
                decimated = p.mesh.decimate_for_preview(MAX_TRIS_PER_PART);
                &decimated
            } else {
                &p.mesh
            };
            let mut positions = Vec::with_capacity(m.t.len() * 9);
            for tri in &m.t {
                let a = m.v[tri[0] as usize];
                let b = m.v[tri[1] as usize];
                let c = m.v[tri[2] as usize];
                positions.extend_from_slice(&[a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z]);
            }
            let (bmin, bmax) = p
                .mesh
                .bbox()
                .unwrap_or((Vec3::ZERO, Vec3::ZERO));
            let is_part_b = p.name.ends_with("_B");
            let dir = dir.unwrap_or(if is_part_b { Vec3::Z } else { Vec3::ZERO });
            PreviewPartDto {
                name: p.name.clone(),
                is_part_b,
                part_index,
                explode_dir: dir.to_array(),
                triangle_count: total,
                positions,
                bbox_min: [bmin.x, bmin.y, bmin.z],
                bbox_max: [bmax.x, bmax.y, bmax.z],
                color_hex: None,
                vertex_colors: None,
                normals: Some(crease_normals(m)),
            }
        })
        .collect()
}

fn hex_to_rgb(hex: &str) -> [f32; 3] {
    let h = hex.trim_start_matches('#');
    let c = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(200) as f32 / 255.0;
    [c(0), c(2), c(4)]
}

fn colored_preview_dto(
    p: &PartMesh,
    part_index: usize,
    dir: Option<Vec3>,
    tri_colors: &[u16],
    palette: &[ColorPaletteItem],
    fallback_hex: &str,
    full_resolution: bool,
) -> PreviewPartDto {
    use std::borrow::Cow;
    const MAX_TRIS_PER_PART: usize = 160_000;
    let total = p.mesh.t.len();
    let hex_of = |id: u16| {
        palette.iter().find(|c| c.id == id).map(|c| c.hex.clone()).unwrap_or_else(|| fallback_hex.to_string())
    };
    let (m, cols): (Cow<Mesh>, Vec<u16>) = if !full_resolution && total > MAX_TRIS_PER_PART {
        if tri_colors.len() == total {
            let (dm, dc) = p.mesh.decimate_for_preview_colored(tri_colors, MAX_TRIS_PER_PART);
            (Cow::Owned(dm), dc)
        } else {
            (Cow::Owned(p.mesh.decimate_for_preview(MAX_TRIS_PER_PART)), Vec::new())
        }
    } else {
        (Cow::Borrowed(&p.mesh), if tri_colors.len() == total { tri_colors.to_vec() } else { Vec::new() })
    };
    let mut positions = Vec::with_capacity(m.t.len() * 9);
    for tri in &m.t {
        for &i in tri {
            let v = m.v[i as usize];
            positions.extend_from_slice(&[v.x, v.y, v.z]);
        }
    }
    let multi = cols.len() == m.t.len() && cols.iter().any(|&c| c != cols[0]);
    let (color_hex, vertex_colors) = if multi {
        let mut vc = Vec::with_capacity(positions.len());
        for &c in &cols {
            let rgb = hex_to_rgb(&hex_of(c));
            for _ in 0..3 {
                vc.extend_from_slice(&rgb);
            }
        }
        (Some(fallback_hex.to_string()), Some(vc))
    } else {
        (Some(cols.first().map(|&c| hex_of(c)).unwrap_or_else(|| fallback_hex.to_string())), None)
    };
    let (bmin, bmax) = p.mesh.bbox().unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let is_part_b = p.name.ends_with("_B");
    let dir = dir.unwrap_or(if is_part_b { Vec3::Z } else { Vec3::ZERO });
    PreviewPartDto {
        name: p.name.clone(),
        is_part_b,
        part_index,
        explode_dir: dir.to_array(),
        triangle_count: total,
        positions,
        bbox_min: bmin.to_array(),
        bbox_max: bmax.to_array(),
        color_hex,
        vertex_colors,
        normals: Some(crease_normals(&m)),
    }
}

fn build_colored_preview_parts(model: &LoadedModelColors) -> Vec<PreviewPartDto> {
    model
        .parts
        .iter()
        .enumerate()
        .map(|(i, cp)| {
            let fb = model
                .palette
                .iter()
                .find(|c| c.id == cp.default_color_id)
                .map(|c| c.hex.as_str())
                .unwrap_or("#D8D3C6");
            colored_preview_dto(&cp.part, i, None, &cp.tri_colors, &model.palette, fb, model.parts.len() == 1)
        })
        .collect()
}

fn build_split_color_preview_parts(parts: &[ColorSplitPart]) -> Vec<PreviewPartDto> {
    parts
        .iter()
        .enumerate()
        .map(|(i, p)| colored_preview_dto(&p.part, i, Some(p.explode_dir), &[], &[], &p.color_hex, false))
        .collect()
}

fn mesh_volume_mm3(m: &Mesh) -> f64 {
    let mut sum = 0.0f64;
    for &[i0, i1, i2] in &m.t {
        let a = m.v[i0 as usize].as_dvec3();
        let b = m.v[i1 as usize].as_dvec3();
        let c = m.v[i2 as usize].as_dvec3();
        sum += a.dot(b.cross(c));
    }
    (sum / 6.0).abs()
}

fn summarize_parts(parts: &[PartMesh]) -> MeshSummaryDto {
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    let mut total_tris = 0usize;
    let mut vol_mm3 = 0.0f64;
    let mut all_wt = !parts.is_empty();

    for p in parts {
        total_tris += p.mesh.t.len();
        vol_mm3 += mesh_volume_mm3(&p.mesh);
        if !p.mesh.is_watertight() {
            all_wt = false;
        }
        if let Some((lo, hi)) = p.mesh.bbox() {
            bmin = bmin.min(lo);
            bmax = bmax.max(hi);
        }
    }
    if !bmin.is_finite() {
        bmin = Vec3::ZERO;
        bmax = Vec3::ZERO;
    }
    let ext = bmax - bmin;
    MeshSummaryDto {
        part_count: parts.len(),
        total_triangles: total_tris,
        bbox_mm: [ext.x as f64, ext.y as f64, ext.z as f64],
        bbox_min: [bmin.x as f64, bmin.y as f64, bmin.z as f64],
        bbox_max: [bmax.x as f64, bmax.y as f64, bmax.z as f64],
        volume_cm3: vol_mm3 / 1000.0,
        all_watertight: all_wt,
    }
}

fn analyze_source(
    path: &Path, is_3mf: bool, parts: &[PartMesh], req: &PresetRequest,
) -> Result<AnalysisReport, String> {
    let nozzle = req.nozzle.parse::<f64>().ok()
        .filter(|n| n.is_finite() && *n > 0.0)
        .ok_or("Đường kính đầu phun không hợp lệ.")?;
    let material = req.material.process_class();
    if is_3mf {
        return analyze_3mf(path, material, nozzle, req.archetype_override);
    }
    let mut report = analyze_parts(parts, material, nozzle, req.archetype_override)?;
    report.file = path.display().to_string();
    Ok(report)
}

fn discover_sample_files() -> Vec<SampleFileDto> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let h = PathBuf::from(home);
        dirs.push(h.join("Downloads"));
        dirs.push(h.join("Desktop").join("3D-print"));
        dirs.push(h.join("Desktop").join("3D Print"));
    }
    let mut found = Vec::new();
    for dir in dirs {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.filter_map(|e| e.ok()) {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_lowercase())
                    .unwrap_or_default();
                if matches!(ext.as_str(), "3mf" | "stl" | "obj") {
                    let size_mb = entry.metadata().map(|m| m.len() as f64 / 1_048_576.0).unwrap_or(0.0);
                    let name = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("model")
                        .to_string();
                    found.push(SampleFileDto {
                        name,
                        path: p.to_string_lossy().to_string(),
                        ext,
                        size_mb: (size_mb * 100.0).round() / 100.0,
                    });
                }
            }
        }
    }
    // Prioritize Goku / Comb / smaller quick files first, cap at 6
    found.sort_by(|a, b| {
        let rank = |n: &str| {
            let l = n.to_lowercase();
            if l.contains("goku") && !l.contains("200mm") {
                0
            } else if l.contains("comb") {
                1
            } else if l.contains("goku") {
                2
            } else {
                3
            }
        };
        rank(&a.name).cmp(&rank(&b.name)).then_with(|| a.name.cmp(&b.name))
    });
    found.truncate(6);
    found
}

fn split_report_to_dto(r: &SplitReport) -> SplitReportDto {
    SplitReportDto {
        socket_part: None,
        peg_part: None,
        plane_origin: [r.plane_origin.x, r.plane_origin.y, r.plane_origin.z],
        plane_normal: [r.plane_normal.x, r.plane_normal.y, r.plane_normal.z],
        cap_area_mm2: r.cap_area_mm2,
        joints: r
            .joints
            .iter()
            .map(|j| JointSiteDto {
                id: j.id,
                center: [j.center_3d.x, j.center_3d.y, j.center_3d.z],
                radius_mm: j.radius_mm,
                depth_mm: j.depth_mm,
                wall_mm: j.wall_mm,
                // A report may span islands with different Auto widths; the report itself stores the minimum.
                clearance_per_side_mm: j.kind.is_square().then(|| j.kind.clearance_per_side(
                    j.radius_mm as f64, r.measured_radial_clear_mm as f64,
                ) as f32),
                kind: if j.kind.is_square() { joint_to_str(j.kind).into() } else { format!("{:?}", j.kind) },
            })
            .collect(),
        min_wall_ok: r.min_wall_ok,
        warnings: r.warnings.clone(),
        watertight_a: r.watertight_a,
        watertight_b: r.watertight_b,
        orig_volume_mm3: r.orig_volume_mm3,
        vol_a_mm3: r.vol_a_mm3,
        vol_b_mm3: r.vol_b_mm3,
        volume_error_pct: r.volume_error_pct,
        min_measured_wall_mm: r.min_measured_wall_mm,
        cap_gap_mm: r.cap_gap_mm,
        measured_radial_clear_mm: r.measured_radial_clear_mm,
        measured_axial_clear_mm: r.measured_axial_clear_mm,
        interlock_depth_mm: r.interlock_depth_mm,
    }
}

fn initial_file(path: Option<PathBuf>) -> Option<String> {
    let path = path?;
    let ext = path.extension()?.to_str()?;
    if !["3mf", "stl", "obj"].iter().any(|e| ext.eq_ignore_ascii_case(e)) || !path.is_file() {
        return None;
    }
    path.into_os_string().into_string().ok()
}

#[tauri::command]
fn get_initial_file() -> Option<String> {
    initial_file(std::env::args_os().nth(1).map(PathBuf::from))
}

#[tauri::command]
fn get_environment(state: State<'_, Mutex<AppState>>) -> Result<EnvironmentDto, String> {
    let st = state.lock().map_err(|_| "State lock poisoned")?;
    let catalog = filament_catalog()
        .iter()
        .map(|s| CatalogItemDto {
            id: format!("{:?}", s.material),
            material: s.material,
            name: s.name.to_string(),
            min_vnd_per_kg: s.min_vnd_per_kg,
            default_vnd_per_kg: s.default_vnd_per_kg,
            max_vnd_per_kg: s.max_vnd_per_kg,
            current_vnd_per_kg: st.prices.price_per_kg(s.material),
        })
        .collect();
    Ok(EnvironmentDto {
        creality: st.env.clone(),
        slicer_name: st.slicer_bin.as_ref().map(|b| format!("{:?}", b.kind)),
        slicer_path: st
            .slicer_bin
            .as_ref()
            .map(|b| b.path.to_string_lossy().to_string()),
        solidcraft_path: find_solidcraft().map(|p| p.to_string_lossy().to_string()),
        evn_effective: EVN_TARIFF_EFFECTIVE.to_string(),
        business: st.business,
        catalog,
        samples: discover_sample_files(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        exe_path: updater::exe_path(),
        log_path: updater::log_path().display().to_string(),
    })
}

#[tauri::command]
async fn load_model(
    request_id: u64,
    path: String,
    req: PresetRequest,
    power: PowerSettings,
    state: State<'_, Mutex<AppState>>,
) -> Result<Response, String> {
    let env = {
        let mut st = state.lock().map_err(|_| "State lock poisoned")?;
        st.geometry.start_load(request_id)?;
        st.env.clone()
    };
    let result = load_geometry(path, req, power, request_id, env, &state).await;
    if result.is_err() {
        state.lock().map_err(|_| "State lock poisoned")?.geometry.fail_load(request_id);
    }
    result
}

async fn load_geometry(
    path: String, req: PresetRequest, power: PowerSettings, request_id: u64,
    env: CrealityEnv, state: &Mutex<AppState>,
) -> Result<Response, String> {
    let pb = PathBuf::from(&path);
    if !pb.is_file() {
        return Err(format!("Không tìm thấy file: {path}"));
    }
    // Run heavy mesh / 3MF analysis off the main thread
    let pb_clone = pb.clone();
    let req_clone = req.clone();
    let (is_3mf, parts, analysis, metrics, bundle_res, preview_parts, mesh_summary, colored, color_count) =
        tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
            let is_3mf = pb_clone
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("3mf"));
            let colored = load_colored_parts(&pb_clone)?;
            let parts: Vec<PartMesh> = colored.parts.iter().map(|c| c.part.clone()).collect();
            let mut ids = std::collections::BTreeSet::new();
            for c in &colored.parts {
                if c.tri_colors.is_empty() {
                    ids.insert(c.default_color_id);
                } else {
                    ids.extend(c.tri_colors.iter().copied());
                }
            }
            let color_count = ids.len();
            let mesh_summary = summarize_parts(&parts);
            let preview_parts = build_colored_preview_parts(&colored);
            let analysis = match analyze_source(&pb_clone, is_3mf, &parts, &req_clone) {
                Ok(report) => Some(report),
                Err(e) if is_3mf => return Err(e),
                Err(_) => None, // Raw meshes can still be previewed and priced by volume.
            };
            let metrics = if is_3mf { parse_3mf_slicer_metadata(&pb_clone) } else { None };
            let bundle_res = analysis.as_ref().map(|a| generate_process_preset(&req_clone, Some(a), &env));
            Ok((is_3mf, parts, analysis, metrics, bundle_res, preview_parts, mesh_summary, colored, color_count))
        })
        .await
        .map_err(|e| format!("Task join error: {e}"))??;

    let (bundle, bundle_error) = match bundle_res {
        Some(Ok(b)) => (Some(b), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, None),
    };

    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    st.geometry.finish_load(request_id)?;
    st.current_file = Some(pb.clone());
    st.is_3mf = is_3mf;
    st.parts = parts;
    st.colored_model = Some(colored);
    st.analysis = analysis.clone();
    st.slicer_metrics = metrics.clone();
    st.analysis_request = req.clone();
    st.pending_slice = None;
    st.live_slice = None;
    st.cost_overrides.clear();
    st.business.market_price_vnd = None;

    let cost = st.cost_from(bundle.as_ref(), &req, &power, None, None);
    drop(st);
    let file_name = pb
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("model")
        .to_string();

    let result = LoadModelResponse {
        file_path: path,
        file_name,
        is_3mf,
        mesh_summary,
        analysis,
        bundle,
        bundle_error,
        slicer_metrics: metrics.as_ref().map(SlicerMetricsDto::from),
        cost,
        preview_parts,
        color_count,
    };
    preview_packet(result, |r| &mut r.preview_parts).map(Response::new)
}

#[tauri::command]
async fn analyze_split_cmd(
    target: AnalysisTarget,
    req: PresetRequest,
    power: PowerSettings,
    smooth: bool,
    state: State<'_, Mutex<AppState>>,
) -> Result<SplitAnalysisDto, String> {
    let output = state.lock().map_err(|_| "State lock poisoned")?.geometry.begin_analysis(target)?;
    let request = req.clone();
    let data = tauri::async_runtime::spawn_blocking(move || analyze_plate(&output, &request, smooth, target.plate_index))
        .await.map_err(|e| format!("Analysis task error: {e}"))??;
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    finish_analysis(&mut st, target, &req, &power, data)
}

type PresetResponse = (GeneratedPresetBundle, CostBreakdown, Option<AnalysisReport>);

#[tauri::command]
async fn generate_preset_cmd(
    model_id: u64,
    target: Option<AnalysisTarget>,
    req: PresetRequest,
    power: PowerSettings,
    state: State<'_, Mutex<AppState>>,
) -> Result<PresetResponse, String> {
    generate_profile(model_id, target, req, power, &state).await
}

async fn generate_profile(
    model_id: u64,
    target: Option<AnalysisTarget>,
    req: PresetRequest,
    power: PowerSettings,
    state: &Mutex<AppState>,
) -> Result<PresetResponse, String> {
    let (revision, work) = {
        let mut st = state.lock().map_err(|_| "State lock poisoned")?;
        st.geometry.check_model(model_id)?;
        if target.is_some() {
            let bundle = st.preset_for(&req, target)?;
            let cost = st.preset_cost(&req, &power, None, &bundle, target)?;
            return Ok((bundle, cost, None));
        }
        st.analysis_revision += 1;
        let work = if st.same_analysis_basis(&req) {
            None
        } else {
            st.pending_slice = None;
            let path = st.current_file.clone().ok_or(geometry::STALE)?;
            let parts = if st.is_3mf { Vec::new() } else { st.parts.clone() };
            Some((path, st.is_3mf, parts, req.clone()))
        };
        (st.analysis_revision, work)
    };
    let report = if let Some((path, is_3mf, parts, request)) = work {
        Some(tauri::async_runtime::spawn_blocking(move || analyze_source(&path, is_3mf, &parts, &request))
            .await.map_err(|e| format!("Analysis task error: {e}"))??)
    } else {
        None
    };
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    st.geometry.check_model(model_id)?;
    if revision != st.analysis_revision {
        return Err(geometry::STALE.into());
    }
    if let Some(report) = report {
        st.analysis = Some(report);
        st.analysis_request = req.clone();
    }
    let bundle = st.preset_for(&req, None)?;
    if st.pending_slice.as_ref().is_some_and(|key| **key != SliceKey::new(model_id, &req, &bundle)) {
        st.pending_slice = None;
    }
    let cost = st.preset_cost(&req, &power, None, &bundle, None)?;
    Ok((bundle, cost, st.analysis.clone()))
}

#[tauri::command]
fn export_preset_cmd(
    target: Option<AnalysisTarget>,
    req: PresetRequest,
    next_to_file: bool,
    custom_path: Option<String>,
    overwrite: bool,
    state: State<'_, Mutex<AppState>>,
) -> Result<ActionOutcomeDto, String> {
    let st = state.lock().map_err(|_| "State lock poisoned")?;
    let bundle = st.checked_preset(&req, target)?;
    let out_path = if let Some(p) = custom_path {
        let dest = PathBuf::from(p);
        check_destination(st.current_file.as_deref(), &dest)?;
        export_preset_json(&bundle.preset, &dest, overwrite).map_err(plates::preset_error)?;
        dest
    } else if next_to_file {
        let src = st
            .current_file
            .as_ref()
            .ok_or("Chưa mở file mô hình nào.")?;
        export_next_to_3mf(&bundle.preset, src, overwrite).map_err(plates::preset_error)?
    } else {
        return Err("Cần chọn đường dẫn lưu hoặc xuất cạnh file gốc.".to_string());
    };
    let _ = reveal_in_explorer(&out_path);
    Ok(ActionOutcomeDto {
        ok: true,
        message: format!("Đã xuất preset tới {}", out_path.display()),
        paths: vec![out_path.to_string_lossy().to_string()],
    })
}

#[tauri::command]
fn install_preset_cmd(
    target: Option<AnalysisTarget>,
    req: PresetRequest,
    include_filament: bool,
    overwrite: bool,
    confirmed_paths: Option<Vec<PathBuf>>,
    state: State<'_, Mutex<AppState>>,
) -> Result<ActionOutcomeDto, String> {
    let st = state.lock().map_err(|_| "State lock poisoned")?;
    if !st.env.installed {
        return Err("Không tìm thấy Creality Print 7.3 trên máy này.".to_string());
    }
    let bundle = st.checked_preset(&req, target)?;
    if let Some(t) = target {
        if !st.geometry.for_export(t.result_id)?.plates.is_empty() {
            if include_filament {
                return Err("Chỉ cài preset quy trình cho bàn in đã chọn.".into());
            }
            plates::check_parent(&bundle, &st.env)?;
        }
    }
    let filament = include_filament.then(|| {
        generate_companion_filament_preset(req.material, &req.printer, &req.nozzle, &st.env)
    });
    let approved = confirmed_paths.filter(|_| overwrite).unwrap_or_default();
    let report = install_confirmed(
        &bundle.preset,
        filament.as_ref().map(|f| &f.preset),
        &st.env,
        &approved,
    )?;
    let paths: Vec<String> = report
        .written_json_paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    Ok(ActionOutcomeDto {
        ok: true,
        message: format!(
            "Đã ghi preset “{}”. Mở lại Creality Print {}, đăng nhập rồi vào Prepare → Process để chọn preset này.",
            bundle.effective.preset_name, st.env.version_label
        ),
        paths,
    })
}

#[tauri::command]
async fn invalidate_split_cmd(request_id: u64, state: State<'_, Mutex<AppState>>) -> Result<(), String> {
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    // A delayed invalidation can safely be ignored if a newer request has already arrived.
    let _ = st.geometry.invalidate(request_id);
    Ok(())
}

#[tauri::command]
async fn split_model_cmd(
    model_id: u64,
    request_id: u64,
    params: SplitRequestDto,
    state: State<'_, Mutex<AppState>>,
) -> Result<SplitResponseDto, String> {
    let parts = {
        let mut st = state.lock().map_err(|_| "State lock poisoned")?;
        st.geometry.start_split(model_id, request_id)?;
        if st.parts.is_empty() {
            return Err("Chưa có mô hình nào để cắt khớp.".to_string());
        }
        st.parts.clone()
    };

    let arranged = params.arrange_plate;
    let (split_out, report_dto, preview_parts, joints) =
        tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
            let mut bmin = Vec3::splat(f32::INFINITY);
            let mut bmax = Vec3::splat(f32::NEG_INFINITY);
            for p in &parts {
                if let Some((lo, hi)) = p.mesh.bbox() {
                    bmin = bmin.min(lo);
                    bmax = bmax.max(hi);
                }
            }
            let mode = if params.mode == "manual_z" {
                let cx = 0.5 * (bmin.x + bmax.x);
                let cy = 0.5 * (bmin.y + bmax.y);
                let cz = bmin.z + params.z_mm;
                SplitMode::ManualPlane {
                    origin: Vec3::new(cx, cy, cz),
                    normal: Vec3::Z,
                }
            } else {
                SplitMode::Auto
            };
            let joint = joint_from_str(&params.joint);
            let sp = SplitParams {
                mode,
                joint,
                radial_clear: params.radial_clear,
                axial_clear: params.axial_clear,
                chamfer: params.chamfer,
                min_wall: params.min_wall,
                arrange_plate: params.arrange_plate,
                ..SplitParams::default()
            };
            let (out_parts, reports) = split_parts(&parts, &sp)?;
            let first_rep = reports
                .first()
                .ok_or("Không tạo được báo cáo cắt khớp.")?;
            let report_dto = split_report_to_dto(first_rep);
            let preview_parts = build_preview_parts(&out_parts);
            Ok((out_parts, report_dto, preview_parts, geometry::JointSummary::from_reports(&reports)))
        })
        .await
        .map_err(|e| format!("Split task error: {e}"))??;

    let part_count = split_out.len();
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    st.geometry.publish(model_id, request_id, SplitOutput { plates: vec![], parts: split_out, colors: None, surface: false, arranged, joints })?;

    Ok(SplitResponseDto {
        result_id: request_id,
        report: report_dto,
        part_count,
        preview_parts,
    })
}

#[tauri::command]
async fn suggest_cuts_cmd(
    surface: bool,
    model_id: u64,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<CutSpecDto>, String> {
    let parts = {
        let st = state.lock().map_err(|_| "State lock poisoned")?;
        st.geometry.check_model(model_id)?;
        st.parts.clone()
    };
    tauri::async_runtime::spawn_blocking(move || {
        if surface {
            return suggest_surface_seams(&parts).iter().map(CutSpecDto::from).collect();
        }
        suggest_cuts(&parts)
            .iter()
            .map(|c| CutSpecDto { joint: "square_auto".into(), allow_unjointed: true, ..CutSpecDto::from(c) })
            .collect()
    })
    .await
    .map_err(|e| format!("Suggest task error: {e}"))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)] // Keep named arguments compatible with the existing IPC payload.
async fn stroke_to_cut_cmd(
    intent: String,
    model_id: u64,
    points: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    view_dir: [f32; 3],
    closed_contour: Option<bool>,
    strokes: Option<Vec<Vec<[f32; 3]>>>,
    state: State<'_, Mutex<AppState>>,
) -> Result<CutSpecDto, String> {
    let parts = {
        let st = state.lock().map_err(|_| "State lock poisoned")?;
        st.geometry.check_model(model_id)?;
        st.parts.clone()
    };
    let cut = tauri::async_runtime::spawn_blocking(move || {
        let pts: Vec<Vec3> = points.into_iter().map(Vec3::from).collect();
        let nrm: Vec<Vec3> = normals.into_iter().map(Vec3::from).collect();
        let strokes: Vec<Vec<Vec3>> = strokes
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.into_iter().map(Vec3::from).collect())
            .collect();
        drawn_cut(&parts, &pts, &nrm, Vec3::from(view_dir), closed_contour, &intent, &strokes)
    }).await.map_err(|e| format!("Stroke task error: {e}"))??;
    state.lock().map_err(|_| "State lock poisoned")?.geometry.check_model(model_id)?;
    Ok(cut)
}

/// `strokes` are the separate gestures behind `pts`. Only completion uses them; the
/// exact loop and the legacy plane / patch / ring classifier still read `pts`.
fn drawn_cut(
    parts: &[PartMesh], pts: &[Vec3], normals: &[Vec3], view: Vec3,
    closed_contour: Option<bool>, intent: &str, strokes: &[Vec<Vec3>],
) -> Result<CutSpecDto, String> {
    let complete = || {
        // No separate gestures reported: the whole draft is one stroke.
        let single = [pts.to_vec()];
        let strokes = if strokes.iter().all(Vec::is_empty) { &single[..] } else { strokes };
        invora_print_studio::surface_seam_from_strokes(parts, strokes, view)
            .map(|s| CutSpecDto::from(&s))
            .map_err(|e| if e.starts_with("No safe seat") {
                format!("seam::joint:{e}")
            } else {
                format!("seam::loop:{e}")
            })
    };
    match intent {
        "complete" => return complete(),
        "exact" if closed_contour == Some(true) => {
            let seam = surface_seam_from_points(parts, pts).map_err(|e| format!("seam::loop:{e}"))?;
            return Ok(CutSpecDto::from(&seam));
        }
        "exact" => return Err("seam::loop:Open seam".into()),
        "auto" | "legacy" => (),
        _ => return Err("Unknown drawing tool".into()),
    }
    if intent == "auto" && strokes.iter().filter(|s| !s.is_empty()).count() > 1 {
        return complete();
    }
    let (spec, detected_closed) = cut_from_stroke_classified_parts(parts, pts, normals, view)?;
    let is_closed = closed_contour.unwrap_or(detected_closed);
    if intent == "auto" && !is_closed {
        return complete();
    }
    let mut dto = CutSpecDto::from(&spec);
    dto.joint = "square_auto".into();
    dto.closed_contour = is_closed;
    dto.stroke_kind = Some(if is_closed { "patch" } else { "ring" }.to_string());
    Ok(dto)
}

#[tauri::command]
async fn split_multi_cmd(
    model_id: u64,
    request_id: u64,
    cuts: Vec<CutSpecDto>,
    arrange_plate: bool,
    plate_options: Option<plates::PlateOptions>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Response, String> {
    let parts = {
        let mut st = state.lock().map_err(|_| "State lock poisoned")?;
        st.geometry.start_split(model_id, request_id)?;
        if st.parts.is_empty() {
            return Err("Chưa có mô hình nào để cắt khớp.".to_string());
        }
        st.parts.clone()
    };
    let (surface, items) = cut_items(cuts)?;
    let (packet, output) = tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
        let result = split_multi_ex(&parts, &items, arrange_plate && !surface, BED)?;
        let (dto, output) = geometry::prepare_with_options(result, surface, arrange_plate, request_id, plate_options)?;
        Ok((preview_packet(dto, |r| &mut r.preview_parts)?, output))
    })
    .await
    .map_err(|e| format!("Split task error: {e}"))??;
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    st.geometry.publish(model_id, request_id, output)?;
    Ok(Response::new(packet))
}

#[derive(Debug, Clone, Deserialize)]
pub struct ColorSplitRequestDto {
    pub joint: String,
    pub radial_clear: f32,
    pub axial_clear: f32,
    pub chamfer: f32,
    pub min_wall: f32,
    pub arrange_plate: bool,
    #[serde(default)]
    pub small_patch_policy: SmallPatchPolicy,
}

#[derive(Debug, Clone, Serialize)]
pub struct ColorSplitResponseDto {
    pub result_id: u64,
    pub part_count: usize,
    pub color_count: usize,
    pub merged_patch_count: usize,
    pub unjointed_patch_count: usize,
    pub all_watertight: bool,
    pub warnings: Vec<String>,
    pub reports: Vec<SplitReportDto>,
    pub preview_parts: Vec<PreviewPartDto>,
}

#[tauri::command]
async fn split_by_color_cmd(
    model_id: u64,
    request_id: u64,
    params: ColorSplitRequestDto,
    state: State<'_, Mutex<AppState>>,
) -> Result<ColorSplitResponseDto, String> {
    let model = {
        let mut st = state.lock().map_err(|_| "State lock poisoned")?;
        st.geometry.start_split(model_id, request_id)?;
        st.colored_model.clone().ok_or("Chưa có mô hình nào để tách màu.")?
    };
    let arranged = params.arrange_plate;
    let res = tauri::async_runtime::spawn_blocking(move || {
        let p = ColorSplitParams {
            joint: joint_from_str(&params.joint),
            radial_clear: params.radial_clear,
            axial_clear: params.axial_clear,
            chamfer: params.chamfer,
            min_wall: params.min_wall,
            arrange_plate: params.arrange_plate,
            small_patch_policy: params.small_patch_policy,
            ..ColorSplitParams::default()
        };
        split_by_color(&model, &p)
    })
    .await
    .map_err(|e| format!("Split task error: {e}"))??;

    let result = ColorSplitResponseDto {
        result_id: request_id,
        part_count: res.parts.len(),
        color_count: res.color_count,
        merged_patch_count: res.merged_patch_count,
        unjointed_patch_count: res.unjointed_patch_count,
        all_watertight: res.all_watertight,
        warnings: res.warnings,
        reports: res.reports.iter().map(split_report_to_dto).collect(),
        preview_parts: build_split_color_preview_parts(&res.parts),
    };
    let colors = res.parts.iter().map(|p| (p.color_id, p.color_hex.clone())).collect();
    let parts = res.parts.into_iter().map(|p| p.part).collect();
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    let joints = geometry::JointSummary::from_reports(&res.reports);
    st.geometry.publish(model_id, request_id, SplitOutput { plates: vec![], parts, colors: Some(colors), surface: false, arranged, joints })?;
    Ok(result)
}

/// Windows-safe file-name fragment for a part name.
fn sanitize_file_part(name: &str, i: usize) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    let s = s.trim_end_matches(['.', ' ']);
    if s.is_empty() { format!("part{i}") } else { s.to_string() }
}

/// Sanitized part name that is unique (case-insensitively) within `used`.
fn unique_part_stem(raw: &str, idx: usize, used: &mut std::collections::HashSet<String>) -> String {
    let base = sanitize_file_part(raw, idx);
    if used.insert(base.to_lowercase()) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}_{n}"))
        .find(|c| used.insert(c.to_lowercase()))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stems(names: &[&str]) -> Vec<String> {
        let mut used = std::collections::HashSet::new();
        names.iter().enumerate().map(|(i, n)| unique_part_stem(n, i, &mut used)).collect()
    }

    #[test]
    fn source_for_seam_picking_keeps_every_triangle_and_color() {
        let mut mesh = Mesh::default();
        for x in 0..=400 {
            for y in 0..=400 {
                let i = mesh.v.len() as u32;
                mesh.v.push(Vec3::new(x as f32, y as f32, 0.0));
                if x > 0 && y > 0 {
                    mesh.t.extend([[i-402, i-1, i], [i-402, i, i-401]]);
                }
            }
        }
        let mut colors = vec![0; mesh.t.len()];
        colors[0] = 1;
        let mut preview = build_colored_preview_parts(&LoadedModelColors {
            palette: vec![],
            parts: vec![invora_print_studio::ColoredPart {
                part: PartMesh { name: "grid".into(), mesh },
                default_color_id: 0, tri_colors: colors,
            }],
        });
        let p = preview.pop().unwrap();
        assert_eq!(p.positions.len(), 320_000 * 9);
        assert_eq!(p.vertex_colors.unwrap().len(), 320_000 * 9);
    }

    #[test]
    fn stale_outputs_never_replace_or_export_the_current_result() {
        let mut g = GeometryState::default();
        g.start_load(1).unwrap();
        g.finish_load(1).unwrap();
        g.start_split(1, 2).unwrap();
        g.start_split(1, 3).unwrap();
        let output = || SplitOutput { plates: vec![], parts: vec![PartMesh { name: "part".into(), mesh: Mesh::default() }], colors: None, surface: true, arranged: false, joints: Default::default() };
        g.publish(1, 3, output()).unwrap();
        assert!(g.publish(1, 2, output()).is_err());
        assert!(g.for_export(2).is_err());
        assert!(g.for_export(3).is_ok());
        g.invalidate(4).unwrap();
        assert!(g.for_export(3).is_err());
        assert!(g.start_split(1, 2).is_err());
        g.start_split(1, 5).unwrap();
        g.start_load(6).unwrap();
        assert!(g.start_split(1, 7).is_err());
        g.start_load(7).unwrap();
        assert!(g.finish_load(6).is_err());
        g.finish_load(7).unwrap();
        assert!(g.publish(1, 5, output()).is_err());
        assert!(g.start_split(1, 8).is_err());
        assert!(g.for_export(5).is_err());
    }

    #[test]
    fn packet_preserves_triangle_positions_normals_and_index_order() {
        let mesh = Mesh { v: vec![Vec3::ZERO, Vec3::X, Vec3::Y], t: vec![[2,0,1]] };
        let p = build_preview_parts(&[PartMesh { name: "Thân".into(), mesh }]);
        let bytes = preview_packet(p, |p| p).unwrap();
        let floats: Vec<_> = bytes[..72].as_chunks::<4>().0.iter().copied().map(f32::from_le_bytes).collect();
        assert_eq!(floats, [0.,1.,0., 0.,0.,0., 1.,0.,0., 0.,0.,1., 0.,0.,1., 0.,0.,1.]);
        let end = bytes.len() - 4;
        let len = u32::from_le_bytes(bytes[end..].try_into().unwrap()) as usize;
        assert_eq!(end - len, 72);
        let metadata: serde_json::Value = serde_json::from_slice(&bytes[72..end]).unwrap();
        assert_eq!(metadata[0][0]["name"], "Thân");
        assert_eq!(metadata[1], serde_json::json!([[9, 9, 0]]));
    }

    #[test]
    fn initial_file_requires_a_supported_existing_model_path() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(initial_file(None), None);
        assert_eq!(initial_file(Some(dir.to_path_buf())), None);
        assert_eq!(initial_file(Some(dir.join("Cargo.toml"))), None);
        assert_eq!(initial_file(Some(dir.join("missing.3mf"))), None);
        for ext in ["3mf", "StL", "OBJ"] {
            let file = std::env::temp_dir().join(format!("Invora mở {}.{ext}", std::process::id()));
            std::fs::File::create_new(&file).unwrap();
            let result = initial_file(Some(file.clone()));
            std::fs::remove_file(&file).unwrap();
            assert_eq!(result.as_deref(), file.to_str());
        }
    }

    #[test]
    fn part_stems_never_collide() {
        for names in [&["part", "PART_2", "part"][..], &["a&b <one>", ""][..]] {
            let s = stems(names);
            let lower: std::collections::HashSet<_> = s.iter().map(|x| x.to_lowercase()).collect();
            assert_eq!(lower.len(), s.len(), "{s:?}");
            assert!(s.iter().all(|x| !x.is_empty() && !x.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])));
        }
        assert_eq!(stems(&["part", "PART_2", "part"]), ["part", "PART_2", "part_3"]);
    }
}

#[tauri::command]
fn split_destinations_cmd(
    result_id: u64,
    out_path: Option<String>,
    plate_index: Option<usize>,
    state: State<'_, Mutex<AppState>>,
) -> Result<plates::Destinations, String> {
    let st = state.lock().map_err(|_| "State lock poisoned")?;
    let output = st.geometry.for_export(result_id)?;
    let source = st.current_file.as_deref();
    let launch = out_path.is_none();
    let dest = plates::destination(source, out_path);
    plates::destinations(
        output,
        source,
        &dest,
        plate_index.unwrap_or_default(),
        launch,
    )
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn export_split_cmd(
    result_id: u64,
    out_path: Option<String>,
    launch_solidcraft: bool,
    smooth: Option<bool>,
    plate_index: Option<usize>,
    overwrite: Option<bool>,
    confirmed_paths: Option<Vec<PathBuf>>,
    state: State<'_, Mutex<AppState>>,
) -> Result<ActionOutcomeDto, String> {
    let st = state.lock().map_err(|_| "State lock poisoned")?;
    let output = st.geometry.for_export(result_id)?;
    let source = st.current_file.as_deref();
    let dest = plates::destination(source, out_path);
    let confirmed = confirmed_paths
        .filter(|_| overwrite == Some(true))
        .unwrap_or_default();
    let paths = plates::save(
        output,
        source,
        &dest,
        plate_index.unwrap_or_default(),
        launch_solidcraft,
        smooth.unwrap_or(true),
        &confirmed,
    )?;
    drop(st);
    let first = &paths[0];
    let message = if launch_solidcraft {
        invora_print_studio::solidcraft::open_exported_3mf(first, true).message
    } else {
        let _ = reveal_in_explorer(first);
        format!("Đã xuất {} tệp: {}", paths.len(), first.display())
    };
    Ok(ActionOutcomeDto {
        ok: true,
        message,
        paths: paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
    })
}

#[tauri::command]
fn compute_cost_cmd(
    target: Option<AnalysisTarget>,
    req: PresetRequest,
    power: PowerSettings,
    price_override: Option<f64>,
    state: State<'_, Mutex<AppState>>,
) -> Result<CostBreakdown, String> {
    let st = state.lock().map_err(|_| "State lock poisoned")?;
    let bundle = st.preset_for(&req, target)?;
    st.preset_cost(&req, &power, price_override, &bundle, target)
}

#[tauri::command]
async fn run_slicer_cmd(
    model_id: u64,
    req: PresetRequest,
    power: PowerSettings,
    state: State<'_, Mutex<AppState>>,
) -> Result<(SlicerMetricsDto, CostBreakdown), String> {
    let (file, slicer, bundle, ticket) = {
        let mut st = state.lock().map_err(|_| "State lock poisoned")?;
        st.geometry.check_model(model_id)?;
        let file = st
            .current_file
            .clone()
            .ok_or("Chưa mở file mô hình nào.")?;
        let slicer = st
            .slicer_bin
            .clone()
            .ok_or("Không tìm thấy CLI slicer (OrcaSlicer / Bambu Studio / PrusaSlicer) trên máy.")?;
        let bundle = st.checked_preset(&req, None)?;
        let ticket = st.begin_slice(&req, &bundle);
        (file, slicer, bundle, ticket)
    };
    let (bundle, result) = tauri::async_runtime::spawn_blocking(move || {
        let result = slice_with_cli(&slicer, &file, &bundle, 60);
        (bundle, result)
    }).await.map_err(|e| format!("Slicer task error: {e}"))?;
    let metrics = result?;
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    let dto = SlicerMetricsDto::from(&metrics);
    st.finish_slice(ticket, metrics)?;
    let cost = st.preset_cost(&req, &power, None, &bundle, None)?;
    Ok((dto, cost))
}

/// Stores the user's manual weights/hours and shop-cost policy, then re-prices the current model.
#[tauri::command]
fn set_cost_inputs_cmd(
    model_id: u64,
    target: Option<AnalysisTarget>,
    req: PresetRequest,
    power: PowerSettings,
    overrides: CostOverrides,
    business: BusinessSettings,
    state: State<'_, Mutex<AppState>>,
) -> Result<CostBreakdown, String> {
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    st.geometry.check_model(model_id)?;
    st.set_cost_inputs(target, &req, &power, overrides, business)
}

impl AppState {
    fn set_cost_inputs(
        &mut self,
        target: Option<AnalysisTarget>,
        req: &PresetRequest,
        power: &PowerSettings,
        overrides: CostOverrides,
        business: BusinessSettings,
    ) -> Result<CostBreakdown, String> {
        // Validate the target and pricing policy before changing any shared state.
        let bundle = self.preset_for(req, target)?;
        if business.margin_pct + business.platform_fee_pct >= 100.0 {
            return Err("Tổng biên lợi nhuận và phí phải nhỏ hơn 100%.".into());
        }
        let business = business.sanitized();
        let shop = shop_settings(business);
        if shop_settings(self.business) != shop {
            shop.save().map_err(|e| format!("Không lưu được cài đặt chi phí: {e}"))?;
        }
        self.business = business;
        let key = quote_key(target, req.batch_qty);
        if overrides == CostOverrides::default() {
            self.cost_overrides.remove(&key);
        } else {
            self.cost_overrides.insert(key, overrides);
        }
        self.preset_cost(req, power, None, &bundle, target)
    }
}

/// Teaches the estimator from a finished print: the next estimate for this material and layer
/// height is scaled by actual/estimated grams and hours. Uses the raw estimate, never overrides.
#[tauri::command]
fn record_actual_cmd(
    model_id: u64,
    req: PresetRequest,
    power: PowerSettings,
    actual_g: f64,
    actual_hours: f64,
    state: State<'_, Mutex<AppState>>,
) -> Result<CostBreakdown, String> {
    if !(actual_g.is_finite() && actual_g > 0.0 && actual_hours.is_finite() && actual_hours > 0.0) {
        return Err("Khối lượng và thời gian thực tế phải lớn hơn 0.".into());
    }
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    st.geometry.check_model(model_id)?;
    let bundle = st.preset_for(&req, None)?;
    let est = bundle.cost_estimate.clone().unwrap_or_else(|| fallback_cost_estimate(&st.parts, &req));
    let mut calibration = st.calibration.clone();
    calibration.record_actual(
        req.material.process_class(),
        est.layer_height_mm,
        est.total_g,
        actual_g,
        est.total_print_hours,
        actual_hours,
    );
    calibration
        .save()
        .map_err(|e| format!("Không lưu được hiệu chỉnh: {e}"))?;
    st.calibration = calibration;
    st.preset_cost(&req, &power, None, &bundle, None)
}

#[tauri::command]
fn save_prices_cmd(
    prices: BTreeMap<String, f64>,
    state: State<'_, Mutex<AppState>>,
) -> Result<ActionOutcomeDto, String> {
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    st.prices.prices = prices;
    st.prices
        .save()
        .map_err(|e| format!("Không lưu được bảng giá: {e}"))?;
    Ok(ActionOutcomeDto {
        ok: true,
        message: "Đã lưu bảng giá nhựa vào %APPDATA%\\Invora\\prices.json".to_string(),
        paths: vec![],
    })
}

#[tauri::command]
fn reveal_path_cmd(path: String) -> Result<(), String> {
    reveal_in_explorer(Path::new(&path))
}

/// Records a fatal startup error in `%LOCALAPPDATA%\Invora\startup.log` and, on Windows,
/// shows a message box (the release build has no console under `windows_subsystem = "windows"`).
fn report_startup_error(msg: &str) {
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Invora");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("startup.log"), format!("{msg}\n"));
    eprintln!("[ERROR] {msg}");

    #[cfg(windows)]
    {
        extern "system" {
            fn MessageBoxW(hwnd: *mut core::ffi::c_void, text: *const u16, caption: *const u16, utype: u32) -> i32;
        }
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let text = wide(&format!("Không khởi động được Invora Print Studio.\n\n{msg}\n\nNhật ký: {}", dir.join("startup.log").display()));
        let caption = wide("Invora Print Studio");
        // MB_OK | MB_ICONERROR
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), 0x10) };
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(updater::Updater::new())
        .on_window_event(|window, event| {
            use tauri::Manager;
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.state::<updater::Updater>().restarting() {
                    api.prevent_close();
                }
            }
        })
        .manage(Mutex::new(AppState::default()))
        .invoke_handler(tauri::generate_handler![
            get_environment,
            get_initial_file,
            load_model,
            analyze_split_cmd,
            generate_preset_cmd,
            export_preset_cmd,
            install_preset_cmd,
            invalidate_split_cmd,
            split_model_cmd,
            suggest_cuts_cmd,
            stroke_to_cut_cmd,
            split_multi_cmd,
            split_by_color_cmd,
            split_destinations_cmd,
            export_split_cmd,
            compute_cost_cmd,
            run_slicer_cmd,
            save_prices_cmd,
            set_cost_inputs_cmd,
            record_actual_cmd,
            reveal_path_cmd,
            updater::open_update_page,
            updater::check_for_updates,
            updater::apply_update,
            updater::restart_update,
            updater::get_update_result,
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        report_startup_error(&format!("error while running Invora Print Studio: {e}"));
        std::process::exit(1);
    }
}
