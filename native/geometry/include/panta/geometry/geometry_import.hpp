/// 原生几何的自有类型。OCCT 只在适配器内部可见。
#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <iosfwd>
#include <span>
#include <string>
#include <string_view>
#include <vector>

namespace panta::geometry {

/// 将已提交的 BinTools 形状转为毫米 STEP 文本。
std::string write_step_from_brep(std::string_view brep);

/// 进程内 shape 句柄；不作为工程资产身份或持久化拓扑 ID。
using ShapeId = std::uint64_t;
using ShapeRevision = std::uint64_t;
using FaceId = std::uint32_t;

struct ShapeRef {
    ShapeId id = 0;
    ShapeRevision revision = 0;

    friend bool operator==(const ShapeRef&, const ShapeRef&) = default;
};

enum class ShapeRepositoryStatus : std::uint8_t {
    kNone,
    kNotFound,
    kRevisionMismatch,
    kInternalFailure,
};

/// 来源文件声明的长度单位；kUnknown 表示文件未声明或名称未被适配器识别。
/// 坐标无论如何都由读取器转换为毫米，kUnknown 只影响换算元数据。
/// 显式基础类型固定取值域宽度，避免公共枚举的 ABI 尺寸随实现漂移。
enum class LengthUnit : std::uint8_t {
    kUnknown,
    kMillimetre,
    kCentimetre,
    kMetre,
    kKilometre,
    kMicron,
    kInch,
    kFoot,
    kMile,
    kMil,
    kMicroinch,
};

/// 导入结果分类；kNone 表示成功。失败时 summary 仅用于诊断，不得当作
/// 有效导入结果提交工程。
enum class GeometryImportStatus : std::uint8_t {
    kNone,
    /// 文件不可读或读取器拒绝输入。
    kFileUnreadable,
    /// 文件已读取但无法解析出可用的模型内容。
    kParseFailed,
    /// 模型为空或没有可转移的根实体。
    kEmptyModel,
    /// 存在未转移成功的候选根；summary 记录已转移部分。
    kTransferIncomplete,
    /// 转移完成但结果不含任何几何实体。
    kEmptyResult,
    /// OCCT 异常或其他内部失败；detail 携带上下文。
    kInternalFailure,
    /// 体网格路径要求一个拓扑有效的闭合实体。
    kInvalidSolid,
    /// 精确面已读取，但无法生成完整的显示面片。detail 记录失败阶段。
    kPreviewFailed,
};

/// 一次成功导入的自有摘要：单位、包围盒与去重拓扑计数。
struct GeometrySummary {
    /// 源文件长度单位。
    LengthUnit source_unit = LengthUnit::kUnknown;
    /// 源单位到毫米的换算系数（如 Inch=25.4）；kUnknown 时为 0，坐标仍为
    /// 读取器转换后的毫米值。
    double source_unit_to_mm = 0.0;
    /// 是否得到非空几何；包围盒仅在该值为 true 时有效。
    bool has_geometry = false;
    /// 包围盒角点（毫米）。这是含形状公差的保守包络（Bnd_Box gap，典型
    /// Precision::Confusion ≈ 1e-7 mm），不等于名义几何角点。
    double bbox_min[3] = {};
    double bbox_max[3] = {};
    /// 去重拓扑计数：共享拓扑只计一次。
    std::uint32_t solids = 0;
    /// 去重拓扑面数，同时是本 revision 可分配的零起面 ID 数量。
    std::uint32_t faces = 0;
    std::uint32_t edges = 0;
    /// 候选根总数与实际转移成功数；两者相等表示完整转换。
    std::uint32_t roots_total = 0;
    std::uint32_t roots_transferred = 0;
};

struct GeometryImportResult {
    GeometryImportStatus status = GeometryImportStatus::kNone;
    /// 面向日志的英文诊断上下文（OCCT 消息原文或失败阶段），不直接展示给
    /// 最终用户；用户可读文案由后续业务任务与 022 的语言字典承接。
    std::string detail;
    GeometrySummary summary;
    /// 成功导入后可用于查询或网格生成的进程内句柄。
    ShapeRef shape;
};

using SurfaceTriangle = std::array<std::array<double, 3>, 3>;
using SurfaceNormal = std::array<float, 3>;
using SurfaceTriangleNormals = std::array<SurfaceNormal, 3>;

struct SurfaceTriangleRange {
    std::uint64_t begin;
    std::uint64_t end;
};

/// 命名图层或按实体派生的分组；区间引用同一个显示表面。
struct GeometryLayer {
    std::string name;
    std::vector<SurfaceTriangleRange> ranges;
};

/// Maximum triangle count accepted by optional faceted B-rep repair.
inline constexpr std::size_t kMaxFacetedRepairTriangles = 12'288;

/// 从交换格式得到的工程载荷。坐标为毫米；三角面可由来源提供或从精确面生成。
struct GeometryProjectAsset {
    GeometryImportStatus status = GeometryImportStatus::kNone;
    std::string detail;
    GeometrySummary summary;
    std::vector<SurfaceTriangle> triangles;
    /// 世界坐标中的法线，与三角形角点逐项对应。空数组或零向量使用面片法线。
    std::vector<SurfaceTriangleNormals> corner_normals;
    std::vector<GeometryLayer> layers;
    std::string brep;
    std::uint64_t embedded_triangle_count = 0;
    bool can_mesh_solid = false;
};

enum class GeometryRepairKind : std::uint8_t {
    kReady,
    kOpenShell,
    kClosedShell,
    kMultipleBodies,
    kInvalidSolid,
    kUnsupported,
    kFailed,
};

struct GeometryRepairReport {
    GeometryRepairKind kind = GeometryRepairKind::kFailed;
    std::uint32_t free_edges = 0;
    std::uint32_t multiple_edges = 0;
    std::string detail;
};

struct GeometryRepairCandidate {
    GeometryProjectAsset asset;
    GeometryRepairReport before;
    GeometryRepairReport after;
};

/// 检查 BinTools v4 B-rep 的实体数量、边界边与实体有效性；不修改输入。
GeometryRepairReport inspect_brep(std::string_view brep);

/// 在毫米公差内缝合单一 shell（可被一个仅含该 shell 的 compound
/// 包裹）；仅在源面唯一保留、几何改变量受限且结果为单一有效实体时返回候选。 无法从 BinTools v4
/// 证明来源分组的散面集合会被拒绝；输入根与装配来源不可分辨时不合并。
GeometryRepairCandidate sew_brep(std::string_view brep, double tolerance_mm);

/// 从闭合、连通、绕序一致的三角面集合构造实体；输入坐标单位为毫米。
GeometryRepairCandidate build_faceted_solid(std::span<const SurfaceTriangle> triangles);

struct ShapeFaceSummary {
    /// 对应 ShapeRef revision 内的零起 FaceId。
    FaceId id = 0;
    /// 非空边界盒；退化/无效面保留 ID 并标记为无边界盒。
    bool has_bounds = false;
    double bbox_min[3] = {};
    double bbox_max[3] = {};
};

struct ShapeSummaryResult {
    ShapeRepositoryStatus status = ShapeRepositoryStatus::kNone;
    std::string detail;
    GeometrySummary summary;
};

struct ShapeFacesResult {
    ShapeRepositoryStatus status = ShapeRepositoryStatus::kNone;
    std::string detail;
    std::vector<ShapeFaceSummary> face_summaries;
};

/// 同步读取 STEP 文件、生成摘要并将同一个 shape 存入进程内仓库。
///
/// 适配器内部对全部 OCCT 访问串行化（Interface_Static 与 translator 参数
/// 为进程级状态，standards/occt.md），调用方无须额外加锁；当前不提供中途
/// 取消，超小样例外耗时亚秒级，异步任务与取消边界归后续业务任务。
/// 失败返回结构化 status 并携带诊断，不抛异常、不终止进程。成功结果的
/// ShapeRef 必须由调用方显式释放；shape 和其 FaceId 仅在该句柄 revision
/// 内有效。释放与内部借用由同一把锁串行，释放返回时已完成先前借用且句柄已移除。
/// 所有 OCCT 访问由适配器串行化。
GeometryImportResult import_step(const std::filesystem::path& file);

/// 从冻结的 STEP 内容读取单个有效实体，返回由调用方释放的 shape。
GeometryImportResult import_step_solid(std::istream& source);

/// 读取冻结的工程外 STEP 字节，生成毫米预览与可选的 OCCT BinTools v4 几何。
/// 调用方保留输入流，preview_threads 包含调用线程且须已获 CPU 额度。
/// 当前仅在线程额度和内建池容量均为 2，且待离散精确面至少有 16 个时启用分面并行。
/// 适配器串行访问 OCCT 外层入口，内部并行工作在返回前完成。失败返回结构化状态。
GeometryProjectAsset prepare_step_asset(std::istream& source, std::uint32_t preview_threads = 1);

/// 读取调用方冻结到临时文件的 IGES 来源，生成精确 B-rep 和毫米显示网格。
/// 文件路径使用 UTF-8，临时文件的所有权留在调用方。
/// preview_threads 的额度、线程及失败约束与 prepare_step_asset 相同。
GeometryProjectAsset prepare_iges_asset(std::string_view snapshot_path,
                                        std::uint32_t preview_threads = 1);

/// 从工程内核对过的 BinTools v4 载荷恢复一个由调用方释放的 shape。
GeometryImportResult restore_brep(std::istream& source);

/// 按完整句柄查询已缓存的形状摘要，不重新遍历几何。已释放或未知 ID 返回
/// kNotFound，旧 revision 返回 kRevisionMismatch；查询不转移仓库所有权。
ShapeSummaryResult query_shape_summary(ShapeRef shape);

/// 显式查询各面 ID 与边界盒。该操作遍历所有面并调用 OCCT 包围盒算法，可能
/// 比常规摘要查询更耗时；只在确实需要面级几何信息时调用。
ShapeFacesResult query_shape_faces(ShapeRef shape);

/// 显式释放 shape。释放与 OCCT 操作串行，返回时已删除仓库持有的对象；成功后
/// 该 ID 不再可查询或用于网格生成；重复释放返回 kNotFound。当前没有修改 shape
/// 的操作，因此成功导入的 revision 固定。
ShapeRepositoryStatus release_shape(ShapeRef shape);

} // namespace panta::geometry
