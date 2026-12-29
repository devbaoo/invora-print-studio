use super::plates::{self, PlateOptions, PrintPlate};
use super::{
    build_multi_preview_parts, split_report_to_dto, AnalysisReport, AnalysisTarget, ContourCut,
    CutSpec, CutSpecDto, MultiCutItem, MultiSplitResponseDto, MultiSplitResult, PartMesh,
    PresetRequest, PreviewPartDto, SplitReport, SurfaceSeam, Vec3,
};
use serde::Serialize;
use std::{borrow::Cow, path::Path, sync::Arc};

pub(super) const STALE: &str = "Mô hình hoặc thiết lập đã thay đổi. Vui lòng thử lại.";

#[derive(Default, Clone, Copy)]
pub(super) struct JointSummary {
    pub count: usize,
    pub square: bool,
    pub wall: Option<f32>,
    pub diameter: Option<f32>,
    pub engagement: Option<f32>,
}

impl JointSummary {
    pub fn from_reports(reports: &[SplitReport]) -> Self {
        Self::for_reports(reports.iter())
    }
    pub fn for_reports<'a>(reports: impl Iterator<Item = &'a SplitReport>) -> Self {
        let mut summary = Self::default();
        for r in reports.filter(|r| !r.joints.is_empty()) {
            summary.count += r.joints.len();
            summary.wall = Some(
                summary
                    .wall
                    .unwrap_or(f32::INFINITY)
                    .min(r.min_measured_wall_mm),
            );
            summary.engagement = Some(
                summary
                    .engagement
                    .unwrap_or(f32::INFINITY)
                    .min(r.interlock_depth_mm),
            );
            for j in &r.joints {
                summary.square |= j.kind.is_square();
                summary.diameter = Some(
                    summary
                        .diameter
                        .unwrap_or(f32::INFINITY)
                        .min(2. * j.radius_mm),
                );
            }
        }
        summary
    }
}

pub(super) struct SplitOutput {
    pub plates: Vec<PrintPlate>,
    pub arranged: bool,
    pub joints: JointSummary,
    pub parts: Vec<PartMesh>,
    pub colors: Option<Vec<(u16, String)>>,
    pub surface: bool,
}

// IDs are assigned at the UI event, not on worker completion. Late IPC must
// neither revive old geometry nor discard a more recent successful preview.
#[derive(Default)]
pub(super) struct GeometryState {
    revision: u64,
    load_id: u64,
    pub(super) model_id: u64,
    output: Option<Arc<SplitOutput>>,
    analysis_id: u64,
    plate_index: usize,
    layout: Option<(PresetRequest, AnalysisReport)>,
}

impl GeometryState {
    pub fn invalidate(&mut self, request_id: u64) -> Result<(), String> {
        if request_id <= self.revision {
            return Err(STALE.into());
        }
        self.revision = request_id;
        self.output = None;
        self.layout = None;
        self.analysis_id = 0;
        Ok(())
    }

    pub fn start_load(&mut self, request_id: u64) -> Result<(), String> {
        self.invalidate(request_id)?;
        self.load_id = request_id;
        Ok(())
    }

    pub fn finish_load(&mut self, request_id: u64) -> Result<(), String> {
        if request_id != self.load_id {
            return Err(STALE.into());
        }
        self.model_id = request_id;
        self.output = None;
        Ok(())
    }

    pub fn fail_load(&mut self, request_id: u64) {
        if self.load_id == request_id {
            self.load_id = self.model_id;
        }
    }

    pub fn check_model(&self, model_id: u64) -> Result<(), String> {
        if model_id == 0 || self.model_id != model_id || self.load_id != model_id {
            return Err(STALE.into());
        }
        Ok(())
    }

    pub fn start_split(&mut self, model_id: u64, request_id: u64) -> Result<(), String> {
        self.check_model(model_id)?;
        self.invalidate(request_id)
    }

    pub fn publish(
        &mut self,
        model_id: u64,
        request_id: u64,
        output: SplitOutput,
    ) -> Result<(), String> {
        self.check_model(model_id)?;
        if request_id != self.revision {
            return Err(STALE.into());
        }
        self.output = Some(Arc::new(output));
        Ok(())
    }

    pub fn begin_analysis(&mut self, target: AnalysisTarget) -> Result<Arc<SplitOutput>, String> {
        if target.analysis_id <= self.analysis_id {
            return Err(STALE.into());
        }
        let parts = Arc::clone(self.for_export(target.result_id)?);
        parts.plate_range(target.plate_index)?;
        self.plate_index = target.plate_index;
        self.analysis_id = target.analysis_id;
        self.layout = None;
        Ok(parts)
    }

    pub fn finish_analysis(
        &mut self,
        target: AnalysisTarget,
        req: &PresetRequest,
        analysis: &AnalysisReport,
    ) -> Result<(), String> {
        self.for_export(target.result_id)?;
        if self.analysis_id != target.analysis_id || self.plate_index != target.plate_index {
            return Err(STALE.into());
        }
        self.layout = Some((req.clone(), analysis.clone()));
        Ok(())
    }

