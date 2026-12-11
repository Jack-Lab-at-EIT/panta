/// 自有表面网格快照到 VTK 显示数据的边界转换。
#pragma once

#include <panta/visualization/mesh_source.hpp>
#include <vtkSmartPointer.h>

class vtkPolyData;

namespace panta::visualization {

/// 创建 VTK 持有的几何和标量副本，遇到无效索引返回空数据。
vtkSmartPointer<vtkPolyData> make_surface_poly_data(const SurfaceMeshSnapshot& mesh);
/// 仅更新活动标量数组。调用方负责保证快照几何与 data 一致。
void update_surface_scalars(vtkPolyData& data, const SurfaceMeshSnapshot& mesh);

} // namespace panta::visualization
