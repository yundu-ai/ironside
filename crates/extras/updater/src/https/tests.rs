//! Real loopback TLS 1.3 integration tests for [`HttpsUpdateTransport`].

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use rustls::{RootCertStore, ServerConfig, ServerConnection, StreamOwned};
use rustls_pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

use crate::{
    AppUpdater, AppUpdaterConfig, BootRecoveryOutcome, MacOsUpdaterAdapter, UpdateApplyOutcome,
    UpdateManifest, UpdateTargetArtifact, UpdateTransport, UpdaterError,
    ed25519_public_key_from_seed, ed25519_sign, hex_encode, sha256_hex,
};

use super::{HttpsTransportConfig, HttpsUpdateTransport, tls_crypto_provider};

static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

// ---- Minimal pure-Rust ASN.1 DER builder for deterministic Ed25519 X.509 v3 test certs ----

fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len() + 5);
    out.push(tag);
    let len = content.len();
    if len < 0x80 {
        out.push(len as u8);
    } else if len <= 0xFF {
        out.push(0x81);
        out.push(len as u8);
    } else {
        out.push(0x82);
        out.push((len >> 8) as u8);
        out.push((len & 0xFF) as u8);
    }
    out.extend_from_slice(content);
    out
}

fn der_seq(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut body = Vec::new();
    for p in parts {
        body.extend_from_slice(p);
    }
    der_tlv(0x30, &body)
}

fn der_oid(encoded: &[u8]) -> Vec<u8> {
    der_tlv(0x06, encoded)
}

fn der_bit_string(bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(bytes.len() + 1);
    body.push(0); // 0 unused bits
    body.extend_from_slice(bytes);
    der_tlv(0x03, &body)
}

fn der_cn_name(cn: &str) -> Vec<u8> {
    // OID 2.5.4.3 (commonName) = 55 04 03
    let atv = der_seq(&[der_oid(&[0x55, 0x04, 0x03]), der_tlv(0x0C, cn.as_bytes())]);
    der_seq(&[der_tlv(0x31, &atv)])
}

fn der_ext(oid: &[u8], critical: bool, value: Vec<u8>) -> Vec<u8> {
    let mut parts = vec![der_oid(oid)];
    if critical {
        parts.push(der_tlv(0x01, &[0xFF]));
    }
    parts.push(der_tlv(0x04, &value));
    der_seq(&parts)
}

fn ed25519_alg_id() -> Vec<u8> {
    // OID 1.3.101.112 (id-Ed25519) = 2B 65 70
    der_seq(&[der_oid(&[0x2B, 0x65, 0x70])])
}

fn build_ed25519_x509_cert(
    serial: u8,
    issuer_cn: &str,
    subject_cn: &str,
    subject_pub: &[u8; 32],
    signer_seed: &[u8; 32],
    is_ca: bool,
) -> CertificateDer<'static> {
    let version = der_tlv(0xA0, &der_tlv(0x02, &[2])); // v3
    let serial_num = der_tlv(0x02, &[serial]);
    let alg = ed25519_alg_id();
    let issuer = der_cn_name(issuer_cn);
    let validity = der_seq(&[
        der_tlv(0x18, b"20200101000000Z"),
        der_tlv(0x18, b"20991231235959Z"),
    ]);
    let subject = der_cn_name(subject_cn);
    let spki = der_seq(&[alg.clone(), der_bit_string(subject_pub)]);

    let mut exts = Vec::new();
    // BasicConstraints (2.5.29.19 = 55 1D 13)
    let bc_val = if is_ca {
        der_seq(&[der_tlv(0x01, &[0xFF])])
    } else {
        der_seq(&[])
    };
    exts.push(der_ext(&[0x55, 0x1D, 0x13], true, bc_val));

    // KeyUsage (2.5.29.15 = 55 1D 0F): keyCertSign (bit 5 -> 0x04) vs digitalSignature (bit 0 -> 0x80)
    let ku_val = if is_ca {
        der_tlv(0x03, &[0x02, 0x04])
    } else {
        der_tlv(0x03, &[0x07, 0x80])
    };
    exts.push(der_ext(&[0x55, 0x1D, 0x0F], true, ku_val));

    if !is_ca {
        // ExtendedKeyUsage (2.5.29.37 = 55 1D 25): serverAuth (1.3.6.1.5.5.7.3.1)
        let eku_val = der_seq(&[der_oid(&[0x2B, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x01])]);
        exts.push(der_ext(&[0x55, 0x1D, 0x25], false, eku_val));
        // SubjectAltName (2.5.29.17 = 55 1D 11): IP 127.0.0.1 ([7]) + DNS localhost ([2])
        let san_val = der_seq(&[der_tlv(0x87, &[127, 0, 0, 1]), der_tlv(0x82, b"localhost")]);
        exts.push(der_ext(&[0x55, 0x1D, 0x11], false, san_val));
    }

    let ext_seq = der_tlv(0xA3, &der_seq(&exts));
    let tbs = der_seq(&[
        version,
        serial_num,
        alg.clone(),
        issuer,
        validity,
        subject,
        spki,
        ext_seq,
    ]);
    let sig = ed25519_sign(signer_seed, &tbs);
    CertificateDer::from(der_seq(&[tbs, alg, der_bit_string(&sig)]))
}

