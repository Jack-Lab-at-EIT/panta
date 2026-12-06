//! 实际四面体及边界三角形的 VTU 检查输出。
use super::VtuOutput;
use crate::parser::grid::GridDataset;
use crate::parser::vtu::{VtuAssociation, VtuCell, VtuField};
use panta_mesh::{TetMesh, TetSection};
use std::fmt::NumBuffer;
use std::io::{self, Write};

pub struct VtuProvenance<'a> {
    pub mesh_revision: u64,
    pub source_sha256: &'a [u8; 32],
    pub boundary_group_face_ids: &'a [u32],
}

pub(super) fn write(writer: &mut impl Write, output: VtuOutput<'_>) -> io::Result<()> {
    match output {
        VtuOutput::Tetrahedral(mesh, provenance) => write_tet_vtu(writer, mesh, &provenance),
        VtuOutput::Section(section, provenance) => write_section_vtu(writer, section, &provenance),
        VtuOutput::Indexed(dataset, revision) => write_dataset_vtu(writer, dataset, revision),
    }
}

/// 由调用者提供已校验的工程网格。单元数组中 -1 表示该字段不适用于此类单元。
fn write_tet_vtu(
    writer: &mut impl Write,
    mesh: &TetMesh,
    provenance: &VtuProvenance<'_>,
) -> io::Result<()> {
    if !provenance.boundary_group_face_ids.is_empty()
        && mesh
            .boundary
            .iter()
            .any(|triangle| triangle.group as usize >= provenance.boundary_group_face_ids.len())
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "boundary triangle has no source face mapping",
        ));
    }
    let cells = mesh.tets.len() + mesh.boundary.len();
    begin_field_data(writer, provenance)?;
    begin_piece(writer, mesh.nodes.len(), cells)?;
    writeln!(writer, "<CellData>")?;
    let no_boundary = std::iter::repeat_n(-1, mesh.boundary.len());
    let no_volume = std::iter::repeat_n(-1, mesh.tets.len());
    array(
        writer,
        "Int64",
        "region_id",
        None,
        mesh.tets
            .iter()
            .map(|tet| i64::from(tet.region))
            .chain(no_boundary),
    )?;
    array(
        writer,
        "Int64",
        "boundary_group_id",
        None,
        no_volume
            .clone()
            .chain(mesh.boundary.iter().map(|tri| i64::from(tri.group))),
    )?;
    if !provenance.boundary_group_face_ids.is_empty() {
        array(
            writer,
            "Int64",
            "source_face_id",
            None,
            no_volume.chain(
                mesh.boundary
                    .iter()
                    .map(|tri| i64::from(provenance.boundary_group_face_ids[tri.group as usize])),
            ),
        )?;
    }
    writeln!(writer, "</CellData>")?;
    write_points(writer, &mesh.nodes)?;
    writeln!(writer, "<Cells>")?;
    unsigned_array(
        writer,
        "Int64",
        "connectivity",
        mesh.tets
            .iter()
            .flat_map(|tet| tet.nodes)
            .chain(mesh.boundary.iter().flat_map(|tri| tri.nodes)),
    )?;
    let volume_offsets = (1..=mesh.tets.len() as u64).map(|row| row * 4);
    let boundary_start = mesh.tets.len() as u64 * 4;
    let boundary_offsets = (1..=mesh.boundary.len() as u64).map(|row| boundary_start + row * 3);
    unsigned_array(
        writer,
        "Int64",
        "offsets",
        volume_offsets.chain(boundary_offsets),
    )?;
    // VTK_TETRA = 10，VTK_TRIANGLE = 5。
    unsigned_array(
        writer,
        "UInt8",
        "types",
        std::iter::repeat_n(10_u8, mesh.tets.len())
            .chain(std::iter::repeat_n(5_u8, mesh.boundary.len())),
    )?;
    writeln!(writer, "</Cells></Piece></UnstructuredGrid></VTKFile>")
}

/// 截面单元保留来源四面体编号与区域，所有点仍使用毫米坐标。
fn write_section_vtu(
    writer: &mut impl Write,
    section: &TetSection,
    provenance: &VtuProvenance<'_>,
) -> io::Result<()> {
    let count = section.triangles.len();
    begin_field_data(writer, provenance)?;
    array(
        writer,
        "Float64",
        "panta_section_normal",
        Some(3),
        section.normal,
    )?;
    array(
        writer,
        "Float64",
        "panta_section_fraction",
        Some(1),
        [section.fraction],
    )?;
    begin_piece(writer, section.points.len(), count)?;
    writeln!(writer, "<CellData>")?;
    array(
        writer,
        "UInt32",
        "region_id",
        None,
        section.triangles.iter().map(|triangle| triangle.region),
    )?;
    array(
        writer,
        "UInt64",
        "source_tetrahedron_id",
        None,
        section
            .triangles
            .iter()
            .map(|triangle| triangle.source_tetrahedron),
    )?;
    writeln!(writer, "</CellData>")?;
    write_points(writer, &section.points)?;
    writeln!(writer, "<Cells>")?;
    unsigned_array(
        writer,
        "Int64",
        "connectivity",
        section
            .triangles
            .iter()
            .flat_map(|triangle| triangle.nodes.map(|node| node as u64)),
    )?;
    unsigned_array(
        writer,
        "Int64",
        "offsets",
        (1..=count as u64).map(|row| row * 3),
    )?;
    unsigned_array(writer, "UInt8", "types", std::iter::repeat_n(5_u8, count))?;
    writeln!(writer, "</Cells></Piece></UnstructuredGrid></VTKFile>")
}

