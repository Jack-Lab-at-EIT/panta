//! 将已验证的几何、网格与结果数据写入外部格式。

mod vtu;
pub use vtu::{VtuProvenance, write_dataset_vtu, write_section_vtu, write_tet_vtu};

use panta_mesh::SurfaceMesh;
use std::io::{self, Write};

/// STL 坐标使用毫米和 float32。写出前逐面检查单精度表示。
pub fn write_binary_stl(writer: &mut impl Write, mesh: &SurfaceMesh) -> io::Result<()> {
    let count = u32::try_from(mesh.triangles.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "STL triangle count overflow"))?;
    writer.write_all(&[0; 80])?;
    writer.write_all(&count.to_le_bytes())?;
    for triangle in &mesh.triangles {
        let vertices = triangle.map(|point| point.map(|value| value as f32));
        if vertices.iter().flatten().any(|value| !value.is_finite()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "STL coordinate cannot be represented as Float32",
            ));
        }
        let [a, b, c] = vertices.map(|point| point.map(f64::from));
        let ab = std::array::from_fn::<_, 3, _>(|axis| b[axis] - a[axis]);
        let ac = std::array::from_fn::<_, 3, _>(|axis| c[axis] - a[axis]);
        let normal = [
            ab[1] * ac[2] - ab[2] * ac[1],
            ab[2] * ac[0] - ab[0] * ac[2],
            ab[0] * ac[1] - ab[1] * ac[0],
        ];
        let length = normal[0].hypot(normal[1]).hypot(normal[2]);
        let normal = if length > 0.0 {
            normal.map(|value| (value / length) as f32)
        } else {
            [0.0; 3]
        };
        for value in normal.into_iter().chain(vertices.into_iter().flatten()) {
            writer.write_all(&value.to_le_bytes())?;
        }
        writer.write_all(&0_u16.to_le_bytes())?;
    }
    Ok(())
}
