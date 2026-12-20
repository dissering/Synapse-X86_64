cmake_minimum_required(VERSION 3.20)
project(synapse_offline_tests LANGUAGES CXX)

if(MSVC)
    # Match the pinned Luau archive and Rust DLL dynamic MSVC runtime.
    set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>DLL")
endif()
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

if(NOT DEFINED LUAU_SRC OR NOT DEFINED LUAU_LIB)
    message(FATAL_ERROR "LUAU_SRC and LUAU_LIB must point at the pinned Luau 0.750 source and archive.")
endif()

file(TO_CMAKE_PATH "${LUAU_SRC}" LUAU_SRC)
file(TO_CMAKE_PATH "${LUAU_LIB}" LUAU_LIB)

add_executable(synapse_offline_tests harness.cpp)
target_include_directories(synapse_offline_tests PRIVATE
    "${LUAU_SRC}/VM/include"
    "${LUAU_SRC}/Compiler/include"
    "${LUAU_SRC}/Common/include"
    "${LUAU_SRC}/Ast/include")
if(MSVC)
    target_compile_options(synapse_offline_tests PRIVATE /EHsc /W3)
endif()
target_link_libraries(synapse_offline_tests PRIVATE "${LUAU_LIB}")
