# C++ ViewModel 静态库，同时作为 Panta.Bridge QML 模块的 backing target。
# qt_add_qml_module 生成 typeinfo 和静态 plugin，应用通过 Panta.Shell 的
# TARGET 依赖导入 plugin；不在 main.cpp 里维护第二套手动注册入口。
if(UNIX AND NOT APPLE)
  # Qt Linux 预编译工具的 qtpaths 依赖其构建时 ICU ABI；当前官方归档面向
  # RHEL9，而 Ubuntu runner 没有同版本运行库。qmlls.build.ini 只是 IDE 辅助
  # 文件，不影响 typeinfo、qmlcachegen 或运行时，因此在 Linux 跳过它。
  set(PANTA_QML_MODULE_OPTIONS __QT_INTERNAL_NO_GENERATE_QMLLS_BUILD_INI)
endif()

add_library(panta_bridge STATIC)
add_library(panta::bridge ALIAS panta_bridge)

qt_add_qml_module(
  panta_bridge
  URI
  Panta.Bridge
  VERSION
  1.0
  OUTPUT_DIRECTORY
  "${CMAKE_BINARY_DIR}/Panta/Bridge"
  ${PANTA_QML_MODULE_OPTIONS}
  SOURCES
  src/file_exchange_backend.hpp
  src/file_exchange_backend.cpp
  src/file_export_controller.hpp
  src/file_export_controller.cpp
  src/fill_controller.hpp
  src/fill_controller.cpp
  src/fill_gate.cpp
  src/fill_log_formatter.hpp
  src/fill_log_formatter.cpp
  src/import_interaction_controller.hpp
  src/import_interaction_controller.cpp
  src/settings.hpp
  src/settings.cpp
  src/path_host.hpp
  src/path_host.cpp
  src/project_view_model.hpp
  src/project_view_model.cpp
  src/project_import.cpp
  src/project_display.cpp
  src/project_geometry_repair.cpp
  src/project_layers.cpp
  src/project_plan_settings.cpp
  src/project_volume_mesh.cpp
  src/project_workspace.cpp
  src/vtu_result_controller.hpp
  src/vtu_result_controller.cpp)
panta_native_defaults(panta_bridge)
target_include_directories(panta_bridge PUBLIC src)
# 公共头（project_view_model.hpp 等）使用 rust::Box<...>，需公开 PANTA_FFI_INCLUDE_DIR
# 以提供 <rust/cxx.h>；手写支持头 panta/ffi.hpp 收窄为 PRIVATE，避免暴露给上层目标。
target_include_directories(panta_bridge PUBLIC "${PANTA_FFI_INCLUDE_DIR}")
target_include_directories(panta_bridge PRIVATE "${CMAKE_SOURCE_DIR}/../crates/panta-ffi/include")
target_link_libraries(
  panta_bridge
  PUBLIC Qt6::Core Qt6::Qml Qt6::StateMachine panta::visualization panta::qt_adapter
         ${PANTA_FFI_LINK_LIBRARIES}
  PRIVATE panta::geometry panta::vtk_io)

if(BUILD_TESTING)
  include(GoogleTest)
  # 路径宿主和 ViewModel 只使用原生归档；QML 资源会在 Windows ASan 枚举用例前
  # 静态注册。两个模块保留各自目录内的链接依赖。
  add_library(panta_bridge_native_test_support INTERFACE)
  add_dependencies(panta_bridge_native_test_support panta_bridge)
  get_target_property(_bridge_link_libraries panta_bridge LINK_LIBRARIES)
  list(TRANSFORM _bridge_link_libraries REPLACE "^panta::visualization$"
                                                panta_visualization_native_test_support)
  target_include_directories(
    panta_bridge_native_test_support
    INTERFACE "$<TARGET_PROPERTY:panta_bridge,INTERFACE_INCLUDE_DIRECTORIES>"
              "${PANTA_FFI_INCLUDE_DIR}" "${CMAKE_SOURCE_DIR}/../crates/panta-ffi/include")
  target_link_libraries(panta_bridge_native_test_support INTERFACE "$<TARGET_FILE:panta_bridge>"
                                                                   ${_bridge_link_libraries})

  # 路径宿主测试覆盖标准目录注入、cwd 无关、拒绝矩阵、file URL 与
  # 非 Unicode 策略；symlink 用例仅在 Unix 编译（Windows junction 记录待测）。
  add_executable(panta_bridge_path_host_test ../../tests/cpp/bridge/path_host_test.cpp)
  panta_native_defaults(panta_bridge_path_host_test)
  target_link_libraries(panta_bridge_path_host_test PRIVATE panta_bridge_native_test_support
                                                            GTest::gtest Qt6::Test)
  gtest_discover_tests(panta_bridge_path_host_test DISCOVERY_TIMEOUT 120 PROPERTIES LABELS bridge)

  add_executable(
    panta_bridge_project_view_model_test
    ../../tests/cpp/bridge/project_view_model_test.cpp
    ../../tests/cpp/bridge/file_exchange_test.cpp ../../tests/cpp/bridge/fill_controller_test.cpp)
  panta_native_defaults(panta_bridge_project_view_model_test)
  target_include_directories(panta_bridge_project_view_model_test PRIVATE ../../tests/support/qt)
  get_filename_component(_panta_bridge_geometry_fixtures
                         "${CMAKE_CURRENT_SOURCE_DIR}/../../tests/fixtures/geometry" ABSOLUTE)
  get_filename_component(_panta_bridge_vtk_io_fixtures
                         "${CMAKE_CURRENT_SOURCE_DIR}/../../tests/fixtures/vtk-io" ABSOLUTE)
  target_compile_definitions(
    panta_bridge_project_view_model_test
    PRIVATE PANTA_BRIDGE_GEOMETRY_FIXTURES=${_panta_bridge_geometry_fixtures}
            PANTA_BRIDGE_VTK_IO_FIXTURES=${_panta_bridge_vtk_io_fixtures})
  target_link_libraries(panta_bridge_project_view_model_test
                        PRIVATE panta_bridge_native_test_support GTest::gtest Qt6::Test)
  add_dependencies(panta_bridge_project_view_model_test panta_native_app)
  gtest_discover_tests(
    panta_bridge_project_view_model_test DISCOVERY_TIMEOUT 120
    PROPERTIES LABELS bridge ENVIRONMENT "PANTA_MESH_WORKER_EXECUTABLE=$<TARGET_FILE:panta_mesh>")

  add_executable(panta_bridge_settings_test ../../tests/cpp/bridge/settings_test.cpp)
  panta_native_defaults(panta_bridge_settings_test)
  target_link_libraries(panta_bridge_settings_test PRIVATE panta::bridge panta::i18n Qt6::Test)
  # 该测试加载 QML 引擎。TSan 和 Windows ASan 因第三方运行时边界过滤 Qml.*。
  # QtTest/add_test 允许
  # CTest 直接过滤用例，无需启动程序来枚举。
  panta_add_qml_test(Qml.SettingsLanguageSwitch panta_bridge_settings_test bridge)
endif()
