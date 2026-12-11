# native 层版本须与根 Cargo.toml 的 workspace.package.version 保持一致；
# 任务 004 的 launcher 诊断将依赖这一致性。3.22 是本树用到的 presets
# schema 3（build/test presets）所需的最低版本，不随在线文档的最新版浮动。
cmake_minimum_required(VERSION 3.22)
if(POLICY CMP0141)
  cmake_policy(SET CMP0141 NEW)
endif()
if(CMAKE_HOST_APPLE
   AND NOT DEFINED CMAKE_OSX_DEPLOYMENT_TARGET
   AND "$ENV{MACOSX_DEPLOYMENT_TARGET}" STREQUAL "")
  set(CMAKE_OSX_DEPLOYMENT_TARGET
      "14.4"
      CACHE STRING "macOS deployment target")
endif()
project(
  panta_native
  VERSION 0.1.0
  LANGUAGES C CXX)

if(APPLE AND CMAKE_OSX_DEPLOYMENT_TARGET VERSION_LESS "14.4")
  message(FATAL_ERROR "托管 Qt 要求 CMAKE_OSX_DEPLOYMENT_TARGET >= 14.4")
endif()

if(WIN32)
  # 使用与 Windows SDK 资源编译器同目录的 mt.exe 嵌入应用清单。
  get_filename_component(_panta_windows_sdk_bin "${CMAKE_RC_COMPILER}" DIRECTORY)
  set(PANTA_WINDOWS_MANIFEST_TOOL "${_panta_windows_sdk_bin}/mt.exe")
  if(NOT EXISTS "${PANTA_WINDOWS_MANIFEST_TOOL}")
    message(FATAL_ERROR "Windows SDK manifest 工具不存在：${PANTA_WINDOWS_MANIFEST_TOOL}")
  endif()
endif()

option(PANTA_ENABLE_FFI_TEST "Build the CXX Rust/C++ boundary smoke test supplied by Cargo" OFF)
option(PANTA_ENABLE_BRIDGE_MODULE "Build and register the Panta.Bridge QML module" ON)
option(PANTA_ENABLE_COVERAGE "Instrument native C++ targets for LLVM coverage" OFF)
option(PANTA_QUALITY_ONLY "Prepare the native static analysis inputs" OFF)
if(PANTA_QUALITY_ONLY)
  # moc 需要源码与生成头；完整目标的链接依赖由普通构建验证。
  set(CMAKE_AUTOGEN_ORIGIN_DEPENDS OFF)
endif()
option(PANTA_USE_SYSTEM_TOOLS "Use system C and C++ compilers without the pinned LLVM ABI policy"
       OFF)
set(PANTA_LLVM_VERSION
    ""
    CACHE STRING "Expected managed LLVM version")
if(APPLE)
  enable_language(OBJCXX)
endif()

include(cmake/build-policy.cmake)
include(cmake/layering.cmake)

# include(CTest) 定义 BUILD_TESTING 选项（默认 ON）并启用测试；OFF 时不供给
# GoogleTest SDK、不注册测试，供 004 的发布链关闭测试面。
include(CTest)

# 输入错误应在依赖下载之前报告。
if(PANTA_ENABLE_FFI_TEST)
  if(NOT BUILD_TESTING)
    message(FATAL_ERROR "PANTA_ENABLE_FFI_TEST requires BUILD_TESTING=ON")
  endif()
  if(NOT EXISTS "${PANTA_FFI_INCLUDE_DIR}/panta_ffi.h"
     OR NOT EXISTS "${PANTA_FFI_INCLUDE_DIR}/panta_platform_ffi.h"
     OR NOT EXISTS "${PANTA_FFI_INCLUDE_DIR}/panta_export_ffi.h"
     OR NOT EXISTS "${PANTA_FFI_INCLUDE_DIR}/panta_fill_ffi.h"
     OR NOT EXISTS "${PANTA_FFI_INCLUDE_DIR}/panta_step_mesh_ffi.h"
     OR NOT EXISTS "${PANTA_FFI_STATIC_LIB}"
     OR IS_DIRECTORY "${PANTA_FFI_STATIC_LIB}")
    message(
      FATAL_ERROR
        "PANTA_ENABLE_FFI_TEST requires the generated CXX headers and PANTA_FFI_STATIC_LIB; build via Cargo"
    )
  endif()
endif()

# CMake 消费 Cargo 静态库时需显式携带 Rust 标准库的系统链接依赖。
set(PANTA_FFI_LINK_LIBRARIES "${PANTA_FFI_STATIC_LIB}")
if(UNIX)
  find_package(Threads REQUIRED)
  list(APPEND PANTA_FFI_LINK_LIBRARIES Threads::Threads ${CMAKE_DL_LIBS})
