//! Analyze exactly the geometry used by export without replacing the source model.
use super::{
    compute_cost_breakdown, generate_process_preset, summarize_parts, AnalysisReport, AppState,
    CostBreakdown, GeneratedPresetBundle, MeshSummaryDto, PowerSettings, PresetRequest,
    SplitOutput,
};
use invora_print_studio::{analyzer::analyze_parts, preset::PresetNotice};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Deserialize)]
pub(super) struct AnalysisTarget {
    pub result_id: u64,
    pub analysis_id: u64,
}

#[derive(Serialize)]
pub(super) struct SplitAnalysisDto {
    pub result_id: u64,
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

pub(super) fn analyze_output(
    output: &SplitOutput,
    req: &PresetRequest,
    smooth: bool,
) -> Result<AnalyzedOutput, String> {
    let nozzle = req
        .nozzle
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n > 0.)
        .ok_or("Đường kính đầu phun không hợp lệ.")?;
    let parts = output.export_parts(smooth);
    let analysis = analyze_parts(
        &parts,
        req.material.process_class(),
        nozzle,
        req.archetype_override,
    )?;
    Ok(AnalyzedOutput {
        analysis,
        mesh_summary: summarize_parts(&parts),
        smooth: smooth && !output.surface,
    })
}

impl AppState {
    /// Generate, install and export all resolve the same validated basis.
    pub(super) fn preset_for(
        &self,
        req: &PresetRequest,
        target: Option<AnalysisTarget>,
    ) -> Result<GeneratedPresetBundle, String> {
        let Some(target) = target else {
            return generate_process_preset(req, self.analysis.as_ref(), &self.env);
        };
        let (analysis, output) = self.geometry.layout_for(target, req)?;
        let mut bundle = generate_process_preset(req, Some(analysis), &self.env)?;
        let joints = output.joints;
        if output.surface {
            if let (Some(wall), Some(depth), Some(diameter)) =
                (joints.wall, joints.engagement, joints.diameter)
            {
                let notice = PresetNotice {
                    code: "joint_strength".into(), kind: "action".into(),
                    en: format!("{} joints: minimum wall {wall:.2} mm, engagement {depth:.2} mm, nominal peg base diameter {diameter:.2} mm (minima). Inspect layer direction and perimeters around the pegs in the slicer. Fit and strength need a test print.", joints.count),
                    vi: format!("{} khớp: thành mỏng nhất {wall:.2} mm, độ ăn khớp nhỏ nhất {depth:.2} mm, đường kính danh nghĩa nhỏ nhất tại gốc chốt {diameter:.2} mm. Kiểm tra hướng lớp và số vách quanh chốt khi cắt lớp. Cần in thử để kiểm tra độ khít và độ bền.", joints.count),
                };
                bundle.warnings.push(notice.en.clone());
                bundle.notices.push(notice);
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
        let estimate = match bundle.cost_estimate.as_ref() {
            Some(est) => est,
            None if target.is_none() => {
                return Ok(super::compute_current_cost(self, req, power, price))
            }
            None => return Err("Không thể ước tính chi phí cho các phần đã tách.".into()),
        };
        // The source 3MF's sliced weights and times are invalid for a new layout.
        let metrics = if target.is_some() {
            None
        } else {
            self.slicer_metrics.as_ref()
        };
        Ok(compute_cost_breakdown(
            estimate,
            req.material,
            price.or(req.price_per_kg_vnd),
            &self.prices,
            &self.calibration,
            metrics,
            power,
        ))
    }
}

pub(super) fn finish_analysis(
    st: &mut AppState,
    target: AnalysisTarget,
    req: &PresetRequest,
    power: &PowerSettings,
    mut data: AnalyzedOutput,
) -> Result<SplitAnalysisDto, String> {
    if let Some(stem) = st.current_file.as_deref().and_then(|p| p.file_stem()) {
        data.analysis.file = format!("{}_split.3mf", stem.to_string_lossy());
    }
    st.geometry.finish_analysis(target, req, &data.analysis)?;
    let bundle = st.preset_for(req, Some(target))?;
    let cost = st.preset_cost(req, power, None, &bundle, Some(target))?;
    let output = st.geometry.for_export(target.result_id)?;
    Ok(SplitAnalysisDto {
        result_id: target.result_id,
        analysis: data.analysis,
        mesh_summary: data.mesh_summary,
        bundle,
        cost,
        arranged: output.arranged,
        smooth: data.smooth,
        joint_count: output.joints.count,
        min_wall_mm: output.joints.wall,
        min_engagement_mm: output.joints.engagement,
        min_peg_diameter_mm: output.joints.diameter,
    })
}
