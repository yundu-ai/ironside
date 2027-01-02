use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::commands::dev::preview_relay::format_usb_forwarding_hints;
use crate::commands::dev::usb_forward::{
    ManagedTunnel, UsbForwardBackend, UsbForwardGuard, build_hdc_rport_add_args,
    build_hdc_rport_remove_args, parse_hdc_targets,
};

struct MockTunnel(Arc<AtomicBool>);

impl ManagedTunnel for MockTunnel {
    fn terminate(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

struct MockUsbBackend {
    has_iproxy: bool,
    has_adb: bool,
    has_hdc: bool,
    hdc_targets: Result<Vec<String>, String>,
    failing_hdc_targets: Vec<String>,
    iproxy_killed: Arc<AtomicBool>,
    adb_removed: Arc<AtomicBool>,
    hdc_started: Arc<Mutex<Vec<(String, u16)>>>,
    hdc_removed: Arc<Mutex<Vec<(String, u16)>>>,
}

impl Default for MockUsbBackend {
    fn default() -> Self {
        Self {
            has_iproxy: false,
            has_adb: false,
            has_hdc: false,
            hdc_targets: Ok(Vec::new()),
            failing_hdc_targets: Vec::new(),
            iproxy_killed: Arc::new(AtomicBool::new(false)),
            adb_removed: Arc::new(AtomicBool::new(false)),
            hdc_started: Arc::new(Mutex::new(Vec::new())),
            hdc_removed: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl UsbForwardBackend for MockUsbBackend {
    fn has_tool(&self, program: &str) -> bool {
        match program {
            "iproxy" => self.has_iproxy,
            "adb" => self.has_adb,
            "hdc" => self.has_hdc,
            _ => false,
        }
    }

    fn spawn_iproxy(&self, _port: u16) -> Result<Box<dyn ManagedTunnel>, String> {
        Ok(Box::new(MockTunnel(Arc::clone(&self.iproxy_killed))))
    }

    fn start_adb_reverse(&self, _port: u16) -> Result<(), String> {
        Ok(())
    }

    fn stop_adb_reverse(&self, _port: u16) {
        self.adb_removed.store(true, Ordering::SeqCst);
    }

    fn list_hdc_targets(&self) -> Result<Vec<String>, String> {
        self.hdc_targets.clone()
    }

    fn start_hdc_rport(&self, target: &str, port: u16) -> Result<(), String> {
        if self.failing_hdc_targets.iter().any(|t| t == target) {
            return Err("device rejected rport".to_string());
        }
        self.hdc_started
            .lock()
            .unwrap()
            .push((target.to_string(), port));
        Ok(())
    }

    fn stop_hdc_rport(&self, target: &str, port: u16) {
        self.hdc_removed
            .lock()
            .unwrap()
            .push((target.to_string(), port));
    }
}

#[test]
fn parse_hdc_targets_handles_empty_placeholders_whitespace_duplicates_and_offline() {
    assert!(parse_hdc_targets("").is_empty());
    assert!(parse_hdc_targets("[Empty]\n").is_empty());
    assert!(parse_hdc_targets("  [empty] \r\n\n").is_empty());
    assert!(parse_hdc_targets("Empty\n[Connect key]\n").is_empty());

    let sample = "\n  FMR0224A01001234  \r\n\
                  127.0.0.1:5555\tonline\n\
                  BADDEVICE001 offline\n\
                  UNAUTH002\tunauthorized\n\
                  FMR0224A01001234\n\
                  [Empty]\n";
    assert_eq!(
        parse_hdc_targets(sample),
        vec!["FMR0224A01001234".to_string(), "127.0.0.1:5555".to_string()]
    );
}

#[test]
fn build_hdc_rport_args_formats_add_and_remove_with_or_without_target() {
    assert_eq!(
        build_hdc_rport_add_args("FMR0224A01001234", 9876),
        vec!["-t", "FMR0224A01001234", "rport", "tcp:9876", "tcp:9876"]
    );
    assert_eq!(
        build_hdc_rport_remove_args("FMR0224A01001234", 9876),
        vec![
            "-t",
            "FMR0224A01001234",
            "rport",
            "--remove",
            "tcp:9876",
            "tcp:9876"
        ]
    );
    assert_eq!(
        build_hdc_rport_add_args("   ", 4321),
        vec!["rport", "tcp:4321", "tcp:4321"]
    );
    assert_eq!(
        build_hdc_rport_remove_args("", 4321),
        vec!["rport", "--remove", "tcp:4321", "tcp:4321"]
    );
}

#[test]
fn usb_forward_guard_manages_ios_android_and_harmony_tunnels_and_cleans_up_on_drop() {
    let backend = MockUsbBackend {
        has_iproxy: true,
        has_adb: true,
        has_hdc: true,
        hdc_targets: Ok(vec!["HARMONY-01".into(), "HARMONY-02".into()]),
        ..MockUsbBackend::default()
    };
    {
        let guard = UsbForwardGuard::start(9876, &backend);
        assert!(guard.status().ios_active);
        assert!(guard.status().android_active);
        assert!(guard.status().harmony_active);
        assert_eq!(
            guard.status().harmony_targets,
            vec!["HARMONY-01".to_string(), "HARMONY-02".to_string()]
        );
        let joined = guard.status().messages.join("\n");
        assert!(joined.contains("hdc -t HARMONY-01 rport tcp:9876 tcp:9876"));
        assert!(joined.contains("hdc -t HARMONY-02 rport tcp:9876 tcp:9876"));
    }
    assert!(backend.iproxy_killed.load(Ordering::SeqCst));
    assert!(backend.adb_removed.load(Ordering::SeqCst));
    assert_eq!(
        *backend.hdc_started.lock().unwrap(),
        vec![("HARMONY-01".into(), 9876), ("HARMONY-02".into(), 9876)]
    );
    assert_eq!(
        *backend.hdc_removed.lock().unwrap(),
        vec![("HARMONY-01".into(), 9876), ("HARMONY-02".into(), 9876)]
    );
}

#[test]
fn harmony_rport_guard_tracks_and_cleans_up_connected_device_on_drop() {
    let backend = MockUsbBackend {
        has_hdc: true,
        hdc_targets: Ok(vec!["88Z9K26525025969".into()]),
        ..MockUsbBackend::default()
    };
    {
        let guard = UsbForwardGuard::start(8123, &backend);
        assert!(guard.status().harmony_active);
        assert_eq!(
            guard.status().harmony_targets,
            vec!["88Z9K26525025969".to_string()]
        );
        assert!(
            guard
                .status()
                .messages
                .iter()
                .any(|m| m.contains("hdc -t 88Z9K26525025969 rport tcp:8123 tcp:8123"))
        );
        assert_eq!(
            *backend.hdc_started.lock().unwrap(),
            vec![("88Z9K26525025969".into(), 8123)]
        );
    }
    assert_eq!(
        *backend.hdc_removed.lock().unwrap(),
        vec![("88Z9K26525025969".into(), 8123)]
    );
}

#[test]
fn usb_forward_guard_degrades_gracefully_for_missing_tools_and_hdc_errors() {
    // 1. All tools missing -> manual fallback hints for iOS, Android, and HarmonyOS.
    let empty = MockUsbBackend::default();
    let guard = UsbForwardGuard::start(9876, &empty);
    assert!(!guard.status().ios_active);
    assert!(!guard.status().android_active);
    assert!(!guard.status().harmony_active);
    let joined = guard.status().messages.join("\n");
    assert!(joined.contains("iproxy 9876 9876"));
    assert!(joined.contains("adb reverse tcp:9876 tcp:9876"));
    assert!(joined.contains("hdc rport tcp:9876 tcp:9876"));
    assert!(format_usb_forwarding_hints(9876).contains("hdc rport tcp:9876 tcp:9876"));

    // 2. hdc present but `hdc list targets` fails.
    let err_backend = MockUsbBackend {
        has_hdc: true,
        hdc_targets: Err("hdc daemon not running".into()),
        ..MockUsbBackend::default()
    };
    let err_guard = UsbForwardGuard::start(9876, &err_backend);
    assert!(!err_guard.status().harmony_active);
    assert!(
        err_guard
            .status()
            .messages
            .iter()
            .any(|m| m.contains("target discovery failed") && m.contains("hdc daemon not running"))
    );

    // 3. Partial HarmonyOS target failure still activates healthy targets and only cleans those up.
    let partial = MockUsbBackend {
        has_hdc: true,
        hdc_targets: Ok(vec!["OK-DEV".into(), "FAIL-DEV".into()]),
        failing_hdc_targets: vec!["FAIL-DEV".into()],
        ..MockUsbBackend::default()
    };
    {
        let p_guard = UsbForwardGuard::start(7777, &partial);
        assert!(p_guard.status().harmony_active);
        assert_eq!(p_guard.status().harmony_targets, vec!["OK-DEV".to_string()]);
        assert!(
            p_guard
                .status()
                .messages
                .iter()
                .any(|m| m.contains("FAIL-DEV") && m.contains("device rejected rport"))
        );
    }
    assert_eq!(
        *partial.hdc_removed.lock().unwrap(),
        vec![("OK-DEV".into(), 7777)]
    );
}
