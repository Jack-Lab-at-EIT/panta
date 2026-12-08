//! VTK 并行索引只描述分块，数据由各块的 VTU 或 VTP 解码。

use super::xml_index::{
    self, attributes, expect_end, expect_start, is_portable_reference, next_element_event,
    position_error,
};
use crate::import::ImportFormat;
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use std::collections::HashSet;

mod merge;
pub use merge::ParallelGrid;

const MAX_PIECES: usize = 4096;

/// 并行索引声明的全局点号与单元号字段。
#[derive(Default)]
pub struct GlobalIdArrays {
    pub point: Option<String>,
    pub cell: Option<String>,
}

/// 按声明顺序持有可移植的分块引用以及全局编号声明。
pub struct ParallelIndex {
    pub pieces: Vec<String>,
    pub ids: GlobalIdArrays,
}

/// 读取 PVTU/PVTP 的索引结构，不打开其中引用的文件。
///
/// # Errors
///
/// 索引格式不匹配、结构无效、分块数过大或相对路径非法时返回诊断。
pub fn parse_parallel_index(
    bytes: &[u8],
    piece_format: ImportFormat,
) -> Result<ParallelIndex, String> {
    let dataset = match piece_format {
        ImportFormat::Vtu => "PUnstructuredGrid",
        ImportFormat::Vtp => "PPolyData",
        _ => return Err("unsupported parallel VTK piece format".to_owned()),
    };
    let (mut reader, kind) = xml_index::open(bytes)?;
    if kind != dataset {
        return Err(format!("parallel VTK file type must be {dataset}"));
    }
    let root = expect_start(&mut reader, dataset)?;
    let [ghost_level] = attributes(&root, [b"GhostLevel"])?;
    if ghost_level.is_some_and(|level| level.parse::<u32>().is_err()) {
        return Err("invalid parallel VTK GhostLevel".to_owned());
    }

    let mut index = ParallelIndex {
        pieces: Vec::new(),
        ids: GlobalIdArrays::default(),
    };
    let mut groups = HashSet::new();
    loop {
        match next_element_event(&mut reader)? {
            Event::Start(start) => match start.name().as_ref() {
                b"Piece" => {
                    let piece_number = index.pieces.len() + 1;
                    if piece_number > MAX_PIECES {
                        return Err(format!("parallel VTK index exceeds {MAX_PIECES} pieces"));
                    }
                    let source = read_piece_reference(&mut reader, &start, piece_format.id())
                        .map_err(|error| format!("Piece {piece_number}: {error}"))?;
                    index.pieces.push(source);
                }
                name @ (b"PPoints" | b"PPointData" | b"PCellData" | b"FieldData")
                    if index.pieces.is_empty() =>
                {
                    let name = std::str::from_utf8(name).map_err(|error| error.to_string())?;
                    if !groups.insert(name.to_owned()) {
                        return Err(format!("duplicate {name} declaration"));
                    }
                    if name == "FieldData" {
                        // VTK 也可在索引内写入 FieldData 副本，工程以串行块解码为准。
                        attributes(&start, [])?;
                        read_field_data(&mut reader)?;
                        continue;
                    }
                    let ids = xml_index::metadata_attribute(&start, b"GlobalIds")?;
                    read_arrays(&mut reader, name)?;
                    match name {
                        "PPointData" => index.ids.point = ids,
                        "PCellData" => index.ids.cell = ids,
                        _ => (),
                    }
                }
                _ => return Err(position_error(&reader, "unexpected parallel VTK element")),
            },
            Event::End(end) if end.name().as_ref() == dataset.as_bytes() => break,
            _ => {
                return Err(position_error(
                    &reader,
                    "expected parallel VTK metadata or Piece",
                ));
            }
        }
    }
    expect_end(&mut reader, "VTKFile")?;
    if !matches!(next_element_event(&mut reader)?, Event::Eof) {
        return Err(position_error(
            &reader,
            "expected the end of the parallel VTK index",
        ));
    }
    if index.pieces.is_empty() {
        return Err("parallel VTK index contains no Piece".to_owned());
    }
    Ok(index)
}

fn read_piece_reference(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
    suffix: &str,
) -> Result<String, String> {
    let [source] = attributes(start, [b"Source"])?;
    let source = source.ok_or("missing Source attribute")?;
    if !is_portable_reference(&source, suffix) {
        return Err(format!(
            "{source:?} must be a portable relative .{suffix} path"
        ));
    }
    expect_end(reader, "Piece")?;
    Ok(source.into_owned())
}

fn read_arrays(reader: &mut Reader<&[u8]>, group: &str) -> Result<(), String> {
    loop {
        match next_element_event(reader)? {
            Event::Start(array) if matches!(array.name().as_ref(), b"PDataArray" | b"PArray") => {
                // 数值类型及分量由串行文件解码，索引声明只提供并行元数据。
                xml_index::metadata_attribute(&array, b"")?;
                let tag = array.name();
                let tag = std::str::from_utf8(tag.as_ref()).map_err(|error| error.to_string())?;
                expect_end(reader, tag)?;
            }
            Event::End(end) if end.name().as_ref() == group.as_bytes() => return Ok(()),
            _ => {
                return Err(position_error(
                    reader,
                    &format!("expected parallel array or </{group}>"),
                ));
            }
        }
    }
}

fn read_field_data(reader: &mut Reader<&[u8]>) -> Result<(), String> {
    let mut depth = 0;
    loop {
        match next_element_event(reader)? {
            Event::Start(element)
                if matches!(
                    (depth, element.name().as_ref()),
                    (0, b"DataArray" | b"Array") | (1, b"InformationKey") | (2, b"Value")
                ) =>
            {
                xml_index::metadata_attribute(&element, b"")?;
                depth += 1;
            }
            Event::End(end) if depth == 0 && end.name().as_ref() == b"FieldData" => return Ok(()),
            Event::End(_) if depth != 0 => depth -= 1,
            Event::Text(_) | Event::GeneralRef(_) if depth != 0 => (),
            _ => {
                return Err(position_error(
                    reader,
                    "unexpected parallel VTK FieldData element",
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests;
