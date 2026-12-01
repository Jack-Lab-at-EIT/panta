# 本地运行包只在安装命令显式提供目录时读取。
if(CMAKE_HOST_APPLE)
  # 描述和许可证随运行包由应用签名封存为资源。
  set(_solver_install "panta.app/Contents/Resources/solver/solid-3d")
  set(_solver_executable "solver")
elseif(CMAKE_HOST_WIN32)
  set(_solver_install "bin/solver/solid-3d")
  set(_solver_executable "solver.exe")
else()
  set(_solver_install "bin/solver/solid-3d")
  set(_solver_executable "solver")
endif()

set(_solver_destination "${CMAKE_INSTALL_PREFIX}/${_solver_install}")
set(_solver_source "$ENV{PANTA_SOLID_3D_SOLVER_BUNDLE}")
if(EXISTS "$ENV{DESTDIR}${_solver_destination}" OR IS_SYMLINK "$ENV{DESTDIR}${_solver_destination}")
  message(FATAL_ERROR "安装目录中已有本地求解器，请为本次打包指定新的安装目录")
endif()
if(NOT _solver_source STREQUAL "")
  cmake_path(SET _solver_source NORMALIZE "${_solver_source}")
  if(NOT IS_ABSOLUTE "${_solver_source}")
    message(FATAL_ERROR "PANTA_SOLID_3D_SOLVER_BUNDLE 必须是本地运行包的绝对路径")
  endif()

  set(_solver_profile "${_solver_source}/solver.json")
  set(_solver_program "${_solver_source}/${_solver_executable}")
  foreach(_solver_file IN ITEMS "${_solver_profile}" "${_solver_program}")
    if(NOT EXISTS "${_solver_file}"
       OR IS_DIRECTORY "${_solver_file}"
       OR IS_SYMLINK "${_solver_file}")
      message(FATAL_ERROR "本地运行包缺少普通文件：${_solver_file}")
    endif()
  endforeach()

  file(SIZE "${_solver_profile}" _solver_profile_size)
  if(_solver_profile_size GREATER 65536)
    message(FATAL_ERROR "本地求解器描述超出大小限制")
  endif()
  file(READ "${_solver_profile}" _solver_profile_contents)
  string(JSON _solver_profile_executable GET "${_solver_profile_contents}" executable)
  if(NOT _solver_profile_executable STREQUAL _solver_executable)
    message(FATAL_ERROR "描述中的可执行文件必须为 ${_solver_executable}")
  endif()

  file(
    GLOB _solver_licenses
    LIST_DIRECTORIES FALSE
    "${_solver_source}/licenses/*")
  if(NOT _solver_licenses)
    message(FATAL_ERROR "本地运行包缺少许可证文件")
  endif()
  foreach(_solver_file IN LISTS _solver_licenses)
    if(IS_SYMLINK "${_solver_file}")
      message(FATAL_ERROR "本地运行包中的许可证必须是普通文件：${_solver_file}")
    endif()
  endforeach()

  file(
    INSTALL
    DESTINATION "${_solver_destination}"
    TYPE PROGRAM FILES "${_solver_program}")
  file(
    INSTALL
    DESTINATION "${_solver_destination}"
    TYPE FILE FILES "${_solver_profile}")
  set(_solver_input "${_solver_source}/fill-input.json")
  if(EXISTS "${_solver_input}")
    if(IS_DIRECTORY "${_solver_input}" OR IS_SYMLINK "${_solver_input}")
      message(FATAL_ERROR "充填输入模板必须是普通文件")
    endif()
    file(
      INSTALL
      DESTINATION "${_solver_destination}"
      TYPE FILE FILES "${_solver_input}")
  endif()
  file(
    INSTALL
    DESTINATION "${_solver_destination}/licenses"
    TYPE FILE FILES ${_solver_licenses})
endif()
