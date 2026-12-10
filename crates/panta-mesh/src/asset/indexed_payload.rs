//! v3 索引表面和保序的混合单元载荷。

use super::{
    INDEXED_KIND, MeshAssetError, SHADED_SURFACE_KIND, SURFACE_KIND, encode_payload,
    ensure_decompressed_eof, map_codec_error, read_exact, read_u32, read_u64,
};
use crate::{FieldAssociation, IndexedCell, IndexedMesh, ScalarField, SurfaceMesh};
use std::collections::HashMap;
use std::io::{Read, Write};

const MAX_NODE_COUNT: u64 = u32::MAX as u64 + 1;
const MISSING_BITS: u64 = 0x7ff8_0000_0000_0000;

pub(super) fn encode_surface_asset(
    mesh: &SurfaceMesh,
) -> Result<(Vec<u8>, String), MeshAssetError> {
    if mesh.triangles.is_empty() || !mesh.has_valid_corner_normals() {
        return Err(MeshAssetError::InvalidMesh);
    }
    let mut nodes = Vec::new();
    let mut triangles = reserved(mesh.triangles.len())?;
    let mut indices = HashMap::new();
    for triangle in &mesh.triangles {
        let mut connectivity = [0; 3];
        for (&point, index) in triangle.iter().zip(&mut connectivity) {
            if point.iter().any(|coordinate| !coordinate.is_finite()) {
                return Err(MeshAssetError::InvalidMesh);
            }
            let bits = point.map(f64::to_bits);
            if let Some(&existing) = indices.get(&bits) {
                *index = existing;
            } else {
                *index = u32::try_from(nodes.len()).map_err(|_| MeshAssetError::SizeOverflow)?;
                nodes
                    .try_reserve(1)
                    .map_err(|_| MeshAssetError::AllocationFailed)?;
                indices
                    .try_reserve(1)
                    .map_err(|_| MeshAssetError::AllocationFailed)?;
                nodes.push(point);
                indices.insert(bits, *index);
            }
        }
        triangles.push(connectivity);
    }
    drop(indices);
    encode_payload(
        if mesh.corner_normals.is_empty() {
            SURFACE_KIND
        } else {
            SHADED_SURFACE_KIND
        },
        |writer| {
            write_count(writer, nodes.len())?;
            write_count(writer, triangles.len())?;
            write_points(writer, &nodes)?;
            for triangle in &triangles {
                write_nodes(writer, triangle)?;
            }
            for normals in &mesh.corner_normals {
                for normal in normals {
                    for value in normal {
                        writer
                            .write_all(&value.to_le_bytes())
                            .map_err(map_codec_error)?;
                    }
                }
            }
            Ok(())
        },
    )
}

pub(super) fn decode_surface(
    reader: &mut dyn Read,
    maximum_decoded: u64,
) -> Result<SurfaceMesh, MeshAssetError> {
    decode_surface_payload(reader, maximum_decoded, false)
}

pub(super) fn decode_shaded_surface(
    reader: &mut dyn Read,
    maximum_decoded: u64,
) -> Result<SurfaceMesh, MeshAssetError> {
    decode_surface_payload(reader, maximum_decoded, true)
}

fn decode_surface_payload(
    reader: &mut dyn Read,
    maximum_decoded: u64,
    shaded: bool,
) -> Result<SurfaceMesh, MeshAssetError> {
    let node_count = read_node_count(reader)?;
    let triangle_count = read_count(reader)?;
    let triangle_bytes = if shaded { 48 } else { 12 };
    if triangle_count == 0
        || !fits_decoded(
            maximum_decoded,
            &[(node_count, 24), (triangle_count, triangle_bytes)],
        )
    {
        return Err(MeshAssetError::InvalidLength);
    }
    let nodes = read_points(reader, node_count)?;
    let mut triangles = reserved(triangle_count)?;
    for _ in 0..triangle_count {
        let mut points = [[0.0; 3]; 3];
        for (point, index) in points.iter_mut().zip(read_nodes::<3>(reader)?) {
            *point = *nodes
                .get(index as usize)
                .ok_or(MeshAssetError::InvalidMesh)?;
        }
        triangles.push(points);
    }
    let mut corner_normals = if shaded {
        reserved(triangle_count)?
    } else {
        Vec::new()
    };
    for _ in 0..if shaded { triangle_count } else { 0 } {
        let mut normals = [[0.0f32; 3]; 3];
        for normal in &mut normals {
            for value in normal {
                let mut bytes = [0; 4];
                read_exact(reader, &mut bytes)?;
                *value = f32::from_le_bytes(bytes);
            }
        }
        corner_normals.push(normals);
    }
    ensure_decompressed_eof(reader)?;
    let mesh = SurfaceMesh {
        triangles,
        corner_normals,
    };
    if !mesh.has_valid_corner_normals() {
        return Err(MeshAssetError::InvalidMesh);
    }
    Ok(mesh)
}

