//! 命令行宿主的工程网格适配，事务、质量和导出处置均由 core 执行。
use crate::bridge;
use panta_core::project::{self, ProjectError};
use panta_mesh::QualityDistribution;
use std::path::Path;

pub(super) struct StepMeshProject {
    pub(crate) service: project::ProjectService,
}

pub(super) fn mesh_cli_open_project(path: &str) -> Result<Box<StepMeshProject>, ProjectError> {
    Ok(Box::new(StepMeshProject {
        service: crate::project::open_published_project(path)?,
    }))
}

pub(super) fn step_mesh_generate(
    service: &mut StepMeshProject,
    source: &str,
    size_mm: &str,
    boundary_threads: u32,
    volume_threads: u32,
) -> Result<String, ProjectError> {
    let size_mm = size_mm.parse::<f64>().map_err(|_| {
        ProjectError::CommandInvalid("maximum mesh size must be a number in millimeters".to_owned())
    })?;
    service
        .service
        .generate_step_mesh_with_threads(
            Path::new(source),
            size_mm,
            boundary_threads,
            volume_threads,
        )
        .map(|record| record.id)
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
    quality_threads: u32,
) -> Result<String, ProjectError> {
    let (quality, volume, count) = service
        .service
        .generated_step_mesh_quality_with_threads(asset_id, quality_threads)?;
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

    fn tetrahedron() -> panta_mesh::TetMesh {
        panta_mesh::TetMesh {
            nodes: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            tets: vec![panta_mesh::Tetrahedron {
                nodes: [0, 1, 2, 3],
                region: 0,
            }],
            boundary: [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]]
                .into_iter()
                .enumerate()
                .map(|(group, nodes)| panta_mesh::SurfaceTriangle {
                    nodes,
                    group: group as u32,
                })
                .collect(),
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
        assert!(step_mesh_generate(&mut service, &source_path, "not-a-number", 0, 0).is_err());
        let request = service.service.prepare_step_mesh(&source, 2.5)?;
        assert_eq!(request.source(), source_bytes);
        assert_eq!(request.max_length_mm(), 2.5);
        let asset = service
            .service
            .commit_step_mesh(request, tetrahedron(), 4, vec![2, 1, 3, 0], || false)?
            .id;
        let reopened = mesh_cli_open_project(&project.path)?;
        let listed = step_mesh_list(&reopened)?;
        assert!(listed.starts_with("asset_id\trevision\tsource_sha256\n"));
        assert!(listed.contains(&format!("{asset}\t")));
        let quality = step_mesh_quality(&reopened, &asset, 1)?;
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
        let invalid = service.service.prepare_step_mesh(&source, 1.)?;
        let mut malformed = tetrahedron();
        malformed.nodes.pop();
        assert!(
            service
                .service
                .commit_step_mesh(invalid, malformed, 4, vec![2, 1, 3, 0], || false)
                .is_err()
        );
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
