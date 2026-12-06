# CMake 最终链接 Rust staticlib，验证 CXX 生成头和双向调用只编译/链接一次。
function(panta_add_ffi_test name source)
  add_executable(${name} ${source})
  panta_native_defaults(${name})
  target_include_directories(${name} PRIVATE "${PANTA_FFI_INCLUDE_DIR}"
                                             "${CMAKE_SOURCE_DIR}/../crates/panta-ffi/include")
  target_link_libraries(${name} PRIVATE ${PANTA_FFI_LINK_LIBRARIES} GTest::gtest_main)
endfunction()

panta_add_ffi_test(panta_ffi_boundary_test ../../tests/cpp/ffi/boundary_test.cpp)

add_test(NAME Ffi.RustCppBoundary COMMAND panta_ffi_boundary_test)
set_tests_properties(Ffi.RustCppBoundary PROPERTIES LABELS "ffi")
