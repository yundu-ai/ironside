//! Thread-safe custom-ID / WHATWG `tag` -> OS notification ID mapping registry.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use super::parse_numeric_notification_id;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct NotificationEntry {
    custom_id: Option<String>,
    tag: Option<String>,
}

/// Resolution result for cancelling a notification by custom ID, `tag`, or OS numeric ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedNotificationTarget {
    pub os_id: Option<u32>,
    pub aliases: Vec<String>,
}

/// Maps caller-supplied `custom_id` and WHATWG `tag` keys to OS-assigned numeric notification IDs.
#[derive(Debug, Default)]
pub(crate) struct NotificationRegistry {
    by_custom_id: HashMap<String, u32>,
    by_tag: HashMap<String, u32>,
    entries: HashMap<u32, NotificationEntry>,
}

impl NotificationRegistry {
    /// Returns an existing OS notification ID to replace when `tag` (preferred per WHATWG
    /// Notifications API) or `custom_id` matches a live entry, or `0` for a fresh notification.
    pub fn resolve_replaces_id(&self, custom_id: Option<&str>, tag: Option<&str>) -> u32 {
        if let Some(t) = normalize_key(tag)
            && let Some(&existing) = self.by_tag.get(t)
        {
            return existing;
        }
        if let Some(cid) = normalize_key(custom_id)
            && let Some(&existing) = self.by_custom_id.get(cid)
        {
            return existing;
        }
        0
    }

    /// Registers or replaces mappings for `os_id`, cleaning up any superseded keys.
    pub fn register(&mut self, os_id: u32, custom_id: Option<&str>, tag: Option<&str>) {
        if os_id == 0 {
            return;
        }
        let cid = normalize_key(custom_id).map(str::to_string);
        let tag_key = normalize_key(tag).map(str::to_string);

        if let Some(ref t) = tag_key
            && let Some(&old_id) = self.by_tag.get(t)
            && old_id != os_id
        {
            self.remove_os_id(old_id);
        }
        if let Some(ref c) = cid
            && let Some(&old_id) = self.by_custom_id.get(c)
            && old_id != os_id
        {
            self.remove_os_id(old_id);
        }
        self.remove_os_id(os_id);

        if let Some(ref c) = cid {
            self.by_custom_id.insert(c.clone(), os_id);
        }
        if let Some(ref t) = tag_key {
            self.by_tag.insert(t.clone(), os_id);
        }
        if cid.is_some() || tag_key.is_some() {
            self.entries.insert(
                os_id,
                NotificationEntry {
                    custom_id: cid,
                    tag: tag_key,
                },
            );
        }
    }

    /// Resolves a cancel key (`custom_id`, `tag`, or numeric/prefixed OS ID) into its OS numeric
    /// ID and all known platform identifier aliases.
    pub fn resolve_target(&self, key: &str) -> ResolvedNotificationTarget {
        let trimmed = key.trim();
        let os_id = self
            .by_custom_id
            .get(trimmed)
            .copied()
            .or_else(|| self.by_tag.get(trimmed).copied())
            .or_else(|| parse_numeric_notification_id(trimmed));

        let mut aliases = Vec::new();
        if !trimmed.is_empty() {
            aliases.push(trimmed.to_string());
        }
        if let Some(id) = os_id {
            if let Some(entry) = self.entries.get(&id) {
                if let Some(ref c) = entry.custom_id
                    && !aliases.contains(c)
                {
                    aliases.push(c.clone());
                }
                if let Some(ref t) = entry.tag
                    && !aliases.contains(t)
                {
                    aliases.push(t.clone());
                }
            }
            let prefixed = format!("ironside-notify-{id}");
            if !aliases.contains(&prefixed) {
                aliases.push(prefixed);
            }
        }
        ResolvedNotificationTarget { os_id, aliases }
    }

    /// Removes the entry matching `key` (by `custom_id`, `tag`, or numeric ID) and returns the
    /// associated OS numeric ID if one existed.
    pub fn remove_by_key(&mut self, key: &str) -> Option<u32> {
        let target = self.resolve_target(key);
        if let Some(id) = target.os_id {
            self.remove_os_id(id);
        }
        target.os_id
    }

    fn remove_os_id(&mut self, os_id: u32) {
        if let Some(entry) = self.entries.remove(&os_id) {
            if let Some(c) = entry.custom_id
                && self.by_custom_id.get(&c) == Some(&os_id)
            {
                self.by_custom_id.remove(&c);
            }
            if let Some(t) = entry.tag
                && self.by_tag.get(&t) == Some(&os_id)
            {
                self.by_tag.remove(&t);
            }
        }
    }

    #[cfg(test)]
    pub fn clear(&mut self) {
        self.by_custom_id.clear();
        self.by_tag.clear();
        self.entries.clear();
    }
}

fn normalize_key(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|s| !s.is_empty())
}

pub(crate) fn global_registry() -> &'static RwLock<NotificationRegistry> {
    static REGISTRY: OnceLock<RwLock<NotificationRegistry>> = OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(NotificationRegistry::default()))
}
