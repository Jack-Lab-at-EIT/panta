//! 实际四面体及边界三角形的 VTU 检查输出。
use crate::TetMesh;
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
    )?;
    writeln!(writer, "</FieldData>")?;
    writeln!(
        writer,
        r#"<Piece NumberOfPoints="{}" NumberOfCells="{cells}">"#,
        mesh.nodes.len()
    )?;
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
    writeln!(
        writer,
        r#"<Points><DataArray type="Float64" NumberOfComponents="3" format="ascii">"#
    )?;
    for [x, y, z] in &mesh.nodes {
        writeln!(writer, "{x:e} {y:e} {z:e}")?;
    }
    writeln!(writer, "</DataArray></Points><Cells>")?;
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
