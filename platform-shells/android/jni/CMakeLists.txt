cmake_minimum_required(VERSION 3.22.1)
project(ironside_jni LANGUAGES C)

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_C_EXTENSIONS OFF)

# Prebuilt Rust library produced via `cargo ndk -t <abi> -o ../jniLibs build -p ironside-ui --release`
set(IRONSIDE_UI_LIB
    "${CMAKE_CURRENT_SOURCE_DIR}/../jniLibs/${ANDROID_ABI}/libironside_ui.so"
    CACHE FILEPATH "Path to prebuilt libironside_ui.so for ANDROID_ABI"
)

add_library(ironside_ui SHARED IMPORTED)
set_target_properties(
    ironside_ui
    PROPERTIES
        IMPORTED_LOCATION "${IRONSIDE_UI_LIB}"
        # The prebuilt Rust cdylib has no SONAME; avoid baking an absolute build path into DT_NEEDED.
        IMPORTED_NO_SONAME TRUE
)

# Layer A hot-path JNI + auto-generated Layer B control-plane JNI (`xtask bindgen`, ADR-0030)
add_library(
    ironside_jni
    SHARED
        ironside_jni.c
        ironside_jni_codec_input.c
        surface_and_render.c
        "${CMAKE_CURRENT_SOURCE_DIR}/../ironside-shell/src/main/cpp/ironside_control_jni_gen.c"
)

target_include_directories(
    ironside_jni
    PRIVATE
        "${CMAKE_CURRENT_SOURCE_DIR}/../ironside-shell/src/main/cpp"
        "${CMAKE_CURRENT_SOURCE_DIR}/../../ios"
)

target_compile_options(
    ironside_jni
    PRIVATE -Wall -Wextra -Werror
)

find_library(ANDROID_LIB android REQUIRED)
find_library(LOG_LIB log REQUIRED)

target_link_libraries(
    ironside_jni
    PRIVATE
        ironside_ui
        ${ANDROID_LIB}
        ${LOG_LIB}
)
