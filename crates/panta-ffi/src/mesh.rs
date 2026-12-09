//! 显示网格缓冲的 CXX 坐标转换。

/// SurfaceMesh → 扁平坐标缓冲；分配失败的上下文由调用方配上稳定诊断码。
pub(super) fn mesh_coordinates(mesh: &panta_mesh::SurfaceMesh) -> Result<Vec<f64>, String> {
    let mut coordinates = Vec::new();
    let values = mesh
        .triangles
        .len()
        .checked_mul(9)
        .ok_or("mesh snapshot coordinate count overflow")?;
    coordinates
        .try_reserve_exact(values)
        .map_err(|error| format!("mesh snapshot allocation failed: {error}"))?;
    for triangle in &mesh.triangles {
        for point in triangle {
            coordinates.extend_from_slice(point);
        }
    }
    Ok(coordinates)
}
