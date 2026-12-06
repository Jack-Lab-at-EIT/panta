//! 工程浇口位置与当前体网格入口区域的交接。

use super::{FillMeshPlan, invalid, publish_metadata, read_metadata};
use crate::project::ProjectService;
use panta_mesh::{
    GatePatch, TetMesh, local_gate_candidates, map_circular_gate, map_local_gate,
    validate_cavity_connectivity,
};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

const GATE_FILE: &str = "gate.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateDefinition {
    pub center_mm: [f64; 3],
    pub normal: [f64; 3],
    /// COMPAT(task 146; remove-task 149): 既有工程使用直径重放圆形入口。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter_mm: Option<f64>,
    pub area_mm2: f64,
    pub generated: bool,
    source_digest: String,
    mapped_asset: Option<String>,
}

impl GateDefinition {
    fn maps_to(&self, asset: &str) -> bool {
        self.mapped_asset.as_deref() == Some(asset)
    }

    pub(super) fn matches_mesh(&self, project: &ProjectService, part: &str, asset: &str) -> bool {
        self.maps_to(asset)
            && source_digest(project, part).is_ok_and(|digest| self.source_digest == digest)
    }

    /// 调用方先用 `matches_mesh` 核对工程、零件与网格绑定。
    pub(super) fn patch(&self, mesh: &TetMesh) -> io::Result<GatePatch> {
        match self.diameter_mm {
            Some(diameter) => map_circular_gate(mesh, self.center_mm, diameter),
            None => map_local_gate(mesh, self.center_mm),
        }
        .map_err(invalid)
    }
}

pub(super) fn load_gate(directory: &Path) -> io::Result<Option<GateDefinition>> {
    let definition: GateDefinition = match read_metadata(&directory.join(GATE_FILE), 64 * 1024) {
        Ok(definition) => definition,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !valid_gate(definition.center_mm, definition.diameter_mm)
        || !definition.normal.iter().all(|value| value.is_finite())
        || !definition.area_mm2.is_finite()
        || definition.area_mm2 < 0.0
        || definition.mapped_asset.is_some() != (definition.area_mm2 > 0.0)
    {
        return Err(invalid("The saved gate is invalid."));
    }
    Ok(Some(definition))
}

pub fn save_gate(
    project: &ProjectService,
    part: &str,
    expected_asset: &str,
    center_mm: [f64; 3],
    diameter_mm: Option<f64>,
    generated: bool,
) -> io::Result<GateDefinition> {
    FillMeshPlan::require_solid_3d(project, part)?;
    if !valid_gate(center_mm, diameter_mm) {
        return Err(invalid("The injection location is invalid."));
    }
    let source_digest = source_digest(project, part)?;
    let directory = fill_directory(project, part)?;
    let binding = FillMeshPlan::for_part(project, part)?;
    let asset = binding.as_ref().map_or("", |state| state.asset.as_str());
    if asset != expected_asset {
        return Err(invalid(
            "The volume mesh binding changed. Select the injection location again.",
        ));
    }
    let mut definition = GateDefinition {
        center_mm,
        normal: [0.0; 3],
        diameter_mm,
        area_mm2: 0.0,
        generated,
        source_digest,
        mapped_asset: None,
    };
    if let Some(binding) = binding {
        let mesh = project
            .read_generated_volume_mesh(&binding.asset)
            .map_err(io::Error::other)?;
        let patch = definition.patch(&mesh)?;
        validate_cavity_connectivity(&mesh).map_err(invalid)?;
        definition.normal = patch.normal;
        definition.area_mm2 = patch.area_mm2;
        definition.mapped_asset = Some(binding.asset);
    }
    project.publish_project_sidecar(|| {
        if FillMeshPlan::for_part(project, part)?
            .as_ref()
            .map_or("", |state| state.asset.as_str())
            != expected_asset
        {
            return Err(invalid(
                "The volume mesh binding changed. Select the injection location again.",
            ));
        }
        publish_metadata(&directory.join(GATE_FILE), &definition)
    })?;
    Ok(definition)
}

pub fn find_gate_candidates(
    project: &ProjectService,
    part: &str,
    asset: &str,
) -> io::Result<Vec<GatePatch>> {
    FillMeshPlan::require_solid_3d(project, part)?;
    source_digest(project, part)?;
    if !FillMeshPlan::for_part(project, part)?.is_some_and(|state| state.asset == asset) {
        return Err(invalid(
            "Assign a Solid 3D volume mesh before generating gate candidates.",
        ));
    }
    let mesh = project
        .read_generated_volume_mesh(asset)
        .map_err(io::Error::other)?;
    let candidates = local_gate_candidates(&mesh, 3).map_err(invalid)?;
    if candidates.is_empty() {
        return Err(invalid("No valid gate candidates were found on the mesh."));
    }
    Ok(candidates)
}

fn valid_gate(center_mm: [f64; 3], diameter_mm: Option<f64>) -> bool {
    center_mm.iter().all(|value| value.is_finite())
        && diameter_mm.is_none_or(|diameter| diameter.is_finite() && diameter > 0.0)
}

fn source_digest(project: &ProjectService, part: &str) -> io::Result<String> {
    project
        .imports()
        .map_err(io::Error::other)?
        .into_iter()
        .find(|record| record.id == part)
        .and_then(|record| record.source_digest)
        .ok_or_else(|| invalid("The selected Solid 3D part has no source revision."))
}

pub(super) fn fill_directory(project: &ProjectService, part: &str) -> io::Result<PathBuf> {
    if !part.strip_prefix("import-").is_some_and(|suffix| {
        !suffix.is_empty() && suffix.bytes().all(|value| value.is_ascii_digit())
    }) {
        return Err(invalid("Invalid imported part ID."));
    }
    let path = project.current().map_err(io::Error::other)?.path;
    let root = path
        .parent()
        .ok_or_else(|| invalid("The project has no package directory."))?;
    Ok(root.join("runs").join("fill").join(part))
}
