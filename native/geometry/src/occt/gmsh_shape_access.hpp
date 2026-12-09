// 网格 worker 在同一 OCCT 进程中借用冻结形状。
#pragma once

#include "shape_repository_internal.hpp"
#include <functional>

namespace panta::geometry::detail {

using ShapeCallback = std::function<void(const TopoDS_Shape&, const ShapeFaceMap&)>;

/// 在 OCCT 锁内提供冻结形状及按 FaceId 排列的面图索引。
/// 引用只在回调期间有效；回调不得重入形状仓库。失败时返回状态和诊断。
ShapeRepositoryStatus with_gmsh_shape(ShapeRef shape, const ShapeCallback& callback,
                                      std::string& detail);

} // namespace panta::geometry::detail
