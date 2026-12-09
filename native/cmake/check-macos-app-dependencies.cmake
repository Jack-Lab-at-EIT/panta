# Qt 部署和签名完成后只读扫描 Mach-O。签名完整的包仍可能缺一项传递依赖。
# cmake-lint 0.6 不认识 file(GET_RUNTIME_DEPENDENCIES) 和 file(REAL_PATH)。
# cmake-lint: disable=E1126
if(POLICY CMP0207)
  cmake_policy(SET CMP0207 NEW)
endif()

set(_panta_bundle "$ENV{DESTDIR}${CMAKE_INSTALL_PREFIX}/panta.app")
set(_panta_app_executable "${_panta_bundle}/Contents/MacOS/panta")
file(
  GLOB_RECURSE _panta_plugins
  LIST_DIRECTORIES false
  "${_panta_bundle}/Contents/PlugIns/*.dylib")
file(
  GET_RUNTIME_DEPENDENCIES
  EXECUTABLES
  "${_panta_app_executable}"
  "${_panta_bundle}/Contents/MacOS/panta-mesh-worker"
  MODULES
  ${_panta_plugins}
  BUNDLE_EXECUTABLE
  "${_panta_app_executable}"
  PRE_EXCLUDE_REGEXES
  "^/System/Library/"
  "^/usr/lib/"
  RESOLVED_DEPENDENCIES_VAR
  _panta_runtime_libraries
  UNRESOLVED_DEPENDENCIES_VAR
  _panta_missing_libraries)

if(_panta_missing_libraries)
  message(FATAL_ERROR "macOS 安装包缺少动态库：${_panta_missing_libraries}")
endif()

file(REAL_PATH "${_panta_bundle}" _panta_bundle_root)
foreach(_panta_library IN LISTS _panta_runtime_libraries)
  file(REAL_PATH "${_panta_library}" _panta_library_path)
  cmake_path(IS_PREFIX _panta_bundle_root "${_panta_library_path}" NORMALIZE
             _panta_library_packaged)
  if(NOT _panta_library_packaged)
    message(FATAL_ERROR "macOS 安装包引用包外动态库：${_panta_library}")
  endif()
endforeach()

execute_process(COMMAND /usr/bin/codesign --verify --deep --strict "${_panta_bundle}"
                        COMMAND_ERROR_IS_FATAL ANY)
