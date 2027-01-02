//! Strict HTTPS URL parser and synchronous HTTP/1.1 response codec (supports `Content-Length`,
//! `Transfer-Encoding: chunked`, strict `https://` redirect resolution, and bounded body reads).

use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Cursor, Read};

use rustls_pki_types::ServerName;

use crate::manifest::validate_https_url;
use crate::state::UpdaterError;

const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_CHUNK_LINE_BYTES: usize = 4 * 1024;

#[derive(Debug, Clone)]
pub(super) struct ParsedHttpsUrl {
    pub(super) host: String,
    pub(super) port: u16,
    pub(super) is_ipv6: bool,
    pub(super) path_and_query: String,
    pub(super) server_name: ServerName<'static>,
}

impl ParsedHttpsUrl {
    pub(super) fn host_header(&self) -> String {
        let host_part = if self.is_ipv6 {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.port == 443 {
            host_part
        } else {
            format!("{host_part}:{}", self.port)
        }
    }
}

fn insecure(url: &str) -> UpdaterError {
    UpdaterError::InsecureUrl {
        url: url.to_string(),
    }
}

fn transport_err(url: &str, reason: impl Into<String>) -> UpdaterError {
    UpdaterError::TransportFailed {
        url: url.to_string(),
        reason: reason.into(),
    }
}

/// Strictly parses an `https://` URL into host, port, path+query, and TLS [`ServerName`].
pub(super) fn parse_https_url(url: &str) -> Result<ParsedHttpsUrl, UpdaterError> {
    validate_https_url(url)?;
    let without_scheme = url.strip_prefix("https://").ok_or_else(|| insecure(url))?;
    let without_frag = without_scheme.split('#').next().unwrap_or("");
    let split_idx = without_frag.find(['/', '?']).unwrap_or(without_frag.len());
    let authority = &without_frag[..split_idx];
    let tail = &without_frag[split_idx..];

    if authority.is_empty() || authority.contains('@') {
        return Err(insecure(url));
    }

    let (host, port, is_ipv6) = if let Some(rest) = authority.strip_prefix('[') {
        let end_bracket = rest.find(']').ok_or_else(|| insecure(url))?;
        let host_str = &rest[..end_bracket];
        let after = &rest[end_bracket + 1..];
        let port = if after.is_empty() {
            443
        } else if let Some(p) = after.strip_prefix(':') {
            parse_port(p, url)?
        } else {
            return Err(insecure(url));
        };
        (host_str.to_string(), port, true)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        if h.is_empty() || h.contains(':') {
            return Err(insecure(url));
        }
        (h.to_string(), parse_port(p, url)?, false)
    } else {
        (authority.to_string(), 443, false)
    };

    if host.is_empty() {
        return Err(insecure(url));
    }
    let server_name = ServerName::try_from(host.clone()).map_err(|_| insecure(url))?;
    let path_and_query = if tail.is_empty() {
        "/".to_string()
    } else if tail.starts_with('?') {
        format!("/{tail}")
    } else {
        tail.to_string()
    };

    Ok(ParsedHttpsUrl {
        host,
        port,
        is_ipv6,
        path_and_query,
        server_name,
    })
}

fn parse_port(raw: &str, url: &str) -> Result<u16, UpdaterError> {
    let port: u16 = raw.parse().map_err(|_| insecure(url))?;
    if port == 0 {
        return Err(insecure(url));
    }
    Ok(port)
}

/// Resolves an HTTP `Location` header while rejecting any non-HTTPS or downgrade redirect.
pub(super) fn resolve_redirect_url(
    current: &ParsedHttpsUrl,
    location: &str,
) -> Result<String, UpdaterError> {
    let trimmed = location.trim();
    if trimmed.is_empty()
        || trimmed
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return Err(insecure(location));
    }
    if trimmed.starts_with("https://") {
        let _ = parse_https_url(trimmed)?;
        return Ok(trimmed.to_string());
    }
    if trimmed.starts_with('/') && !trimmed.starts_with("//") {
        let resolved = format!("https://{}{trimmed}", current.host_header());
        let _ = parse_https_url(&resolved)?;
        return Ok(resolved);
    }
    Err(insecure(trimmed))
}

