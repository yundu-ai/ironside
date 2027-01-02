#![cfg(feature = "bitmap")]

use ironside_core::scene::ImageId;
use ironside_engine::bitmap::{
    BitmapDecodeOptions, BitmapError, BitmapSyncState, BitmapTextureRegistry, DecodedBitmap,
    decode_bitmap, decode_bitmap_with_options,
};
use ironside_engine::media::MAX_EXTERNAL_MEDIA_IMAGE_ID;

const RED_PNG_2X2: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 6, 0,
    0, 0, 114, 182, 13, 36, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 132,
    25, 96, 12, 0, 71, 202, 7, 249, 103, 89, 110, 183, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
    130,
];

const GREEN_PNG_2X2: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 6, 0,
    0, 0, 114, 182, 13, 36, 0, 0, 0, 14, 73, 68, 65, 84, 120, 156, 99, 96, 248, 15, 133, 48, 6, 0,
    67, 206, 7, 249, 247, 162, 226, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

const BLUE_JPEG_2X2: &[u8] = &[
    255, 216, 255, 224, 0, 16, 74, 70, 73, 70, 0, 1, 1, 0, 0, 72, 0, 72, 0, 0, 255, 225, 0, 76, 69,
    120, 105, 102, 0, 0, 77, 77, 0, 42, 0, 0, 0, 8, 0, 1, 135, 105, 0, 4, 0, 0, 0, 1, 0, 0, 0, 26,
    0, 0, 0, 0, 0, 3, 160, 1, 0, 3, 0, 0, 0, 1, 0, 1, 0, 0, 160, 2, 0, 4, 0, 0, 0, 1, 0, 0, 0, 2,
    160, 3, 0, 4, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 0, 255, 237, 0, 56, 80, 104, 111, 116, 111, 115,
    104, 111, 112, 32, 51, 46, 48, 0, 56, 66, 73, 77, 4, 4, 0, 0, 0, 0, 0, 0, 56, 66, 73, 77, 4,
    37, 0, 0, 0, 0, 0, 16, 212, 29, 140, 217, 143, 0, 178, 4, 233, 128, 9, 152, 236, 248, 66, 126,
    255, 192, 0, 17, 8, 0, 2, 0, 2, 3, 1, 34, 0, 2, 17, 1, 3, 17, 1, 255, 196, 0, 31, 0, 0, 1, 5,
    1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 255, 196, 0, 181,
    16, 0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125, 1, 2, 3, 0, 4, 17, 5, 18, 33, 49, 65, 6,
    19, 81, 97, 7, 34, 113, 20, 50, 129, 145, 161, 8, 35, 66, 177, 193, 21, 82, 209, 240, 36, 51,
    98, 114, 130, 9, 10, 22, 23, 24, 25, 26, 37, 38, 39, 40, 41, 42, 52, 53, 54, 55, 56, 57, 58,
    67, 68, 69, 70, 71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104,
    105, 106, 115, 116, 117, 118, 119, 120, 121, 122, 131, 132, 133, 134, 135, 136, 137, 138, 146,
    147, 148, 149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170, 178, 179,
    180, 181, 182, 183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202, 210, 211, 212,
    213, 214, 215, 216, 217, 218, 225, 226, 227, 228, 229, 230, 231, 232, 233, 234, 241, 242, 243,
    244, 245, 246, 247, 248, 249, 250, 255, 196, 0, 31, 1, 0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0,
    0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 255, 196, 0, 181, 17, 0, 2, 1, 2, 4, 4, 3, 4, 7,
    5, 4, 4, 0, 1, 2, 119, 0, 1, 2, 3, 17, 4, 5, 33, 49, 6, 18, 65, 81, 7, 97, 113, 19, 34, 50,
    129, 8, 20, 66, 145, 161, 177, 193, 9, 35, 51, 82, 240, 21, 98, 114, 209, 10, 22, 36, 52, 225,
    37, 241, 23, 24, 25, 26, 38, 39, 40, 41, 42, 53, 54, 55, 56, 57, 58, 67, 68, 69, 70, 71, 72,
    73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115, 116, 117,
    118, 119, 120, 121, 122, 130, 131, 132, 133, 134, 135, 136, 137, 138, 146, 147, 148, 149, 150,
    151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170, 178, 179, 180, 181, 182, 183,
    184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214, 215, 216,
    217, 218, 226, 227, 228, 229, 230, 231, 232, 233, 234, 242, 243, 244, 245, 246, 247, 248, 249,
    250, 255, 219, 0, 67, 0, 2, 2, 2, 2, 2, 2, 3, 2, 2, 3, 5, 3, 3, 3, 5, 6, 5, 5, 5, 5, 6, 8, 6,
    6, 6, 6, 6, 8, 10, 8, 8, 8, 8, 8, 8, 10, 10, 10, 10, 10, 10, 10, 10, 12, 12, 12, 12, 12, 12,
    14, 14, 14, 14, 14, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 255, 219, 0, 67, 1, 2, 2, 2, 4, 4,
    4, 7, 4, 4, 7, 16, 11, 9, 11, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 255, 221, 0, 4, 0, 1, 255, 218, 0, 12, 3, 1, 0, 2, 17,
    3, 17, 0, 63, 0, 252, 115, 162, 138, 43, 253, 252, 63, 43, 63, 255, 217,
];

