# Qt 官方预编译产物供给（任务 005、133）。
#
# 来源：Qt 在线安装器仓库 qtsdkrepository（与安装器同源、无需账号）。
# 归档名来自 Updates.xml，SHA256 来自 Qt 官方 MirrorBrain 的 Digest 响应。
# 升级 Qt 时同步更新三平台的 URL/SHA 和 ai-docs/standards/dependency-acquisition.md。
# 解包使用 `cmake -E tar`（内建 libarchive 支持 7z，三平台零额外工具）。
# 下载来源：官方 download.qt.io 失败（连接中断/超时/哈希不符）时自动回退
# 清华 TUNA 镜像；PANTA_QT_MIRROR（镜像站点根或 qtsdkrepository 仓库根，
# 如 https://mirrors.tuna.tsinghua.edu.cn/qt）可把其他镜像插到最前。
# SHA256 校验与来源无关，始终强制。
# 供给结果缓存在 QT_PROVISION_DIR（默认构建树 qt/；任务 041 起由
# build.rs 传入仓库根 .toolchain/deps/qt，跨 profile 与 presets 共享）。
# 模块构成：qtbase + qtdeclarative（005）、qttools（034，含 lrelease）、
# qtsvg（029，图标资源经 Image 渲染依赖 qsvg 图像格式插件）与 qtscxml
# （074，提供 Qt StateMachine）；其他附加模块按实际消费者扩展。

set(PANTA_QT_VERSION "6.12.1")

# 显式 Qt 根绕过托管供给与版本 marker；仍校验 CMake package 和宿主工具目录。
if(DEFINED PANTA_QT_ROOT AND NOT "${PANTA_QT_ROOT}" STREQUAL "")
  if(NOT IS_ABSOLUTE "${PANTA_QT_ROOT}" OR NOT IS_DIRECTORY "${PANTA_QT_ROOT}")
    message(FATAL_ERROR "PANTA_QT_ROOT 必须是现存绝对目录：${PANTA_QT_ROOT}")
  endif()
  if(NOT EXISTS "${PANTA_QT_ROOT}/lib/cmake/Qt6/Qt6Config.cmake")
    message(FATAL_ERROR "PANTA_QT_ROOT 缺少 lib/cmake/Qt6/Qt6Config.cmake：${PANTA_QT_ROOT}")
  endif()
  if(NOT IS_DIRECTORY "${PANTA_QT_ROOT}/bin")
    message(FATAL_ERROR "PANTA_QT_ROOT 缺少 bin 目录：${PANTA_QT_ROOT}")
  endif()
  set(QT_STAGING "${PANTA_QT_ROOT}")
  message(STATUS "使用显式 Qt 根：${QT_STAGING}")
  return()
endif()

if(NOT DEFINED QT_PROVISION_DIR)
  set(QT_PROVISION_DIR "${CMAKE_BINARY_DIR}/qt")
endif()
# Cargo build 与独立格式检查可能同时准备 Qt；进程退出自动释放锁。
file(MAKE_DIRECTORY "${QT_PROVISION_DIR}")
file(
  LOCK "${QT_PROVISION_DIR}/provision.lock"
  GUARD FILE
  TIMEOUT 900)
set(QT_STAGING "${QT_PROVISION_DIR}/staging")

if(APPLE)
  set(_qt_repo_path "mac_x64/desktop/qt6_6121/qt6_6121/qt.qt6.6121.clang_64")
  set(_qt_addon_repo_path "mac_x64/desktop/qt6_6121/qt6_6121/qt.qt6.6121.addons.qtscxml.clang_64")
  set(_qt_addon_archives
      "6.12.1-0-202611180803qtscxml-MacOS-MacOS_26-Clang-MacOS-MacOS_26-X86_64-ARM64.7z|605cb4c7d32ead56bd5c7c40c71febb3901ef605dce4dc7aac385f51fa86effe"
  )
  set(_qt_archives
      "6.12.1-0-202611180803qtbase-MacOS-MacOS_26-Clang-MacOS-MacOS_26-X86_64-ARM64.7z|e62976c77ce878b1aa04eac204a5e77eafe08cba7aae7fbf545f00b7df12978c"
      "6.12.1-0-202611180803qtdeclarative-MacOS-MacOS_26-Clang-MacOS-MacOS_26-X86_64-ARM64.7z|08f53c1a370e2f86f9bc5f7c6b4987b385069f1573fc20555208b54040415106"
      "6.12.1-0-202611180803qttools-MacOS-MacOS_26-Clang-MacOS-MacOS_26-X86_64-ARM64.7z|779177796274ab02f296dfed1b79bb1cb78ef6e678ba156c04b6bf48673f4bec"
      "6.12.1-0-202611180803qtsvg-MacOS-MacOS_26-Clang-MacOS-MacOS_26-X86_64-ARM64.7z|ea786535052c13deea2a54124572df363a5c29d4de0908995f13ce2130df3860"
  )
