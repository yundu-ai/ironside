//! WHATWG Web Serial API-aligned configuration types and cross-platform flag mapping helpers.

use super::DEFAULT_HARDWARE_BAUD;

/// Default serial receive/transmit queue buffer size in bytes.
pub const DEFAULT_SERIAL_BUFFER_SIZE: usize = 4096;

/// Number of data bits per serial frame (WHATWG Web Serial API `dataBits`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum SerialDataBits {
    Seven = 7,
    #[default]
    Eight = 8,
}

/// Number of stop bits at the end of a serial frame (WHATWG Web Serial API `stopBits`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum SerialStopBits {
    #[default]
    One = 1,
    Two = 2,
}

/// Serial frame parity mode (WHATWG Web Serial API `parity`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SerialParity {
    #[default]
    None,
    Even,
    Odd,
}

/// Serial flow control mode (WHATWG Web Serial API `flowControl`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SerialFlowControl {
    #[default]
    None,
    Hardware,
}

/// Serial port open configuration aligned with the WHATWG Web Serial API `SerialOptions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SerialOptions {
    pub baud_rate: u32,
    pub data_bits: SerialDataBits,
    pub stop_bits: SerialStopBits,
    pub parity: SerialParity,
    pub flow_control: SerialFlowControl,
    pub buffer_size: usize,
}

impl Default for SerialOptions {
    fn default() -> Self {
        Self {
            baud_rate: DEFAULT_HARDWARE_BAUD,
            data_bits: SerialDataBits::default(),
            stop_bits: SerialStopBits::default(),
            parity: SerialParity::default(),
            flow_control: SerialFlowControl::default(),
            buffer_size: DEFAULT_SERIAL_BUFFER_SIZE,
        }
    }
}

impl SerialOptions {
    /// Creates options with the specified `baud_rate` and 8N1 defaults.
    pub fn new(baud_rate: u32) -> Self {
        Self {
            baud_rate,
            ..Self::default()
        }
    }

    /// Sets the number of data bits per frame.
    pub fn with_data_bits(mut self, data_bits: SerialDataBits) -> Self {
        self.data_bits = data_bits;
        self
    }

    /// Sets the number of stop bits per frame.
    pub fn with_stop_bits(mut self, stop_bits: SerialStopBits) -> Self {
        self.stop_bits = stop_bits;
        self
    }

    /// Sets the parity checking mode.
    pub fn with_parity(mut self, parity: SerialParity) -> Self {
        self.parity = parity;
        self
    }

    /// Sets the hardware/none flow control mode.
    pub fn with_flow_control(mut self, flow_control: SerialFlowControl) -> Self {
        self.flow_control = flow_control;
        self
    }

    /// Sets the requested OS driver buffer size in bytes.
    pub fn with_buffer_size(mut self, buffer_size: usize) -> Self {
        self.buffer_size = buffer_size;
        self
    }

    /// Validates options before opening the OS serial port.
    pub fn validate(&self) -> Result<(), String> {
        if self.baud_rate == 0 {
            return Err("serial baud_rate must be greater than 0".to_string());
        }
        if self.buffer_size == 0 {
            return Err("serial buffer_size must be greater than 0".to_string());
        }
        if self.buffer_size > u32::MAX as usize {
            return Err(format!(
                "serial buffer_size {} exceeds u32::MAX",
                self.buffer_size
            ));
        }
        Ok(())
    }
}

/// Win32 `DCB` bitfield constants from Microsoft Win32 Communications API (`WinBase.h`).
#[cfg(any(windows, test))]
pub(super) const WIN32_F_BINARY: u32 = 0x0001;
#[cfg(any(windows, test))]
pub(super) const WIN32_F_PARITY: u32 = 0x0002;
#[cfg(any(windows, test))]
pub(super) const WIN32_F_OUTX_CTS_FLOW: u32 = 0x0004;
#[cfg(any(windows, test))]
pub(super) const WIN32_RTS_CONTROL_HANDSHAKE: u32 = 0x2000;

#[cfg(any(windows, test))]
pub(super) const WIN32_NOPARITY: u8 = 0;
#[cfg(any(windows, test))]
pub(super) const WIN32_ODDPARITY: u8 = 1;
#[cfg(any(windows, test))]
pub(super) const WIN32_EVENPARITY: u8 = 2;

#[cfg(any(windows, test))]
pub(super) const WIN32_ONESTOPBIT: u8 = 0;
#[cfg(any(windows, test))]
pub(super) const WIN32_TWOSTOPBITS: u8 = 2;

/// Pure mapped Win32 `DCB` fields derived from [`SerialOptions`].
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Win32DcbConfig {
    pub(super) baud_rate: u32,
    pub(super) byte_size: u8,
    pub(super) stop_bits: u8,
    pub(super) parity: u8,
    pub(super) flags: u32,
    pub(super) queue_size: u32,
}

/// Maps [`SerialOptions`] into Win32 `DCB` fields and `SetupComm` queue size.
#[cfg(any(windows, test))]
pub(super) fn map_win32_dcb_config(options: &SerialOptions) -> Win32DcbConfig {
    let byte_size = options.data_bits as u8;
    let stop_bits = match options.stop_bits {
        SerialStopBits::One => WIN32_ONESTOPBIT,
        SerialStopBits::Two => WIN32_TWOSTOPBITS,
    };
    let parity = match options.parity {
        SerialParity::None => WIN32_NOPARITY,
        SerialParity::Odd => WIN32_ODDPARITY,
        SerialParity::Even => WIN32_EVENPARITY,
    };
    let mut flags = WIN32_F_BINARY;
    if options.parity != SerialParity::None {
        flags |= WIN32_F_PARITY;
    }
    if options.flow_control == SerialFlowControl::Hardware {
        flags |= WIN32_F_OUTX_CTS_FLOW | WIN32_RTS_CONTROL_HANDSHAKE;
    }
    let queue_size = options.buffer_size.min(u32::MAX as usize) as u32;
    Win32DcbConfig {
        baud_rate: options.baud_rate,
        byte_size,
        stop_bits,
        parity,
        flags,
        queue_size,
    }
}