elseif(WIN32)
  # Rust 1.100 的 WaitOnAddress / WakeByAddress 由 Windows SDK 提供。
  list(APPEND PANTA_FFI_LINK_LIBRARIES synchronization ws2_32 userenv ntdll)
endif()

# Qt 预编译产物供给（任务 133）：Cargo 使用共享缓存，首次 configure 需联网。
# QT_STAGING 暴露路径供 find_package 和诊断使用。
include(cmake/qt-provision.cmake)
# 同一平台构建的 Qt host tools 与目标库使用同一份锁定 SDK，避免 CMake
# 从系统前缀找到其他 Qt 版本的 qmlcachegen、moc 等工具。
set(QT_HOST_PATH "${QT_STAGING}")
set(Qt6_DIR
    "${QT_STAGING}/lib/cmake/Qt6"
    CACHE PATH "Selected Qt6 package directory" FORCE)
set(_panta_qt_components
    Core
    Gui
    Qml
    Quick
    QuickControls2
    QuickDialogs2
    Svg)
if(BUILD_TESTING)
  list(APPEND _panta_qt_components Test)
endif()
if(PANTA_ENABLE_BRIDGE_MODULE)
  list(APPEND _panta_qt_components StateMachine)
endif()
if(UNIX AND NOT APPLE)
  list(APPEND _panta_qt_components DBus)
endif()
find_package(Qt6 ${PANTA_QT_VERSION} EXACT REQUIRED COMPONENTS ${_panta_qt_components} PATHS
                                                               "${QT_STAGING}" NO_DEFAULT_PATH)
qt_standard_project_setup()
qt_policy(SET QTP0001 NEW)
qt_policy(SET QTP0004 NEW)
qt_policy(SET QTP0005 NEW)

# 预编译 SDK 供给（任务 031）：manifest 登记与 staging 供给 API；VTK/OCCT
# 供应用例引擎，GoogleTest 仅供 BUILD_TESTING；固定制品见
# dependency-acquisition.md，不回退系统库或源码获取。
include(cmake/sdk-provision.cmake)
# Windows 开发裸启运行库部署（任务 083）：依赖 qt-provision 的 QT_STAGING
# 与 sdk-provision 的登记属性，须在两者之后 include。
include(cmake/windows-app-runtime-deployment.cmake)

if(BUILD_TESTING)
  add_test(
    NAME Build.MsvcAbiPolicy
    COMMAND
      "${CMAKE_COMMAND}" "-DTEST_BINARY_DIR=${CMAKE_CURRENT_BINARY_DIR}/abi-policy-test"
      "-DTEST_CXX_COMPILER=${CMAKE_CXX_COMPILER}" "-DTEST_MAKE_PROGRAM=${CMAKE_MAKE_PROGRAM}" -P
      "${CMAKE_CURRENT_SOURCE_DIR}/cmake/tests/check-abi.cmake")
  set_tests_properties(Build.MsvcAbiPolicy PROPERTIES LABELS "build")
  # SDK 供给逻辑（031）用 fixture 归档驱动：不联网（file://）、不编译
  # （consumer 为 project NONE），三平台 CI 与本地同路径。
  add_test(
    NAME Build.SdkProvision
    COMMAND
      "${CMAKE_COMMAND}" "-DTEST_BINARY_DIR=${CMAKE_CURRENT_BINARY_DIR}/sdk-provision-test"
      "-DTEST_MAKE_PROGRAM=${CMAKE_MAKE_PROGRAM}"
      "-DPANTA_SDK_MODULE=${CMAKE_CURRENT_SOURCE_DIR}/cmake/sdk-provision.cmake"
      "-DCONSUMER_SOURCE_DIR=${CMAKE_CURRENT_SOURCE_DIR}/cmake/tests/sdk/consumer" -P
      "${CMAKE_CURRENT_SOURCE_DIR}/cmake/tests/check-sdk-provision.cmake")
  set_tests_properties(Build.SdkProvision PROPERTIES LABELS "build")
  add_test(
    NAME Build.SdkDllDeployment
    COMMAND
      "${CMAKE_COMMAND}" "-DTEST_BINARY_DIR=${CMAKE_CURRENT_BINARY_DIR}/sdk-dll-deployment-test" -P
      "${CMAKE_CURRENT_SOURCE_DIR}/cmake/tests/check-sdk-dll-deployment.cmake")
  set_tests_properties(Build.SdkDllDeployment PROPERTIES LABELS "build")
  # GoogleTest v1.18.0 通过固定 manifest 下载并缓存到共享 SDK 根目录。
  # GMock 所需制品见 ai-docs/standards/dependency-acquisition.md 的 GoogleTest 条目。
  panta_require_sdk(googletest PANTA_GOOGLETEST_STAGING)
