//! Wire DTO mappers and RFC 4648 Base64 codecs for [`super::CallbackOsCapabilityHost`].

use ironside_core::os_capabilities::{
    BiometricKind, ClipboardFormat, ClipboardImagePayload, ClipboardPayload, DeepLinkRecord,
    DeviceStateSnapshot, FileFilterSpec, NetworkConnectivity, OsCapabilityError,
    OsCapabilityResult, OsPermission, PermissionStatus, PickedItem, PowerSource, ThermalState,
};

use super::json::{JsonObj, JsonVal, j_arr, j_str};

pub(super) fn perm_wire(permission: OsPermission) -> &'static str {
    match permission {
        OsPermission::Camera => "camera",
        OsPermission::Photos => "photos",
        OsPermission::Notifications => "notifications",
        OsPermission::Microphone => "microphone",
        OsPermission::LocationWhenInUse => "location_when_in_use",
        OsPermission::LocationAlways => "location_always",
        OsPermission::Contacts => "contacts",
        OsPermission::Files => "files",
        OsPermission::Bluetooth => "bluetooth",
        OsPermission::Biometrics => "biometrics",
    }
}

pub(super) fn parse_perm(raw: &str) -> OsCapabilityResult<PermissionStatus> {
    match raw {
        "granted" => Ok(PermissionStatus::Granted),
        "limited" => Ok(PermissionStatus::Limited),
        "not_determined" => Ok(PermissionStatus::NotDetermined),
        "denied" => Ok(PermissionStatus::Denied),
        "restricted" => Ok(PermissionStatus::Restricted),
        "permanently_denied" => Ok(PermissionStatus::PermanentlyDenied),
        "unsupported" => Ok(PermissionStatus::Unsupported),
        _ => Err(OsCapabilityError::Internal(format!(
            "unknown permission status: {raw}"
        ))),
    }
}

pub(super) fn parse_bio(raw: &str) -> BiometricKind {
    match raw {
        "fingerprint" => BiometricKind::Fingerprint,
        "face" => BiometricKind::Face,
        "iris" => BiometricKind::Iris,
        "device_credential" => BiometricKind::DeviceCredential,
        "multiple" => BiometricKind::Multiple,
        _ => BiometricKind::None,
    }
}

pub(super) fn j_filters(filters: &[FileFilterSpec]) -> String {
    let items: Vec<String> = filters
        .iter()
        .map(|f| {
            format!(
                "{{\"label\":{},\"extensions\":{}}}",
                j_str(&f.label),
                j_arr(&f.extensions)
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

pub(super) fn parse_picked_item(obj: &JsonObj) -> OsCapabilityResult<PickedItem> {
    let path_or_uri = obj
        .str("path_or_uri")
        .ok_or_else(|| OsCapabilityError::Internal("missing picked item path_or_uri".into()))?;
    Ok(PickedItem {
        path_or_uri: path_or_uri.to_string(),
        display_name: obj.str("display_name").map(str::to_string),
        mime_type: obj.str("mime_type").map(str::to_string),
        size_bytes: obj.u64("size_bytes"),
    })
}

pub(super) fn parse_picked_items(data: &JsonObj) -> OsCapabilityResult<Vec<PickedItem>> {
    data.arr("items").map_or_else(
        || Ok(Vec::new()),
        |arr| {
            arr.iter()
                .filter_map(JsonVal::as_obj)
                .map(parse_picked_item)
                .collect()
        },
    )
}

pub(super) fn parse_deep_links(data: &JsonObj) -> Vec<DeepLinkRecord> {
    data.arr("links").map_or_else(Vec::new, |arr| {
        arr.iter()
            .filter_map(JsonVal::as_obj)
            .filter_map(|obj| {
                let url = obj.str("url")?;
                let scheme = obj
                    .str("scheme")
                    .map(str::to_string)
                    .unwrap_or_else(|| url.split(':').next().unwrap_or("").to_ascii_lowercase());
                Some(DeepLinkRecord {
                    url: url.to_string(),
                    scheme,
                    is_universal: obj.bool("is_universal").unwrap_or(false),
                })
            })
            .collect()
    })
}

pub(super) fn parse_clipboard(
    format: ClipboardFormat,
    data: &JsonObj,
) -> OsCapabilityResult<Option<ClipboardPayload>> {
    if data.bool("found") == Some(false) {
        return Ok(None);
    }
    match format {
        ClipboardFormat::Text => Ok(data.str("text").map(|t| ClipboardPayload::Text {
            text: t.to_string(),
        })),
        ClipboardFormat::Html => Ok(data.str("html").map(|h| ClipboardPayload::Html {
            html: h.to_string(),
            alt_text: data.str("alt_text").map(str::to_string),
        })),
        ClipboardFormat::ImageRgba => {
            let Some(b64) = data.str("rgba_base64") else {
                return Ok(None);
            };
            let img = ClipboardImagePayload {
                width: data.u64("width").unwrap_or(0) as u32,
                height: data.u64("height").unwrap_or(0) as u32,
                rgba: b64_decode(b64)?,
            };
            if !img.is_valid() {
                return Err(OsCapabilityError::Internal(
                    "invalid clipboard image".into(),
                ));
            }
            Ok(Some(ClipboardPayload::Image(img)))
        }
        ClipboardFormat::Files => Ok(data.arr("paths").map(|arr| ClipboardPayload::Files {
            paths: arr
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
        })),
    }
}

pub(super) fn parse_device_state(data: &JsonObj) -> DeviceStateSnapshot {
    let battery_level_percent = data
        .u64("battery_level_percent")
        .map(|v| v.min(100) as u8)
        .or_else(|| {
            data.f64("battery_level")
                .filter(|v| (0.0..=1.0).contains(v))
                .map(|v| (v * 100.0).round().clamp(0.0, 100.0) as u8)
        });
    DeviceStateSnapshot {
        network: match data.str("network").unwrap_or("unknown") {
            "offline" => NetworkConnectivity::Offline,
            "wifi" => NetworkConnectivity::Wifi,
            "cellular" => NetworkConnectivity::Cellular,
            "ethernet" => NetworkConnectivity::Ethernet,
            _ => NetworkConnectivity::Unknown,
        },
        network_metered: data.bool("network_metered").unwrap_or(false),
        battery_level_percent,
        charging: data.bool("charging").unwrap_or(false),
        power_source: match data.str("power_source").unwrap_or("unknown") {
            "battery" => PowerSource::Battery,
            "ac" => PowerSource::Ac,
            "usb" => PowerSource::Usb,
            _ => PowerSource::Unknown,
        },
        low_power_mode: data.bool("low_power_mode").unwrap_or(false),
        thermal_state: match data.str("thermal_state").unwrap_or("nominal") {
            "fair" => ThermalState::Fair,
            "serious" => ThermalState::Serious,
            "critical" => ThermalState::Critical,
            _ => ThermalState::Nominal,
        },
    }
}

pub(super) fn b64_encode(src: &[u8]) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(src.len().div_ceil(3) * 4);
    for chunk in src.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[((n >> 18) & 63) as usize] as char);
        out.push(TBL[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TBL[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TBL[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub(super) fn b64_decode(src: &str) -> OsCapabilityResult<Vec<u8>> {
    let mut out = Vec::with_capacity(src.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for byte in src.bytes().filter(|b| !b.is_ascii_whitespace()) {
        if byte == b'=' {
            break;
        }
        let val = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(OsCapabilityError::Internal("invalid base64 byte".into())),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}
