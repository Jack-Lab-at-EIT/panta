#pragma once

#include <memory>

class QString;

namespace panta::visualization {

struct SurfaceMeshSnapshot;

/// 从已发布的体网格帧读取外表面及指定的单元标量。长度坐标从米转换为毫米。
[[nodiscard]] std::shared_ptr<const SurfaceMeshSnapshot>
read_result_surface(const QString& path, const char* field, double scale, double offset,
                    bool is_fraction);

} // namespace panta::visualization
