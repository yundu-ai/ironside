//! Pure-Rust RFC 3986 deep-link URI parser, launch-argument extractor, and OS URL-scheme
//! registration artifact generators (macOS Info.plist, Linux .desktop, Windows Registry).

use std::net::Ipv6Addr;
use std::str::FromStr;

/// Parsed RFC 3986 deep-link URI with percent-decoded components.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeepLinkUri {
    pub scheme: String,
    pub host: Option<String>,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub fragment: Option<String>,
}

impl DeepLinkUri {
    /// Parses an RFC 3986 URI string and percent-decodes host, path, query pairs, and fragment.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\r' | '\n'));
        if trimmed.is_empty() {
            return Err("deep-link URI cannot be empty".to_string());
        }
        if trimmed.chars().any(char::is_control) {
            return Err("deep-link URI contains control characters".to_string());
        }

        let (scheme_raw, after_colon) = trimmed
            .split_once(':')
            .ok_or_else(|| format!("missing scheme separator `:` in URI `{trimmed}`"))?;
        if !is_valid_rfc3986_scheme(scheme_raw) {
            return Err(format!("invalid RFC 3986 scheme `{scheme_raw}`"));
        }
        let scheme = scheme_raw.to_ascii_lowercase();

        let (before_frag, frag_raw) = match after_colon.split_once('#') {
            Some((left, right)) => (left, Some(right)),
            None => (after_colon, None),
        };
        let (hier_part, query_raw) = match before_frag.split_once('?') {
            Some((left, right)) => (left, Some(right)),
            None => (before_frag, None),
        };

        let (host, path) = if let Some(after_slashes) = hier_part.strip_prefix("//") {
            let (authority, path_raw) = match after_slashes.find('/') {
                Some(idx) => (&after_slashes[..idx], &after_slashes[idx..]),
                None => (after_slashes, ""),
            };
            let host = parse_authority_host(authority)?;
            let path = percent_decode(path_raw)?;
            (host, path)
        } else {
            (None, percent_decode(hier_part)?)
        };

        let mut query = Vec::new();
        if let Some(qs) = query_raw
            && !qs.is_empty()
        {
            for pair in qs.split('&') {
                if pair.is_empty() {
                    continue;
                }
                let (k_raw, v_raw) = match pair.split_once('=') {
                    Some((k, v)) => (k, v),
                    None => (pair, ""),
                };
                query.push((percent_decode(k_raw)?, percent_decode(v_raw)?));
            }
        }

        let fragment = match frag_raw {
            Some(f) => Some(percent_decode(f)?),
            None => None,
        };

        Ok(Self {
            scheme,
            host,
            path,
            query,
            fragment,
        })
    }

    /// Returns the first query parameter value matching `key`, if present.
    pub fn query_param(&self, key: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

fn is_valid_rfc3986_scheme(scheme: &str) -> bool {
    let mut bytes = scheme.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

fn parse_authority_host(authority: &str) -> Result<Option<String>, String> {
    if authority.is_empty() {
        return Ok(None);
    }
    // Strip optional `userinfo@` prefix.
    let host_port = match authority.rsplit_once('@') {
        Some((_, right)) => right,
        None => authority,
    };
    if host_port.is_empty() {
        return Ok(None);
    }
    if let Some(rest) = host_port.strip_prefix('[') {
        let Some((ipv6, tail)) = rest.split_once(']') else {
            return Err(format!("unclosed IPv6 host bracket in `{authority}`"));
        };
        if !tail.is_empty() {
            let Some(port) = tail.strip_prefix(':') else {
                return Err(format!("invalid authority port suffix `{tail}`"));
            };
            validate_port(port, authority)?;
        }
        let parsed = Ipv6Addr::from_str(ipv6)
            .map_err(|_| format!("invalid IPv6 host `[{ipv6}]` in authority `{authority}`"))?;
        return Ok(Some(format!("[{parsed}]")));
    }
    if host_port.contains('[') || host_port.contains(']') {
        return Err(format!("unexpected bracket in authority `{authority}`"));
    }
    let host_raw = match host_port.split_once(':') {
        Some((h, port)) => {
            validate_port(port, authority)?;
            h
        }
        None => host_port,
    };
    if host_raw.is_empty() {
        return Ok(None);
    }
    let decoded = percent_decode(host_raw)?;
    Ok(Some(decoded.to_ascii_lowercase()))
}

fn validate_port(port: &str, authority: &str) -> Result<Option<u16>, String> {
    if port.is_empty() {
        return Ok(None);
    }
    if !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid port `{port}` in authority `{authority}`"));
    }
    let parsed = port
        .parse::<u16>()
        .map_err(|_| format!("port `{port}` out of range in authority `{authority}`"))?;
    Ok(Some(parsed))
}

fn decode_hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Percent-decodes an RFC 3986 URI component into UTF-8 text.
pub fn percent_decode(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(format!("truncated percent-encoding in `{input}`"));
            }
            let hi = decode_hex_nibble(bytes[i + 1])
                .ok_or_else(|| format!("invalid hex escape in `{input}`"))?;
            let lo = decode_hex_nibble(bytes[i + 2])
                .ok_or_else(|| format!("invalid hex escape in `{input}`"))?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out)
        .map_err(|err| format!("percent-decoded bytes are not valid UTF-8: {err}"))
}

