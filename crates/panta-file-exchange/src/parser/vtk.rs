//! 通过 vtkio 读取 Legacy VTK，并转换为工程的索引网格契约。

mod framing;

use super::grid::GridDataset;
use framing::Framing;
use panta_mesh::{FieldAssociation, IndexedCell, IndexedMesh, ScalarField};
use vtkio::model::{Attribute, CellType, DataSet, ElementType, IOBuffer, VertexNumbers, Vtk};

pub(crate) const LENGTH_SCALE: &str = "panta_mm_per_unit";
pub(crate) const TIME_VALUE: &str = "TimeValue";

pub(crate) fn read(bytes: &[u8]) -> Result<GridDataset, String> {
    let (header, body, binary) = dataset_header(bytes)?;
    let mut metadata = Vec::new();
    let mut normalized = Vec::new();
    let (input, topology) = if starts_with_keyword(body, b"FIELD") {
        // vtkio 能读取独立 FIELD，但其 Legacy 网格分支要求 POINTS 紧跟 DATASET。
        normalized.extend_from_slice(header);
        normalized.extend_from_slice(body);
        let (remaining, vtk) = parse(&normalized)?;
        let DataSet::Field { data_array, .. } = vtk.data else {
            return Err("Invalid Legacy VTK dataset metadata".to_owned());
        };
        metadata = data_array;
        let field_end = bytes.len() - remaining.len();
        normalized.clear();
        normalized.extend_from_slice(&bytes[..bytes.len() - body.len()]);
        let topology_start = normalized.len();
        normalized.extend_from_slice(&bytes[field_end..]);
        (normalized.as_slice(), &normalized[topology_start..])
    } else {
        (bytes, body)
    };
    let (remaining, vtk) = parse(input)?;
    if !remaining.is_empty() {
        return Err(format!(
            "Invalid or unsupported Legacy VTK array or tuple count at byte {}",
            input.len() - remaining.len()
        ));
    }

    let mut framing = Framing::new(topology, binary);
    let (points, cells, attributes) = if matches!(vtk.data, DataSet::UnstructuredGrid { .. }) {
        let grid = vtkio::model::UnstructuredGridPiece::try_from(vtk.data)
            .map_err(|error| error.to_string())?;
        framing.header(b"POINTS")?;
        framing.array(&grid.points)?;
        framing.connectivity(b"CELLS", &grid.cells.cell_verts)?;
        let types = grid.cells.types;
        framing.cell_types(&types)?;
        let cells = indexed_cells(grid.cells.cell_verts, Some(&types))?;
        (grid.points, cells, grid.data)
    } else if matches!(vtk.data, DataSet::PolyData { .. }) {
        let poly =
            vtkio::model::PolyDataPiece::try_from(vtk.data).map_err(|error| error.to_string())?;
        if poly.verts.is_some() || poly.lines.is_some() || poly.strips.is_some() {
            return Err("Legacy VTK POLYDATA supports only triangle polygons".to_owned());
        }
        let polygons = poly
            .polys
            .ok_or("Legacy VTK POLYDATA is missing POLYGONS")?;
        framing.header(b"POINTS")?;
        framing.array(&poly.points)?;
        framing.connectivity(b"POLYGONS", &polygons)?;
        (poly.points, indexed_cells(polygons, None)?, poly.data)
    } else {
        return Err("Legacy VTK requires POLYDATA or UNSTRUCTURED_GRID".to_owned());
    };
    let points = points_from_buffer(points)?;
    let mut dataset = GridDataset {
        topology: IndexedMesh {
            points,
            cells,
            labels: Vec::new(),
        },
        fields: Vec::new(),
        skipped_arrays: Vec::new(),
        time: None,
        millimetres_per_unit: None,
    };
    for array in metadata {
        let slot = match array.name.as_str() {
            LENGTH_SCALE => &mut dataset.millimetres_per_unit,
            TIME_VALUE => &mut dataset.time,
            _ => continue,
        };
        if slot.is_some() || array.elem != 1 || array.data.len() != 1 {
            return Err(format!("Invalid Legacy VTK metadata {}", array.name));
        }
        *slot = numeric_values(array.data)?.first().copied();
    }
    let mut point = Some(attributes.point);
    let mut cell = Some(attributes.cell);
    while !trim_space(framing.rest).is_empty() {
        let header = framing.line()?;
        let header =
            std::str::from_utf8(header).map_err(|_| "Invalid Legacy VTK attribute header")?;
        let mut tokens = header.split_ascii_whitespace();
        let (association, attributes, expected) = match tokens.next() {
            Some(name) if name.eq_ignore_ascii_case("POINT_DATA") => (
                FieldAssociation::Point,
                &mut point,
                dataset.topology.points.len(),
            ),
            Some(name) if name.eq_ignore_ascii_case("CELL_DATA") => (
                FieldAssociation::Cell,
                &mut cell,
                dataset.topology.cells.len(),
            ),
            _ => {
                return Err(
                    "Unexpected or duplicate Legacy VTK topology or attribute section".to_owned(),
                );
            }
        };
        let count = tokens.next().and_then(|value| value.parse::<usize>().ok());
        if count != Some(expected) || tokens.next().is_some() {
            return Err(format!("Invalid Legacy VTK {association:?} tuple count"));
        }
        let attributes = attributes
            .take()
            .ok_or_else(|| format!("Duplicate Legacy VTK {association:?} data section"))?;
        for attribute in attributes {
            framing.line()?;
            match attribute {
                Attribute::DataArray(array) => {
                    if matches!(array.elem, ElementType::Scalars { .. })
                        && starts_with_keyword(framing.rest, b"LOOKUP_TABLE")
                    {
                        framing.line()?;
                    }
                    let units = framing.array(&array.data)?;
                    if array.elem == ElementType::LookupTable {
                        dataset.skipped_arrays.push(decode_name(&array.name)?);
                    } else {
                        add_field(
                            &mut dataset,
                            association,
                            array.name,
                            array.elem.num_comp(),
                            array.data,
                            units,
                        )?;
                    }
                }
                Attribute::Field { data_array, .. } => {
                    for array in data_array {
                        framing.line()?;
                        let units = framing.array(&array.data)?;
                        add_field(
                            &mut dataset,
                            association,
                            array.name,
                            array.elem,
                            array.data,
                            units,
                        )?;
                    }
                }
            }
        }
    }
    dataset
        .fields
        .sort_by_key(|field| field.association == FieldAssociation::Cell);
    Ok(dataset)
}

