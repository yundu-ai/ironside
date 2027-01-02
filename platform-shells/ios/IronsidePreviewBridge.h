#ifndef IRONSIDE_PREVIEW_BRIDGE_H
#define IRONSIDE_PREVIEW_BRIDGE_H

// Debug-only opt-in Live Preview C-FFI header (ADR-0042 / Ticket 07).
// Strictly excluded from production Release builds and separate from the 57-symbol
// stable declarative ABI in `IronsideBridge.h`.

#include <stddef.h>
#include <stdint.h>

#include "IronsideBridge.h"

#ifdef __cplusplus
extern "C" {
#endif

int32_t ironside_preview_register_vector_json(
    uint64_t content_hash,
    const uint8_t *json_utf8,
    size_t json_len
);

int32_t ironside_preview_upload_image_rgba(
    IronsideAppHandle *handle,
    uint64_t image_id,
    uint32_t width,
    uint32_t height,
    const uint8_t *rgba_ptr,
    size_t rgba_len
);

int32_t ironside_preview_render_scene_json(
    IronsideAppHandle *handle,
    const uint8_t *scene_json_utf8,
    size_t scene_json_len
);

#ifdef __cplusplus
}
#endif

#endif // IRONSIDE_PREVIEW_BRIDGE_H
