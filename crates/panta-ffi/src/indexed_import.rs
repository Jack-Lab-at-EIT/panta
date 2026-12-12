//! 索引网格的原生数据、工程事务和结果显示快照映射。

use crate::{ProjectService, bridge};
use panta_core::project::{
    self, DecodedXmlGrid, GridDataset, ImportFormat, ProjectError, VtuAssociation, VtuCell,
    VtuField, VtuTopology,
};
use std::mem::size_of;

pub struct VtuDisplayInput(project::VtuDisplayInput);
pub struct VtuDisplay(project::ImportedVtuDisplay);

pub(super) fn indexed_import_prepare(
    source: project::NativeImportSource,
    backend: &bridge::FileExchangeBackend,
) -> Result<Box<project::PreparedIndexedImport>, ProjectError> {
    let prepared = match source.format() {
        ImportFormat::Vtu | ImportFormat::Vtp => {
            let data = decode_xml(backend, source.format(), source.bytes())?;
            source.prepare_xml_grid(xml_grid_dataset(data)?)
        }
        ImportFormat::Vtk => source.prepare_vtk(),
        ImportFormat::Pvd => source
            .prepare_pvd(|bytes| decoded_xml_grid(decode_xml(backend, ImportFormat::Vtu, bytes)?)),
        ImportFormat::Pvtu | ImportFormat::Pvtp => {
            source.prepare_parallel(|format, bytes, remaining_bytes| {
                decoded_xml_grid(decode_parallel_xml(
                    backend,
                    format,
                    bytes,
                    remaining_bytes,
                )?)
            })
        }
        _ => unreachable!("indexed import dispatch requires a grid format"),
    }?;
    Ok(Box::new(prepared))
}

fn decode_parallel_xml(
    backend: &bridge::FileExchangeBackend,
    format: ImportFormat,
    bytes: &[u8],
    remaining_bytes: usize,
) -> Result<bridge::GridImportData, ProjectError> {
    let remaining_bytes = u64::try_from(remaining_bytes).map_err(|_| {
        ProjectError::ImportParseFailed("parallel VTK payload budget is invalid".to_owned())
    })?;
    let point_bytes = payload_slot_bytes(size_of::<[f64; 3]>())?;
    let cell_bytes = payload_slot_bytes(size_of::<panta_mesh::IndexedCell>())?;
    let scalar_bytes = payload_slot_bytes(size_of::<Option<f64>>())?;
    match format {
        ImportFormat::Vtu => backend.decode_vtu_bounded(
            bytes,
            remaining_bytes,
            point_bytes,
            cell_bytes,
            scalar_bytes,
        ),
        ImportFormat::Vtp => backend.decode_vtp_bounded(
            bytes,
            remaining_bytes,
            point_bytes,
            cell_bytes,
            scalar_bytes,
        ),
        _ => unreachable!("parallel XML decoding requires a serial piece format"),
    }
    .map_err(|error| ProjectError::ImportParseFailed(error.what().to_owned()))
}

fn payload_slot_bytes(size: usize) -> Result<u64, ProjectError> {
    u64::try_from(size).map_err(|_| {
        ProjectError::ImportParseFailed("parallel VTK payload slot size is invalid".to_owned())
    })
}

fn decode_xml(
    backend: &bridge::FileExchangeBackend,
    format: ImportFormat,
    bytes: &[u8],
) -> Result<bridge::GridImportData, ProjectError> {
    match format {
        ImportFormat::Vtu => backend.decode_vtu(bytes),
        ImportFormat::Vtp => backend.decode_vtp(bytes),
        _ => unreachable!("XML grid decoding requires a serial piece format"),
    }
    .map_err(|error| ProjectError::ImportParseFailed(error.what().to_owned()))
}