fn parse(bytes: &[u8]) -> Result<(&[u8], Vtk), String> {
    vtkio::parser::parse_be(bytes).map_err(|_| {
        "Cannot decode Legacy VTK header, cell types, connectivity or arrays".to_owned()
    })
}

fn dataset_header(bytes: &[u8]) -> Result<(&[u8], &[u8], bool), String> {
    let mut rest = bytes;
    let mut encoding = &[][..];
    for _ in 0..3 {
        (encoding, rest) = line(rest)?;
    }
    let binary = match encoding.trim_ascii() {
        name if name.eq_ignore_ascii_case(b"BINARY") => true,
        name if name.eq_ignore_ascii_case(b"ASCII") => false,
        _ => return Err("Legacy VTK encoding must be ASCII or BINARY".to_owned()),
    };
    let header = &bytes[..bytes.len() - rest.len()];
    let (dataset, body) = line(trim_space(rest))?;
    let mut tokens = dataset
        .split(|byte| byte.is_ascii_whitespace())
        .filter(|token| !token.is_empty());
    if !tokens
        .next()
        .is_some_and(|token| token.eq_ignore_ascii_case(b"DATASET"))
        || !tokens.next().is_some_and(|token| {
            token.eq_ignore_ascii_case(b"POLYDATA")
                || token.eq_ignore_ascii_case(b"UNSTRUCTURED_GRID")
        })
        || tokens.next().is_some()
    {
        return Err("Legacy VTK requires POLYDATA or UNSTRUCTURED_GRID".to_owned());
    }
    Ok((header, body, binary))
}

fn line(bytes: &[u8]) -> Result<(&[u8], &[u8]), String> {
    let end = bytes
        .iter()
        .position(|&byte| byte == b'\n')
        .ok_or("Truncated Legacy VTK header")?;
    Ok((&bytes[..end], &bytes[end + 1..]))
}

fn starts_with_keyword(bytes: &[u8], keyword: &[u8]) -> bool {
    let bytes = trim_space(bytes);
    bytes
        .get(..keyword.len())
        .is_some_and(|word| word.eq_ignore_ascii_case(keyword))
        && bytes
            .get(keyword.len())
            .is_some_and(u8::is_ascii_whitespace)
}

fn trim_space(bytes: &[u8]) -> &[u8] {
    bytes.trim_ascii_start()
}

fn points_from_buffer(points: IOBuffer) -> Result<Vec<[f64; 3]>, String> {
    let points = numeric_values(points)?;
    let (points, remainder) = points.as_chunks::<3>();
    if !remainder.is_empty() {
        return Err("Invalid Legacy VTK point coordinates".to_owned());
    }
    Ok(points.to_vec())
}

