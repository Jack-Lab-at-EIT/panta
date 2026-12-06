//! 命令行宿主的工程网格适配，事务、质量和导出处置均由 core 执行。
use crate::{bridge, mesh::tet_mesh_from_data};
use panta_core::project::{self, ProjectCommand, ProjectError};
use panta_mesh::QualityDistribution;
use std::path::{self, Path};

pub(super) struct StepMeshProject {
    pub(crate) service: project::ProjectService,
}
pub(super) struct PreparedStepMesh(project::PreparedStepMesh);

pub(super) fn mesh_cli_open_project(path: &str) -> Result<Box<StepMeshProject>, ProjectError> {
    let path = path::absolute(path).map_err(|error| ProjectError::Io(error.to_string()))?;
    let mut service = crate::project::project_service_new();
    service.service.execute(ProjectCommand::Open { path })?;
    Ok(Box::new(StepMeshProject {
        service: service.service,
    }))
}

pub(super) fn step_mesh_prepare(
    service: &StepMeshProject,
    source: &str,
    size_mm: &str,
) -> Result<Box<PreparedStepMesh>, ProjectError> {
    let size_mm = size_mm.parse::<f64>().map_err(|_| {
        ProjectError::CommandInvalid("maximum mesh size must be a number in millimeters".to_owned())
    })?;
    service
        .service
        .prepare_step_mesh(Path::new(source), size_mm)
        .map(|request| Box::new(PreparedStepMesh(request)))
}

pub(super) fn prepared_step_mesh_source(request: &PreparedStepMesh) -> &[u8] {
    request.0.source()
}

pub(super) fn prepared_step_mesh_size(request: &PreparedStepMesh) -> f64 {
    request.0.max_length_mm()
}

#[expect(clippy::boxed_local, reason = "CXX opaque 生成请求由调用方独占移交")]
pub(super) fn step_mesh_commit(
    service: &mut StepMeshProject,
    request: Box<PreparedStepMesh>,
    data: bridge::TetMeshData,
    source_face_count: u32,
    face_ids: Vec<u32>,
) -> Result<String, ProjectError> {
    let mesh = tet_mesh_from_data(data).map_err(ProjectError::CommandInvalid)?;
    let record =
        service
            .service
            .commit_step_mesh(request.0, mesh, source_face_count, face_ids, || false)?;
    Ok(record.id)
}

pub(super) fn step_mesh_list(service: &StepMeshProject) -> Result<String, ProjectError> {
    let records = service.service.generated_step_meshes()?;
    let mut lines = vec!["asset_id\trevision\tsource_sha256".to_owned()];
    lines.extend(records.iter().map(|record| {
        format!(
            "{}\t{}\t{}",
            record.id, record.revision, record.source_digest
        )
    }));
    Ok(lines.join("\n"))
}

pub(super) fn step_mesh_quality(
    service: &StepMeshProject,
    asset_id: &str,
) -> Result<String, ProjectError> {
    let (quality, volume, count) = service.service.generated_step_mesh_quality(asset_id)?;
    let distribution = |name, data: QualityDistribution| {
        format!(
            "{name} min={} p05={} p50={} p95={} max={}",
            data.min, data.p05, data.p50, data.p95, data.max
        )
    };
    Ok(format!(
        "mesh_asset={asset_id}\ntetrahedra={count}\nvolume_mm3={volume}\nworst_dihedral_element={}\nworst_radius_ratio_element={}\n{}\n{}",
        quality.worst_dihedral_element,
        quality.worst_radius_ratio_element,
        distribution("min_dihedral_deg", quality.min_dihedral_degrees),
        distribution("radius_ratio", quality.radius_ratio),
    ))
}

pub(super) fn step_mesh_export_vtu(
    service: &StepMeshProject,
    asset_id: &str,
    output: &str,
) -> Result<(), ProjectError> {
    service
        .service
        .export_generated_step_mesh_vtu(asset_id, Path::new(output), || false)
}