endif()

add_subdirectory(foundation)
# QM 编译与资源入口（任务 034）：依赖 Qt 供给的 lrelease 与 Cargo 生成的 TS。
add_subdirectory(i18n)
# OCCT STEP 适配（任务 009、135）：经 031 固定供给消费 OpenCASCADE SDK，
# 无 Qt/QML 依赖。
panta_require_sdk(occt PANTA_OCCT_STAGING)
add_subdirectory(geometry)
# 只有计算子进程链接 Gmsh。它与几何适配共用配对的 OCCT SDK。
panta_require_sdk(gmsh PANTA_GMSH_STAGING)
set(_panta_runtime_sdks occt gmsh)
# VTK 原生视口核心（任务 007）：bridge 经 Panta.Bridge 注册 CaeViewport；
# 诊断构建（AppNoBridge）不带 VTK。
if(PANTA_ENABLE_BRIDGE_MODULE)
  # Qt 的应用依赖扫描从 app 目录遍历视口的链接接口，需要能解析 VTK targets。
  panta_require_sdk(vtk PANTA_VTK_STAGING)
  list(APPEND _panta_runtime_sdks vtk)
endif()

# 安装扫描与开发部署共享同一组已加载 SDK 的运行库。
set(PANTA_RUNTIME_DEPENDENCY_DIRS)
set(PANTA_RUNTIME_SDK_DLLS)
foreach(_panta_sdk IN LISTS _panta_runtime_sdks)
  string(TOUPPER "${_panta_sdk}" _panta_sdk_key)
  set(_panta_sdk_root "${PANTA_${_panta_sdk_key}_STAGING}")
  if(WIN32)
    file(
      GLOB_RECURSE _panta_sdk_runtime_files
      LIST_DIRECTORIES false
      "${_panta_sdk_root}/*.dll")
    list(APPEND PANTA_RUNTIME_SDK_DLLS ${_panta_sdk_runtime_files})
  else()
    file(
      GLOB_RECURSE _panta_sdk_runtime_files
      LIST_DIRECTORIES false
      "${_panta_sdk_root}/*.dylib" "${_panta_sdk_root}/*.so" "${_panta_sdk_root}/*.so.*")
  endif()
  set(PANTA_${_panta_sdk_key}_RUNTIME_FILES "${_panta_sdk_runtime_files}")
  foreach(_panta_sdk_runtime_file IN LISTS _panta_sdk_runtime_files)
    get_filename_component(_panta_sdk_runtime_dir "${_panta_sdk_runtime_file}" DIRECTORY)
    list(APPEND PANTA_RUNTIME_DEPENDENCY_DIRS "${_panta_sdk_runtime_dir}")
  endforeach()
endforeach()
list(REMOVE_DUPLICATES PANTA_RUNTIME_DEPENDENCY_DIRS)

# Windows 测试进程使用当前 CMake 构建树选中的 SDK 版本；共享稳定文件名，
# 供 Cargo 测试与 launcher 按实际 binary dir 读取。空文件表示当前配置无 SDK DLL。
if(WIN32)
  string(REPLACE ";" "\n" _panta_runtime_dependency_dirs_text "${PANTA_RUNTIME_DEPENDENCY_DIRS}")
  file(WRITE "${CMAKE_BINARY_DIR}/panta-runtime-dependency-dirs.txt"
       "${_panta_runtime_dependency_dirs_text}")
endif()

add_subdirectory(mesh)
# Qt 平台服务由 Shell 使用，Bridge 关闭时也须构建；先于 Bridge 声明目标以便解析链接边。
add_subdirectory(qt-adapter)
if(PANTA_ENABLE_BRIDGE_MODULE)
  add_subdirectory(vtk-io)
  add_subdirectory(visualization)
  add_subdirectory(bridge)
endif()

# qml/ 位于仓库根（repository-layout）；二进制目录固定在 native 构建树内。
add_subdirectory("${CMAKE_CURRENT_SOURCE_DIR}/../qml" qml)
add_subdirectory(app)
if(BUILD_TESTING)
  add_subdirectory(performance)
endif()

if(PANTA_ENABLE_FFI_TEST)
  add_subdirectory(ffi)
endif()

# 应用随动态 SDK 库一起部署时也要带上各 SDK 的许可证与制品来源记录。
# 只复制运行时依赖，不把 SDK 头文件、静态库和 CMake 包装进应用安装树。
if(APPLE)
  set(_panta_runtime_resource_dir "panta.app/Contents/Resources")
else()
  set(_panta_runtime_resource_dir "share/panta")
