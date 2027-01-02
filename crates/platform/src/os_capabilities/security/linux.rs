//! Linux FreeDesktop Secret Service (`org.freedesktop.secrets`) over pure-Rust Session D-Bus.

use ironside_core::os_capabilities::SecureStorageEntry;
#[cfg(target_os = "linux")]
use ironside_core::os_capabilities::{OsCapabilityError, OsCapabilityResult, SecureStorageKey};

use crate::desktop_services::dbus::DbusBodyEncoder;
#[cfg(target_os = "linux")]
use crate::desktop_services::dbus::SessionDbusConnection;

#[cfg(target_os = "linux")]
const SECRET_BUS: &str = "org.freedesktop.secrets";
#[cfg(target_os = "linux")]
const SECRET_ROOT: &str = "/org/freedesktop/secrets";
#[cfg(target_os = "linux")]
const DEFAULT_COLLECTION: &str = "/org/freedesktop/secrets/aliases/default";

/// Encodes `org.freedesktop.Secret.Service.OpenSession("plain", variant(""))` (`sv`).
pub fn encode_open_session_plain_body() -> Vec<u8> {
    let mut enc = DbusBodyEncoder::new();
    enc.push_string("plain");
    enc.push_signature("s");
    enc.push_string("");
    enc.into_bytes()
}

/// Encodes a standalone `a{ss}` lookup attribute dictionary for `(service, account)`.
pub fn encode_secret_attributes_dict(service: &str, account: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    write_dict_ss(
        &mut buf,
        &[
            ("application", "ironside"),
            ("service", service),
            ("account", account),
        ],
    );
    buf
}

/// Encodes `org.freedesktop.Secret.Collection.CreateItem` (`a{sv}(oayays)b`) with true body-offset
/// D-Bus alignment for nested `a{ss}` variants and structs.
pub fn encode_create_item_body(session: &str, entry: &SecureStorageEntry) -> Vec<u8> {
    let mut buf = Vec::new();

    // Outer properties dictionary `a{sv}`.
    align_vec(&mut buf, 4);
    let props_len_pos = buf.len();
    buf.extend_from_slice(&0u32.to_le_bytes());
    align_vec(&mut buf, 8);
    let props_start = buf.len();

    // Property 1: Label -> variant(string)
    align_vec(&mut buf, 8);
    write_string(&mut buf, "org.freedesktop.Secret.Item.Label");
    write_sig(&mut buf, "s");
    write_string(&mut buf, &format!("{}:{}", entry.service, entry.account));

    // Property 2: Attributes -> variant(a{ss})
    align_vec(&mut buf, 8);
    write_string(&mut buf, "org.freedesktop.Secret.Item.Attributes");
    write_sig(&mut buf, "a{ss}");
    write_dict_ss(
        &mut buf,
        &[
            ("application", "ironside"),
            ("service", &entry.service),
            ("account", &entry.account),
        ],
    );

    let props_byte_len = (buf.len() - props_start) as u32;
    buf[props_len_pos..props_len_pos + 4].copy_from_slice(&props_byte_len.to_le_bytes());

    // Secret struct `(oayays)` aligned on 8-byte boundary.
    align_vec(&mut buf, 8);
    write_string(&mut buf, session);
    write_u32(&mut buf, 0); // empty parameters `ay`
    write_u32(&mut buf, entry.secret.len() as u32);
    buf.extend_from_slice(&entry.secret);
    write_string(&mut buf, "application/octet-stream");
    // `replace: bool` (`u32 = 1`).
    write_u32(&mut buf, 1);

    buf
}

/// Decodes the session object path returned by `OpenSession` (`(vo)`).
pub fn decode_open_session_path(body: &[u8]) -> Option<String> {
    let sig_len = usize::from(*body.first()?);
    let mut idx = 1usize.checked_add(sig_len)?.checked_add(1)?;
    let sig = std::str::from_utf8(body.get(1..1 + sig_len)?).ok()?;
    if sig == "s" {
        idx = (idx + 3) & !3;
        let slen = u32::from_le_bytes(body.get(idx..idx + 4)?.try_into().ok()?) as usize;
        idx = idx.checked_add(4)?.checked_add(slen)?.checked_add(1)?;
    } else if sig == "ay" {
        idx = (idx + 3) & !3;
        let alen = u32::from_le_bytes(body.get(idx..idx + 4)?.try_into().ok()?) as usize;
        idx = idx.checked_add(4)?.checked_add(alen)?;
    } else {
        return None;
    }
    read_dbus_string(body, idx).map(|(path, _)| path)
}

/// Decodes the first object path in a `SearchItems` `(aoao)` reply (unlocked first, then locked).
pub fn decode_first_search_item_path(body: &[u8]) -> Option<String> {
    let unlocked_len = u32::from_le_bytes(body.get(0..4)?.try_into().ok()?) as usize;
    if unlocked_len > 0 {
        return read_dbus_string(body, 4).map(|(path, _)| path);
    }
    let locked_start = 4usize.checked_add(unlocked_len)?;
    let locked_len =
        u32::from_le_bytes(body.get(locked_start..locked_start + 4)?.try_into().ok()?) as usize;
    if locked_len > 0 {
        return read_dbus_string(body, locked_start + 4).map(|(path, _)| path);
    }
    None
}