/// Derives the sibling detached signature URL (`latest.json` -> `latest.json.sig`) preserving any
/// query string.
pub(super) fn sibling_signature_url(manifest_url: &str) -> String {
    let no_frag = manifest_url.split('#').next().unwrap_or(manifest_url);
    match no_frag.split_once('?') {
        Some((base, query)) => format!("{base}.sig?{query}"),
        None => format!("{no_frag}.sig"),
    }
}

pub(super) fn format_http_get_request(parsed: &ParsedHttpsUrl, user_agent: &str) -> String {
    let safe_ua: String = user_agent
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n'))
        .collect();
    let ua = if safe_ua.is_empty() {
        "ironside-updater/0.6"
    } else {
        safe_ua.as_str()
    };
    format!(
        "GET {} HTTP/1.1\r\n\
         Host: {}\r\n\
         User-Agent: {ua}\r\n\
         Accept: */*\r\n\
         Accept-Encoding: identity\r\n\
         Connection: close\r\n\r\n",
        parsed.path_and_query,
        parsed.host_header()
    )
}

#[derive(Debug)]
pub(super) struct HttpResponse {
    pub(super) status: u16,
    pub(super) headers: BTreeMap<String, String>,
    pub(super) body: Vec<u8>,
}

pub(super) fn is_redirect_status(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

pub(super) fn read_http_response<R: Read>(
    reader: &mut R,
    url: &str,
    max_body_bytes: usize,
) -> Result<HttpResponse, UpdaterError> {
    let mut header_buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        if let Some(pos) = find_header_terminator(&header_buf) {
            break pos;
        }
        if header_buf.len() >= MAX_HEADER_BYTES {
            return Err(transport_err(
                url,
                "HTTP response headers exceed 64 KiB limit",
            ));
        }
        let n = reader
            .read(&mut chunk)
            .map_err(|e| transport_err(url, format!("failed reading HTTP headers: {e}")))?;
        if n == 0 {
            return Err(transport_err(
                url,
                "unexpected EOF while reading HTTP headers",
            ));
        }
        header_buf.extend_from_slice(&chunk[..n]);
    };

    let head_bytes = &header_buf[..header_end];
    let leftover = header_buf[header_end + 4..].to_vec();
    let head_str = std::str::from_utf8(head_bytes)
        .map_err(|e| transport_err(url, format!("non-UTF-8 HTTP headers: {e}")))?;

    let mut lines = head_str.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| transport_err(url, "empty HTTP response"))?;
    let status = parse_status_line(status_line, url)?;

    let mut headers = BTreeMap::<String, String>::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (name, val) = line
            .split_once(':')
            .ok_or_else(|| transport_err(url, format!("malformed HTTP header `{line}`")))?;
        let key = name.trim().to_ascii_lowercase();
        let value = val.trim().to_string();
        headers
            .entry(key)
            .and_modify(|existing| {
                existing.push_str(", ");
                existing.push_str(&value);
            })
            .or_insert(value);
    }

    if is_redirect_status(status) {
        return Ok(HttpResponse {
            status,
            headers,
            body: Vec::new(),
        });
    }

    let mut body_stream = Cursor::new(leftover).chain(reader);
    let is_chunked = headers.get("transfer-encoding").is_some_and(|te| {
        te.split(',')
            .any(|tok| tok.trim().eq_ignore_ascii_case("chunked"))
    });

    let body = if is_chunked {
        read_chunked_body(&mut body_stream, url, max_body_bytes)?
    } else if let Some(cl_raw) = headers.get("content-length") {
        let len: usize = cl_raw
            .trim()
            .parse()
            .map_err(|_| transport_err(url, format!("invalid Content-Length `{cl_raw}`")))?;
        if len > max_body_bytes {
            return Err(transport_err(
                url,
                format!("response size {len} exceeds maximum limit of {max_body_bytes} bytes"),
            ));
        }
        let mut buf = vec![0u8; len];
        body_stream
            .read_exact(&mut buf)
            .map_err(|e| transport_err(url, format!("truncated HTTP body: {e}")))?;
        buf
    } else {
        read_bounded_to_eof(&mut body_stream, url, max_body_bytes)?
    };

    Ok(HttpResponse {
        status,
        headers,
        body,
    })
}