endif()
foreach(_panta_sdk IN LISTS _panta_runtime_sdks)
  string(TOUPPER "${_panta_sdk}" _panta_sdk_key)
  file(TO_CMAKE_PATH "${PANTA_${_panta_sdk_key}_STAGING}" _panta_sdk_root)
  install(
    DIRECTORY "${_panta_sdk_root}/share/licenses/"
    DESTINATION "${_panta_runtime_resource_dir}/licenses"
    COMPONENT Runtime)
  install(
    FILES "${_panta_sdk_root}/panta-sdk.json"
    DESTINATION "${_panta_runtime_resource_dir}/sdk/${_panta_sdk}"
    COMPONENT Runtime)
endforeach()
install(
  FILES "${CMAKE_CURRENT_SOURCE_DIR}/mesh/licenses/GPL-3.0.txt"
        "${CMAKE_CURRENT_SOURCE_DIR}/mesh/licenses/PANTA-WORKER-NOTICE.txt"
  DESTINATION "${_panta_runtime_resource_dir}/licenses/Gmsh"
  COMPONENT Runtime)
install(
  FILES "${CMAKE_CURRENT_SOURCE_DIR}/../LICENSE"
  DESTINATION "${_panta_runtime_resource_dir}/licenses/Panta"
  COMPONENT Runtime)

# Qt 的 SPDX/CycloneDX 文档含运行时依赖逐组件的许可证表达式与来源信息。
string(REPLACE "\\" "/" _panta_qt_staging "${QT_STAGING}")
install(
  DIRECTORY "${_panta_qt_staging}/sbom/"
  DESTINATION "${_panta_runtime_resource_dir}/sbom"
  COMPONENT Runtime
  FILES_MATCHING
  PATTERN "*.spdx.json"
  PATTERN "*.cdx.json")

set(PANTA_NATIVE_INSTALL_CONFIG_DIR lib/cmake/panta-native)

include(CMakePackageConfigHelpers)
configure_package_config_file(
  cmake/panta-native-config.cmake.in "${CMAKE_BINARY_DIR}/cmake/panta-native-config.cmake"
  INSTALL_DESTINATION "${PANTA_NATIVE_INSTALL_CONFIG_DIR}")
write_basic_package_version_file("${CMAKE_BINARY_DIR}/cmake/panta-native-config-version.cmake"
                                 COMPATIBILITY SameMajorVersion)

install(
  EXPORT pantaNativeTargets
  FILE panta-native-targets.cmake
  NAMESPACE panta::
  DESTINATION "${PANTA_NATIVE_INSTALL_CONFIG_DIR}")
install(FILES "${CMAKE_BINARY_DIR}/cmake/panta-native-config.cmake"
              "${CMAKE_BINARY_DIR}/cmake/panta-native-config-version.cmake"
        DESTINATION "${PANTA_NATIVE_INSTALL_CONFIG_DIR}")

# Qt 部署脚本必须在全部 bundle 资源安装后执行。macOS 的部署工具会签名 app；
# 若许可证或 SBOM 随后再写入 bundle，资源封印会失效，Gatekeeper 将拒绝启动。
install(SCRIPT "${PANTA_NATIVE_QML_DEPLOY_SCRIPT}" COMPONENT Runtime)
if(APPLE)
  install(SCRIPT "${CMAKE_CURRENT_SOURCE_DIR}/cmake/check-macos-app-dependencies.cmake"
          COMPONENT Runtime)
endif()

# 等 Qt 的延迟目标创建完成后审计，包括 plugin_init/resource object targets。
if(PANTA_QUALITY_ONLY)
  add_custom_target(panta_quality_prereqs COMMENT "生成静态分析需要的 AUTOMOC 产物")

  function(panta_add_quality_autogen directory)
    get_property(
      _targets
      DIRECTORY "${directory}"
      PROPERTY BUILDSYSTEM_TARGETS)
    foreach(_target IN LISTS _targets)
      get_target_property(_automoc "${_target}" AUTOMOC)
      if(_automoc)
        add_dependencies(panta_quality_prereqs "${_target}_autogen")
      endif()
    endforeach()
    get_property(
      _children
      DIRECTORY "${directory}"
      PROPERTY SUBDIRECTORIES)
    foreach(_child IN LISTS _children)
      panta_add_quality_autogen("${_child}")
    endforeach()
  endfunction()
  cmake_language(DEFER CALL panta_add_quality_autogen "${CMAKE_CURRENT_SOURCE_DIR}")
endif()
cmake_language(DEFER CALL panta_verify_msvc_abi "${CMAKE_CURRENT_SOURCE_DIR}")
cmake_language(DEFER CALL panta_verify_layering)
