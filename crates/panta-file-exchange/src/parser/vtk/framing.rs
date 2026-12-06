//! 核对 vtkio 数据模型未保留的 Legacy 段边界和声明。

use super::{decode_name, line, starts_with_keyword, trim_space};
use vtkio::model::{CellType, IOBuffer, VertexNumbers};

pub(super) struct Framing<'a> {
    pub(super) rest: &'a [u8],
    binary: bool,
}

impl<'a> Framing<'a> {
    pub(super) fn new(rest: &'a [u8], binary: bool) -> Self {
        Self { rest, binary }
    }

    pub(super) fn line(&mut self) -> Result<&'a [u8], String> {
        let (line, rest) = line(trim_space(self.rest))?;
        self.rest = rest;
        Ok(line)
    }

    pub(super) fn header(&mut self, keyword: &[u8]) -> Result<(), String> {
        if !starts_with_keyword(self.rest, keyword) {
            return Err(format!(
                "Expected Legacy VTK {} header",
                String::from_utf8_lossy(keyword)
            ));
        }
        self.line().map(|_| ())
    }

    pub(super) fn array(&mut self, data: &IOBuffer) -> Result<Option<String>, String> {
        self.payload(data.len(), data.scalar_size())?;
        self.metadata()
    }

    pub(super) fn connectivity(
        &mut self,
        keyword: &[u8],
        topology: &VertexNumbers,
    ) -> Result<(), String> {
        self.header(keyword)?;
        match topology {
            VertexNumbers::Legacy { vertices, .. } => self.payload(vertices.len(), 4),
            VertexNumbers::XML {
                offsets,
                connectivity,
            } => {
                self.header(b"OFFSETS")?;
                self.payload(offsets.len(), 8)?;
                self.header(b"CONNECTIVITY")?;
                self.payload(connectivity.len(), 8)
            }
        }
    }

    pub(super) fn cell_types(&mut self, types: &[CellType]) -> Result<(), String> {
        self.header(b"CELL_TYPES")?;
        if self.binary {
            // vtkio 压缩单元类型为 u8。原生类型编码是大端 i32，必须拒绝高位非零的值。
            let (encoded, _) = self.rest.as_chunks::<4>();
            for (index, &expected) in types.iter().enumerate() {
                let id = encoded.get(index).copied().map(u32::from_be_bytes);
                if id != Some(expected as u32) {
                    return Err(format!(
                        "Invalid Legacy VTK cell type {id:?} at cell {index}"
                    ));
                }
            }
        }
        self.payload(types.len(), 4)
    }

    fn payload(&mut self, count: usize, width: usize) -> Result<(), String> {
        if self.binary {
            self.rest = count
                .checked_mul(width)
                .and_then(|size| self.rest.get(size..))
                .ok_or("Truncated Legacy VTK binary data")?;
        } else {
            for _ in 0..count {
                let rest = trim_space(self.rest);
                self.rest = match rest.iter().position(u8::is_ascii_whitespace) {
                    Some(end) => &rest[end..],
                    None if !rest.is_empty() => &[],
                    None => return Err("Truncated Legacy VTK ASCII data".to_owned()),
                };
            }
        }
        Ok(())
    }

    fn metadata(&mut self) -> Result<Option<String>, String> {
        let metadata = trim_space(self.rest);
        if !metadata.eq_ignore_ascii_case(b"METADATA")
            && !starts_with_keyword(metadata, b"METADATA")
        {
            return Ok(None);
        }
        if metadata.eq_ignore_ascii_case(b"METADATA") {
            self.rest = &[];
            return Ok(None);
        }
        let mut rest;
        (_, rest) = line(metadata)?;
        let mut take_units = false;
        let mut units = None;
        while !rest.is_empty() {
            let (entry, tail) = line(rest)?;
            rest = tail;
            let entry = entry.trim_ascii();
            if entry.is_empty() {
                break;
            }
            if take_units && let Some(value) = entry.strip_prefix(b"DATA ") {
                let value = std::str::from_utf8(value)
                    .map_err(|_| "Invalid UTF-8 in Legacy VTK unit metadata")?;
                units = Some(decode_name(value)?);
            }
            take_units = entry == b"NAME UNITS_LABEL LOCATION vtkDataArray";
        }
        self.rest = rest;
        Ok(units)
    }
}
