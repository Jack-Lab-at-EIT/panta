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
  if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
    # libgmsh 从自身的 $ORIGIN 解析 OCCT 传递依赖。仅在构建树中将两套库放在一起，
    # 复用托管 OCCT 文件，避免改变 SDK 缓存或依赖调用者的 LD_LIBRARY_PATH。
    set(_panta_mesh_sdk_runtime "${CMAKE_CURRENT_BINARY_DIR}/sdk-runtime")
    file(REMOVE_RECURSE "${_panta_mesh_sdk_runtime}")
    file(MAKE_DIRECTORY "${_panta_mesh_sdk_runtime}")
    file(
      COPY ${PANTA_GMSH_RUNTIME_FILES}
      DESTINATION "${_panta_mesh_sdk_runtime}"
      FOLLOW_SYMLINK_CHAIN)
    foreach(_panta_library IN LISTS PANTA_OCCT_RUNTIME_FILES)
      get_filename_component(_panta_library_name "${_panta_library}" NAME)
      file(CREATE_LINK "${_panta_library}" "${_panta_mesh_sdk_runtime}/${_panta_library_name}"
           SYMBOLIC)
    endforeach()
    set_target_properties(panta_mesh PROPERTIES BUILD_RPATH "${_panta_mesh_sdk_runtime}")
  endif()
  set_target_properties(panta_mesh PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${_panta_worker_output}")
endif()