fn ed25519_pkcs8_key(seed: &[u8; 32]) -> PrivateKeyDer<'static> {
    // RFC 8410 PKCS#8 v1 Ed25519 private key DER prefix + 32-byte seed.
    let mut der = vec![
        0x30, 0x2E, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2B, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    der.extend_from_slice(seed);
    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(der))
}

struct TestPki {
    root_store: RootCertStore,
    server_config: Arc<ServerConfig>,
}

fn make_test_pki(ca_seed: [u8; 32], leaf_seed: [u8; 32]) -> TestPki {
    let ca_pub = ed25519_public_key_from_seed(&ca_seed);
    let leaf_pub = ed25519_public_key_from_seed(&leaf_seed);
    let ca_cert = build_ed25519_x509_cert(
        1,
        "Ironside Test CA",
        "Ironside Test CA",
        &ca_pub,
        &ca_seed,
        true,
    );
    let leaf_cert = build_ed25519_x509_cert(
        2,
        "Ironside Test CA",
        "localhost",
        &leaf_pub,
        &ca_seed,
        false,
    );

    let mut root_store = RootCertStore::empty();
    root_store.add(ca_cert.clone()).expect("add test CA cert");

    let server_config = ServerConfig::builder_with_provider(tls_crypto_provider())
        .with_safe_default_protocol_versions()
        .expect("tls versions")
        .with_no_client_auth()
        .with_single_cert(vec![leaf_cert, ca_cert], ed25519_pkcs8_key(&leaf_seed))
        .expect("server cert");

    TestPki {
        root_store,
        server_config: Arc::new(server_config),
    }
}

