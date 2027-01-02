//! Microsoft Win32 Communications API raw serial transport (`\\.\COM<N>`, `DCB`, `COMMTIMEOUTS`).

#![allow(unsafe_code)]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::time::Duration;

use super::normalize_windows_com_path;
use super::options::{SerialOptions, map_win32_dcb_config};

type Handle = *mut core::ffi::c_void;
const INVALID_HANDLE_VALUE: Handle = (-1isize) as Handle;
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const OPEN_EXISTING: u32 = 3;

const ERROR_ACCESS_DENIED: i32 = 5;
const ERROR_BAD_COMMAND: i32 = 22;
const ERROR_GEN_FAILURE: i32 = 31;
const ERROR_OPERATION_ABORTED: i32 = 995;
const ERROR_DEVICE_NOT_CONNECTED: i32 = 1167;

#[repr(C)]
struct Dcb {
    dcb_length: u32,
    baud_rate: u32,
    flags: u32,
    w_reserved: u16,
    xon_lim: u16,
    xoff_lim: u16,
    byte_size: u8,
    parity: u8,
    stop_bits: u8,
    xon_char: i8,
    xoff_char: i8,
    error_char: i8,
    eof_char: i8,
    evt_char: i8,
    w_reserved1: u16,
}

#[repr(C)]
struct CommTimeouts {
    read_interval_timeout: u32,
    read_total_timeout_multiplier: u32,
    read_total_timeout_constant: u32,
    write_total_timeout_multiplier: u32,
    write_total_timeout_constant: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileW(
        lp_file_name: *const u16,
        dw_desired_access: u32,
        dw_share_mode: u32,
        lp_security_attributes: *mut core::ffi::c_void,
        dw_creation_disposition: u32,
        dw_flags_and_attributes: u32,
        h_template_file: Handle,
    ) -> Handle;
    fn SetupComm(h_file: Handle, dw_in_queue: u32, dw_out_queue: u32) -> i32;
    fn GetCommState(h_file: Handle, lp_dcb: *mut Dcb) -> i32;
    fn SetCommState(h_file: Handle, lp_dcb: *const Dcb) -> i32;
    fn SetCommTimeouts(h_file: Handle, lp_comm_timeouts: *const CommTimeouts) -> i32;
    fn FlushFileBuffers(h_file: Handle) -> i32;
    fn WriteFile(
        h_file: Handle,
        lp_buffer: *const u8,
        n_number_of_bytes_to_write: u32,
        lp_number_of_bytes_written: *mut u32,
        lp_overlapped: *mut core::ffi::c_void,
    ) -> i32;
    fn ReadFile(
        h_file: Handle,
        lp_buffer: *mut u8,
        n_number_of_bytes_to_read: u32,
        lp_number_of_bytes_read: *mut u32,
        lp_overlapped: *mut core::ffi::c_void,
    ) -> i32;
    fn CloseHandle(h_object: Handle) -> i32;
}

fn wide_path(port: &str) -> Vec<u16> {
    let normalized = normalize_windows_com_path(port);
    OsStr::new(&normalized)
        .encode_wide()
        .chain(core::iter::once(0))
        .collect()
}

pub(super) fn probe_port_exists(port: &str) -> bool {
    let path = wide_path(port);
    // SAFETY: `path` is a NUL-terminated UTF-16 string and valid handles are closed immediately.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            0,
            core::ptr::null_mut(),
            OPEN_EXISTING,
            0,
            core::ptr::null_mut(),
        )
    };
    if handle != INVALID_HANDLE_VALUE {
        // SAFETY: `handle` is valid and uniquely owned.
        unsafe { CloseHandle(handle) };
        true
    } else {
        false
    }
}

pub(super) struct Win32Serial {
    handle: Option<Handle>,
}