#[test]
fn decodes_valid_png_and_jpeg_into_tight_rgba8() {
    let png = decode_bitmap(RED_PNG_2X2).expect("valid PNG should decode");
    assert_eq!(png.width(), 2);
    assert_eq!(png.height(), 2);
    assert_eq!(png.rgba().len(), 16);
    assert_eq!(&png.rgba()[0..4], &[255, 0, 0, 255]);

    let jpeg = decode_bitmap(BLUE_JPEG_2X2).expect("valid JPEG should decode");
    assert_eq!(jpeg.width(), 2);
    assert_eq!(jpeg.height(), 2);
    assert_eq!(jpeg.rgba().len(), 16);
    // Lossy JPEG compression may shift channels slightly, blue stays dominant and opaque.
    assert!(jpeg.rgba()[0] < 25, "red={}", jpeg.rgba()[0]);
    assert!(jpeg.rgba()[1] < 25, "green={}", jpeg.rgba()[1]);
    assert!(jpeg.rgba()[2] > 230, "blue={}", jpeg.rgba()[2]);
    assert_eq!(jpeg.rgba()[3], 255);
}

#[test]
fn rejects_corrupt_bytes_and_enforces_decode_limits() {
    assert!(matches!(
        decode_bitmap(b"not an image"),
        Err(BitmapError::Decode(_))
    ));
    assert!(matches!(
        decode_bitmap_with_options(
            RED_PNG_2X2,
            &BitmapDecodeOptions {
                max_bytes: 16,
                ..BitmapDecodeOptions::default()
            }
        ),
        Err(BitmapError::InputTooLarge { .. })
    ));
    assert!(matches!(
        decode_bitmap_with_options(
            RED_PNG_2X2,
            &BitmapDecodeOptions {
                max_pixels: 3,
                ..BitmapDecodeOptions::default()
            }
        ),
        Err(BitmapError::ImageTooLarge {
            width: 2,
            height: 2,
            ..
        })
    ));
    assert!(
        decode_bitmap_with_options(
            RED_PNG_2X2,
            &BitmapDecodeOptions {
                max_pixels: 4,
                max_dimension: 2,
                ..BitmapDecodeOptions::default()
            }
        )
        .is_ok()
    );
    assert!(matches!(
        decode_bitmap_with_options(
            RED_PNG_2X2,
            &BitmapDecodeOptions {
                max_dimension: 1,
                ..BitmapDecodeOptions::default()
            }
        ),
        Err(BitmapError::ImageTooLarge {
            width: 2,
            height: 2,
            ..
        })
    ));
}

#[test]
fn registry_isolates_external_ids_and_tracks_incremental_and_full_sync() {
    let reg = BitmapTextureRegistry::new();
    let red = decode_bitmap(RED_PNG_2X2).unwrap();
    let green = decode_bitmap(GREEN_PNG_2X2).unwrap();

    let id = reg.insert(red);
    assert!(id.0 >= 1 && id.0 <= MAX_EXTERNAL_MEDIA_IMAGE_ID);
    assert_eq!(id.0 & (1u64 << 63), 0);

    let mut sync = BitmapSyncState::new();
    assert!(reg.has_pending_sync(&sync));
    let delta = reg.sync_delta(&mut sync, false);
    assert_eq!(delta.uploads.len(), 1);
    assert_eq!(delta.uploads[0].0, id);
    assert!(delta.removals.is_empty());
    assert!(!reg.has_pending_sync(&sync));

    // In-place replacement bumps version and produces an upload delta.
    reg.replace(id, green.clone()).unwrap();
    assert!(reg.has_pending_sync(&sync));
    let delta = reg.sync_delta(&mut sync, false);
    assert_eq!(delta.uploads.len(), 1);
    assert_eq!(delta.uploads[0].1.rgba(), green.rgba());
    assert!(delta.removals.is_empty());

    // Forced reupload (e.g. after GPU Surface rebuild) re-emits all live entries.
    let full = reg.sync_delta(&mut sync, true);
    assert_eq!(full.uploads.len(), 1);
    assert_eq!(full.uploads[0].0, id);

    // Unknown ID replacement returns explicit error.
    assert!(matches!(
        reg.replace(
            ImageId::new(9999),
            DecodedBitmap::from_rgba(1, 1, vec![0; 4]).unwrap()
        ),
        Err(BitmapError::UnknownImage(ImageId(9999)))
    ));

    // Removal produces a removal delta and clears the entry.
    assert!(reg.remove(id));
    assert!(!reg.remove(id));
    let delta = reg.sync_delta(&mut sync, false);
    assert!(delta.uploads.is_empty());
    assert_eq!(delta.removals, vec![id]);
    assert!(!reg.has_pending_sync(&sync));

    // Forced reupload alongside a removal still emits the removal without leaking stale GPU textures.
    let id_keep = reg.insert(decode_bitmap(RED_PNG_2X2).unwrap());
    let id_drop = reg.insert(decode_bitmap(GREEN_PNG_2X2).unwrap());
    let _ = reg.sync_delta(&mut sync, false);
    assert!(reg.remove(id_drop));
    let combined = reg.sync_delta(&mut sync, true);
    assert_eq!(combined.removals, vec![id_drop]);
    assert_eq!(combined.uploads.len(), 1);
    assert_eq!(combined.uploads[0].0, id_keep);

    // Non-mutating plan_sync preserves unsynced cursor until explicitly marked uploaded.
    let id_retry = reg.insert(decode_bitmap(RED_PNG_2X2).unwrap());
    let plan1 = reg.plan_sync(&sync, false);
    assert_eq!(plan1.uploads.len(), 1);
    assert_eq!(plan1.uploads[0].0, id_retry);
    // Simulate upload failure: cursor stays pending and retries on next plan.
    assert!(reg.has_pending_sync(&sync));
    let plan2 = reg.plan_sync(&sync, false);
    assert_eq!(plan2.uploads.len(), 1);
    sync.mark_uploaded(plan2.uploads[0].0, plan2.uploads[0].1);
    sync.mark_synced(plan2.target_revision);
    assert!(!reg.has_pending_sync(&sync));
}
