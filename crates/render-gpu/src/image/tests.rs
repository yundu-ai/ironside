use ironside_core::scene::ImageId;

use super::{TextureCache, VECTOR_CACHE_ID_BIT, validate_rgba8};

#[test]
fn validate_rgba8_rejects_zero_dimensions_and_mismatched_lengths() {
    assert_eq!(validate_rgba8(2, 2, &[0u8; 16]).unwrap(), 16);
    assert!(validate_rgba8(0, 2, &[]).is_err());
    assert!(validate_rgba8(2, 0, &[]).is_err());
    assert!(validate_rgba8(2, 2, &[0u8; 12]).is_err());
    assert!(validate_rgba8(2, 2, &[0u8; 20]).is_err());
}

#[test]
fn texture_cache_evicts_least_recently_used_by_entry_count_and_byte_budget() {
    let mut cache = TextureCache::new(2, 100);
    assert!(cache.insert(ImageId(1), "a", 40).is_empty());
    assert!(cache.insert(ImageId(2), "b", 40).is_empty());
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.total_bytes(), 80);

    assert_eq!(cache.touch(ImageId(1)), Some(&"a"));

    let evicted = cache.insert(ImageId(3), "c", 40);
    assert_eq!(evicted, vec![ImageId(2)]);
    assert!(cache.contains(ImageId(1)));
    assert!(!cache.contains(ImageId(2)));
    assert!(cache.contains(ImageId(3)));
    assert_eq!(cache.total_bytes(), 80);

    let evicted_bytes = cache.insert(ImageId(4), "d", 70);
    assert_eq!(evicted_bytes.len(), 2);
    assert_eq!(cache.len(), 1);
    assert!(cache.contains(ImageId(4)));
    assert_eq!(cache.total_bytes(), 70);
}

#[test]
fn texture_cache_retain_separates_external_and_vector_namespaces() {
    let mut cache = TextureCache::new(8, 1024);
    let ext = ImageId(7);
    let vec_id = ImageId(1 | VECTOR_CACHE_ID_BIT);
    cache.insert(ext, 1u8, 16);
    cache.insert(vec_id, 2u8, 32);

    cache.retain(|id| (id.0 & VECTOR_CACHE_ID_BIT) != 0);
    assert!(!cache.contains(ext));
    assert!(cache.contains(vec_id));
    assert_eq!(cache.total_bytes(), 32);
}
