use super::options::{
    DEFAULT_SERIAL_BUFFER_SIZE, SerialDataBits, SerialFlowControl, SerialOptions, SerialParity,
    SerialStopBits, WIN32_EVENPARITY, WIN32_F_BINARY, WIN32_F_OUTX_CTS_FLOW, WIN32_F_PARITY,
    WIN32_NOPARITY, WIN32_ODDPARITY, WIN32_ONESTOPBIT, WIN32_RTS_CONTROL_HANDSHAKE,
    WIN32_TWOSTOPBITS, map_win32_dcb_config,
};
use super::{DEFAULT_HARDWARE_BAUD, SerialPortTransport};

#[test]
fn serial_options_defaults_and_builder_match_web_serial_spec() {
    let defaults = SerialOptions::default();
    assert_eq!(defaults.baud_rate, DEFAULT_HARDWARE_BAUD);
    assert_eq!(defaults.data_bits, SerialDataBits::Eight);
    assert_eq!(defaults.stop_bits, SerialStopBits::One);
    assert_eq!(defaults.parity, SerialParity::None);
    assert_eq!(defaults.flow_control, SerialFlowControl::None);
    assert_eq!(defaults.buffer_size, DEFAULT_SERIAL_BUFFER_SIZE);
    assert!(defaults.validate().is_ok());

    let custom = SerialOptions::new(115_200)
        .with_data_bits(SerialDataBits::Seven)
        .with_stop_bits(SerialStopBits::Two)
        .with_parity(SerialParity::Even)
        .with_flow_control(SerialFlowControl::Hardware)
        .with_buffer_size(8192);
    assert_eq!(custom.baud_rate, 115_200);
    assert_eq!(custom.data_bits, SerialDataBits::Seven);
    assert_eq!(custom.stop_bits, SerialStopBits::Two);
    assert_eq!(custom.parity, SerialParity::Even);
    assert_eq!(custom.flow_control, SerialFlowControl::Hardware);
    assert_eq!(custom.buffer_size, 8192);
    assert!(custom.validate().is_ok());
}

#[test]
fn serial_options_validation_rejects_zero_baud_and_buffer_size() {
    let zero_baud = SerialOptions::new(0);
    let err = zero_baud.validate().unwrap_err();
    assert!(err.contains("baud_rate"), "unexpected error: {err}");

    let zero_buf = SerialOptions::new(115_200).with_buffer_size(0);
    let err = zero_buf.validate().unwrap_err();
    assert!(err.contains("buffer_size"), "unexpected error: {err}");

    let open_err = SerialPortTransport::open_with_options("/dev/null", zero_baud)
        .err()
        .expect("invalid options must fail validation");
    assert!(open_err.contains("baud_rate"));
}

#[test]
fn win32_dcb_mapping_covers_8n1_7e2_hardware_and_8o1() {
    let cfg_8n1 = map_win32_dcb_config(&SerialOptions::new(921_600));
    assert_eq!(cfg_8n1.baud_rate, 921_600);
    assert_eq!(cfg_8n1.byte_size, 8);
    assert_eq!(cfg_8n1.stop_bits, WIN32_ONESTOPBIT);
    assert_eq!(cfg_8n1.parity, WIN32_NOPARITY);
    assert_eq!(cfg_8n1.flags, WIN32_F_BINARY);
    assert_eq!(cfg_8n1.queue_size, DEFAULT_SERIAL_BUFFER_SIZE as u32);

    let cfg_7e2_hw = map_win32_dcb_config(
        &SerialOptions::new(115_200)
            .with_data_bits(SerialDataBits::Seven)
            .with_stop_bits(SerialStopBits::Two)
            .with_parity(SerialParity::Even)
            .with_flow_control(SerialFlowControl::Hardware)
            .with_buffer_size(16_384),
    );
    assert_eq!(cfg_7e2_hw.byte_size, 7);
    assert_eq!(cfg_7e2_hw.stop_bits, WIN32_TWOSTOPBITS);
    assert_eq!(cfg_7e2_hw.parity, WIN32_EVENPARITY);
    assert_eq!(
        cfg_7e2_hw.flags,
        WIN32_F_BINARY | WIN32_F_PARITY | WIN32_F_OUTX_CTS_FLOW | WIN32_RTS_CONTROL_HANDSHAKE
    );
    assert_eq!(cfg_7e2_hw.queue_size, 16_384);

    let cfg_8o1 = map_win32_dcb_config(&SerialOptions::new(57_600).with_parity(SerialParity::Odd));
    assert_eq!(cfg_8o1.byte_size, 8);
    assert_eq!(cfg_8o1.stop_bits, WIN32_ONESTOPBIT);
    assert_eq!(cfg_8o1.parity, WIN32_ODDPARITY);
    assert_eq!(cfg_8o1.flags, WIN32_F_BINARY | WIN32_F_PARITY);
}

#[cfg(unix)]
#[allow(unsafe_code)]
mod unix_tests {
    use std::time::Duration;

    use super::super::HardwarePreviewTransport;
    use super::super::posix::{apply_posix_cflag, classify_poll_disconnect, resolve_posix_speed};
    use super::*;

