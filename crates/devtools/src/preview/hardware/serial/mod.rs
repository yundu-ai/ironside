//! Standards-compliant OS serial port discovery and transport plus Wi-Fi TCP hardware transport.
//!
//! Zero external serial crates required; USB VID/PID identification aligns with Espressif's
//! official USB PID registry (`VID 0x303A`) and `espflash` recognized bridge adapters.

mod options;
#[cfg(unix)]
mod posix;
#[cfg(test)]
mod tests;
#[cfg(windows)]
mod win32;

pub use options::{
    DEFAULT_SERIAL_BUFFER_SIZE, SerialDataBits, SerialFlowControl, SerialOptions, SerialParity,
    SerialStopBits,
};

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use ironside_render_embedded::cobs::FRAME_DELIMITER;

use super::HardwarePreviewTransport;

/// Default high-speed UART/USB-CDC baud rate supported by ESP32-S3/C3, CP210x, and CH34x bridges.
pub const DEFAULT_HARDWARE_BAUD: u32 = 921_600;

/// Official Espressif (`0x303A`) and standard USB-UART bridge vendor registry (aligned with `espflash`).
pub const KNOWN_USB_VENDORS: &[(u16, &str)] = &[
    (0x303A, "Espressif"),
    (0x10C4, "Silicon Labs"),
    (0x1A86, "WCH"),
    (0x0403, "FTDI"),
];

/// Resolves a canonical USB vendor label from a 16-bit USB Vendor ID.
pub fn lookup_usb_vendor(vid: u16) -> Option<&'static str> {
    KNOWN_USB_VENDORS
        .iter()
        .find(|(v, _)| *v == vid)
        .map(|(_, name)| *name)
}

/// Discovered host serial device entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerialPortInfo {
    pub path: String,
    pub usb_vid: Option<u16>,
    pub usb_pid: Option<u16>,
    pub usb_vendor: Option<String>,
    pub chip_hint: Option<String>,
}

/// Enumerates candidate USB-CDC / USB-UART serial ports on macOS, Linux, and Windows.
pub fn discover_serial_ports() -> Vec<SerialPortInfo> {
    #[cfg(target_os = "macos")]
    {
        discover_macos_serial_ports()
    }
    #[cfg(target_os = "linux")]
    {
        discover_linux_serial_ports()
    }
    #[cfg(target_os = "windows")]
    {
        discover_windows_serial_ports()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        Vec::new()
    }
}

