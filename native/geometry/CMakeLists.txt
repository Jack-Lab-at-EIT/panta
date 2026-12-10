# geometry 的自有几何契约和 STEP、IGES 适配器。
# OCCT 类型限定在 src/occt/ 和复用其原生形状的网格 worker，公共头保持独立。

add_library(panta_geometry STATIC)
add_library(panta::geometry ALIAS panta_geometry)

target_include_directories(panta_geometry PUBLIC include)

target_sources(
  panta_geometry
  PRIVATE include/panta/geometry/geometry_import.hpp
          src/occt/geometry_asset.cpp
          src/occt/geometry_repair.cpp
          src/occt/iges_reader.cpp
          src/occt/shape_repository.cpp
          src/occt/step_layers.cpp
          src/occt/step_reader.cpp)

panta_native_defaults(panta_geometry)
# TKDESTEP 覆盖 STEPControl 读取与 STEP 单位实体；拓扑遍历/包围盒工具
# （TKBRep/TKTopAlgo/TKMath）经其 imported target 传递依赖解析。
target_link_libraries(panta_geometry PRIVATE TKernel TKDEIGES TKDESTEP TKMesh TKBool TKBO)

# 私有静态适配器编入应用，通过应用依赖扫描交付运行库。
if(BUILD_TESTING)
  # 夹具根（可分发 STEP、IGES 样例，来源/单位/预期见 tests/fixtures/geometry/）。
  get_filename_component(_panta_geometry_fixture_dir
                         "${CMAKE_CURRENT_SOURCE_DIR}/../../tests/fixtures/geometry" ABSOLUTE)
  add_executable(
    panta_geometry_import_test
    ../../tests/cpp/geometry/step_import_test.cpp ../../tests/cpp/geometry/iges_import_test.cpp
    ../../tests/cpp/geometry/geometry_repair_test.cpp)
  panta_native_defaults(panta_geometry_import_test)
  target_include_directories(panta_geometry_import_test PRIVATE src/occt)
  # 几何夹具直接创建 OCCT 实体，由 SDK target 提供各平台的头文件路径与链接库。
  target_link_libraries(panta_geometry_import_test PRIVATE panta::geometry GTest::gtest_main TKBRep
                                                           TKTopAlgo TKPrim)
  # 裸路径（不带引号）：编译数据库里的引号转义会被 cppcheck 误读为宏值
  # 的一部分导致语法错误；测试代码内用字符串化宏还原字面量。
  target_compile_definitions(panta_geometry_import_test
                             PRIVATE PANTA_GEOMETRY_FIXTURE_DIR=${_panta_geometry_fixture_dir})
  # DISCOVERY_TIMEOUT：sanitizer（TSan）运行时初始化数秒，默认 5s 会在并行
  # discovery 时超时。
  gtest_discover_tests(panta_geometry_import_test DISCOVERY_TIMEOUT 120 PROPERTIES LABELS geometry)
endif()