elseif(WIN32)
  set(_qt_repo_path
      "windows_x86/desktop/qt6_6121/qt6_6121_msvc2022_64/qt.qt6.6121.win64_msvc2022_64")
  set(_qt_addon_repo_path
      "windows_x86/desktop/qt6_6121/qt6_6121_msvc2022_64/qt.qt6.6121.addons.qtscxml.win64_msvc2022_64"
  )
  set(_qt_addon_archives
      "6.12.1-0-202611180427qtscxml-Windows-Windows_11_24H2-MSVC2022-Windows-Windows_11_24H2-X86_64.7z|93c102ff7db0dc0191a0e2f2a9d91d170bf041e021bad522c426f18119a0534f"
  )
  set(_qt_archives
      "6.12.1-0-202611180427qtbase-Windows-Windows_11_24H2-MSVC2022-Windows-Windows_11_24H2-X86_64.7z|7e96dac9569f350c4e328be9f4a53ed18175ebfeec3e997cdd16832582ceb71e"
      "6.12.1-0-202611180427qtdeclarative-Windows-Windows_11_24H2-MSVC2022-Windows-Windows_11_24H2-X86_64.7z|00e0c3b59893fdb19379a50d695a795ba0264c5038c99b6f291f5b42752ebbe1"
      "6.12.1-0-202611180427qttools-Windows-Windows_11_24H2-MSVC2022-Windows-Windows_11_24H2-X86_64.7z|38870d9905d612d6801d2b2e0d2a1e48dc84a641f0674ee7106df3a80f820215"
      "6.12.1-0-202611180427qtsvg-Windows-Windows_11_24H2-MSVC2022-Windows-Windows_11_24H2-X86_64.7z|a45551f4e5876ad1b2cd8d969967f78f5040f3c31cf9991892a3da130b8ee739"
  )
elseif(UNIX)
  set(_qt_repo_path "linux_x64/desktop/qt6_6121/qt6_6121/qt.qt6.6121.linux_gcc_64")
  set(_qt_addon_repo_path
      "linux_x64/desktop/qt6_6121/qt6_6121/qt.qt6.6121.addons.qtscxml.linux_gcc_64")
  set(_qt_addon_archives
      "6.12.1-0-202611180427qtscxml-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z|89fa5f12f6a4c85ab26597de0c9bc768cd71ee5ff3c8eaa89cef72ade45c0e72"
  )
  set(_qt_archives
      "6.12.1-0-202611180427qtbase-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z|4d788ab11c38af56f0d6fead23cf6e133e5fb9c8c31ffe41bfc1df2a21c1dc39"
      "6.12.1-0-202611180427qtdeclarative-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z|f1099a9debf5c610ea4d59504dda85b62536febc62e68f47e47cb65c870f08d5"
      "6.12.1-0-202611180427qttools-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z|a1933d2e769cb6492fb175f12bbf4541b7adcd205366108e1d1c37614c58bd98"
      "6.12.1-0-202611180427qtsvg-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z|7f1be015cf4adb403e671410931605da3ec4d446cd18407fdac16199dab2e75e"
  )
  # Qt Linux 工具使用与该发行版配套的 ICU 73。此归档由 Qt 官方仓库提供，
  # 文件直接放入 staging/lib，供 rcc、qtpaths、qmlimportscanner 等工具通过
  # $ORIGIN/../lib 解析；不使用系统 ICU，也不在本地编译 ICU。
  set(_qt_runtime_archives
      "6.12.1-0-202611180427icu-linux-Rhel8.6-x86_64.7z|5e2f2e0016e4c3264a2eb38073e65f4a39b7aea8d48424e205551b3ac44c5937"
  )
else()
  message(FATAL_ERROR "Qt 预编译供给暂不支持平台：${CMAKE_SYSTEM_NAME}（记录到 dependency-acquisition.md 再扩展）")
endif()

# 下载来源顺序：官方源先行；PANTA_QT_MIRROR 设置时插到最前——接受两种
# 取值：镜像站点根（如 https://mirrors.tuna.tsinghua.edu.cn/qt，自动补
# /online/qtsdkrepository）或已含 qtsdkrepository 的完整仓库根。
set(_qt_source_roots "https://download.qt.io/online/qtsdkrepository"
                     "https://mirrors.tuna.tsinghua.edu.cn/qt/online/qtsdkrepository")
if(DEFINED ENV{PANTA_QT_MIRROR} AND NOT "$ENV{PANTA_QT_MIRROR}" STREQUAL "")
  set(_qt_mirror_root "$ENV{PANTA_QT_MIRROR}")
  string(REGEX REPLACE "/$" "" _qt_mirror_root "${_qt_mirror_root}")
  if(NOT _qt_mirror_root MATCHES "qtsdkrepository")
    string(APPEND _qt_mirror_root "/online/qtsdkrepository")
  endif()
  list(PREPEND _qt_source_roots "${_qt_mirror_root}")
endif()
# 一轮 configure 内回退成功过的来源，后续归档直接优先使用。
set(_qt_preferred_root "")

