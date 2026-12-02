//! 显示缓冲适配：服务线程只捕获共享快照，大型坐标展开由宿主后台调用。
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

/// 只访问拥有式不可变输入；不访问活跃工程服务，可以移交宿主工作线程。
#[expect(
    clippy::boxed_local,
    reason = "显示输入由 CXX Box 独占移交后台适配线程"
)]
pub(super) fn prepare_mesh_display(
    input: Box<MeshDisplayInput>,
) -> bridge::SurfaceMeshSnapshotResult {
    let result = input.mesh.and_then(|(mesh, revision)| {
        crate::mesh_coordinates(&mesh)
            .map(|coordinates| bridge::SurfaceMeshSnapshot {
                coordinates,
                revision,
            })
            .map_err(|detail| {
                crate::project_response::diagnostic(
                    "project.mesh_allocation_failed",
                    "resource",
                    detail,
                )
            })
    });
    result.into()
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
        let missing = prepare_mesh_display(project_service_mesh_display_input(&service, "part"));
        assert_eq!(missing.error.code, "project.no_project");
        assert_eq!(missing.error.category, "state");
        assert!(missing.value.coordinates.is_empty());
        crate::project_service_create(
            &mut service,
            fixture.root.display().to_string(),
            "Display".into(),
        )?;
        let source = fixture.root.join("part.stl");
        fs::write(&source, "vertex 0 0 0\nvertex 1 0 0\nvertex 0 2 0\n")?;
        let imported = crate::project_service_import_stl(
            &mut service,
            source.display().to_string(),
            "solid-3d".into(),
            "millimeters".into(),
            false,
        )?;
        let revision = crate::project_service_current(&service)?.revision;
        let captured = project_service_mesh_display_input(&service, &imported.id);
        crate::project_service_release_mesh_document(&mut service, &imported.id);
        let unloaded =
            prepare_mesh_display(project_service_mesh_display_input(&service, &imported.id));
        assert_eq!(unloaded.error.code, "project.mesh_not_resident");
        assert_eq!(unloaded.error.category, "state");
        assert_eq!(unloaded.error.detail, imported.id);
        assert!(unloaded.value.coordinates.is_empty());
        drop(service);
        let displayed = std::thread::spawn(move || prepare_mesh_display(captured))
            .join()
            .map_err(|_| "display worker panicked")?;
        assert!(
            displayed.error.code.is_empty(),
            "{}",
            displayed.error.detail
        );
        assert_eq!(displayed.value.revision, revision);
        assert_eq!(
            displayed.value.coordinates,
            [0., 0., 0., 1., 0., 0., 0., 2., 0.]
        );
        Ok(())
    }
}