    pub fn layout_for(
        &self,
        target: AnalysisTarget,
        req: &PresetRequest,
    ) -> Result<(&AnalysisReport, &SplitOutput), String> {
        let output = self.for_export(target.result_id)?;
        let (basis, analysis) = self.layout.as_ref().ok_or(STALE)?;
        if self.analysis_id != target.analysis_id
            || self.plate_index != target.plate_index
            || req.printer != basis.printer
            || req.nozzle != basis.nozzle
            || req.material != basis.material
            || req.archetype_override != basis.archetype_override
        {
            return Err(STALE.into());
        }
        Ok((analysis, output))
    }

    pub fn for_export(&self, result_id: u64) -> Result<&Arc<SplitOutput>, String> {
        if result_id != self.revision {
            return Err(STALE.into());
        }
        self.output
            .as_ref()
            .filter(|o| !o.parts.is_empty())
            .ok_or_else(|| "Hãy chạy Cắt mô hình trước khi xuất file.".into())
    }
}

impl SplitOutput {
    pub fn export_parts(&self, smooth: bool) -> Cow<'_, [PartMesh]> {
        if self.surface || self.joints.square || !smooth {
            return Cow::Borrowed(&self.parts);
        }
        let mut parts = self.parts.clone();
        for p in &mut parts {
            p.mesh.smooth_surface(4);
        }
        Cow::Owned(parts)
    }
}

pub(super) fn check_destination(source: Option<&Path>, dest: &Path) -> Result<(), String> {
    let Some(source) = source else { return Ok(()) };
    if dest.try_exists().map_err(|e| e.to_string())? {
        let src = source.canonicalize().map_err(|e| e.to_string())?;
        let dst = dest.canonicalize().map_err(|e| e.to_string())?;
        if src == dst
            || src.as_os_str().eq_ignore_ascii_case(dst.as_os_str())
            || same_file::is_same_file(&src, &dst).map_err(|e| e.to_string())?
        {
            return Err("Hãy chọn tên khác, không ghi đè lên mô hình gốc.".into());
        }
    }
    Ok(())
}

impl From<&SurfaceSeam> for CutSpecDto {
    fn from(seam: &SurfaceSeam) -> Self {
        Self {
            closed_contour: true,
            stroke: Some(seam.points.iter().map(Vec3::to_array).collect()),
            stroke_kind: Some("seam".into()),
            ..Self::from(&seam.spec)
        }
    }
}

pub(super) fn cut_items(mut cuts: Vec<CutSpecDto>) -> Result<(bool, Vec<MultiCutItem>), String> {
    cuts.retain(|c| c.enabled);
    if cuts.is_empty() {
        return Err("Chọn ít nhất một đường tách.".into());
    }
    let surface = cuts
        .iter()
        .any(|c| c.stroke_kind.as_deref() == Some("seam"));
    let mut items = Vec::with_capacity(cuts.len());
    for mut c in cuts {
        let points: Vec<_> = c
            .stroke
            .take()
            .unwrap_or_default()
            .into_iter()
            .map(Vec3::from)
            .collect();
        if surface {
            let local = c.stroke_kind.is_none() && !c.closed_contour && points.is_empty()
                && c.stroke_normals.as_ref().is_none_or(Vec::is_empty)
                && c.radius_mm.is_some_and(|r| r.is_finite() && r > 0.)
                && Vec3::from(c.origin).is_finite();
            let seam = c.stroke_kind.as_deref() == Some("seam") && c.closed_contour
                && (4..=128).contains(&points.len()) && points.iter().all(|p| p.is_finite());
            if !(local || seam) || c.allow_unjointed
                || Vec3::from(c.normal).try_normalize().is_none()
                || !matches!(c.joint.as_str(), "square_auto" | "square" | "keyed" | "tapered")
                || ![c.radial_clear, c.axial_clear, c.min_wall]
                    .iter()
                    .all(|x| x.is_finite() && *x > 0.)
                || !c.chamfer.is_finite()
                || c.chamfer < 0.
            {
                return Err(format!(
                    "seam:{}:{}:Invalid surface settings",
                    c.id,
                    if !(local || seam) {
                        "loop"
                    } else {
                        "joint"
                    }
                ));
            }
            items.push(if local {
                MultiCutItem::Plane { spec: c.into(), allow_unjointed: false }
            } else {
                MultiCutItem::Seam(SurfaceSeam { spec: c.into(), points })
            });
        } else if !matches!(c.stroke_kind.as_deref(), None | Some("ring" | "patch")) {
            return Err("Kiểu đường cắt không được hỗ trợ.".into());
        } else if c.closed_contour {
            if points.len() < 3 {
                return Err("Vòng kín cần ít nhất ba điểm.".into());
            }
            let normals = c
                .stroke_normals
                .take()
                .unwrap_or_default()
                .into_iter()
                .map(Vec3::from)
                .collect();
            items.push(MultiCutItem::Contour(ContourCut {
                spec: c.into(),
                points,
                normals,
            }));
        } else {
            items.push(MultiCutItem::Plane {
                allow_unjointed: c.allow_unjointed,
                spec: CutSpec::from(c),
            });
        }
    }
    Ok((surface, items))
}

