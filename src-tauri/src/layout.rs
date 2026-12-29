//! Analyze exactly the geometry used by export without replacing the source model.
use super::{
    generate_process_preset, summarize_parts, AnalysisReport, AppState,
    CostBreakdown, GeneratedPresetBundle, MeshSummaryDto, PowerSettings, PresetRequest,
    SplitOutput,
};
use invora_print_studio::{analyzer::analyze_parts, preset::PresetNotice};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Deserialize)]
pub(super) struct AnalysisTarget {
    pub result_id: u64,
    pub analysis_id: u64,
    #[serde(default)]
    pub plate_index: usize,
}

#[derive(Serialize)]
pub(super) struct SplitAnalysisDto {
    pub result_id: u64,
    pub plate_index: usize,
    pub required_margin_mm: f32,
    pub analysis: AnalysisReport,
    pub mesh_summary: MeshSummaryDto,
    pub bundle: GeneratedPresetBundle,
    pub cost: CostBreakdown,
    pub arranged: bool,
    pub smooth: bool,
    pub joint_count: usize,
    pub min_wall_mm: Option<f32>,
    pub min_engagement_mm: Option<f32>,
    pub min_peg_diameter_mm: Option<f32>,
}

pub(super) struct AnalyzedOutput {
    pub analysis: AnalysisReport,
    pub mesh_summary: MeshSummaryDto,
    pub smooth: bool,
}

pub(super) fn analyze_plate(
    output: &SplitOutput,
    req: &PresetRequest,
    smooth: bool,
    plate_index: usize,
) -> Result<AnalyzedOutput, String> {
    let nozzle = req
        .nozzle
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n > 0.)
        .ok_or("Đường kính đầu phun không hợp lệ.")?;
    let all = output.export_parts(smooth);
    let parts = &all[output.plate_range(plate_index)?];
    let mut analysis = analyze_parts(
        parts,
        req.material.process_class(),
        nozzle,
        req.archetype_override,
    )?;
    if let Some(plate) = output.plates.get(plate_index) {
        quality_recommendations(&mut analysis, parts, nozzle, plate.neck_support);
    } else if output.joints.count > 0 {
        protect_joint_shell(&mut analysis, nozzle);
    }
    Ok(AnalyzedOutput {
        analysis,
        mesh_summary: summarize_parts(parts),
        smooth: smooth && !output.surface && !output.joints.square,
    })
}

/// A broad torso must not hide a slender arm's first-layer risk. Use the same
/// thresholds as the ordinary analyzer, but on each part's own height/contact.
/// These are recommendations: the preset generator still honors explicit edits.
pub(super) fn quality_recommendations(
    a: &mut AnalysisReport,
    parts: &[invora_print_studio::PartMesh],
    nozzle: f64,
    neck_support: bool,
) {
    // An upright head rests on the peg tip; its collar needs support even on a mixed plate.
    if neck_support {
        let rec = &mut a.recommendations;
        rec.support_mode = "tree-organic".into();
        rec.support_critical_regions_only = false;
        rec.brim_mode = "strong".into();
        rec.brim_width_mm = rec.brim_width_mm.max(8.);
    }
    for (part, &contact) in parts.iter().zip(&a.bed_contact_by_body_mm2) {
        let Some((lo, hi)) = part.mesh.bbox() else {
            continue;
        };
        let z = f64::from(hi.z - lo.z);
        let ratio = z / contact.sqrt().max(1.);
        let (mode, width) = if ratio >= 8. || (contact < 60. && z >= 25.) {
            ("strong", 8.)
        } else if ratio >= 2.2 || (contact < 150. && z >= 20.) {
            ("outer", if z < 120. { 5. } else { 6. })
        } else {
            continue;
        };
        let rec = &mut a.recommendations;
        if width >= rec.brim_width_mm {
            rec.brim_mode = mode.into();
            rec.brim_width_mm = width;
        }
    }
    protect_joint_shell(a, nozzle);
}

fn protect_joint_shell(a: &mut AnalysisReport, nozzle: f64) {
    // Aim for 1.6 mm of shell at joint roots; a narrow nozzle cannot usefully
    // add unlimited perimeters. Do not weaken an existing thicker recommendation.
    let loops = (1.6 / nozzle).ceil().clamp(3., 5.) as u32;
    let walls = &mut a.thin_features.recommended_wall_loops;
    *walls = (*walls).max(loops);
}