    #[test]
    fn posix_cflag_mapping_clears_csize_and_applies_frame_and_flow_bits() {
        // Start with CS8 + CSTOPB + PARENB + PARODD + CRTSCTS all set to prove stale bits are cleared.
        let dirty: libc::tcflag_t =
            libc::CS8 | libc::CSTOPB | libc::PARENB | libc::PARODD | libc::CRTSCTS;

        let f_8n1 = apply_posix_cflag(dirty, &SerialOptions::new(115_200));
        assert_eq!(f_8n1 & libc::CSIZE, libc::CS8);
        assert_ne!(f_8n1 & libc::CLOCAL, 0);
        assert_ne!(f_8n1 & libc::CREAD, 0);
        assert_eq!(f_8n1 & libc::CSTOPB, 0);
        assert_eq!(f_8n1 & (libc::PARENB | libc::PARODD), 0);
        assert_eq!(f_8n1 & libc::CRTSCTS, 0);

        let f_7e2_hw = apply_posix_cflag(
            f_8n1,
            &SerialOptions::new(115_200)
                .with_data_bits(SerialDataBits::Seven)
                .with_stop_bits(SerialStopBits::Two)
                .with_parity(SerialParity::Even)
                .with_flow_control(SerialFlowControl::Hardware),
        );
        assert_eq!(f_7e2_hw & libc::CSIZE, libc::CS7);
        assert_ne!(f_7e2_hw & libc::CSTOPB, 0);
        assert_ne!(f_7e2_hw & libc::PARENB, 0);
        assert_eq!(f_7e2_hw & libc::PARODD, 0);
        assert_ne!(f_7e2_hw & libc::CRTSCTS, 0);

        let f_8o1 = apply_posix_cflag(
            f_7e2_hw,
            &SerialOptions::new(115_200).with_parity(SerialParity::Odd),
        );
        assert_eq!(f_8o1 & libc::CSIZE, libc::CS8);
        assert_eq!(f_8o1 & libc::CSTOPB, 0);
        assert_eq!(
            f_8o1 & (libc::PARENB | libc::PARODD),
            libc::PARENB | libc::PARODD
        );
        assert_eq!(f_8o1 & libc::CRTSCTS, 0);
    }

    #[test]
    fn posix_speed_resolution_handles_standard_and_non_standard_bauds() {
        assert_eq!(resolve_posix_speed(115_200), Ok(Some(libc::B115200)));
        let custom = resolve_posix_speed(123_456);
        #[cfg(target_os = "macos")]
        assert_eq!(custom, Ok(None));
        #[cfg(not(target_os = "macos"))]
        assert!(
            custom.is_err(),
            "non-macOS POSIX must reject unsupported baud"
        );
    }

    #[test]
    fn posix_poll_disconnect_classifier_distinguishes_hup_err_nval_and_normal_in() {
        assert_eq!(classify_poll_disconnect(libc::POLLIN), None);
        assert!(
            classify_poll_disconnect(libc::POLLHUP)
                .unwrap()
                .contains("POLLHUP")
        );
        assert!(
            classify_poll_disconnect(libc::POLLERR)
                .unwrap()
                .contains("POLLERR")
        );
        assert!(
            classify_poll_disconnect(libc::POLLNVAL)
                .unwrap()
                .contains("POLLNVAL")
        );
    }

    #[test]
    fn posix_transport_detects_peer_disconnect_and_close_is_idempotent() {
        let mut fds = [-1 as libc::c_int; 2];
        // SAFETY: `fds` points to a 2-element array for `socketpair`.
        let rc = unsafe { libc::socketpair(libc::AF_UNIX, libc::SOCK_STREAM, 0, fds.as_mut_ptr()) };
        assert_eq!(rc, 0, "socketpair failed");

        let mut host = SerialPortTransport::from_raw_fd_for_test(fds[0]);
        let mut peer = SerialPortTransport::from_raw_fd_for_test(fds[1]);
        assert!(host.is_open());
        assert!(peer.is_open());

        // Normal COBS-delimited roundtrip works over the descriptor pair.
        peer.send_cobs_packet(&[0x02, 0xAB, 0x00]).unwrap();
        let pkt = host
            .recv_cobs_packet(Duration::from_millis(200))
            .unwrap()
            .expect("expected COBS frame");
        assert_eq!(pkt, vec![0x02, 0xAB]);

        // Closing the peer must surface a distinct disconnect/EOF error rather than Ok(None).
        peer.close().unwrap();
        assert!(!peer.is_open());
        // Second close is idempotent.
        peer.close().unwrap();
        assert!(!peer.is_open());

        let disc_err = host
            .recv_cobs_packet(Duration::from_millis(200))
            .expect_err("closed peer must trigger disconnect error");
        assert!(
            disc_err.contains("disconnected"),
            "expected disconnect error, got: {disc_err}"
        );

        // Explicit close on host is idempotent and subsequent I/O fails with closed error.
        host.close().unwrap();
        assert!(!host.is_open());
        host.close().unwrap();

        let write_err = host
            .send_cobs_packet(&[0x01, 0x00])
            .expect_err("write on closed transport must fail");
        assert!(write_err.contains("closed"));
        let read_err = host
            .recv_cobs_packet(Duration::from_millis(10))
            .expect_err("read on closed transport must fail");
        assert!(read_err.contains("closed"));
    }
}
