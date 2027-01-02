cmake_minimum_required(VERSION 3.16.0)
project(ironside_napi LANGUAGES C)

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_C_EXTENSIONS OFF)

set(IRONSIDE_UI_LIB
    "${CMAKE_CURRENT_SOURCE_DIR}/../libs/${OHOS_ARCH}/libironside_ui.so"
    CACHE FILEPATH "Path to prebuilt libironside_ui.so for OHOS_ARCH"
)

add_library(ironside_ui SHARED IMPORTED)
set_target_properties(
    ironside_ui
    PROPERTIES IMPORTED_LOCATION "${IRONSIDE_UI_LIB}"
)

add_library(
    ironside_napi
    SHARED
        ironside_napi.c
        ironside_napi_os_cap.c
        ironside_napi_surface.c
        ironside_napi_arkui_node.c
        ironside_napi_arkui_node_ops.c
        "${CMAKE_CURRENT_SOURCE_DIR}/../ironside/src/main/cpp/ironside_control_napi_gen.c"
)

target_include_directories(
    ironside_napi
    PRIVATE
        "${CMAKE_CURRENT_SOURCE_DIR}/../ironside/src/main/cpp"
        "${CMAKE_CURRENT_SOURCE_DIR}/../../ios"
)

option(
    IRONSIDE_OHOS_ARKUI_CAPI
    "Enable HarmonyOS ArkUI C-API NodeContent embedding (API 19+)"
    ON
)
option(
    IRONSIDE_OHOS_DEVICEINFO_NDK
    "Enable runtime HarmonyOS API version check via libdeviceinfo_ndk.z.so"
    ON
)

if(IRONSIDE_OHOS_ARKUI_CAPI)
    set(IRONSIDE_OHOS_ARKUI_CAPI_VALUE 1)
else()
    set(IRONSIDE_OHOS_ARKUI_CAPI_VALUE 0)
endif()

if(IRONSIDE_OHOS_DEVICEINFO_NDK)
    set(IRONSIDE_OHOS_DEVICEINFO_NDK_VALUE 1)
else()
    set(IRONSIDE_OHOS_DEVICEINFO_NDK_VALUE 0)
endif()

target_compile_definitions(
    ironside_napi
    PRIVATE
        IRONSIDE_OHOS_ARKUI_CAPI=${IRONSIDE_OHOS_ARKUI_CAPI_VALUE}
        IRONSIDE_OHOS_DEVICEINFO_NDK=${IRONSIDE_OHOS_DEVICEINFO_NDK_VALUE}
)

target_compile_options(
    ironside_napi
    PRIVATE -Wall -Wextra -Werror -Wno-unused-command-line-argument
)

set(IRONSIDE_NAPI_LINK_LIBS
    ironside_ui
    ace_napi.z
)
if(IRONSIDE_OHOS_ARKUI_CAPI)
    list(APPEND IRONSIDE_NAPI_LINK_LIBS ace_ndk.z)
endif()
if(IRONSIDE_OHOS_DEVICEINFO_NDK)
    list(APPEND IRONSIDE_NAPI_LINK_LIBS deviceinfo_ndk.z)
endif()

target_link_libraries(
    ironside_napi
    PRIVATE ${IRONSIDE_NAPI_LINK_LIBS}
)
