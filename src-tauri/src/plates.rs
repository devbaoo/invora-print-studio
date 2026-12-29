//! One checked, immutable print layout drives the viewport, analysis and disk output.
use super::{
    check_destination, geometry::JointSummary, unique_part_stem, CrealityEnv,
    GeneratedPresetBundle, Mesh, MultiSplitResult, PartMesh, SplitOutput, BED,
};
use invora_print_studio::{
    print_layout::{plan, Placement},
    write_3mf, write_3mf_colored, write_stl_binary,
};
use serde::{Deserialize, Serialize};
use std::{
    ops::Range,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

// Largest automatic outer brim is 8 mm. Reserve another 2 mm at its outside edge.
pub(super) const BASE_MARGIN: f32 = 10.;

#[derive(Default, Deserialize)]
pub(super) struct PlateOptions {
    #[serde(default)]
    pub margins: Vec<f32>,
    #[serde(default)]
    pub groups: Vec<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlateDto {
    pub placements: Vec<Placement>,
    pub margin_mm: f32,
}

pub(super) struct PrintPlate {
    pub neck_support: bool,
    pub range: Range<usize>,
    pub joints: JointSummary,
    pub margin_mm: f32,
}

/// Consume the source meshes only after the assembly preview has been captured.
/// Keeping a plate contiguous avoids cloning any vertex buffers during analysis.
pub(super) fn arrange(
    result: &mut MultiSplitResult,
    options: PlateOptions,
) -> Result<(Vec<PlateDto>, Vec<PrintPlate>), String> {
    let n = result.parts.len();
    let mut margins = options.margins;
    if margins.is_empty() {
        margins.resize(n, BASE_MARGIN);
    }
    if margins.len() != n
        || margins.iter().any(|&v| !v.is_finite() || v < BASE_MARGIN)
        || (!options.groups.is_empty() && options.groups.len() != n)
    {
        return Err("PLATE_FIT: Invalid allowances or preset groups".into());
    }
    let poses = plan(result, BED, &margins, &options.groups)?;
    let mut seen = vec![false; n];
    let mut order = Vec::with_capacity(n);
    let mut metadata = Vec::new();
    let mut plates = Vec::new();
    for mut placements in poses {
        if placements.is_empty() {
            return Err("Empty plate".into());
        }
        placements.sort_unstable_by_key(|p| p.part_index);
        let start = order.len();
        let mut margin = f32::INFINITY;
        let mut group = None;
        for p in &placements {
            let i = p.part_index;
            if i >= n || std::mem::replace(&mut seen[i], true) {
                return Err("Duplicate or unknown part".into());
            }
            let g = options.groups.get(i).copied().unwrap_or(0);
            if group.replace(g).is_some_and(|old| old != g) {
                return Err("Conflicting plate presets".into());
            }
            margin = margin.min(margins[i]);
            let mesh = &mut result.parts[i].part.mesh;
            p.apply(mesh);
            let (lo, hi) = mesh.bbox().ok_or("Missing placed geometry")?;
            if !lo.is_finite()
                || !hi.is_finite()
                || lo.z.abs() > 0.001
                || hi.z > BED[2] + 0.001
                || [0, 1]
                    .into_iter()
                    .any(|a| lo[a] < margins[i] - 0.001 || hi[a] > BED[a] - margins[i] + 0.001)
            {
                return Err(format!("PLATE_FIT: {}", result.parts[i].part.name));
            }
            order.push(i);
        }
        let ids = &order[start..];
        let joints = JointSummary::for_reports(
            result
                .joint_pairs
                .iter()
                .zip(&result.reports)
                .filter(|(pair, _)| ids.contains(&pair.peg_part) || ids.contains(&pair.socket_part))
                .map(|(_, r)| r),
        );
        plates.push(PrintPlate {
            neck_support: placements.iter().any(|p| p.reason == "neck"),
            range: start..order.len(),
            joints,
            margin_mm: margin,
        });
        metadata.push(PlateDto {
            placements,
            margin_mm: margin,
        });
    }
    if order.len() != n {
        return Err("Incomplete plate layout".into());
    }
    let mut parts: Vec<_> = result.parts.drain(..).map(Some).collect();
    for i in order {
        result
            .parts
            .push(parts[i].take().ok_or("Duplicate placement")?);
    }
    Ok((metadata, plates))
}

impl SplitOutput {
    pub fn plate_range(&self, index: usize) -> Result<Range<usize>, String> {
        if self.plates.is_empty() && index == 0 {
            return Ok(0..self.parts.len());
        }
        self.plates
            .get(index)
            .map(|p| p.range.clone())
            .ok_or_else(|| "Invalid print plate".into())
    }
    pub fn plate_joints(&self, index: usize) -> JointSummary {
        self.plates.get(index).map_or(self.joints, |p| p.joints)
    }
}

pub(super) fn required_margin(bundle: &GeneratedPresetBundle) -> Result<f32, String> {
    let setting = |name: &str| {
        bundle
            .preset
            .get(name)
            .and_then(|v| v.as_str().or_else(|| v.get(0)?.as_str()))
    };
    if setting("brim_type").unwrap_or(&bundle.effective.brim_type) == "no_brim" {
        return Ok(BASE_MARGIN);
    }
    let width = setting("brim_width")
        .map_or(Ok(bundle.effective.brim_width_mm), str::parse::<f64>)
        .map_err(|_| "PLATE_FIT: Invalid brim width")?;
    if !width.is_finite() || !(0.0..=260.).contains(&width) {
        return Err("PLATE_FIT: Invalid brim width".into());
    }
    Ok(BASE_MARGIN.max(width as f32 + 2.))
}

pub(super) fn preset_error(e: String) -> String {
    if e.contains("already exists") {
        format!("PRESET_EXISTS: {e}")
    } else {
        e
    }
}

/// A schema-valid preset can still name a non-existent parent on this machine.
pub(super) fn check_parent(
    bundle: &GeneratedPresetBundle,
    env: &CrealityEnv,
) -> Result<(), String> {
    let missing = "PLATE_FIT: Missing Creality base preset";
    let parent = &bundle.effective.inherits;
    if parent.contains(['/', '\\', ':'])
        || bundle.preset.get("inherits").and_then(|v| v.as_str()) != Some(parent.as_str())
    {
        return Err(missing.into());
    }
    let path = env
        .system_process_dir
        .as_ref()
        .ok_or(missing)?
        .join(format!("{parent}.json"));
    let text = std::fs::read_to_string(path).map_err(|_| missing)?;
    let base: serde_json::Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| missing)?;
    let layer = base["layer_height"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .or_else(|| base["layer_height"].as_f64());
    if base["name"].as_str() != Some(parent.as_str())
        || layer.is_none()
        || layer != bundle.effective.layer_height_mm.parse::<f64>().ok()
    {
        return Err(missing.into());
    }
    Ok(())
}

#[derive(Serialize)]
pub(super) struct Destinations {
    pub paths: Vec<PathBuf>,
    pub existing: Vec<PathBuf>,
}

pub(super) fn destination(source: Option<&Path>, out: Option<String>) -> PathBuf {
    if let Some(path) = out {
        let mut path = PathBuf::from(path);
        if path.extension().is_none() {
            path.set_extension("3mf");
        }
        return path;
    }
    source.map_or_else(
        || std::env::temp_dir().join("invora_split.3mf"),
        |src| {
            let stem = src.file_stem().unwrap_or_default().to_string_lossy();
            src.with_file_name(format!("{stem}_split.3mf"))
        },
    )
}

fn is_stl(dest: &Path) -> bool {
    dest.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("stl"))
}

pub(super) fn destinations(
    output: &SplitOutput,
    source: Option<&Path>,
    dest: &Path,
    index: usize,
    launch: bool,
) -> Result<Destinations, String> {
    let range = output.plate_range(index)?;
    let stem = dest
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("Missing file name")?;
    let mut paths = vec![dest.to_owned()];
    if is_stl(dest) && !launch {
        if range.len() > 1 {
            let mut used = std::collections::HashSet::new();
            for i in range {
                let name = unique_part_stem(&output.parts[i].name, i, &mut used);
                paths.push(dest.with_file_name(format!("{stem}_{name}.stl")));
            }
        }
    } else if !dest
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("3mf"))
    {
        return Err("Choose .3mf or .stl".into());
    } else if output.plates.len() > 1 {
        paths = (0..output.plates.len())
            .filter(|&i| !launch || i == index)
            .map(|i| dest.with_file_name(format!("{stem}_ban-{:02}.3mf", i + 1)))
            .collect();
    }
    let mut existing = vec![];
    for path in &paths {
        check_destination(source, path)?;
        if path
            .try_exists()
            .map_err(|e| format!("{}: {e}", path.display()))?
        {
            if !path.is_file() {
                return Err(format!("Not a file: {}", path.display()));
            }
            existing.push(path.clone());
        }
    }
    Ok(Destinations { paths, existing })
}