fn find_header_terminator(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn parse_status_line(line: &str, url: &str) -> Result<u16, UpdaterError> {
    let mut parts = line.split_whitespace();
    let version = parts
        .next()
        .ok_or_else(|| transport_err(url, "missing HTTP version"))?;
    if !version.starts_with("HTTP/1.") {
        return Err(transport_err(
            url,
            format!("unsupported HTTP version `{version}`"),
        ));
    }
    let code_str = parts
        .next()
        .ok_or_else(|| transport_err(url, "missing HTTP status code"))?;
    code_str
        .parse::<u16>()
        .map_err(|_| transport_err(url, format!("invalid HTTP status code `{code_str}`")))
}

fn read_chunked_body<R: Read>(
    reader: &mut R,
    url: &str,
    max_body_bytes: usize,
) -> Result<Vec<u8>, UpdaterError> {
    let mut br = BufReader::new(reader);
    let mut out = Vec::new();
    let mut line_buf = Vec::new();

    loop {
        line_buf.clear();
        read_crlf_line(&mut br, &mut line_buf, url)?;
        let line_str = std::str::from_utf8(&line_buf)
            .map_err(|e| transport_err(url, format!("invalid chunk header UTF-8: {e}")))?;
        let size_hex = line_str.split(';').next().unwrap_or("").trim();
        let chunk_len = usize::from_str_radix(size_hex, 16)
            .map_err(|_| transport_err(url, format!("invalid chunk size `{size_hex}`")))?;

        if chunk_len == 0 {
            // Drain optional trailer lines up to the terminating empty CRLF line.
            loop {
                line_buf.clear();
                read_crlf_line(&mut br, &mut line_buf, url)?;
                if line_buf.is_empty() {
                    break;
                }
            }
            return Ok(out);
        }

        let new_total = out.len().saturating_add(chunk_len);
        if new_total > max_body_bytes {
            return Err(transport_err(
                url,
                format!("chunked response exceeds maximum limit of {max_body_bytes} bytes"),
            ));
        }
        let start = out.len();
        out.resize(new_total, 0);
        br.read_exact(&mut out[start..])
            .map_err(|e| transport_err(url, format!("truncated chunk payload: {e}")))?;

        let mut crlf = [0u8; 2];
        br.read_exact(&mut crlf)
            .map_err(|e| transport_err(url, format!("missing CRLF after chunk: {e}")))?;
        if crlf != *b"\r\n" {
            return Err(transport_err(
                url,
                "malformed chunk delimiter (expected CRLF)",
            ));
        }
    }
}

fn read_crlf_line<R: BufRead>(
    reader: &mut R,
    buf: &mut Vec<u8>,
    url: &str,
) -> Result<(), UpdaterError> {
    let mut limited = reader.take((MAX_CHUNK_LINE_BYTES + 2) as u64);
    let n = limited
        .read_until(b'\n', buf)
        .map_err(|e| transport_err(url, format!("failed reading chunked line: {e}")))?;
    if n == 0 || !buf.ends_with(b"\r\n") {
        return Err(transport_err(
            url,
            "malformed or oversized chunk header line",
        ));
    }
    buf.truncate(buf.len() - 2);
    Ok(())
}

fn read_bounded_to_eof<R: Read>(
    reader: &mut R,
    url: &str,
    max_body_bytes: usize,
) -> Result<Vec<u8>, UpdaterError> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = match reader.read(&mut chunk) {
            Ok(0) => return Ok(out),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(transport_err(url, format!("failed reading HTTP body: {e}"))),
        };
        if out.len().saturating_add(n) > max_body_bytes {
            return Err(transport_err(
                url,
                format!("response body exceeds maximum limit of {max_body_bytes} bytes"),
            ));
        }
        out.extend_from_slice(&chunk[..n]);
    }
}
