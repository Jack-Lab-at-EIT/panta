# VTK 原生视口模块（任务 007）：Panta.Visualization 静态 QML 模块。
# CaeViewport（应用/QML 面，零第三方类型）在 include/panta/visualization/；
# VTK 专属代码收敛在 src/vtk/ 适配器（standards/vtk.md：VTK 不是公共 API）。
# VTK targets 由 native 根目录供给；模块链接显式最小集，其余依赖经 imported target 传递。

# 先声明 STATIC 库，qt_add_qml_module 才会生成静态 plugin（与 bridge 同型）。
# qt_add_qml_module 按 URI 自动创建别名 panta::visualization，无需手动。
add_library(panta_visualization STATIC)

# 公共头按 panta/<module>/<header>.hpp 布局（与 panta/foundation 同型）；
# include 目录必须在 qt_add_qml_module 之前声明——QML 类型注册的 include
# 形式按当时已声明的目标 include 目录推断。
target_include_directories(panta_visualization PUBLIC include)
target_include_directories(panta_visualization PRIVATE src include/panta/visualization)

qt_add_qml_module(
  panta_visualization
  URI
  Panta.Visualization
  VERSION
  1.0
  # 与 URI target path 对齐（qmllint import 解析依赖该布局，与 bridge 同型）。
  OUTPUT_DIRECTORY
  "${CMAKE_BINARY_DIR}/Panta/Visualization"
  SOURCES
  include/panta/visualization/cae_viewport.hpp
  include/panta/visualization/render_scene.hpp
  include/panta/visualization/mesh_source.hpp
  include/panta/visualization/viewport_backend.hpp
  src/cae_viewport.cpp
  src/result_colormap.cpp
  src/vtk/viewport/vtk_viewport.hpp
  src/vtk/viewport/vtk_viewport.cpp
  src/vtk/navigation/viewport_camera.cpp
  src/vtk/navigation/viewport_camera.hpp
  src/vtk/navigation/viewport_input.cpp
  src/vtk/navigation/viewport_input.hpp
  src/vtk/navigation/viewport_navigation_overlay.cpp
  src/vtk/navigation/viewport_navigation_overlay.hpp
  src/vtk/navigation/viewport_orientation.cpp
  src/vtk/navigation/viewport_orientation.hpp
  src/vtk/scene/gate_overlay.cpp
  src/vtk/scene/gate_overlay.hpp
  src/vtk/scene/primitive_scene.cpp
  src/vtk/scene/primitive_scene.hpp
  src/vtk/scene/surface_mesh.cpp
  src/vtk/scene/surface_mesh.hpp
  src/vtk/welcome/welcome_scene.cpp
  src/vtk/welcome/welcome_scene.hpp
  src/vtk/platform/vtk_native_surface.hpp)
if(APPLE)
  target_sources(panta_visualization PRIVATE src/vtk/platform/vtk_native_surface.mm)