impl Win32Serial {
    pub(super) fn open(port: &str, options: SerialOptions) -> Result<Self, String> {
        options.validate()?;
        let path = wide_path(port);
        // SAFETY: `path` is a valid NUL-terminated UTF-16 device path.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                core::ptr::null_mut(),
                OPEN_EXISTING,
                0,
                core::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(format!(
                "failed to open Win32 serial `{port}`: {}",
                std::io::Error::last_os_error()
            ));
        }
        let serial = Self {
            handle: Some(handle),
        };
        let cfg = map_win32_dcb_config(&options);
        // SAFETY: `handle` is open and `cfg.queue_size` is a validated non-zero queue size.
        if unsafe { SetupComm(handle, cfg.queue_size, cfg.queue_size) } == 0 {
            return Err(format!(
                "SetupComm({}) failed: {}",
                cfg.queue_size,
                std::io::Error::last_os_error()
            ));
        }
        // SAFETY: `Dcb` is C POD initialized with `dcb_length = size_of::<Dcb>()`.
        let mut dcb: Dcb = unsafe { core::mem::zeroed() };
        dcb.dcb_length = core::mem::size_of::<Dcb>() as u32;
        // SAFETY: `handle` is open and `&mut dcb` is valid.
        if unsafe { GetCommState(handle, &mut dcb) } == 0 {
            return Err(format!(
                "GetCommState failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        dcb.baud_rate = cfg.baud_rate;
        dcb.flags = cfg.flags;
        dcb.byte_size = cfg.byte_size;
        dcb.parity = cfg.parity;
        dcb.stop_bits = cfg.stop_bits;
        // SAFETY: `handle` is open and `&dcb` is valid.
        if unsafe { SetCommState(handle, &dcb) } == 0 {
            return Err(format!(
                "SetCommState({}) failed: {}",
                cfg.baud_rate,
                std::io::Error::last_os_error()
            ));
        }
        let timeouts = CommTimeouts {
            read_interval_timeout: 5,
            read_total_timeout_multiplier: 0,
            read_total_timeout_constant: 20,
            write_total_timeout_multiplier: 0,
            write_total_timeout_constant: 500,
        };
        // SAFETY: `handle` is open and `&timeouts` is valid.
        let _ = unsafe { SetCommTimeouts(handle, &timeouts) };
        Ok(serial)
    }

    pub(super) fn is_open(&self) -> bool {
        self.handle.is_some()
    }

    pub(super) fn close(&mut self) -> Result<(), String> {
        let Some(handle) = self.handle.take() else {
            return Ok(());
        };
        // Best-effort flush of pending TX buffers before closing the COM handle.
        // SAFETY: `handle` is uniquely owned and open until `CloseHandle` below.
        let _ = unsafe { FlushFileBuffers(handle) };
        // SAFETY: `handle` is uniquely owned and closed exactly once.
        let ok = unsafe { CloseHandle(handle) };
        if ok == 0 {
            return Err(format!(
                "Win32 serial CloseHandle failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    }

    pub(super) fn write_all(&mut self, mut data: &[u8]) -> Result<(), String> {
        let handle = self
            .handle
            .ok_or_else(|| "serial port is closed".to_string())?;
        while !data.is_empty() {
            let chunk_len = data.len().min(u32::MAX as usize) as u32;
            let mut written = 0u32;
            // SAFETY: `handle` is open and `data` is valid for `chunk_len` bytes.
            let ok = unsafe {
                WriteFile(
                    handle,
                    data.as_ptr(),
                    chunk_len,
                    &mut written,
                    core::ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(format!(
                    "Win32 serial WriteFile failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
            if written == 0 {
                return Err("Win32 serial WriteFile wrote 0 bytes (write timeout)".to_string());
            }
            data = &data[written as usize..];
        }
        Ok(())
    }

    pub(super) fn read_chunk(
        &mut self,
        buf: &mut [u8],
        _timeout: Duration,
    ) -> Result<usize, String> {
        let handle = self
            .handle
            .ok_or_else(|| "serial port is closed".to_string())?;
        let chunk_len = buf.len().min(u32::MAX as usize) as u32;
        let mut read = 0u32;
        // SAFETY: `handle` is open and `buf` is valid for `chunk_len` writable bytes.
        let ok = unsafe {
            ReadFile(
                handle,
                buf.as_mut_ptr(),
                chunk_len,
                &mut read,
                core::ptr::null_mut(),
            )
        };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            if matches!(
                err.raw_os_error(),
                Some(
                    ERROR_DEVICE_NOT_CONNECTED
                        | ERROR_BAD_COMMAND
                        | ERROR_GEN_FAILURE
                        | ERROR_OPERATION_ABORTED
                        | ERROR_ACCESS_DENIED
                )
            ) {
                return Err(format!("serial port disconnected: {err}"));
            }
            return Err(format!("Win32 serial ReadFile failed: {err}"));
        }
        Ok(read as usize)
    }
}

impl Drop for Win32Serial {
    fn drop(&mut self) {
        let _ = self.close();
    }
}
