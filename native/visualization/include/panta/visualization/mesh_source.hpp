/// 工程服务向视口提交的后端中立网格快照；没有第三方渲染类型。
#pragma once

#include <QObject>
#include <QString>
#include <array>
#include <cstddef>
#include <cstdint>
#include <memory>
#include <vector>

namespace panta::visualization {

/// 源网格中某图层拥有的零起始半开三角面区间。
struct TriangleRange {
    std::uint64_t begin = 0;
    std::uint64_t end = 0;

    bool operator==(const TriangleRange&) const = default;
};

struct SurfaceLayer {
    QString name;
    std::vector<TriangleRange> ranges;

    bool operator==(const SurfaceLayer&) const = default;
};

/// 可在多个结果场中共享的表面几何。三角面按绕序保存从零开始的顶点索引。
/// 显示坐标采用工程坐标系和毫米单位，三角面由三个零起点索引给出。
struct SurfaceMeshGeometry {
    std::vector<std::array<double, 3>> points;
    std::vector<std::array<std::uint32_t, 3>> triangles;
    /// 可选的稳定拓扑标识；非零时视口以 O(1) 比较替代逐顶点/三角面深比较。
    std::uint64_t geometry_id = 0;
};

/// 网格源发布后由视口共享持有的显示数据。发布后不得再改动快照及其几何。
struct SurfaceMeshSnapshot {
    /// 索引网格的几何可在同一资产的不同结果场之间共享。
    std::shared_ptr<const SurfaceMeshGeometry> geometry;
    /// 三角面片源按连续的三个顶点提供各面，坐标单位为毫米。使用索引几何时为空。
    std::vector<std::array<double, 3>> vertices;
    /// 可选的逐角点 CAD 法线；仅用于三角面片源，顺序与 vertices 一致。
    /// 零向量表示该角点使用对应三角面的几何法线。
    std::vector<std::array<float, 3>> corner_normals;
    /// 来源几何图层及其三角面范围。没有标签的面归入独立的空名称图层。
    std::vector<SurfaceLayer> layers;
    /// 点场按显示顶点顺序排列，单元场按三角面顺序排列。缺失值用 NaN 表示。
    /// 普通网格的两个数组均为空，结果网格只填写与场关联的一个数组。
    std::vector<double> point_scalars;
    std::vector<double> cell_scalars;
    std::array<double, 2> scalar_range{};
    std::uint64_t project_revision = 0;
    bool draw_edges = false;
    bool mesh_edges_available = false;

    [[nodiscard]] bool has_scalars() const {
        return !point_scalars.empty() || !cell_scalars.empty();
    }
};

class MeshSource : public QObject {
    Q_OBJECT

  public:
    using QObject::QObject;
    ~MeshSource() override = default;
    /// 返回已准备好的本地显示 DTO。视口刷新会读取此值；实现不得在此调用
    /// Rust / FFI，网格跨界复制只发生在导入、激活等粗粒度状态变化中。
    [[nodiscard]] virtual std::shared_ptr<const SurfaceMeshSnapshot> mesh_snapshot() const = 0;
    /// 当前网格边线显示状态；实现可将用户切换状态与快照的导入默认值分开保存。
    [[nodiscard]] virtual bool mesh_edges_visible(const SurfaceMeshSnapshot& mesh) const {
        return mesh.draw_edges;
    }
    /// 当前图层过滤后的模型可见性。
    [[nodiscard]] virtual bool mesh_visible(const SurfaceMeshSnapshot&) const { return true; }
    /// 隐藏的网格图层下标。空值表示显示全部图层。
    [[nodiscard]] virtual std::vector<std::size_t>
    hidden_mesh_layers(const SurfaceMeshSnapshot&) const {
        return {};
    }
    /// 当前标量结果的色图 ID。几何和标量数组可在只更改色图时复用。
    [[nodiscard]] virtual QString result_colormap_id() const { return {}; }
    /// 无网格时是否显示占位字样（Welcome 场景）。返回 false 表示空白视口，
    /// 后端不得用占位内容填充；文档视图据此区分 Welcome 与全关闭。
    [[nodiscard]] virtual bool placeholder_visible() const { return true; }

  signals:
    void meshChanged();
};

} // namespace panta::visualization
