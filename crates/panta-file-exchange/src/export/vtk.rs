//! 通过 vtkio 写出可供旧版工具读取的 Legacy VTK 4.2 大端二进制网格。

use super::VtkOutput;
use crate::parser::grid::GridDataset;
use crate::parser::vtk::{LENGTH_SCALE, TIME_VALUE};
use panta_mesh::{FieldAssociation, IndexedCell, TetMesh};
use std::fmt::Write as _;
use std::io::{self, Write};
use vtkio::model::{
    Attribute, Attributes, ByteOrder, CellType, Cells, DataSet, FieldArray, IOBuffer,
    UnstructuredGridPiece, Version, VertexNumbers, Vtk,
};
use vtkio::writer::{BinaryWriter, WriteVtk};

pub(super) fn write(writer: &mut impl Write, output: VtkOutput<'_>) -> io::Result<()> {
    match output {
        VtkOutput::Indexed(dataset) => write_indexed(writer, dataset),
        VtkOutput::Tetrahedral(mesh, face_ids) => write_tetrahedral(writer, mesh, face_ids),
    }
}

fn write_indexed(writer: &mut impl Write, dataset: &GridDataset) -> io::Result<()> {
    dataset.validate().map_err(invalid)?;
    let units = dataset
        .millimetres_per_unit
        .ok_or_else(|| invalid("VTK length unit is required"))?;
    let mut attributes = Attributes::new();
    for (association, output) in [
        (FieldAssociation::Point, &mut attributes.point),
        (FieldAssociation::Cell, &mut attributes.cell),
    ] {
        let fields: Vec<_> = dataset
            .topology
            .labels
            .iter()
            .chain(&dataset.fields)
            .filter(|field| field.association == association)
            .map(|field| FieldArray {
                name: encoded_name(&field.name),
                elem: 1,
                data: field
                    .values
                    .iter()
                    .map(|value| value.unwrap_or(f64::NAN))
                    .collect(),
            })
            .collect();
        if !fields.is_empty() {
            output.push(Attribute::Field {
                name: "FieldData".to_owned(),
                data_array: fields,
            });
        }
    }
    let cells = dataset.topology.cells.iter().map(|cell| match cell {
        IndexedCell::Triangle(nodes) => (CellType::Triangle, nodes.as_slice()),
        IndexedCell::Tetrahedron(nodes) => (CellType::Tetra, nodes.as_slice()),
    });
    write_grid(
        writer,
        &dataset.topology.points,
        cells,
        attributes,
        units,
        dataset.time,
    )
}

fn write_tetrahedral(writer: &mut impl Write, mesh: &TetMesh, face_ids: &[u32]) -> io::Result<()> {
    let tets = mesh.tets.len();
    let triangles = mesh.boundary.len();
    let missing_boundary = std::iter::repeat_n(-1.0, triangles);
    let missing_volume = std::iter::repeat_n(-1.0, tets);
    let mut data_array = vec![
        FieldArray {
            name: "region_id".to_owned(),
            elem: 1,
            data: mesh
                .tets
                .iter()
                .map(|tet| f64::from(tet.region))
                .chain(missing_boundary)
                .collect(),
        },
        FieldArray {
            name: "boundary_group_id".to_owned(),
            elem: 1,
            data: missing_volume
                .clone()
                .chain(mesh.boundary.iter().map(|tri| f64::from(tri.group)))
                .collect(),
        },
    ];
    if !face_ids.is_empty() {
        let source_faces = mesh.boundary.iter().map(|tri| {
            face_ids
                .get(tri.group as usize)
                .copied()
                .map(f64::from)
                .ok_or_else(|| invalid("boundary triangle has no source face mapping"))
        });
        let values = missing_volume
            .map(Ok)
            .chain(source_faces)
            .collect::<io::Result<Vec<_>>>()?;
        data_array.push(FieldArray {
            name: "source_face_id".to_owned(),
            elem: 1,
            data: values.into(),
        });
    }
    let cells = mesh
        .tets
        .iter()
        .map(|tet| (CellType::Tetra, tet.nodes.as_slice()))
        .chain(
            mesh.boundary
                .iter()
                .map(|tri| (CellType::Triangle, tri.nodes.as_slice())),
        );
    let attributes = Attributes {
        point: Vec::new(),
        cell: vec![Attribute::Field {
            name: "FieldData".to_owned(),
            data_array,
        }],
    };
    write_grid(writer, &mesh.nodes, cells, attributes, 1.0, None)
}

