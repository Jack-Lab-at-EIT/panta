//! VTU 的原生读取参数、工程事务和结果显示快照映射。

use crate::{ProjectService, bridge, mesh, step_import::NativeImportSource};
use panta_core::project::{
    self, ProjectError, VtuAssociation, VtuCell, VtuDataset, VtuField, VtuTopology,
};

pub struct PreparedVtuImport(project::PreparedVtuImport);

#[expect(clippy::boxed_local, reason = "CXX opaque 来源快照由调用方独占移交")]
pub(super) fn vtu_import_prepare(
    source: Box<NativeImportSource>,
    data: bridge::VtuImportData,
) -> Result<Box<PreparedVtuImport>, ProjectError> {
    let (coordinates, rest) = data.coordinates.as_chunks::<3>();
    if !rest.is_empty() {
        return Err(ProjectError::ImportParseFailed(
            "invalid VTU point buffer".to_owned(),
        ));
    }
    let cells = data
        .cells
        .into_iter()
        .map(|cell| {
            let [a, b, c, d] = cell.nodes;
            if cell.tetrahedron {
                VtuCell::Tetrahedron([a, b, c, d])
            } else {
                VtuCell::Triangle([a, b, c])
            }
        })
        .collect();
    let (labels, fields) = data
        .fields
        .into_iter()
        .map(|field| VtuField {
            association: if field.point_data {
                VtuAssociation::Point
            } else {
                VtuAssociation::Cell
            },
            name: field.name,
            units: field.units,
            values: field
                .values
                .into_iter()
                .map(|value| (!value.is_nan()).then_some(value))
                .collect(),
        })
        .partition(|field| {
            field.association == VtuAssociation::Cell
                && matches!(
                    field.name.as_str(),
                    "region_id" | "boundary_group_id" | "source_face_id"
                )
        });
    source
        .0
        .prepare_vtu(VtuDataset {
            topology: VtuTopology {
                points: coordinates.to_vec(),
                cells,
                labels,
            },
            fields,
            skipped_arrays: data.skipped_arrays,
            millimetres_per_unit: data
                .has_coordinate_scale
                .then_some(data.coordinate_scale_mm),
            time: data.has_time.then_some(data.time),
        })
        .map(|preview| Box::new(PreparedVtuImport(preview)))
}

fn field_item(field: project::ImportedVtuField) -> bridge::VtuFieldItem {
    bridge::VtuFieldItem {
        name: field.name,
        units: field.units,
        point_data: field.association == VtuAssociation::Point,
    }
}

pub(super) fn vtu_import_preview(preview: &PreparedVtuImport) -> bridge::VtuImportPreview {
    let surface =
        project::StlImportPreview::from_summary(preview.0.name().to_owned(), preview.0.summary());
    bridge::VtuImportPreview {
        surface: crate::stl_import_preview(surface),
        tetrahedra: preview.0.tetrahedra() as u64,
        fields: preview.0.fields().map(field_item).collect(),
        skipped_arrays: preview.0.skipped_arrays().to_vec(),
        coordinate_scale_mm: preview.0.coordinate_scale_mm().unwrap_or_default(),
    }
}

pub(super) fn project_service_begin_vtu_import(
    service: &mut ProjectService,
    preview: Box<PreparedVtuImport>,
    show_import_log: bool,
    requested_scale: f64,
) -> bridge::StlPreviewRequestResult {
    service
        .service
        .begin_vtu_import(
            preview.0,
            show_import_log,
            (requested_scale != 0.0).then_some(requested_scale),
        )
        .into()
}

pub(super) fn project_service_vtu_fields(
    service: &ProjectService,
    part: &str,
) -> Vec<bridge::VtuFieldItem> {
    service
        .service
        .imported_vtu_fields(part)
        .into_iter()
        .map(field_item)
        .collect()
}

pub(super) fn project_service_vtu_display(
    project: &str,
    part: &str,
    field: usize,
) -> Result<bridge::ImportedVtuDisplay, ProjectError> {
    let service = crate::step_mesh::mesh_cli_open_project(project)?;
    let display = service.service.read_imported_vtu_display(part, field)?;
    Ok(bridge::ImportedVtuDisplay {
        coordinates: mesh::mesh_coordinates(&display.mesh).map_err(ProjectError::CommandInvalid)?,
        point_values: display.point_values,
        minimum: display.range[0],
        maximum: display.range[1],
        revision: display.revision,
    })
}