pub(super) fn encode_indexed_asset(
    mesh: &IndexedMesh,
) -> Result<(Vec<u8>, String), MeshAssetError> {
    if mesh.points.len() as u64 > MAX_NODE_COUNT {
        return Err(MeshAssetError::SizeOverflow);
    }
    mesh.validate().map_err(|_| MeshAssetError::InvalidMesh)?;
    let tet_count = mesh
        .cells
        .iter()
        .filter(|cell| matches!(cell, IndexedCell::Tetrahedron(_)))
        .count();
    encode_payload(INDEXED_KIND, |writer| {
        write_count(writer, mesh.points.len())?;
        write_count(writer, mesh.cells.len())?;
        write_count(writer, tet_count)?;
        write_u32_count(writer, mesh.labels.len())?;
        write_points(writer, &mesh.points)?;
        for cell in &mesh.cells {
            match cell {
                IndexedCell::Triangle(nodes) => {
                    writer.write_all(&[3]).map_err(map_codec_error)?;
                    write_nodes(writer, nodes)?;
                }
                IndexedCell::Tetrahedron(nodes) => {
                    writer.write_all(&[4]).map_err(map_codec_error)?;
                    write_nodes(writer, nodes)?;
                }
            }
        }
        for label in &mesh.labels {
            write_text(writer, &label.name)?;
            write_text(writer, &label.units)?;
            for value in &label.values {
                let bits = value.map_or(MISSING_BITS, f64::to_bits);
                writer
                    .write_all(&bits.to_le_bytes())
                    .map_err(map_codec_error)?;
            }
        }
        Ok(())
    })
}

pub(super) struct IndexedPayloadCounts {
    pub(super) node_count: usize,
    cell_count: usize,
    pub(super) tet_count: usize,
    label_count: usize,
}

impl IndexedPayloadCounts {
    pub(super) fn read(
        reader: &mut dyn Read,
        maximum_decoded: u64,
    ) -> Result<Self, MeshAssetError> {
        let node_count = read_node_count(reader)?;
        let cell_count = read_count(reader)?;
        let tet_count = read_count(reader)?;
        let label_count = read_u32(reader)? as usize;
        let triangle_count = cell_count
            .checked_sub(tet_count)
            .ok_or(MeshAssetError::InvalidLength)?;
        let label_bytes = cell_count
            .checked_mul(8)
            .and_then(|size| size.checked_add(8));
        if cell_count == 0
            || tet_count > 0 && node_count < 4
            || !label_bytes.is_some_and(|label_bytes| {
                fits_decoded(
                    maximum_decoded,
                    &[
                        (node_count, 24),
                        (triangle_count, 13),
                        (tet_count, 17),
                        (label_count, label_bytes),
                    ],
                )
            })
        {
            return Err(MeshAssetError::InvalidLength);
        }
        Ok(Self {
            node_count,
            cell_count,
            tet_count,
            label_count,
        })
    }
}

pub(super) fn decode_indexed(
    reader: &mut dyn Read,
    maximum_decoded: u64,
) -> Result<IndexedMesh, MeshAssetError> {
    let counts = IndexedPayloadCounts::read(reader, maximum_decoded)?;
    let points = read_points(reader, counts.node_count)?;
    let mut cells = reserved(counts.cell_count)?;
    let mut tets = 0;
    for _ in 0..counts.cell_count {
        let mut arity = [0];
        read_exact(reader, &mut arity)?;
        let cell = match arity[0] {
            3 => IndexedCell::Triangle(read_nodes(reader)?),
            4 => {
                tets += 1;
                IndexedCell::Tetrahedron(read_nodes(reader)?)
            }
            _ => return Err(MeshAssetError::InvalidMesh),
        };
        cells.push(cell);
    }
    if tets != counts.tet_count {
        return Err(MeshAssetError::InvalidMesh);
    }
    let mut labels = reserved(counts.label_count)?;
    for _ in 0..counts.label_count {
        let name = read_text(reader, maximum_decoded)?;
        let units = read_text(reader, maximum_decoded)?;
        let mut values = reserved(counts.cell_count)?;
        for _ in 0..counts.cell_count {
            let bits = read_u64(reader)?;
            values.push((bits != MISSING_BITS).then(|| f64::from_bits(bits)));
        }
        labels.push(ScalarField {
            association: FieldAssociation::Cell,
            name,
            units,
            values,
        });
    }
    ensure_decompressed_eof(reader)?;
    let mesh = IndexedMesh {
        points,
        cells,
        labels,
    };
    mesh.validate().map_err(|_| MeshAssetError::InvalidMesh)?;
    Ok(mesh)
}