impl AppState {
    /// Generate, install and export all resolve the same validated basis.
    pub(super) fn preset_for(
        &self,
        req: &PresetRequest,
        target: Option<AnalysisTarget>,
    ) -> Result<GeneratedPresetBundle, String> {
        let Some(target) = target else {
            if self.analysis.is_some() && !self.same_analysis_basis(req) {
                return Err(super::geometry::STALE.into());
            }
            return generate_process_preset(req, self.analysis.as_ref(), &self.env);
        };
        let (analysis, output) = self.geometry.layout_for(target, req)?;
        let mut plate_req = req.clone();
        // A split can change the local archetype. Only the finish follows the source.
        plate_req.source_is_figure = self.analysis.as_ref().map(|source| {
            source.classification.archetype == invora_print_studio::Archetype::FigurineTrophy
        });
        if output.plates.len() > 1 {
            let base = req
                .preset_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some(name) = base {
                plate_req.preset_name = Some(format!("Ban {:02} - {name}", target.plate_index + 1));
            }
            plate_req
                .custom_overrides
                .retain(|k, _| !matches!(k.trim(), "name" | "print_settings_id"));
        }
        let mut bundle = if output.plates.is_empty() {
            // Fast may otherwise reduce a three-wall joint to two on wider nozzles.
            if output.joints.count > 0 && req.material.process_class() != "TPU" {
                plate_req.wall_loops_override.get_or_insert(analysis.thin_features.recommended_wall_loops.max(3));
            }
            generate_process_preset(&plate_req, Some(analysis), &self.env)?
        } else {
            invora_print_studio::preset::generate_plate_preset(&plate_req, analysis, &self.env)?
        };
        if output.plates.get(target.plate_index).is_some_and(|p| p.neck_support) {
            let notice = PresetNotice {
                code: "neck_support".into(), kind: "action".into(),
                en: "The head prints neck-down. Keep supports enabled and check the neck, chin and first layer in the slicer.".into(),
                vi: "Đầu in từ cổ lên. Bật support và kiểm tra vùng cổ, dưới cằm và lớp đầu tiên trong phần mềm cắt lớp.".into(),
            };
            if bundle.preset.get("enable_support").and_then(|v| v.as_str()) != Some("1") {
                bundle.validation.valid = false;
                bundle.validation.errors.push(notice.en.clone());
            }
            bundle.warnings.push(notice.en.clone());
            bundle.notices.push(notice);
        }
        let joints = output.plate_joints(target.plate_index);
        if output.surface {
            if let (Some(wall), Some(depth), Some(diameter)) =
                (joints.wall, joints.engagement, joints.diameter)
            {
                let notice = PresetNotice {
                    code: "joint_strength".into(), kind: "action".into(),
                    en: format!("{} joints: minimum wall {wall:.2} mm, engagement {depth:.2} mm, nominal peg base width {diameter:.2} mm (minima). Inspect layer direction and perimeters around the pegs in the slicer. Fit and strength need a test print.", joints.count),
                    vi: format!("{} khớp: thành mỏng nhất {wall:.2} mm, độ ăn khớp nhỏ nhất {depth:.2} mm, chiều rộng danh nghĩa nhỏ nhất tại gốc chốt {diameter:.2} mm. Kiểm tra hướng lớp và số vách quanh chốt khi cắt lớp. Cần in thử để kiểm tra độ khít và độ bền.", joints.count),
                };
                bundle.warnings.push(notice.en.clone());
                bundle.notices.push(notice);
            }
        }
        Ok(bundle)
    }

    pub(super) fn checked_preset(
        &self,
        req: &PresetRequest,
        target: Option<AnalysisTarget>,
    ) -> Result<GeneratedPresetBundle, String> {
        let bundle = self.preset_for(req, target)?;
        if !bundle.validation.valid {
            return Err(bundle.validation.errors.join("; "));
        }
        if let Some(target) = target {
            let output = self.geometry.for_export(target.result_id)?;
            if let Some(plate) = output.plates.get(target.plate_index) {
                if super::plates::required_margin(&bundle)? > plate.margin_mm + 0.001 {
                    return Err("PLATE_FIT: Brim exceeds reserved space".into());
                }
            }
        }
        Ok(bundle)
    }

    pub(super) fn preset_cost(
        &self,
        req: &PresetRequest,
        power: &PowerSettings,
        price: Option<f64>,
        bundle: &GeneratedPresetBundle,
        target: Option<AnalysisTarget>,
    ) -> Result<CostBreakdown, String> {
        if target.is_some() && bundle.cost_estimate.is_none() {
            return Err("Không thể ước tính chi phí cho các phần đã tách.".into());
        }
        Ok(self.cost_from(Some(bundle), req, power, price, target))
    }
}

pub(super) fn finish_analysis(
    st: &mut AppState,
    target: AnalysisTarget,
    req: &PresetRequest,
    power: &PowerSettings,
    mut data: AnalyzedOutput,
) -> Result<SplitAnalysisDto, String> {
    let stem = st
        .current_file
        .as_deref()
        .and_then(|p| p.file_stem())
        .and_then(|s| s.to_str())
        .unwrap_or("model");
    data.analysis.file = if st.geometry.for_export(target.result_id)?.plates.len() > 1 {
        format!("{stem}_split_ban-{:02}.3mf", target.plate_index + 1)
    } else {
        format!("{stem}_split.3mf")
    };
    st.geometry.finish_analysis(target, req, &data.analysis)?;
    let bundle = st.preset_for(req, Some(target))?;
    let cost = st.preset_cost(req, power, None, &bundle, Some(target))?;
    let output = st.geometry.for_export(target.result_id)?;
    let joints = output.plate_joints(target.plate_index);
    Ok(SplitAnalysisDto {
        result_id: target.result_id,
        plate_index: target.plate_index,
        required_margin_mm: super::plates::required_margin(&bundle)?,
        analysis: data.analysis,
        mesh_summary: data.mesh_summary,
        bundle,
        cost,
        arranged: output.arranged,
        smooth: data.smooth,
        joint_count: joints.count,
        min_wall_mm: joints.wall,
        min_engagement_mm: joints.engagement,
        min_peg_diameter_mm: joints.diameter,
    })
}