/// Extracts valid deep-link URIs matching `allowed_schemes` from OS launch arguments (e.g. `argv`).
pub fn parse_launch_deep_links(args: &[String], allowed_schemes: &[&str]) -> Vec<DeepLinkUri> {
    if allowed_schemes.is_empty() {
        return Vec::new();
    }
    let mut results = Vec::new();
    for arg in args {
        let trimmed = arg.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\r' | '\n'));
        // Skip Windows drive paths like `C:\app\bin.exe` even if a single-letter scheme is tested.
        if trimmed.len() >= 3
            && trimmed.as_bytes()[0].is_ascii_alphabetic()
            && trimmed.as_bytes()[1] == b':'
            && trimmed.as_bytes()[2] == b'\\'
        {
            continue;
        }
        if let Ok(uri) = DeepLinkUri::parse(trimmed)
            && allowed_schemes
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(&uri.scheme))
        {
            results.push(uri);
        }
    }
    results
}

/// Declarative OS custom URL-scheme registration descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlSchemeRegistration {
    pub scheme: String,
    pub app_name: String,
    pub bundle_id: String,
    pub executable_path: String,
}

impl UrlSchemeRegistration {
    pub fn new(
        scheme: impl Into<String>,
        app_name: impl Into<String>,
        bundle_id: impl Into<String>,
        executable_path: impl Into<String>,
    ) -> Self {
        Self {
            scheme: scheme.into(),
            app_name: app_name.into(),
            bundle_id: bundle_id.into(),
            executable_path: executable_path.into(),
        }
    }

    fn normalized_scheme(&self) -> String {
        self.scheme
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .to_ascii_lowercase()
    }

    /// Generates the macOS `Info.plist` `CFBundleURLTypes` XML fragment for this scheme.
    pub fn to_macos_info_plist_fragment(&self) -> String {
        let scheme = escape_xml(&self.normalized_scheme());
        let bundle_id = escape_xml(&sanitize_single_line(&self.bundle_id));
        format!(
            "<key>CFBundleURLTypes</key>\n\
             <array>\n\
             \t<dict>\n\
             \t\t<key>CFBundleURLName</key>\n\
             \t\t<string>{bundle_id}</string>\n\
             \t\t<key>CFBundleURLSchemes</key>\n\
             \t\t<array>\n\
             \t\t\t<string>{scheme}</string>\n\
             \t\t</array>\n\
             \t</dict>\n\
             </array>\n"
        )
    }

    /// Generates a Freedesktop `.desktop` entry registering `x-scheme-handler/<scheme>`.
    pub fn to_linux_desktop_entry(&self) -> String {
        let scheme = self.normalized_scheme();
        let name = sanitize_single_line(&self.app_name);
        let exec = escape_desktop_exec_arg(&sanitize_single_line(&self.executable_path));
        format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name={name}\n\
             Exec={exec} %u\n\
             Terminal=false\n\
             NoDisplay=true\n\
             MimeType=x-scheme-handler/{scheme};\n"
        )
    }

    /// Generates a Windows Registry Editor (`.reg`) script under `HKCU\Software\Classes\<scheme>`.
    pub fn to_windows_registry_script(&self) -> String {
        let scheme = self.normalized_scheme();
        let app_name = escape_reg_string(&sanitize_single_line(&self.app_name));
        let exe = escape_reg_string(&sanitize_single_line(&self.executable_path));
        format!(
            "Windows Registry Editor Version 5.00\r\n\
             ; Register URL scheme under HKCU\\Software\\Classes\\{scheme}\r\n\
             \r\n\
             [HKEY_CURRENT_USER\\Software\\Classes\\{scheme}]\r\n\
             @=\"URL:{app_name} Protocol\"\r\n\
             \"URL Protocol\"=\"\"\r\n\
             \r\n\
             [HKEY_CURRENT_USER\\Software\\Classes\\{scheme}\\DefaultIcon]\r\n\
             @=\"{exe},0\"\r\n\
             \r\n\
             [HKEY_CURRENT_USER\\Software\\Classes\\{scheme}\\shell\\open\\command]\r\n\
             @=\"\\\"{exe}\\\" \\\"%1\\\"\"\r\n"
        )
    }
}

fn sanitize_single_line(input: &str) -> String {
    input.chars().filter(|c| !c.is_control()).collect()
}

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn escape_desktop_exec_arg(path: &str) -> String {
    let mut escaped = String::with_capacity(path.len() + 2);
    escaped.push('"');
    for ch in path.chars() {
        match ch {
            '\\' | '"' | '$' | '`' => {
                escaped.push('\\');
                escaped.push(ch);
            }
            c => escaped.push(c),
        }
    }
    escaped.push('"');
    escaped
}

fn escape_reg_string(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c => out.push(c),
        }
    }
    out
}