/// 保留已索引的原始 VTU 单元顺序，以及已验证的节点场、单元场和时间。
fn write_dataset_vtu(
    writer: &mut impl Write,
    dataset: &GridDataset,
    mesh_revision: u64,
) -> io::Result<()> {
    dataset
        .validate()
        .map_err(|detail| io::Error::new(io::ErrorKind::InvalidData, detail))?;
    let units = dataset.millimetres_per_unit.ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "VTU length unit is required")
    })?;
    start_grid(writer)?;
    array(
        writer,
        "UInt64",
        "panta_mesh_revision",
        Some(1),
        [mesh_revision],
    )?;
    array(writer, "Float64", "panta_mm_per_unit", Some(1), [units])?;
    if let Some(time) = dataset.time {
        array(writer, "Float64", "TimeValue", Some(1), [time])?;
    }
    let topology = &dataset.topology;
    begin_piece(writer, topology.points.len(), topology.cells.len())?;
    for (association, label) in [
        (VtuAssociation::Point, "PointData"),
        (VtuAssociation::Cell, "CellData"),
    ] {
        writeln!(writer, "<{label}>")?;
        for field in topology
            .labels
            .iter()
            .chain(&dataset.fields)
            .filter(|field| field.association == association)
        {
            write_field(writer, field)?;
        }
        writeln!(writer, "</{label}>")?;
    }
    write_points(writer, &topology.points)?;
    writeln!(writer, "<Cells>")?;
    unsigned_array(
        writer,
        "Int64",
        "connectivity",
        topology.cells.iter().flat_map(VtuCell::nodes).copied(),
    )?;
    unsigned_array(
        writer,
        "Int64",
        "offsets",
        topology.cells.iter().scan(0_u64, |offset, cell| {
            *offset += cell.nodes().len() as u64;
            Some(*offset)
        }),
    )?;
    unsigned_array(
        writer,
        "UInt8",
        "types",
        topology.cells.iter().map(|cell| match cell {
            VtuCell::Triangle(_) => 5_u8,
            VtuCell::Tetrahedron(_) => 10_u8,
        }),
    )?;
    writeln!(writer, "</Cells></Piece></UnstructuredGrid></VTKFile>")
}

fn write_field(writer: &mut impl Write, field: &VtuField) -> io::Result<()> {
    let name = escaped_xml(&field.name);
    writeln!(
        writer,
        r#"<DataArray type="Float64" Name="{name}" format="ascii">"#
    )?;
    for value in &field.values {
        writeln!(writer, "{}", value.unwrap_or(f64::NAN))?;
    }
    if !field.units.is_empty() {
        let units = escaped_xml(&field.units);
        writeln!(
            writer,
            r#"<InformationKey name="UNITS_LABEL" location="vtkDataArray">{units}</InformationKey>"#
        )?;
    }
    writeln!(writer, "</DataArray>")
}

fn escaped_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn start_grid(writer: &mut impl Write) -> io::Result<()> {
    writeln!(writer, r#"<?xml version="1.0"?>"#)?;
    writeln!(
        writer,
        r#"<VTKFile type="UnstructuredGrid" version="1.0" byte_order="LittleEndian">"#
    )?;
    writeln!(writer, "<UnstructuredGrid><FieldData>")
}

fn begin_field_data(writer: &mut impl Write, provenance: &VtuProvenance<'_>) -> io::Result<()> {
    start_grid(writer)?;
    array(
        writer,
        "UInt64",
        "panta_mesh_revision",
        Some(1),
        [provenance.mesh_revision],
    )?;
    array(writer, "Float64", "panta_mm_per_unit", Some(1), [1])?;
    array(
        writer,
        "UInt8",
        "panta_source_sha256",
        Some(32),
        provenance.source_sha256.iter().copied(),
    )
}

fn begin_piece(writer: &mut impl Write, points: usize, cells: usize) -> io::Result<()> {
    writeln!(writer, "</FieldData>")?;
    writeln!(
        writer,
        r#"<Piece NumberOfPoints="{points}" NumberOfCells="{cells}">"#
    )
}

fn write_points(writer: &mut impl Write, points: &[[f64; 3]]) -> io::Result<()> {
    writeln!(
        writer,
        r#"<Points><DataArray type="Float64" NumberOfComponents="3" format="ascii">"#
    )?;
    for [x, y, z] in points {
        writeln!(writer, "{x:e} {y:e} {z:e}")?;
    }
    writeln!(writer, "</DataArray></Points>")
}

fn array(
    writer: &mut impl Write,
    kind: &str,
    name: &str,
    tuples: Option<u32>,
    values: impl IntoIterator<Item = impl std::fmt::Display>,
) -> io::Result<()> {
    start_array(writer, kind, name, tuples)?;
    for value in values {
        writeln!(writer, "{value}")?;
    }
    writeln!(writer, "</DataArray>")
}

fn unsigned_array(
    writer: &mut impl Write,
    kind: &str,
    name: &str,
    values: impl IntoIterator<Item = impl Into<u64>>,
) -> io::Result<()> {
    start_array(writer, kind, name, None)?;
    // 单元索引占据大网格的主要整数输出，复用十进制缓冲以跳过通用格式化开销。
    let mut decimal = NumBuffer::new();
    for value in values {
        writer.write_all(value.into().format_into(&mut decimal).as_bytes())?;
        writer.write_all(b"\n")?;
    }
    writeln!(writer, "</DataArray>")
}

fn start_array(
    writer: &mut impl Write,
    kind: &str,
    name: &str,
    tuples: Option<u32>,
) -> io::Result<()> {
    write!(
        writer,
        r#"<DataArray type="{kind}" Name="{name}" format="ascii""#
    )?;
    if let Some(tuples) = tuples {
        write!(writer, r#" NumberOfTuples="{tuples}""#)?;
    }
    writeln!(writer, ">")
}