#[cfg(target_os = "macos")]
fn discover_macos_serial_ports() -> Vec<SerialPortInfo> {
    let mut ports = Vec::new();
    let Ok(entries) = std::fs::read_dir("/dev") else {
        return ports;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("cu.") {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        let is_usb_serial = lower.contains("usbmodem")
            || lower.contains("usbserial")
            || lower.contains("slab_usbtouart")
            || lower.contains("wchusbserial");
        if !is_usb_serial {
            continue;
        }
        let (usb_vid, usb_pid, chip_hint) = if lower.contains("usbmodem") {
            (Some(0x303A), Some(0x1001), Some("esp32".to_string()))
        } else if lower.contains("slab_usbtouart") {
            (Some(0x10C4), Some(0xEA60), Some("esp32".to_string()))
        } else if lower.contains("wchusbserial") {
            (Some(0x1A86), Some(0x7523), Some("esp32".to_string()))
        } else {
            (None, None, None)
        };
        let usb_vendor = usb_vid.and_then(lookup_usb_vendor).map(ToString::to_string);
        ports.push(SerialPortInfo {
            path: format!("/dev/{name}"),
            usb_vid,
            usb_pid,
            usb_vendor,
            chip_hint,
        });
    }
    ports.sort_by(|a, b| a.path.cmp(&b.path));
    ports
}

#[cfg(target_os = "linux")]
fn discover_linux_serial_ports() -> Vec<SerialPortInfo> {
    let mut ports = Vec::new();
    let Ok(entries) = std::fs::read_dir("/sys/class/tty") else {
        return ports;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("ttyUSB") && !name.starts_with("ttyACM") {
            continue;
        }
        let dev_path = format!("/dev/{name}");
        let usb_dir = entry.path().join("device/..");
        let usb_vid = read_hex_u16(&usb_dir.join("idVendor"))
            .or_else(|| read_hex_u16(&entry.path().join("device/../../idVendor")));
        let usb_pid = read_hex_u16(&usb_dir.join("idProduct"))
            .or_else(|| read_hex_u16(&entry.path().join("device/../../idProduct")));
        let usb_vendor = usb_vid.and_then(lookup_usb_vendor).map(ToString::to_string);
        let chip_hint = match usb_vid {
            Some(0x303A) => Some("esp32".to_string()),
            _ => None,
        };
        ports.push(SerialPortInfo {
            path: dev_path,
            usb_vid,
            usb_pid,
            usb_vendor,
            chip_hint,
        });
    }
    ports.sort_by(|a, b| a.path.cmp(&b.path));
    ports
}

#[cfg(target_os = "linux")]
fn read_hex_u16(path: &std::path::Path) -> Option<u16> {
    let text = std::fs::read_to_string(path).ok()?;
    u16::from_str_radix(text.trim().trim_start_matches("0x"), 16).ok()
}

#[cfg(target_os = "windows")]
fn discover_windows_serial_ports() -> Vec<SerialPortInfo> {
    let mut ports = Vec::new();
    for num in 1..=32u16 {
        let com = format!("COM{num}");
        if win32::probe_port_exists(&com) {
            ports.push(SerialPortInfo {
                path: com,
                usb_vid: None,
                usb_pid: None,
                usb_vendor: None,
                chip_hint: None,
            });
        }
    }
    ports
}

/// Normalizes a Windows COM port name to the Win32 device namespace (`\\.\COM<N>`, required for
/// `COM10` and above per Microsoft Win32 Communications API documentation).
pub fn normalize_windows_com_path(port: &str) -> String {
    let trimmed = port.trim();
    if trimmed.starts_with(r"\\.\") {
        trimmed.to_string()
    } else {
        format!(r"\\.\{trimmed}")
    }
}

/// Wi-Fi LAN TCP transport exchanging the exact same COBS + CRC-32 `BinaryV1` packet stream.
pub struct TcpHardwareTransport {
    stream: TcpStream,
    rx_buf: Vec<u8>,
}

impl TcpHardwareTransport {
    pub fn connect(addr: &str, timeout: Duration) -> Result<Self, String> {
        let sock_addr: std::net::SocketAddr = addr
            .parse()
            .map_err(|e| format!("invalid hardware TCP address `{addr}`: {e}"))?;
        let stream = TcpStream::connect_timeout(&sock_addr, timeout)
            .map_err(|e| format!("failed to connect hardware TCP `{addr}`: {e}"))?;
        let _ = stream.set_nodelay(true);
        Ok(Self {
            stream,
            rx_buf: Vec::new(),
        })
    }

    pub fn from_stream(stream: TcpStream) -> Self {
        let _ = stream.set_nodelay(true);
        Self {
            stream,
            rx_buf: Vec::new(),
        }
    }
}

impl HardwarePreviewTransport for TcpHardwareTransport {
    fn send_cobs_packet(&mut self, packet: &[u8]) -> Result<(), String> {
        self.stream
            .write_all(packet)
            .and_then(|()| self.stream.flush())
            .map_err(|e| format!("TCP hardware write failed: {e}"))
    }

    fn recv_cobs_packet(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        let _ = self
            .stream
            .set_read_timeout(Some(timeout.max(Duration::from_millis(5))));
        let deadline = Instant::now() + timeout;
        let mut byte = [0u8; 1];
        loop {
            match self.stream.read(&mut byte) {
                Ok(0) => return Err("hardware TCP peer closed connection".to_string()),
                Ok(_) => {
                    if byte[0] == FRAME_DELIMITER {
                        if !self.rx_buf.is_empty() {
                            return Ok(Some(std::mem::take(&mut self.rx_buf)));
                        }
                    } else if self.rx_buf.len() < 65_536 {
                        self.rx_buf.push(byte[0]);
                    } else {
                        self.rx_buf.clear();
                        return Err("hardware TCP COBS frame exceeded 64 KiB cap".to_string());
                    }
                }
                Err(err)
                    if matches!(
                        err.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    if Instant::now() >= deadline {
                        return Ok(None);
                    }
                }
                Err(err) => return Err(format!("TCP hardware read failed: {err}")),
            }
        }
    }
}

/// Native OS raw serial transport (IEEE Std 1003.1-2024 / POSIX.1-2024 `termios` + Darwin `IOSSIOSPEED`, or Win32 COM).
pub struct SerialPortTransport {
    #[cfg(unix)]
    inner: posix::PosixSerial,
    #[cfg(windows)]
    inner: win32::Win32Serial,
    #[cfg(not(any(unix, windows)))]
    _unsupported: (),
    rx_buf: Vec<u8>,
}

impl SerialPortTransport {
    /// Opens a serial port with 8N1 defaults and the requested `baud` rate.
    pub fn open(port: &str, baud: u32) -> Result<Self, String> {
        Self::open_with_options(port, SerialOptions::new(baud))
    }

    /// Opens a serial port using Web Serial-aligned [`SerialOptions`].
    pub fn open_with_options(port: &str, options: SerialOptions) -> Result<Self, String> {
        options.validate()?;
        #[cfg(unix)]
        {
            Ok(Self {
                inner: posix::PosixSerial::open(port, options)?,
                rx_buf: Vec::new(),
            })
        }
        #[cfg(windows)]
        {
            Ok(Self {
                inner: win32::Win32Serial::open(port, options)?,
                rx_buf: Vec::new(),
            })
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (port, options);
            Err("native serial transport is only supported on Unix and Windows hosts".to_string())
        }
    }

    #[cfg(all(test, unix))]
    pub(crate) fn from_raw_fd_for_test(fd: std::os::fd::RawFd) -> Self {
        Self {
            inner: posix::PosixSerial::from_raw_fd_for_test(fd),
            rx_buf: Vec::new(),
        }
    }

    /// Returns `true` if the underlying OS serial handle is currently open.
    pub fn is_open(&self) -> bool {
        #[cfg(any(unix, windows))]
        {
            self.inner.is_open()
        }
        #[cfg(not(any(unix, windows)))]
        {
            false
        }
    }

    /// Flushes/drains pending output and closes the underlying OS serial handle.
    ///
    /// Safe to call multiple times; subsequent calls after closing return `Ok(())`.
    pub fn close(&mut self) -> Result<(), String> {
        self.rx_buf.clear();
        #[cfg(any(unix, windows))]
        {
            self.inner.close()
        }
        #[cfg(not(any(unix, windows)))]
        {
            Ok(())
        }
    }
}

impl HardwarePreviewTransport for SerialPortTransport {
    fn send_cobs_packet(&mut self, packet: &[u8]) -> Result<(), String> {
        #[cfg(any(unix, windows))]
        {
            self.inner.write_all(packet)
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = packet;
            Err("serial transport unsupported on this host".to_string())
        }
    }

    fn recv_cobs_packet(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        #[cfg(any(unix, windows))]
        {
            let deadline = Instant::now() + timeout;
            let mut chunk = [0u8; 1];
            loop {
                let rem = deadline.saturating_duration_since(Instant::now());
                let n = self.inner.read_chunk(&mut chunk, rem)?;
                if n == 0 {
                    if Instant::now() >= deadline {
                        return Ok(None);
                    }
                    continue;
                }
                if chunk[0] == FRAME_DELIMITER {
                    if !self.rx_buf.is_empty() {
                        return Ok(Some(std::mem::take(&mut self.rx_buf)));
                    }
                } else if self.rx_buf.len() < 65_536 {
                    self.rx_buf.push(chunk[0]);
                } else {
                    self.rx_buf.clear();
                    return Err("serial COBS frame exceeded 64 KiB cap".to_string());
                }
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = timeout;
            Err("serial transport unsupported on this host".to_string())
        }
    }
}
