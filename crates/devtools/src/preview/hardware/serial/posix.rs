//! IEEE Std 1003.1-2024 (POSIX.1-2024, Issue 8) raw `termios` serial transport with 64-bit Apple Darwin
//! `<IOKit/serial/ioss.h>` `IOSSIOSPEED` support for high baud rates (921600 / 1500000 / 2000000).

#![allow(unsafe_code)]

use std::ffi::CString;
use std::os::fd::RawFd;
use std::time::Duration;

use super::options::{
    SerialDataBits, SerialFlowControl, SerialOptions, SerialParity, SerialStopBits,
};

/// Verified against macOS SDK `<IOKit/serial/ioss.h>`: `#define IOSSIOSPEED _IOW('T', 2, speed_t)`
/// (`sizeof(speed_t) == 8` on 64-bit Darwin -> `0x8008_5402`).
#[cfg(target_os = "macos")]
const IOSSIOSPEED: libc::c_ulong = 0x8008_5402;

pub(super) struct PosixSerial {
    fd: Option<RawFd>,
}

impl PosixSerial {
    pub(super) fn open(port: &str, options: SerialOptions) -> Result<Self, String> {
        options.validate()?;
        let c_path = CString::new(port)
            .map_err(|_| format!("serial port path `{port}` contains interior NUL"))?;
        // SAFETY: `c_path` is a valid NUL-terminated C string.
        let fd = unsafe {
            libc::open(
                c_path.as_ptr(),
                libc::O_RDWR | libc::O_NOCTTY | libc::O_NONBLOCK,
            )
        };
        if fd < 0 {
            return Err(format!(
                "failed to open serial port `{port}`: {}",
                std::io::Error::last_os_error()
            ));
        }

        let mut serial = Self { fd: Some(fd) };
        serial.configure_termios(&options)?;
        Ok(serial)
    }

    #[cfg(test)]
    pub(super) fn from_raw_fd_for_test(fd: RawFd) -> Self {
        Self { fd: Some(fd) }
    }

    pub(super) fn is_open(&self) -> bool {
        self.fd.is_some()
    }

