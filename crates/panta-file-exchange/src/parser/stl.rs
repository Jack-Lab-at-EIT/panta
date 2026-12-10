//! 二进制和 ASCII STL 字节解码。

use panta_mesh::SurfaceMesh;
use std::fmt::{Display, Formatter};

pub const STL_IMPORT_PARSER_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StlError {
    Empty,
    InvalidEncoding,
    InvalidData,
    NonFiniteCoordinate,
    SizeOverflow,
}

impl Display for StlError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for StlError {}

/// 优先识别长度与面数精确匹配的二进制 STL，其余输入按 UTF-8 读取 ASCII STL。
/// ASCII 的 `vertex` 行必须恰好有三个数值字段，且文件至少包含一个完整三角形。
/// 返回的坐标沿用来源单位，导入流程负责换算。
///
/// # Errors
///
/// 无法解码、三角面不完整，或者坐标或外包范围超出有限数值时返回格式诊断。
pub fn parse_stl(bytes: &[u8]) -> Result<SurfaceMesh, StlError> {
    if bytes.is_empty() {
        return Err(StlError::Empty);
    }
    let mesh = if bytes.len() >= 84 {
        let count = u32::from_le_bytes(
            bytes[80..84]
                .try_into()
                .map_err(|_| StlError::InvalidData)?,
        ) as usize;
        let expected = binary_size(count)?;
        if count > 0 && expected == bytes.len() {
            parse_binary(bytes, count)?
        } else {
            parse_ascii(bytes)?
        }
    } else {
        parse_ascii(bytes)?
    };
    if mesh
        .summary()
        .dimensions
        .iter()
        .any(|size| !size.is_finite())
    {
        return Err(StlError::SizeOverflow);
    }
    Ok(mesh)
}

fn binary_size(count: usize) -> Result<usize, StlError> {
    count
        .checked_mul(50)
        .and_then(|size| size.checked_add(84))
        .ok_or(StlError::SizeOverflow)
}

fn checked_point(point: [f64; 3]) -> Result<[f64; 3], StlError> {
    if point.iter().all(|value| value.is_finite()) {
        Ok(point)
    } else {
        Err(StlError::NonFiniteCoordinate)
    }
}

fn parse_binary(bytes: &[u8], count: usize) -> Result<SurfaceMesh, StlError> {
    let mut triangles = Vec::with_capacity(count);
    for triangle in 0..count {
        let base = 84 + triangle * 50 + 12;
        let mut points = [[0.0; 3]; 3];
        for (vertex, point) in points.iter_mut().enumerate() {
            for (axis, coordinate) in point.iter_mut().enumerate() {
                let offset = base + vertex * 12 + axis * 4;
                *coordinate = f32::from_le_bytes(
                    bytes[offset..offset + 4]
                        .try_into()
                        .map_err(|_| StlError::InvalidData)?,
                ) as f64;
            }
            checked_point(*point)?;
        }
        triangles.push(points);
    }
    Ok(SurfaceMesh::new(triangles))
}

fn parse_ascii(bytes: &[u8]) -> Result<SurfaceMesh, StlError> {
    let text = std::str::from_utf8(bytes).map_err(|_| StlError::InvalidEncoding)?;
    let mut triangles = Vec::new();
    let mut triangle = [[0.0; 3]; 3];
    let mut vertex = 0;
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        if !fields
            .next()
            .is_some_and(|field| field.eq_ignore_ascii_case("vertex"))
        {
            continue;
        }
        let mut point = [0.0; 3];
        for coordinate in &mut point {
            *coordinate = fields
                .next()
                .ok_or(StlError::InvalidData)?
                .parse::<f64>()
                .map_err(|_| StlError::InvalidData)?;
        }
        if fields.next().is_some() {
            return Err(StlError::InvalidData);
        }
        triangle[vertex] = checked_point(point)?;
        vertex += 1;
        if vertex == 3 {
            triangles.push(triangle);
            vertex = 0;
        }
    }
    if triangles.is_empty() || vertex != 0 {
        return Err(StlError::InvalidData);
    }
    Ok(SurfaceMesh::new(triangles))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_accepts_exact_vertices_and_reports_bounds() -> Result<(), StlError> {
        let mesh = parse_stl(b"solid x\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 2 0\nendsolid\n")?;
        assert_eq!(mesh.summary().dimensions, [1.0, 2.0, 0.0]);
        assert_eq!(mesh.triangles.len(), 1);
        Ok(())
    }

    #[test]
    fn ascii_rejects_extra_fields_partial_triangles_and_nonfinite_points() {
        assert_eq!(
            parse_stl(b"vertex 0 0 0 extra\nvertex 1 0 0\nvertex 0 1 0"),
            Err(StlError::InvalidData)
        );
        assert_eq!(parse_stl(b"vertex 0 0 0\n"), Err(StlError::InvalidData));
        assert_eq!(
            parse_stl(b"vertex NaN 0 0\nvertex 1 0 0\nvertex 0 1 0"),
            Err(StlError::NonFiniteCoordinate)
        );
        assert_eq!(parse_stl(b"\xffvertex"), Err(StlError::InvalidEncoding));
        assert_eq!(parse_stl(b""), Err(StlError::Empty));
    }

    #[test]
    fn binary_requires_exact_length_and_finite_vertices() -> Result<(), StlError> {
        let mut bytes = vec![0u8; 134];
        bytes[80..84].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(parse_stl(&bytes)?.triangles.len(), 1);
        bytes[96..100].copy_from_slice(&f32::INFINITY.to_le_bytes());
        assert_eq!(parse_stl(&bytes), Err(StlError::NonFiniteCoordinate));
        bytes.pop();
        assert!(parse_stl(&bytes).is_err());
        Ok(())
    }

    #[test]
    fn ascii_rejects_nonfinite_bounds_from_finite_coordinates() {
        let text = format!(
            "vertex {} 0 0\nvertex {} 0 0\nvertex 0 1 0\n",
            -f64::MAX,
            f64::MAX
        );
        assert_eq!(parse_stl(text.as_bytes()), Err(StlError::SizeOverflow));
    }

    #[test]
    fn binary_record_size_checks_integer_overflow() {
        assert_eq!(binary_size(1), Ok(134));
        assert_eq!(binary_size(usize::MAX), Err(StlError::SizeOverflow));
    }
}