# 校验/下载/解包单个 "归档名|SHA256" 条目：残件哈希不符即删并重下；按
# 来源顺序下载（STATUS 捕获失败回退下一来源，EXPECTED_HASH 全程强校验）；
# 解包到 workdir 后即删归档，缓存只保留解包树。成功
# 来源经 PARENT_SCOPE 回传为后续归档的优先来源。
function(panta_qt_fetch_extract entry repo_path workdir)
  string(REPLACE "|" ";" _kv "${entry}")
  list(GET _kv 0 _archive_name)
  list(GET _kv 1 _archive_sha)
  set(_archive_path "${QT_PROVISION_DIR}/archives/${_archive_name}")
  if(EXISTS "${_archive_path}")
    file(SHA256 "${_archive_path}" _archive_actual)
    if(NOT _archive_actual STREQUAL _archive_sha)
      file(REMOVE "${_archive_path}")
      message(STATUS "Qt 归档校验不符，已删除并重新下载：${_archive_name}")
    endif()
  endif()
  if(NOT EXISTS "${_archive_path}")
    set(_order "${_qt_source_roots}")
    if(_qt_preferred_root)
      list(REMOVE_ITEM _order "${_qt_preferred_root}")
      list(PREPEND _order "${_qt_preferred_root}")
    endif()
    set(_last_status "未尝试任何来源")
    foreach(_root IN LISTS _order)
      message(STATUS "下载 Qt 归档：${_archive_name}（${_root}）")
      file(
        DOWNLOAD "${_root}/${repo_path}/${_archive_name}" "${_archive_path}"
        STATUS _download_status
        INACTIVITY_TIMEOUT 120
        TIMEOUT 900
        EXPECTED_HASH SHA256=${_archive_sha})
      list(GET _download_status 0 _download_code)
      if(_download_code EQUAL 0)
        set(_qt_preferred_root
            "${_root}"
            PARENT_SCOPE)
        break()
      endif()
      file(REMOVE "${_archive_path}")
      set(_last_status "${_download_status}")
    endforeach()
    if(NOT EXISTS "${_archive_path}")
      message(FATAL_ERROR "Qt 归档下载失败：${_archive_name}；末次状态 ${_last_status}；"
                          "可设置 PANTA_QT_MIRROR 指向其他镜像后重试")
    endif()
  endif()
  message(STATUS "解包 Qt 归档：${_archive_name}")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E tar xf "${_archive_path}"
    WORKING_DIRECTORY "${workdir}"
    RESULT_VARIABLE _extract_result)
  if(NOT _extract_result EQUAL 0)
    message(FATAL_ERROR "Qt 归档解包失败（${_extract_result}）：${_archive_name}")
  endif()
  # 解包成功即删归档，避免与解包树在缓存中长期双份。
  file(REMOVE "${_archive_path}")
endfunction()

# 将平台 kit 作为同一个缓存单元。切换版本或中断解包后，从空目录重新供给，
# 避免 staging 混入旧版工具、库、QML 资源或 ICU。
function(panta_qt_provision_kit)
  string(
    SHA256
      _kit_sha
      "${_qt_repo_path}\n${_qt_addon_repo_path}\n${_qt_archives}\n${_qt_addon_archives}\n${_qt_runtime_archives}"
  )
  set(_kit_marker "${QT_PROVISION_DIR}/kit.sha256")
  set(_qmlformat "${QT_STAGING}/bin/qmlformat")
  if(WIN32)
    string(APPEND _qmlformat ".exe")
  endif()
  if(EXISTS "${_kit_marker}"
     AND NOT EXISTS "${QT_PROVISION_DIR}/extracted"
     AND EXISTS "${QT_STAGING}/lib/cmake/Qt6/Qt6Config.cmake"
     AND EXISTS "${_qmlformat}"
     AND (NOT DEFINED _qt_runtime_archives OR EXISTS "${QT_STAGING}/lib/libicui18n.so.73"))
    file(STRINGS "${_kit_marker}" _recorded_kit_sha)
    if(_recorded_kit_sha STREQUAL _kit_sha)
      return()
    endif()
  endif()

  file(REMOVE "${_kit_marker}")
  file(REMOVE_RECURSE "${QT_STAGING}" "${QT_PROVISION_DIR}/extracted")
  file(MAKE_DIRECTORY "${QT_PROVISION_DIR}/archives" "${QT_STAGING}")
  foreach(entry IN LISTS _qt_archives)
    panta_qt_fetch_extract("${entry}" "${_qt_repo_path}" "${QT_STAGING}")
  endforeach()
  foreach(entry IN LISTS _qt_addon_archives)
    panta_qt_fetch_extract("${entry}" "${_qt_addon_repo_path}" "${QT_STAGING}")
  endforeach()
  foreach(entry IN LISTS _qt_runtime_archives)
    panta_qt_fetch_extract("${entry}" "${_qt_repo_path}" "${QT_STAGING}/lib")
  endforeach()
  file(WRITE "${_kit_marker}" "${_kit_sha}\n")
endfunction()
panta_qt_provision_kit()

unset(_qt_repo_path)
unset(_qt_addon_repo_path)
unset(_qt_addon_archives)
unset(_qt_archives)
unset(_qt_source_roots)
unset(_qt_mirror_root)
unset(_qt_preferred_root)
unset(_qt_runtime_archives)