fn decoded_xml_grid(mut data: bridge::GridImportData) -> Result<DecodedXmlGrid, ProjectError> {
    let point_ids = std::mem::take(&mut data.point_id_array);
    let cell_ids = std::mem::take(&mut data.cell_id_array);
    let skipped_arrays = data
        .skipped_arrays
        .iter()
        .map(|array| (association(array.point_data), array.name.clone()))
        .collect();
    Ok(DecodedXmlGrid {
        skipped_arrays,
        dataset: xml_grid_dataset(data)?,
        point_id_array: (!point_ids.is_empty()).then_some(point_ids),
        cell_id_array: (!cell_ids.is_empty()).then_some(cell_ids),
    })
}

pub(super) fn xml_grid_dataset(data: bridge::GridImportData) -> Result<GridDataset, ProjectError> {
    let (coordinates, rest) = data.coordinates.as_chunks::<3>();
    if !rest.is_empty() {
        return Err(ProjectError::ImportParseFailed(
            "invalid indexed grid point buffer".to_owned(),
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
    let mut dataset = GridDataset {
        topology: VtuTopology {
            points: coordinates.to_vec(),
            cells,
            labels: Vec::new(),
        },
        fields: Vec::new(),
        skipped_arrays: data
            .skipped_arrays
            .into_iter()
            .map(skipped_array_name)
            .collect(),
        millimetres_per_unit: data
            .has_coordinate_scale
            .then_some(data.coordinate_scale_mm),
        time: data.has_time.then_some(data.time),
    };
    for field in data.fields {
        dataset.add_scalar_field(VtuField {
            association: association(field.point_data),
            name: field.name,
            units: field.units,
            values: field
                .values
                .into_iter()
                .map(|value| (!value.is_nan()).then_some(value))
                .collect(),
        });
    }
    Ok(dataset)
}

fn association(point_data: bool) -> VtuAssociation {
    if point_data {
        VtuAssociation::Point
    } else {
        VtuAssociation::Cell
    }
}

fn skipped_array_name(array: bridge::GridSkippedArray) -> String {
    if array.name.is_empty() {
        "Unnamed array".to_owned()
    } else if array.integer_precision {
        format!("{} (integer precision)", array.name)
    } else {
        array.name
    }
}

pub(super) fn field_item(field: project::MeshResultField) -> bridge::VtuFieldItem {
    bridge::VtuFieldItem {
        name: field.name,
        units: field.units,
        point_data: field.association == VtuAssociation::Point,
    }
}

pub(super) fn project_service_vtu_times(service: &ProjectService, part: &str) -> Vec<f64> {
    service.service.imported_vtu_times(part)
}

pub(super) fn project_service_vtu_fields(
    service: &ProjectService,
    part: &str,
    frame: usize,
) -> Vec<bridge::VtuFieldItem> {
    service
        .service
        .imported_vtu_fields_at(part, frame)
        .into_iter()
        .map(field_item)
        .collect()
}

pub(super) fn project_service_vtu_display_input(
    service: &ProjectService,
    part: &str,
    frame: usize,
    field: usize,
) -> Result<Box<VtuDisplayInput>, ProjectError> {
    service
        .service
        .vtu_display_input_at(part, frame, field)
        .map(|input| Box::new(VtuDisplayInput(input)))
}

pub(super) fn prepare_vtu_display(
    input: Box<VtuDisplayInput>,
) -> Result<Box<VtuDisplay>, ProjectError> {
    input.0.read().map(|display| Box::new(VtuDisplay(display)))
}

pub(super) fn vtu_display_coordinates(display: &VtuDisplay) -> &[f64] {
    display.0.mesh().points.as_flattened()
}

pub(super) fn vtu_display_triangles(display: &VtuDisplay) -> &[u32] {
    display.0.mesh().triangles.as_flattened()
}

pub(super) fn vtu_display_values(display: &VtuDisplay) -> &[f64] {
    &display.0.values
}

pub(super) fn vtu_display_info(display: &VtuDisplay) -> bridge::VtuDisplayInfo {
    bridge::VtuDisplayInfo {
        range: display.0.range,
        revision: display.0.revision,
        cell_data: display.0.association == VtuAssociation::Cell,
    }
}
