# 单次网格计算的入口。Gmsh 及 OCCT 原生形状只在这个子进程中交接。
add_executable(panta_mesh src/worker_entry.cpp)
set_target_properties(panta_mesh PROPERTIES OUTPUT_NAME panta-mesh-worker AUTOMOC OFF)
panta_native_defaults(panta_mesh)
target_include_directories(panta_mesh PRIVATE ../geometry/src/occt "${PANTA_FFI_INCLUDE_DIR}"
                                              "${CMAKE_SOURCE_DIR}/../crates/panta-ffi/include")
target_link_libraries(panta_mesh PRIVATE panta::geometry TKBRep gmsh::shared
                                         ${PANTA_FFI_LINK_LIBRARIES})

# Windows 继承 Qt 为应用和 DLL 设定的构建输出目录。
if(NOT WIN32)
  set(_panta_worker_output "${CMAKE_BINARY_DIR}/app")
  if(CMAKE_CONFIGURATION_TYPES)
    string(APPEND _panta_worker_output "/$<CONFIG>")
  endif()
  if(APPLE)
    string(APPEND _panta_worker_output "/panta.app/Contents/MacOS")
    # 用链接阶段裁剪避免重复携带桌面 FFI 代码。
    target_link_options(panta_mesh PRIVATE "LINKER:-dead_strip")
    set_target_properties(panta_mesh PROPERTIES INSTALL_RPATH "@executable_path/../Frameworks")
  elseif(UNIX)
    set_target_properties(panta_mesh PROPERTIES INSTALL_RPATH "$ORIGIN/../lib")
  endif()
  set_target_properties(panta_mesh PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${_panta_worker_output}")
endif()