pub(super) const BED: [f32; 3] = [260., 260., 255.];

#[cfg(test)]
pub(super) fn prepare_multi(
    result: MultiSplitResult,
    surface: bool,
    arrange_plate: bool,
    result_id: u64,
) -> Result<(MultiSplitResponseDto, SplitOutput), String> {
    prepare_with_options(result, surface, arrange_plate, result_id, None)
}

pub(super) fn prepare_with_options(
    mut result: MultiSplitResult,
    surface: bool,
    arrange_plate: bool,
    result_id: u64,
    options: Option<PlateOptions>,
) -> Result<(MultiSplitResponseDto, SplitOutput), String> {
    // Legacy cuts can return every original object with only a warning.
    // Never publish those unchanged objects as a successful split.
    if result.reports.is_empty() {
        return Err(format!("No cut succeeded: {}", result.warnings.join("; ")));
    }
    let joints = JointSummary::from_reports(&result.reports);
    if joints.square && (!result.all_watertight
        || result.reports.iter().any(|r| !r.watertight_a || !r.watertight_b || !r.min_wall_ok)
        || result.parts.iter().any(|p| !p.part.mesh.is_watertight())) {
        return Err("Square joints require watertight parts and safe walls".into());
    }
    let mut reports: Vec<_> = result.reports.iter().map(split_report_to_dto).collect();
    if surface {
        // In a rooted assembly tree each next part must have exactly one
        // joint to an already seated part. Either side may own the peg.
        let mut seated = vec![false; result.parts.len()];
        let valid_order = !seated.is_empty() && {
            seated[0] = true;
            result.assembly_order.iter().all(|&i| {
                if i >= seated.len() || seated[i] {
                    return false;
                }
                let contacts = result
                    .joint_pairs
                    .iter()
                    .filter(|pair| {
                        (pair.peg_part == i && seated.get(pair.socket_part) == Some(&true))
                            || (pair.socket_part == i && seated.get(pair.peg_part) == Some(&true))
                    })
                    .count();
                seated[i] = true;
                contacts == 1
            })
        };
        if !result.all_watertight
            || result.parts.len() != result.reports.len() + 1
            || result.joint_pairs.len() != reports.len()
            || result.assembly_order.len() != reports.len()
            || !valid_order
            || result
                .reports
                .iter()
                .any(|r| !r.min_wall_ok || r.joints.len() != 1)
        {
            return Err("Không thể xác nhận đủ cặp chốt và lỗ lắp.".into());
        }
        for (report, pair) in reports.iter_mut().zip(&result.joint_pairs) {
            report.socket_part = Some(pair.socket_part);
            report.peg_part = Some(pair.peg_part);
        }
    }
    // The inspector and viewport use the source frame, including for arranged exports.
    let preview_parts = build_multi_preview_parts(&result.parts, surface);
    let (metadata, plates) = if surface && arrange_plate {
        plates::arrange(&mut result, options.unwrap_or_default())?
    } else {
        (vec![], vec![])
    };
    let dto = MultiSplitResponseDto {
        plates: metadata,
        result_id,
        assembly_order: result.assembly_order,
        part_count: result.parts.len(),
        all_watertight: result.all_watertight,
        warnings: result.warnings,
        reports,
        preview_parts,
    };
    let parts = result.parts.into_iter().map(|p| p.part).collect();
    Ok((
        dto,
        SplitOutput {
            plates,
            arranged: arrange_plate,
            joints,
            parts,
            colors: None,
            surface,
        },
    ))
}

/// See previewPacket in the UI. Keep the floats aligned for zero-copy typed
/// arrays in the webview, and serialize only small metadata fields as JSON.
pub(super) fn preview_packet<T: Serialize>(
    mut result: T,
    parts: impl FnOnce(&mut T) -> &mut [PreviewPartDto],
) -> Result<Vec<u8>, String> {
    let parts = parts(&mut result);
    let mut sizes = Vec::with_capacity(parts.len());
    let mut bytes = Vec::new();
    for part in parts {
        let arrays = [
            std::mem::take(&mut part.positions),
            part.normals.take().unwrap_or_default(),
            part.vertex_colors.take().unwrap_or_default(),
        ];
        sizes.push(arrays.each_ref().map(Vec::len));
        for array in arrays {
            bytes.reserve(array.len() * 4);
            for value in array {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
    }
    let start = bytes.len();
    serde_json::to_writer(&mut bytes, &(result, sizes)).map_err(|e| e.to_string())?;
    let len = u32::try_from(bytes.len() - start).map_err(|_| "Preview metadata too large")?;
    bytes.extend_from_slice(&len.to_le_bytes());
    Ok(bytes)
}