pub(super) fn step_mesh_section_vtu(
    service: &StepMeshProject,
    asset_id: &str,
    plane: bridge::MeshSectionPlane,
    output: &str,
) -> Result<(), ProjectError> {
    service.service.export_generated_step_mesh_section_vtu(
        asset_id,
        [plane.normal_x, plane.normal_y, plane.normal_z],
        plane.fraction,
        Path::new(output),
        || false,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tetrahedron() -> bridge::TetMeshData {
        bridge::TetMeshData {
            nodes: vec![0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1.],
            tets: vec![0, 1, 2, 3],
            tet_regions: vec![0],
            boundary: vec![1, 2, 3, 0, 3, 2, 0, 1, 3, 0, 2, 1],
            boundary_groups: vec![0, 1, 2, 3],
            region_count: 1,
            boundary_group_count: 4,
        }
    }

    #[test]
    fn step_mesh_bridge_publishes_exports_and_preserves_committed_data_on_errors()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = crate::temp_directory::Fixture::new()?;
        let mut service = crate::project_service_new();
        let project = crate::project_response::create_test_project(
            &mut service,
            fixture.root.display().to_string(),
            "Step".into(),
        )?;
        let mut service = StepMeshProject {
            service: service.service,
        };
        let source = fixture.root.join("part.step");
        let source_bytes = include_bytes!("../../../tests/fixtures/geometry/box_mm.step");
        fs::write(&source, source_bytes)?;
        let source_path = source.display().to_string();
        assert!(step_mesh_prepare(&service, &source_path, "not-a-number").is_err());
        let request = step_mesh_prepare(&service, &source_path, "2.5")?;
        assert_eq!(prepared_step_mesh_source(&request), source_bytes);
        assert_eq!(prepared_step_mesh_size(&request), 2.5);
        // 宿主提供网格；这里验证桥接发布，不调用原生网格生成器。
        let asset = step_mesh_commit(&mut service, request, tetrahedron(), 4, vec![2, 1, 3, 0])?;
        let reopened = mesh_cli_open_project(&project.path)?;
        let listed = step_mesh_list(&reopened)?;
        assert!(listed.starts_with("asset_id\trevision\tsource_sha256\n"));
        assert!(listed.contains(&format!("{asset}\t")));
        let quality = step_mesh_quality(&reopened, &asset)?;
        assert!(quality.contains("tetrahedra=1\n"));
        let volume: f64 = quality
            .lines()
            .find_map(|line| line.strip_prefix("volume_mm3="))
            .ok_or("missing volume")?
            .parse()?;
        assert!((volume - 1. / 6.).abs() < 1e-12);
        assert!(quality.contains("min_dihedral_deg min="));
        assert!(quality.contains("radius_ratio min="));
        let manifest = fs::read(&project.path)?;
        let export = fixture.root.join("mesh.vtu");
        let export_path = export.display().to_string();
        step_mesh_export_vtu(&reopened, &asset, &export_path)?;
        let exported = fs::read(&export)?;
        assert!(String::from_utf8_lossy(&exported).contains("UnstructuredGrid"));
        let section = fixture.root.join("section.vtu");
        let section_path = section.display().to_string();
        step_mesh_section_vtu(
            &reopened,
            &asset,
            bridge::MeshSectionPlane {
                normal_x: 0.,
                normal_y: 0.,
                normal_z: 1.,
                fraction: 0.5,
            },
            &section_path,
        )?;
        let section_bytes = fs::read(&section)?;
        assert!(String::from_utf8_lossy(&section_bytes).contains("panta_section_fraction"));
        assert!(
            step_mesh_section_vtu(
                &reopened,
                &asset,
                bridge::MeshSectionPlane {
                    normal_x: 0.,
                    normal_y: 0.,
                    normal_z: 0.,
                    fraction: 0.5,
                },
                &section_path
            )
            .is_err()
        );
        assert_eq!(fs::read(&section)?, section_bytes);
        assert!(step_mesh_export_vtu(&reopened, "missing", &export_path).is_err());
        assert_eq!(fs::read(&export)?, exported);
        let invalid = step_mesh_prepare(&service, &source_path, "1")?;
        let mut malformed = tetrahedron();
        malformed.nodes.pop();
        assert!(step_mesh_commit(&mut service, invalid, malformed, 4, vec![2, 1, 3, 0]).is_err());
        assert_eq!(step_mesh_list(&service)?, listed);
        assert_eq!(fs::read(&project.path)?, manifest);
        assert_eq!(
            fs::read_dir(
                Path::new(&project.path)
                    .parent()
                    .ok_or("missing project root")?
                    .join("assets/meshes")
            )?
            .count(),
            1
        );
        Ok(())
    }
}