fn spawn_tls_server(
    server_config: Arc<ServerConfig>,
    max_requests: usize,
    handler: impl Fn(&str) -> Vec<u8> + Send + Sync + 'static,
) -> (u16, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().expect("local addr").port();
    let handler = Arc::new(handler);

    let handle = thread::spawn(move || {
        for _ in 0..max_requests {
            let Ok((tcp, _)) = listener.accept() else {
                break;
            };
            let _ = tcp.set_read_timeout(Some(Duration::from_secs(5)));
            let _ = tcp.set_write_timeout(Some(Duration::from_secs(5)));
            let conn = ServerConnection::new(Arc::clone(&server_config)).expect("server conn");
            let mut tls = StreamOwned::new(conn, tcp);

            let mut req_buf = Vec::new();
            let mut tmp = [0u8; 512];
            let mut read_ok = false;
            while req_buf.len() < 8192 {
                match tls.read(&mut tmp) {
                    Ok(0) => break,
                    Ok(n) => {
                        req_buf.extend_from_slice(&tmp[..n]);
                        if req_buf.windows(4).any(|w| w == b"\r\n\r\n") {
                            read_ok = true;
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            if !read_ok {
                continue;
            }
            let req_str = String::from_utf8_lossy(&req_buf);
            let path = req_str
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or("/");
            let response = handler(path);
            let _ = tls.write_all(&response);
            let _ = tls.flush();
            tls.conn.send_close_notify();
            let _ = tls.flush();
        }
    });

    (port, handle)
}

fn http_ok(body: &[u8], extra_headers: &str) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n{extra_headers}Connection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

fn http_chunked_ok(chunks: &[&[u8]]) -> Vec<u8> {
    let mut out =
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n".to_vec();
    for c in chunks {
        out.extend_from_slice(format!("{:X}\r\n", c.len()).as_bytes());
        out.extend_from_slice(c);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"0\r\n\r\n");
    out
}

fn http_redirect(status: u16, location: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status} Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .into_bytes()
}

#[test]
fn real_loopback_tls_end_to_end_updater_with_redirect_and_chunked_artifact() {
    let pki = make_test_pki([0xA1; 32], [0xB2; 32]);
    let release_seed = [0x77; 32];
    let release_pk = ed25519_public_key_from_seed(&release_seed);
    let payload = b"ironside-macos-v2.0.0-real-tls-binary-payload";

    // Bind first so manifest URLs contain the real ephemeral loopback port.
    let listener = TcpListener::bind("127.0.0.1:0").expect("probe port");
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let manifest_url = format!("https://127.0.0.1:{port}/releases/latest.json");
    let redirect_artifact_url = format!("https://127.0.0.1:{port}/download/v2.0.0");
    let final_artifact_path = "/cdn/ironside-2.0.0.bin";

    let mut targets = BTreeMap::new();
    targets.insert(
        "macos-aarch64".to_string(),
        UpdateTargetArtifact {
            url: redirect_artifact_url.clone(),
            delta_url: None,
            sha256: sha256_hex(payload),
            signature_ed25519: hex_encode(&ed25519_sign(&release_seed, payload)),
            format: "macos-app".to_string(),
        },
    );
    let manifest = UpdateManifest {
        version: "2.0.0".to_string(),
        release_notes: "Real TLS 1.3 updater release".to_string(),
        published_at: "2026-12-28T00:00:00Z".to_string(),
        targets,
    };
    let manifest_json = manifest.to_json();
    let manifest_sig = manifest.sign_manifest(&release_seed);

    let srv_listener = TcpListener::bind(("127.0.0.1", port)).expect("rebind loopback");
    let srv_cfg = Arc::clone(&pki.server_config);
    let mj = manifest_json.clone();
    let ms = manifest_sig.clone();
    let final_loc = format!("https://127.0.0.1:{port}{final_artifact_path}");
    let srv_thread = thread::spawn(move || {
        // Expect 4 HTTPS requests: latest.json, latest.json.sig, 302 redirect, chunked artifact.
        for _ in 0..4 {
            let (tcp, _) = srv_listener.accept().expect("accept");
            let conn = ServerConnection::new(Arc::clone(&srv_cfg)).expect("server conn");
            let mut tls = StreamOwned::new(conn, tcp);
            let mut req_buf = Vec::new();
            let mut tmp = [0u8; 512];
            while !req_buf.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = tls.read(&mut tmp).expect("read req");
                if n == 0 {
                    break;
                }
                req_buf.extend_from_slice(&tmp[..n]);
            }
            let req_str = String::from_utf8_lossy(&req_buf);
            let path = req_str
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or("/");
            let resp = match path {
                "/releases/latest.json" => http_ok(mj.as_bytes(), ""),
                "/releases/latest.json.sig" => http_ok(format!("{ms}\n").as_bytes(), ""),
                "/download/v2.0.0" => http_redirect(302, &final_loc),
                p if p == final_artifact_path => {
                    let mid = payload.len() / 2;
                    http_chunked_ok(&[&payload[..mid], &payload[mid..]])
                }
                _ => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_vec(),
            };
            let _ = tls.write_all(&resp);
            let _ = tls.flush();
            tls.conn.send_close_notify();
            let _ = tls.flush();
        }
    });

    let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let root =
        std::env::temp_dir().join(format!("ironside-https-e2e-{}-{seq}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let install_path = root.join("Ironside.app");
    fs::write(&install_path, b"v1.0.0-old").unwrap();

    let transport = HttpsUpdateTransport::with_root_certs(
        pki.root_store,
        HttpsTransportConfig::default()
            .with_connect_timeout(Duration::from_secs(5))
            .with_io_timeout(Duration::from_secs(5)),
    )
    .expect("build https transport");

    let mut updater = AppUpdater::new(
        AppUpdaterConfig {
            current_version: "1.0.0".to_string(),
            target_key: "macos-aarch64".to_string(),
            manifest_url,
            public_key_ed25519: release_pk,
            install_path: install_path.clone(),
            staging_root: root.join("staging"),
            state_dir: root.join("state"),
            prefer_delta: false,
        },
        transport,
        MacOsUpdaterAdapter::direct_distribution(),
    );

    updater
        .check_for_updates()
        .expect("real TLS check_for_updates");
    let receipt = updater
        .download_and_stage()
        .expect("real TLS download_and_stage");
    assert_eq!(receipt.size_bytes, payload.len());
    assert!(matches!(
        updater.apply_staged_update().expect("apply"),
        UpdateApplyOutcome::AppliedPendingRestart { ref to_version, .. } if to_version == "2.0.0"
    ));
    assert_eq!(fs::read(&install_path).unwrap(), payload);
    assert_eq!(
        updater.confirm_boot_healthy().expect("confirm"),
        BootRecoveryOutcome::ConfirmedHealthy {
            version: "2.0.0".to_string()
        }
    );

    srv_thread.join().expect("server thread");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn https_transport_supports_header_signature_and_rejects_http_downgrade_untrusted_and_oversized() {
    let trusted_pki = make_test_pki([0x12; 32], [0x34; 32]);
    let untrusted_pki = make_test_pki([0x99; 32], [0x88; 32]);

    let (port, srv_handle) =
        spawn_tls_server(trusted_pki.server_config, 6, move |path| match path {
            "/hdr-manifest.json" => http_ok(
                br#"{"version":"1.0.0"}"#,
                "X-Ironside-Signature-Ed25519: deadbeef\r\n",
            ),
            "/downgrade" => http_redirect(302, "http://127.0.0.1:80/evil.bin"),
            "/big" => http_ok(&vec![0xAB; 2048], ""),
            "/loop" => http_redirect(307, "/loop"),
            _ => http_ok(b"ok", ""),
        });

    let transport = HttpsUpdateTransport::with_root_certs(
        trusted_pki.root_store.clone(),
        HttpsTransportConfig::default()
            .with_max_artifact_bytes(512)
            .with_max_redirects(2),
    )
    .expect("transport");

    // 1. Plain http:// rejected without opening a socket.
    assert!(matches!(
        transport.download_artifact("http://127.0.0.1/app.bin"),
        Err(UpdaterError::InsecureUrl { .. })
    ));
    assert!(matches!(
        transport.fetch_manifest("http://127.0.0.1/latest.json"),
        Err(UpdaterError::InsecureUrl { .. })
    ));

    // 2. Signature header avoids extra .sig request.
    let signed = transport
        .fetch_manifest(&format!("https://127.0.0.1:{port}/hdr-manifest.json"))
        .expect("header signature manifest");
    assert_eq!(signed.manifest_json, r#"{"version":"1.0.0"}"#);
    assert_eq!(signed.signature_ed25519, "deadbeef");

    // 3. HTTPS -> HTTP downgrade redirect MUST return InsecureUrl.
    assert!(matches!(
        transport.download_artifact(&format!("https://127.0.0.1:{port}/downgrade")),
        Err(UpdaterError::InsecureUrl { url }) if url.starts_with("http://")
    ));

    // 4. Oversized artifact rejected before buffering unbounded memory.
    assert!(matches!(
        transport.download_artifact(&format!("https://127.0.0.1:{port}/big")),
        Err(UpdaterError::TransportFailed { reason, .. }) if reason.contains("exceeds maximum limit")
    ));

    // 5. Redirect loop bounded by max_redirects.
    assert!(matches!(
        transport.download_artifact(&format!("https://127.0.0.1:{port}/loop")),
        Err(UpdaterError::TransportFailed { reason, .. }) if reason.contains("redirect")
    ));

    // 6. Untrusted server certificate rejected during TLS handshake.
    let (bad_port, bad_handle) =
        spawn_tls_server(untrusted_pki.server_config, 1, |_| http_ok(b"secret", ""));
    assert!(matches!(
        transport.download_artifact(&format!("https://127.0.0.1:{bad_port}/secret")),
        Err(UpdaterError::TransportFailed { .. })
    ));

    // 7. Default Mozilla/WebPKI root cert store constructor initializes cleanly.
    let default_transport = HttpsUpdateTransport::new().expect("default webpki-roots transport");
    assert!(matches!(
        default_transport.download_artifact("http://example.com/a.bin"),
        Err(UpdaterError::InsecureUrl { .. })
    ));

    bad_handle.join().expect("untrusted server");
    srv_handle.join().expect("trusted server");
}