fn read_node_count(reader: &mut dyn Read) -> Result<usize, MeshAssetError> {
    let count = read_count(reader)?;
    if count == 0 || count as u64 > MAX_NODE_COUNT {
        return Err(MeshAssetError::InvalidLength);
    }
    Ok(count)
}

fn read_count(reader: &mut dyn Read) -> Result<usize, MeshAssetError> {
    usize::try_from(read_u64(reader)?).map_err(|_| MeshAssetError::InvalidLength)
}

fn write_count(writer: &mut impl Write, count: usize) -> Result<(), MeshAssetError> {
    let count = u64::try_from(count).map_err(|_| MeshAssetError::SizeOverflow)?;
    writer
        .write_all(&count.to_le_bytes())
        .map_err(map_codec_error)
}

fn write_u32_count(writer: &mut impl Write, count: usize) -> Result<(), MeshAssetError> {
    let count = u32::try_from(count).map_err(|_| MeshAssetError::SizeOverflow)?;
    writer
        .write_all(&count.to_le_bytes())
        .map_err(map_codec_error)
}

fn fits_decoded(maximum: u64, arrays: &[(usize, usize)]) -> bool {
    arrays
        .iter()
        .try_fold(0usize, |size, &(count, item_bytes)| {
            size.checked_add(count.checked_mul(item_bytes)?)
        })
        .is_some_and(|size| size as u64 <= maximum)
}

fn reserved<T>(count: usize) -> Result<Vec<T>, MeshAssetError> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(count)
        .map_err(|_| MeshAssetError::AllocationFailed)?;
    Ok(values)
}

fn write_points(writer: &mut impl Write, nodes: &[[f64; 3]]) -> Result<(), MeshAssetError> {
    for point in nodes {
        let mut record = [0; 24];
        for (bytes, coordinate) in record.as_chunks_mut::<8>().0.iter_mut().zip(point) {
            *bytes = coordinate.to_le_bytes();
        }
        writer.write_all(&record).map_err(map_codec_error)?;
    }
    Ok(())
}

fn read_points(reader: &mut dyn Read, count: usize) -> Result<Vec<[f64; 3]>, MeshAssetError> {
    let mut nodes = reserved(count)?;
    for _ in 0..count {
        let mut record = [0; 24];
        read_exact(reader, &mut record)?;
        let mut point = [0.0; 3];
        for (value, bytes) in point.iter_mut().zip(record.as_chunks::<8>().0) {
            *value = f64::from_le_bytes(*bytes);
            if !value.is_finite() {
                return Err(MeshAssetError::InvalidMesh);
            }
        }
        nodes.push(point);
    }
    Ok(nodes)
}

fn write_nodes<const N: usize>(
    writer: &mut impl Write,
    nodes: &[u32; N],
) -> Result<(), MeshAssetError> {
    let mut record = [0; 16];
    for (bytes, node) in record.as_chunks_mut::<4>().0.iter_mut().zip(nodes) {
        *bytes = node.to_le_bytes();
    }
    writer.write_all(&record[..N * 4]).map_err(map_codec_error)
}

fn read_nodes<const N: usize>(reader: &mut dyn Read) -> Result<[u32; N], MeshAssetError> {
    let mut record = [0; 16];
    read_exact(reader, &mut record[..N * 4])?;
    let mut nodes = [0; N];
    for (node, bytes) in nodes.iter_mut().zip(record.as_chunks::<4>().0) {
        *node = u32::from_le_bytes(*bytes);
    }
    Ok(nodes)
}

fn write_text(writer: &mut impl Write, text: &str) -> Result<(), MeshAssetError> {
    write_u32_count(writer, text.len())?;
    writer.write_all(text.as_bytes()).map_err(map_codec_error)
}

fn read_text(reader: &mut dyn Read, maximum_decoded: u64) -> Result<String, MeshAssetError> {
    let length = u64::from(read_u32(reader)?);
    if length > maximum_decoded {
        return Err(MeshAssetError::InvalidLength);
    }
    let mut text = Vec::new();
    let bytes = reader
        .take(length)
        .read_to_end(&mut text)
        .map_err(map_codec_error)?;
    if bytes as u64 != length {
        return Err(MeshAssetError::InvalidLength);
    }
    String::from_utf8(text).map_err(|_| MeshAssetError::InvalidMesh)
}