elseif(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  target_sources(panta_visualization PRIVATE src/vtk/platform/vtk_native_surface_wayland.cpp
                                             src/vtk/platform/vtk_viewport_wayland_input.cpp)
else()
  target_sources(panta_visualization PRIVATE src/vtk/platform/vtk_native_surface.cpp)
endif()
add_library(panta::visualization ALIAS panta_visualization)
panta_native_defaults(panta_visualization)
# Linux embeds VTK in a Wayland subsurface instead of rendering into the
# top-level Qt surface, so the bridge also links the Wayland client protocol.
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  find_package(PkgConfig REQUIRED)
  pkg_check_modules(WAYLAND_CLIENT REQUIRED IMPORTED_TARGET wayland-client)
  pkg_get_variable(wayland_protocols_dir wayland-protocols pkgdatadir)
  find_program(WAYLAND_SCANNER_EXECUTABLE NAMES wayland-scanner REQUIRED)
  set(viewporter_xml "${wayland_protocols_dir}/stable/viewporter/viewporter.xml")
  if(NOT EXISTS "${viewporter_xml}")
    message(FATAL_ERROR "缺少 wayland-protocols 的 viewporter XML：${viewporter_xml}")
  endif()
  set(viewporter_header "${CMAKE_CURRENT_BINARY_DIR}/panta-viewporter-client.h")
  set(viewporter_source "${CMAKE_CURRENT_BINARY_DIR}/panta-viewporter.c")
  add_custom_command(
    OUTPUT "${viewporter_header}" "${viewporter_source}"
    COMMAND "${WAYLAND_SCANNER_EXECUTABLE}" client-header "${viewporter_xml}" "${viewporter_header}"
    COMMAND "${WAYLAND_SCANNER_EXECUTABLE}" private-code "${viewporter_xml}" "${viewporter_source}"
    DEPENDS "${viewporter_xml}"
    COMMENT "生成 Wayland viewporter 客户端协议"
    VERBATIM)
  target_sources(panta_visualization PRIVATE "${viewporter_header}" "${viewporter_source}")
  target_include_directories(panta_visualization PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
endif()
# WebGPU/hardware-window 路径不依赖 Qt VTK GUI 或 OpenGL scenegraph；
# 字形、法线和面内文本几何所需的 RenderingFreeType/FiltersCore/FiltersGeneral 与
# FiltersSources 显式列出；Dawn 由 RenderingWebGPU 的接口依赖提供。公共头只有
# Qt 类型，VTK/Dawn 仅为模块内部消费——PRIVATE 链接避免第三方 include
# 路径泄漏给消费方（静态库符号仍经 LINK_ONLY 传播给最终链接者）；
# Qt6::Quick 对应公共头的 QQuickItem 基类，保持 PUBLIC。
target_link_libraries(
  panta_visualization
  PRIVATE VTK::RenderingWebGPU
          VTK::RenderingUI
          VTK::RenderingCore
          VTK::RenderingFreeType
          VTK::FiltersCore
          VTK::FiltersGeneral
          VTK::FiltersSources
  PUBLIC Qt6::Quick)
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  target_link_libraries(panta_visualization PRIVATE PkgConfig::WAYLAND_CLIENT)
endif()
# VTK::RenderingWebGPU 声明需要模块自动初始化；否则 render window 能创建并提交帧，
# 但 WebGPU renderer/mapper 的实现工厂不会注册，场景会保持空白。
vtk_module_autoinit(
  TARGETS
  panta_visualization
  MODULES
  VTK::RenderingWebGPU
  VTK::RenderingUI
  VTK::RenderingCore
  VTK::RenderingFreeType
  VTK::FiltersCore
  VTK::FiltersGeneral
  VTK::FiltersSources)

if(BUILD_TESTING)
  # 纯原生测试复用静态归档，无需 QML 模块接口传播的资源初始化对象。
  # 在库所属目录声明依赖，保留 PkgConfig::WAYLAND_CLIENT 等目录内目标。
  add_library(panta_visualization_native_test_support INTERFACE)
  add_dependencies(panta_visualization_native_test_support panta_visualization)
  get_target_property(_visualization_link_libraries panta_visualization LINK_LIBRARIES)
  target_include_directories(
    panta_visualization_native_test_support
    INTERFACE "$<TARGET_PROPERTY:panta_visualization,INTERFACE_INCLUDE_DIRECTORIES>")
  target_link_libraries(
    panta_visualization_native_test_support INTERFACE "$<TARGET_FILE:panta_visualization>"
                                                      ${_visualization_link_libraries})

  foreach(_test IN ITEMS welcome_wordmark_test welcome_scene_test viewport_navigation_test
                         primitive_scene_test)
    add_executable(panta_${_test} ../../tests/cpp/visualization/${_test}.cpp)
    panta_native_defaults(panta_${_test})
    target_include_directories(panta_${_test} PRIVATE src/vtk)
    target_link_libraries(panta_${_test} PRIVATE panta_visualization_native_test_support Qt6::Test
                                                 VTK::CommonDataModel)
  endforeach()
  target_link_libraries(panta_primitive_scene_test PRIVATE panta::vtk_io VTK::RenderingCore
                                                           VTK::RenderingWebGPU)
  panta_add_qml_test(Visualization.PrimitiveScene panta_primitive_scene_test visualization)
  panta_add_qml_test(Visualization.WelcomeWordmark panta_welcome_wordmark_test visualization)
  panta_add_qml_test(Visualization.WelcomeScene panta_welcome_scene_test visualization)
  panta_add_qml_test(Visualization.ViewportNavigation panta_viewport_navigation_test visualization)
  if(APPLE)
    add_executable(panta_native_surface_lifecycle_test
                   ../../tests/cpp/visualization/native_surface_lifecycle_test.mm)
    panta_native_defaults(panta_native_surface_lifecycle_test)
    target_include_directories(panta_native_surface_lifecycle_test PRIVATE src/vtk)
    target_link_libraries(
      panta_native_surface_lifecycle_test PRIVATE panta_visualization_native_test_support Qt6::Test
                                                  VTK::RenderingUI)
    panta_add_qml_test(Visualization.NativeSurfaceLifecycle panta_native_surface_lifecycle_test
                       visualization)
  endif()
endif()
