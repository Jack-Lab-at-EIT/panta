cmake_minimum_required(VERSION 3.22)

set(_sdk "${TEST_BINARY_DIR}/archive SDK")
set(_destination "${TEST_BINARY_DIR}/application bin")
file(MAKE_DIRECTORY "${_sdk}" "${_destination}")
file(REMOVE "${_destination}/fixture-geometry.dll" "${_destination}/fixture-mesh.dll")
file(WRITE "${_sdk}/fixture-geometry.dll" "geometry fixture")
file(WRITE "${_sdk}/fixture-mesh.dll" "mesh fixture")

# 即使在非 Windows 主机也向模板传入 Windows 分隔符，复现脚本解析边界。
string(REPLACE "/" "\\" PANTA_RUNTIME_SDK_DLLS
               "${_sdk}/fixture-geometry.dll;${_sdk}/fixture-mesh.dll")
set(_copy_script "${TEST_BINARY_DIR}/copy-sdk-dlls.cmake")
configure_file("${CMAKE_CURRENT_LIST_DIR}/../copy-sdk-dlls.cmake.in" "${_copy_script}" @ONLY)
execute_process(COMMAND "${CMAKE_COMMAND}" "-DPANTA_SDK_DLL_DESTINATION=${_destination}" -P
                        "${_copy_script}" COMMAND_ERROR_IS_FATAL ANY)

foreach(_dll IN ITEMS fixture-geometry.dll fixture-mesh.dll)
  execute_process(COMMAND "${CMAKE_COMMAND}" -E compare_files "${_sdk}/${_dll}"
                          "${_destination}/${_dll}" COMMAND_ERROR_IS_FATAL ANY)
endforeach()
