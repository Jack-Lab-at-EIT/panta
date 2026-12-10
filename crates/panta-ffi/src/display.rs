//! 服务线程捕获共享表面快照，宿主可在后台借用其坐标。
use crate::{bridge, project::ProjectService};
use std::sync::Arc;

pub struct MeshDisplayInput {
    mesh: Result<(Arc<panta_mesh::SurfaceMesh>, u64), bridge::ProjectDiagnostic>,
}

pub(super) fn project_service_mesh_display_input(
    service: &ProjectService,
    import_id: &str,
) -> Box<MeshDisplayInput> {
    let mesh = (|| {
        let snapshot = service
            .service
            .current()
            .map_err(bridge::ProjectDiagnostic::from)?;
        let mesh = service
            .service
            .mesh_snapshot_for_import(import_id)
            .ok_or_else(|| {
                crate::project_response::diagnostic(
                    "project.mesh_not_resident",
                    "state",
                    import_id.into(),
                )
            })?;
        Ok((mesh, snapshot.revision))
    })();
    Box::new(MeshDisplayInput { mesh })
}

pub(super) fn mesh_display_coordinates(input: &MeshDisplayInput) -> &[f64] {
    input.mesh.as_ref().map_or(&[], |(mesh, _)| {
        mesh.triangles.as_flattened().as_flattened()
    })
}

pub(super) fn mesh_display_normals(input: &MeshDisplayInput) -> &[f32] {
    input.mesh.as_ref().map_or(&[], |(mesh, _)| {
        mesh.corner_normals.as_flattened().as_flattened()
    })
}

pub(super) fn mesh_display_revision(input: &MeshDisplayInput) -> u64 {
    input.mesh.as_ref().map_or(0, |(_, revision)| *revision)
}

pub(super) fn mesh_display_error(input: &MeshDisplayInput) -> bridge::ProjectDiagnostic {
    input.mesh.as_ref().err().cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn display_bridge_captured_input_survives_service_release_and_transfers_diagnostics()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = crate::temp_directory::Fixture::new()?;
        let mut service = crate::project_service_new();
        let missing = project_service_mesh_display_input(&service, "part");
        assert_eq!(mesh_display_error(&missing).code, "project.no_project");
        assert_eq!(mesh_display_error(&missing).category, "state");
        assert!(mesh_display_coordinates(&missing).is_empty());
        assert!(mesh_display_normals(&missing).is_empty());
        crate::project_response::create_test_project(
            &mut service,
            fixture.root.display().to_string(),
            "Display".into(),
        )?;
        let source = fixture.root.join("part.stl");
        fs::write(&source, "vertex 0 0 0\nvertex 1 0 0\nvertex 0 2 0\n")?;
        let imported = crate::project_response::import_test_stl(
            &mut service,
            source.display().to_string(),
            "millimeters".into(),
            false,
        )?;
        let revision = crate::project_service_current(&service)?.revision;
        let captured = project_service_mesh_display_input(&service, &imported.id);
        crate::project_service_release_mesh_document(&mut service, &imported.id);
        let unloaded = project_service_mesh_display_input(&service, &imported.id);
        let error = mesh_display_error(&unloaded);
        assert_eq!(error.code, "project.mesh_not_resident");
        assert_eq!(error.category, "state");
        assert_eq!(error.detail, imported.id);
        assert!(mesh_display_coordinates(&unloaded).is_empty());
        assert!(mesh_display_normals(&unloaded).is_empty());
        drop(service);
        std::thread::spawn(move || {
            assert!(mesh_display_error(&captured).code.is_empty());
            assert_eq!(mesh_display_revision(&captured), revision);
            assert!(mesh_display_normals(&captured).is_empty());
            assert_eq!(
                mesh_display_coordinates(&captured),
                [0., 0., 0., 1., 0., 0., 0., 2., 0.]
            );
        })
        .join()
        .map_err(|_| "display worker panicked")?;
        Ok(())
    }
}
