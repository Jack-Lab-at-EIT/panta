/// VTK 私有场景构建：窗口视口与硬件离屏基准共用相同几何、材质和相机配置。
#pragma once

#include <memory>
#include <span>
#include <vector>
#include <vtkSmartPointer.h>

class vtkActor;
class QString;
class vtkMapper;
class vtkPolyData;
class vtkRenderWindow;
class vtkWebGPURenderer;

namespace panta::visualization {
struct SurfaceMeshSnapshot;

void style_surface_material(vtkActor& actor, bool neutral);

/// 更换色图并保留 CPU 数据。已显示的 mapper 传入所属窗口，首次设置传空。
void apply_result_colormap(vtkMapper& mapper, const QString& id, vtkRenderWindow* window);

/// GUI 线程调用。调用方保证几何相同，mapper 保留点、面和法线，只替换标量数组。
/// 无 vtkPolyData 输入时返回 false，由调用方重建 mapper。
bool update_primitive_scalars(vtkMapper& mapper, const SurfaceMeshSnapshot& mesh,
                              const QString& colormap_id);
/// 从完整图层几何生成轻量的过滤 polydata，共享点与点属性，只复制可见面的连接和单元属性。
vtkSmartPointer<vtkPolyData> filter_surface_layers(vtkPolyData& base,
                                                   const SurfaceMeshSnapshot& mesh,
                                                   std::span<const std::size_t> hidden_layers);

/// GUI 线程调用，actor 非空，window 可空。有窗口时先释放旧 mapper 的图形资源。
/// 空 mesh 仅在 show_welcome 为真时创建欢迎几何。
void replace_primitive_geometry(vtkActor* actor, vtkRenderWindow* window,
                                const std::shared_ptr<const SurfaceMeshSnapshot>& mesh,
                                bool show_welcome, const QString& result_colormap_id,
                                vtkSmartPointer<vtkPolyData>* base_mesh = nullptr,
                                std::span<const std::size_t> hidden_layers = {});
/// 按可见模型的包围盒适配当前投影。aspect 和 fit_margin 必须为正。
void fit_primitive_camera(vtkWebGPURenderer* renderer, vtkActor* actor, double aspect,
                          double fit_margin, bool reset_orientation);
} // namespace panta::visualization