fn write_stl(parts: &[PartMesh], path: &Path) -> Result<(), String> {
    if let [one] = parts {
        return write_stl_binary(path, &one.mesh);
    }
    let mut all = Mesh::default();
    for p in parts {
        let off = all.v.len() as u32;
        all.v.extend_from_slice(&p.mesh.v);
        all.t.extend(p.mesh.t.iter().map(|t| t.map(|i| i + off)));
    }
    write_stl_binary(path, &all)
}

/// Stage *every* file beside its destination before publishing any. A failure
/// while writing the final plate must not silently truncate an earlier one.
pub(super) fn save(
    output: &SplitOutput,
    source: Option<&Path>,
    dest: &Path,
    index: usize,
    launch: bool,
    smooth: bool,
    confirmed: &[PathBuf],
) -> Result<Vec<PathBuf>, String> {
    let files = destinations(output, source, dest, index, launch)?;
    if let Some(p) = files.existing.iter().find(|p| !confirmed.contains(p)) {
        return Err(format!("File already exists: {}", p.display()));
    }
    let parts = output.export_parts(smooth);
    let mut staged = Vec::new();
    for (i, path) in files.paths.iter().enumerate() {
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let temp = NamedTempFile::new_in(dir)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .into_temp_path();
        let write = if is_stl(dest) {
            let selected = &parts[output.plate_range(index)?];
            if i == 0 {
                write_stl(selected, &temp)
            } else {
                write_stl_binary(&temp, &selected[i - 1].mesh)
            }
        } else {
            let bodies = &parts[output.plate_range(if launch { index } else { i })?];
            if let Some(colors) = output
                .colors
                .as_ref()
                .filter(|c| !launch && c.len() == bodies.len())
            {
                let refs: Vec<_> = bodies
                    .iter()
                    .zip(colors)
                    .map(|(p, (id, hex))| (p.name.as_str(), &p.mesh, *id, hex.as_str()))
                    .collect();
                write_3mf_colored(&temp, &refs)
            } else {
                let refs: Vec<_> = bodies.iter().map(|p| (p.name.as_str(), &p.mesh)).collect();
                write_3mf(&temp, &refs)
            }
        };
        write.map_err(|e| format!("{}: {e}", path.display()))?;
        staged.push(temp);
    }
    for (i, (path, temp)) in files.paths.iter().zip(staged).enumerate() {
        let commit = || -> Result<(), String> {
            check_destination(source, path)?;
            if confirmed.contains(path) {
                temp.persist(path)
            } else {
                temp.persist_noclobber(path)
            }
            .map_err(|e| e.to_string())
        };
        commit().map_err(|e| {
            format!(
                "{}: {e}. Đã lưu / Saved: {:?}",
                path.display(),
                &files.paths[..i]
            )
        })?;
    }
    Ok(files.paths)
}
