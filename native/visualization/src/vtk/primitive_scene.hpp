/// VTK 私有场景构建：窗口视口与硬件离屏基准共用相同几何、材质和相机配置。
#pragma once

#include <memory>

class vtkActor;
class vtkRenderWindow;
class vtkWebGPURenderer;

namespace panta::visualization {
struct SurfaceMeshSnapshot;

void style_surface_material(vtkActor& actor, bool neutral);

/// GUI 线程调用，actor 非空，window 可空。有窗口时先释放旧 mapper 的图形资源。
/// 空 mesh 仅在 show_welcome 为真时创建欢迎几何。
void replace_primitive_geometry(vtkActor* actor, vtkRenderWindow* window,
                                const std::shared_ptr<const SurfaceMeshSnapshot>& mesh,
                                bool show_welcome);
/// 使用 actor 的有效包围盒配置透视相机；aspect 和 fit_margin 必须为正。
void configure_default_camera(vtkWebGPURenderer* renderer, vtkActor* actor, double aspect,
                              double fit_margin);
} // namespace panta::visualization
