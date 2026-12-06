# 无头 VTK XML 文件交换适配层（任务 182）：仅链接 VTK::IOXML 与 VTK::IOXMLParser，
# 不依赖 Qt6 或 WebGPU 渲染后端，供文件交换路径独立消费。
add_library(panta_vtk_io STATIC src/vtu_import.cpp)
add_library(panta::vtk_io ALIAS panta_vtk_io)
panta_native_defaults(panta_vtk_io)

target_include_directories(panta_vtk_io PUBLIC include)
target_link_libraries(panta_vtk_io PRIVATE VTK::IOXML VTK::IOXMLParser)

if(BUILD_TESTING)
  include(GoogleTest)
  add_executable(panta_vtk_io_vtu_import_test ../../tests/cpp/vtk-io/vtu_import_test.cpp)
  panta_native_defaults(panta_vtk_io_vtu_import_test)
  target_link_libraries(panta_vtk_io_vtu_import_test PRIVATE panta::vtk_io GTest::gtest_main)
  gtest_discover_tests(panta_vtk_io_vtu_import_test DISCOVERY_TIMEOUT 120 PROPERTIES LABELS vtk-io)
endif()