/// Decodes the secret byte payload from `org.freedesktop.Secret.Item.GetSecret` (`(oayays)`).
pub fn decode_get_secret_value(body: &[u8]) -> Option<Vec<u8>> {
    let (_, after_session) = read_dbus_string(body, 0)?;
    let param_pos = (after_session + 3) & !3;
    let param_len =
        u32::from_le_bytes(body.get(param_pos..param_pos + 4)?.try_into().ok()?) as usize;
    let val_pos = ((param_pos + 4).checked_add(param_len)? + 3) & !3;
    let val_len = u32::from_le_bytes(body.get(val_pos..val_pos + 4)?.try_into().ok()?) as usize;
    let start = val_pos.checked_add(4)?;
    let end = start.checked_add(val_len)?;
    Some(body.get(start..end)?.to_vec())
}

fn align_vec(buf: &mut Vec<u8>, boundary: usize) {
    let rem = buf.len() % boundary;
    if rem != 0 {
        buf.resize(buf.len() + (boundary - rem), 0);
    }
}

fn write_u32(buf: &mut Vec<u8>, v: u32) {
    align_vec(buf, 4);
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_string(buf: &mut Vec<u8>, s: &str) {
    write_u32(buf, s.len() as u32);
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
}

fn write_sig(buf: &mut Vec<u8>, sig: &str) {
    buf.push(sig.len() as u8);
    buf.extend_from_slice(sig.as_bytes());
    buf.push(0);
}

fn write_dict_ss(buf: &mut Vec<u8>, pairs: &[(&str, &str)]) {
    align_vec(buf, 4);
    let len_pos = buf.len();
    buf.extend_from_slice(&0u32.to_le_bytes());
    align_vec(buf, 8);
    let start = buf.len();
    for &(k, v) in pairs {
        align_vec(buf, 8);
        write_string(buf, k);
        write_string(buf, v);
    }
    let byte_len = (buf.len() - start) as u32;
    buf[len_pos..len_pos + 4].copy_from_slice(&byte_len.to_le_bytes());
}

fn read_dbus_string(buf: &[u8], offset: usize) -> Option<(String, usize)> {
    let pos = (offset + 3) & !3;
    let len = u32::from_le_bytes(buf.get(pos..pos + 4)?.try_into().ok()?) as usize;
    let start = pos.checked_add(4)?;
    let end = start.checked_add(len)?;
    let s = std::str::from_utf8(buf.get(start..end)?).ok()?.to_string();
    Some((s, end.checked_add(1)?))
}

#[cfg(target_os = "linux")]
fn open_session(conn: &mut SessionDbusConnection) -> OsCapabilityResult<String> {
    let body = encode_open_session_plain_body();
    let reply = conn
        .call(
            SECRET_BUS,
            SECRET_ROOT,
            "org.freedesktop.Secret.Service",
            "OpenSession",
            "sv",
            &body,
        )
        .map_err(|_| OsCapabilityError::Unavailable)?;
    decode_open_session_path(&reply).ok_or_else(|| {
        OsCapabilityError::Internal("malformed Secret Service OpenSession reply".to_string())
    })
}

#[cfg(target_os = "linux")]
fn search_item(
    conn: &mut SessionDbusConnection,
    key: &SecureStorageKey,
) -> OsCapabilityResult<Option<String>> {
    let body = encode_secret_attributes_dict(&key.service, &key.account);
    let reply = conn
        .call(
            SECRET_BUS,
            SECRET_ROOT,
            "org.freedesktop.Secret.Service",
            "SearchItems",
            "a{ss}",
            &body,
        )
        .map_err(|_| OsCapabilityError::Unavailable)?;
    Ok(decode_first_search_item_path(&reply))
}

#[cfg(target_os = "linux")]
pub fn get(key: &SecureStorageKey) -> OsCapabilityResult<Option<Vec<u8>>> {
    let mut conn = SessionDbusConnection::connect().map_err(|_| OsCapabilityError::Unavailable)?;
    let session = open_session(&mut conn)?;
    let Some(item_path) = search_item(&mut conn, key)? else {
        return Ok(None);
    };
    let mut req = DbusBodyEncoder::new();
    req.push_object_path(&session);
    let reply = conn
        .call(
            SECRET_BUS,
            &item_path,
            "org.freedesktop.Secret.Item",
            "GetSecret",
            "o",
            &req.into_bytes(),
        )
        .map_err(|_| OsCapabilityError::Denied)?;
    decode_get_secret_value(&reply).map(Some).ok_or_else(|| {
        OsCapabilityError::Internal("malformed Secret Service GetSecret reply".to_string())
    })
}

#[cfg(target_os = "linux")]
pub fn set(entry: &SecureStorageEntry) -> OsCapabilityResult<()> {
    let mut conn = SessionDbusConnection::connect().map_err(|_| OsCapabilityError::Unavailable)?;
    let session = open_session(&mut conn)?;
    let body = encode_create_item_body(&session, entry);
    let _ = conn
        .call(
            SECRET_BUS,
            DEFAULT_COLLECTION,
            "org.freedesktop.Secret.Collection",
            "CreateItem",
            "a{sv}(oayays)b",
            &body,
        )
        .map_err(OsCapabilityError::Internal)?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn delete(key: &SecureStorageKey) -> OsCapabilityResult<bool> {
    let mut conn = SessionDbusConnection::connect().map_err(|_| OsCapabilityError::Unavailable)?;
    let Some(item_path) = search_item(&mut conn, key)? else {
        return Ok(false);
    };
    let _ = conn
        .call(
            SECRET_BUS,
            &item_path,
            "org.freedesktop.Secret.Item",
            "Delete",
            "",
            &[],
        )
        .map_err(OsCapabilityError::Internal)?;
    Ok(true)
}
