#include "viewport_navigation_overlay.hpp"

#include <QSize>
#include <array>
#include <cmath>
#include <cstddef>
#include <initializer_list>
#include <optional>
#include <vtkActor.h>
#include <vtkCamera.h>
#include <vtkCellArray.h>
#include <vtkNew.h>
#include <vtkPoints.h>
#include <vtkPolyData.h>
#include <vtkPolyDataMapper.h>
#include <vtkProperty.h>
#include <vtkRenderWindow.h>
#include <vtkRenderer.h>
#include <vtkSmartPointer.h>
#include <vtkType.h>

namespace panta::visualization {
namespace {

constexpr int kButtonSize = 30;
constexpr int kInset = 12;
constexpr int kHeight = 102;
// Y 从 framebuffer 底部起算，重置和投影按钮之间多留一档间距。
constexpr std::array<int, 3> kBottoms = {72, 34, 0};
constexpr std::array kButtons = {NavigationButton::ResetView, NavigationButton::Perspective,
                                 NavigationButton::Orthographic};

using Point = std::array<double, 2>;
using Path = std::initializer_list<Point>;
using Paths = std::initializer_list<Path>;
constexpr Path kFace = {{1, 1}, {1, 29}, {29, 29}, {29, 1}};
constexpr Path kBorder = {{1, 1}, {1, 29}, {29, 29}, {29, 1}, {1, 1}};

vtkSmartPointer<vtkActor> make_shape(int bottom, Paths paths, bool filled) {
    vtkNew<vtkPoints> points;
    vtkNew<vtkCellArray> cells;
    for (const Path& path : paths) {
        cells->InsertNextCell(static_cast<int>(path.size()));
        for (const auto& [x, y] : path) {
            const vtkIdType index = points->InsertNextPoint(x, bottom + kButtonSize - y, 0.0);
            cells->InsertCellPoint(index);
        }
    }
    vtkNew<vtkPolyData> geometry;
    geometry->SetPoints(points);
    if (filled) {
        geometry->SetPolys(cells);
    } else {
        geometry->SetLines(cells);
    }
    vtkNew<vtkPolyDataMapper> mapper;
    mapper->SetInputData(geometry);
    auto actor = vtkSmartPointer<vtkActor>::New();
    actor->SetMapper(mapper);
    actor->GetProperty()->LightingOff();
    return actor;
}

vtkSmartPointer<vtkActor> make_icon(NavigationButton button, int bottom) {
    switch (button) {
    case NavigationButton::ResetView:
        return make_shape(
            bottom,
            {{{8, 15}, {15, 8}, {22, 15}},
             {{10, 13}, {10, 22}, {14, 22}, {14, 17}, {17, 17}, {17, 22}, {20, 22}, {20, 13}}},
            false);
    case NavigationButton::Perspective:
        return make_shape(
            bottom,
            {{{8, 11}, {15, 8}, {22, 11}, {22, 19}, {15, 22}, {8, 19}, {8, 11}, {15, 14}, {22, 11}},
             {{15, 14}, {15, 22}}},
            false);
    case NavigationButton::Orthographic:
        return make_shape(
            bottom,
            {{{8, 12}, {18, 12}, {18, 22}, {8, 22}, {8, 12}, {12, 8}, {22, 8}, {22, 18}, {18, 22}},
             {{18, 12}, {22, 8}}},
            false);
    }
    return nullptr;
}

} // namespace

void ViewportNavigationOverlay::attach(vtkRenderWindow* window) {
    renderer_ = vtkSmartPointer<vtkRenderer>::New();
    // 非零层保留场景颜色。保留默认深度清理，以免模型遮住悬浮按钮。
    renderer_->SetLayer(1);
    renderer_->InteractiveOff();
    renderer_->DrawOff();
    auto* camera = renderer_->GetActiveCamera();
    camera->SetPosition(kButtonSize / 2.0, kHeight / 2.0, 10.0);
    camera->SetFocalPoint(kButtonSize / 2.0, kHeight / 2.0, 0.0);
    camera->SetParallelProjection(true);
    camera->SetParallelScale(kHeight / 2.0);
    camera->SetClippingRange(0.1, 20.0);

    // 用固定材质绘制选中态，避免切换时复用 WebGPU 的半透明绘制状态。
    selected_face_ = make_shape(0, {kFace}, true);
    selected_face_->GetProperty()->SetColor(0.89, 0.94, 0.99);
    selected_border_ = make_shape(0, {kBorder}, false);
    selected_border_->GetProperty()->SetColor(0.16, 0.44, 0.85);
    renderer_->AddActor(selected_face_);
    renderer_->AddActor(selected_border_);
    for (std::size_t i = 0; i < kButtons.size(); ++i) {
        faces_[i] = make_shape(kBottoms[i], {kFace}, true);
        faces_[i]->GetProperty()->SetColor(1.0, 1.0, 1.0);
        faces_[i]->GetProperty()->SetOpacity(0.88);
        borders_[i] = make_shape(kBottoms[i], {kBorder}, false);
        borders_[i]->GetProperty()->SetColor(0.68, 0.73, 0.79);
        borders_[i]->SetPosition(0.0, 0.0, 0.1);
        auto icon = make_icon(kButtons[i], kBottoms[i]);
        icon->SetPosition(0.0, 0.0, 0.2);
        icon->GetProperty()->SetColor(0.24, 0.39, 0.59);
        icon->GetProperty()->SetLineWidth(2.0);
        renderer_->AddActor(faces_[i]);
        renderer_->AddActor(borders_[i]);
        renderer_->AddActor(icon);
    }
    window->AddRenderer(renderer_);
}

void ViewportNavigationOverlay::detach(vtkRenderWindow* window) {
    if (renderer_ != nullptr) {
        window->RemoveRenderer(renderer_);
    }
    renderer_ = nullptr;
    faces_ = {};
    borders_ = {};
    selected_face_ = nullptr;
    selected_border_ = nullptr;
    pixel_bounds_ = {};
}

void ViewportNavigationOverlay::update(QSize pixel_size, double pixel_ratio, bool show,
                                       bool perspective) {
    const int width = pixel_size.width();
    const int height = pixel_size.height();
    const int button_width = static_cast<int>(std::lround(kButtonSize * pixel_ratio));
    const int group_height = static_cast<int>(std::lround(kHeight * pixel_ratio));
    const int inset = static_cast<int>(std::lround(kInset * pixel_ratio));
    // 上下角分别已有方向立方体和坐标轴，中央区域不足时保留顶部工具栏入口。
    show = show && width > button_width + inset && height * 0.52 >= group_height;
    renderer_->SetDraw(show);
    if (!show) {
        pixel_bounds_ = {};
        return;
    }
    const int right = width - inset;
    const int left = right - button_width;
    const int bottom = (height - group_height) / 2;
    pixel_bounds_ = {left, bottom, button_width, group_height};
    renderer_->SetViewport(static_cast<double>(left) / width, static_cast<double>(bottom) / height,
                           static_cast<double>(right) / width,
                           static_cast<double>(bottom + group_height) / height);
    const NavigationButton selected =
        perspective ? NavigationButton::Perspective : NavigationButton::Orthographic;
    for (std::size_t i = 0; i < kButtons.size(); ++i) {
        const bool active = kButtons[i] == selected;
        faces_[i]->SetVisibility(!active);
        borders_[i]->SetVisibility(!active);
        if (active) {
            selected_face_->SetPosition(0.0, kBottoms[i], 0.0);
            selected_border_->SetPosition(0.0, kBottoms[i], 0.1);
        }
    }
}

std::optional<NavigationButton> ViewportNavigationOverlay::button_at(int x, int y) const {
    if (!pixel_bounds_.contains(x, y)) {
        return std::nullopt;
    }
    const double local_y =
        (y - pixel_bounds_.y()) * static_cast<double>(kHeight) / pixel_bounds_.height();
    for (std::size_t i = 0; i < kButtons.size(); ++i) {
        if (local_y >= kBottoms[i] && local_y < kBottoms[i] + kButtonSize) {
            return kButtons[i];
        }
    }
    return std::nullopt;
}

} // namespace panta::visualization