fn indexed_cells(
    topology: VertexNumbers,
    types: Option<&[CellType]>,
) -> Result<Vec<IndexedCell>, String> {
    let mut cells = Vec::new();
    match topology {
        VertexNumbers::Legacy {
            num_cells,
            vertices,
        } => {
            let mut remaining = vertices.as_slice();
            for index in 0..num_cells as usize {
                let (arity, nodes) = remaining.split_first().ok_or_else(|| invalid_cell(index))?;
                let (nodes, tail) = nodes
                    .split_at_checked(*arity as usize)
                    .ok_or_else(|| invalid_cell(index))?;
                cells.push(indexed_cell(
                    index,
                    nodes.iter().copied().map(u64::from),
                    nodes.len(),
                    types,
                )?);
                remaining = tail;
            }
            if !remaining.is_empty() {
                return Err("Legacy VTK cell connectivity length does not match CELLS".to_owned());
            }
        }
        VertexNumbers::XML {
            offsets,
            connectivity,
        } => {
            if offsets.first() != Some(&0)
                || offsets.last().copied() != Some(connectivity.len() as u64)
            {
                return Err("Invalid Legacy VTK cell offsets".to_owned());
            }
            for (index, range) in offsets.windows(2).enumerate() {
                let start = usize::try_from(range[0]).map_err(|_| invalid_cell(index))?;
                let end = usize::try_from(range[1]).map_err(|_| invalid_cell(index))?;
                let nodes = connectivity
                    .get(start..end)
                    .ok_or_else(|| invalid_cell(index))?;
                cells.push(indexed_cell(
                    index,
                    nodes.iter().copied(),
                    nodes.len(),
                    types,
                )?);
            }
        }
    }
    if types.is_some_and(|types| types.len() != cells.len()) {
        return Err("Legacy VTK CELL_TYPES count does not match CELLS".to_owned());
    }
    Ok(cells)
}

fn invalid_cell(index: usize) -> String {
    format!("Invalid Legacy VTK connectivity at cell {index}")
}

fn indexed_cell(
    index: usize,
    nodes: impl Iterator<Item = u64>,
    arity: usize,
    types: Option<&[CellType]>,
) -> Result<IndexedCell, String> {
    let kind = match types {
        Some(types) => *types
            .get(index)
            .ok_or("Legacy VTK CELL_TYPES count does not match CELLS")?,
        None => CellType::Triangle,
    };
    let mut indices = [0_u32; 4];
    match (kind, arity) {
        (CellType::Triangle, 3) | (CellType::Tetra, 4) => {}
        (CellType::Triangle | CellType::Tetra, _) => return Err(invalid_cell(index)),
        _ => {
            return Err(format!(
                "Unsupported Legacy VTK cell type {kind:?} at cell {index}"
            ));
        }
    }
    for (node, value) in indices.iter_mut().zip(nodes) {
        *node = u32::try_from(value).map_err(|_| invalid_cell(index))?;
    }
    let [a, b, c, d] = indices;
    Ok(if kind == CellType::Triangle {
        IndexedCell::Triangle([a, b, c])
    } else {
        IndexedCell::Tetrahedron([a, b, c, d])
    })
}

fn add_field(
    dataset: &mut GridDataset,
    association: FieldAssociation,
    raw_name: String,
    components: u32,
    data: IOBuffer,
    units: Option<String>,
) -> Result<(), String> {
    let name = decode_name(&raw_name)?;
    let expected = match association {
        FieldAssociation::Point => dataset.topology.points.len(),
        FieldAssociation::Cell => dataset.topology.cells.len(),
    };
    if components == 0 || expected.checked_mul(components as usize) != Some(data.len()) {
        return Err(format!(
            "Legacy VTK {association:?} array {name} does not match its tuple count"
        ));
    }
    if components != 1 {
        dataset.skipped_arrays.push(name);
        return Ok(());
    }
    let is_label = association == FieldAssociation::Cell
        && matches!(
            name.as_str(),
            "region_id" | "boundary_group_id" | "source_face_id"
        );
    let field = ScalarField {
        association,
        name,
        units: units.unwrap_or_default(),
        values: numeric_values(data)?
            .into_iter()
            .map(|value| (!value.is_nan()).then_some(value))
            .collect(),
    };
    if is_label {
        dataset.topology.labels.push(field);
    } else {
        dataset.fields.push(field);
    }
    Ok(())
}

fn numeric_values(data: IOBuffer) -> Result<Vec<f64>, String> {
    match data {
        IOBuffer::F64(values) => Ok(values),
        other => other
            .cast_into()
            .ok_or_else(|| "Invalid Legacy VTK numeric array".to_owned()),
    }
}

fn decode_name(name: &str) -> Result<String, String> {
    if !name.contains('%') {
        return Ok(name.to_owned());
    }
    let mut decoded = Vec::with_capacity(name.len());
    let mut remaining = name.as_bytes();
    while let Some((&first, rest)) = remaining.split_first() {
        remaining = rest;
        if first == b'%'
            && let Some([high, low]) = rest.first_chunk::<2>()
            && let (Some(high), Some(low)) = (
                char::from(*high).to_digit(16),
                char::from(*low).to_digit(16),
            )
        {
            decoded.push((high * 16 + low) as u8);
            remaining = &rest[2..];
        } else {
            decoded.push(first);
        }
    }
    String::from_utf8(decoded).map_err(|_| "Invalid UTF-8 in Legacy VTK array name".to_owned())
}

#[cfg(test)]
mod tests;
