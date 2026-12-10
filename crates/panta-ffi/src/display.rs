//! 服务线程捕获共享表面快照，宿主可在后台借用其坐标和来源图层。
use crate::{bridge, project::ProjectService};
use panta_core::project::{GeometryLayer, ImportSurfaceDisplay};

pub struct MeshDisplayInput {
    mesh: Result<ImportSurfaceDisplay, bridge::ProjectDiagnostic>,
}

pub(super) fn project_service_mesh_display_input(
    service: &ProjectService,
    import_id: &str,
) -> Box<MeshDisplayInput> {
    let mesh = service
        .service
        .import_surface_display(import_id)
        .map_err(bridge::ProjectDiagnostic::from)
        .and_then(|mesh| {
            mesh.ok_or_else(|| {
                crate::project_response::diagnostic(
                    "project.mesh_not_resident",
                    "state",
                    import_id.into(),
                )
            })
        });
    Box::new(MeshDisplayInput { mesh })
}

pub(super) fn mesh_display_coordinates(input: &MeshDisplayInput) -> &[f64] {
    input.mesh.as_ref().map_or(&[], |display| {
        display.mesh.triangles.as_flattened().as_flattened()
    })
}

pub(super) fn mesh_display_normals(input: &MeshDisplayInput) -> &[f32] {
    input.mesh.as_ref().map_or(&[], |display| {
        display.mesh.corner_normals.as_flattened().as_flattened()
    })
}

pub(super) fn mesh_display_revision(input: &MeshDisplayInput) -> u64 {
    input
        .mesh
        .as_ref()
        .map_or(0, |display| display.project_revision)
}

pub(super) fn mesh_display_has_edges(input: &MeshDisplayInput) -> bool {
    input
        .mesh
        .as_ref()
        .is_ok_and(|display| display.mesh_edges_available)
}

fn mesh_display_layers(input: &MeshDisplayInput) -> &[GeometryLayer] {
    input.mesh.as_ref().map_or(&[], |display| &display.layers)
}

pub(super) fn mesh_display_layer_count(input: &MeshDisplayInput) -> usize {
    mesh_display_layers(input).len()
}

pub(super) fn mesh_display_layer_name(
    input: &MeshDisplayInput,
    layer: usize,
) -> Result<&str, &'static str> {
    mesh_display_layers(input)
        .get(layer)
        .map(|layer| layer.name.as_str())
        .ok_or("invalid mesh display layer index")
}

pub(super) fn mesh_display_layer_range_count(input: &MeshDisplayInput, layer: usize) -> usize {
    mesh_display_layers(input)
        .get(layer)
        .map_or(0, |layer| layer.ranges.len())
}

pub(super) fn mesh_display_layer_range(
    input: &MeshDisplayInput,
    layer: usize,
    range: usize,
) -> Result<bridge::TriangleRange, &'static str> {
    mesh_display_layers(input)
        .get(layer)
        .and_then(|layer| layer.ranges.get(range))
        .map(|range| bridge::TriangleRange {
            begin: range.begin,
            end: range.end,
        })
        .ok_or("invalid mesh display layer range index")
}

pub(super) fn mesh_display_error(input: &MeshDisplayInput) -> bridge::ProjectDiagnostic {
    input.mesh.as_ref().err().cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use panta_core::project::TriangleRange;
    use panta_mesh::SurfaceMesh;
    use std::fs;
    use std::sync::Arc;

    #[test]
    fn display_layer_access_borrows_names_and_reads_half_open_ranges() -> Result<(), &'static str> {
        let layers = Arc::<[_]>::from([GeometryLayer {
            name: "型腔".into(),
            ranges: vec![
                TriangleRange { begin: 2, end: 4 },
                TriangleRange { begin: 5, end: 8 },
            ],
        }]);
        let input = MeshDisplayInput {
            mesh: Ok(ImportSurfaceDisplay {
                mesh: Arc::new(SurfaceMesh::new(vec![[[0.0; 3]; 3]; 8])),
                layers: Arc::clone(&layers),
                project_revision: 1,
                mesh_edges_available: false,
            }),
        };
        assert_eq!(mesh_display_layer_count(&input), 1);
        let name = mesh_display_layer_name(&input, 0)?;
        assert_eq!(name, "型腔");
        assert!(std::ptr::eq(name, layers[0].name.as_str()));
        assert_eq!(mesh_display_layer_range_count(&input, 0), 2);
        for (index, expected) in [(2, 4), (5, 8)].into_iter().enumerate() {
            let range = mesh_display_layer_range(&input, 0, index)?;
            assert_eq!((range.begin, range.end), expected);
        }
        assert!(mesh_display_layer_name(&input, 1).is_err());
        assert!(mesh_display_layer_range(&input, 1, 0).is_err());
        assert!(mesh_display_layer_range(&input, 0, 2).is_err());
        Ok(())
    }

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
        assert_eq!(mesh_display_layer_count(&missing), 0);
        assert!(mesh_display_layer_name(&missing, 0).is_err());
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
            assert_eq!(mesh_display_layer_count(&captured), 0);
            assert!(mesh_display_has_edges(&captured));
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