fn write_grid<'a>(
    writer: &mut impl Write,
    points: &[[f64; 3]],
    cells: impl Iterator<Item = (CellType, &'a [u32])>,
    attributes: Attributes,
    units: f64,
    time: Option<f64>,
) -> io::Result<()> {
    if points.len() > i32::MAX as usize {
        return Err(invalid(
            "Legacy VTK 4.2 exceeds its signed 32-bit point limit",
        ));
    }
    let mut vertices = Vec::new();
    let mut types = Vec::new();
    for (kind, nodes) in cells {
        if vertices.len() + 1 + nodes.len() > i32::MAX as usize {
            return Err(invalid(
                "Legacy VTK 4.2 exceeds its signed 32-bit connectivity limit",
            ));
        }
        vertices.push(nodes.len() as u32);
        vertices.extend_from_slice(nodes);
        types.push(kind);
    }
    let field = |name: &str, value| FieldArray {
        name: name.to_owned(),
        elem: 1,
        data: IOBuffer::F64(vec![value]),
    };
    let mut metadata = vec![field(LENGTH_SCALE, units)];
    if let Some(time) = time {
        metadata.push(field(TIME_VALUE, time));
    }
    let mut prefix = BinaryWriter(Vec::new());
    prefix
        .write_vtk_be(document(DataSet::Field {
            name: "FieldData".to_owned(),
            data_array: metadata,
        }))
        .map_err(invalid)?;
    let field_start = prefix
        .0
        .split_inclusive(|&byte| byte == b'\n')
        .take(3)
        .map(<[u8]>::len)
        .sum::<usize>();
    let writer = DatasetFields {
        writer,
        fields: &prefix.0[field_start..],
        // vtkio 在 BINARY 和 DATASET 之间额外写一个空行。
        header_lines: 5,
    };
    BinaryWriter(writer)
        .write_vtk_be(document(DataSet::inline(UnstructuredGridPiece {
            points: points.iter().flatten().copied().collect(),
            cells: Cells {
                cell_verts: VertexNumbers::Legacy {
                    num_cells: types.len() as u32,
                    vertices,
                },
                types,
            },
            data: attributes,
        })))
        .map_err(invalid)?;
    Ok(())
}

fn document(data: DataSet) -> Vtk {
    Vtk {
        version: Version::new_legacy(4, 2),
        title: "Panta".to_owned(),
        byte_order: ByteOrder::BigEndian,
        data,
        file_path: None,
    }
}

struct DatasetFields<'a, W> {
    writer: &'a mut W,
    fields: &'a [u8],
    header_lines: usize,
}

impl<W: Write> Write for DatasetFields<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.header_lines > 0 {
            // vtkio 的网格模型没有全局 FIELD。将其单独编码后插入 DATASET 行之后。
            let mut header_end = None;
            for (index, &byte) in bytes.iter().enumerate() {
                if byte == b'\n' {
                    self.header_lines -= 1;
                    if self.header_lines == 0 {
                        header_end = Some(index + 1);
                        break;
                    }
                }
            }
            if let Some(end) = header_end {
                self.writer.write_all(&bytes[..end])?;
                self.writer.write_all(self.fields)?;
                self.writer.write_all(b"\n")?;
                self.writer.write_all(&bytes[end..])?;
                return Ok(bytes.len());
            }
        }
        self.writer.write_all(bytes)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

fn encoded_name(name: &str) -> String {
    let mut encoded = String::with_capacity(name.len());
    for (index, byte) in name.bytes().enumerate() {
        if !(b'!'..=b'~').contains(&byte)
            || matches!(byte, b'"' | b'%')
            || (index == 0 && name == "NULL_ARRAY")
        {
            let _ = write!(encoded, "%{byte:02X}");
        } else {
            encoded.push(char::from(byte));
        }
    }
    encoded
}

fn invalid(detail: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, detail.to_string())
}