    pub(super) fn close(&mut self) -> Result<(), String> {
        let Some(fd) = self.fd.take() else {
            return Ok(());
        };
        // Best-effort drain of pending transmit bytes before closing the descriptor.
        // SAFETY: `fd` is uniquely owned and open until `libc::close` below.
        let _ = unsafe { libc::tcdrain(fd) };
        // SAFETY: `fd` is uniquely owned by `PosixSerial` and closed exactly once.
        let rc = unsafe { libc::close(fd) };
        if rc != 0 {
            return Err(format!(
                "serial close failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    }

    fn configure_termios(&mut self, options: &SerialOptions) -> Result<(), String> {
        let fd = self.fd.ok_or_else(|| "serial port is closed".to_string())?;
        // SAFETY: `termios` is POD and initialized by `tcgetattr` before any reads.
        let mut tio: libc::termios = unsafe { core::mem::zeroed() };
        // SAFETY: `fd` is an open serial file descriptor and `&mut tio` is valid.
        if unsafe { libc::tcgetattr(fd, &mut tio) } != 0 {
            return Err(format!(
                "tcgetattr failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        // POSIX.1-2024 raw mode: disables canonical line editing, echo, and XON/XOFF (0x11/0x13).
        // SAFETY: `&mut tio` is valid.
        unsafe { libc::cfmakeraw(&mut tio) };
        tio.c_cflag = apply_posix_cflag(tio.c_cflag, options);
        tio.c_cc[libc::VMIN] = 0;
        tio.c_cc[libc::VTIME] = 1;

        if let Some(std_speed) = resolve_posix_speed(options.baud_rate)? {
            // SAFETY: `&mut tio` is valid and `std_speed` is a POSIX `speed_t` constant.
            unsafe {
                libc::cfsetispeed(&mut tio, std_speed);
                libc::cfsetospeed(&mut tio, std_speed);
            }
        }

        // SAFETY: `fd` is open and `&tio` is valid.
        if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &tio) } != 0 {
            return Err(format!(
                "tcsetattr failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        #[cfg(target_os = "macos")]
        {
            let speed = options.baud_rate as libc::speed_t;
            // SAFETY: `IOSSIOSPEED` takes a pointer to `libc::speed_t` per `<IOKit/serial/ioss.h>`.
            if unsafe { libc::ioctl(fd, IOSSIOSPEED, &speed) } != 0 {
                return Err(format!(
                    "macOS IOSSIOSPEED({}) failed: {}",
                    options.baud_rate,
                    std::io::Error::last_os_error()
                ));
            }
        }
        Ok(())
    }

    pub(super) fn write_all(&mut self, mut data: &[u8]) -> Result<(), String> {
        let fd = self.fd.ok_or_else(|| "serial port is closed".to_string())?;
        while !data.is_empty() {
            // SAFETY: `fd` is open and `data` points to `data.len()` readable bytes.
            let n = unsafe { libc::write(fd, data.as_ptr().cast(), data.len()) };
            if n > 0 {
                data = &data[n as usize..];
            } else {
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::WouldBlock {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                }
                return Err(format!("serial write failed: {err}"));
            }
        }
        Ok(())
    }

    pub(super) fn read_chunk(
        &mut self,
        buf: &mut [u8],
        timeout: Duration,
    ) -> Result<usize, String> {
        let fd = self.fd.ok_or_else(|| "serial port is closed".to_string())?;
        let mut pfd = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let wait_ms = timeout.as_millis().min(i32::MAX as u128) as libc::c_int;
        // SAFETY: `&mut pfd` points to 1 valid `pollfd` struct.
        let ready = unsafe { libc::poll(&mut pfd, 1, wait_ms) };
        if ready < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                return Ok(0);
            }
            return Err(format!("serial poll failed: {err}"));
        }
        if ready == 0 {
            return Ok(0);
        }
        if pfd.revents & (libc::POLLERR | libc::POLLNVAL) != 0 {
            return Err(classify_poll_disconnect(pfd.revents)
                .unwrap_or("serial port disconnected")
                .to_string());
        }
        if pfd.revents & libc::POLLHUP != 0 && pfd.revents & libc::POLLIN == 0 {
            return Err(classify_poll_disconnect(pfd.revents)
                .unwrap_or("serial port disconnected (POLLHUP)")
                .to_string());
        }
        // SAFETY: `fd` is open and `buf` points to `buf.len()` writable bytes.
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if n == 0 {
            return Err("serial port disconnected (EOF)".to_string());
        }
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::WouldBlock {
                return Ok(0);
            }
            return Err(format!("serial read failed: {err}"));
        }
        Ok(n as usize)
    }
}

impl Drop for PosixSerial {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

/// Applies [`SerialOptions`] frame and flow-control bits onto a POSIX `termios.c_cflag`.
pub(super) fn apply_posix_cflag(
    mut cflag: libc::tcflag_t,
    options: &SerialOptions,
) -> libc::tcflag_t {
    cflag |= libc::CLOCAL | libc::CREAD;
    cflag &= !libc::CSIZE;
    cflag |= match options.data_bits {
        SerialDataBits::Seven => libc::CS7,
        SerialDataBits::Eight => libc::CS8,
    };
    match options.stop_bits {
        SerialStopBits::One => cflag &= !libc::CSTOPB,
        SerialStopBits::Two => cflag |= libc::CSTOPB,
    }
    cflag &= !(libc::PARENB | libc::PARODD);
    match options.parity {
        SerialParity::None => {}
        SerialParity::Even => cflag |= libc::PARENB,
        SerialParity::Odd => cflag |= libc::PARENB | libc::PARODD,
    }
    match options.flow_control {
        SerialFlowControl::None => cflag &= !libc::CRTSCTS,
        SerialFlowControl::Hardware => cflag |= libc::CRTSCTS,
    }
    cflag
}

/// Classifies `pollfd.revents` disconnect/error flags into a distinct disconnect reason.
pub(super) fn classify_poll_disconnect(revents: libc::c_short) -> Option<&'static str> {
    if revents & libc::POLLNVAL != 0 {
        Some("serial port disconnected (POLLNVAL)")
    } else if revents & libc::POLLERR != 0 {
        Some("serial port disconnected (POLLERR)")
    } else if revents & libc::POLLHUP != 0 {
        Some("serial port disconnected (POLLHUP)")
    } else {
        None
    }
}

/// Resolves a POSIX `speed_t`, rejecting unsupported non-standard baud rates on non-Darwin Unix.
pub(super) fn resolve_posix_speed(baud: u32) -> Result<Option<libc::speed_t>, String> {
    if let Some(speed) = standard_posix_speed(baud) {
        return Ok(Some(speed));
    }
    #[cfg(target_os = "macos")]
    {
        Ok(None)
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err(format!("unsupported POSIX serial baud rate: {baud}"))
    }
}

pub(super) fn standard_posix_speed(baud: u32) -> Option<libc::speed_t> {
    match baud {
        9_600 => Some(libc::B9600),
        19_200 => Some(libc::B19200),
        38_400 => Some(libc::B38400),
        57_600 => Some(libc::B57600),
        115_200 => Some(libc::B115200),
        230_400 => Some(libc::B230400),
        #[cfg(target_os = "linux")]
        460_800 => Some(libc::B460800),
        #[cfg(target_os = "linux")]
        921_600 => Some(libc::B921600),
        #[cfg(target_os = "linux")]
        1_500_000 => Some(libc::B1500000),
        #[cfg(target_os = "linux")]
        2_000_000 => Some(libc::B2000000),
        _ => None,
    }
}
