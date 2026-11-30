//! 实际四面体及边界三角形的 VTU 检查输出。
use crate::{TetMesh, TetSection};
use std::io::{self, Write};

pub struct VtuProvenance<'a> {
    pub mesh_revision: u64,
    pub source_sha256: &'a [u8; 32],
    pub boundary_group_face_ids: &'a [u32],
}

/// 由调用者提供已校验的工程网格。单元数组中 -1 表示该字段不适用于此类单元。
pub fn write_tet_vtu(
    writer: &mut impl Write,
    mesh: &TetMesh,
    provenance: &VtuProvenance<'_>,
) -> io::Result<()> {
    if mesh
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
    writeln!(writer, "</CellData>")?;
    write_points(writer, &mesh.nodes)?;
    writeln!(writer, "<Cells>")?;
    array(
        writer,
        "Int64",
        "connectivity",
        None,
        mesh.tets
            .iter()
            .flat_map(|tet| tet.nodes)
            .chain(mesh.boundary.iter().flat_map(|tri| tri.nodes)),
    )?;
    let volume_offsets = (1..=mesh.tets.len() as u64).map(|row| row * 4);
    let boundary_start = mesh.tets.len() as u64 * 4;
    let boundary_offsets = (1..=mesh.boundary.len() as u64).map(|row| boundary_start + row * 3);
    array(
        writer,
        "Int64",
        "offsets",
        None,
        volume_offsets.chain(boundary_offsets),
    )?;
    // VTK_TETRA = 10，VTK_TRIANGLE = 5。
    array(
        writer,
        "UInt8",
        "types",
        None,
        std::iter::repeat_n(10, mesh.tets.len()).chain(std::iter::repeat_n(5, mesh.boundary.len())),
    )?;
    writeln!(writer, "</Cells></Piece></UnstructuredGrid></VTKFile>")
}

/// 截面单元保留来源四面体编号与区域，所有点仍使用毫米坐标。
pub fn write_section_vtu(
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
    array(
        writer,
        "Int64",
        "connectivity",
        None,
        section.triangles.iter().flat_map(|triangle| triangle.nodes),
    )?;
    array(
        writer,
        "Int64",
        "offsets",
        None,
        (1..=count as u64).map(|row| row * 3),
    )?;
    array(
        writer,
        "UInt8",
        "types",
        None,
        std::iter::repeat_n(5, count),
    )?;
    writeln!(writer, "</Cells></Piece></UnstructuredGrid></VTKFile>")
}

fn begin_field_data(writer: &mut impl Write, provenance: &VtuProvenance<'_>) -> io::Result<()> {
    writeln!(writer, r#"<?xml version="1.0"?>"#)?;
    writeln!(
        writer,
        r#"<VTKFile type="UnstructuredGrid" version="1.0" byte_order="LittleEndian">"#
    )?;
    writeln!(writer, "<UnstructuredGrid><FieldData>")?;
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
    write!(
        writer,
        r#"<DataArray type="{kind}" Name="{name}" format="ascii""#
    )?;
    if let Some(tuples) = tuples {
        write!(writer, r#" NumberOfTuples="{tuples}""#)?;
    }
    writeln!(writer, ">")?;
    for value in values {
        writeln!(writer, "{value}")?;
    }
    writeln!(writer, "</DataArray>")
}
